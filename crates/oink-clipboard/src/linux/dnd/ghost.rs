//! Win→Linux drag ghost: an override-redirect depth-32 ARGB window showing
//! the remote drag image and following the pointer. Decode, scaling and
//! premultiplication run on the caller thread ([`prepare`]); the drag thread
//! only issues Xlib calls. Without a depth-32 visual the drag runs ghostless.
use oink_foundation::dnd::DragImage;
use x11_dl::xlib::{self, XSetWindowAttributes, XVisualInfo};

use crate::linux::x11::Conn;

/// Numeric-only log codes on the `oink_dnd_x11` target (C4 wave whitelists).
const GHOST_CREATED: u64 = 1;
const GHOST_NO_VISUAL: u64 = 2;
const GHOST_REJECTED: u64 = 3;
const GHOST_DESTROYED: u64 = 4;

/// Logical-size premultiplied pixels ready for XPutImage; decoded on the
/// caller thread so the drag thread never parses PNG data.
pub(super) struct Prepared {
    width: u32,
    height: u32,
    hotspot: (f64, f64),
    /// 0xAARRGGBB words; little-endian depth-32 TrueColor wants B,G,R,A bytes.
    pixels: Vec<u32>,
}

/// Decode, bound, scale to the logical size and premultiply one drag image.
/// None rejects the artwork; the drag itself is never affected.
pub(super) fn prepare(image: &DragImage) -> Option<Prepared> {
    let prepared = prepare_inner(image);
    if prepared.is_none() {
        tracing::info!(
            target: "oink_dnd_x11",
            kind = GHOST_REJECTED,
            bytes = image.png.len() as u64,
            "dnd ghost"
        );
    }
    prepared
}

fn prepare_inner(image: &DragImage) -> Option<Prepared> {
    if !image.valid() {
        return None;
    }
    let (width, height, rgba) = decode(&image.png)?;
    let out_w = logical(image.width)?;
    let out_h = logical(image.height)?;
    let pixels = premultiply(&rgba, width, height, out_w, out_h);
    Some(Prepared {
        width: out_w,
        height: out_h,
        hotspot: (
            image.hotspot_x.clamp(0.0, f64::from(out_w)),
            image.hotspot_y.clamp(0.0, f64::from(out_h)),
        ),
        pixels,
    })
}

/// PNG → straight RGBA bytes; mirrors the Windows decoder's transform and
/// bounds so both platforms accept exactly the same artwork.
pub(super) fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().ok()?;
    let limit = u64::from(DragImage::MAX_PIXELS);
    if u64::from(header.width) > limit || u64::from(header.height) > limit {
        return None;
    }
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    if u64::from(info.width) > limit || u64::from(info.height) > limit {
        return None;
    }
    let count = info.width as usize * info.height as usize;
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == count * 4).then_some((info.width, info.height, rgba))
}

fn logical(value: f64) -> Option<u32> {
    (value.is_finite() && value > 0.0 && value <= f64::from(DragImage::MAX_PIXELS))
        .then(|| value.round().clamp(1.0, f64::from(DragImage::MAX_PIXELS)) as u32)
}

/// Nearest-neighbor scale to the logical size, premultiplied into 0xAARRGGBB
/// words (little-endian B,G,R,A bytes, the depth-32 TrueColor layout).
fn premultiply(rgba: &[u8], width: u32, height: u32, out_w: u32, out_h: u32) -> Vec<u32> {
    let mut out = vec![0u32; out_w as usize * out_h as usize];
    for oy in 0..out_h {
        let sy = u64::from(oy) * u64::from(height) / u64::from(out_h);
        for ox in 0..out_w {
            let sx = u64::from(ox) * u64::from(width) / u64::from(out_w);
            let at = ((sy as u32 * width + sx as u32) * 4) as usize;
            let (r, g, b, a) = (rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]);
            let blend = |channel: u8| (u32::from(channel) * u32::from(a) + 127) / 255;
            out[oy as usize * out_w as usize + ox as usize] =
                (u32::from(a) << 24) | (blend(r) << 16) | (blend(g) << 8) | blend(b);
        }
    }
    out
}

fn origin(at: (i32, i32), hotspot: (f64, f64)) -> (i32, i32) {
    (
        (f64::from(at.0) - hotspot.0).round() as i32,
        (f64::from(at.1) - hotspot.1).round() as i32,
    )
}

/// One mapped ghost window plus the resources its background depends on.
pub(super) struct Ghost {
    window: u64,
    colormap: u64,
    pixmap: u64,
    hotspot: (f64, f64),
}

