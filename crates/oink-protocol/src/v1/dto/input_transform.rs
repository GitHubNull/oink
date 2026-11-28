//! Source-owned input transform slots carried in local options and registers.
//! The Linux slot was appended after the public freeze: released readers skip
//! the unknown key, and its absence decodes to the default transform slot.
use super::*;
use crate::v1::schema::{no_validation, wire_map};

wire_map!(InputTransformValue, no_validation, {
    1 => macos: TargetTransform = required;
    2 => windows: TargetTransform = required;
    3 => overrides: List<TargetOverride,16> = required;
    4 => linux: Option<TargetTransform> = optional;
});
