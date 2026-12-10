//! Root-owned machine store under `Layout::root`.
//!
//! `state.json` is world-readable (0644) so `status()` never needs elevation.
//! Snapshots live in `identity/` (0700) and are swapped as a whole directory so
//! an interrupted write never yields a half-written runnable identity. Symlinks
//! inside the store are refused rather than followed.

use crate::Layout;
use crate::policy::{Machine, OWNER_FILE, SnapshotFile, State, validate_snapshot, view};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static STORE_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn denied(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

fn ensure_dir(path: &Path, mode: u32) -> io::Result<()> {
    if path.exists() {
        let meta = std::fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(denied("pre-login store path is not a directory"));
        }
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
        return Ok(());
    }
    std::fs::DirBuilder::new().recursive(true).mode(mode).create(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// Root-owned directories needed by both the claim executor and the worker.
pub fn ensure_machine_dirs(layout: &Layout) -> io::Result<()> {
    ensure_dir(&layout.root, 0o755)?;
    ensure_dir(&layout.work_dir(), 0o700)?;
    ensure_dir(&layout.logs_dir(), 0o700)
}

fn read_bounded(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(denied("unexpected entry in pre-login store"));
    }
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "pre-login file too large"));
    }
    Ok(bytes)
}

fn write_new(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

fn remove_flat(path: &Path) -> io::Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(denied("unexpected entry in pre-login store"));
    }
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() || kind.is_dir() {
            return Err(denied("unexpected entry in pre-login store"));
        }
        std::fs::remove_file(entry.path())?;
    }
    std::fs::remove_dir(path)
}

pub fn read_state(layout: &Layout) -> io::Result<Machine> {
    let path = layout.state_file();
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Machine::default()),
        Err(error) => return Err(error),
    };
    if bytes.len() > 4096 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "pre-login state too large"));
    }
    let machine: Machine = serde_json::from_slice(&bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("pre-login state: {e}")))?;
    if machine.enabled && machine.owner_uid.is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "enabled pre-login state has no owner",
        ));
    }
    Ok(machine)
}

pub fn write_state(layout: &Layout, machine: &Machine) -> io::Result<()> {
    if machine.enabled && machine.owner_uid.is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "enabled state needs an owner",
        ));
    }
    ensure_dir(&layout.root, 0o755)?;
    let bytes = serde_json::to_vec(machine).map_err(io::Error::other)?;
    oink_foundation::storage::atomic_write(&layout.state_file(), &bytes)?;
    std::fs::set_permissions(layout.state_file(), std::fs::Permissions::from_mode(0o644))
}

fn parse_owner(bytes: &[u8]) -> io::Result<Option<u32>> {
    let text = std::str::from_utf8(bytes).map_err(|_| denied("invalid snapshot owner"))?;
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<u32>()
        .map(Some)
        .map_err(|_| denied("invalid snapshot owner"))
}

