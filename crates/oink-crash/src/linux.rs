//! Fatal-signal numeric capsule writer for Linux.
//!
//! The handler runs in signal context: no allocator, no locks, no Xlib calls.
//! [`Capture::arm`](crate::capsule::Capture::arm) publishes an immutable
//! snapshot (a duplicated descriptor plus the fixed build identity); the
//! handler only CASes a written flag, encodes the fixed-size record on the
//! stack and `pwrite`s it. `SA_RESETHAND` restores the default disposition, so
//! re-raising keeps the original death semantics: the process dies, its X
//! connection closes and the server releases this client's passive grabs,
//! which is the existing input-recovery terminal semantics.
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use oink_telemetry::{BuildContext, Component, CrashKind};

use crate::capsule::{self, PanicAt};

struct Armed {
    fd: std::os::unix::io::RawFd,
    generation: u64,
    component: Component,
    build: BuildContext,
    capability: [u8; 32],
    written: AtomicBool,
}

static ARMED: AtomicPtr<Armed> = AtomicPtr::new(std::ptr::null_mut());

pub(crate) fn install() {
    // SAFETY: process-lifetime handler with the sigaction ABI for the fatal
    // signals; the displaced dispositions were the defaults.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handle as *const () as usize;
        action.sa_flags = libc::SA_SIGINFO | libc::SA_RESETHAND;
        libc::sigemptyset(&mut action.sa_mask);
        for signal in [libc::SIGSEGV, libc::SIGBUS, libc::SIGFPE, libc::SIGILL, libc::SIGABRT] {
            libc::sigaction(signal, &action, std::ptr::null_mut());
        }
    }
}

pub(crate) fn publish(
    file: &std::fs::File,
    generation: u64,
    component: Component,
    build: BuildContext,
    capability: [u8; 32],
) {
    use std::os::unix::io::AsRawFd;
    // The handler writes through its own descriptor so disarm closing the
    // armed file cannot turn into a write on a recycled descriptor number.
    // Neither the dup nor the snapshot is ever reclaimed: a racing handler may
    // hold either, and one leaked descriptor per re-arm is harmless for the
    // few arm cycles a process ever runs.
    // SAFETY: dup of a live descriptor owned by the caller.
    let fd = unsafe { libc::dup(file.as_raw_fd()) };
    if fd < 0 {
        return;
    }
    let armed = Box::into_raw(Box::new(Armed {
        fd,
        generation,
        component,
        build,
        capability,
        written: AtomicBool::new(false),
    }));
    let previous = ARMED.swap(armed, Ordering::AcqRel);
    if !previous.is_null() {
        // SAFETY: snapshots are never freed, so a stale pointer stays valid.
        unsafe { (*previous).written.store(true, Ordering::Release) };
    }
}

pub(crate) fn unpublish() {
    // Clearing the pointer stops new handler writes; the flag stops one that
    // loaded the pointer just before the swap. A handler that is already past
    // the CAS writes into the still-open dup of an unlinked file: an orphan
    // inode, never a path another process can observe.
    let armed = ARMED.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if !armed.is_null() {
        // SAFETY: snapshots are never freed.
        unsafe { (*armed).written.store(true, Ordering::Release) };
    }
}

/// The mutex-path record (a Rust panic about to abort) wins over the SIGABRT
/// the abort raises next: first writer keeps the capsule.
pub(crate) fn note_written() {
    let armed = ARMED.load(Ordering::Acquire);
    if !armed.is_null() {
        // SAFETY: snapshots are never freed.
        unsafe { (*armed).written.store(true, Ordering::Release) };
    }
}

