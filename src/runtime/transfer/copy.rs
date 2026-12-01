use super::*;
use std::collections::{HashMap, HashSet};
use std::fs::{self, Metadata};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;

const MAX_ENTRIES:usize = 100_000;
const MAX_DEPTH:usize = 128;

pub(super) fn checked_listing(mut items:Vec<Item>) -> Result<Vec<Item>> {
    ensure!(items.len() <= MAX_ENTRIES,"Directory exceeds 100,000 entries");
    let mut names = HashSet::new();
    for item in &items {
        validate_name(&item.name)?;
        ensure!(names.insert(&item.name),"Ambiguous duplicate name in directory");
    }
    items.sort_unstable_by(|a,b| (a.kind != Kind::Directory).cmp(&(b.kind != Kind::Directory)).then_with(|| a.name.cmp(&b.name)));
    Ok(items)
}

fn kind(meta:&Metadata) -> Kind {
    if meta.is_dir() { Kind::Directory } else if meta.is_file() { Kind::File } else { Kind::Other }
}
pub(super) fn local_list(path:&Path,ctl:&Control) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    for entry in fs::read_dir(path)? {
        ctl.check()?;
        ensure!(items.len() < MAX_ENTRIES,"Directory exceeds 100,000 entries");
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        items.push(Item {name:entry.file_name(),kind:kind(&meta),size:meta.is_file().then_some(meta.len())});
    }
    Ok(items)
}
fn open_dir(path:&Path) -> Result<File> {
    Ok(File::options().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY).open(path)?)
}
fn pinned(dir:&File) -> PathBuf { PathBuf::from(format!("/proc/self/fd/{}",dir.as_raw_fd())) }
fn metadata(path:&Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None), Err(e) => Err(e.into()),
    }
}
fn identity(meta:&Metadata) -> (u64,u64,i64,i64) { (meta.dev(),meta.ino(),meta.ctime(),meta.ctime_nsec()) }
struct Batch<'a> {
    remote:&'a mut dyn Remote, ctl:&'a Control, from:Side, visited:usize, files:u64, skipped:u64, ancestors:Vec<String>,
}
pub(super) fn batch(from:Side,names:Vec<OsString>,target:Option<&CopyTarget>,local:&Path,remote_path:&Path,remote:&mut dyn Remote,ctl:&Control) -> Result<String> {
    ensure!(!names.is_empty() && names.len() <= 1_000, "Select between 1 and 1,000 entries");
    let mut selected = HashSet::new();
    for name in names { validate_name(&name)?; ensure!(selected.insert(name),"Duplicate selected name"); }
    let mut dir = open_dir(local)?;
    let mut remote_path = remote_path.to_owned();
    if let Some(CopyTarget::Directory(folder)) = target {
        validate_name(folder)?;
        match from {
            Side::Remote => dir = open_dir(&pinned(&dir).join(folder)).context("Cannot open the local drop folder")?,
            Side::Local => {
                let entries = checked_listing(remote.list(&remote_path,ctl)?)?;
                ensure!(entries.iter().any(|e| e.name == folder.as_os_str() && e.kind == Kind::Directory),"Remote drop folder changed. Refresh the destination");
                remote_path.push(folder);
            }
        }
    }
    let target_file = if let Some(CopyTarget::File(name)) = target {
        validate_name(name)?;
        ensure!(selected.len() == 1, "Multiple sources require a directory destination");
        Some(name.as_os_str())
    } else { None };
    let mut job = Batch { remote,ctl,from,visited:0,files:0,skipped:0,ancestors:Vec::new() };
    if let Err(e) = job.directory(dir,&remote_path,Some(&selected),0,None,target_file) {
        bail!("{e:#}. Completed {}, skipped {}.",file_count(job.files),job.skipped);
    }
    let bytes = ctl.shared.progress.lock().unwrap().bytes;
    Ok(format!("Copied {}, {}, skipped {}.",file_count(job.files),display_bytes(bytes),job.skipped))
}
impl Batch<'_> {
    fn directory(&mut self,dir:File,remote_dir:&Path,selected:Option<&HashSet<OsString>>,depth:usize,id:Option<&String>,target_file:Option<&OsStr>) -> Result<()> {
        self.ctl.check()?; ensure!(depth <= MAX_DEPTH, "Folder exceeds 128 levels");
        let here = pinned(&dir);
        let remote_items = checked_listing(self.remote.list(remote_dir,self.ctl)?)?;
        let ids = if self.from == Side::Remote { self.remote.directory_ids().cloned().unwrap_or_default() } else { HashMap::new() };
        let ancestor_count = self.ancestors.len();
        if let Some(current) = ids.get(OsStr::new(".")).or(id) {
            if self.ancestors.contains(current) { self.skipped += 1; return Ok(()); }
            self.ancestors.push(current.clone());
        }
        let (items,existing) = match self.from {
            Side::Local => (checked_listing(local_list(&here,self.ctl)?)?,remote_items),
            Side::Remote => (remote_items,Vec::new()),
        };
        let mut items = items;
        if let Some(selected) = selected {
            items.retain(|item| selected.contains(&item.name));
            ensure!(items.len() == selected.len(), "Selection changed. Refresh the source folder");
        }
        self.visited += items.len();
        ensure!(self.visited <= MAX_ENTRIES,"Selection exceeds 100,000 entries");
        let existing:HashMap<_,_> = existing.into_iter().map(|item| (item.name.clone(),item)).collect();
        for item in items {
            self.ctl.check()?;
            ensure!(target_file.is_none() || item.kind == Kind::File, "A file destination requires one regular source file");
            if item.kind == Kind::Other { self.skipped += 1; continue; }
            let name = target_file.unwrap_or(&item.name);
            let (local_name,remote_name) = match self.from {
                Side::Local => (item.name.as_os_str(),name),
                Side::Remote => (name,item.name.as_os_str()),
            };
            let local = here.join(local_name);
            let remote = remote_dir.join(remote_name);
            let local_meta = metadata(&local)?;
            let dest = match self.from {
                Side::Remote => local_meta.as_ref().map(kind), Side::Local => existing.get(remote_name).map(|entry|entry.kind),
            };
            if let Some(dest) = dest { ensure!(dest == item.kind, "Conflicting types at {}",name.to_string_lossy()); }
            if item.kind == Kind::Directory {
                let child_id = ids.get(&item.name);
                if child_id.is_some_and(|id| self.ancestors.contains(id)) { self.skipped += 1; continue; }
                ensure!(depth < MAX_DEPTH,"Folder exceeds 128 levels");
                match (self.from,dest) {
                    (Side::Remote,None) => fs::create_dir(&local)?,
                    (Side::Local,None) => self.remote.mkdir(&remote,self.ctl)?,
                    _ => {}
                }
                self.directory(open_dir(&local)?,&remote,None,depth+1,child_id,None)?;
                continue;
            }
            self.ctl.start_file(self.from,&item,self.files);
            self.copy_file(&local,&remote,&item,local_meta.as_ref())
                .with_context(|| format!("Destination {} may be incomplete",name.to_string_lossy()))?;
            self.files += 1;
            let mut p = self.ctl.shared.progress.lock().unwrap();
            if let Some(file) = &mut p.current { file.completed = self.files; p.dirty = true; }
        }
        self.ancestors.truncate(ancestor_count);
        Ok(())
    }
    fn copy_file(&mut self,local:&Path,remote:&Path,item:&Item,local_meta:Option<&Metadata>) -> Result<()> {
        match self.from {
            Side::Remote => {
                self.remote.download(remote,local,self.ctl)?;
                if let Some(size) = item.size {
                    ensure!(fs::symlink_metadata(local)?.len() == size,"Download length changed");
                }
            }
            Side::Local => {
                self.remote.upload(local,remote,self.ctl)?;
                ensure!(metadata(local)?.as_ref().map(identity) == local_meta.map(identity),"Source changed during upload");
            }
        }
        Ok(())
    }
}
