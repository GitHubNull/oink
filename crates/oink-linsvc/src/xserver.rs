//! Display-manager X server discovery (x11vnc's `/proc` cmdline approach).
//!
//! The DM's Xorg process is authoritative for both the display number and its
//! `-auth` cookie file. When Xorg uses `-displayfd` (GDM) or omits `-auth` on
//! the command line, fall back to its environment and the well-known DM paths.
//! A Wayland-only DM has no Xorg process and returns `None` (quiet standby).

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XSession {
    pub display: String,
    pub auth: PathBuf,
    pub pid: u32,
}

fn is_display(value: &str) -> bool {
    let Some(rest) = value.strip_prefix(':') else {
        return false;
    };
    let digits = rest.split('.').next().unwrap_or("");
    !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && rest.split('.').count() <= 2
        && rest
            .split('.')
            .nth(1)
            .is_none_or(|screen| !screen.is_empty() && screen.bytes().all(|b| b.is_ascii_digit()))
}

fn is_x_server(argv0: &str) -> bool {
    matches!(
        Path::new(argv0).file_name().and_then(|n| n.to_str()),
        Some("Xorg" | "X")
    )
}

fn environ_map(pid_dir: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = std::fs::read(pid_dir.join("environ")) else {
        return Vec::new();
    };
    bytes
        .split(|b| *b == 0)
        .filter_map(|entry| {
            let text = std::str::from_utf8(entry).ok()?;
            let (key, value) = text.split_once('=')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

pub fn valid_auth(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

/// Well-known DM Xauthority paths for a display when neither `-auth` nor the
/// Xorg environment names one.
pub fn fallbacks(display: &str, proc_root: &Path) -> Vec<PathBuf> {
    let mut out = vec![
        PathBuf::from(format!("/var/run/lightdm/root/{display}")),
        PathBuf::from(format!("/run/lightdm/root/{display}")),
        PathBuf::from("/var/lib/gdm3/.Xauthority"),
        PathBuf::from(format!("/var/run/mdm/{display}")),
    ];
    let mdm = proc_root.parent().map(|p| p.join("run/mdm"));
    if let Some(dir) = mdm.filter(|d| d.is_dir()) {
        out.extend(std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()));
    }
    if let Ok(users) = std::fs::read_to_string("/etc/passwd") {
        for line in users.lines() {
            let mut fields = line.split(':');
            let (Some(name), _, Some(uid)) = (fields.next(), fields.next(), fields.next()) else {
                continue;
            };
            if matches!(name, "gdm" | "gdm3")
                && let Ok(uid) = uid.parse::<u32>()
            {
                out.push(PathBuf::from(format!("/run/user/{uid}/gdm/Xauthority")));
            }
        }
    } else if let Ok(run_user) = std::fs::read_dir("/run/user") {
        for entry in run_user.flatten() {
            out.push(entry.path().join("gdm/Xauthority"));
        }
    }
    out
}

fn parse_entry(pid_dir: &Path) -> Option<(String, PathBuf)> {
    let cmdline = std::fs::read(pid_dir.join("cmdline")).ok()?;
    let args: Vec<&str> = cmdline
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| std::str::from_utf8(s).ok())
        .collect::<Option<_>>()?;
    let argv0 = *args.first()?;
    if !is_x_server(argv0) {
        return None;
    }
    let env = environ_map(pid_dir);
    let env_get = |key: &str| {
        env.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let display = args
        .iter()
        .skip(1)
        .find(|arg| is_display(arg))
        .map(|s| (*s).to_owned())
        .or_else(|| env_get("DISPLAY").filter(|v| is_display(v)))?;
    let auth = args
        .windows(2)
        .find(|pair| pair[0] == "-auth" && !pair[1].is_empty())
        .map(|pair| PathBuf::from(pair[1]))
        .or_else(|| env_get("XAUTHORITY").map(PathBuf::from))
        .filter(|p| valid_auth(p))
        .or_else(|| {
            fallbacks(&display, pid_dir.parent()?)
                .into_iter()
                .find(|p| valid_auth(p))
        })?;
    Some((display, auth))
}

/// Find the DM's X server under `/proc` (injectable for tests).
pub fn discover(proc_root: &Path) -> Option<XSession> {
    let mut entries: Vec<_> = std::fs::read_dir(proc_root)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()))
        .collect();
    entries.sort_by_key(|e| e.file_name().to_string_lossy().parse::<u32>().unwrap_or(u32::MAX));
    entries.into_iter().find_map(|entry| {
        let pid = entry.file_name().to_string_lossy().parse::<u32>().ok()?;
        let (display, auth) = parse_entry(&entry.path())?;
        Some(XSession { display, auth, pid })
    })
}

/// True when an `Xorg`/`X` server process runs under `/proc`. Unlike
/// [`discover`] this ignores the auth file: user-facing callers run without
/// root and cannot read a DM-owned auth (`/var/run/lightdm/root` is 0700).
fn has_x_server(proc_root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return false;
    };
    entries.flatten().any(|entry| {
        if !entry.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            return false;
        };
        let Some(argv0) = cmdline.split(|b| *b == 0).find(|s| !s.is_empty()) else {
            return false;
        };
        std::str::from_utf8(argv0).is_ok_and(is_x_server)
    })
}

