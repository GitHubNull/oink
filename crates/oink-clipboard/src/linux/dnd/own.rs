//! Our own drag for remote content: the press, target tracking, the release
//! handling and cancel. Runs entirely on the drag thread.
use std::sync::Arc;
use std::time::Instant;

use oink_foundation::Point;
use oink_foundation::input::{InjectEvent, MouseButton};

use super::run::Run;
use super::source::{self, Own};
use super::window::{self, Xdnd};
use super::{ghost, trace};
use crate::ClipboardError;
use crate::Sensitivity;
use crate::dnd::{DragOperation, DragSpec, PlatformDndEvent};
use crate::linux::x11::Conn;
use crate::linux::{binding, publish};
impl Run {
    pub(super) fn cancel_own(&mut self) -> bool {
        let pressed = {
            let Some(own) = &mut self.own else {
                return true;
            };
            if let Some(current) = &own.target {
                own.send_leave(&self.conn, &self.xdnd, current.window);
                trace::own_leave(own.operation.sequence, own.positions);
            }
            own.pressed
        };
        if pressed {
            let _ = self.shared.inject(&InjectEvent::Button {
                button: MouseButton::Left,
                pressed: false,
            });
        }
        self.finish_own(false);
        true
    }

    pub(super) fn end_own(&mut self) {
        self.conn.ungrab_pointer();
        self.conn.unmap_window(self.grip);
        if let Some(ghost) = self.ghost.take() {
            ghost.destroy(&self.conn);
        }
        if let Some(own) = &self.own {
            publish::release_selection(&self.conn, self.xdnd.selection, own.source);
        }
        self.own = None;
    }

    /// End the live drag with a final verdict: trace the session, release
    /// every X resource and report the end exactly once.
    fn finish_own(&mut self, dropped: bool) {
        let Some(own) = &self.own else {
            return;
        };
        let operation = own.operation;
        trace::own_finish(operation.sequence, dropped);
        self.end_own();
        self.emit(PlatformDndEvent::Ended { operation, dropped });
    }

    /// Replace the ghost of the matching live drag with fresh artwork; the
    /// image was decoded on the caller thread before the command was queued.
    pub(super) fn update_target_image(&mut self, operation: DragOperation, prepared: &Arc<ghost::Prepared>) {
        let Some(own) = &self.own else {
            return;
        };
        if own.operation != operation {
            return;
        }
        if let Some(ghost) = self.ghost.take() {
            ghost.destroy(&self.conn);
        }
        let at = if own.last_point.0 == i32::MIN {
            self.conn.query_pointer()
        } else {
            Some(own.last_point)
        };
        if let Some((x, y)) = at {
            self.ghost = ghost::Ghost::create(&self.conn, prepared, (x, y));
        }
    }

    pub(super) fn begin(&mut self, spec: DragSpec) -> Result<(), ClipboardError> {
        if self.own.is_some() {
            return Err(ClipboardError::Platform("a drag is already active".into()));
        }
        let binding = match &spec.native {
            Some(native) => binding::from_spec(native)?,
            None => binding::from_items(&spec.items, Sensitivity::Normal)?,
        };
        publish::install_binding(
            &self.conn,
            &self.atoms,
            self.xdnd.selection,
            &mut self.serve,
            binding,
            self.source_window,
        )?;
        let ownership = self
            .serve
            .ownership
            .as_ref()
            .ok_or_else(|| ClipboardError::Platform("drag ownership failed".into()))?;
        let types = ownership.installed.atoms.clone();
        let operation = spec.operation;
        let at = spec.at;
        let mut own = Own::new(operation, self.source_window, types);
        own.publish_type_list(&self.conn, &self.xdnd, self.atoms.atom_type);
        self.grab_pointer_for_drag()?;
        // The source window is a protocol endpoint only; it never maps.
        if let Err(error) = self.press_at(&mut own, at) {
            let _ = self.shared.inject(&InjectEvent::Button {
                button: MouseButton::Left,
                pressed: false,
            });
            self.conn.ungrab_pointer();
            self.conn.unmap_window(self.grip);
            publish::release_selection(&self.conn, self.xdnd.selection, self.source_window);
            return Err(error);
        }
        self.own = Some(own);
        let image = self
            .shared
            .target_image
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(prepared) = image {
            let point = (at.x.round() as i32, at.y.round() as i32);
            self.ghost = ghost::Ghost::create(&self.conn, &prepared, point);
        }
        Ok(())
    }

