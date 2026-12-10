//! Linux machine layer (`oink-prelogin.service` unix socket + polkit claim).
use super::*;
use oink_linsvc::{Elevation, Frame, Layout, OwnerView, SnapshotFile, State, elevate_claim, exchange};

#[derive(Clone)]
pub(super) struct Machine(pub(super) Node);
impl Default for Machine {
    fn default() -> Self {
        unreachable!("Linux snapshot export always carries its Node")
    }
}

fn block_on<T>(future: impl std::future::Future<Output = std::io::Result<T>>) -> std::io::Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(future)
}

fn socket() -> std::path::PathBuf {
    Layout::system().socket_path()
}

fn reply_state(frame: std::io::Result<Frame>) -> std::io::Result<State> {
    match frame? {
        Frame::State {
            enabled,
            owner,
            snapshot,
        } => Ok(State {
            enabled,
            owner,
            snapshot,
        }),
        Frame::Failed { error } => Err(std::io::Error::new(
            if error.contains("does not own") {
                std::io::ErrorKind::PermissionDenied
            } else {
                std::io::ErrorKind::Other
            },
            error,
        )),
        _ => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "unexpected pre-login socket reply",
        )),
    }
}

impl MachineLayer for Machine {
    fn status(&self) -> Result<PreloginState, PreloginProblem> {
        // SAFETY: read-only credential query.
        let caller = unsafe { libc::geteuid() };
        state_view(oink_linsvc::status(&Layout::system(), caller))
    }

    fn claim(&self) -> Result<PreloginState, PreloginProblem> {
        let agent = Layout::system().agent_exe();
        match elevate_claim(&agent) {
            Elevation::Approved => {
                self.identity_changed();
                tracing::info!("pre-login identity claimed for this user");
                self.status()
            }
            Elevation::Declined => Err(PreloginProblem::ElevationDeclined),
            Elevation::Failed => Err(PreloginProblem::ServiceUnavailable),
        }
    }

    fn release(&self) -> Result<PreloginState, PreloginProblem> {
        let result = reply_state(block_on(exchange(&socket(), &Frame::Release)));
        self.identity_changed();
        state_view(result)
    }

    fn wayland_only(&self) -> bool {
        oink_linsvc::wayland_only(std::path::Path::new("/proc"))
    }
}

impl IntoMachineState for State {
    fn enabled(&self) -> bool {
        self.enabled
    }
    fn owner_is_caller(&self) -> Option<bool> {
        match self.owner {
            OwnerView::Caller => Some(true),
            OwnerView::Other => Some(false),
            OwnerView::None => None,
        }
    }
}

impl SnapshotStore for Machine {
    type File = SnapshotFile;
    const ALL: [Self::File; 5] = SnapshotFile::ALL;
    fn file_name(file: Self::File) -> &'static str {
        file.name()
    }
    fn max_bytes(file: Self::File) -> usize {
        file.max_bytes()
    }
    fn required(file: Self::File) -> bool {
        file.required()
    }
    fn identity_changed(&self) {
        if let Some(wake) = self.0.inner.prelogin_export.get() {
            wake.generation.fetch_add(1, Ordering::Relaxed);
            wake.wake.notify_one();
        }
    }
    fn push_snapshot(&self, files: &[(Self::File, Vec<u8>)]) -> std::io::Result<bool> {
        reply_state(block_on(exchange(
            &socket(),
            &Frame::Snapshot { files: files.to_vec() },
        )))
        .map(|state| state.snapshot)
    }
}

pub fn run() -> u8 {
    worker::run_platform()
}

#[cfg(test)]
mod tests {
    #[test]
    fn snapshot_names_match_the_owners_files() {
        use oink_linsvc::SnapshotFile;
        assert_eq!(
            SnapshotFile::GroupState.name(),
            crate::config_module::group_store::STATE_FILE
        );
        assert_eq!(SnapshotFile::Settings.name(), crate::config::SETTINGS_FILE);
        assert_eq!(
            SnapshotFile::Addresses.name(),
            crate::config_module::local_records::ADDRESSES_FILE
        );
        assert_eq!(
            SnapshotFile::DetachedScreens.name(),
            crate::config_module::detached::DETACHED_FILE
        );
    }

    #[test]
    fn collect_requires_identity_and_group_state_but_not_records() {
        use super::{Machine, collect};
        let directory = tempfile::tempdir().unwrap();
        assert!(collect::<Machine>(directory.path()).is_err());
        std::fs::write(directory.path().join("device.key"), [3; 32]).unwrap();
        std::fs::write(directory.path().join("group-state.json"), b"{}").unwrap();
        let files = collect::<Machine>(directory.path()).unwrap();
        assert_eq!(files.len(), 2);
        std::fs::write(directory.path().join("addresses.json"), b"[]").unwrap();
        assert_eq!(collect::<Machine>(directory.path()).unwrap().len(), 3);
    }
}
