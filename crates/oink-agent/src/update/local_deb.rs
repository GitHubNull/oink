//! Local .deb packages on dpkg-based Linux. Metadata is read through the
//! system `dpkg-deb` tool (read-only, no elevation); installation is handed to
//! the desktop's package installer via `xdg-open` after the update gate is
//! prepared. Oink never runs a package manager with elevated privileges, and
//! the staging copy is an ordinary private file so no file-provider callback
//! crosses into the installer.
use super::*;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const DPKG_DEB: [&str; 2] = ["/usr/bin/dpkg-deb", "/bin/dpkg-deb"];
/// A control section beyond this is not a package; the cap also bounds what a
/// hostile archive can make the tool print.
const MAX_CONTROL: u64 = 64 * 1024;
const TOOL_BUDGET: Duration = Duration::from_secs(10);

/// The dpkg architecture of this build, for `Package::validate`.
pub(super) fn deb_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    }
}

fn dpkg_deb() -> Option<&'static str> {
    DPKG_DEB.into_iter().find(|tool| Path::new(tool).is_file())
}

/// One `Key: value` line of deb822 control output; the first occurrence wins.
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        (name.trim() == key).then(|| value.trim())
    })
}

/// Map the control section to the shared package contract. The source tree
/// identity is packaging metadata (`X-Oink-Source-Tree`), like the signed
/// manifest inside a macOS image: without it the post-install outcome check
/// could never match, so a package lacking it is corrupt, not merely old.
fn parse_control(text: &str, length: u64, sha256: String) -> Result<oink_update::local::Package, Error> {
    if field(text, "Package") != Some("oink") {
        return Err(Error::WrongProduct);
    }
    let architecture = field(text, "Architecture").ok_or(Error::CorruptPackage)?;
    let version = field(text, "Version").ok_or(Error::CorruptPackage)?;
    let build: u64 = field(text, "X-Oink-Build")
        .ok_or(Error::CorruptPackage)?
        .parse()
        .map_err(|_| Error::CorruptPackage)?;
    let source_tree_sha256 = field(text, "X-Oink-Source-Tree").ok_or(Error::CorruptPackage)?;
    Ok(oink_update::local::Package {
        product: oink_update::PRODUCT.into(),
        version: version.to_owned(),
        build,
        architecture: architecture.to_owned(),
        source_tree_sha256: source_tree_sha256.to_owned(),
        minimum_windows_build: 0,
        length,
        sha256,
        notes: None,
    })
}

/// `dpkg-deb --field` with a bounded wait and a bounded read. A missing tool
/// is an unsupported system (non-dpkg distribution), never a damaged package.
fn control_text(tool: &str, package: &Path, budget: Duration) -> Result<String, Error> {
    let mut child = Command::new(tool)
        .arg("--field")
        .arg(package)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Error::OsUnsupported)?;
    let mut stdout = child.stdout.take().ok_or(Error::Storage)?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        (&mut stdout)
            .take(MAX_CONTROL + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let deadline = Instant::now() + budget;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                // Detached, not joined: a grandchild inheriting the pipe would
                // keep the reader blocked long past the budget.
                drop(reader);
                return Err(Error::CorruptPackage);
            }
        }
    };
    let bytes = reader.join().map_err(|_| Error::Storage)?.map_err(|_| Error::Storage)?;
    if !status.success() || bytes.len() as u64 > MAX_CONTROL {
        return Err(Error::CorruptPackage);
    }
    String::from_utf8(bytes).map_err(|_| Error::CorruptPackage)
}

fn file_sha256(path: &Path) -> Result<String, Error> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|_| Error::Storage)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|_| Error::Storage)?;
    Ok(oink_update::feed::hex(&hasher.finalize()))
}

pub(super) fn stage(path: &Path) -> Result<local::Staged, Error> {
    let tool = dpkg_deb().ok_or(Error::OsUnsupported)?;
    let directory = tempfile::Builder::new()
        .prefix("oink-local-")
        .tempdir()
        .map_err(|_| Error::Storage)?;
    let copy = directory.path().join("package.deb");
    local::copy_input(path, &copy)?;
    let length = std::fs::metadata(&copy).map_err(|_| Error::Storage)?.len();
    let text = control_text(tool, &copy, TOOL_BUDGET)?;
    let package = parse_control(&text, length, file_sha256(&copy)?)?;
    tracing::info!(step = "stage_finished", build = package.build, "local upgrade");
    Ok(local::Staged {
        package,
        path: copy,
        _directory: directory,
    })
}

