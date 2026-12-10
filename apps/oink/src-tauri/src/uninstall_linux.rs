//! Linux uninstall cleanup. The package manager owns every installed file, so
//! the app removes only what lives in the user's home and never escalates:
//! autostart entry, file-manager integration, backend, then user data. The
//! dialog hands the `dpkg` command to the user for the installed files and
//! points at `--purge` to remove any claimed pre-login identity in `/var/lib/oink`.
use crate::uninstall::{Failure, Step};
use std::path::{Path, PathBuf};

const STEPS: [Step; 5] = [
    Step::InstalledApp,
    Step::Autostart,
    Step::Integrations,
    Step::StopBackend,
    Step::RemoveData,
];

/// The packaged GUI carries the install marker beside it, mirroring the
/// file-manager integration rule; a build tree must never clean user data.
fn installed_gui(exe: &Path) -> bool {
    exe.file_name().is_some_and(|name| name == "oink")
        && exe.is_file()
        && exe.with_file_name("installed.json").is_file()
}

fn run(mut step_run: impl FnMut(Step) -> Result<(), String>) -> Result<(), Failure> {
    for step in STEPS {
        if let Err(error) = step_run(step) {
            tracing::warn!(?step, %error, "uninstall cleanup failed");
            return Err(Failure::from(step));
        }
    }
    Ok(())
}

fn remove_data(dirs: &[PathBuf]) -> Result<(), String> {
    for dir in dirs {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", dir.display())),
        }
    }
    Ok(())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn start(remote: &oink_agent::remote::RemoteApi) -> Result<(), Failure> {
    let data = remote.data_dir().to_path_buf();
    run(|step| match step {
        Step::InstalledApp => {
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            if installed_gui(&exe) {
                Ok(())
            } else {
                Err("only the installed package can clean user data".into())
            }
        }
        Step::Autostart => oink_autostart::set_enabled(false, &oink_autostart::NoMachineLayer).map(|_| ()),
        Step::Integrations => {
            // The nemo/dolphin/thunar entries live outside the data directory,
            // so removing them is the integration apply path, never a rm.
            let mut config = oink_agent::config::AgentConfig::load_from(&data).map_err(|error| error.to_string())?;
            config.settings.paste_as_file = false;
            config.save().map_err(|error| error.to_string())?;
            oink_agent::paste_file::apply(&config.settings).map_err(|error| error.to_string())
        }
        Step::StopBackend => {
            if oink_agent::host::stop_backend(&data, std::time::Duration::from_secs(15))
                .map_err(|error| error.to_string())?
            {
                Ok(())
            } else {
                Err("backend did not stop".into())
            }
        }
        Step::RemoveData => remove_data(&[
            oink_foundation::paths::data_dir(),
            oink_foundation::paths::cache_dir(),
            oink_foundation::paths::log_dir(),
        ]),
        #[cfg(test)]
        _ => unreachable!("macOS-only step in the Linux sequence"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_first_failed_step_and_reports_it() {
        assert!(run(|_| Ok(())).is_ok());
        for failed in STEPS {
            let mut seen = Vec::new();
            let result = run(|step| {
                seen.push(step);
                if step == failed { Err("boom".into()) } else { Ok(()) }
            });
            assert!(matches!(result, Err(Failure::Step(step)) if step == failed));
            assert_eq!(seen.last(), Some(&failed));
            assert_eq!(seen.len(), STEPS.iter().position(|step| *step == failed).unwrap() + 1);
        }
    }

    #[test]
    fn only_the_packaged_gui_may_clean_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let gui = dir.path().join("oink");
        std::fs::write(&gui, b"").unwrap();
        assert!(!installed_gui(&gui), "install marker missing");
        std::fs::write(dir.path().join("installed.json"), b"{}").unwrap();
        assert!(installed_gui(&gui));
        assert!(!installed_gui(&dir.path().join("oink-backend")));
        assert!(!installed_gui(&dir.path().join("missing")));
    }

    #[test]
    fn remove_data_tolerates_missing_dirs_and_clears_present_ones() {
        let dir = tempfile::tempdir().unwrap();
        let present = dir.path().join("present");
        let missing = dir.path().join("missing");
        std::fs::create_dir_all(present.join("nested")).unwrap();
        std::fs::write(present.join("nested/file"), b"x").unwrap();
        remove_data(&[present.clone(), missing]).unwrap();
        assert!(!present.exists());
    }

    #[test]
    fn linux_failures_serialize_with_their_step_names() {
        for (step, name) in [
            (Step::Autostart, "autostart"),
            (Step::Integrations, "integrations"),
            (Step::StopBackend, "stop_backend"),
            (Step::RemoveData, "remove_data"),
        ] {
            assert_eq!(serde_json::to_value(Failure::from(step)).unwrap(), name);
        }
    }
}