/// True when a display manager is running without an Xorg server (a Wayland
/// greeter such as GDM/SDDM on Wayland; Xwayland does not count as Xorg).
pub fn wayland_only(proc_root: &Path) -> bool {
    if has_x_server(proc_root) {
        return false;
    }
    const DM_PROCESSES: &[&str] = &[
        "gdm",
        "gdm3",
        "gdm-wayland-session",
        "sddm",
        "sddm-greeter",
        "lightdm",
        "mdm",
        "weston",
        "cage",
        "kwin_wayland",
    ];
    std::fs::read_dir(proc_root)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
                return false;
            };
            let Some(argv0) = cmdline.split(|b| *b == 0).find(|s| !s.is_empty()) else {
                return false;
            };
            let Ok(argv0) = std::str::from_utf8(argv0) else {
                return false;
            };
            let name = Path::new(argv0).file_name().and_then(|n| n.to_str()).unwrap_or("");
            DM_PROCESSES.contains(&name)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_proc_entry(proc_root: &Path, pid: u32, argv: &[&str], environ: &[&str]) {
        let dir = proc_root.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let mut cmdline = argv.join("\0").into_bytes();
        cmdline.push(0);
        std::fs::write(dir.join("cmdline"), cmdline).unwrap();
        let mut env = environ.join("\0").into_bytes();
        if !environ.is_empty() {
            env.push(0);
        }
        std::fs::write(dir.join("environ"), env).unwrap();
    }

    #[test]
    fn display_syntax_accepts_x11_displays_only() {
        for ok in [":0", ":1", ":10.0", ":99"] {
            assert!(is_display(ok), "{ok}");
        }
        for bad in ["", "0", ":abc", ":-1", ":1.", "::0", ":1.2.3"] {
            assert!(!is_display(bad), "{bad}");
        }
    }

    #[test]
    fn mdm_lightdm_and_gdm_xorg_cmdlines_are_parsed() {
        let temp = tempfile::tempdir().unwrap();
        let proc_root = temp.path().join("proc");
        std::fs::create_dir_all(&proc_root).unwrap();
        let mdm_auth = temp.path().join("mdm-auth");
        let gdm_auth = temp.path().join("gdm-auth");
        std::fs::write(&mdm_auth, b"cookie").unwrap();
        std::fs::write(&gdm_auth, b"cookie").unwrap();

        fake_proc_entry(
            &proc_root,
            200,
            &[
                "/usr/lib/xorg/Xorg",
                ":0",
                "-auth",
                mdm_auth.to_str().unwrap(),
                "-nolisten",
                "tcp",
            ],
            &[],
        );
        let found = discover(&proc_root).unwrap();
        assert_eq!(found.pid, 200);
        assert_eq!(found.display, ":0");
        assert_eq!(found.auth, mdm_auth);

        std::fs::remove_dir_all(&proc_root).unwrap();
        fake_proc_entry(
            &proc_root,
            42,
            &[
                "/usr/bin/Xorg",
                "vt1",
                "-displayfd",
                "3",
                "-auth",
                gdm_auth.to_str().unwrap(),
            ],
            &["DISPLAY=:1", "XDG_SESSION_TYPE=x11"],
        );
        let found = discover(&proc_root).unwrap();
        assert_eq!(found.pid, 42);
        assert_eq!(found.display, ":1");
        assert_eq!(found.auth, gdm_auth);
    }

    #[test]
    fn environ_auth_and_xserver_name_filtering() {
        let temp = tempfile::tempdir().unwrap();
        let proc_root = temp.path().join("proc");
        let auth = temp.path().join("auth");
        std::fs::write(&auth, b"cookie").unwrap();
        fake_proc_entry(
            &proc_root,
            10,
            &["/usr/bin/gnome-shell", ":0", "-auth", "/nonexistent"],
            &[],
        );
        assert!(discover(&proc_root).is_none(), "non-X processes are ignored");
        fake_proc_entry(
            &proc_root,
            11,
            &["/usr/bin/X", ":2"],
            &[&format!("XAUTHORITY={}", auth.display())],
        );
        let found = discover(&proc_root).unwrap();
        assert_eq!(found.display, ":2");
        assert_eq!(found.auth, auth);
    }

    #[test]
    fn wayland_only_or_empty_auth_yields_none() {
        let temp = tempfile::tempdir().unwrap();
        let proc_root = temp.path().join("proc");
        std::fs::create_dir_all(&proc_root).unwrap();
        fake_proc_entry(&proc_root, 10, &["/usr/bin/gdm3"], &[]);
        fake_proc_entry(&proc_root, 11, &["/usr/lib/xorg/Xorg", ":0", "-auth", "/missing"], &[]);
        assert!(discover(&proc_root).is_none());
        assert!(
            !wayland_only(&proc_root),
            "a running Xorg is an X11 greeter even when its auth is unreadable"
        );
    }

    #[test]
    fn wayland_only_ignores_a_root_only_lightdm_auth() {
        let temp = tempfile::tempdir().unwrap();
        let proc_root = temp.path().join("proc");
        std::fs::create_dir_all(&proc_root).unwrap();
        fake_proc_entry(
            &proc_root,
            1081,
            &[
                "/usr/lib/xorg/Xorg",
                "-core",
                ":0",
                "-seat",
                "seat0",
                "-auth",
                "/var/run/lightdm/root/:0",
            ],
            &[],
        );
        fake_proc_entry(&proc_root, 1063, &["/usr/sbin/lightdm"], &[]);
        // The user backend cannot enter the 0700 LightDM auth directory, so
        // discover() is blind; the Xorg process still rules out Wayland-only.
        assert!(discover(&proc_root).is_none());
        assert!(!wayland_only(&proc_root));
    }

    #[test]
    fn wayland_only_requires_a_dm_and_no_xorg() {
        let temp = tempfile::tempdir().unwrap();
        let proc_root = temp.path().join("proc");
        std::fs::create_dir_all(&proc_root).unwrap();
        assert!(!wayland_only(&proc_root), "no DM running");
        fake_proc_entry(&proc_root, 10, &["/usr/bin/Xwayland", ":1", "-auth", "/tmp/xauth"], &[]);
        assert!(!wayland_only(&proc_root), "Xwayland alone is a user session, not a DM");
        fake_proc_entry(&proc_root, 11, &["/usr/bin/gdm-wayland-session"], &[]);
        assert!(wayland_only(&proc_root));
        let auth = temp.path().join("auth");
        std::fs::write(&auth, b"cookie").unwrap();
        fake_proc_entry(
            &proc_root,
            12,
            &["/usr/lib/xorg/Xorg", ":0", "-auth", auth.to_str().unwrap()],
            &[],
        );
        assert!(!wayland_only(&proc_root), "GDM X11 greeter has Xorg");
    }
}
