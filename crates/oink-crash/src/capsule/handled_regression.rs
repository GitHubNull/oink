use super::*;
#[test]
fn a_caught_panic_followed_by_abnormal_exit_is_not_a_fatal_report() {
    const CHILD: &str = "OINK_CAUGHT_PANIC_UNIT_CHILD";
    if let Some(path) = std::env::var_os(CHILD) {
        let capture = Capture::install();
        capture
            .arm(
                Path::new(&path),
                1,
                Component::Agent,
                BuildContext {
                    app_version: AppVersion {
                        major: 0,
                        minor: 1,
                        patch: 0,
                        build: 1,
                    },
                    os_version_class: OsVersionClass::Unknown,
                },
            )
            .unwrap();
        assert!(std::panic::catch_unwind(|| panic!("private handled error")).is_err());
        std::process::exit(77);
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("capsule");
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "capsule::handled_regression::a_caught_panic_followed_by_abnormal_exit_is_not_a_fatal_report",
            "--nocapture",
        ])
        .env(CHILD, &path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(77));
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes, [0; SIZE]);
    assert!(
        recover(
            &path,
            ReportConsent {
                choice: Choice::Granted,
                policy_version: POLICY_VERSION,
                generation: 1
            },
            &Manifest {
                version: AppVersion {
                    major: 0,
                    minor: 1,
                    patch: 0,
                    build: 1
                },
                images: vec![]
            },
            OsVersionClass::Unknown,
            now()
        )
        .is_none()
    );
}