/// Hand the staged package to the desktop's installer and quit. Any handoff
/// failure returns before the token is consumed, so dropping it restores the
/// running app instead of quitting into nothing.
pub(super) fn install(node: &Node, staged: local::Staged) -> Result<(), Error> {
    let token = node.prepare_for_update().map_err(|_| Error::Busy)?;
    open_installer(&staged.path)?;
    token.shutdown_with_ui(true).map_err(|_| Error::Busy)
}

fn open_installer(path: &Path) -> Result<(), Error> {
    open_installer_with(path, TOOL_BUDGET, |path| {
        Command::new("xdg-open")
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    })
}

fn open_installer_with(
    path: &Path,
    budget: Duration,
    spawn: impl FnOnce(&Path) -> std::io::Result<Child>,
) -> Result<(), Error> {
    let mut child = spawn(path).map_err(|error| {
        tracing::warn!(%error, "system installer handoff failed");
        Error::Busy
    })?;
    // Desktops normally return as soon as the package installer takes over; a
    // quick nonzero exit means no handler accepted the package. A slow handler
    // counts as accepted: its UI is up and this process is about to exit,
    // orphaning the launcher harmlessly.
    let deadline = Instant::now() + budget;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(Error::Busy),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) | Err(_) => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const CONTROL: &str = "Package: oink\nVersion: 0.3.8\nArchitecture: amd64\nMaintainer: Oink <team@example.com>\nX-Oink-Build: 57\nX-Oink-Source-Tree: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nDescription: keyboard and mouse sharing\n";

    #[test]
    fn control_fields_map_to_the_shared_package_contract() {
        let package = parse_control(CONTROL, 4096, "b".repeat(64)).unwrap();
        assert_eq!(package.product, oink_update::PRODUCT);
        assert_eq!(package.version, "0.3.8");
        assert_eq!(package.build, 57);
        assert_eq!(package.architecture, "amd64");
        assert_eq!(package.source_tree_sha256, "a".repeat(64));
        assert_eq!(package.length, 4096);
        assert!(package.validate("0.3.7", 56, "amd64").is_ok());
        assert!(matches!(
            package.validate("0.3.7", 56, "arm64"),
            Err(Error::WrongArchitecture)
        ));
        assert!(matches!(package.validate("0.3.9", 56, "amd64"), Err(Error::Downgrade)));
    }

    #[test]
    fn missing_or_foreign_control_fields_are_rejected_precisely() {
        let with = |text: &str| parse_control(text, 1, "b".repeat(64));
        assert!(matches!(
            with(&CONTROL.replace("Package: oink", "Package: other")),
            Err(Error::WrongProduct)
        ));
        for missing in [
            "Architecture: amd64\n",
            "Version: 0.3.8\n",
            "X-Oink-Build: 57\n",
            "X-Oink-Source-Tree: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n",
        ] {
            assert!(
                matches!(with(&CONTROL.replace(missing, "")), Err(Error::CorruptPackage)),
                "{missing:?}"
            );
        }
        assert!(matches!(
            with(&CONTROL.replace("X-Oink-Build: 57", "X-Oink-Build: soon")),
            Err(Error::CorruptPackage)
        ));
    }

    #[test]
    fn field_reads_first_occurrence_and_tolerates_values_with_colons() {
        assert_eq!(
            field("Maintainer: A <a:b@c>\nMaintainer: B\n", "Maintainer"),
            Some("A <a:b@c>")
        );
        assert_eq!(field("Package: oink\n", "ackage"), None);
        assert_eq!(field("no colon here\n", "no colon here"), None);
    }

    #[test]
    fn deb_arch_matches_the_dpkg_names() {
        let expected = match std::env::consts::ARCH {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            other => other,
        };
        assert_eq!(deb_arch(), expected);
    }

    fn script(dir: &Path, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = dir.join(format!(
            "tool-{}.sh",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(file, "#!/bin/sh\n{body}").unwrap();
        drop(file);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    // A concurrent Command::spawn in another test thread can briefly inherit
    // this script's write fd across fork/clone, so execve reports ETXTBSY.
    fn spawn_script(tool: &Path, arg: &Path) -> std::io::Result<Child> {
        for _ in 0..50 {
            match Command::new(tool).arg(arg).spawn() {
                Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                result => return result,
            }
        }
        Command::new(tool).arg(arg).spawn()
    }

    fn control_text_of_script(tool: &str, package: &Path, budget: Duration) -> Result<String, Error> {
        for _ in 0..50 {
            let result = control_text(tool, package, budget);
            if !matches!(result, Err(Error::OsUnsupported)) || !Path::new(tool).exists() {
                return result;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        control_text(tool, package, budget)
    }

    #[test]
    fn control_text_bounds_time_output_and_exit_status() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("package.deb");
        std::fs::write(&package, b"not really a deb").unwrap();
        let tool = script(dir.path(), "cat >/dev/null; printf 'Package: oink\\nVersion: 0.3.8\\n'");
        let text = control_text_of_script(tool.to_str().unwrap(), &package, Duration::from_secs(10)).unwrap();
        assert!(text.starts_with("Package: oink"));
        let failing = script(dir.path(), "exit 2");
        assert!(matches!(
            control_text_of_script(failing.to_str().unwrap(), &package, Duration::from_secs(10)),
            Err(Error::CorruptPackage)
        ));
        let huge = script(dir.path(), "head -c 70000 /dev/zero | tr '\\0' 'x'");
        assert!(matches!(
            control_text_of_script(huge.to_str().unwrap(), &package, Duration::from_secs(10)),
            Err(Error::CorruptPackage)
        ));
        let slow = script(dir.path(), "sleep 5");
        let start = Instant::now();
        assert!(matches!(
            control_text_of_script(slow.to_str().unwrap(), &package, Duration::from_millis(100)),
            Err(Error::CorruptPackage)
        ));
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(matches!(
            control_text("/nonexistent/dpkg-deb", &package, Duration::from_secs(1)),
            Err(Error::OsUnsupported)
        ));
    }

    #[test]
    fn installer_handoff_accepts_slow_and_rejects_failed_openers() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("package.deb");
        std::fs::write(&package, b"deb").unwrap();
        let quick = script(dir.path(), "exit 0");
        assert!(open_installer_with(&package, Duration::from_secs(10), |path| spawn_script(&quick, path)).is_ok());
        let refusing = script(dir.path(), "exit 3");
        assert!(matches!(
            open_installer_with(&package, Duration::from_secs(10), |path| spawn_script(&refusing, path)),
            Err(Error::Busy)
        ));
        // A slow opener counts as accepted instead of blocking the shutdown.
        let slow = script(dir.path(), "sleep 5");
        let start = Instant::now();
        assert!(open_installer_with(&package, Duration::from_millis(100), |path| spawn_script(&slow, path)).is_ok());
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(matches!(
            open_installer_with(&package, Duration::from_secs(1), |_| {
                Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no xdg-open"))
            }),
            Err(Error::Busy)
        ));
    }

    fn live_control(package: &str, build: Option<u32>) -> String {
        let mut text = format!(
            "Package: {package}\nVersion: 0.3.8\nArchitecture: {}\nMaintainer: Oink <team@example.com>\nDescription: live dpkg-deb staging check\nX-Oink-Source-Tree: {}\n",
            deb_arch(),
            "a".repeat(64)
        );
        if let Some(build) = build {
            text.push_str(&format!("X-Oink-Build: {build}\n"));
        }
        text
    }

    fn build_deb(dir: &Path, name: &str, control: &str, tool: &str) -> std::path::PathBuf {
        let root = dir.join(name);
        std::fs::create_dir_all(root.join("DEBIAN")).unwrap();
        std::fs::create_dir_all(root.join("usr/share/oink-live")).unwrap();
        std::fs::write(root.join("usr/share/oink-live/placeholder"), b"live").unwrap();
        std::fs::write(root.join("DEBIAN/control"), control).unwrap();
        let out = dir.join(format!("{name}.deb"));
        let status = Command::new(tool)
            .arg("--build")
            .arg("--root-owner-group")
            .arg(&root)
            .arg(&out)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "dpkg-deb --build {name} failed");
        out
    }

    /// The unit matrix above fakes the tool; this drives the real `dpkg-deb`
    /// subprocess against real archives so a format drift in either direction
    /// fails here instead of in front of a user with a downloaded package.
    #[test]
    fn stage_reads_a_real_dpkg_deb_package_and_rejects_bad_controls() {
        let Some(tool) = dpkg_deb() else {
            eprintln!("dpkg-deb unavailable; skipping live staging check");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let good = build_deb(dir.path(), "good", &live_control("oink", Some(57)), tool);
        let staged = stage(&good).unwrap();
        assert_eq!(staged.package.product, oink_update::PRODUCT);
        assert_eq!(staged.package.version, "0.3.8");
        assert_eq!(staged.package.build, 57);
        assert_eq!(staged.package.architecture, deb_arch());
        assert_eq!(staged.package.source_tree_sha256, "a".repeat(64));
        assert!(staged.package.length > 0);
        assert_eq!(staged.package.sha256.len(), 64);
        let wrong = build_deb(dir.path(), "wrong", &live_control("other", Some(57)), tool);
        assert!(matches!(stage(&wrong), Err(Error::WrongProduct)));
        let unbuilt = build_deb(dir.path(), "unbuilt", &live_control("oink", None), tool);
        assert!(matches!(stage(&unbuilt), Err(Error::CorruptPackage)));
    }
}
