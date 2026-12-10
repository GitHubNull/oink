//! `--prelogin` worker entry shared by Windows and Linux.
//!
//! Before any storage access, each platform verifies its supervisor/service
//! launch token and fixes machine-level storage roots. The worker then recreates
//! a fresh working copy of the owner's snapshot and runs a `Profile::Prelogin`
//! Node (no IPC, tray, UI, clipboard or audio companions).

#[cfg(windows)]
use super::*;

#[cfg(windows)]
pub(super) fn run_platform() -> u8 {
    match run_checked() {
        Ok(()) => 0,
        Err(error) => {
            tracing::error!("pre-login backend failed: {error:#}");
            eprintln!("Oink pre-login backend: {error:#}");
            1
        }
    }
}

#[cfg(windows)]
fn run_checked() -> anyhow::Result<()> {
    use anyhow::Context as _;
    let entry = oink_winsvc::prelogin::verify_entry().context("pre-login entry check")?;
    let roots = oink_winsvc::prelogin::roots()?;
    fix_roots(roots.data, roots.cache, roots.logs)?;
    oink_winsvc::prelogin::prepare_work().context("prepare pre-login working copy")?;
    crate::logs::init_prelogin();
    tracing::info!(session = entry.session, "pre-login backend starting");
    oink_winsvc::client::use_prelogin_route();
    let options = platform_options()?;
    let host = start_host(options)?;
    let node = host.node().clone();
    let waiter = std::thread::Builder::new()
        .name("oink-prelogin-stop".into())
        .spawn(move || {
            entry.wait_stop();
            node.request_stop();
        })?;
    host.block_on(host.node().wait_for_stop());
    tracing::info!("pre-login backend stopping");
    host.shutdown_and_wait();
    drop(waiter);
    if let Some(reason) = oink_winsvc::client::prelogin_shutdown_failure() {
        tracing::warn!(?reason, "pre-login final release unconfirmed; shutdown complete");
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn run_platform() -> u8 {
    match run_checked() {
        Ok(()) => 0,
        Err(error) => {
            tracing::error!("pre-login backend failed: {error:#}");
            eprintln!("Oink pre-login backend: {error:#}");
            1
        }
    }
}

#[cfg(target_os = "linux")]
fn run_checked() -> anyhow::Result<()> {
    use anyhow::Context as _;
    let layout = oink_linsvc::Layout::system();
    let entry = oink_linsvc::verify_entry(&layout).context("pre-login entry check")?;
    let roots = oink_linsvc::roots(&layout);
    fix_roots(roots.data, roots.cache, roots.logs)?;
    oink_linsvc::prepare_work(&layout).context("prepare pre-login working copy")?;
    crate::logs::init_prelogin();
    tracing::info!(
        display = %entry.display,
        owner_uid = entry.owner_uid,
        "pre-login backend starting"
    );
    let options = platform_options()?;
    let host = start_host(options)?;
    tracing::info!(
        name = %host.node().device_name(host.node().id()),
        port = host.node().links().map(|l| l.local_addr().port()).unwrap_or(0),
        "pre-login backend running"
    );
    // SIGTERM/SIGINT/SIGHUP are consumed by AgentHost's Termination listener.
    host.block_on(host.node().wait_for_stop());
    tracing::info!("pre-login backend stopping");
    host.shutdown_and_wait();
    Ok(())
}

#[cfg(any(windows, target_os = "linux"))]
fn fix_roots(data: std::path::PathBuf, cache: std::path::PathBuf, logs: std::path::PathBuf) -> anyhow::Result<()> {
    oink_foundation::paths::StoragePaths::set_process_roots(oink_foundation::paths::StoragePaths { data, cache, logs })
        .map_err(|e| anyhow::anyhow!(e))
}

#[cfg(windows)]
fn input_backend() -> Result<Box<dyn oink_input::InputBackend>, oink_input::InputError> {
    oink_input::prelogin_backend()
}

#[cfg(target_os = "linux")]
fn input_backend() -> Result<Box<dyn oink_input::InputBackend>, oink_input::InputError> {
    oink_input::platform_backend()
}

#[cfg(any(windows, target_os = "linux"))]
fn platform_options() -> anyhow::Result<crate::node::NodeOptions> {
    let input = input_backend().map_err(|e| anyhow::anyhow!("input backend: {e}"))?;
    let display = oink_display::platform_backend().map_err(|e| anyhow::anyhow!("display backend: {e}"))?;
    let displays = display.displays().map_err(|e| anyhow::anyhow!("displays: {e}"))?;
    Ok(crate::node::NodeOptions {
        net: oink_network::NetworkConfig::default(),
        input: std::sync::Arc::from(input),
        displays,
        display_backend: Some(std::sync::Arc::from(display)),
        clipboard: None,
        // Linux uses XkbSetDetectableAutoRepeat and switches modes outside the callback.
        mode_switch_in_callback: !cfg!(target_os = "linux"),
        capture_reports_key_repeat: true,
        cursor_trail: false,
    })
}

#[cfg(any(windows, target_os = "linux"))]
fn start_host(options: crate::node::NodeOptions) -> anyhow::Result<crate::host::AgentHost> {
    let lock = crate::instance::acquire(&options.net.data_dir)?;
    crate::host::AgentHost::start_prelogin(options, lock)
}