impl Ghost {
    /// Draw the prepared image into a fresh override-redirect window anchored
    /// at the drag point. None when the server has no depth-32 TrueColor
    /// visual (structured log); the drag then runs without a ghost.
    pub(super) fn create(conn: &Conn, prepared: &Prepared, at: (i32, i32)) -> Option<Ghost> {
        let (xlib, dpy) = conn.raw();
        let root = conn.root_window();
        let (width, height) = (prepared.width, prepared.height);
        // SAFETY: XVisualInfo is plain C data; zeroed is a valid value.
        let mut info: XVisualInfo = unsafe { std::mem::zeroed() };
        // SAFETY: dpy is open on this thread; info is a valid out pointer.
        let screen = unsafe { (xlib.XDefaultScreen)(dpy) };
        // SAFETY: see above.
        let found = unsafe { (xlib.XMatchVisualInfo)(dpy, screen, 32, xlib::TrueColor, &mut info) };
        if found == 0 || info.visual.is_null() {
            tracing::info!(target: "oink_dnd_x11", kind = GHOST_NO_VISUAL, "dnd ghost");
            return None;
        }
        // SAFETY: info.visual came from the server for this screen.
        let colormap = unsafe { (xlib.XCreateColormap)(dpy, root, info.visual, xlib::AllocNone) };
        if colormap == 0 {
            return None;
        }
        // SAFETY: root is a valid drawable; depth 32 matches the visual.
        let pixmap = unsafe { (xlib.XCreatePixmap)(dpy, root, width, height, 32) };
        if pixmap == 0 {
            // SAFETY: colormap was created on this connection.
            unsafe { (xlib.XFreeColormap)(dpy, colormap) };
            return None;
        }
        let ghost = upload(conn, pixmap, &info, prepared)
            .and_then(|()| map_window(conn, &info, colormap, pixmap, prepared, at));
        let Some(ghost) = ghost else {
            // SAFETY: both resources were created on this connection above.
            unsafe {
                (xlib.XFreePixmap)(dpy, pixmap);
                (xlib.XFreeColormap)(dpy, colormap);
            }
            return None;
        };
        tracing::info!(target: "oink_dnd_x11", kind = GHOST_CREATED,
            width = u64::from(width), height = u64::from(height), "dnd ghost");
        Some(ghost)
    }

    pub(super) fn window(&self) -> u64 {
        self.window
    }

    /// Re-anchor the window so the pointer sits on the image hotspot.
    pub(super) fn move_to(&self, conn: &Conn, x: i32, y: i32) {
        let (xlib, dpy) = conn.raw();
        let (gx, gy) = origin((x, y), self.hotspot);
        // SAFETY: window was created on this connection.
        unsafe { (xlib.XMoveWindow)(dpy, self.window, gx, gy) };
    }

    pub(super) fn destroy(self, conn: &Conn) {
        let (xlib, dpy) = conn.raw();
        // SAFETY: all three resources were created on this connection; the
        // window goes first so it never references a freed background pixmap.
        unsafe {
            (xlib.XDestroyWindow)(dpy, self.window);
            (xlib.XFreePixmap)(dpy, self.pixmap);
            (xlib.XFreeColormap)(dpy, self.colormap);
        }
        tracing::info!(target: "oink_dnd_x11", kind = GHOST_DESTROYED, "dnd ghost");
    }
}

/// Fill the pixmap with the premultiplied pixels through a temporary GC.
fn upload(conn: &Conn, pixmap: u64, info: &XVisualInfo, prepared: &Prepared) -> Option<()> {
    let (xlib, dpy) = conn.raw();
    let bytes = prepared.pixels.len() * 4;
    // SAFETY: XDestroyImage releases the buffer through Xfree, which is the
    // same allocator on every supported platform, so malloc it here.
    let data = unsafe { libc::malloc(bytes) } as *mut u8;
    if data.is_null() {
        return None;
    }
    // SAFETY: data has exactly `bytes` writable bytes; pixels is that long.
    unsafe {
        std::ptr::copy_nonoverlapping(prepared.pixels.as_ptr() as *const u8, data, bytes);
    }
    // SAFETY: visual is live; data ownership moves to the image on success.
    let image = unsafe {
        (xlib.XCreateImage)(
            dpy,
            info.visual,
            32,
            xlib::ZPixmap,
            0,
            data as *mut std::ffi::c_char,
            prepared.width,
            prepared.height,
            32,
            0,
        )
    };
    if image.is_null() {
        // SAFETY: ownership stayed with us on failure.
        unsafe { libc::free(data as *mut std::ffi::c_void) };
        return None;
    }
    // SAFETY: pixmap is a valid drawable for a fresh GC with default values.
    let gc = unsafe { (xlib.XCreateGC)(dpy, pixmap, 0, std::ptr::null_mut()) };
    if gc.is_null() {
        // SAFETY: image owns data; destroying it frees both.
        unsafe { (xlib.XDestroyImage)(image) };
        return None;
    }
    // SAFETY: image covers the whole pixmap; the call copies the pixels.
    unsafe {
        (xlib.XPutImage)(
            dpy,
            pixmap,
            gc,
            image,
            0,
            0,
            0,
            0,
            prepared.width,
            prepared.height,
        );
        (xlib.XFreeGC)(dpy, gc);
        (xlib.XDestroyImage)(image);
    }
    Some(())
}

