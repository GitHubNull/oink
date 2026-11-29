//! Source side of XDND: our own drag, driven by an injected left press. The
//! thread polls the pointer (button mask included), discovers the XdndAware
//! window under it, sends Enter/Position and finishes with Drop/Finished.
use super::trace;
use super::window::{self, Xdnd};
use crate::dnd::DragOperation;
use crate::linux::x11::Conn;
use std::time::{Duration, Instant};

pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(40);
pub(super) const POSITION_INTERVAL: Duration = Duration::from_millis(120);
/// A target that never answers Finished cannot hold the session hostage.
pub(super) const FINISH_TIMEOUT: Duration = Duration::from_secs(2);
/// A release into a target whose drag verdict is still in flight waits this
/// long for it instead of leaving immediately. The window covers a Chromium
/// target collecting every offered format before its first answer (eight
/// conversions at ~40 ms each).
pub(super) const RELEASE_GRACE: Duration = Duration::from_millis(600);
/// Extra Positions sent at an unchanged point after a rejected verdict: the
/// target may still have been collecting formats when it answered, and one
/// fresh Position lets it re-evaluate once the data has arrived.
pub(super) const MAX_RECHECKS: u8 = 3;

/// The target our drag is currently talking to.
pub(super) struct Current {
    pub(super) window: u64,
}

/// One live drag that this machine started for remote content.
pub(super) struct Own {
    pub(super) operation: DragOperation,
    pub(super) source: u64,
    types: Vec<u64>,
    more: bool,
    pub(super) target: Option<Current>,
    pub(super) pressed: bool,
    pub(super) accepted: bool,
    pub(super) wants_position: bool,
    pub(super) last_position: Instant,
    pub(super) last_point: (i32, i32),
    /// Total Position messages sent in this session (diagnostics only).
    pub(super) positions: u32,
    /// Whether the current target has answered at least one XdndStatus.
    pub(super) status_seen: bool,
    /// Set when the button released into a target that has not answered yet;
    /// the verdict is awaited for [`RELEASE_GRACE`].
    pub(super) release_at: Option<Instant>,
    /// Set once the button release submits the drop; waits for Finished.
    pub(super) awaiting_finished: Option<Instant>,
    /// A Position is outstanding: its XdndStatus has not arrived yet. Targets
    /// collect the offered formats in between, and Chromium restarts that
    /// collection on every further Position, so new Positions wait here.
    pub(super) await_status: bool,
    /// The last verdict rejected: one more Position may re-evaluate it.
    recheck: bool,
    /// Re-evaluations left at the current point.
    rechecks_left: u8,
}

impl Own {
    pub(super) fn new(operation: DragOperation, source: u64, types: Vec<u64>) -> Self {
        let more = types.len() > window::MAX_INLINE_TYPES;
        Self {
            operation,
            source,
            types,
            more,
            target: None,
            pressed: false,
            accepted: false,
            wants_position: false,
            last_position: Instant::now(),
            last_point: (i32::MIN, i32::MIN),
            positions: 0,
            status_seen: false,
            release_at: None,
            awaiting_finished: None,
            await_status: false,
            recheck: false,
            rechecks_left: MAX_RECHECKS,
        }
    }

    /// Publish the full type list as XdndTypeList on the source window.
    pub(super) fn publish_type_list(&self, conn: &Conn, xdnd: &Xdnd, atom_type: u64) {
        let values: Vec<u32> = self.types.iter().map(|kind| *kind as u32).collect();
        conn.change_property32(self.source, xdnd.type_list, atom_type, &values);
    }

    pub(super) fn send_enter(&self, conn: &Conn, xdnd: &Xdnd, dest: u64, version: u32) {
        trace::own_enter(self.operation.sequence, version, self.types.len());
        let data = window::enter(self.source, version, &self.types, self.more);
        conn.send_client_message(dest, xdnd.enter, data);
    }

    pub(super) fn send_position(&mut self, conn: &Conn, xdnd: &Xdnd, dest: u64, x: i32, y: i32) {
        self.note_send(x, y);
        let data = window::position(self.source, x, y, 0, xdnd.action_copy);
        conn.send_client_message(dest, xdnd.position, data);
    }

    /// Bookkeeping for one outgoing Position.
    fn note_send(&mut self, x: i32, y: i32) {
        if self.last_point != (x, y) {
            // A moved point earns fresh re-evaluations and absorbs a stale one.
            self.rechecks_left = MAX_RECHECKS;
            self.recheck = false;
        } else if self.recheck {
            self.rechecks_left = self.rechecks_left.saturating_sub(1);
            self.recheck = false;
        }
        self.last_position = Instant::now();
        self.last_point = (x, y);
        self.positions = self.positions.saturating_add(1);
        self.await_status = true;
    }

    /// Position is re-sent when the pointer moved, the target asked for
    /// updates inside its (zero-sized) rectangle, or a rejected verdict may
    /// still heal; never while the previous Position awaits its XdndStatus.
    pub(super) fn position_due(&self, x: i32, y: i32) -> bool {
        !self.await_status
            && self.last_position.elapsed() >= POSITION_INTERVAL
            && (self.wants_position || self.last_point != (x, y) || self.recheck)
    }

