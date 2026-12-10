//! OS login item registration and login-launch detection.
//!
//! - **状态以系统为准**：不另存开关。[`status`] 每次都问系统（macOS 的 `SMAppService.mainApp`、Windows 的
//!   `HKCU\…\Run` 注册表项、Linux 的 XDG autostart 桌面项），用户在系统设置里关掉它时界面能看到。
//! - Registration follows a Settings edit, an onboarding confirmation, or an MSI choice.
//!   Merely starting Oink or reading preferences never registers a login item.
//! - [`launched_at_login`] / [`handle_autostart_arg`]：本次是否由登录项启动（是的话界面不弹主窗口）。
//! - 没有含 C 代码的依赖，Windows 部分可以在 Mac 上交叉检查。
//! - **两层**：用户级登记（上面两种系统登录项）之外，[`set_enabled`] 还负责机器级的
//!   「登录前可用」（Windows 的登录前后台，见 `docs/design/winsvc.md`）。机器级只有一份身份，
//!   属于最近一次打开开机自启的用户；具体操作由调用方通过 [`MachineLayer`] 提供（Windows 上经
//!   `OinkInput` 服务），本 crate 只决定两层的先后与状态合成。macOS 目前没有机器级（[`NoMachineLayer`]）。

use std::process::ExitCode;

use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, test))]
mod run_entry;
#[cfg(windows)]
mod windows;

/// 登录项在系统里的状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchAtLoginState {
    /// 已注册，登录时会启动。
    Enabled,
    /// 没有注册（默认）。
    Disabled,
    /// 已注册，但用户在系统里把它关掉了：登录时不会启动，要用户到系统设置里重新允许。
    RequiresApproval,
    /// 这个进程不能注册登录项（不是从打包的应用运行、平台不支持）。
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchAtLoginProblem {
    MainAppRequired,
    InstalledAppRequired,
    ApprovalRequired,
    DifferentInstallation,
    InvalidRunEntry,
    SystemUnavailable,
    UnsupportedPlatform,
}

impl LaunchAtLoginProblem {
    pub fn code(self) -> &'static str {
        match self {
            Self::MainAppRequired => "main_app_required",
            Self::InstalledAppRequired => "installed_app_required",
            Self::ApprovalRequired => "approval_required",
            Self::DifferentInstallation => "different_installation",
            Self::InvalidRunEntry => "invalid_run_entry",
            Self::SystemUnavailable => "system_unavailable",
            Self::UnsupportedPlatform => "unsupported_platform",
        }
    }
}

/// Machine-level part of launch at login: whether this machine's pre-login
/// backend runs with this user's identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreloginState {
    /// This platform or installation has no machine-level part.
    #[default]
    Unsupported,
    /// The pre-login backend is disabled on this machine.
    Off,
    /// Enabled, and the machine identity is this user's.
    Enabled,
    /// Enabled with another user's identity. This user's choice does not change it
    /// until this user turns launch at login on again.
    OtherUser,
}

/// Why the machine-level part did not reach the requested state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreloginProblem {
    /// Administrator approval was declined or failed.
    ElevationDeclined,
    /// The machine service could not be reached or failed.
    ServiceUnavailable,
    /// The machine service refused the request.
    Rejected,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreloginStatus {
    pub state: PreloginState,
    pub problem: Option<PreloginProblem>,
    /// Linux display manager runs a Wayland greeter without an Xorg server.
    #[serde(default)]
    pub wayland_only: bool,
}

/// Machine-level operations supplied by the platform host.
pub trait MachineLayer {
    /// Read-only current state for this user.
    fn status(&self) -> Result<PreloginState, PreloginProblem>;
    /// Enable with this user's identity. May ask for administrator approval.
    fn claim(&self) -> Result<PreloginState, PreloginProblem>;
    /// Disable when this user owns it; another user's identity is left alone.
    fn release(&self) -> Result<PreloginState, PreloginProblem>;
    /// Whether the machine has a Wayland-only display manager.
    fn wayland_only(&self) -> bool {
        false
    }
}

/// No machine-level part (macOS, tests, development builds).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoMachineLayer;
impl MachineLayer for NoMachineLayer {
    fn status(&self) -> Result<PreloginState, PreloginProblem> {
        Ok(PreloginState::Unsupported)
    }
    fn claim(&self) -> Result<PreloginState, PreloginProblem> {
        Ok(PreloginState::Unsupported)
    }
    fn release(&self) -> Result<PreloginState, PreloginProblem> {
        Ok(PreloginState::Unsupported)
    }
}

