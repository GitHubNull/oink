//! Thunar custom action in `~/.config/Thunar/uca.xml`. The file belongs to
//! the user: our action is merged in and out, foreign actions stay untouched.
//! `%f` is the selected file or folder; the backend resolves a selected file
//! to its parent, and folder-background clicks pass the folder itself.
use super::config_home;
use crate::paste_file::title;
use std::io;
use std::path::Path;

/// Thunar seeds the user file from this default on first run; when we create
/// the file first, seeding from it preserves the stock actions.
const SYSTEM_UCA: &str = "/etc/xdg/Thunar/uca.xml";
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<actions>\n";
const CLOSE: &str = "</actions>";
const MARKER: &str = "--paste-as-file";

pub(super) fn apply(ui: &Path, register: bool, language: &str) -> io::Result<()> {
    apply_in(
        ui,
        register,
        language,
        config_home().ok().as_deref(),
        Path::new(SYSTEM_UCA),
    )
}

fn apply_in(ui: &Path, register: bool, language: &str, config_home: Option<&Path>, system: &Path) -> io::Result<()> {
    let Some(base) = config_home else {
        return Ok(());
    };
    let uca = base.join("Thunar/uca.xml");
    let existing = match std::fs::read_to_string(&uca) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if !register {
                return Ok(());
            }
            std::fs::read_to_string(system).unwrap_or_else(|_| format!("{HEADER}{CLOSE}"))
        }
        Err(error) => return Err(error),
    };
    let Some(cleaned) = without_ours(&existing) else {
        // A file without an </actions> close tag is not ours to repair.
        return Ok(());
    };
    let contents = if register {
        let at = cleaned.rfind(CLOSE).expect("without_ours checked the close tag");
        let block = action_block(ui, language);
        let mut merged = String::with_capacity(cleaned.len() + block.len() + 1);
        merged.push_str(&cleaned[..at]);
        if !merged.is_empty() && !merged.ends_with('\n') {
            merged.push('\n');
        }
        merged.push_str(&block);
        merged.push_str(&cleaned[at..]);
        merged
    } else {
        cleaned
    };
    if contents == existing {
        return Ok(());
    }
    if let Some(dir) = uca.parent() {
        std::fs::create_dir_all(dir)?;
    }
    oink_foundation::storage::atomic_write(&uca, contents.as_bytes())
}

