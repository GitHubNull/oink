use super::*;
fn manifest() -> Manifest {
    Manifest {
        version: AppVersion {
            major: 1,
            minor: 0,
            patch: 0,
            build: 1,
        },
        images: vec![],
    }
}
fn located(line: u32, column: u32) -> PanicAt {
    PanicAt {
        line,
        column,
        ..PanicAt::NONE
    }
}
#[test]
fn bounded_capsule_off_stale_corrupt_and_repeated_faults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capsule");
    let c = Capture::default();
    c.record(CrashKind::RustPanic, 0, &located(9, 1));
    assert!(!path.exists());
    c.arm(
        &path,
        1,
        Component::Agent,
        BuildContext {
            app_version: manifest().version,
            os_version_class: OsVersionClass::Unknown,
        },
    )
    .unwrap();
    for _ in 0..100 {
        c.record(CrashKind::RustPanic, 0, &located(9, 1));
    }
    assert_eq!(std::fs::metadata(&path).unwrap().len(), SIZE as u64);
    let consent = ReportConsent {
        choice: Choice::Granted,
        policy_version: 3,
        generation: 1,
    };
    let (crash, _) = recover(&path, consent, &manifest(), OsVersionClass::Unknown, now()).unwrap();
    assert_eq!(crash.line, Some(9));
    assert!(
        recover(
            &path,
            ReportConsent {
                generation: 2,
                ..consent
            },
            &manifest(),
            OsVersionClass::Unknown,
            now()
        )
        .is_none()
    );
    c.disarm();
    assert!(!path.exists());
    c.record(CrashKind::RustPanic, 0, &located(1, 1));
    assert!(!path.exists());
}
#[test]
fn caught_panic_then_orderly_exit_never_leaves_a_report() {
    const KEY: &str = "OINK_TEST_CAUGHT_PANIC";
    if let Some(path) = std::env::var_os(KEY) {
        let capture = Capture::install();
        capture
            .arm(
                Path::new(&path),
                1,
                Component::Agent,
                BuildContext {
                    app_version: manifest().version,
                    os_version_class: OsVersionClass::Unknown,
                },
            )
            .unwrap();
        assert!(std::panic::catch_unwind(|| panic!("private handled error")).is_err());
        capture.disarm();
        assert!(!Path::new(&path).exists());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capsule");
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "capsule::tests::caught_panic_then_orderly_exit_never_leaves_a_report",
            "--nocapture",
        ])
        .env(KEY, &path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(!path.exists());
}
#[test]
fn panic_subprocess_capture() {
    const KEY: &str = "OINK_CRASH_UNIT_CHILD";
    if let Some(path) = std::env::var_os(KEY) {
        let capture = Capture::install();
        capture
            .arm(
                Path::new(&path),
                1,
                Component::Agent,
                BuildContext {
                    app_version: manifest().version,
                    os_version_class: OsVersionClass::Unknown,
                },
            )
            .unwrap();
        fatal_boundary(|| panic!("poison-private-content must never enter capsule"));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capsule");
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "capsule::tests::panic_subprocess_capture", "--nocapture"])
        .env(KEY, &path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.len(), SIZE);
    assert!(!String::from_utf8_lossy(&bytes).contains("poison"));
    let (crash, _) = recover(
        &path,
        ReportConsent {
            choice: Choice::Granted,
            policy_version: 3,
            generation: 1,
        },
        &manifest(),
        OsVersionClass::Unknown,
        now(),
    )
    .unwrap();
    // The location names the panicking file (this test), not just a line.
    assert_eq!(
        crash.source.as_ref().map(SourcePath::as_str),
        Some("oink-crash/src/capsule/tests.rs")
    );
    assert!(crash.line.is_some() && crash.column.is_some());
    assert!(Report::SafeCrash(crash).validate().is_ok());
}
