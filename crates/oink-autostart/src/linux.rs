//! XDG autostart entry for Linux (`$XDG_CONFIG_HOME/autostart/oink.desktop`).
//!
//! The desktop entry launches the packaged GUI binary with `--autostart`, the
//! same handoff Windows uses; `handle_autostart_arg` then respawns the resident
//! process with the login marker. Only a packaged layout may register: the GUI
//! binary named `oink` with the sibling `installed.json` marker, mirroring the
//! Nemo action rule. State is read back from disk on every query; a `Hidden=true`
//! entry counts as deleted per the desktop entry specification.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::{LaunchAtLoginProblem, LaunchAtLoginState, LaunchAtLoginStatus};

const ENTRY_NAME: &str = "oink.desktop";
const GUI_EXE: &str = "oink";

/// `$XDG_CONFIG_HOME/autostart`, falling back to `$HOME/.config/autostart`.
/// A relative or empty `XDG_CONFIG_HOME` is ignored per the base directory
/// specification. `None` means neither variable gives a usable directory.
fn autostart_dir(config_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let base = config_home
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("autostart"))
}

fn autostart_dir_from_env() -> Option<PathBuf> {
    autostart_dir(std::env::var_os("XDG_CONFIG_HOME"), std::env::var_os("HOME"))
}

/// The registering process may be the packaged GUI binary itself or the
/// backend/CLI beside it — on Linux the settings API is served by
/// `oink-backend`, so requiring the caller to *be* the GUI would refuse every
/// installed layout. What must exist is the packaged GUI binary they resolve
/// to; development trees still fail the `installed.json` marker check.
fn classify_exe(exe: &Path) -> Result<PathBuf, LaunchAtLoginProblem> {
    let gui = if exe.file_name() == Some(std::ffi::OsStr::new(GUI_EXE)) {
        exe.to_path_buf()
    } else {
        exe.with_file_name(GUI_EXE)
    };
    if !gui.is_file() {
        return Err(LaunchAtLoginProblem::MainAppRequired);
    }
    if !gui.with_file_name("installed.json").is_file() {
        return Err(LaunchAtLoginProblem::InstalledAppRequired);
    }
    Ok(gui)
}

fn ui_exe() -> Result<PathBuf, LaunchAtLoginProblem> {
    let exe = std::env::current_exe().map_err(|_| LaunchAtLoginProblem::SystemUnavailable)?;
    classify_exe(&exe)
}

/// The one canonical value; status comparison is exact, so an entry written by
/// another installation (or an older path) is never mistaken for ours.
fn exec_value(exe: &Path) -> String {
    format!("\"{}\" {}", exe.display(), crate::AUTOSTART_ARG)
}

fn entry_contents(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Oink\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exec_value(exe)
    )
}

enum EntryExec {
    Ours,
    Foreign,
    Missing,
}

/// Minimal `[Desktop Entry]` scan: only `Hidden` and `Exec` matter here, and
/// keys outside the group are ignored.
fn parse_entry(text: &str, exe: &Path) -> (bool, EntryExec) {
    let mut in_group = false;
    let mut hidden = false;
    let mut exec = EntryExec::Missing;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_group {
            continue;
        }
        if let Some(value) = line.strip_prefix("Hidden=") {
            hidden = value.trim() == "true";
        } else if let Some(value) = line.strip_prefix("Exec=") {
            exec = if value.trim() == exec_value(exe) {
                EntryExec::Ours
            } else {
                EntryExec::Foreign
            };
        }
    }
    (hidden, exec)
}

