//! Pre-login worker entry checks and one-way working-copy preparation.
//!
//! Runs inside `oink-backend --prelogin` before any storage is opened. The
//! supervisor injects `OINK_PRELOGIN=1`, `DISPLAY` and `XAUTHORITY`; the worker
//! pins machine-level storage roots and recreates `work/` from `identity/`.
//! Nothing is ever copied back to `identity/` or any user's home.

use crate::{Layout, PRELOGIN_TOKEN, SnapshotFile, store};
use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Roots {
    pub data: PathBuf,
    pub cache: PathBuf,
    pub logs: PathBuf,
}

pub fn roots(layout: &Layout) -> Roots {
    Roots {
        data: layout.work_dir(),
        cache: layout.work_dir().join("Cache"),
        logs: layout.logs_dir(),
    }
}

#[derive(Debug)]
pub struct Entry {
    pub owner_uid: u32,
    pub display: String,
}

pub fn verify_entry(layout: &Layout) -> io::Result<Entry> {
    // SAFETY: read-only credential query.
    if unsafe { libc::geteuid() } != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "pre-login backend must run as root",
        ));
    }
    if std::env::var(PRELOGIN_TOKEN).as_deref() != Ok("1") {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "pre-login backend requires the supervisor launch token",
        ));
    }
    let display = std::env::var("DISPLAY")
        .ok()
        .filter(|d| d.starts_with(':'))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "pre-login DISPLAY is missing"))?;
    if std::env::var_os("XAUTHORITY").is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "pre-login XAUTHORITY is missing",
        ));
    }
    let owner_uid = store::ready(layout)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "pre-login identity is not ready"))?;
    Ok(Entry { owner_uid, display })
}

pub fn prepare_work(layout: &Layout) -> io::Result<Roots> {
    store::ready(layout)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "pre-login snapshot is missing"))?;
    store::ensure_machine_dirs(layout)?;
    let work = layout.work_dir();
    if work.exists() {
        std::fs::remove_dir_all(&work)?;
    }
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&work)?;
    let source = layout.identity_dir();
    for file in SnapshotFile::ALL {
        let src = source.join(file.name());
        match std::fs::symlink_metadata(&src) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "unexpected entry in pre-login snapshot",
                    ));
                }
                std::fs::copy(&src, work.join(file.name()))?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && !file.required() => {}
            Err(error) => return Err(error),
        }
    }
    Ok(roots(layout))
}
