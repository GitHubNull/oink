use super::*;
use crate::SnapshotFile;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn ready_screen() -> Observation {
    Observation {
        enabled_owner: Some(1000),
        x_available: true,
        user_active: false,
    }
}

#[test]
fn state_machine_starts_only_at_ready_login_screen_and_yields_to_users() {
    let t0 = Instant::now();
    let mut sup = Supervisor::default();
    for blocked in [
        Observation::default(),
        Observation {
            enabled_owner: None,
            ..ready_screen()
        },
        Observation {
            x_available: false,
            ..ready_screen()
        },
        Observation {
            user_active: true,
            ..ready_screen()
        },
    ] {
        assert_eq!(sup.tick(&blocked, t0, false), Tick::Idle);
        assert!(!sup.may_start(&blocked, t0));
    }
    assert!(sup.may_start(&ready_screen(), t0));
    sup.running = true;
    sup.last_start = Some(t0);
    assert_eq!(sup.tick(&ready_screen(), t0, false), Tick::Running);
    assert!(!sup.may_start(&ready_screen(), t0));

    let logged_in = Observation {
        user_active: true,
        ..ready_screen()
    };
    assert_eq!(sup.tick(&logged_in, t0, false), Tick::Stopped);
    assert!(!sup.may_start(&ready_screen(), t0 + RESTART_DELAY - Duration::from_secs(1)));
    assert!(sup.may_start(&ready_screen(), t0 + RESTART_DELAY));
}

#[tokio::test]
async fn socket_roundtrip_rejects_non_socket_path() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("run/oink/prelogin.sock");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"regular file").unwrap();
    assert_eq!(bind_socket(&path).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    std::fs::remove_file(&path).unwrap();
    let listener = bind_socket(&path).unwrap();
    assert!(path.exists());
    drop(listener);
    std::fs::remove_file(&path).unwrap();
}

#[derive(Clone)]
struct TestProbe {
    x_available: Arc<AtomicBool>,
    user_active: Arc<AtomicBool>,
}

impl Probe for TestProbe {
    fn observe(
        &self,
        layout: &Layout,
        proc_root: &Path,
        _exclude: Option<u32>,
    ) -> (Option<xserver::XSession>, Observation) {
        let x = self
            .x_available
            .load(Ordering::Relaxed)
            .then(|| xserver::discover(proc_root))
            .flatten();
        let enabled_owner = store::ready(layout).ok().flatten();
        let observed = Observation {
            enabled_owner,
            x_available: x.is_some(),
            user_active: self.user_active.load(Ordering::Relaxed),
        };
        (x, observed)
    }
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(100)).await;
    tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(5)))
        .await
        .unwrap();
}

async fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ready() {
            settle().await;
            return;
        }
        settle().await;
    }
    panic!("timed out waiting for {what}");
}

async fn wait_for(path: &Path) {
    wait_until(&path.display().to_string(), || path.exists()).await;
}

fn process_gone(pid: u32) -> bool {
    // SAFETY: signal 0 only checks existence of the reaped child pid.
    unsafe { libc::kill(pid as i32, 0) != 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) }
}

#[derive(Clone, Default)]
struct TestUnits(Arc<std::sync::Mutex<Vec<bool>>>);

impl TestUnits {
    fn calls(&self) -> Vec<bool> {
        self.0.lock().unwrap().clone()
    }
}

impl UnitControl for TestUnits {
    fn set_enabled(&self, enable: bool) -> io::Result<()> {
        self.0.lock().unwrap().push(enable);
        Ok(())
    }
}

async fn exchange_realtime(socket: &Path, frame: &Frame) -> Frame {
    let ticker = async {
        for _ in 0..200 {
            tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(5)))
                .await
                .unwrap();
        }
    };
    tokio::pin!(ticker);
    tokio::select! {
        result = wire::exchange(socket, frame) => result.unwrap(),
        () = &mut ticker => panic!("exchange did not finish in real time"),
    }
}

