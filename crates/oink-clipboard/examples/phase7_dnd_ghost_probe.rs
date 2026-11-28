//! Phase 7 drag ghost probe: drives the product DnD backend as a source with
//! remote drag artwork inside the disposable Xephyr session. Emits one JSON
//! object per line; payloads are reported as lengths and SHA-256 only.
//!
//!   phase7_dnd_ghost_probe --x N --y N --image PATH --w F --h F --hx F --hy F [--gen N] [--file PATH]
//!
//! Without `--file` the drag offers text/plain; with it the drag offers the
//! file as text/uri-list, which is what a real file-manager target accepts.
//!
//! Then reads one JSON command per line on stdin:
//!   {"cmd":"move","x":N,"y":N} {"cmd":"release"} {"cmd":"cancel"}
//!   {"cmd":"inspect"}                    # report override-redirect root children
//!   {"cmd":"image","path":P,"w":F,"h":F,"hx":F,"hy":F}   # update_target_image
//!   {"cmd":"quit"}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("phase7_dnd_ghost_probe is Linux/X11 only");
    std::process::exit(2);
}

#[cfg(target_os = "linux")]
fn main() {
    imp::run();
}

#[cfg(target_os = "linux")]
mod imp {
    use oink_clipboard::ClipData;
    use oink_clipboard::dnd::{self, DragOperation, DragOps, DragSpec, PlatformDndEvent};
    use oink_foundation::Point;
    use oink_foundation::clipboard::FileEntry;
    use oink_foundation::dnd::DragImage;
    use oink_foundation::input::{InjectEvent, MouseButton};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;
    use std::io::{self, BufRead, Write};
    use std::sync::Arc;

    const TEXT: &str = "oink-phase7-ghost-text";
    const GENERATION_ATOM: &str = "_OINK_TEST_DND_GENERATION";

    pub(crate) fn run() {
        // XInitThreads must precede the process's first Xlib call; the backend
        // thread races the probe's own XTest connection otherwise.
        let xlib = x11_dl::xlib::Xlib::open().expect("libX11");
        // SAFETY: no arguments; called before any other Xlib call here.
        unsafe { (xlib.XInitThreads)() };
        // The numeric-only oink_dnd_x11 events explain ghost degradation.
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_max_level(tracing::Level::INFO)
            .init();
        let mut args = std::env::args().skip(1);
        let mut opts = HashMap::new();
        while let Some(arg) = args.next() {
            let Some(name) = arg.strip_prefix("--") else {
                emit(json!({"event": "error", "reason": "unexpected argument", "arg": arg}));
                std::process::exit(2);
            };
            let Some(value) = args.next() else {
                emit(json!({"event": "error", "reason": "missing option value", "option": name}));
                std::process::exit(2);
            };
            opts.insert(name.to_owned(), value);
        }
        if let Err(error) = source(&opts) {
            emit(json!({
                "event": "error",
                "kind": format!("{:?}", error.kind()),
                "reason": error.to_string(),
            }));
            std::process::exit(1);
        }
    }

    fn number(opts: &HashMap<String, String>, name: &str) -> io::Result<f64> {
        opts.get(name)
            .map(|text| text.parse().map_err(|_| bad_input(name)))
            .transpose()
            .map(|value| value.unwrap_or(0.0))
    }

