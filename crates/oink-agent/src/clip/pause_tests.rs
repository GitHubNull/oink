//! The clipboard follows this device's pause as its owner decided it, not the
//! later publication of that decision.
use super::*;
use crate::device_controls::{requests::wire_device, transactions::Requester};
use crate::node::lock;
use crate::snapshot_tests::{Displays, start_with_clip};
use oink_test_support::clipboard::FakeClipboard;

/// An emergency pauses the clipboard at once (`emit_emergency_notice`); its
/// publication follows only after the native safety fence. A group-state
/// change in between (another member's layout edit, a membership change)
/// re-read the still-unpaused publication and resumed clipboard sharing until
/// the publication landed.
#[test]
fn a_state_change_before_the_publication_keeps_an_emergency_clipboard_pause() {
    crate::test_watchdog::run(
        module_path!(),
        "a_state_change_before_the_publication_keeps_an_emergency_clipboard_pause",
        Some(4),
        async {
            let root = tempfile::tempdir().unwrap();
            let node = start_with_clip(
                &oink_test_support::network_config(root.path().join("a"), "a", 0),
                &Displays::new("a"),
                Some(Arc::new(FakeClipboard::new())),
            )
            .await;
            let clip = node.clipboard().unwrap().clone();
            assert!(!clip.shared.paused.load(Ordering::Acquire));
            // The owner's emergency decision and its direct clipboard pause, in
            // the order `originate_emergency` makes them. The publication is
            // written later, by the safety worker; here it is not written.
            let origin = Requester {
                device: node.id().into(),
                nonce: node.inner.boot.nonce,
            };
            lock(&node.inner.controls)
                .pause
                .emergency(origin, wire_device(origin.device), 1)
                .unwrap();
            clip.set_paused(true);
            assert!(
                !node.link_config().unwrap().applied().paused,
                "the emergency is not published yet"
            );
            // A group-state change handled before the publication.
            clip.config_state_changed(&node);
            assert!(
                clip.shared.paused.load(Ordering::Acquire),
                "a group-state change resumed the clipboard before the emergency was published"
            );
            node.shutdown().await;
        },
    );
}

type CaptureBarrier = (oneshot::Sender<()>, std::sync::mpsc::Receiver<()>);
type WriteBarrier = (
    oneshot::Sender<()>,
    std::sync::mpsc::Receiver<()>,
    oneshot::Sender<bool>,
);

#[derive(Default)]
struct BoundaryClipboard {
    clipboard: FakeClipboard,
    capture_gate: Mutex<Option<CaptureBarrier>>,
    write_gate: Mutex<Option<WriteBarrier>>,
}

impl ClipboardBackend for BoundaryClipboard {
    fn change_count(&self) -> u64 {
        self.clipboard.change_count()
    }
    fn read(&self) -> Result<oink_clipboard::ClipSnapshot, oink_clipboard::ClipboardError> {
        self.clipboard.read()
    }
    fn capture(
        &self,
        data: &std::path::Path,
    ) -> Result<oink_clipboard::CapturedClipboard, oink_clipboard::ClipboardError> {
        let gate = self.capture_gate.lock().unwrap().take();
        if let Some((entered, release)) = gate {
            let _ = entered.send(());
            let _ = release.recv();
        }
        self.clipboard.capture(data)
    }
    fn write_native_guarded(
        &self,
        spec: oink_clipboard::NativeSpec,
        guard: content::ReaderGuard,
    ) -> Result<u64, oink_clipboard::ClipboardError> {
        let gate = self.write_gate.lock().unwrap().take();
        if let Some((entered, release, finished)) = gate {
            let boundary = Mutex::new(Some((entered, release)));
            let result = self.clipboard.write_native_guarded(
                spec,
                Arc::new(move || {
                    let held = boundary.lock().unwrap().take();
                    if let Some((entered, release)) = held {
                        let _ = entered.send(());
                        let _ = release.recv();
                    }
                    guard()
                }),
            );
            let _ = finished.send(result.is_ok());
            result
        } else {
            self.clipboard.write_native_guarded(spec, guard)
        }
    }
    fn write(
        &self,
        items: &[oink_clipboard::ClipData],
        sensitivity: oink_clipboard::Sensitivity,
    ) -> Result<u64, oink_clipboard::ClipboardError> {
        self.clipboard.write(items, sensitivity)
    }
    fn watch(&self, handler: oink_clipboard::ChangeHandler) -> Result<(), oink_clipboard::ClipboardError> {
        self.clipboard.watch(handler)
    }
}

