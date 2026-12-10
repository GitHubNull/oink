//! Windows machine layer (`OinkInput` launch pipe) and `--prelogin` worker.
use super::*;
use oink_winsvc::{OwnerView, SnapshotFile, prelogin};

#[derive(Clone)]
pub(super) struct Service(pub(super) Node);
impl Default for Service {
    fn default() -> Self {
        unreachable!("Windows snapshot export always carries its Node")
    }
}

impl MachineLayer for Service {
    fn status(&self) -> Result<PreloginState, PreloginProblem> {
        state_view(prelogin::status())
    }
    fn claim(&self) -> Result<PreloginState, PreloginProblem> {
        match prelogin::elevate_claim() {
            prelogin::Elevation::Approved => {
                self.identity_changed();
                tracing::info!("pre-login identity claimed for this user");
                self.status()
            }
            prelogin::Elevation::Declined => Err(PreloginProblem::ElevationDeclined),
            prelogin::Elevation::Failed => Err(PreloginProblem::ServiceUnavailable),
        }
    }
    fn release(&self) -> Result<PreloginState, PreloginProblem> {
        let result = prelogin::release();
        self.identity_changed();
        state_view(result)
    }
}

impl IntoMachineState for prelogin::State {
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

impl SnapshotStore for Service {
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
        prelogin::push_snapshot(files.to_vec()).map(|state| state.snapshot)
    }
}

pub(super) fn run() -> u8 {
    worker::run_platform()
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn snapshot_names_match_the_owners_files() {
        use oink_winsvc::SnapshotFile;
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
        use super::{Service, collect};
        let directory = tempfile::tempdir().unwrap();
        assert!(collect::<Service>(directory.path()).is_err());
        std::fs::write(directory.path().join("device.key"), [3; 32]).unwrap();
        std::fs::write(directory.path().join("group-state.json"), b"{}").unwrap();
        let files = collect::<Service>(directory.path()).unwrap();
        assert_eq!(files.len(), 2);
        std::fs::write(directory.path().join("addresses.json"), b"[]").unwrap();
        assert_eq!(collect::<Service>(directory.path()).unwrap().len(), 3);
    }
}