    fn bad_input(name: &str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, name.to_string())
    }

    fn emit(value: Value) {
        let stdout = io::stdout();
        let mut guard = stdout.lock();
        let _ = writeln!(guard, "{value}");
        let _ = guard.flush();
    }

    fn digest(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn image_from(opts: &HashMap<String, String>) -> io::Result<DragImage> {
        let path = opts.get("image").ok_or_else(|| bad_input("image"))?;
        let png = std::fs::read(path)?;
        Ok(DragImage {
            png: Arc::new(png),
            width: number(opts, "w")?,
            height: number(opts, "h")?,
            hotspot_x: number(opts, "hx")?,
            hotspot_y: number(opts, "hy")?,
        })
    }

    fn items_from(opts: &HashMap<String, String>) -> io::Result<(Vec<ClipData>, usize, String)> {
        let Some(file) = opts.get("file") else {
            return Ok((
                vec![ClipData::Text(TEXT.to_owned())],
                TEXT.len(),
                digest(TEXT.as_bytes()),
            ));
        };
        let path = std::path::Path::new(file);
        let metadata = std::fs::metadata(path)?;
        let name = path
            .file_name()
            .ok_or_else(|| bad_input("file"))?
            .to_string_lossy()
            .into_owned();
        let payload = std::fs::read(path)?;
        let digest = digest(&payload);
        let entry = FileEntry {
            path: name,
            is_dir: metadata.is_dir(),
            size: metadata.len(),
            modified_ms: None,
            local_path: Some(path.to_path_buf()),
        };
        Ok((vec![ClipData::Files(vec![entry])], payload.len(), digest))
    }

    fn source(opts: &HashMap<String, String>) -> io::Result<()> {
        let backend = dnd::platform_dnd().map_err(|error| io::Error::other(format!("{error:?}")))?;
        let xtest = Arc::new(XTest::open()?);
        let injector: dnd::Injector = {
            let xtest = xtest.clone();
            Arc::new(move |event| xtest.inject(event))
        };
        let (items, payload_length, payload_digest) = items_from(opts)?;
        backend
            .start(
                Arc::new(move |event| {
                    if let PlatformDndEvent::Ended { operation, dropped } = event {
                        emit(json!({
                            "event": "ended",
                            "operation": operation.sequence,
                            "dropped": dropped,
                        }));
                    }
                }),
                injector,
            )
            .map_err(|error| io::Error::other(format!("{error:?}")))?;
        backend.set_target_image(Some(image_from(opts)?));
        let spec = DragSpec {
            operation: DragOperation::new(),
            at: Point::new(number(opts, "x")?, number(opts, "y")?),
            items,
            files: None,
            native: None,
            ops: DragOps::COPY,
        };
        let operation = spec.operation;
        backend
            .begin(spec)
            .map_err(|error| io::Error::other(format!("{error:?}")))?;
        let generation = opts
            .get("gen")
            .map(|text| text.parse::<u64>())
            .transpose()
            .map_err(|_| bad_input("gen"))?;
        let owner = xtest.mark_generation(generation)?;
        emit(json!({
            "event": "begin-ack",
            "operation": operation.sequence,
            "selection_owner": owner,
            "generation": generation.unwrap_or(0),
            "length": payload_length,
            "sha256": payload_digest,
        }));
        let (command_tx, command_rx) = std::sync::mpsc::channel::<io::Result<Value>>();
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                let line = line.map_err(|error| error.to_string());
                let parsed = line.and_then(|line| serde_json::from_str(&line).map_err(|error| error.to_string()));
                if command_tx.send(parsed.map_err(io::Error::other)).is_err() {
                    break;
                }
            }
        });
        // Unlike the phase 5 source probe this one keeps serving commands
        // after the drag ends: the scenarios inspect ghost teardown post-end.
        loop {
            let command = match command_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(command) => command?,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            };
            let name = command.get("cmd").and_then(Value::as_str).unwrap_or_default();
            match name {
                "move" => {
                    let at = Point::new(
                        command.get("x").and_then(Value::as_f64).unwrap_or_default(),
                        command.get("y").and_then(Value::as_f64).unwrap_or_default(),
                    );
                    if let Err(error) = xtest.inject(&InjectEvent::MoveTo { pos: at }) {
                        emit(json!({"event": "error", "cmd": "move", "reason": error}));
                    }
                }
                "release" => {
                    if let Err(error) = xtest.inject(&InjectEvent::Button {
                        button: MouseButton::Left,
                        pressed: false,
                    }) {
                        emit(json!({"event": "error", "cmd": "release", "reason": error}));
                    }
                }
                "cancel" => {
                    let ok = backend.cancel();
                    emit(json!({"event": "cancel-ack", "operation": operation.sequence, "ok": ok}));
                }
                "inspect" => emit(xtest.inspect_overrides()),
                "image" => {
                    let mut image_opts = HashMap::new();
                    for key in ["path", "w", "h", "hx", "hy"] {
                        if let Some(value) = command.get(key).and_then(Value::as_str) {
                            image_opts.insert(if key == "path" { "image" } else { key }.to_owned(), value.to_owned());
                        }
                    }
                    match image_from(&image_opts) {
                        Ok(image) => {
                            backend.update_target_image(operation, image);
                            emit(json!({"event": "image-ack", "operation": operation.sequence}));
                        }
                        Err(error) => emit(json!({"event": "error", "cmd": "image", "reason": error.to_string()})),
                    }
                }
                "quit" => return Ok(()),
                other => emit(json!({"event": "error", "reason": "unknown command", "cmd": other})),
            }
        }
    }

    /// XTEST injection plus the override-redirect introspection used to
    /// observe the ghost window from outside the backend.
    struct XTest {
        xlib: x11_dl::xlib::Xlib,
        xtest: x11_dl::xtest::Xf86vmode,
        display: *mut x11_dl::xlib::Display,
    }

    // SAFETY: the raw display pointer is only touched under the Xlib locks
    // held by XInitThreads, and each method borrows &self for the call.
    unsafe impl Send for XTest {}
    // SAFETY: as for Send; every use serializes on the same locks.
    unsafe impl Sync for XTest {}

    impl XTest {
        fn open() -> io::Result<Self> {
            let xlib = x11_dl::xlib::Xlib::open().map_err(io::Error::other)?;
            // SAFETY: XInitThreads ran in the backend process init; the display
            // pointer is only used from inject/inspect with Xlib locks.
            let display = unsafe { (xlib.XOpenDisplay)(std::ptr::null()) };
            if display.is_null() {
                return Err(io::Error::new(io::ErrorKind::NotConnected, "XOpenDisplay failed"));
            }
            let xtest = x11_dl::xtest::Xf86vmode::open().map_err(io::Error::other)?;
            Ok(Self { xlib, xtest, display })
        }

        fn inject(&self, event: &InjectEvent) -> Result<(), String> {
            let ok = match event {
                InjectEvent::MoveTo { pos } => {
                    // SAFETY: display is open; XTEST reports success nonzero.
                    unsafe {
                        (self.xtest.XTestFakeMotionEvent)(
                            self.display,
                            -1,
                            pos.x.round() as i32,
                            pos.y.round() as i32,
                            0,
                        )
                    }
                }
                InjectEvent::Button { button, pressed } => {
                    let number = match button {
                        MouseButton::Left => 1,
                        MouseButton::Right => 3,
                        MouseButton::Middle => 2,
                        MouseButton::Back => 8,
                        MouseButton::Forward => 9,
                        _ => return Err("unsupported button".to_owned()),
                    };
                    // SAFETY: display is open; XTEST reports success nonzero.
                    unsafe { (self.xtest.XTestFakeButtonEvent)(self.display, number, i32::from(*pressed), 0) }
                }
                _ => return Err("unsupported inject event".to_owned()),
            };
            // SAFETY: display is open.
            unsafe { (self.xlib.XFlush)(self.display) };
            if ok == 0 {
                return Err("XTEST injection rejected".to_owned());
            }
            Ok(())
        }

        fn mark_generation(&self, generation: Option<u64>) -> io::Result<u64> {
            let selection = self.intern("XdndSelection")?;
            // SAFETY: the display is open; the call only reads server state.
            let owner = unsafe { (self.xlib.XGetSelectionOwner)(self.display, selection) };
            if owner == 0 {
                return Err(io::Error::new(io::ErrorKind::NotFound, "XdndSelection has no owner"));
            }
            if let Some(generation) = generation {
                let atom = self.intern(GENERATION_ATOM)?;
                let value = generation as std::ffi::c_ulong;
                // SAFETY: owner is a live window id returned by the server.
                unsafe {
                    (self.xlib.XChangeProperty)(
                        self.display,
                        owner,
                        atom,
                        6, // XA_CARDINAL
                        32,
                        0, // PropModeReplace
                        &value as *const std::ffi::c_ulong as *const u8,
                        1,
                    );
                    (self.xlib.XSync)(self.display, 0);
                }
            }
            Ok(owner)
        }

        /// Every override-redirect root child with its geometry; in the
        /// disposable session only the product ghost matches.
        fn inspect_overrides(&self) -> Value {
            let mut windows = Vec::new();
            // SAFETY: the display is open; the root window id is server-owned.
            let root = unsafe { (self.xlib.XDefaultRootWindow)(self.display) };
            let (mut root_return, mut parent_return) = (0u64, 0u64);
            let mut children: *mut u64 = std::ptr::null_mut();
            let mut count = 0u32;
            // SAFETY: all out pointers are valid stack variables.
            let ok = unsafe {
                (self.xlib.XQueryTree)(
                    self.display,
                    root,
                    &mut root_return,
                    &mut parent_return,
                    &mut children,
                    &mut count,
                )
            };
            if ok != 0 && !children.is_null() {
                // SAFETY: the library returned `count` window ids.
                let ids = unsafe { std::slice::from_raw_parts(children, count as usize) }.to_vec();
                // SAFETY: children came from XQueryTree.
                unsafe { (self.xlib.XFree)(children.cast()) };
                for id in ids {
                    // SAFETY: attributes is a valid out pointer; a stale id
                    // just fails the call.
                    let mut attrs: x11_dl::xlib::XWindowAttributes = unsafe { std::mem::zeroed() };
                    // SAFETY: attrs is zeroed-valid; the call fills it or fails.
                    if unsafe { (self.xlib.XGetWindowAttributes)(self.display, id, &mut attrs) } == 0 {
                        continue;
                    }
                    windows.push(json!({
                        "id": id,
                        "x": attrs.x,
                        "y": attrs.y,
                        "width": attrs.width,
                        "height": attrs.height,
                        "depth": attrs.depth,
                        "override": attrs.override_redirect != 0,
                        "viewable": attrs.map_state == x11_dl::xlib::IsViewable,
                    }));
                }
            }
            json!({"event": "ghost", "windows": windows})
        }

        fn intern(&self, name: &str) -> io::Result<u64> {
            let name = std::ffi::CString::new(name).map_err(|_| bad_input("atom name"))?;
            // SAFETY: name is NUL-terminated; the atom is server-owned.
            let atom = unsafe { (self.xlib.XInternAtom)(self.display, name.as_ptr(), 0) };
            if atom == 0 {
                return Err(io::Error::new(io::ErrorKind::NotFound, "atom missing"));
            }
            Ok(atom)
        }
    }

    impl Drop for XTest {
        fn drop(&mut self) {
            // SAFETY: the display was opened by this struct and no thread uses
            // it after the last call returned.
            unsafe { (self.xlib.XCloseDisplay)(self.display) };
        }
    }
}
