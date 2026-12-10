//! Pure machine-level pre-login rules (mirrors `oink-winsvc::prelogin_policy`).
//!
//! The machine has one pre-login identity owned by the user who most recently
//! claimed it with administrator approval. Another user's claim replaces it and
//! discards the previous snapshot. The owner turning it off disables the machine
//! level and deletes the snapshot; a non-owner release changes nothing.

use std::io;

pub const MAX_SNAPSHOT_BYTES: usize = 4 << 20;
pub const OWNER_FILE: &str = "owner.uid";

/// Fixed snapshot files. Only these names are ever written; a client never
/// supplies a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SnapshotFile {
    DeviceKey = 1,
    GroupState = 2,
    Settings = 3,
    Addresses = 4,
    DetachedScreens = 5,
}

impl SnapshotFile {
    pub const ALL: [Self; 5] = [
        Self::DeviceKey,
        Self::GroupState,
        Self::Settings,
        Self::Addresses,
        Self::DetachedScreens,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::DeviceKey => "device.key",
            Self::GroupState => "group-state.json",
            Self::Settings => "settings.json",
            Self::Addresses => "addresses.json",
            Self::DetachedScreens => "detached-screens.json",
        }
    }
    pub fn max_bytes(self) -> usize {
        match self {
            Self::DeviceKey => 32,
            Self::GroupState => 512 * 1024,
            Self::Settings => 512 * 1024,
            Self::Addresses | Self::DetachedScreens => 1024 * 1024,
        }
    }
    pub fn required(self) -> bool {
        matches!(self, Self::DeviceKey | Self::GroupState)
    }
    pub(crate) fn from_id(id: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|f| *f as u8 == id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum OwnerView {
    #[default]
    None = 0,
    Caller = 1,
    Other = 2,
}

impl OwnerView {
    pub(crate) fn from_id(id: u8) -> Option<Self> {
        [Self::None, Self::Caller, Self::Other]
            .into_iter()
            .find(|v| *v as u8 == id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Machine {
    pub enabled: bool,
    pub owner_uid: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub enabled: bool,
    pub owner: OwnerView,
    pub snapshot: bool,
}

pub fn view(machine: &Machine, snapshot: bool, caller_uid: u32) -> State {
    let owner = match machine.owner_uid {
        None => OwnerView::None,
        Some(uid) if uid == caller_uid => OwnerView::Caller,
        Some(_) => OwnerView::Other,
    };
    State {
        enabled: machine.enabled && machine.owner_uid.is_some(),
        owner,
        snapshot,
    }
}

pub fn validate_snapshot(files: &[(SnapshotFile, Vec<u8>)]) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid pre-login snapshot");
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0usize;
    for (file, bytes) in files {
        if !seen.insert(*file) || bytes.len() > file.max_bytes() {
            return Err(invalid());
        }
        total += bytes.len();
    }
    if total > MAX_SNAPSHOT_BYTES
        || SnapshotFile::ALL.iter().any(|f| f.required() && !seen.contains(f))
        || files
            .iter()
            .any(|(file, bytes)| *file == SnapshotFile::DeviceKey && bytes.len() != 32)
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_files_are_fixed_plain_names_with_unique_ids() {
        let names: std::collections::BTreeSet<_> = SnapshotFile::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(names.len(), SnapshotFile::ALL.len());
        for file in SnapshotFile::ALL {
            assert_eq!(SnapshotFile::from_id(file as u8), Some(file));
            assert!(!file.name().contains(['/', '\\', ':']) && !file.name().starts_with('.'));
        }
        assert_eq!(SnapshotFile::from_id(0), None);
        assert_eq!(OwnerView::from_id(9), None);
    }

    #[test]
    fn snapshot_requires_key_and_group_state_with_a_32_byte_key() {
        let valid = |key_len| {
            vec![
                (SnapshotFile::DeviceKey, vec![7; key_len]),
                (SnapshotFile::GroupState, b"{}".to_vec()),
            ]
        };
        assert!(validate_snapshot(&valid(32)).is_ok());
        assert!(validate_snapshot(&valid(31)).is_err());
        assert!(validate_snapshot(&[(SnapshotFile::DeviceKey, vec![7; 32])]).is_err());
        assert!(
            validate_snapshot(&[
                (SnapshotFile::GroupState, b"{}".to_vec()),
                (SnapshotFile::GroupState, b"{}".to_vec()),
                (SnapshotFile::DeviceKey, vec![7; 32]),
            ])
            .is_err()
        );
    }
}
