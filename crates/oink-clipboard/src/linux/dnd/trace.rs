//! Numeric-only XDND session trace on the `oink_dnd_x11` target: session
//! lifecycle, offered-type classes and capture outcomes. No atom names,
//! window titles or payload bytes ever enter these fields; the agent
//! diagnostics whitelist registers exactly this field set. The ghost module
//! shares the target with its own kind values (1-4) and width/height/bytes.
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::linux::atoms;
use crate::model::StandardFormat;

/// Offered-type classification bits folded into `kind_mask`.
const KIND_TEXT: u32 = 1;
const KIND_HTML: u32 = 2;
const KIND_RTF: u32 = 4;
const KIND_PNG: u32 = 8;
const KIND_FILES: u32 = 16;
const KIND_CUSTOM: u32 = 32;

/// Per-minute event budget; the event that exhausts it carries the
/// truncation flag and later events drop until the window resets.
const WINDOW_BUDGET: u32 = 1024;

#[derive(Clone, Copy)]
#[repr(u8)]
enum Kind {
    Enter = 10,
    Leave = 11,
    Drop = 12,
    Finish = 13,
    Capture = 14,
    Probe = 15,
    Unprobe = 16,
    Hold = 17,
    Resume = 18,
    /// Hosted-drag pointer grab result (0 = GrabSuccess).
    Grab = 19,
    /// Hosted-drag target status; `result` carries accept | want-position << 1.
    OwnStatus = 20,
    /// Router forgot the source session; `result` says a session matched.
    UnprobeSource = 21,
    /// finish_source command: `accepted` is the requested verdict, `result` the outcome.
    FinishSource = 22,
    /// Leave absorbed on the replaced catcher; the settle window decides.
    MigrationLeave = 23,
    /// Migration settle expired; `held` says the loss was reported upstream.
    MigrationSettle = 24,
    /// A same-source Enter replaced a session that never saw protocol teardown.
    ReenterReplace = 25,
    /// A finishing session timed out waiting for the source's Drop.
    WatchdogLost = 26,
    /// A same-source Enter continued the live session (migration/finish churn).
    ReenterIgnored = 27,
    /// A foreign capture failed before the provider could be built; `result`
    /// carries the reason code (1 = requestor setup, 2 = selection unowned,
    /// 3 = every offered type unreadable).
    CaptureFail = 28,
    /// XdndSelection conversion outcome. `class` folds the requested target
    /// (0 text, 1 html, 2 uri-list, 3 other); `result` 0 wrote the property,
    /// 1..=10 refusal reason (Unavailable discriminant + 1), 11 timestamp
    /// gate, 12 job budget or spawn failure, 13 stale generation drop.
    Serve = 30,
}

fn admit_in(window: &mut (Instant, u32)) -> Option<bool> {
    if window.0.elapsed().as_secs() >= 60 {
        *window = (Instant::now(), 0);
    }
    if window.1 > WINDOW_BUDGET {
        return None;
    }
    let truncated = window.1 == WINDOW_BUDGET;
    window.1 += 1;
    Some(truncated)
}

fn admitted() -> Option<u8> {
    static WINDOW: OnceLock<Mutex<(Instant, u32)>> = OnceLock::new();
    let mut window = WINDOW.get_or_init(|| Mutex::new((Instant::now(), 0))).lock().unwrap();
    admit_in(&mut window).map(u8::from)
}

/// Fold an offered type list into classification bits; names never leave
/// this function.
pub(super) fn kind_mask(names: &[String]) -> u32 {
    let mut mask = 0;
    for name in names {
        mask |= match atoms::standard(name) {
            Some(StandardFormat::Text) => KIND_TEXT,
            Some(StandardFormat::Html) => KIND_HTML,
            Some(StandardFormat::Rtf) => KIND_RTF,
            Some(StandardFormat::Png) => KIND_PNG,
            Some(StandardFormat::Url) => KIND_FILES,
            Some(StandardFormat::Privacy) | None => {
                if name == atoms::GNOME_COPIED_FILES {
                    KIND_FILES
                } else {
                    KIND_CUSTOM
                }
            }
        };
    }
    mask
}

pub(super) fn enter(session: u64, version: u32, types: usize, names: &[String]) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Enter as u8, session, version,
        types = types as u32, kind_mask = kind_mask(names), truncated, "dnd x11");
}

pub(super) fn leave(session: u64, positions: u32, held: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Leave as u8, session, positions,
        held = u8::from(held), truncated, "dnd x11");
}

pub(super) fn drop_(session: u64, accepted: bool, positions: u32) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Drop as u8, session,
        accepted = u8::from(accepted), positions, truncated, "dnd x11");
}

pub(super) fn finish(session: u64, accepted: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Finish as u8, session,
        accepted = u8::from(accepted), truncated, "dnd x11");
}

pub(super) fn capture(session: u64, ok: bool, reps: u32, bytes: u64, elapsed_us: u64) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Capture as u8, session,
        result = u8::from(ok), reps, bytes, elapsed_us, truncated, "dnd x11");
}

