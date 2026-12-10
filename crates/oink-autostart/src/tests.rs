use super::*;

#[test]
fn login_respawn_has_no_arguments_and_carries_the_hidden_start_marker() {
    let exe = std::path::Path::new("installed/Oink/oink.exe");
    let command = login_command(exe);
    assert_eq!(command.get_program(), exe);
    assert_eq!(command.get_args().count(), 0);
    assert_eq!(command.get_current_dir(), exe.parent());
    assert!(
        command
            .get_envs()
            .any(|(key, value)| key == LOGIN_LAUNCH_ENV && value == Some(std::ffi::OsStr::new("1")))
    );
}

#[test]
fn confirmation_applies_and_removes_but_keeps_existing_msi_choice() {
    // Both native implementations share this decision layer; no registration
    // or registry access occurs in these tests.
    for (before, requested, expected_mutation) in [
        (LaunchAtLoginState::Disabled, true, true),
        (LaunchAtLoginState::Disabled, false, false),
        (LaunchAtLoginState::Enabled, true, false),
        (LaunchAtLoginState::Enabled, false, true),
        (LaunchAtLoginState::RequiresApproval, true, false),
        (LaunchAtLoginState::RequiresApproval, false, true),
    ] {
        let mut mutation = None;
        let status = apply_enabled(requested, LaunchAtLoginStatus::new(before, None), |enabled| {
            mutation = Some(enabled);
            Ok(LaunchAtLoginStatus::new(
                if enabled {
                    LaunchAtLoginState::Enabled
                } else {
                    LaunchAtLoginState::Disabled
                },
                None,
            ))
        })
        .unwrap();
        assert_eq!(mutation, expected_mutation.then_some(requested));
        assert_eq!(status.state == LaunchAtLoginState::Disabled, !requested);
    }
}

#[test]
fn registration_failure_is_reported_and_invalid_entries_are_removed() {
    let disabled = LaunchAtLoginStatus::new(LaunchAtLoginState::Disabled, None);
    assert_eq!(
        apply_enabled(true, disabled, |_| Err("denied".into())),
        Err("denied".into())
    );
    let invalid = LaunchAtLoginStatus::new(
        LaunchAtLoginState::Disabled,
        Some(LaunchAtLoginProblem::InvalidRunEntry),
    );
    let mut removed = false;
    apply_enabled(false, invalid, |enabled| {
        assert!(!enabled);
        removed = true;
        Ok(LaunchAtLoginStatus::new(LaunchAtLoginState::Disabled, None))
    })
    .unwrap();
    assert!(removed);
}

use std::cell::RefCell;

struct FakeMachine {
    state: RefCell<PreloginState>,
    claim: Result<PreloginState, PreloginProblem>,
    calls: RefCell<Vec<&'static str>>,
}
impl FakeMachine {
    fn new(state: PreloginState, claim: Result<PreloginState, PreloginProblem>) -> Self {
        Self {
            state: RefCell::new(state),
            claim,
            calls: RefCell::default(),
        }
    }
}
impl MachineLayer for FakeMachine {
    fn status(&self) -> Result<PreloginState, PreloginProblem> {
        self.calls.borrow_mut().push("status");
        Ok(*self.state.borrow())
    }
    fn claim(&self) -> Result<PreloginState, PreloginProblem> {
        self.calls.borrow_mut().push("claim");
        if let Ok(state) = self.claim {
            *self.state.borrow_mut() = state;
        }
        self.claim
    }
    fn release(&self) -> Result<PreloginState, PreloginProblem> {
        self.calls.borrow_mut().push("release");
        *self.state.borrow_mut() = PreloginState::Off;
        Ok(PreloginState::Off)
    }
}
fn user(state: LaunchAtLoginState) -> LaunchAtLoginStatus {
    LaunchAtLoginStatus::new(state, None)
}
fn mutate(enabled: bool) -> Result<LaunchAtLoginStatus, String> {
    Ok(user(if enabled {
        LaunchAtLoginState::Enabled
    } else {
        LaunchAtLoginState::Disabled
    }))
}

#[test]
fn turning_on_claims_the_machine_identity_unless_already_owned() {
    for before in [
        PreloginState::Off,
        PreloginState::OtherUser,
        PreloginState::Enabled,
        PreloginState::Unsupported,
    ] {
        let machine = FakeMachine::new(before, Ok(PreloginState::Enabled));
        let status = apply_layers(true, user(LaunchAtLoginState::Disabled), mutate, &machine).unwrap();
        assert_eq!(status.state, LaunchAtLoginState::Enabled);
        let calls = machine.calls.borrow();
        assert_eq!(calls.first(), Some(&"status"), "{before:?}");
        assert_eq!(
            calls.iter().filter(|call| **call == "claim").count(),
            usize::from(matches!(before, PreloginState::Off | PreloginState::OtherUser))
        );
        let expected = if before == PreloginState::Unsupported {
            PreloginState::Unsupported
        } else {
            PreloginState::Enabled
        };
        assert_eq!(
            status.prelogin,
            PreloginStatus {
                state: expected,
                problem: None,
                wayland_only: false
            }
        );
    }
}

