//! Thin root supervisor (`oink-backend --prelogin-supervise`).
//!
//! Owns at most one `--prelogin` worker at the display manager's X server.
//! It contains no network or protocol logic: it discovers X, checks logind
//! sessions, spawns/stops the worker, and serves the authenticated snapshot /
//! release socket. All store mutations run on this single loop task.

use crate::{Frame, Layout, OwnerView, PRELOGIN_TOKEN, claim, session, store, wire, worker, xserver};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, FileTypeExt as _, PermissionsExt};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

const POLL: Duration = Duration::from_millis(1500);
const RESTART_DELAY: Duration = Duration::from_secs(5);
const STOP_GRACE: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Observation {
    pub enabled_owner: Option<u32>,
    pub x_available: bool,
    pub user_active: bool,
}

impl Observation {
    fn wanted(&self) -> bool {
        self.enabled_owner.is_some() && self.x_available && !self.user_active
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tick {
    Idle,
    Running,
    Stopped,
    Exited,
}

#[derive(Debug, Default)]
struct Supervisor {
    running: bool,
    last_start: Option<Instant>,
}

impl Supervisor {
    fn tick(&mut self, observed: &Observation, now: Instant, child_exited: bool) -> Tick {
        if !self.running {
            return Tick::Idle;
        }
        if child_exited {
            self.running = false;
            self.last_start = Some(now);
            return Tick::Exited;
        }
        if observed.wanted() {
            return Tick::Running;
        }
        self.running = false;
        self.last_start = Some(now);
        Tick::Stopped
    }

    fn may_start(&self, observed: &Observation, now: Instant) -> bool {
        observed.wanted()
            && !self.running
            && self
                .last_start
                .is_none_or(|at| now.saturating_duration_since(at) >= RESTART_DELAY)
    }
}

struct ChildProcess {
    child: tokio::process::Child,
}

impl ChildProcess {
    fn spawn(layout: &Layout, x: &xserver::XSession) -> io::Result<Self> {
        let roots = worker::roots(layout);
        let mut command = tokio::process::Command::new(layout.backend_exe());
        command
            .arg("--prelogin")
            .current_dir(&layout.binary_dir)
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("DISPLAY", &x.display)
            .env("XAUTHORITY", &x.auth)
            .env("XDG_SESSION_TYPE", "x11")
            .env("HOME", &roots.data)
            .env("XDG_DATA_HOME", &roots.data)
            .env("XDG_CACHE_HOME", &roots.cache)
            .env("XDG_CONFIG_HOME", roots.data.join("Config"))
            .env("XDG_STATE_HOME", roots.data.join("State"))
            .env(PRELOGIN_TOKEN, "1")
            // Without an explicit value libdbus autolaunches a session bus over
            // the greeter's X11 display — as root — and then D-Bus-activates
            // at-spi, gvfs and the xdg portals inside the pre-login cgroup.
            .env("DBUS_SESSION_BUS_ADDRESS", "disable:")
            .env("GTK_A11Y", "none")
            .env("NO_AT_BRIDGE", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);
        Ok(Self {
            child: command.spawn()?,
        })
    }

    async fn stop(&mut self) -> io::Result<()> {
        if self.child.try_wait()?.is_some() {
            return Ok(());
        }
        if let Some(pid) = self.child.id() {
            // SAFETY: pid is our live child; SIGTERM triggers the host's graceful drain.
            unsafe { libc::kill(pid as i32, libc::SIGTERM) };
        }
        match tokio::time::timeout(STOP_GRACE, self.child.wait()).await {
            Ok(Ok(status)) => {
                if !status.success() {
                    tracing::warn!(?status, "pre-login backend exited non-zero during handoff");
                }
                Ok(())
            }
            Ok(Err(error)) => Err(error),
            Err(_) => {
                tracing::warn!("pre-login backend did not exit in time; killing");
                self.child.kill().await?;
                self.child.wait().await.map(|_| ())
            }
        }
    }
}

struct SocketCommand {
    uid: u32,
    frame: Frame,
    reply: oneshot::Sender<Frame>,
}

async fn serve_connection<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    uid: u32,
    tx: &mpsc::Sender<SocketCommand>,
) -> io::Result<()> {
    let request = wire::read_frame(&mut stream).await?;
    let (reply, wait) = oneshot::channel();
    tx.send(SocketCommand {
        uid,
        frame: request,
        reply,
    })
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "supervisor stopped"))?;
    let response = wait
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "supervisor dropped reply"))?;
    wire::write_frame(&mut stream, &response).await
}

