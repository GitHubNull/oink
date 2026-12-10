//! Pre-login availability: the user backend's machine-level launch at login and
//! its identity snapshot export, and the pre-login worker entry.
//!
//! - Launch at login has two layers ([`oink_autostart::set_enabled`]). The
//!   machine layer here talks to `OinkInput` over the launch pipe (Windows) or
//!   to `oink-prelogin.service` over an authenticated unix socket (Linux).
//! - While this user owns the machine identity, the backend exports `device.key`,
//!   the group state and the routing records after group changes, settings edits
//!   and at normal exit. Non-owners are rejected.
//! - `--prelogin` runs [`worker::run`]: entry checks, a fresh working copy of
//!   the snapshot, machine-level roots, then the [`crate::node::Profile::Prelogin`]
//!   Node without IPC, tray or UI.
use crate::node::Node;
use oink_autostart::{MachineLayer, NoMachineLayer};
#[cfg(any(windows, target_os = "linux"))]
use oink_autostart::{PreloginProblem, PreloginState};
#[cfg(any(windows, target_os = "linux"))]
use std::path::Path;
#[cfg(any(windows, target_os = "linux"))]
use std::sync::Arc;
#[cfg(any(windows, target_os = "linux"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(any(windows, target_os = "linux"))]
use std::time::Duration;

#[cfg(target_os = "linux")]
#[doc(hidden)]
pub mod linux;
#[cfg(windows)]
mod windows;
#[cfg(any(windows, target_os = "linux"))]
mod worker;

#[cfg(target_os = "linux")]
pub use linux::run;

pub(crate) struct ExportTrigger {
    wake: tokio::sync::Notify,
    #[cfg(any(windows, target_os = "linux"))]
    generation: AtomicU64,
    #[cfg(any(windows, target_os = "linux"))]
    flush: Arc<dyn Fn(&Path) + Send + Sync>,
}

impl Default for ExportTrigger {
    fn default() -> Self {
        Self {
            wake: tokio::sync::Notify::new(),
            #[cfg(any(windows, target_os = "linux"))]
            generation: AtomicU64::new(0),
            #[cfg(any(windows, target_os = "linux"))]
            flush: Arc::new(|_| {}),
        }
    }
}

#[derive(Default)]
struct Exported<T> {
    last: Option<(u64, T)>,
}

impl<T: PartialEq> Exported<T> {
    fn export(
        &mut self,
        generation: u64,
        snapshot: T,
        push: impl FnOnce(&T) -> std::io::Result<bool>,
    ) -> std::io::Result<()> {
        // ConfigChange also includes periodic live Facts/Members refreshes. They
        // are hints to inspect the files, not evidence of a durable snapshot edit.
        if self
            .last
            .as_ref()
            .is_some_and(|(previous, files)| *previous == generation && *files == snapshot)
        {
            return Ok(());
        }
        // A failed exchange may have replaced the service snapshot before its
        // reply was lost. Do not trust an earlier success after such an attempt.
        self.last = None;
        if push(&snapshot)? {
            self.last = Some((generation, snapshot));
        }
        Ok(())
    }
}