fn map_window(
    conn: &Conn,
    info: &XVisualInfo,
    colormap: u64,
    pixmap: u64,
    prepared: &Prepared,
    at: (i32, i32),
) -> Option<Ghost> {
    let (xlib, dpy) = conn.raw();
    let (gx, gy) = origin(at, prepared.hotspot);
    // SAFETY: zeroed attributes plus exactly the four initialized fields and
    // mask bits below; visual/colormap/pixmap are live server resources.
    let mut attrs: XSetWindowAttributes = unsafe { std::mem::zeroed() };
    attrs.background_pixmap = pixmap;
    // A depth-32 child of a depth-24 root inherits a depth-mismatched
    // CopyFromParent border pixmap (BadMatch even at width zero); a solid
    // border pixel replaces it (None is not a legal border pixmap).
    attrs.border_pixel = 0;
    attrs.colormap = colormap;
    attrs.override_redirect = 1;
    // SAFETY: see the attribute initialization above.
    let window = unsafe {
        (xlib.XCreateWindow)(
            dpy,
            conn.root_window(),
            gx,
            gy,
            prepared.width,
            prepared.height,
            0,
            32,
            xlib::InputOutput as u32,
            info.visual,
            xlib::CWBackPixmap | xlib::CWBorderPixel | xlib::CWColormap | xlib::CWOverrideRedirect,
            &mut attrs,
        )
    };
    if window == 0 {
        return None;
    }
    conn.map_raised(window);
    Some(Ghost {
        window,
        colormap,
        pixmap,
        hotspot: prepared.hotspot,
    })
}

/// The window under the pointer as if the ghost (and the ordinary skip list)
/// were not mapped. The ghost is a root child floating over the pointer, so
/// the sprite trace leaves the real windows' subtrees and the server reports
/// no child at those levels; every level instead translates the pointer
/// geometrically and scans the stacking order below whatever covers it.
pub(super) fn leaf_without_ghost(
    conn: &Conn,
    ghost: u64,
    skip: &[u64],
    x: i32,
    y: i32,
) -> Option<u64> {
    let mut window = child_below(conn, conn.root_window(), ghost, skip, x, y)?;
    let mut depth = 0;
    while depth < 32 {
        let Some(child) = child_below(conn, window, ghost, skip, x, y) else {
            break;
        };
        window = child;
        depth += 1;
    }
    Some(window)
}

/// The topmost child of `window` containing the pointer `(x, y)` in root
/// coordinates, looking through the ghost and the skip windows.
fn child_below(conn: &Conn, window: u64, ghost: u64, skip: &[u64], x: i32, y: i32) -> Option<u64> {
    let (px, py, top) = translate(conn, window, x, y)?;
    if top != 0 && top != ghost && !skip.contains(&top) {
        return Some(top);
    }
    // The topmost window at the point is ours: scan the stacking order below
    // it for the topmost viewable foreign window containing the point.
    let mut tree = conn.query_tree(window);
    if let Some(hidden) = tree.iter().position(|&entry| entry == top) {
        tree.truncate(hidden);
    }
    for &candidate in tree.iter().rev() {
        if candidate == ghost || skip.contains(&candidate) {
            continue;
        }
        let Some((cx, cy, width, height, viewable)) = placement(conn, candidate) else {
            continue;
        };
        if viewable && px >= cx && px < cx + width as i32 && py >= cy && py < cy + height as i32 {
            return Some(candidate);
        }
    }
    None
}

/// Pointer root coordinates expressed in `window`'s frame, plus the topmost
/// mapped child of `window` that geometrically contains the point.
fn translate(conn: &Conn, window: u64, x: i32, y: i32) -> Option<(i32, i32, u64)> {
    let (xlib, dpy) = conn.raw();
    let (mut px, mut py) = (0i32, 0i32);
    let mut child = 0u64;
    // SAFETY: all out pointers are valid stack variables.
    let ok = unsafe {
        (xlib.XTranslateCoordinates)(
            dpy,
            conn.root_window(),
            window,
            x,
            y,
            &mut px,
            &mut py,
            &mut child,
        )
    };
    (ok != 0).then_some((px, py, child))
}

fn placement(conn: &Conn, window: u64) -> Option<(i32, i32, u32, u32, bool)> {
    let (xlib, dpy) = conn.raw();
    let mut attrs = std::mem::MaybeUninit::<xlib::XWindowAttributes>::zeroed();
    // SAFETY: XGetWindowAttributes fills the structure on success.
    let ok = unsafe { (xlib.XGetWindowAttributes)(dpy, window, attrs.as_mut_ptr()) };
    if ok == 0 {
        return None;
    }
    // SAFETY: the call succeeded and initialized the structure.
    let attrs = unsafe { attrs.assume_init() };
    Some((
        attrs.x,
        attrs.y,
        attrs.width as u32,
        attrs.height as u32,
        attrs.map_state == xlib::IsViewable,
    ))
}

#[cfg(test)]
mod tests;
