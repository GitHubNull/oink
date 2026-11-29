//! XFixes input regions: the XDND catcher strip must let pointer input pass
//! through to the window below while no drag is in flight, yet stay visible
//! to Chromium's WindowCache drag hit test, which requires the pointer inside
//! BOTH the bounding and input shape regions (see
//! doc/linux-x11/2026-11-29-window-cache-input-region.md).

use x11_dl::xfixes::Xlib as XFixes;
use x11_dl::xlib::Display;

const SHAPE_INPUT: i32 = 2;

/// XFixes entry points for toggling a window's input region.
pub(crate) struct Shape {
    xfixes: XFixes,
}

impl Shape {
    /// Absent XFixes degrades to the legacy always-capturing catcher; report
    /// instead of failing so the caller can keep the old behaviour.
    pub(crate) fn load(dpy: *mut Display) -> Option<Self> {
        let xfixes = XFixes::open().ok()?;
        let (mut event_base, mut error_base) = (0, 0);
        // SAFETY: dpy is open; both out pointers are writable stack variables.
        let present = unsafe { (xfixes.XFixesQueryExtension)(dpy, &mut event_base, &mut error_base) };
        if present == 0 {
            tracing::warn!("XFixes unavailable: the edge catcher keeps capturing edge clicks");
            return None;
        }
        Some(Self { xfixes })
    }

    /// `full=false` empties the window's input region so clicks pass through
    /// to whatever is stacked below; `full=true` restores the default
    /// window-rect region so drag hit tests can find the window again.
    pub(crate) fn input(&self, dpy: *mut Display, window: u64, full: bool) {
        if full {
            // SAFETY: a null region resets the shape to the server default.
            unsafe { (self.xfixes.XFixesSetWindowShapeRegion)(dpy, window, SHAPE_INPUT, 0, 0, 0) };
            return;
        }
        // SAFETY: a null rectangle list produces an empty server-side region.
        let region = unsafe { (self.xfixes.XFixesCreateRegion)(dpy, std::ptr::null_mut(), 0) };
        if region == 0 {
            tracing::debug!("XFixesCreateRegion failed; the catcher may capture input");
            return;
        }
        // SAFETY: SetWindowShapeRegion copies the region, so it can be
        // destroyed immediately afterwards.
        unsafe {
            (self.xfixes.XFixesSetWindowShapeRegion)(dpy, window, SHAPE_INPUT, 0, 0, region);
            (self.xfixes.XFixesDestroyRegion)(dpy, region);
        }
    }
}
