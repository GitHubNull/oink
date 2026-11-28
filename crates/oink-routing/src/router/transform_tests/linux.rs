//! Linux slot routing: the slot follows the target machine's OS, a Linux
//! source defaults to identity, and wheel reversal reads the Linux slot.
use super::*;

#[test]
fn linux_target_slot_drives_the_injection_table() {
    let mut r = router(Os::Linux);
    r.test_connect(SOURCE, 0);
    r.peers.get_mut(&SOURCE).unwrap().os = Os::MacOS;
    let mut s = InputTransform::initial("macos");
    // The macOS→Windows preset table must not leak into a Linux target.
    assert_eq!(s.windows.keyboard.map(KeyCode::RIGHT_GUI), KeyCode::RIGHT_CTRL);
    s.linux.keyboard = custom(KeyCode::RIGHT_GUI, KeyCode::RIGHT_ALT);
    r.set_input_transforms([(SOURCE, s)].into());
    r.target_key(SOURCE, KeyCode::RIGHT_GUI, true);
    r.target_key(SOURCE, KeyCode::RIGHT_GUI, false);
    assert_eq!(keys(&mut r), [(KeyCode::RIGHT_ALT, true), (KeyCode::RIGHT_ALT, false)]);
}

#[test]
fn linux_source_defaults_keep_the_identity_table_for_every_target() {
    for target_os in [Os::MacOS, Os::Windows, Os::Linux] {
        let mut r = router(target_os);
        r.test_connect(SOURCE, 0);
        r.peers.get_mut(&SOURCE).unwrap().os = Os::Linux;
        r.set_input_transforms(HashMap::new());
        r.target_key(SOURCE, KeyCode::LEFT_GUI, true);
        r.target_key(SOURCE, KeyCode::LEFT_GUI, false);
        assert_eq!(keys(&mut r), [(KeyCode::LEFT_GUI, true), (KeyCode::LEFT_GUI, false)]);
    }
}

#[test]
fn linux_target_wheel_reversal_reads_the_linux_slot() {
    let mut r = router(Os::Linux);
    let mut s = InputTransform::initial("windows");
    s.windows.reverse_wheel = true;
    r.set_input_transforms([(SOURCE, s)].into());
    r.inject_scroll(
        SOURCE,
        SourceKind::Mouse,
        2.,
        3.,
        ScrollAmount::Lines,
        ScrollPhase::None,
        None,
    );
    assert!(
        r.drain_outputs()
            .iter()
            .any(|o| matches!(o, Output::Inject(InjectEvent::Scroll { dx, dy, .. }) if dx.signum() == 1. && dy.signum() == 1.)),
        "the Windows slot must not reverse a Linux target"
    );
    let mut s = InputTransform::initial("windows");
    s.linux.reverse_wheel = true;
    r.set_input_transforms([(SOURCE, s)].into());
    r.inject_scroll(
        SOURCE,
        SourceKind::Mouse,
        2.,
        3.,
        ScrollAmount::Lines,
        ScrollPhase::None,
        None,
    );
    assert!(r.drain_outputs().iter().any(
        |o| matches!(o, Output::Inject(InjectEvent::Scroll { dx, dy, .. }) if dx.signum() == -1. && dy.signum() == -1.)
    ));
}

#[test]
fn os_parse_roundtrips_linux_without_touching_other() {
    assert_eq!(Os::parse("linux"), Os::Linux);
    assert_eq!(Os::Linux.as_str(), "linux");
    assert_eq!(Os::parse("future-os"), Os::Other);
}