#[tokio::test(start_paused = true)]
async fn supervisor_end_to_end_claim_push_spawn_handoff_and_release() {
    use std::os::unix::fs::PermissionsExt as _;

    let temp = tempfile::tempdir().unwrap();
    let layout = Layout {
        root: temp.path().join("lib/oink"),
        run_dir: temp.path().join("run/oink"),
        binary_dir: temp.path().join("opt/oink"),
    };
    std::fs::create_dir_all(&layout.binary_dir).unwrap();
    let script = layout.backend_exe();
    std::fs::write(
        &script,
        concat!(
            "#!/bin/sh\n",
            "umask 077\n",
            "mkdir -p \"$HOME\"\n",
            "printf 'DISPLAY=%s\\nXAUTHORITY=%s\\nHOME=%s\\nOINK_PRELOGIN=%s\\nXDG_CACHE_HOME=%s\\nDBUS_SESSION_BUS_ADDRESS=%s\\nGTK_A11Y=%s\\nNO_AT_BRIDGE=%s\\n' ",
            "\"$DISPLAY\" \"$XAUTHORITY\" \"$HOME\" \"$OINK_PRELOGIN\" \"$XDG_CACHE_HOME\" \"$DBUS_SESSION_BUS_ADDRESS\" \"$GTK_A11Y\" \"$NO_AT_BRIDGE\" > \"$HOME/worker-env.txt\"\n",
            "echo $$ > \"$HOME/worker.pid\"\n",
            "trap 'echo stopped > \"$HOME/worker-stopped.txt\"; exit 0' TERM INT\n",
            "while true; do sleep 30 & wait $!; done\n",
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let auth = temp.path().join("mdm-auth");
    std::fs::write(&auth, b"cookie").unwrap();
    let proc_root = temp.path().join("proc");
    let pid_dir = proc_root.join("42");
    std::fs::create_dir_all(&pid_dir).unwrap();
    let mut cmdline = format!("/usr/lib/xorg/Xorg\0:99\0-auth\0{}\0", auth.display()).into_bytes();
    cmdline.push(0);
    std::fs::write(pid_dir.join("cmdline"), cmdline).unwrap();

    let x_available = Arc::new(AtomicBool::new(true));
    let user_active = Arc::new(AtomicBool::new(false));
    let probe = TestProbe {
        x_available: x_available.clone(),
        user_active: user_active.clone(),
    };
    let units = TestUnits::default();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let task_layout = layout.clone();
    let task_root = proc_root.clone();
    let task_units = units.clone();
    let supervisor = tokio::spawn(async move {
        run_with_probe(&task_layout, &task_root, probe, task_units, async move {
            let _ = stop_rx.await;
        })
        .await
    });

    let socket = layout.socket_path();
    wait_for(&socket).await;
    let state = wire::exchange(&socket, &Frame::Status).await.unwrap();
    assert!(matches!(
        state,
        Frame::State {
            enabled: false,
            owner: OwnerView::None,
            snapshot: false
        }
    ));

    // SAFETY: read-only credential query; the test uid owns the temp store.
    let uid = unsafe { libc::geteuid() };
    store::claim(&layout, uid).unwrap();
    let files = vec![
        (SnapshotFile::DeviceKey, vec![9; 32]),
        (SnapshotFile::GroupState, b"{\"group\":1}".to_vec()),
    ];
    let pushed = wire::exchange(&socket, &Frame::Snapshot { files }).await.unwrap();
    assert!(matches!(
        pushed,
        Frame::State {
            enabled: true,
            owner: OwnerView::Caller,
            snapshot: true
        }
    ));
    assert_eq!(
        std::fs::metadata(layout.identity_dir()).unwrap().permissions().mode() & 0o777,
        0o700
    );

    let work = layout.work_dir();
    wait_for(&work.join("worker-env.txt")).await;
    let env_dump = std::fs::read_to_string(work.join("worker-env.txt")).unwrap();
    assert!(env_dump.contains("DISPLAY=:99\n"), "{env_dump}");
    assert!(
        env_dump.contains(&format!("XAUTHORITY={}\n", auth.display())),
        "{env_dump}"
    );
    assert!(env_dump.contains(&format!("HOME={}\n", work.display())), "{env_dump}");
    assert!(env_dump.contains("OINK_PRELOGIN=1\n"), "{env_dump}");
    assert!(
        env_dump.contains(&format!("XDG_CACHE_HOME={}\n", work.join("Cache").display())),
        "{env_dump}"
    );
    assert!(env_dump.contains("DBUS_SESSION_BUS_ADDRESS=disable:\n"), "{env_dump}");
    assert!(env_dump.contains("GTK_A11Y=none\n"), "{env_dump}");
    assert!(env_dump.contains("NO_AT_BRIDGE=1\n"), "{env_dump}");
    let first_pid: u32 = std::fs::read_to_string(work.join("worker.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    user_active.store(true, Ordering::Relaxed);
    wait_for(&work.join("worker-stopped.txt")).await;
    assert!(process_gone(first_pid), "worker must be reaped");

    user_active.store(false, Ordering::Relaxed);
    let mut second_pid = first_pid;
    wait_until("worker restart on greeter", || {
        second_pid = std::fs::read_to_string(work.join("worker.pid"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(first_pid);
        second_pid != first_pid
    })
    .await;
    assert!(!process_gone(second_pid));

    let released = exchange_realtime(&socket, &Frame::Release).await;
    assert!(matches!(
        released,
        Frame::State {
            enabled: false,
            owner: OwnerView::None,
            snapshot: false
        }
    ));
    assert_eq!(units.calls(), vec![false]);
    assert!(!layout.identity_dir().exists());
    assert!(process_gone(second_pid), "release stops the live worker");

    x_available.store(false, Ordering::Relaxed);
    stop_tx.send(()).unwrap();
    supervisor.await.unwrap().unwrap();
    assert!(!socket.exists());
}