fn prelogin_status(result: Result<PreloginState, PreloginProblem>, fallback: PreloginState) -> PreloginStatus {
    match result {
        Ok(state) => PreloginStatus {
            state,
            problem: None,
            wayland_only: false,
        },
        Err(problem) => PreloginStatus {
            state: fallback,
            problem: Some(problem),
            wayland_only: false,
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchAtLoginStatus {
    pub state: LaunchAtLoginState,
    pub problem: Option<LaunchAtLoginProblem>,
    /// The backend fills this from its local confirmation marker, never OS state.
    pub configured: bool,
    /// Machine-level part (pre-login backend). Older payloads omit it.
    #[serde(default)]
    pub prelogin: PreloginStatus,
}

impl LaunchAtLoginStatus {
    pub fn new(state: LaunchAtLoginState, problem: Option<LaunchAtLoginProblem>) -> Self {
        Self {
            state,
            problem,
            configured: false,
            prelogin: PreloginStatus::default(),
        }
    }
    pub fn unavailable(problem: LaunchAtLoginProblem) -> Self {
        Self::new(LaunchAtLoginState::Unavailable, Some(problem))
    }
}

#[cfg(any(target_os = "macos", test))]
fn registration_result(
    enabled: bool,
    result: Result<(), String>,
    after: LaunchAtLoginStatus,
) -> Result<LaunchAtLoginStatus, String> {
    let reached = if enabled {
        matches!(
            after.state,
            LaunchAtLoginState::Enabled | LaunchAtLoginState::RequiresApproval
        )
    } else {
        after.state == LaunchAtLoginState::Disabled
    };
    match result {
        Ok(()) => Ok(after),
        Err(_) if reached => Ok(after),
        Err(error) => Err(error),
    }
}

fn user_status() -> LaunchAtLoginStatus {
    #[cfg(target_os = "macos")]
    return macos::status();
    #[cfg(windows)]
    return windows::status();
    #[cfg(target_os = "linux")]
    return linux::status();
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    LaunchAtLoginStatus::unavailable(LaunchAtLoginProblem::UnsupportedPlatform)
}

fn set_user_enabled(enabled: bool) -> Result<LaunchAtLoginStatus, String> {
    #[cfg(target_os = "macos")]
    return macos::set_enabled(enabled);
    #[cfg(windows)]
    return windows::set_enabled(enabled);
    #[cfg(target_os = "linux")]
    return linux::set_enabled(enabled);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        let _ = enabled;
        Err("unsupported_platform".into())
    }
}

/// 向系统查询登录项的当前状态（两层）。只读，可以在打开设置页、窗口重新获得焦点时调用。
pub fn status(machine: &dyn MachineLayer) -> LaunchAtLoginStatus {
    let mut status = user_status();
    status.prelogin = prelogin_status(machine.status(), PreloginState::Off);
    status.prelogin.wayland_only = machine.wayland_only();
    status
}

/// Register/unregister after an explicit edit or confirmation, returning OS state.
///
/// 打开之后系统仍可能要求用户批准：这时返回 `Ok`，状态是 [`LaunchAtLoginState::RequiresApproval`]。
/// Failure returns a fixed problem code; native error details stay in local logs.
///
/// Both layers follow the one switch. Turning on registers the user entry first, then
/// claims the machine-level identity (which may ask for administrator approval). A
/// machine-level failure keeps the user entry and is reported in
/// [`LaunchAtLoginStatus::prelogin`]. Turning off releases the machine level first
/// (only if this user owns it), then removes the user entry.
pub fn set_enabled(enabled: bool, machine: &dyn MachineLayer) -> Result<LaunchAtLoginStatus, String> {
    apply_layers(enabled, user_status(), set_user_enabled, machine)
}

/// Only the user-level entry. The MSI Finish step uses this: the elevated installer
/// has already enabled the machine level, and Finish must never ask for a second approval.
pub fn set_user_enabled_only(enabled: bool) -> Result<LaunchAtLoginStatus, String> {
    apply_enabled(enabled, user_status(), set_user_enabled)
}

fn apply_layers(
    enabled: bool,
    current: LaunchAtLoginStatus,
    mutate: impl FnOnce(bool) -> Result<LaunchAtLoginStatus, String>,
    machine: &dyn MachineLayer,
) -> Result<LaunchAtLoginStatus, String> {
    let wayland_only = machine.wayland_only();
    if enabled {
        let mut status = apply_enabled(true, current, mutate)?;
        status.prelogin = match machine.status() {
            Ok(state @ (PreloginState::Enabled | PreloginState::Unsupported)) => prelogin_status(Ok(state), state),
            // A Wayland-only greeter cannot run the worker: skip the claim
            // prompt entirely and leave the machine layer untouched.
            Ok(state) if wayland_only => prelogin_status(Ok(state), state),
            Ok(state) => prelogin_status(machine.claim(), state),
            Err(problem) if wayland_only => prelogin_status(Err(problem), PreloginState::Off),
            Err(_) => prelogin_status(machine.claim(), PreloginState::Off),
        };
        status.prelogin.wayland_only = wayland_only;
        Ok(status)
    } else {
        let machine_after = match machine.status() {
            Ok(PreloginState::Enabled) => prelogin_status(machine.release(), PreloginState::Enabled),
            other => prelogin_status(other, PreloginState::Off),
        };
        let mut status = apply_enabled(false, current, mutate)?;
        status.prelogin = machine_after;
        status.prelogin.wayland_only = wayland_only;
        Ok(status)
    }
}

/// Confirming the shown value does not rewrite an existing MSI registration or
/// ask macOS to register an already approved/pending item again.
fn apply_enabled(
    enabled: bool,
    current: LaunchAtLoginStatus,
    mutate: impl FnOnce(bool) -> Result<LaunchAtLoginStatus, String>,
) -> Result<LaunchAtLoginStatus, String> {
    let matches = match current.state {
        LaunchAtLoginState::Enabled | LaunchAtLoginState::RequiresApproval => enabled,
        LaunchAtLoginState::Disabled => !enabled && current.problem.is_none(),
        LaunchAtLoginState::Unavailable => false,
    };
    if matches { Ok(current) } else { mutate(enabled) }
}

/// 打开系统里管理登录项的设置页（macOS「系统设置 → 通用 → 登录项」、Windows「设置 → 应用 → 启动」）。
pub fn open_system_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::open_system_settings();
    #[cfg(windows)]
    return windows::open_system_settings();
    #[cfg(target_os = "linux")]
    return linux::open_system_settings();
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    Err("unsupported_platform".into())
}

/// Windows 的登录项命令行里带的参数（见 [`handle_autostart_arg`]）。
pub const AUTOSTART_ARG: &str = "--autostart";

/// Windows entry-to-resident handoff only. macOS uses its current launch Apple
/// event; an inherited environment value cannot describe a later manual launch.
pub const LOGIN_LAUNCH_ENV: &str = "OINK_LAUNCHED_AT_LOGIN";

/// 本次是否由系统的登录项启动。**macOS 上必须在应用完成启动的回调里调用**（Tauri 的 `setup`），
/// 原因见 `macos::launched_as_login_item`。
pub fn launched_at_login() -> bool {
    #[cfg(target_os = "macos")]
    return macos::launched_as_login_item();
    #[cfg(not(target_os = "macos"))]
    std::env::var_os(LOGIN_LAUNCH_ENV).is_some_and(|v| v == "1")
}

/// Windows Run entries use a short-lived argument-bearing entry. The resident
/// tray is argument-free so installation role checks identify it unambiguously.
/// The login marker suppresses its normal window. A failed launch returns failure
/// before creating a tray or WebView; it never registers a login item implicitly.
pub fn handle_autostart_arg() -> Option<ExitCode> {
    if std::env::args().nth(1).as_deref() != Some(AUTOSTART_ARG) {
        return None;
    }
    let spawned = std::env::current_exe().and_then(|exe| login_command(&exe).spawn());
    match spawned {
        Ok(_) => Some(ExitCode::SUCCESS),
        Err(error) => {
            eprintln!("Oink login UI launch failed: {error}");
            Some(ExitCode::FAILURE)
        }
    }
}

fn login_command(exe: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    command.env(LOGIN_LAUNCH_ENV, "1");
    // Explorer starts login items in the system directory. Both resident roles
    // use the installed program directory instead, with no persistent arguments.
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    command
}

#[cfg(test)]
mod tests;