    /// Grab the pointer before the synthetic press. Ungrabbed, that press
    /// lands on the window under the pointer: the desktop paints a rubber
    /// band over the icons and a real target (Nemo) starts its own GTK drag
    /// and takes XdndSelection from us, which killed every folder drop.
    /// The grab window is a 1x1 InputOnly corner with no event mask, so the
    /// press is swallowed without any real input going to us.
    fn grab_pointer_for_drag(&self) -> Result<(), ClipboardError> {
        self.conn.map_raised(self.grip);
        let mut status = -1;
        for _ in 0..3 {
            status = self.conn.grab_pointer(self.grip);
            if status == x11_dl::xlib::GrabSuccess {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        trace::grab(status as u8);
        if status == x11_dl::xlib::GrabSuccess {
            return Ok(());
        }
        self.conn.unmap_window(self.grip);
        publish::release_selection(&self.conn, self.xdnd.selection, self.source_window);
        Err(ClipboardError::Platform(format!("drag pointer grab failed: {status}")))
    }

    /// Place the press atomically with the input owner when it offers the
    /// guarded start; otherwise inject a move and the button directly.
    fn press_at(&self, own: &mut Own, at: Point) -> Result<(), ClipboardError> {
        let shared = self.shared.clone();
        let operation = own.operation;
        let mut outcome: Result<(), String> = Ok(());
        {
            let mut critical = || {
                let move_result = shared.inject(&InjectEvent::MoveTo { pos: at });
                let press_result = match shared.press.get() {
                    Some(press) => press(operation, at),
                    None => shared.inject(&InjectEvent::Button {
                        button: MouseButton::Left,
                        pressed: true,
                    }),
                };
                outcome = match (move_result, press_result) {
                    (Ok(()), Ok(())) => Ok(()),
                    (Err(error), _) | (_, Err(error)) => Err(error),
                };
            };
            let guard = match self.shared.start.get() {
                Some(start) => start(&mut critical),
                None => {
                    critical();
                    Ok(0)
                }
            };
            if let Err(error) = guard {
                return Err(ClipboardError::Platform(format!("drag press: {error}")));
            }
        }
        outcome.map_err(|error| ClipboardError::Platform(format!("drag press: {error}")))
    }

    /// Drive one poll cycle of our own drag: pointer tracking, target
    /// discovery, Enter/Position submission and the release handling.
    pub(super) fn poll_own(&mut self) {
        enum Step {
            None,
            Released,
            VerdictTimeout,
            Timeout,
            Track(i32, i32),
        }
        let step = {
            let Some(own) = &mut self.own else {
                return;
            };
            if own.awaiting_finished.is_some() {
                if own.finish_timed_out() {
                    Step::Timeout
                } else {
                    Step::None
                }
            } else if own.release_due() {
                Step::VerdictTimeout
            } else if own.release_at.is_some() {
                Step::None
            } else if let Some((x, y, mask)) = self.conn.query_pointer_full() {
                // Core protocol mask: Button1Mask is 1 << 8.
                if !own.pressed && mask & (1 << 8) != 0 {
                    own.pressed = true;
                }
                if own.pressed && mask & (1 << 8) == 0 {
                    Step::Released
                } else {
                    Step::Track(x, y)
                }
            } else {
                Step::None
            }
        };
        match step {
            Step::None => {}
            Step::Released => self.own_release(),
            Step::VerdictTimeout => self.own_verdict_timeout(),
            Step::Timeout => {
                let accepted = self.own.as_ref().is_some_and(|own| own.accepted);
                self.finish_own(accepted);
            }
            Step::Track(x, y) => {
                if let Some(ghost) = &self.ghost {
                    ghost.move_to(&self.conn, x, y);
                }
                let skip = [self.source_window, self.catcher, self.grip];
                let ghost_window = self.ghost.as_ref().map(ghost::Ghost::window);
                if let Some(own) = &mut self.own {
                    track_target(&self.conn, &self.xdnd, &skip, ghost_window, own, x, y);
                }
            }
        }
    }

    fn own_release(&mut self) {
        enum Plan {
            Drop(u64),
            Reject(u64),
            End,
            Wait,
        }
        // The button is up; the drop decision does not need the grab, and a
        // grab held past the press would block the user's next real click.
        self.conn.ungrab_pointer();
        self.conn.unmap_window(self.grip);
        let plan = {
            let Some(own) = &mut self.own else {
                return;
            };
            match &own.target {
                Some(current) if own.accepted => Plan::Drop(current.window),
                // Released into a target whose first XdndStatus is still in
                // flight: wait out the grace for the real verdict instead of
                // leaving a drop the target may still accept.
                Some(_) if !own.status_seen => {
                    own.release_at = Some(Instant::now());
                    Plan::Wait
                }
                Some(current) => Plan::Reject(current.window),
                None => Plan::End,
            }
        };
        match plan {
            Plan::Drop(dest) => {
                if let Some(own) = &mut self.own {
                    own.send_drop(&self.conn, &self.xdnd, dest, 0);
                    trace::own_drop(own.operation.sequence, own.positions);
                }
            }
            Plan::Reject(dest) => {
                if let Some(own) = &mut self.own {
                    own.send_leave(&self.conn, &self.xdnd, dest);
                    trace::own_leave(own.operation.sequence, own.positions);
                }
                self.finish_own(false);
            }
            Plan::End => self.finish_own(false),
            Plan::Wait => {}
        }
    }

    /// The release grace elapsed without any XdndStatus: per spec a silent
    /// target is left, and the drag reports as not dropped.
    fn own_verdict_timeout(&mut self) {
        {
            let Some(own) = &mut self.own else {
                return;
            };
            if let Some(current) = &own.target {
                own.send_leave(&self.conn, &self.xdnd, current.window);
                trace::own_leave(own.operation.sequence, own.positions);
            }
        }
        self.finish_own(false);
    }

    pub(super) fn own_message(&mut self, kind: u64, data: [u32; 5]) {
        enum Resolve {
            None,
            Drop,
            Reject,
            Finished(bool),
        }
        let resolve = {
            let Some(own) = &mut self.own else {
                return;
            };
            if kind == self.xdnd.status {
                own.accepted = data[1] & 1 != 0;
                own.wants_position = data[1] & 2 != 0;
                own.status_seen = true;
                trace::own_status(own.operation.sequence, own.accepted, own.wants_position);
                if own.release_at.take().is_some() {
                    // The pending release got its verdict inside the grace.
                    if own.accepted {
                        Resolve::Drop
                    } else {
                        Resolve::Reject
                    }
                } else {
                    Resolve::None
                }
            } else if kind == self.xdnd.finished && own.awaiting_finished.is_some() {
                Resolve::Finished(data[1] & 1 != 0)
            } else {
                Resolve::None
            }
        };
        match resolve {
            Resolve::None => {}
            Resolve::Drop => {
                if let Some(own) = &mut self.own
                    && let Some(current) = &own.target
                {
                    own.send_drop(&self.conn, &self.xdnd, current.window, 0);
                    trace::own_drop(own.operation.sequence, own.positions);
                }
            }
            Resolve::Reject => {
                if let Some(own) = &mut self.own
                    && let Some(current) = &own.target
                {
                    own.send_leave(&self.conn, &self.xdnd, current.window);
                    trace::own_leave(own.operation.sequence, own.positions);
                }
                self.finish_own(false);
            }
            Resolve::Finished(dropped) => self.finish_own(dropped),
        }
    }
}

/// Track the window under our drag and keep the XDND conversation going. The
/// ghost floats over the real target, so its leaf is resolved see-through.
fn track_target(conn: &Conn, xdnd: &Xdnd, skip: &[u64], ghost: Option<u64>, own: &mut Own, x: i32, y: i32) {
    let found = match ghost {
        Some(window) => ghost::leaf_without_ghost(conn, window, skip, x, y)
            .and_then(|leaf| window::dest_from_leaf(conn, xdnd, leaf)),
        None => window::find_dest(conn, xdnd, skip),
    };
    let current = own.target.as_ref();
    match (found, current) {
        (Some((dest, version)), Some(now)) if now.window != dest => {
            own.send_leave(conn, xdnd, now.window);
            trace::own_leave(own.operation.sequence, own.positions);
            own.send_enter(conn, xdnd, dest, version);
            own.status_seen = false;
            own.send_position(conn, xdnd, dest, x, y);
            own.target = Some(source::Current { window: dest });
        }
        (Some((dest, version)), None) => {
            own.send_enter(conn, xdnd, dest, version);
            own.status_seen = false;
            own.send_position(conn, xdnd, dest, x, y);
            own.target = Some(source::Current { window: dest });
        }
        (Some((dest, _)), Some(_)) => {
            if own.position_due(x, y) {
                own.send_position(conn, xdnd, dest, x, y);
            }
        }
        (None, Some(now)) => {
            own.send_leave(conn, xdnd, now.window);
            trace::own_leave(own.operation.sequence, own.positions);
            own.target = None;
            own.accepted = false;
            own.status_seen = false;
        }
        (None, None) => {}
    }
}
