use super::*;

#[test]
fn saved_custom_is_persisted_editor_memory_not_an_active_mapping() {
    let mut keyboard = KeyboardMapping::preset(KeyPreset::MacFeel, "macos", "windows");
    keyboard.saved_custom = Some(SavedCustomKeymap {
        table: vec![
            KeyMapping {
                from: KeyCode::LEFT_CTRL,
                to: KeyCode::NONE,
            },
            KeyMapping {
                from: KeyCode::APPLE_FN,
                to: KeyCode::NONE,
            },
        ],
        caps_hold: Some(KeyCode::NONE),
        caps_split: true,
        allow_fn: true,
    });
    assert!(keyboard.validate().is_ok());
    assert_eq!(keyboard.map(KeyCode::LEFT_CTRL), KeyCode::LEFT_GUI);
    assert_eq!(keyboard.map(KeyCode::APPLE_FN), KeyCode::APPLE_FN);
    assert_eq!(keyboard.caps_tap_hold("macos", "windows", false), None);
    assert_eq!(
        serde_json::from_str::<KeyboardMapping>(&serde_json::to_string(&keyboard).unwrap()).unwrap(),
        keyboard
    );
    let mut invalid = keyboard.clone();
    invalid.saved_custom.as_mut().unwrap().table[0].from = KeyCode::NONE;
    assert!(invalid.validate().is_err());
    let mut invalid = keyboard.clone();
    invalid.saved_custom.as_mut().unwrap().caps_hold = None;
    assert!(invalid.validate().is_err());
    keyboard.saved_custom.as_mut().unwrap().table.pop();
    assert!(keyboard.validate().is_err());
}

#[test]
fn released_0_2_keyboard_without_saved_custom_loads_without_rewriting_it() {
    // The v0.2.0 KeyboardMapping fields and enum spellings are unchanged.
    let json =
        r#"{"preset":"custom","table":[{"from":458976,"to":458982}],"caps_tap_hold":{"tap":458977,"hold":458809}}"#;
    let keyboard: KeyboardMapping = serde_json::from_str(json).unwrap();
    assert_eq!(keyboard.saved_custom, None);
    assert_eq!(keyboard.map(KeyCode::LEFT_CTRL), KeyCode::RIGHT_ALT);
    assert_eq!(
        keyboard.caps_tap_hold("macos", "windows", false),
        Some(CapsTapHold {
            tap: KeyCode::LEFT_SHIFT,
            hold: KeyCode::CAPS_LOCK
        })
    );
    assert!(keyboard.validate().is_ok());
    assert_eq!(
        serde_json::to_value(&keyboard).unwrap(),
        serde_json::from_str::<serde_json::Value>(json).unwrap()
    );
}

#[test]
fn defaults_presets_and_component_inheritance() {
    let source = InputTransform::initial("macos");
    assert!(source.macos.keyboard.table.is_empty());
    assert_eq!(source.windows.keyboard.map(KeyCode::RIGHT_GUI), KeyCode::RIGHT_CTRL);
    let target = DeviceId([2; 32]);
    let mut source = source;
    source.overrides.push(TargetOverride {
        target,
        reverse_wheel: Some(true),
        keyboard: None,
    });
    let resolved = source.resolve(target, "windows");
    assert!(resolved.reverse_wheel);
    assert_eq!(resolved.keyboard.map(KeyCode::LEFT_GUI), KeyCode::LEFT_CTRL);
    let win = KeyboardMapping::preset(KeyPreset::WinFeel, "windows", "macos");
    assert_eq!(win.map(KeyCode::RIGHT_ALT), KeyCode::RIGHT_GUI);
    assert_eq!(win.map(KeyCode::LEFT_CTRL), KeyCode::LEFT_CTRL);
}