    /// A new target starts with a clean verdict slate.
    pub(super) fn entered(&mut self) {
        self.accepted = false;
        self.wants_position = false;
        self.status_seen = false;
        self.await_status = false;
        self.recheck = false;
        self.rechecks_left = MAX_RECHECKS;
    }

    /// Record the target's answer to the outstanding Position. A rejection
    /// keeps one bounded re-evaluation in reserve: the verdict may predate
    /// the data the target was still collecting.
    pub(super) fn status(&mut self, bits: u32) {
        self.await_status = false;
        self.accepted = bits & 1 != 0;
        self.wants_position = bits & 2 != 0;
        self.status_seen = true;
        if !self.accepted && self.rechecks_left > 0 {
            self.recheck = true;
        }
    }

    /// A release is waiting for the target's first XdndStatus verdict and
    /// the grace window has elapsed without one.
    pub(super) fn release_due(&self) -> bool {
        self.release_at.is_some_and(|at| at.elapsed() > RELEASE_GRACE)
    }

    pub(super) fn send_leave(&self, conn: &Conn, xdnd: &Xdnd, dest: u64) {
        conn.send_client_message(dest, xdnd.leave, window::leave(self.source));
    }

    pub(super) fn send_drop(&mut self, conn: &Conn, xdnd: &Xdnd, dest: u64, timestamp: u32) {
        conn.send_client_message(dest, xdnd.drop, window::drop(self.source, timestamp));
        self.awaiting_finished = Some(Instant::now());
    }

    pub(super) fn finish_timed_out(&self) -> bool {
        self.awaiting_finished.is_some_and(|since| since.elapsed() > FINISH_TIMEOUT)
    }
}

/// How a button release resolves against the current target's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReleaseStep {
    /// The target accepted: submit the drop.
    Drop,
    /// A verdict is still in flight: wait inside the grace window.
    WaitVerdict,
    /// The target answered and refused: leave without a drop.
    Reject,
    /// No target under the release: end silently.
    End,
}

pub(super) fn release_step(
    has_target: bool,
    accepted: bool,
    status_seen: bool,
    await_status: bool,
) -> ReleaseStep {
    if !has_target {
        ReleaseStep::End
    } else if accepted {
        ReleaseStep::Drop
    } else if !status_seen || await_status {
        ReleaseStep::WaitVerdict
    } else {
        ReleaseStep::Reject
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Own {
        let mut own = Own::new(DragOperation::new(), 1, vec![]);
        own.entered();
        own
    }

    fn backdate(own: &mut Own) {
        own.last_position = Instant::now() - POSITION_INTERVAL;
    }

    #[test]
    fn positions_wait_for_the_outstanding_verdict() {
        let mut own = own();
        own.note_send(10, 10);
        backdate(&mut own);
        assert!(!own.position_due(20, 20), "the target's fetch window stays quiet");
        own.status(3);
        assert!(own.position_due(20, 20), "a moved point resumes after the verdict");
        assert!(own.position_due(10, 10), "wants_position re-sends at the same point");
    }

    #[test]
    fn a_reject_earns_bounded_rechecks_at_the_same_point() {
        let mut own = own();
        own.note_send(10, 10);
        let mut sends = 0;
        loop {
            own.status(0);
            backdate(&mut own);
            if !own.position_due(10, 10) {
                break;
            }
            own.note_send(10, 10);
            sends += 1;
        }
        assert_eq!(sends, MAX_RECHECKS);
    }

    #[test]
    fn a_moved_point_renews_the_recheck_budget() {
        let mut own = own();
        own.note_send(10, 10);
        for _ in 0..MAX_RECHECKS {
            own.status(0);
            backdate(&mut own);
            assert!(own.position_due(10, 10));
            own.note_send(10, 10);
        }
        own.status(0);
        backdate(&mut own);
        assert!(!own.position_due(10, 10), "the budget is spent at this point");
        assert!(own.position_due(40, 40), "a fresh point renews it");
        own.note_send(40, 40);
        own.status(0);
        backdate(&mut own);
        assert!(own.position_due(40, 40));
    }

    #[test]
    fn an_accept_stops_the_rechecks() {
        let mut own = own();
        own.note_send(10, 10);
        own.status(1);
        backdate(&mut own);
        assert!(!own.position_due(10, 10));
    }

    #[test]
    fn a_new_target_clears_the_verdict_slate() {
        let mut own = own();
        own.note_send(10, 10);
        own.status(3);
        own.entered();
        assert!(!own.accepted);
        assert!(!own.wants_position);
        assert!(!own.status_seen);
        assert!(!own.await_status);
        assert!(!own.recheck);
        backdate(&mut own);
        assert!(!own.position_due(10, 10));
    }

    #[test]
    fn release_resolution_waits_out_an_inflight_verdict() {
        use ReleaseStep::*;
        assert_eq!(release_step(false, false, false, false), End);
        assert_eq!(release_step(true, true, true, true), Drop);
        assert_eq!(release_step(true, false, false, false), WaitVerdict);
        assert_eq!(release_step(true, false, true, true), WaitVerdict);
        assert_eq!(release_step(true, false, true, false), Reject);
    }
}