#[test]
fn wayland_only_flag_flows_through_enable_and_disable() {
    struct WaylandMachine;
    impl MachineLayer for WaylandMachine {
        fn status(&self) -> Result<PreloginState, PreloginProblem> {
            Ok(PreloginState::Off)
        }
        fn claim(&self) -> Result<PreloginState, PreloginProblem> {
            panic!("a Wayland-only display manager must never trigger a claim");
        }
        fn release(&self) -> Result<PreloginState, PreloginProblem> {
            Ok(PreloginState::Off)
        }
        fn wayland_only(&self) -> bool {
            true
        }
    }
    let machine = WaylandMachine;
    let on = apply_layers(true, user(LaunchAtLoginState::Disabled), mutate, &machine).unwrap();
    assert!(on.prelogin.wayland_only);
    assert_eq!(on.prelogin.state, PreloginState::Off);
    let off = apply_layers(false, user(LaunchAtLoginState::Enabled), mutate, &machine).unwrap();
    assert!(off.prelogin.wayland_only);
    let legacy: LaunchAtLoginStatus =
        serde_json::from_str(r#"{"state":"enabled","problem":null,"configured":true}"#).unwrap();
    assert!(!legacy.prelogin.wayland_only);
}

#[test]
fn a_declined_machine_claim_keeps_the_user_entry_and_reports_the_partial_state() {
    for before in [PreloginState::Off, PreloginState::OtherUser] {
        let machine = FakeMachine::new(before, Err(PreloginProblem::ElevationDeclined));
        let status = apply_layers(true, user(LaunchAtLoginState::Disabled), mutate, &machine).unwrap();
        assert_eq!(status.state, LaunchAtLoginState::Enabled);
        assert_eq!(
            status.prelogin,
            PreloginStatus {
                state: before,
                problem: Some(PreloginProblem::ElevationDeclined),
                wayland_only: false
            }
        );
    }
}

#[test]
fn turning_off_releases_only_an_owned_machine_identity_before_the_user_entry() {
    for (before, released, after) in [
        (PreloginState::Enabled, true, PreloginState::Off),
        (PreloginState::OtherUser, false, PreloginState::OtherUser),
        (PreloginState::Off, false, PreloginState::Off),
    ] {
        let machine = FakeMachine::new(before, Ok(PreloginState::Enabled));
        let order = RefCell::new(Vec::new());
        let status = apply_layers(
            false,
            user(LaunchAtLoginState::Enabled),
            |enabled| {
                order.borrow_mut().extend(machine.calls.borrow().iter().copied());
                mutate(enabled)
            },
            &machine,
        )
        .unwrap();
        assert_eq!(status.state, LaunchAtLoginState::Disabled);
        assert_eq!(machine.calls.borrow().contains(&"release"), released);
        // The machine level is settled before the user entry is removed.
        assert_eq!(*order.borrow(), *machine.calls.borrow());
        assert_eq!(status.prelogin.state, after);
    }
}

#[test]
fn a_failed_user_entry_never_touches_the_machine_level_when_turning_on() {
    let machine = FakeMachine::new(PreloginState::Off, Ok(PreloginState::Enabled));
    assert!(
        apply_layers(
            true,
            user(LaunchAtLoginState::Disabled),
            |_| Err("denied".into()),
            &machine
        )
        .is_err()
    );
    assert!(machine.calls.borrow().is_empty());
}

#[test]
fn status_json_shape() {
    let s = LaunchAtLoginStatus::new(
        LaunchAtLoginState::RequiresApproval,
        Some(LaunchAtLoginProblem::ApprovalRequired),
    );
    assert_eq!(
        serde_json::to_value(&s).unwrap(),
        serde_json::json!({
            "state": "requires_approval",
            "problem": "approval_required",
            "configured": false,
            "prelogin": {"state": "unsupported", "problem": null, "wayland_only": false}
        })
    );
    let older: LaunchAtLoginStatus =
        serde_json::from_value(serde_json::json!({"state": "enabled", "problem": null, "configured": true})).unwrap();
    assert_eq!(older.prelogin, PreloginStatus::default());
    for (state, name) in [
        (PreloginState::Off, "off"),
        (PreloginState::Enabled, "enabled"),
        (PreloginState::OtherUser, "other_user"),
    ] {
        assert_eq!(serde_json::to_value(state).unwrap(), serde_json::json!(name));
    }
    for (state, name) in [
        (LaunchAtLoginState::Enabled, "enabled"),
        (LaunchAtLoginState::Disabled, "disabled"),
        (LaunchAtLoginState::Unavailable, "unavailable"),
    ] {
        assert_eq!(serde_json::to_value(state).unwrap(), serde_json::json!(name));
    }
}

#[test]
fn registration_result_uses_system_readback() {
    let enabled = LaunchAtLoginStatus::new(LaunchAtLoginState::Enabled, None);
    let approval = LaunchAtLoginStatus::new(LaunchAtLoginState::RequiresApproval, None);
    let disabled = LaunchAtLoginStatus::new(LaunchAtLoginState::Disabled, None);
    assert!(registration_result(true, Err("duplicate".into()), enabled).is_ok());
    assert!(registration_result(true, Err("approval".into()), approval).is_ok());
    assert!(registration_result(false, Err("absent".into()), disabled.clone()).is_ok());
    assert_eq!(
        registration_result(true, Err("denied".into()), disabled),
        Err("denied".into())
    );
}
