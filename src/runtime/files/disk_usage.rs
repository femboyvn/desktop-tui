use super::operations::{directory_path, open_directory};
use crate::runtime::latest::LatestWorker;
use anyhow::{Context, ensure};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sizes { pub allocated: u64, pub apparent: u64 }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode { #[default] Allocated, Apparent }

impl Sizes {
    pub fn bytes(self, mode: Mode) -> u64 {
        match mode { Mode::Allocated => self.allocated, Mode::Apparent => self.apparent }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind { Directory, File, Duplicate }

pub(crate) struct Node {
    name: Range<usize>,
    children: Range<usize>,
    pub kind: Kind,
    pub sizes: Sizes,
    pub entries: usize,
    pub incomplete: bool,
}

#[derive(Default)]
pub(crate) struct Report {
    pub unreadable: usize,
    pub too_deep: usize,
    pub entry_limit: bool,
    pub skipped: usize,
    pub duplicates: usize,
}

// Keep raw path components and both sort orders in flat arrays. Even a million
// entries can be handed to the UI (or discarded on close) without a tree walk.
#[derive(Default)]
pub(crate) struct Tree {
    names: Vec<u8>,
    nodes: Vec<Node>,
    allocated: Vec<usize>,
    apparent: Vec<usize>,
    pub report: Report,
}

impl Tree {
    pub fn node(&self, id: usize) -> &Node { &self.nodes[id] }
    pub fn name(&self, id: usize) -> &OsStr { OsStr::from_bytes(&self.names[self.nodes[id].name.clone()]) }
    pub fn children(&self, id: usize, mode: Mode) -> &[usize] {
        let order = match mode { Mode::Allocated => &self.allocated, Mode::Apparent => &self.apparent };
        &order[self.nodes[id].children.clone()]
    }
    fn compare(&self, a: usize, b: usize, mode: Mode) -> std::cmp::Ordering {
        self.node(b).sizes.bytes(mode).cmp(&self.node(a).sizes.bytes(mode))
            .then_with(|| self.name(a).cmp(self.name(b)))
    }
    pub fn rank(&self, parent: usize, id: usize, mode: Mode) -> Option<usize> {
        self.children(parent, mode).binary_search_by(|&other| self.compare(other, id, mode)).ok()
    }
    fn insert(&mut self, name: &OsStr, kind: Kind) -> usize {
        let start = self.names.len();
        self.names.extend_from_slice(name.as_bytes());
        let id = self.nodes.len();
        self.nodes.push(Node { name: start..self.names.len(), children: 0..0, kind, sizes: Sizes::default(), entries: 0, incomplete: false });
        id
    }
}

#[derive(Default, Clone)]
pub(crate) struct Progress { pub visited: usize, pub sizes: Sizes, pub current: PathBuf }
#[derive(Default)]
struct Signals { canceled: AtomicBool, progress: Mutex<Option<Progress>> }
#[derive(Clone, Copy)]
struct Limits { entries: usize, depth: usize }
const LIMITS: Limits = Limits { entries: 1_000_000, depth: 128 };

impl Signals {
    fn check(&self) -> anyhow::Result<()> {
        ensure!(!self.canceled.load(Ordering::Relaxed), "Scan canceled");
        Ok(())
    }
}

struct Walk<'a> {
    tree: Tree,
    device: u64,
    seen: HashSet<u64>,
    limits: Limits,
    signals: &'a Signals,
    progress: Progress,
    last_update: Instant,
}

impl Walk<'_> {
    fn publish(&mut self) {
        if let Ok(mut slot) = self.signals.progress.lock() { *slot = Some(self.progress.clone()); }
        self.last_update = Instant::now();
    }
    fn file(&mut self, name: &OsStr, metadata: &fs::Metadata) -> anyhow::Result<usize> {
        if metadata.nlink() > 1 && !self.seen.insert(metadata.ino()) {
            self.tree.report.duplicates += 1;
            return Ok(self.tree.insert(name, Kind::Duplicate));
        }
        let id = self.tree.insert(name, Kind::File);
        // Linux st_blocks is in 512-byte units, including for sparse files.
        let sizes = Sizes { allocated: metadata.blocks().checked_mul(512).context("Allocated size overflow")?, apparent: metadata.len() };
        self.tree.nodes[id].sizes = sizes;
        let total = &mut self.progress.sizes;
        total.allocated = total.allocated.checked_add(sizes.allocated).context("Allocated size overflow")?;
        total.apparent = total.apparent.checked_add(sizes.apparent).context("Apparent size overflow")?;
        Ok(id)
    }
    fn directory(&mut self, id: usize, dir: &fs::File, depth: usize) -> anyhow::Result<()> {
        let before = self.progress.sizes;
        let errors = self.tree.report.unreadable + self.tree.report.too_deep;
        let items = fs::read_dir(directory_path(dir));
        if id != 0 && items.is_err() {
            self.tree.report.unreadable += 1;
            self.tree.nodes[id].incomplete = true;
            return Ok(());
        }
        let mut children = Vec::new();
        for item in items.with_context(|| format!("Cannot list {}", self.progress.current.display()))? {
            self.signals.check()?;
            if self.progress.visited == self.limits.entries {
                self.tree.report.entry_limit = true;
                break;
            }
            self.progress.visited += 1;
            if self.last_update.elapsed() >= Duration::from_millis(75) { self.publish(); }
            let Ok(item) = item else { self.tree.report.unreadable += 1; continue; };
            let path = item.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else { self.tree.report.unreadable += 1; continue; };
            if metadata.dev() != self.device || (!metadata.is_dir() && !metadata.is_file()) {
                self.tree.report.skipped += 1;
                continue;
            }
            let name = item.file_name();
            if metadata.is_file() {
                children.push(self.file(&name, &metadata)?);
                continue;
            }
            // Same-device bind mounts can point back to a directory already visited.
            if !self.seen.insert(metadata.ino()) { self.tree.report.skipped += 1; continue; }
            let child = self.tree.insert(&name, Kind::Directory);
            children.push(child);
            if depth == self.limits.depth {
                self.tree.report.too_deep += 1;
                self.tree.nodes[child].incomplete = true;
                continue;
            }
            // Pin each directory and recheck its identity before descending.
            // Concurrent renames must not redirect traversal through a symlink.
            match open_directory(&path) {
                Ok(dir) if dir.metadata().is_ok_and(|m| m.dev() == self.device && m.ino() == metadata.ino()) => {
                    self.progress.current.push(&name);
                    self.directory(child, &dir, depth+1)?;
                    self.progress.current.pop();
                    if self.tree.report.entry_limit { break; }
                }
                _ => {
                    self.tree.report.unreadable += 1;
                    self.tree.nodes[child].incomplete = true;
                }
            }
        }
        self.signals.check()?;
        let start = self.tree.allocated.len();
        children.sort_unstable_by(|&a, &b| self.tree.compare(a, b, Mode::Allocated));
        self.tree.allocated.extend_from_slice(&children);
        self.signals.check()?;
        children.sort_unstable_by(|&a, &b| self.tree.compare(a, b, Mode::Apparent));
        self.tree.apparent.extend_from_slice(&children);
        let entries = self.tree.nodes.len() - id - 1;
        let node = &mut self.tree.nodes[id];
        node.children = start..self.tree.allocated.len();
        node.entries = entries;
        node.sizes = Sizes { allocated: self.progress.sizes.allocated - before.allocated, apparent: self.progress.sizes.apparent - before.apparent };
        let report = &self.tree.report;
        node.incomplete = report.entry_limit || report.unreadable + report.too_deep > errors;
        Ok(())
    }
}

fn scan(path: &Path, signals: &Signals, limits: Limits) -> anyhow::Result<Tree> {
    signals.check()?;
    // The chosen root may itself be a link. Keep its original spelling for the
    // UI and follow no links below it.
    let root = path.canonicalize().with_context(|| format!("Cannot access {}", path.display()))?;
    let dir = open_directory(&root)?;
    let metadata = dir.metadata()?;
    let mut walk = Walk {
        tree: Tree::default(), device: metadata.dev(), seen: HashSet::from([metadata.ino()]),
        limits, signals, progress: Progress { current: path.to_owned(), ..Progress::default() }, last_update: Instant::now(),
    };
    let id = walk.tree.insert(path.as_os_str(), Kind::Directory);
    walk.directory(id, &dir, 0)?;
    signals.check()?;
    walk.publish();
    Ok(walk.tree)
}

pub(crate) struct Scanner {
    worker: LatestWorker<(PathBuf, Arc<Signals>), anyhow::Result<Tree>>,
    signals: Arc<Signals>,
}
impl Scanner {
    pub fn new() -> anyhow::Result<Self> {
        let worker = LatestWorker::new(|(path, signals): (PathBuf, Arc<Signals>)| scan(&path, &signals, LIMITS))?;
        Ok(Self { worker, signals: Arc::default() })
    }
    pub fn start(&mut self, path: PathBuf) {
        self.cancel();
        self.signals = Arc::default();
        self.worker.submit((path, self.signals.clone()));
    }
    pub fn progress(&self) -> Option<Progress> { self.signals.progress.try_lock().ok()?.take() }
    pub fn poll(&mut self) -> Option<anyhow::Result<Tree>> {
        if self.signals.canceled.load(Ordering::Relaxed) { None } else { self.worker.poll() }
    }
    pub fn cancel(&self) { self.signals.canceled.store(true, Ordering::Relaxed); }
}
impl Drop for Scanner { fn drop(&mut self) { self.cancel(); } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    fn analyze(path: &Path) -> Tree { scan(path, &Signals::default(), LIMITS).unwrap() }

    #[test]
    fn counts_hidden_and_opaque_files_once_and_never_follows_nested_links() {
        let dir = TestDir::new();
        let folder = dir.path().join(".資料");
        fs::create_dir(&folder).unwrap();
        let name = OsStr::from_bytes(b"file \xff");
        let file = folder.join(name);
        fs::write(&file, b"contents").unwrap();
        fs::hard_link(&file, folder.join("copy")).unwrap();
        symlink(dir.path(), folder.join("loop")).unwrap();
        symlink(&file, dir.path().join("alias")).unwrap();
        let tree = analyze(dir.path());
        assert_eq!(tree.node(0).sizes, Sizes { allocated: fs::metadata(&file).unwrap().blocks()*512, apparent: 8 });
        assert_eq!(tree.node(0).entries, 3);
        assert_eq!(tree.report.duplicates, 1);
        assert_eq!(tree.report.skipped, 2);
        let &[sub] = tree.children(0, Mode::Allocated) else { panic!("expected one directory"); };
        assert_eq!(tree.name(sub), ".資料");
        assert_eq!(tree.node(sub).entries, 2);
        let files = tree.children(sub, Mode::Apparent);
        assert!(files.iter().any(|&id| folder.join(tree.name(id)) == file));
        assert_eq!(tree.node(files[0]).sizes.apparent, 8);
        assert_eq!(tree.node(files[1]).kind, Kind::Duplicate);
        assert_eq!(tree.node(files[1]).sizes, Sizes::default());
    }

    #[test]
    fn sparse_files_change_order_and_equal_sizes_sort_by_original_name() {
        let dir = TestDir::new();
        fs::File::create(dir.path().join("sparse")).unwrap().set_len(1 << 27).unwrap();
        for name in ["z", "a"] { fs::write(dir.path().join(name), vec![1u8; 8192]).unwrap(); }
        let tree = analyze(dir.path());
        let order = |mode| tree.children(0, mode).iter().map(|&id| tree.name(id)).collect::<Vec<_>>();
        assert_eq!(order(Mode::Allocated), ["a", "z", "sparse"]);
        assert_eq!(order(Mode::Apparent), ["sparse", "a", "z"]);
        assert_eq!(tree.rank(0, tree.children(0, Mode::Apparent)[0], Mode::Allocated), Some(2));
        assert_eq!(tree.node(0).sizes.apparent, (1 << 27) + 16_384);
        assert!(!tree.node(0).incomplete);
    }

    #[test]
    fn exact_limit_is_complete_but_extra_entries_and_deeper_directories_are_reported() {
        let dir = TestDir::new();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        fs::write(dir.path().join("a/b/file"), b"12345").unwrap();
        let limited = |entries, depth| scan(dir.path(), &Signals::default(), Limits { entries, depth }).unwrap();
        assert!(!limited(3, 2).node(0).incomplete);
        let tree = limited(2, 2);
        assert_eq!(tree.node(0).entries, 2);
        assert!(tree.report.entry_limit && tree.node(0).incomplete);
        let tree = limited(3, 1);
        assert_eq!(tree.report.too_deep, 1);
        assert!(tree.node(0).incomplete);
        assert_eq!(tree.node(0).sizes.apparent, 0);
    }

    #[test]
    fn full_depth_limit_reads_level_128_but_reports_and_stops_at_the_next_folder() {
        let dir = TestDir::new();
        let deepest = dir.path().join("d/".repeat(128));
        fs::create_dir_all(deepest.join("deeper")).unwrap();
        fs::write(deepest.join("included"), b"yes").unwrap();
        fs::write(deepest.join("deeper/excluded"), b"no").unwrap();
        let tree = analyze(dir.path());
        assert_eq!((tree.report.too_deep, tree.node(0).sizes.apparent), (1, 3));
        assert!(tree.node(0).incomplete);
    }

    #[test]
    fn permission_failure_leaves_other_results_usable_and_marks_ancestors() {
        let dir = TestDir::new();
        let denied = dir.path().join("private");
        fs::create_dir(&denied).unwrap();
        fs::write(dir.path().join("readable"), b"hello").unwrap();
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_dir(&denied).is_ok() {
            // Root can bypass mode bits. Exercise the same scan as an unprivileged child.
            use std::os::unix::process::CommandExt;
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "runtime::files::disk_usage::tests::permission_failure_leaves_other_results_usable_and_marks_ancestors"])
                .uid(65534).gid(65534).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            return;
        }
        let tree = analyze(dir.path());
        assert_eq!(tree.report.unreadable, 1);
        assert!(tree.node(0).incomplete);
        assert_eq!(tree.node(0).sizes.apparent, 5);
        let blocked = tree.children(0, Mode::Apparent)[1];
        assert!(tree.node(blocked).incomplete);
        assert!(scan(&denied, &Signals::default(), LIMITS).is_err());
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn canceled_scan_stops_before_access_and_bad_roots_are_actionable() {
        let dir = TestDir::new();
        let signals = Signals::default();
        signals.canceled.store(true, Ordering::Relaxed);
        let missing = dir.path().join("does not exist");
        let error = scan(&missing, &signals, LIMITS).err().unwrap();
        assert!(error.to_string().contains("canceled"));
        let error = scan(&missing, &Signals::default(), LIMITS).err().unwrap();
        assert!(error.to_string().contains("does not exist"));
    }

    #[test]
    fn replacing_and_closing_scans_cancel_old_work_and_isolate_progress() {
        let dir = TestDir::new();
        fs::write(dir.path().join("data"), b"12345").unwrap();
        let mut scanner = Scanner::new().unwrap();
        scanner.start(dir.path().join("missing"));
        let old = scanner.signals.clone();
        scanner.start(dir.path().to_owned());
        assert!(old.canceled.load(Ordering::Relaxed));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(tree) = scanner.poll() {
                assert_eq!(tree.unwrap().node(0).sizes.apparent, 5);
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let progress = scanner.progress().unwrap();
        assert_eq!((progress.visited, progress.sizes.apparent, progress.current.as_path()), (1, 5, dir.path()));
        scanner.start(dir.path().to_owned());
        scanner.cancel();
        assert!(scanner.signals.canceled.load(Ordering::Relaxed));
        assert!(scanner.poll().is_none());
        scanner.start(dir.path().to_owned());
        let current = scanner.signals.clone();
        drop(scanner);
        assert!(current.canceled.load(Ordering::Relaxed));
    }
}
