//! File-manager integration for Paste as File. Only a packaged layout (the
//! sibling `oink` GUI beside `installed.json`) registers actions, mirroring
//! the Windows rule; anything else removes our stale entries. Dolphin and
//! Thunar register only when their file manager is installed; Nemo keeps its
//! historical unconditional registration.
mod dolphin;
mod nemo;
mod thunar;

use super::language;
use crate::config::Settings;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub(super) fn apply(exe: &Path, settings: &Settings) -> io::Result<()> {
    let ui = resolve_ui(exe);
    let register = packaged(&ui) && settings.paste_as_file;
    let language = language(settings.ui_language);
    nemo::apply(&ui, register, language)?;
    dolphin::apply(&ui, register && installed("dolphin"), language)?;
    thunar::apply(&ui, register && installed("thunar"), language)?;
    Ok(())
}

/// `exe` is the backend (`oink-backend`), which never owns the desktop
/// entry. File managers must launch the sibling GUI binary (`oink`) whose
/// `--paste-as-file` dispatch runs before any window is created.
fn resolve_ui(exe: &Path) -> PathBuf {
    exe.with_file_name("oink")
}

/// The packaged GUI binary is always named `oink` and carries the install
/// marker; a build tree or the backend binary must never register actions.
fn packaged(exe: &Path) -> bool {
    exe.file_name().is_some_and(|name| name == "oink")
        && exe.is_file()
        && exe.with_file_name("installed.json").is_file()
}

fn data_home() -> io::Result<PathBuf> {
    data_home_from(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_DATA_HOME and HOME unset"))
}

fn data_home_from(data_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    data_home
        .map(PathBuf::from)
        .or_else(|| home.map(|home| PathBuf::from(home).join(".local/share")))
}

fn config_home() -> io::Result<PathBuf> {
    config_home_from(std::env::var_os("XDG_CONFIG_HOME"), std::env::var_os("HOME"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_CONFIG_HOME and HOME unset"))
}

fn config_home_from(config_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    config_home
        .map(PathBuf::from)
        .or_else(|| home.map(|home| PathBuf::from(home).join(".config")))
}

/// A file manager counts as installed when its binary is on PATH.
fn installed(binary: &str) -> bool {
    installed_in(binary, std::env::var_os("PATH").as_deref())
}

fn installed_in(binary: &str, paths: Option<&std::ffi::OsStr>) -> bool {
    paths.is_some_and(|paths| std::env::split_paths(paths).any(|dir| dir.join(binary).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packaged_layout_requires_sibling_installed_marker() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("oink");
        std::fs::write(&exe, b"").unwrap();
        assert!(!packaged(&exe));
        std::fs::write(root.path().join("installed.json"), b"{}").unwrap();
        assert!(packaged(&exe));
        assert!(!packaged(&root.path().join("oink-agent")));
    }

    #[test]
    fn homes_prefer_xdg_then_home() {
        let data = data_home_from(Some("/xdg".into()), Some("/home".into())).unwrap();
        assert_eq!(data, PathBuf::from("/xdg"));
        let data = data_home_from(None, Some("/home".into())).unwrap();
        assert_eq!(data, PathBuf::from("/home/.local/share"));
        assert!(data_home_from(None, None).is_none());
        let config = config_home_from(Some("/cfg".into()), Some("/home".into())).unwrap();
        assert_eq!(config, PathBuf::from("/cfg"));
        let config = config_home_from(None, Some("/home".into())).unwrap();
        assert_eq!(config, PathBuf::from("/home/.config"));
        assert!(config_home_from(None, None).is_none());
    }

    #[test]
    fn detection_scans_path_for_the_binary() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("dolphin");
        std::fs::write(&bin, b"").unwrap();
        let paths = std::env::join_paths([root.path()]).unwrap();
        assert!(installed_in("dolphin", Some(&paths)));
        assert!(!installed_in("thunar", Some(&paths)));
        assert!(!installed_in("dolphin", None));
    }

    #[test]
    fn the_backend_registers_actions_that_launch_the_sibling_ui() {
        let root = tempfile::tempdir().unwrap();
        let ui = root.path().join("oink");
        let backend = root.path().join("oink-backend");
        std::fs::write(&ui, b"").unwrap();
        std::fs::write(&backend, b"").unwrap();
        std::fs::write(root.path().join("installed.json"), b"{}").unwrap();
        let resolved = resolve_ui(&backend);
        assert_eq!(resolved, ui);
        assert!(packaged(&resolved));
        let item = nemo::action_contents(&resolved, "en", false);
        assert!(
            item.contains(&format!("Exec=\"{}\" --paste-as-file \"%f\"", ui.display())),
            "{item}"
        );
    }

    #[test]
    fn an_installed_marker_without_the_ui_binary_registers_nothing() {
        let root = tempfile::tempdir().unwrap();
        let backend = root.path().join("oink-backend");
        std::fs::write(&backend, b"").unwrap();
        std::fs::write(root.path().join("installed.json"), b"{}").unwrap();
        assert!(!packaged(&resolve_ui(&backend)));
    }
}