/// Disk is the only source of truth: a missing or hidden entry is disabled,
/// our canonical entry is enabled, another installation's entry reports
/// `DifferentInstallation`, and anything unparseable is removed by turning the
/// switch off (`InvalidRunEntry`).
fn evaluate(entry: &Path, exe: &Path) -> LaunchAtLoginStatus {
    let text = match std::fs::read_to_string(entry) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return LaunchAtLoginStatus::new(LaunchAtLoginState::Disabled, None);
        }
        Err(_) => {
            return LaunchAtLoginStatus::unavailable(LaunchAtLoginProblem::SystemUnavailable);
        }
    };
    match parse_entry(&text, exe) {
        (true, _) => LaunchAtLoginStatus::new(LaunchAtLoginState::Disabled, None),
        (false, EntryExec::Ours) => LaunchAtLoginStatus::new(LaunchAtLoginState::Enabled, None),
        (false, EntryExec::Foreign) => LaunchAtLoginStatus::new(
            LaunchAtLoginState::Disabled,
            Some(LaunchAtLoginProblem::DifferentInstallation),
        ),
        (false, EntryExec::Missing) => LaunchAtLoginStatus::new(
            LaunchAtLoginState::Disabled,
            Some(LaunchAtLoginProblem::InvalidRunEntry),
        ),
    }
}

pub fn status() -> LaunchAtLoginStatus {
    match (autostart_dir_from_env(), ui_exe()) {
        (Some(dir), Ok(exe)) => evaluate(&dir.join(ENTRY_NAME), &exe),
        (_, Err(problem)) => LaunchAtLoginStatus::unavailable(problem),
        (None, Ok(_)) => LaunchAtLoginStatus::unavailable(LaunchAtLoginProblem::SystemUnavailable),
    }
}

pub fn set_enabled(enabled: bool) -> Result<LaunchAtLoginStatus, String> {
    let exe = ui_exe().map_err(|problem| problem.code().to_string())?;
    let dir = autostart_dir_from_env().ok_or_else(|| "login_item_system_unavailable".to_string())?;
    set_enabled_in(&dir, &exe, enabled)
}

fn set_enabled_in(dir: &Path, exe: &Path, enabled: bool) -> Result<LaunchAtLoginStatus, String> {
    let entry = dir.join(ENTRY_NAME);
    if enabled {
        std::fs::create_dir_all(dir).map_err(|_| "login_item_system_unavailable".to_string())?;
        oink_foundation::storage::atomic_write(&entry, entry_contents(exe).as_bytes())
            .map_err(|_| "login_item_system_unavailable".to_string())?;
    } else {
        match std::fs::remove_file(&entry) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("login_item_system_unavailable".to_string()),
        }
    }
    Ok(evaluate(&entry, exe))
}

