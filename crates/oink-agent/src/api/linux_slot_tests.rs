use super::*;
use oink_foundation::{
    input::KeyCode,
    input_transform::{KeyMapping, KeyPreset, KeyboardMapping},
};

#[test]
fn input_transform_linux_slot_survives_replies_and_older_writers() {
    let mut native = oink_foundation::input_transform::InputTransform::initial("macos");
    native.linux.keyboard = KeyboardMapping {
        saved_custom: None,
        preset: KeyPreset::Custom,
        caps_tap_hold: None,
        table: vec![KeyMapping {
            from: KeyCode::LEFT_GUI,
            to: KeyCode::LEFT_CTRL,
        }],
    };
    let projected = InputTransform::from(native.clone());
    let json = serde_json::to_value(&projected).unwrap();
    assert_eq!(
        oink_foundation::input_transform::InputTransform::from(
            serde_json::from_value::<InputTransform>(json.clone()).unwrap()
        ),
        native
    );
    // A payload from a writer that predates the Linux slot keeps its meaning.
    let mut older = json;
    older.as_object_mut().unwrap().remove("linux");
    let decoded: InputTransform = serde_json::from_value(older).unwrap();
    assert_eq!(
        decoded.linux,
        oink_foundation::input_transform::TargetTransform::default()
    );
    assert_eq!(decoded.windows, projected.windows);
}