fn bind_socket(path: &Path) -> io::Result<tokio::net::UnixListener> {
    if let Some(parent) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o755).create(parent)?;
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755))?;
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if !meta.file_type().is_socket() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "pre-login socket path is not a socket",
            ));
        }
        std::fs::remove_file(path)?;
    }
    let listener = tokio::net::UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o666))?;
    Ok(listener)
}

trait UnitControl: Clone + Send + 'static {
    fn set_enabled(&self, enable: bool) -> io::Result<()>;
}

#[derive(Clone, Copy)]
struct SystemUnitControl;

impl UnitControl for SystemUnitControl {
    fn set_enabled(&self, enable: bool) -> io::Result<()> {
        claim::set_unit_enabled(enable)
    }
}

async fn handle_command<U: UnitControl>(
    layout: &Layout,
    units: &U,
    supervisor: &mut Supervisor,
    child: &mut Option<ChildProcess>,
    cmd: SocketCommand,
) {
    let uid = cmd.uid;
    let response = match cmd.frame {
        Frame::Status => match store::status(layout, uid) {
            Ok(state) => Frame::State {
                enabled: state.enabled,
                owner: state.owner,
                snapshot: state.snapshot,
            },
            Err(error) => Frame::Failed {
                error: format!("status: {error}"),
            },
        },
        Frame::Snapshot { files } => match store::push(layout, uid, &files) {
            Ok(state) => Frame::State {
                enabled: state.enabled,
                owner: state.owner,
                snapshot: state.snapshot,
            },
            Err(error) => Frame::Failed {
                error: error.to_string(),
            },
        },
        Frame::Release => match store::release(layout, uid) {
            Ok(state) => {
                if state.owner == OwnerView::None {
                    if let Some(mut running) = child.take()
                        && let Err(error) = running.stop().await
                    {
                        tracing::warn!(%error, "pre-login worker stop failed during release");
                    }
                    supervisor.running = false;
                    let units = units.clone();
                    match tokio::task::spawn_blocking(move || units.set_enabled(false)).await {
                        Ok(Ok(())) => {}
                        Ok(Err(error)) => tracing::warn!(%error, "failed to disable pre-login unit on release"),
                        Err(error) => tracing::warn!(%error, "unit disable worker panicked"),
                    }
                    tracing::info!(uid, "pre-login identity released");
                }
                Frame::State {
                    enabled: state.enabled,
                    owner: state.owner,
                    snapshot: state.snapshot,
                }
            }
            Err(error) => Frame::Failed {
                error: error.to_string(),
            },
        },
        _ => Frame::Failed {
            error: "unsupported request".into(),
        },
    };
    let _ = cmd.reply.send(response);
}

/// Entry of `oink-backend --prelogin-supervise`.
pub fn run() -> u8 {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .try_init();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("oink-prelogin-supervise")
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!(%error, "pre-login supervisor runtime failed");
            return 1;
        }
    };
    match runtime.block_on(run_with(&Layout::system(), Path::new("/proc"))) {
        Ok(()) => 0,
        Err(error) => {
            tracing::error!(%error, "pre-login supervisor failed");
            1
        }
    }
}

pub async fn run_with(layout: &Layout, proc_root: &Path) -> io::Result<()> {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    run_until(layout, proc_root, async move {
        term.recv().await;
    })
    .await
}

trait Probe: Clone + Send + 'static {
    fn observe(
        &self,
        layout: &Layout,
        proc_root: &Path,
        exclude_pid: Option<u32>,
    ) -> (Option<xserver::XSession>, Observation);
}

#[derive(Clone, Copy)]
struct SystemProbe;