pub fn snapshot_owner(layout: &Layout) -> io::Result<Option<u32>> {
    let dir = layout.identity_dir();
    if !dir.exists() {
        return Ok(None);
    }
    for file in SnapshotFile::ALL.into_iter().filter(|f| f.required()) {
        match std::fs::symlink_metadata(dir.join(file.name())) {
            Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
            Ok(_) => return Err(denied("unexpected entry in pre-login snapshot")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
    }
    match read_bounded(&dir.join(OWNER_FILE), 64) {
        Ok(bytes) => parse_owner(&bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn stage_dir(root: &Path, label: &str) -> io::Result<PathBuf> {
    let path = root.join(format!("{label}.{}", std::process::id()));
    remove_flat(&path)?;
    ensure_dir(&path, 0o700)?;
    Ok(path)
}

pub fn write_snapshot(layout: &Layout, owner_uid: u32, files: &[(SnapshotFile, Vec<u8>)]) -> io::Result<()> {
    validate_snapshot(files)?;
    let _guard = lock();
    ensure_dir(&layout.root, 0o755)?;
    let next = stage_dir(&layout.root, "identity.new")?;
    for (file, bytes) in files {
        write_new(&next.join(file.name()), bytes, 0o600)?;
    }
    write_new(&next.join(OWNER_FILE), owner_uid.to_string().as_bytes(), 0o600)?;
    let current = layout.identity_dir();
    let old = stage_dir(&layout.root, "identity.old")?;
    if current.exists() {
        std::fs::rename(&current, &old)?;
    }
    std::fs::rename(&next, &current)?;
    remove_flat(&old)
}

pub fn delete_snapshot(layout: &Layout) -> io::Result<()> {
    let _guard = lock();
    if !layout.root.exists() {
        return Ok(());
    }
    remove_flat(&layout.identity_dir())?;
    remove_flat(&stage_dir_path(layout, "identity.new"))?;
    remove_flat(&stage_dir_path(layout, "identity.old"))
}

fn stage_dir_path(layout: &Layout, label: &str) -> PathBuf {
    layout.root.join(format!("{label}.{}", std::process::id()))
}

pub fn status(layout: &Layout, caller_uid: u32) -> io::Result<State> {
    let machine = read_state(layout)?;
    let snapshot = match ready(layout) {
        Ok(owner) => owner.is_some(),
        // 非 root 调用者无权进入 0700 的 identity/（EACCES）：状态视图降级为
        // 「无快照」；enabled/owner 仍来自 0644 的 state.json。
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => false,
        Err(error) => return Err(error),
    };
    Ok(view(&machine, snapshot, caller_uid))
}

/// Return the admitted owner when the machine marker and complete snapshot agree.
pub fn ready(layout: &Layout) -> io::Result<Option<u32>> {
    let machine = read_state(layout)?;
    if !machine.enabled {
        return Ok(None);
    }
    let Some(owner) = machine.owner_uid else {
        return Ok(None);
    };
    Ok(snapshot_owner(layout)?
        .filter(|snapshot_owner| *snapshot_owner == owner)
        .map(|_| owner))
}

/// Claim `caller_uid` as the machine owner (already authorized by polkit).
/// Replacing another owner's identity discards their snapshot.
pub fn claim(layout: &Layout, caller_uid: u32) -> io::Result<State> {
    let previous = match read_state(layout) {
        Ok(machine) => machine,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            tracing::warn!(%error, "replacing corrupt pre-login state on claim");
            delete_snapshot(layout)?;
            Machine::default()
        }
        Err(error) => return Err(error),
    };
    if previous.owner_uid != Some(caller_uid) {
        delete_snapshot(layout)?;
    }
    let machine = Machine {
        enabled: true,
        owner_uid: Some(caller_uid),
    };
    write_state(layout, &machine)?;
    let snapshot = ready(layout)?.is_some();
    Ok(view(&machine, snapshot, caller_uid))
}

/// Owner-only release: disables the marker before deleting the snapshot so a
/// failed delete never leaves a runnable identity.
pub fn release(layout: &Layout, caller_uid: u32) -> io::Result<State> {
    let machine = read_state(layout)?;
    if machine.owner_uid != Some(caller_uid) {
        return Ok(view(&machine, ready(layout)?.is_some(), caller_uid));
    }
    write_state(layout, &Machine::default())?;
    delete_snapshot(layout)?;
    Ok(view(&Machine::default(), false, caller_uid))
}

/// Owner-only snapshot push; the private key never enters the store otherwise.
pub fn push(layout: &Layout, caller_uid: u32, files: &[(SnapshotFile, Vec<u8>)]) -> io::Result<State> {
    let machine = read_state(layout)?;
    if !machine.enabled || machine.owner_uid != Some(caller_uid) {
        return Err(denied("the caller does not own the pre-login identity"));
    }
    write_snapshot(layout, caller_uid, files)?;
    Ok(view(&machine, true, caller_uid))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Layout) {
        let temp = tempfile::tempdir().unwrap();
        let layout = Layout {
            root: temp.path().join("lib/oink"),
            run_dir: temp.path().join("run/oink"),
            binary_dir: temp.path().join("opt/oink"),
        };
        (temp, layout)
    }

    fn files(seed: u8) -> Vec<(SnapshotFile, Vec<u8>)> {
        vec![
            (SnapshotFile::DeviceKey, vec![seed; 32]),
            (SnapshotFile::GroupState, b"{}".to_vec()),
        ]
    }

    #[test]
    fn missing_state_is_off_and_status_never_needs_root() {
        let (_temp, layout) = fixture();
        let state = status(&layout, 1000).unwrap();
        assert!(!state.enabled);
        assert_eq!(state.owner, crate::OwnerView::None);
        assert!(!layout.root.exists(), "status must not create directories");
    }

    #[test]
    fn claim_snapshot_and_release_roundtrip_with_strict_modes() {
        let (_temp, layout) = fixture();
        let state = claim(&layout, 1000).unwrap();
        assert!(state.enabled);
        assert!(!state.snapshot);
        assert!(ready(&layout).unwrap().is_none());

        push(&layout, 1000, &files(1)).unwrap();
        let mode = std::fs::metadata(layout.identity_dir()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let key_mode = std::fs::metadata(layout.identity_dir().join("device.key"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(key_mode, 0o600);
        assert_eq!(ready(&layout).unwrap(), Some(1000));

        assert_eq!(status(&layout, 1001).unwrap().owner, crate::OwnerView::Other);
        // A non-owner release is a no-op.
        release(&layout, 1001).unwrap();
        assert_eq!(ready(&layout).unwrap(), Some(1000));
        let refused = push(&layout, 1001, &files(9));
        assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::PermissionDenied);

        release(&layout, 1000).unwrap();
        assert!(ready(&layout).unwrap().is_none());
        assert!(!layout.identity_dir().exists());
    }

    #[test]
    fn replacing_owner_discards_previous_identity() {
        let (_temp, layout) = fixture();
        claim(&layout, 1000).unwrap();
        push(&layout, 1000, &files(1)).unwrap();
        claim(&layout, 1001).unwrap();
        assert!(
            ready(&layout).unwrap().is_none(),
            "1000's snapshot must not run as 1001"
        );
        assert!(push(&layout, 1000, &files(1)).is_err());
        claim(&layout, 1001).unwrap();
        assert!(
            ready(&layout).unwrap().is_none(),
            "the different-owner claim already discarded 1000's snapshot"
        );
    }

    #[test]
    fn status_degrades_when_the_caller_cannot_read_the_identity() {
        let (_temp, layout) = fixture();
        claim(&layout, 1000).unwrap();
        push(&layout, 1000, &files(1)).unwrap();
        let key = layout.identity_dir().join("device.key");
        std::fs::remove_file(&key).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", &key).unwrap();
        let state = status(&layout, 1000).unwrap();
        assert!(state.enabled);
        assert_eq!(state.owner, crate::OwnerView::Caller);
        assert!(!state.snapshot, "PermissionDenied degrades to no snapshot");
        assert!(
            ready(&layout).is_err(),
            "the root view still rejects the corrupt snapshot"
        );
    }

    #[test]
    fn corrupt_state_or_symlink_entries_fail_closed() {
        let (_temp, layout) = fixture();
        ensure_dir(&layout.root, 0o755).unwrap();
        std::fs::write(layout.state_file(), b"{not json").unwrap();
        assert!(read_state(&layout).is_err());

        claim(&layout, 1000).unwrap();
        push(&layout, 1000, &files(1)).unwrap();
        let key = layout.identity_dir().join("device.key");
        std::fs::remove_file(&key).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", &key).unwrap();
        assert!(snapshot_owner(&layout).is_err());
        assert!(delete_snapshot(&layout).is_err(), "symlink inside snapshot refused");
    }
}
