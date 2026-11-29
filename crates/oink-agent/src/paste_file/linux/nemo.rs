//! Nemo context-menu actions in `~/.local/share/nemo/actions`.
use super::data_home;
use crate::paste_file::title;
use std::io;
use std::path::Path;

const ACTION: &str = "oink-paste-as-file.nemo_action";
const BACKGROUND_ACTION: &str = "oink-paste-as-file-background.nemo_action";

pub(super) fn apply(ui: &Path, register: bool, language: &str) -> io::Result<()> {
    apply_in(ui, register, language, data_home().ok().as_deref())
}

fn apply_in(ui: &Path, register: bool, language: &str, data_home: Option<&Path>) -> io::Result<()> {
    let Some(base) = data_home else {
        return if register {
            Err(io::Error::new(io::ErrorKind::NotFound, "actions directory unavailable"))
        } else {
            Ok(())
        };
    };
    let dir = base.join("nemo/actions");
    if !register {
        return remove_from(&dir);
    }
    std::fs::create_dir_all(&dir)?;
    write_action(&dir.join(ACTION), &action_contents(ui, language, false))?;
    write_action(&dir.join(BACKGROUND_ACTION), &action_contents(ui, language, true))
}

/// One action covers file and directory selections; the background action
/// receives the folder itself via `%P`. `%F` is the selection's path list
/// (a single path under `Selection=s`) — not `%f`, which Nemo expands to
/// the bare display name, leaving the backend a path that resolves nowhere.
/// The token must stay unquoted: Nemo backslash-escapes spaces inside the
/// substituted value itself, so wrapping it in quotes keeps those escape
/// backslashes as literal path bytes (verified with an argv probe on
/// nemo 6.6.3: quoted "%F" arrives as `a\ b`, unquoted %F as `a b`).
pub(super) fn action_contents(ui: &Path, language: &str, background: bool) -> String {
    let (selection, argument) = if background { ("None", "%P") } else { ("s", "%F") };
    format!(
        "[Nemo Action]\nName={name}\nExec=\"{exe}\" --paste-as-file {argument}\nSelection={selection}\nExtensions=any;\n",
        name = title(language),
        exe = ui.display(),
    )
}

fn write_action(path: &Path, contents: &str) -> io::Result<()> {
    oink_foundation::storage::atomic_write(path, contents.as_bytes())
}

fn remove_from(dir: &Path) -> io::Result<()> {
    for name in [ACTION, BACKGROUND_ACTION] {
        match std::fs::remove_file(dir.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_contents_localize_and_differ_by_surface() {
        let exe = Path::new("/opt/oink/oink");
        let item = action_contents(exe, "zh-Hans", false);
        assert!(item.contains("Name=粘贴为文件"), "{item}");
        assert!(item.contains("Exec=\"/opt/oink/oink\" --paste-as-file %F"), "{item}");
        assert!(item.contains("Selection=s"), "{item}");
        assert!(item.contains("Extensions=any;"), "{item}");
        let background = action_contents(exe, "en", true);
        assert!(background.contains("Name=Paste as File"), "{background}");
        assert!(background.contains("--paste-as-file %P"), "{background}");
        assert!(background.contains("Selection=None"), "{background}");
    }

    #[test]
    fn apply_writes_and_removes_both_actions() {
        let data = tempfile::tempdir().unwrap();
        let actions = data.path().join("nemo/actions");
        let ui = Path::new("/opt/oink/oink");
        apply_in(ui, true, "en", Some(data.path())).unwrap();
        assert!(actions.join(ACTION).is_file());
        assert!(actions.join(BACKGROUND_ACTION).is_file());
        apply_in(ui, false, "en", Some(data.path())).unwrap();
        assert!(!actions.join(ACTION).exists());
        assert!(!actions.join(BACKGROUND_ACTION).exists());
    }

    #[test]
    fn removal_tolerates_a_missing_home_and_registration_requires_one() {
        let ui = Path::new("/opt/oink/oink");
        apply_in(ui, false, "en", None).unwrap();
        assert!(apply_in(ui, true, "en", None).is_err());
    }

    #[test]
    fn disabling_removes_stale_actions() {
        let data = tempfile::tempdir().unwrap();
        let actions = data.path().join("nemo/actions");
        std::fs::create_dir_all(&actions).unwrap();
        std::fs::write(actions.join(ACTION), b"stale").unwrap();
        std::fs::write(actions.join(BACKGROUND_ACTION), b"stale").unwrap();
        apply_in(Path::new("/build/oink"), false, "en", Some(data.path())).unwrap();
        assert!(!actions.join(ACTION).exists());
        assert!(!actions.join(BACKGROUND_ACTION).exists());
    }
}