#[test]
fn resume_capture_interleaved_with_remote_publication_converges() {
    crate::test_watchdog::run(
        module_path!(),
        "resume_capture_interleaved_with_remote_publication_converges",
        Some(4),
        async {
            use crate::api::AgentApi;
            use crate::device_controls::runtime::fresh_request_id;
            use crate::snapshot_tests::common;
            use oink_clipboard::{ClipData, Sensitivity};
            let root = tempfile::tempdir().unwrap();
            let a_clip = Arc::new(FakeClipboard::new());
            let b_clip = Arc::new(BoundaryClipboard::default());
            let a = start_with_clip(
                &oink_test_support::network_config(root.path().join("a"), "a", 0),
                &Displays::new("a"),
                Some(a_clip.clone()),
            )
            .await;
            let b = start_with_clip(
                &oink_test_support::network_config(root.path().join("b"), "b", 0),
                &Displays::new("b"),
                Some(b_clip.clone()),
            )
            .await;
            common::pair(&a, &b).await;
            common::active(&[&a, &b]).await;
            b_clip
                .clipboard
                .copy(vec![ClipData::Text("initial".into())], Sensitivity::Normal);
            common::until("initial clipboard synced", || {
                a_clip.items() == vec![ClipData::Text("initial".into())]
            })
            .await;
            a.clipboard().unwrap().settle().await;
            b.clipboard().unwrap().settle().await;
            b.set_local_paused(fresh_request_id(), true).unwrap();
            common::until("pause settled", || {
                b.pause_status().paused && !b.pause_status().settling
            })
            .await;
            b.clipboard().unwrap().settle().await;
            let (captured, capture_entered) = oneshot::channel();
            let (capture_release, held_capture) = std::sync::mpsc::channel();
            *b_clip.capture_gate.lock().unwrap() = Some((captured, held_capture));
            let (writing, write_entered) = oneshot::channel();
            let (write_release, held_write) = std::sync::mpsc::channel();
            let (written, write_finished) = oneshot::channel();
            *b_clip.write_gate.lock().unwrap() = Some((writing, held_write, written));
            b.set_local_paused(fresh_request_id(), false).unwrap();
            tokio::time::timeout(Duration::from_secs(10), capture_entered)
                .await
                .unwrap()
                .unwrap();
            a_clip.copy(vec![ClipData::Text("resumed copy".into())], Sensitivity::Normal);
            tokio::time::timeout(Duration::from_secs(10), write_entered)
                .await
                .unwrap()
                .unwrap();
            let handle = b.clipboard().unwrap();
            let activity_count = handle.activity().len();
            // Deliver the completed snapshot before the FIFO barrier, independent of worker scheduling.
            let captured = b_clip.clipboard.capture(&b.cache_dir());
            handle
                .tx
                .send(Input::Captured(b_clip.change_count(), captured, None, None))
                .unwrap();
            handle.settle().await;
            if handle.activity().len() > activity_count {
                tokio::time::timeout(Duration::from_secs(10), async {
                    while a_clip.items() != vec![ClipData::Text("initial".into())] {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                })
                .await
                .unwrap();
            }
            assert_eq!(b_clip.clipboard.items(), vec![ClipData::Text("initial".into())]);
            write_release.send(()).unwrap();
            let published = tokio::time::timeout(Duration::from_secs(10), write_finished)
                .await
                .unwrap()
                .unwrap();
            assert!(published, "the already-prepared remote write must reach publication");
            capture_release.send(()).unwrap();
            let converged = tokio::time::timeout(Duration::from_secs(5), async {
                while a_clip.items() != b_clip.clipboard.items() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await;
            assert!(
                converged.is_ok(),
                "a={:?}; b={:?}",
                a_clip.items(),
                b_clip.clipboard.items()
            );
            a.shutdown().await;
            b.shutdown().await;
        },
    );
}