/// No desktop-wide "startup applications" page exists across Linux desktops;
/// the UI hides its settings button unless approval is required, which XDG
/// autostart never reports.
pub fn open_system_settings() -> Result<(), String> {
    Err("unsupported_platform".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LaunchAtLoginProblem as P;
    use crate::LaunchAtLoginState as S;

    fn fake_install(root: &Path) -> PathBuf {
        let exe = root.join(GUI_EXE);
        std::fs::write(&exe, b"#!/bin/true\n").unwrap();
        exe
    }

    fn package(exe: &Path) {
        std::fs::write(exe.with_file_name("installed.json"), b"{}").unwrap();
    }

    #[test]
    fn autostart_dir_prefers_an_absolute_xdg_config_home() {
        let dir = |c: Option<&str>, h: Option<&str>| autostart_dir(c.map(OsString::from), h.map(OsString::from));
        assert_eq!(
            dir(Some("/xdg"), Some("/home/u")),
            Some(PathBuf::from("/xdg/autostart"))
        );
        assert_eq!(
            dir(None, Some("/home/u")),
            Some(PathBuf::from("/home/u/.config/autostart"))
        );
        assert_eq!(
            dir(Some(""), Some("/home/u")),
            Some(PathBuf::from("/home/u/.config/autostart"))
        );
        assert_eq!(
            dir(Some("relative"), Some("/home/u")),
            Some(PathBuf::from("/home/u/.config/autostart"))
        );
        assert_eq!(dir(None, None), None);
    }

    #[test]
    fn only_the_packaged_gui_binary_may_register() {
        let root = tempfile::tempdir().unwrap();
        let backend = root.path().join("oink-backend");
        std::fs::write(&backend, b"x").unwrap();
        // No GUI beside the caller: nothing a login entry could launch.
        assert_eq!(classify_exe(&backend), Err(P::MainAppRequired));
        let exe = fake_install(root.path());
        // A development tree (GUI without the install marker) stays refused,
        // whether the caller is the GUI itself or the backend beside it.
        assert_eq!(classify_exe(&exe), Err(P::InstalledAppRequired));
        assert_eq!(classify_exe(&backend), Err(P::InstalledAppRequired));
        package(&exe);
        assert_eq!(classify_exe(&exe), Ok(exe.clone()));
        // The installed backend registers the sibling GUI, never itself.
        assert_eq!(classify_exe(&backend), Ok(exe.clone()));
    }

    #[test]
    fn entry_roundtrips_through_the_disk_evaluation() {
        let root = tempfile::tempdir().unwrap();
        let exe = fake_install(root.path());
        let dir = root.path().join("autostart");
        let entry = dir.join(ENTRY_NAME);
        assert_eq!(evaluate(&entry, &exe).state, S::Disabled);
        let status = set_enabled_in(&dir, &exe, true).unwrap();
        assert_eq!(status.state, S::Enabled);
        assert_eq!(status.problem, None);
        let text = std::fs::read_to_string(&entry).unwrap();
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains(&format!("Exec=\"{}\" --autostart\n", exe.display())));
        assert!(text.contains("X-GNOME-Autostart-enabled=true\n"));
        let status = set_enabled_in(&dir, &exe, false).unwrap();
        assert_eq!(status.state, S::Disabled);
        assert!(!entry.exists());
        // Disabling twice is not an error.
        assert_eq!(set_enabled_in(&dir, &exe, false).unwrap().state, S::Disabled);
    }

    #[test]
    fn foreign_hidden_and_malformed_entries_are_distinguished() {
        let root = tempfile::tempdir().unwrap();
        let exe = fake_install(root.path());
        let dir = root.path().join("autostart");
        std::fs::create_dir_all(&dir).unwrap();
        let entry = dir.join(ENTRY_NAME);
        let with = |body: &str| {
            std::fs::write(&entry, body).unwrap();
            evaluate(&entry, &exe)
        };
        // Another installation owns the entry: never claim or rewrite it.
        let foreign = with("[Desktop Entry]\nType=Application\nExec=\"/opt/old/oink\" --autostart\n");
        assert_eq!(foreign.state, S::Disabled);
        assert_eq!(foreign.problem, Some(P::DifferentInstallation));
        // Hidden means deleted; the leftover Exec line must not resurrect it.
        let hidden = with(&format!(
            "[Desktop Entry]\nHidden=true\nExec=\"{}\" --autostart\n",
            exe.display()
        ));
        assert_eq!(hidden.state, S::Disabled);
        assert_eq!(hidden.problem, None);
        // No Exec inside the group, or no group at all: invalid, removable.
        for malformed in [
            "[Desktop Entry]\nType=Application\nName=Oink\n",
            "Exec=\"/usr/bin/true\"\n",
        ] {
            let status = with(malformed);
            assert_eq!(status.state, S::Disabled, "{malformed:?}");
            assert_eq!(status.problem, Some(P::InvalidRunEntry), "{malformed:?}");
            // Turning the switch off removes the offending file.
            assert_eq!(set_enabled_in(&dir, &exe, false).unwrap().state, S::Disabled);
            assert!(!entry.exists());
        }
        // Keys outside the group are ignored, so this stays invalid.
        let outside = with("[Other]\nExec=\"/usr/bin/true\"\n[Desktop Entry]\nType=Application\n");
        assert_eq!(outside.problem, Some(P::InvalidRunEntry));
    }

    #[test]
    fn open_system_settings_is_unsupported() {
        assert_eq!(open_system_settings(), Err("unsupported_platform".into()));
    }
}
