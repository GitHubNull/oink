//! User-session observation: never run the pre-login identity while any human
//! user is logged in (same DeviceId mutual exclusion as Windows).
//!
//! Primary source is logind's `ListSessions` on the system bus; utmp is the
//! fallback when D-Bus/logind is unreachable. Display-manager greeter accounts
//! (`gdm`, `lightdm`, `mdm`, …) and uid < 1000 never count as user sessions.

use std::ffi::CStr;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

const CALL_TIMEOUT: Duration = Duration::from_millis(500);

pub const DM_USERS: [&str; 6] = ["gdm", "gdm3", "lightdm", "mdm", "sddm", "root"];

pub fn is_dm_user(uid: u32, name: &str) -> bool {
    uid < 1000 || DM_USERS.contains(&name)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    pub uid: u32,
    pub user: String,
    pub class: Option<String>,
    pub state: Option<String>,
}

pub fn has_human_session(records: &[SessionRecord]) -> bool {
    records.iter().any(|r| {
        !is_dm_user(r.uid, &r.user)
            // A logged-out session whose leftover process (geoclue agent,
            // printer applet, …) never exited stays "closing" in logind until
            // reboot; the human already left the desktop, so it must not block.
            && r.state.as_deref() != Some("closing")
            && match r.class.as_deref() {
                Some(class) => class == "user",
                // utmp has no class column; a human login record is a user session.
                None => true,
            }
    })
}

/// Real uid from `/proc/<pid>/status` (never the `exe` target's owner, which
/// is root for both the user backend and the pre-login worker).
fn process_uids(pid_dir: &Path) -> Option<(u32, u32)> {
    let status = std::fs::read_to_string(pid_dir.join("status")).ok()?;
    let line = status.lines().find(|l| l.starts_with("Uid:"))?;
    let mut ids = line[4..].split_whitespace().map(|v| v.parse::<u32>().ok());
    Some((ids.next()??, ids.next()??))
}

/// Any non-root process running the installed `oink-backend` binary means a
/// user backend owns the identity (covers logind lag and fast user switching).
pub fn user_backend_alive(proc_root: &Path, expected_exe: &Path, exclude_pid: Option<u32>) -> bool {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return true;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if exclude_pid.is_some_and(|pid| name.to_string_lossy() == pid.to_string()) {
            return false;
        }
        let pid_dir = entry.path();
        let Ok(exe) = std::fs::read_link(pid_dir.join("exe")) else {
            return false;
        };
        if exe != expected_exe {
            return false;
        }
        process_uids(&pid_dir).is_none_or(|(real, effective)| real != 0 || effective != 0)
    })
}

fn logind_sessions() -> Option<Vec<SessionRecord>> {
    static BUS: Mutex<Option<dbus::blocking::Connection>> = Mutex::new(None);
    let mut guard = BUS.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = dbus::blocking::Connection::new_system().ok();
    }
    let connection = guard.as_ref()?;
    let proxy = connection.with_proxy("org.freedesktop.login1", "/org/freedesktop/login1", CALL_TIMEOUT);
    let listed: Vec<(String, u32, String, String)> =
        match proxy.method_call("org.freedesktop.login1.Manager", "ListSessions", ()) {
            Ok((rows,)) => rows,
            Err(_) => {
                *guard = None;
                return None;
            }
        };
    let mut records = Vec::with_capacity(listed.len());
    for (session_id, uid, user, _seat) in listed {
        let class = read_property(connection, &session_id, "Class");
        let state = read_property(connection, &session_id, "State");
        records.push(SessionRecord {
            uid,
            user,
            class,
            state,
        });
    }
    Some(records)
}

fn read_property(connection: &dbus::blocking::Connection, session_id: &str, name: &str) -> Option<String> {
    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
    let path = format!("/org/freedesktop/login1/session/{session_id}");
    let proxy = connection.with_proxy("org.freedesktop.login1", path, CALL_TIMEOUT);
    proxy.get::<String>("org.freedesktop.login1.Session", name).ok()
}

