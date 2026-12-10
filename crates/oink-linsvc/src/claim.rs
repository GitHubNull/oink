//! Administrator-approved claim: the pkexec root executor and the user-side
//! `pkexec` launcher.
//!
//! `pkexec` sets `PKEXEC_UID` from the authenticated caller. The root executor
//! writes only `/var/lib/oink` and enables the systemd unit; it never reads or
//! copies anything from the claiming user's home (the user backend pushes its
//! snapshot over the authenticated socket right after).

use crate::{Layout, UNIT_NAME, store};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    Approved,
    Declined,
    Failed,
}

/// pkexec exits 126 when the user dismisses the dialog and 127 on errors.
pub fn classify_exit(code: Option<i32>) -> Elevation {
    match code {
        Some(0) => Elevation::Approved,
        Some(126) => Elevation::Declined,
        _ => Elevation::Failed,
    }
}

pub fn claim_command(agent_exe: &Path) -> Command {
    let pkexec = if Path::new("/usr/bin/pkexec").is_file() {
        "/usr/bin/pkexec"
    } else {
        "pkexec"
    };
    let mut command = Command::new(pkexec);
    command.arg(agent_exe).arg("prelogin-claim");
    command
}

/// Ask polkit once for administrator approval to claim the pre-login identity.
pub fn elevate_claim(agent_exe: &Path) -> Elevation {
    let status = claim_command(agent_exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match status {
        Ok(status) => classify_exit(status.code()),
        Err(error) => {
            tracing::warn!(%error, "failed to launch pkexec for pre-login claim");
            Elevation::Failed
        }
    }
}

fn systemctl() -> PathBuf {
    ["/bin/systemctl", "/usr/bin/systemctl"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("systemctl"))
}

pub fn set_unit_enabled(enable: bool) -> io::Result<()> {
    let mut command = Command::new(systemctl());
    // Disabling the unit while inside it must never stop our own cgroup.
    let action = if enable { "enable" } else { "disable" };
    if enable {
        command.args(["enable", "--now", UNIT_NAME]);
    } else {
        command.args(["disable", UNIT_NAME]);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let output = run_bounded(command, Duration::from_secs(15))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "systemctl {action} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

fn run_bounded(mut command: Command, limit: Duration) -> io::Result<std::process::Output> {
    let mut child = command.spawn()?;
    let deadline = std::time::Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            let mut stderr = Vec::new();
            if let Some(mut pipe) = child.stderr.take() {
                use std::io::Read as _;
                let _ = pipe.read_to_end(&mut stderr);
            }
            return Ok(std::process::Output {
                status,
                stdout: Vec::new(),
                stderr,
            });
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "systemctl timed out"));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Root side of `oink-agent prelogin-claim` (invoked by polkit).
pub fn run_claim(layout: &Layout) -> Result<(), String> {
    // SAFETY: read-only credential query.
    if unsafe { libc::geteuid() } != 0 {
        return Err("prelogin-claim must run as root".into());
    }
    let uid = std::env::var("PKEXEC_UID")
        .map_err(|_| "PKEXEC_UID is missing; prelogin-claim must be invoked through polkit".to_string())?
        .parse::<u32>()
        .map_err(|_| "invalid PKEXEC_UID".to_string())?;
    if uid < 1000 {
        return Err("system accounts cannot own the pre-login identity".into());
    }
    claim_for(layout, uid).map_err(|e| e.to_string())
}

pub fn claim_for(layout: &Layout, uid: u32) -> io::Result<()> {
    store::ensure_machine_dirs(layout)?;
    store::claim(layout, uid)?;
    if let Err(error) = set_unit_enabled(true) {
        let _ = store::release(layout, uid);
        return Err(error);
    }
    tracing::info!(owner_uid = uid, "pre-login identity claimed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkexec_exit_codes_map_to_declined_or_failed() {
        assert_eq!(classify_exit(Some(0)), Elevation::Approved);
        assert_eq!(classify_exit(Some(126)), Elevation::Declined);
        for code in [Some(1), Some(125), Some(127), Some(-1), None] {
            assert_eq!(classify_exit(code), Elevation::Failed);
        }
    }

    #[test]
    fn pkexec_command_pins_agent_path_and_fixed_subcommand() {
        let command = claim_command(Path::new("/opt/oink/oink-agent"));
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["/opt/oink/oink-agent", "prelogin-claim"]);
    }
}
