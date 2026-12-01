//! Bounded reads and atomic replacement for desktop-owned state files.
use anyhow::{Context, Result, ensure};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) fn read(path: &Path, limit: u64) -> Result<Option<String>> {
    let file = match OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Cannot read state file"),
    };
    let metadata = file.metadata()?;
    ensure!(metadata.is_file() && metadata.uid() == unsafe { libc::geteuid() },"State file must be an owned regular file");
    ensure!(metadata.len() <= limit,"State file is too large");
    let mut text = String::new(); file.take(limit+1).read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= limit,"State file is too large");
    Ok(Some(text))
}

pub(super) fn write(path: &Path, text: &str) -> Result<()> {
    let parent = path.parent().context("State file has no parent directory")?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
    let directory = OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(parent)?;
    ensure!(directory.metadata()?.uid() == unsafe { libc::geteuid() },"State directory must belong to the current user");
    match fs::symlink_metadata(path) {
        Ok(metadata) => ensure!(metadata.is_file() && metadata.uid() == unsafe { libc::geteuid() },"State file must be an owned regular file"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
        Err(error) => return Err(error.into()),
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temporary = parent.join(format!(".desktop-state-{}-{}.tmp",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temporary)?;
    let result = (|| -> Result<()> {
        file.write_all(text.as_bytes())?; file.sync_all()?;
        fs::rename(&temporary,path)?; directory.sync_all()?;
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result.context("Cannot save state file")
}
