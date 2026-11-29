//! Dolphin service menu in `~/.local/share/kio/servicemenus` (KF5/KF6).
//! One action covers files, folders and the folder background: `%f` is the
//! selected path (or the folder itself on background), and the backend
//! resolves a selected file to its parent.
use super::data_home;
use crate::paste_file::title;
use std::io;
use std::path::Path;

const MENU: &str = "oink-paste-as-file.desktop";

pub(super) fn apply(ui: &Path, register: bool, language: &str) -> io::Result<()> {
    apply_in(ui, register, language, data_home().ok().as_deref())
}

fn apply_in(ui: &Path, register: bool, language: &str, data_home: Option<&Path>) -> io::Result<()> {
    let Some(base) = data_home else {
        // An unresolvable home means nothing could have been registered.
        return Ok(());
    };
    let dir = base.join("kio/servicemenus");
    if !register {
        return match std::fs::remove_file(dir.join(MENU)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
    }
    std::fs::create_dir_all(&dir)?;
    oink_foundation::storage::atomic_write(&dir.join(MENU), menu_contents(ui, language).as_bytes())
}

fn menu_contents(ui: &Path, language: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Service\nServiceTypes=KonqPopupMenu/Plugin\nMimeType=all/allfiles;inode/directory;\nActions=OinkPasteAsFile;\nX-KDE-Priority=TopLevel\n\n[Desktop Action OinkPasteAsFile]\nName={name}\nExec=\"{exe}\" --paste-as-file \"%f\"\nIcon=edit-paste\n",
        name = title(language),
        exe = ui.display(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_covers_files_folders_and_launches_the_gui() {
        let menu = menu_contents(Path::new("/opt/oink/oink"), "zh-Hans");
        assert!(menu.contains("Type=Service"), "{menu}");
        assert!(menu.contains("MimeType=all/allfiles;inode/directory;"), "{menu}");
        assert!(menu.contains("Actions=OinkPasteAsFile;"), "{menu}");
        assert!(menu.contains("Name=粘贴为文件"), "{menu}");
        assert!(
            menu.contains("Exec=\"/opt/oink/oink\" --paste-as-file \"%f\""),
            "{menu}"
        );
    }

    #[test]
    fn apply_writes_and_removes_the_menu() {
        let data = tempfile::tempdir().unwrap();
        let menu = data.path().join("kio/servicemenus").join(MENU);
        let ui = Path::new("/opt/oink/oink");
        apply_in(ui, true, "en", Some(data.path())).unwrap();
        assert!(menu.is_file());
        apply_in(ui, false, "en", Some(data.path())).unwrap();
        assert!(!menu.exists());
        // Removal is idempotent and tolerates a missing home.
        apply_in(ui, false, "en", Some(data.path())).unwrap();
        apply_in(ui, false, "en", None).unwrap();
    }
}