/// The machine layer for this backend: the service on a protected Windows or
/// packaged Linux install, nothing elsewhere (macOS, development builds, tests).
pub(crate) fn machine_layer(node: &Node) -> Box<dyn MachineLayer> {
    #[cfg(windows)]
    if node.native_services_enabled() && oink_winsvc::client::service_installation().unwrap_or(false) {
        return Box::new(windows::Service(node.clone()));
    }
    #[cfg(target_os = "linux")]
    if node.native_services_enabled() && oink_linsvc::packaged_install(&oink_linsvc::Layout::system().binary_dir) {
        return Box::new(linux::Machine(node.clone()));
    }
    let _ = node;
    Box::new(NoMachineLayer)
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) fn state_view(
    state: Result<impl IntoMachineState, std::io::Error>,
) -> Result<PreloginState, PreloginProblem> {
    match state {
        Ok(state) if !state.enabled() => Ok(PreloginState::Off),
        Ok(state) => Ok(match state.owner_is_caller() {
            Some(true) => PreloginState::Enabled,
            Some(false) => PreloginState::OtherUser,
            None => PreloginState::Off,
        }),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            tracing::warn!(%error, "pre-login request rejected");
            Err(PreloginProblem::Rejected)
        }
        Err(error) => {
            tracing::warn!(%error, "pre-login service unavailable");
            Err(PreloginProblem::ServiceUnavailable)
        }
    }
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) trait IntoMachineState {
    fn enabled(&self) -> bool;
    fn owner_is_caller(&self) -> Option<bool>;
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) trait SnapshotStore: MachineLayer + Clone + Send + Sync + 'static {
    type File: Copy + PartialEq + Send + 'static;
    const ALL: [Self::File; 5];
    fn file_name(file: Self::File) -> &'static str;
    fn max_bytes(file: Self::File) -> usize;
    fn required(file: Self::File) -> bool;
    fn identity_changed(&self);
    fn push_snapshot(&self, files: &[(Self::File, Vec<u8>)]) -> std::io::Result<bool>;
}