/// The document without our action blocks; None when the file is malformed.
/// A removed block swallows its own trailing newline so an apply/remove
/// cycle restores the original bytes exactly.
fn without_ours(contents: &str) -> Option<String> {
    if !contents.contains(CLOSE) {
        return None;
    }
    let mut out = String::with_capacity(contents.len());
    let mut rest = contents;
    while let Some(start) = rest.find("<action>") {
        let Some(end) = rest[start..]
            .find("</action>")
            .map(|end| start + end + "</action>".len())
        else {
            break;
        };
        if rest[start..end].contains(MARKER) {
            out.push_str(&rest[..start]);
            rest = &rest[end..];
            rest = rest.strip_prefix('\n').unwrap_or(rest);
        } else {
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    Some(out)
}

fn action_block(ui: &Path, language: &str) -> String {
    format!(
        "<action>\n\t<icon>edit-paste</icon>\n\t<name>{name}</name>\n\t<command>\"{exe}\" --paste-as-file \"%f\"</command>\n\t<patterns>*</patterns>\n\t<directories/>\n\t<files/>\n</action>\n",
        name = xml(title(language)),
        exe = xml(&ui.display().to_string()),
    )
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<actions>\n<action>\n\t<icon>utilities-terminal</icon>\n\t<name>Open Terminal Here</name>\n\t<command>exo-open --launch TerminalEmulator</command>\n\t<patterns>*</patterns>\n\t<directories/>\n</action>\n</actions>\n";

    fn ui() -> &'static Path {
        Path::new("/opt/oink/oink")
    }

    #[test]
    fn registration_merges_and_preserves_foreign_actions() {
        let config = tempfile::tempdir().unwrap();
        let dir = config.path().join("Thunar");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("uca.xml"), STOCK).unwrap();
        apply_in(ui(), true, "zh-Hans", Some(config.path()), Path::new("/nonexistent")).unwrap();
        let merged = std::fs::read_to_string(dir.join("uca.xml")).unwrap();
        assert!(merged.contains("Open Terminal Here"), "{merged}");
        assert!(merged.contains("<name>粘贴为文件</name>"), "{merged}");
        assert!(merged.contains("\"/opt/oink/oink\" --paste-as-file \"%f\""), "{merged}");
        assert!(
            merged.contains("<directories/>") && merged.contains("<files/>"),
            "{merged}"
        );
        assert_eq!(merged.matches("<action>").count(), 2, "{merged}");
        // The stock action stays byte-identical between the header and our block.
        let stock_block = &STOCK[HEADER.len()..STOCK.len() - "</actions>\n".len()];
        assert!(merged.contains(stock_block), "{merged}");
    }

    #[test]
    fn removal_deletes_only_our_block_and_apply_is_idempotent() {
        let config = tempfile::tempdir().unwrap();
        let dir = config.path().join("Thunar");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("uca.xml"), STOCK).unwrap();
        let system = Path::new("/nonexistent");
        apply_in(ui(), true, "en", Some(config.path()), system).unwrap();
        let once = std::fs::read_to_string(dir.join("uca.xml")).unwrap();
        apply_in(ui(), true, "en", Some(config.path()), system).unwrap();
        let twice = std::fs::read_to_string(dir.join("uca.xml")).unwrap();
        assert_eq!(once, twice, "double apply must not duplicate the action");
        apply_in(ui(), false, "en", Some(config.path()), system).unwrap();
        let removed = std::fs::read_to_string(dir.join("uca.xml")).unwrap();
        assert_eq!(removed, STOCK, "removal restores the original bytes");
        // Repeated removal and removal with no file at all are both no-ops.
        apply_in(ui(), false, "en", Some(config.path()), system).unwrap();
        apply_in(ui(), false, "en", Some(Path::new("/nonexistent-config")), system).unwrap();
    }

    #[test]
    fn an_absent_user_file_seeds_from_the_system_default() {
        let config = tempfile::tempdir().unwrap();
        let system = tempfile::tempdir().unwrap();
        let system_uca = system.path().join("uca.xml");
        std::fs::write(&system_uca, STOCK).unwrap();
        apply_in(ui(), true, "en", Some(config.path()), &system_uca).unwrap();
        let merged = std::fs::read_to_string(config.path().join("Thunar/uca.xml")).unwrap();
        assert!(merged.contains("Open Terminal Here"), "{merged}");
        assert!(merged.contains(MARKER), "{merged}");
    }

    #[test]
    fn an_absent_user_and_system_file_create_a_minimal_document() {
        let config = tempfile::tempdir().unwrap();
        apply_in(ui(), true, "en", Some(config.path()), Path::new("/nonexistent")).unwrap();
        let created = std::fs::read_to_string(config.path().join("Thunar/uca.xml")).unwrap();
        assert!(created.starts_with(HEADER), "{created}");
        assert!(created.contains(MARKER), "{created}");
        assert!(created.trim_end().ends_with(CLOSE), "{created}");
    }

    #[test]
    fn a_malformed_file_is_never_touched() {
        let config = tempfile::tempdir().unwrap();
        let dir = config.path().join("Thunar");
        std::fs::create_dir_all(&dir).unwrap();
        let broken = "<actions>\n<action>\n<name>broken";
        std::fs::write(dir.join("uca.xml"), broken).unwrap();
        apply_in(ui(), true, "en", Some(config.path()), Path::new("/nonexistent")).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("uca.xml")).unwrap(), broken);
    }

    #[test]
    fn command_paths_escape_xml_entities() {
        let block = action_block(Path::new("/opt/o&ink/oink"), "en");
        assert!(
            block.contains("\"/opt/o&amp;ink/oink\" --paste-as-file \"%f\""),
            "{block}"
        );
    }
}