impl Probe for SystemProbe {
    fn observe(
        &self,
        layout: &Layout,
        proc_root: &Path,
        exclude_pid: Option<u32>,
    ) -> (Option<xserver::XSession>, Observation) {
        let x = xserver::discover(proc_root);
        let enabled_owner = store::ready(layout).ok().flatten();
        let user_active = session::user_session_active()
            || session::user_backend_alive(proc_root, &layout.backend_exe(), exclude_pid);
        let x_available = x.is_some();
        (
            x,
            Observation {
                enabled_owner,
                x_available,
                user_active,
            },
        )
    }
}

pub async fn run_until<F>(layout: &Layout, proc_root: &Path, shutdown: F) -> io::Result<()>
where
    F: std::future::Future<Output = ()>,
{
    run_with_probe(layout, proc_root, SystemProbe, SystemUnitControl, shutdown).await
}

async fn run_with_probe<P: Probe, U: UnitControl, F: std::future::Future<Output = ()>>(
    layout: &Layout,
    proc_root: &Path,
    probe: P,
    units: U,
    shutdown: F,
) -> io::Result<()> {
    let listener = bind_socket(&layout.socket_path())?;
    let (tx, mut rx) = mpsc::channel::<SocketCommand>(16);
    let mut supervisor = Supervisor::default();
    let mut child: Option<ChildProcess> = None;
    let mut interval = tokio::time::interval(POLL);
    tokio::pin!(shutdown);
    let mut logged_wayland = false;

    loop {
        tokio::select! {
            () = &mut shutdown => break,
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => match stream.peer_cred() {
                        Ok(cred) => {
                            let uid = cred.uid();
                            let tx = tx.clone();
                            tokio::spawn(async move {
                                let _ = serve_connection(stream, uid, &tx).await;
                            });
                        }
                        Err(error) => tracing::warn!(%error, "rejected unauthenticated pre-login socket peer"),
                    },
                    Err(error) => tracing::warn!(%error, "pre-login socket accept failed"),
                }
            }
            Some(cmd) = rx.recv() => handle_command(layout, &units, &mut supervisor, &mut child, cmd).await,
            _ = interval.tick() => {
                let mut exited = false;
                if let Some(running) = child.as_mut() {
                    match running.child.try_wait() {
                        Ok(Some(status)) => {
                            tracing::info!(?status, "pre-login backend exited");
                            child = None;
                            exited = true;
                        }
                        Ok(None) => {}
                        Err(error) => {
                            tracing::warn!(%error, "pre-login child wait failed");
                            child = None;
                            exited = true;
                        }
                    }
                }
                let probe_layout = layout.clone();
                let probe_root = proc_root.to_owned();
                let probe = probe.clone();
                let exclude_pid = child.as_ref().and_then(|c| c.child.id());
                let (x, observed) = tokio::task::spawn_blocking(move || {
                    probe.observe(&probe_layout, &probe_root, exclude_pid)
                })
                .await
                .map_err(|e| io::Error::other(format!("observation worker panicked: {e}")))?;
                if !observed.x_available && !logged_wayland {
                    tracing::info!("no display-manager X server found (Wayland-only DM?); pre-login worker on standby");
                    logged_wayland = true;
                } else if observed.x_available {
                    logged_wayland = false;
                }
                let now = Instant::now();
                match supervisor.tick(&observed, now, exited) {
                    Tick::Stopped => {
                        if let Some(mut running) = child.take()
                            && let Err(error) = running.stop().await
                        {
                            tracing::warn!(%error, "failed to stop pre-login worker");
                        }
                    }
                    Tick::Exited => {
                        tracing::info!("pre-login worker will retry after backoff");
                    }
                    _ => {}
                }
                if supervisor.may_start(&observed, now)
                    && let Some(x) = &x
                {
                    match ChildProcess::spawn(layout, x) {
                        Ok(spawned) => {
                            supervisor.running = true;
                            supervisor.last_start = Some(now);
                            child = Some(spawned);
                            tracing::info!(display = %x.display, pid = x.pid, "pre-login backend started");
                        }
                        Err(error) => {
                            supervisor.last_start = Some(now);
                            tracing::warn!(%error, "failed to spawn pre-login backend");
                        }
                    }
                }
            }
        }
    }
    if let Some(mut running) = child.take() {
        let _ = running.stop().await;
    }
    let _ = std::fs::remove_file(layout.socket_path());
    Ok(())
}

#[cfg(test)]
mod tests;