unsafe extern "C" fn handle(signal: libc::c_int, _info: *mut libc::siginfo_t, _context: *mut libc::c_void) {
    let armed = ARMED.load(Ordering::Acquire);
    if !armed.is_null() {
        // SAFETY: snapshots are never freed; fields are read-only after publish.
        let armed = unsafe { &*armed };
        if !armed.written.swap(true, Ordering::AcqRel) {
            let bytes = capsule::encode(
                armed.generation,
                armed.component,
                CrashKind::NativeException,
                signal as u32,
                &PanicAt::NONE,
                oink_telemetry::now(),
                armed.build,
                armed.capability,
            );
            // SAFETY: fixed stack buffer and a live duplicated descriptor;
            // pwrite is async-signal-safe and takes no locks.
            unsafe {
                libc::pwrite(armed.fd, bytes.as_ptr().cast(), capsule::SIZE, 0);
            }
        }
    }
    // The signal stays blocked inside its own handler, so this raise pends;
    // returning delivers it with SIG_DFL (restored by SA_RESETHAND) and the
    // process dies with the original semantics, core dump policy included.
    // SAFETY: re-raising the signal being handled.
    unsafe {
        libc::raise(signal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oink_telemetry::capture::Manifest;
    use oink_telemetry::{AppVersion, Choice, OsVersionClass, Report, ReportConsent, SourcePath, now};
    use std::path::Path;

    fn build() -> BuildContext {
        BuildContext {
            app_version: AppVersion {
                major: 1,
                minor: 0,
                patch: 0,
                build: 1,
            },
            os_version_class: OsVersionClass::Linux,
        }
    }

    fn manifest() -> Manifest {
        Manifest {
            version: build().app_version,
            images: vec![],
        }
    }

    fn consent() -> ReportConsent {
        ReportConsent {
            choice: Choice::Granted,
            policy_version: 3,
            generation: 1,
        }
    }

    fn run_child(key: &str, test: &str) -> (std::process::Output, std::path::PathBuf, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("capsule");
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env(key, &path)
            .output()
            .unwrap();
        (output, path, dir)
    }

    fn armed_child(key: &str) -> Option<std::path::PathBuf> {
        let path = std::env::var_os(key).map(std::path::PathBuf::from)?;
        let capture = crate::capsule::Capture::install();
        capture.arm(&path, 1, Component::Agent, build()).unwrap();
        Some(path)
    }

    #[test]
    fn fatal_signal_child_writes_a_numeric_linux_capsule() {
        const KEY: &str = "OINK_LINUX_CRASH_UNIT_CHILD";
        if armed_child(KEY).is_some() {
            // SAFETY: isolated test child; SIGSEGV's default action would end
            // it regardless, the handler only adds the capsule write.
            unsafe { libc::raise(libc::SIGSEGV) };
            std::process::exit(4);
        }
        let (output, path, _dir) = run_child(KEY, "linux::tests::fatal_signal_child_writes_a_numeric_linux_capsule");
        assert!(!output.status.success());
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), capsule::SIZE);
        let (crash, _) =
            crate::capsule::recover(&path, consent(), &manifest(), OsVersionClass::Unknown, now()).unwrap();
        assert_eq!(crash.crash_kind, CrashKind::NativeException);
        assert_eq!(crash.exception_code, Some(libc::SIGSEGV as u32));
        assert_eq!(crash.build.os_version_class, OsVersionClass::Linux);
        assert!(crash.line.is_none() && crash.source.is_none());
        assert!(Report::SafeCrash(crash).validate().is_ok());
    }

    #[test]
    fn the_sigabrt_of_a_recorded_panic_never_overwrites_the_rust_panic() {
        const KEY: &str = "OINK_LINUX_CRASH_PANIC_CHILD";
        if armed_child(KEY).is_some() {
            crate::capsule::fatal_boundary(|| panic!("poison-private-content must never enter capsule"));
            std::process::exit(4);
        }
        let (output, path, _dir) = run_child(
            KEY,
            "linux::tests::the_sigabrt_of_a_recorded_panic_never_overwrites_the_rust_panic",
        );
        assert!(!output.status.success());
        let bytes = std::fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("poison"));
        let (crash, _) =
            crate::capsule::recover(&path, consent(), &manifest(), OsVersionClass::Unknown, now()).unwrap();
        assert_eq!(crash.crash_kind, CrashKind::RustPanic);
        assert_eq!(
            crash.source.as_ref().map(SourcePath::as_str),
            Some("oink-crash/src/linux.rs")
        );
        assert!(crash.line.is_some());
        assert!(Report::SafeCrash(crash).validate().is_ok());
    }

    #[test]
    fn disarm_stops_the_handler_and_removes_the_capsule() {
        const KEY: &str = "OINK_LINUX_CRASH_DISARM_CHILD";
        if let Some(path) = armed_child(KEY) {
            crate::capsule::Capture::install().disarm();
            assert!(!Path::new(&path).exists());
            // SAFETY: isolated test child; the handler must skip the write and
            // let the default action end the process.
            unsafe { libc::raise(libc::SIGSEGV) };
            std::process::exit(4);
        }
        let (output, path, _dir) = run_child(KEY, "linux::tests::disarm_stops_the_handler_and_removes_the_capsule");
        assert!(!output.status.success());
        assert!(!path.exists());
    }
}