/// glibc `getutxent` walks `/var/run/utmp`; serialize the global cursor.
fn utmp_sessions() -> Option<Vec<SessionRecord>> {
    static UTMP: Mutex<()> = Mutex::new(());
    let _guard = UTMP.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    // SAFETY: serialized utmp cursor; returned pointer is read before next call.
    unsafe {
        libc::setutxent();
        loop {
            let entry = libc::getutxent();
            if entry.is_null() {
                break;
            }
            let entry = &*entry;
            if entry.ut_type != libc::USER_PROCESS {
                continue;
            }
            let len = entry
                .ut_user
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.ut_user.len());
            let bytes: Vec<u8> = entry.ut_user[..len].iter().map(|c| *c as u8).collect();
            let user = CStr::from_bytes_with_nul(&[bytes.clone(), vec![0]].concat())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|_| String::from_utf8_lossy(&bytes).into_owned());
            out.push(SessionRecord {
                uid: 1000,
                user,
                class: None,
                state: None,
            });
        }
        libc::endutxent();
    }
    Some(out)
}

pub fn user_session_active() -> bool {
    let records = logind_sessions().or_else(utmp_sessions);
    match records {
        Some(records) => has_human_session(&records),
        // Unknown session state must never start a second identity owner.
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greeter_and_system_accounts_do_not_block_prelogin_but_humans_do() {
        let human = |class: &str, state: &str| SessionRecord {
            uid: 1000,
            user: "wgh".into(),
            class: Some(class.into()),
            state: Some(state.into()),
        };
        let greeter = |name: &str| SessionRecord {
            uid: 113,
            user: name.into(),
            class: Some("user".into()),
            state: Some("online".into()),
        };
        let gdm_greeter = SessionRecord {
            uid: 126,
            user: "gdm".into(),
            class: Some("greeter".into()),
            state: Some("online".into()),
        };
        for name in DM_USERS {
            assert!(!has_human_session(&[greeter(name), gdm_greeter.clone()]), "{name}");
        }
        assert!(has_human_session(&[greeter("gdm"), human("user", "active")]));
        assert!(has_human_session(&[human("user", "online")]));
        assert!(!has_human_session(&[human("user", "closing")]));
    }

    #[test]
    fn a_closing_user_session_left_by_a_lingering_process_does_not_block_prelogin() {
        let base = SessionRecord {
            uid: 1000,
            user: "wgh".into(),
            class: Some("user".into()),
            state: Some("closing".into()),
        };
        assert!(!has_human_session(std::slice::from_ref(&base)));
        // Unknown state (utmp fallback) keeps the conservative behaviour.
        assert!(has_human_session(&[SessionRecord {
            state: None,
            ..base.clone()
        }]));
        assert!(has_human_session(&[SessionRecord {
            state: Some("active".into()),
            ..base
        }]));
    }

    #[test]
    fn missing_exe_link_is_not_mistaken_for_a_user_backend() {
        let temp = tempfile::tempdir().unwrap();
        let pid = temp.path().join("123");
        std::fs::create_dir_all(&pid).unwrap();
        assert!(!user_backend_alive(
            temp.path(),
            Path::new("/opt/oink/oink-backend"),
            None
        ));
    }

    #[test]
    fn non_root_backend_blocks_even_when_the_binary_is_root_owned_and_excludes_self() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("oink-backend");
        std::fs::write(&exe, b"#!/bin/true\n").unwrap();
        for pid in [100, 200] {
            let dir = temp.path().join("proc").join(pid.to_string());
            std::fs::create_dir_all(&dir).unwrap();
            std::os::unix::fs::symlink(&exe, dir.join("exe")).unwrap();
            std::fs::write(
                dir.join("status"),
                "Name:\toink-backend\nUid:\t1000\t1000\t1000\t1000\n",
            )
            .unwrap();
        }
        let proc_root = temp.path().join("proc");
        assert!(user_backend_alive(&proc_root, &exe, None));
        std::fs::write(proc_root.join("200/status"), "Uid:\t0\t0\t0\t0\n").unwrap();
        assert!(
            user_backend_alive(&proc_root, &exe, Some(200)),
            "100 is still a user backend"
        );
        std::fs::write(proc_root.join("100/status"), "Uid:\t0\t0\t0\t0\n").unwrap();
        assert!(!user_backend_alive(&proc_root, &exe, None), "only root workers remain");
        std::fs::write(proc_root.join("100/status"), "Uid:\t1000\t1000\t1000\t1000\n").unwrap();
        assert!(
            !user_backend_alive(&proc_root, &exe, Some(100)),
            "own child pid is excluded"
        );
    }
}