pub(super) fn probe() {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Probe as u8, truncated, "dnd x11");
}

pub(super) fn unprobe() {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Unprobe as u8, truncated, "dnd x11");
}

pub(super) fn hold(session: u64, ok: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Hold as u8, session,
        result = u8::from(ok), truncated, "dnd x11");
}

pub(super) fn resume(session: u64, ok: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Resume as u8, session,
        result = u8::from(ok), truncated, "dnd x11");
}

/// Hosted (own) drag lifecycle: the same kind numbers as the foreign
/// session, keyed by the drag operation; type names never reach this file.
pub(super) fn own_enter(session: u64, version: u32, types: usize) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Enter as u8, session, version,
        types = types as u32, kind_mask = 0u32, truncated, "dnd x11");
}

pub(super) fn own_leave(session: u64, positions: u32) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Leave as u8, session, positions,
        held = 0u8, truncated, "dnd x11");
}

pub(super) fn own_drop(session: u64, positions: u32) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Drop as u8, session,
        accepted = 1u8, positions, truncated, "dnd x11");
}

pub(super) fn own_finish(session: u64, dropped: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Finish as u8, session,
        accepted = u8::from(dropped), truncated, "dnd x11");
}

pub(super) fn own_status(session: u64, accepted: bool, want_position: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::OwnStatus as u8, session,
        result = u8::from(accepted) | (u8::from(want_position) << 1), truncated, "dnd x11");
}

pub(super) fn grab(status: u8) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Grab as u8, result = status,
        truncated, "dnd x11");
}

pub(super) fn unprobe_source(session: u64, matched: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::UnprobeSource as u8, session,
        result = u8::from(matched), truncated, "dnd x11");
}

pub(super) fn finish_source(session: u64, accept: bool, ok: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::FinishSource as u8, session,
        accepted = u8::from(accept), result = u8::from(ok), truncated, "dnd x11");
}

pub(super) fn migration_leave(session: u64) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::MigrationLeave as u8, session,
        truncated, "dnd x11");
}

pub(super) fn migration_settle(session: u64, held: bool) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::MigrationSettle as u8, session,
        held = u8::from(held), truncated, "dnd x11");
}

pub(super) fn reenter_replace(session: u64) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::ReenterReplace as u8, session,
        truncated, "dnd x11");
}

pub(super) fn watchdog_lost(session: u64) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::WatchdogLost as u8, session,
        truncated, "dnd x11");
}

pub(super) fn reenter_ignored(session: u64) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::ReenterIgnored as u8, session,
        truncated, "dnd x11");
}

pub(super) fn capture_failed(session: u64, reason: u8) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::CaptureFail as u8, session,
        result = reason, truncated, "dnd x11");
}

/// XdndSelection conversion outcome; see [`Kind::Serve`] for the codes.
pub(crate) fn serve(class: u8, result: u8, bytes: u64, elapsed_us: u64) {
    let Some(truncated) = admitted() else { return };
    tracing::info!(target: "oink_dnd_x11", kind = Kind::Serve as u8, class,
        result, bytes, elapsed_us, truncated, "dnd x11");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_mask_folds_every_offered_class_without_names() {
        let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        assert_eq!(kind_mask(&names(&["UTF8_STRING"])), KIND_TEXT);
        assert_eq!(kind_mask(&names(&["text/plain;charset=utf-8"])), KIND_TEXT);
        assert_eq!(kind_mask(&names(&["text/html"])), KIND_HTML);
        assert_eq!(kind_mask(&names(&["application/rtf"])), KIND_RTF);
        assert_eq!(kind_mask(&names(&["image/png"])), KIND_PNG);
        assert_eq!(kind_mask(&names(&["text/uri-list"])), KIND_FILES);
        assert_eq!(kind_mask(&names(&["x-special/gnome-copied-files"])), KIND_FILES);
        assert_eq!(kind_mask(&names(&["application/x-oink-clip"])), KIND_CUSTOM);
        assert_eq!(kind_mask(&names(&["application/x-unknown"])), KIND_CUSTOM);
        assert_eq!(
            kind_mask(&names(&["UTF8_STRING", "text/html", "text/uri-list", "x-vnd.thing"])),
            KIND_TEXT | KIND_HTML | KIND_FILES | KIND_CUSTOM
        );
        assert_eq!(kind_mask(&[]), 0);
    }

    #[test]
    fn admit_marks_truncation_once_then_drops_until_the_window_resets() {
        let mut window = (Instant::now(), 0);
        for expected in 0..WINDOW_BUDGET {
            assert_eq!(admit_in(&mut window), Some(false), "event {expected}");
        }
        assert_eq!(admit_in(&mut window), Some(true));
        assert_eq!(admit_in(&mut window), None);
        window.0 = Instant::now() - std::time::Duration::from_secs(61);
        assert_eq!(admit_in(&mut window), Some(false));
        assert_eq!(window.1, 1);
    }
}