#[cfg(any(windows, target_os = "linux"))]
fn enabled<S: SnapshotStore>(store: &S) -> std::io::Result<bool> {
    match store.status() {
        Ok(PreloginState::Enabled) => Ok(true),
        Ok(_) => Ok(false),
        Err(error) => Err(std::io::Error::other(format!("{error:?}"))),
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn collect<S: SnapshotStore>(directory: &Path) -> std::io::Result<Vec<(S::File, Vec<u8>)>> {
    use std::io::Read;
    let mut files = Vec::new();
    for file in S::ALL {
        match std::fs::File::open(directory.join(S::file_name(file))) {
            Ok(handle) => {
                let mut bytes = Vec::new();
                handle.take(S::max_bytes(file) as u64 + 1).read_to_end(&mut bytes)?;
                if bytes.len() > S::max_bytes(file) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("{} exceeds the pre-login snapshot limit", S::file_name(file)),
                    ));
                }
                files.push((file, bytes));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !S::required(file) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(files)
}

#[cfg(any(windows, target_os = "linux"))]
fn export<S: SnapshotStore>(store: &S, directory: &Path) {
    let result = collect::<S>(directory).and_then(|files| {
        if !enabled(store)? {
            return Ok(false);
        }
        store.push_snapshot(&files)
    });
    match result {
        Ok(true) => tracing::info!("pre-login snapshot exported"),
        Ok(false) => {}
        Err(error) => tracing::warn!(%error, "pre-login snapshot export failed"),
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn exit_flush<S: SnapshotStore>(store: S) -> Arc<dyn Fn(&Path) + Send + Sync> {
    Arc::new(move |directory| export(&store, directory))
}

#[cfg(any(windows, target_os = "linux"))]
fn start_export<S: SnapshotStore>(node: &Node, store: S) -> tokio::task::JoinHandle<()> {
    let wake = Arc::new(ExportTrigger {
        wake: tokio::sync::Notify::new(),
        generation: AtomicU64::new(0),
        flush: exit_flush(store.clone()),
    });
    let _ = node.inner.prelogin_export.set(wake.clone());
    let directory = node.data_dir().to_owned();
    let mut stop = node.stop_receiver();
    // A claim has no snapshot yet: export once at start.
    wake.wake.notify_one();
    tokio::spawn(async move {
        let mut exported = Exported::default();
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                () = wake.wake.notified() => {}
            }
            // Coalesce a burst of edits (pairing, merge, layout drags).
            tokio::select! {
                _ = stop.changed() => break,
                () = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
            let directory = directory.clone();
            let generation = wake.generation.load(Ordering::Relaxed);
            let store = store.clone();
            exported = tokio::task::spawn_blocking(move || {
                let result = collect::<S>(&directory).and_then(|files| {
                    exported.export(generation, files, |files| {
                        if !enabled(&store)? {
                            return Ok(false);
                        }
                        store.push_snapshot(files)
                    })
                });
                if let Err(error) = result {
                    tracing::warn!(%error, "pre-login snapshot export failed");
                }
                exported
            })
            .await
            .expect("pre-login export worker panicked");
        }
    })
}

impl Node {
    /// Group, layout or settings changed: refresh the exported snapshot (debounced).
    pub(crate) fn prelogin_changed(&self) {
        if let Some(wake) = self.inner.prelogin_export.get() {
            wake.wake.notify_one();
        }
    }

    pub(crate) fn start_prelogin_export(&self) -> Option<tokio::task::JoinHandle<()>> {
        #[cfg(windows)]
        if self.inner.profile == crate::node::Profile::User
            && self.native_services_enabled()
            && oink_winsvc::client::service_installation().unwrap_or(false)
        {
            return Some(start_export(self, windows::Service(self.clone())));
        }
        #[cfg(target_os = "linux")]
        if self.inner.profile == crate::node::Profile::User
            && self.native_services_enabled()
            && oink_linsvc::packaged_install(&oink_linsvc::Layout::system().binary_dir)
        {
            return Some(start_export(self, linux::Machine(self.clone())));
        }
        None
    }

    /// Final export at normal exit, bounded so quitting never waits on the service.
    pub(crate) async fn prelogin_export_on_exit(&self) {
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(trigger) = self.inner.prelogin_export.get() {
            let directory = self.data_dir().to_owned();
            let flush = Arc::clone(&trigger.flush);
            let push = tokio::task::spawn_blocking(move || flush(&directory));
            match tokio::time::timeout(Duration::from_secs(2), push).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::warn!(%error, "pre-login snapshot export at exit failed"),
                Err(_) => tracing::warn!("pre-login snapshot export at exit timed out"),
            }
        }
    }
}

#[cfg(test)]
mod export_tests {
    use super::Exported;
    use std::{cell::Cell, io};

    #[test]
    fn repeated_config_notifications_export_only_changed_snapshot_bytes() {
        let mut exported = Exported::default();
        let calls = Cell::new(0);
        let push = |_: &_| {
            calls.set(calls.get() + 1);
            Ok(true)
        };
        let files = vec![("device.key", vec![3; 32]), ("settings.json", b"{}".to_vec())];
        exported.export(0, files.clone(), push).unwrap();
        for _ in 0..20 {
            exported.export(0, files.clone(), push).unwrap();
        }
        assert_eq!(calls.get(), 1);
        let mut changed = files.clone();
        changed[1].1 = b"{\"keyboard\":true}".to_vec();
        exported.export(0, changed.clone(), push).unwrap();
        exported.export(0, changed, push).unwrap();
        assert_eq!(calls.get(), 2);
        exported.export(0, vec![files[0].clone()], push).unwrap();
        assert_eq!(calls.get(), 3, "removing an optional snapshot file is a content change");
    }

    #[test]
    fn failed_or_ineligible_export_does_not_remember_unexported_bytes() {
        let mut exported = Exported::default();
        exported.export(0, vec![1], |_| Ok(true)).unwrap();
        assert!(
            exported
                .export(0, vec![2], |_| Err(io::Error::other("pipe failed")))
                .is_err()
        );
        exported.export(0, vec![2], |_| Ok(false)).unwrap();
        let calls = Cell::new(0);
        let push = |_: &_| {
            calls.set(calls.get() + 1);
            Ok(true)
        };
        exported.export(0, vec![2], push).unwrap();
        exported.export(0, vec![2], push).unwrap();
        assert_eq!(calls.get(), 1, "retry identical bytes until the service accepts them");
    }

    #[test]
    fn reclaim_exports_identical_files_and_failed_reclaim_is_retried() {
        let mut exported = Exported::default();
        exported.export(0, vec![1], |_| Ok(true)).unwrap();
        assert!(exported.export(1, vec![1], |_| Err(io::Error::other("busy"))).is_err());
        let calls = Cell::new(0);
        let push = |_: &_| {
            calls.set(calls.get() + 1);
            Ok(true)
        };
        exported.export(1, vec![1], push).unwrap();
        exported.export(1, vec![1], push).unwrap();
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn lost_reply_does_not_leave_previous_success_trusted() {
        let mut exported = Exported::default();
        exported.export(0, vec![1], |_| Ok(true)).unwrap();
        assert!(
            exported
                .export(0, vec![2], |_| Err(io::Error::other("reply lost")))
                .is_err()
        );
        let called = Cell::new(false);
        exported
            .export(0, vec![1], |_| {
                called.set(true);
                Ok(true)
            })
            .unwrap();
        assert!(called.get());
    }

    #[cfg(any(windows, target_os = "linux"))]
    mod platform_export {
        use super::super::{SnapshotStore, start_export};
        use crate::node::{Node, NodeOptions};
        use oink_autostart::{MachineLayer, PreloginProblem, PreloginState};
        use oink_test_support::input::FakeInput;
        use std::io;
        use std::sync::{Arc, Mutex};

        type Pushed = Vec<(u8, Vec<u8>)>;

        #[derive(Clone, Default)]
        struct FakeStore {
            pushes: Arc<Mutex<Vec<Pushed>>>,
        }

        impl MachineLayer for FakeStore {
            fn status(&self) -> Result<PreloginState, PreloginProblem> {
                Ok(PreloginState::Enabled)
            }
            fn claim(&self) -> Result<PreloginState, PreloginProblem> {
                Ok(PreloginState::Enabled)
            }
            fn release(&self) -> Result<PreloginState, PreloginProblem> {
                Ok(PreloginState::Off)
            }
        }

        impl SnapshotStore for FakeStore {
            type File = u8;
            const ALL: [Self::File; 5] = [1, 2, 3, 4, 5];
            fn file_name(file: Self::File) -> &'static str {
                match file {
                    1 => "device.key",
                    2 => "group-state.json",
                    _ => "optional.json",
                }
            }
            fn max_bytes(file: Self::File) -> usize {
                if file == 1 { 32 } else { 4096 }
            }
            fn required(file: Self::File) -> bool {
                file <= 2
            }
            fn identity_changed(&self) {}
            fn push_snapshot(&self, files: &[(Self::File, Vec<u8>)]) -> io::Result<bool> {
                self.pushes.lock().unwrap().push(files.to_vec());
                Ok(true)
            }
        }

        #[tokio::test]
        async fn normal_exit_flushes_pending_snapshot_without_waiting_for_debounce() {
            let home = tempfile::tempdir().unwrap();
            let node = Node::prepare(NodeOptions {
                net: oink_test_support::network_config(home.path().to_path_buf(), "exit-export", 0),
                input: Arc::new(FakeInput::new()),
                displays: Vec::new(),
                display_backend: None,
                clipboard: None,
                mode_switch_in_callback: true,
                capture_reports_key_repeat: false,
                cursor_trail: false,
            })
            .unwrap();
            std::fs::write(node.data_dir().join("device.key"), [7; 32]).unwrap();
            std::fs::write(node.data_dir().join("group-state.json"), b"{}").unwrap();

            let store = FakeStore::default();
            let task = start_export(&node, store.clone());
            // Exit before the 2s debounce fires: the exit hook must flush via the
            // captured store rather than constructing a default store.
            node.prelogin_export_on_exit().await;
            task.abort();

            let pushes = store.pushes.lock().unwrap();
            assert_eq!(pushes.len(), 1);
            assert_eq!(pushes[0], vec![(1, vec![7; 32]), (2, b"{}".to_vec())]);
        }
    }
}
