//! Catcher input-region state machine. The edge strip is click-transparent
//! at rest; while any pointer button is held the default region is restored
//! so shape-aware drag hit tests find the catcher (GTK's gdkdnd-x11.c and
//! Chromium's window_cache.cc both intersect the bounding AND input shape
//! regions). The flip must land between the source's button press and its
//! first drag motion: GTK hit-tests synchronously per motion, so a motion
//! that reaches the strip while the region is still empty is missed with no
//! retry. XI2 raw button events doorbell the loop (Conn::
//! select_raw_button_events), making the idle tick only a fallback.
//! Click-through parity is preserved by X11 grab semantics: the press window
//! holds an implicit grab, so the release reaches it even after the region
//! fills.
use crate::linux::shape::Shape;
use crate::linux::x11::Conn;

/// Button1..Button5 bits in the core XQueryPointer state mask.
const ANY_BUTTON: u32 = 0x1F00;

pub(super) struct CatcherInput {
    /// None keeps the legacy always-capturing behaviour on servers without
    /// the XFixes extension.
    shape: Option<Shape>,
    /// Whether the catcher windows currently accept pointer input. Starts
    /// false so a fresh catcher is born with the at-rest empty region (apply
    /// order: create, shape, map); a mid-drag replacement is born full
    /// because poll has already flipped this to true.
    full: bool,
}

impl CatcherInput {
    pub(super) fn load(conn: &Conn) -> Self {
        Self { shape: Shape::load(conn.raw().1), full: false }
    }

    /// Point one catcher window's input region at the current state.
    pub(super) fn apply(&self, conn: &Conn, window: u64) {
        if let Some(shape) = &self.shape {
            shape.input(conn.raw().1, window, self.full);
        }
    }

    /// Re-evaluate the region and, on change, re-apply it to every catcher
    /// window. `forced` marks own and held sessions: those keep the default
    /// region for the whole protocol exchange so an in-flight drag never
    /// changes shape mid-protocol.
    pub(super) fn poll(&mut self, conn: &Conn, forced: bool, windows: &[u64]) {
        let mask = conn.query_pointer_full().map(|(_, _, mask)| mask);
        let full = desired(forced, mask, self.full);
        if full == self.full {
            return;
        }
        self.full = full;
        for window in windows {
            self.apply(conn, *window);
        }
    }
}

fn desired(forced: bool, mask: Option<u32>, current: bool) -> bool {
    if forced {
        return true;
    }
    match mask {
        // A transient query failure must not flap the region mid-drag.
        None => current,
        Some(mask) => mask & ANY_BUTTON != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_follows_button_state_and_forced_sessions() {
        assert!(!desired(false, Some(0), true), "idle pointer empties the region");
        assert!(desired(false, Some(0x100), false), "any held button fills it");
        assert!(desired(true, Some(0), false), "own/held sessions force full");
        assert!(desired(false, None, true), "query failure keeps the last state");
        assert!(!desired(false, None, false));
    }
}