#[test]
fn unknown_fields_are_ignored_and_duplicate_sources_rejected() {
    let mut v: InputTransform = serde_json::from_str(r#"{"future":true,"macos":{"future":1}}"#).unwrap();
    let m = KeyMapping {
        from: KeyCode::keyboard(4),
        to: KeyCode::keyboard(5),
    };
    v.macos.keyboard.table = vec![m, m];
    assert!(v.validate().is_err());
}

#[test]
fn mac_feel_caps_is_conditional_and_directional() {
    for preset in [
        KeyPreset::MacFeel,
        KeyPreset::WinFeel,
        KeyPreset::None,
        KeyPreset::Custom,
    ] {
        for (source, target) in [
            ("macos", "windows"),
            ("windows", "macos"),
            ("macos", "macos"),
            ("windows", "windows"),
        ] {
            let keyboard = KeyboardMapping::preset(preset, source, target);
            assert_eq!(keyboard.caps_tap_hold(source, target, false), None);
            let expected =
                (preset == KeyPreset::MacFeel && source == "macos" && target == "windows").then_some(CapsTapHold {
                    tap: KeyCode::LEFT_SHIFT,
                    hold: KeyCode::CAPS_LOCK,
                });
            assert_eq!(keyboard.caps_tap_hold(source, target, true), expected);
        }
    }
}

#[test]
fn custom_caps_roundtrip_validation_and_override() {
    let id = DeviceId([7; 32]);
    let caps = CapsTapHold {
        tap: KeyCode::RIGHT_SHIFT,
        hold: KeyCode::ESCAPE,
    };
    let keyboard = KeyboardMapping {
        saved_custom: None,
        preset: KeyPreset::Custom,
        caps_tap_hold: Some(caps),
        table: vec![],
    };
    let mut settings = InputTransform::initial("macos");
    settings.overrides.push(TargetOverride {
        target: id,
        keyboard: Some(keyboard.clone()),
        reverse_wheel: None,
    });
    assert_eq!(
        settings
            .resolve(id, "windows")
            .keyboard
            .caps_tap_hold("macos", "windows", false),
        Some(caps)
    );
    let json = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<InputTransform>(&json).unwrap(), settings);
    assert!(settings.validate().is_ok());
    let mut bad = keyboard;
    bad.table.push(KeyMapping {
        from: KeyCode::CAPS_LOCK,
        to: KeyCode::LEFT_CTRL,
    });
    assert!(bad.validate().is_err());
    bad.table.clear();
    bad.caps_tap_hold.as_mut().unwrap().hold = KeyCode::new(0xffff, 0xffff);
    assert!(bad.validate().is_err());
    let old: KeyboardMapping = serde_json::from_str(r#"{"preset":"custom","table":[]}"#).unwrap();
    assert_eq!(old.caps_tap_hold, None);
}

#[test]
fn none_is_a_destination_only_and_roundtrips_in_tables_and_caps() {
    let mut transform = InputTransform::default();
    transform.windows.keyboard = KeyboardMapping {
        saved_custom: None,
        preset: KeyPreset::Custom,
        table: vec![KeyMapping {
            from: KeyCode::APPLE_FN,
            to: KeyCode::NONE,
        }],
        caps_tap_hold: Some(CapsTapHold {
            tap: KeyCode::NONE,
            hold: KeyCode::NONE,
        }),
    };
    assert!(transform.validate().is_ok());
    let json = serde_json::to_string(&transform).unwrap();
    assert_eq!(serde_json::from_str::<InputTransform>(&json).unwrap(), transform);
    transform.windows.keyboard.table[0].from = KeyCode::NONE;
    assert!(transform.validate().is_err());
}

#[test]
fn linux_slot_resolves_and_shares_pc_preset_tables() {
    let mut transform = InputTransform::initial("macos");
    transform.linux.keyboard = KeyboardMapping::preset(KeyPreset::MacFeel, "macos", "linux");
    assert_eq!(
        transform.linux.keyboard.table, transform.windows.keyboard.table,
        "macos→linux normalizes to the macos→windows preset table"
    );
    let resolved = transform.resolve(DeviceId([9; 32]), "linux");
    assert_eq!(resolved.keyboard.map(KeyCode::LEFT_CTRL), KeyCode::LEFT_GUI);
    assert_eq!(
        KeyboardMapping::preset(KeyPreset::WinFeel, "linux", "macos").table,
        KeyboardMapping::preset(KeyPreset::WinFeel, "windows", "macos").table
    );
    for (source, target) in [("windows", "linux"), ("linux", "windows"), ("linux", "linux")] {
        for preset in [KeyPreset::MacFeel, KeyPreset::WinFeel] {
            assert!(
                KeyboardMapping::preset(preset, source, target).table.is_empty(),
                "{source}→{target} keeps the identity table"
            );
        }
    }
    let keyboard = KeyboardMapping::preset(KeyPreset::MacFeel, "macos", "linux");
    assert_eq!(
        keyboard.caps_tap_hold("macos", "linux", true),
        Some(CapsTapHold {
            tap: KeyCode::LEFT_SHIFT,
            hold: KeyCode::CAPS_LOCK
        })
    );
    assert_eq!(keyboard.caps_tap_hold("macos", "linux", false), None);
    let mut bad = transform.clone();
    bad.linux.keyboard.table = vec![
        KeyMapping {
            from: KeyCode::keyboard(4),
            to: KeyCode::keyboard(5),
        },
        KeyMapping {
            from: KeyCode::keyboard(4),
            to: KeyCode::keyboard(6),
        },
    ];
    assert!(bad.validate().is_err());
}

#[test]
fn settings_written_before_the_linux_slot_decode_and_keep_their_meaning() {
    // Released 0.3.x settings have no `linux` key at either level.
    let json = r#"{"macos":{"reverse_wheel":true,"keyboard":{"preset":"custom","table":[{"from":458976,"to":458982}]}},"windows":{"reverse_wheel":false,"keyboard":{"preset":"mac_feel","table":[]}},"overrides":[]}"#;
    let transform: InputTransform = serde_json::from_str(json).unwrap();
    assert_eq!(transform.linux, TargetTransform::default());
    assert!(transform.macos.reverse_wheel);
    let encoded = serde_json::to_value(&transform).unwrap();
    let decoded: InputTransform = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, transform);
    let custom = KeyboardMapping {
        saved_custom: None,
        preset: KeyPreset::Custom,
        table: vec![KeyMapping {
            from: KeyCode::LEFT_GUI,
            to: KeyCode::LEFT_CTRL,
        }],
        caps_tap_hold: None,
    };
    let mut edited = transform;
    edited.linux.keyboard = custom;
    let roundtrip: InputTransform = serde_json::from_str(&serde_json::to_string(&edited).unwrap()).unwrap();
    assert_eq!(roundtrip, edited);
    assert_eq!(
        roundtrip
            .resolve(DeviceId([3; 32]), "linux")
            .keyboard
            .map(KeyCode::LEFT_GUI),
        KeyCode::LEFT_CTRL
    );
}
