//! Linux machine-level pre-login store, socket protocol and supervision.
//!
//! Linux counterpart of `oink-winsvc`'s pre-login layer (design:
//! `doc/design/linux-prelogin.md`):
//! - `state.json` (0644, root-owned): `{enabled, owner_uid}` — world-readable so
//!   any user can query status without privilege; it holds no secrets.
//! - `identity/` (0700, root-owned): the owner's exported snapshot, replaced
//!   atomically as a whole directory. Only the owning uid may push or release.
//! - `work/` (0700, root-owned): the pre-login backend's working copy, recreated
//!   from the snapshot on every start and never copied back.
//! - `/run/oink/prelogin.sock` (0666): local socket authenticated with
//!   `SO_PEERCRED`. Root never reads or writes a user's home directory.

// The crate is a Linux system service; it exists as an empty crate on other
// platforms so the workspace still builds.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
mod claim;
mod policy;
#[cfg(target_os = "linux")]
mod session;
mod store;
#[cfg(target_os = "linux")]
mod supervisor;
mod wire;
#[cfg(target_os = "linux")]
mod worker;
#[cfg(target_os = "linux")]
mod xserver;

pub use policy::{MAX_SNAPSHOT_BYTES, Machine, OwnerView, SnapshotFile, State, validate_snapshot};
pub use store::{claim, delete_snapshot, push, read_state, ready, release, status, write_snapshot, write_state};
pub use wire::{Frame, MAX_FRAME, exchange, read_frame, write_frame};

#[cfg(target_os = "linux")]
pub use claim::{Elevation, claim_command, claim_for, elevate_claim, run_claim};
#[cfg(target_os = "linux")]
pub use supervisor::{run, run_until};
#[cfg(target_os = "linux")]
pub use worker::{prepare_work, roots, verify_entry};
#[cfg(target_os = "linux")]
pub use xserver::wayland_only;

pub const UNIT_NAME: &str = "oink-prelogin.service";
pub const CLAIM_ACTION: &str = "com.hachiwii.oink.prelogin-claim";
pub const BACKEND_BIN: &str = "oink-backend";
pub const AGENT_BIN: &str = "oink-agent";
pub const PRELOGIN_TOKEN: &str = "OINK_PRELOGIN";

/// Filesystem locations owned by root. `system()` is the packaged layout;
/// tests point every root at a temporary directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub root: PathBuf,
    pub run_dir: PathBuf,
    pub binary_dir: PathBuf,
}

impl Layout {
    pub fn system() -> Self {
        Self {
            root: PathBuf::from("/var/lib/oink"),
            run_dir: PathBuf::from("/run/oink"),
            binary_dir: PathBuf::from("/opt/oink"),
        }
    }
    pub fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }
    pub fn identity_dir(&self) -> PathBuf {
        self.root.join("identity")
    }
    pub fn work_dir(&self) -> PathBuf {
        self.root.join("work")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("Logs")
    }
    pub fn socket_path(&self) -> PathBuf {
        self.run_dir.join("prelogin.sock")
    }
    pub fn agent_exe(&self) -> PathBuf {
        self.binary_dir.join(AGENT_BIN)
    }
    pub fn backend_exe(&self) -> PathBuf {
        self.binary_dir.join(BACKEND_BIN)
    }
}

/// Marker written by the deb into `/opt/oink/installed.json`. Development trees
/// never enable the machine layer.
pub fn packaged_install(binary_dir: &Path) -> bool {
    binary_dir.join("installed.json").is_file()
        && binary_dir.join("oink").is_file()
        && Path::new("/run/systemd/system").is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_layout_keeps_every_path_under_its_root() {
        let layout = Layout::system();
        assert_eq!(layout.root, PathBuf::from("/var/lib/oink"));
        for path in [
            layout.state_file(),
            layout.identity_dir(),
            layout.work_dir(),
            layout.logs_dir(),
            layout.socket_path(),
            layout.agent_exe(),
            layout.backend_exe(),
        ] {
            assert!(path.is_absolute());
        }
        assert_eq!(layout.identity_dir().parent(), Some(layout.root.as_path()));
    }
}
