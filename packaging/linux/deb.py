#!/usr/bin/env python3
"""Assemble the local Linux .deb from built release binaries.

Layout and control contract mirror the hand-built 900003 package recorded in
doc/handover/2026-11-28-linux-x11-phase8-handoff.md §9: /opt/oink payload with
the packaged() marker, a /usr/bin symlink, desktop entry and hicolor icons.
Depends is derived from the direct NEEDED sonames plus an explicit dlopen
audit (x11-dl loads X extension libraries at runtime, invisible to ldd).
"""
import argparse
import json
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LINUX = Path(__file__).resolve().parent
BINARIES = ('oink', 'oink-backend', 'oink-agent')
MAINTAINER_SCRIPTS = ('postinst', 'prerm', 'postrm')
SYSTEMD_UNIT = 'oink-prelogin.service'
POLKIT_POLICY = 'com.hachiwii.oink.policy'
ICONS = ROOT / 'apps/oink/src-tauri/icons'
ICON_SIZES = {'32x32.png': '32x32', '128x128.png': '128x128',
              '128x128@2x.png': '256x256', 'icon.png': '512x512'}
# Runtime dlopen surface (x11-dl modules used by the product); ldd never sees
# these, so each maps to a mandatory Depends entry.
DLOPEN_SONAMES = ('libXtst.so.6', 'libXi.so.6', 'libXfixes.so.3', 'libXrandr.so.2',
                  'libXext.so.6', 'libXss.so.1', 'libX11.so.6')
SONAME_PACKAGES = {
    'libXtst.so.6': 'libxtst6', 'libXi.so.6': 'libxi6', 'libXfixes.so.3': 'libxfixes3',
    'libXrandr.so.2': 'libxrandr2', 'libXext.so.6': 'libxext6', 'libXss.so.1': 'libxss1',
    'libX11.so.6': 'libx11-6',
    'libwebkit2gtk-4.1.so.0': 'libwebkit2gtk-4.1-0',
    'libjavascriptcoregtk-4.1.so.0': 'libjavascriptcoregtk-4.1-0',
    'libsoup-3.0.so.0': 'libsoup-3.0-0',
    'libgtk-3.so.0': 'libgtk-3-0t64', 'libgdk-3.so.0': 'libgtk-3-0t64',
    'libcairo.so.2': 'libcairo2', 'libpango-1.0.so.0': 'libpango-1.0-0',
    'libpangocairo-1.0.so.0': 'libpangocairo-1.0-0',
    'libgdk_pixbuf-2.0.so.0': 'libgdk-pixbuf-2.0-0',
    'libglib-2.0.so.0': 'libglib2.0-0t64',
    'libgobject-2.0.so.0': 'libglib2.0-0t64', 'libgio-2.0.so.0': 'libglib2.0-0t64',
    'libdbus-1.so.3': 'libdbus-1-3', 'libssl.so.3': 'libssl3t64', 'libcrypto.so.3': 'libssl3t64',
    'libpulse.so.0': 'libpulse0', 'libsystemd.so.0': 'libsystemd0',
    'libc.so.6': None, 'libm.so.6': None, 'libdl.so.2': None, 'libpthread.so.0': None,
    'libgcc_s.so.1': None, 'ld-linux-x86-64.so.2': None,
}
DEB_ARCH = {'x86_64': 'amd64', 'aarch64': 'arm64'}
# oink-update pins protocol_baseline == 1 (crates/oink-update/src/local.rs).
PROTOCOL_BASELINE = 1


def needed_sonames(binary):
    output = subprocess.check_output(['objdump', '-p', str(binary)], text=True)
    return [line.split()[-1] for line in output.splitlines() if line.strip().startswith('NEEDED')]


def depends_for(binaries):
    """Direct NEEDED sonames plus the dlopen audit, mapped to package names."""
    sonames = set(DLOPEN_SONAMES)
    for binary in binaries:
        sonames.update(needed_sonames(binary))
    packages = set()
    for soname in sorted(sonames):
        if soname not in SONAME_PACKAGES:
            raise ValueError(f'unaudited runtime library {soname}; classify it in SONAME_PACKAGES')
        if SONAME_PACKAGES[soname]:
            packages.add(SONAME_PACKAGES[soname])
    return sorted(packages)


def check_build(build, floor_path, allow_nonmonotonic):
    if not 1 <= build < 2**31:
        raise ValueError('build must be an integer in 1..2147483647')
    floor = json.loads(Path(floor_path).read_text())['exclusive_floor']
    if build <= floor and not allow_nonmonotonic:
        raise ValueError(f'build {build} is not above the shipped floor {floor}; '
                         'pass --allow-nonmonotonic-build only for throwaway packages')


def receipt(version, build, architecture, source_tree_sha256):
    return json.dumps({
        'schema': 1, 'product': 'Oink', 'source_tree_sha256': source_tree_sha256,
        'version': version, 'build': build, 'architecture': architecture,
        'minimum_os': 'linux-x11', 'protocol_baseline': PROTOCOL_BASELINE,
        'components': list(BINARIES),
    }, indent=2) + '\n'


def stage(tree, binaries_dir, version, build, architecture, source_tree_sha256):
    opt = tree / 'opt/oink'
    opt.mkdir(parents=True)
    for name in BINARIES:
        source = Path(binaries_dir) / name
        if not source.is_file():
            raise ValueError(f'missing release binary {source}')
        shutil.copy2(source, opt / name)
    (opt / 'installed.json').write_text(receipt(version, build, architecture, source_tree_sha256))
    bin_dir = tree / 'usr/bin'
    bin_dir.mkdir(parents=True)
    (bin_dir / 'oink').symlink_to('/opt/oink/oink')
    applications = tree / 'usr/share/applications'
    applications.mkdir(parents=True)
    shutil.copy2(LINUX / 'oink.desktop', applications / 'oink.desktop')
    for icon, size in ICON_SIZES.items():
        target = tree / f'usr/share/icons/hicolor/{size}/apps'
        target.mkdir(parents=True)
        shutil.copy2(ICONS / icon, target / 'oink.png')
    unit_dir = tree / 'usr/lib/systemd/system'
    unit_dir.mkdir(parents=True)
    shutil.copy2(LINUX / SYSTEMD_UNIT, unit_dir / SYSTEMD_UNIT)
    policy_dir = tree / 'usr/share/polkit-1/actions'
    policy_dir.mkdir(parents=True)
    shutil.copy2(LINUX / POLKIT_POLICY, policy_dir / POLKIT_POLICY)
    debian = tree / 'DEBIAN'
    debian.mkdir(parents=True)
    for script in MAINTAINER_SCRIPTS:
        shutil.copy2(LINUX / script, debian / script)
    normalize_permissions(tree)


def normalize_permissions(tree):
    """dpkg-deb preserves the staging modes; force 755/644 like the installers.
    Maintainer scripts must be 0755 or dpkg refuses to run them."""
    for path in sorted(tree.rglob('*')):
        if path.is_symlink():
            continue
        executable = (path.is_dir()
                      or (path.parent == tree / 'opt/oink' and path.name in BINARIES)
                      or (path.parent == tree / 'DEBIAN' and path.name in MAINTAINER_SCRIPTS))
        path.chmod(0o755 if executable else 0o644)


def control_text(version, build, architecture, source_tree_sha256, depends):
    template = (LINUX / 'control.template').read_text()
    return template.format(version=version, architecture=architecture, depends=', '.join(depends),
                           build=build, source_tree_sha256=source_tree_sha256)


def verify(package, version, build, architecture, source_tree_sha256, smoke=True):
    """Re-read the built package: the five local_deb.rs contract fields, the
    payload, zero unresolved ldd entries and a runnable agent version string.
    Smoke runs the staged binaries and needs real ELF payloads."""
    fields = subprocess.check_output(['dpkg-deb', '--field', str(package)], text=True)
    def field(name):
        match = re.search(rf'^{re.escape(name)}: (.+)$', fields, re.M)
        return match.group(1).strip() if match else None
    assert field('Package') == 'oink', fields
    assert field('Version') == version, fields
    assert field('Architecture') == architecture, fields
    assert field('X-Oink-Build') == str(build), fields
    assert field('X-Oink-Source-Tree') == source_tree_sha256, fields
    with tempfile.TemporaryDirectory() as temp:
        subprocess.run(['dpkg-deb', '-x', str(package), temp], check=True)
        root = Path(temp)
        assert (root / 'opt/oink/installed.json').is_file()
        assert (root / 'usr/bin/oink').is_symlink()
        assert (root / 'usr/share/applications/oink.desktop').is_file()
        unit = root / f'usr/lib/systemd/system/{SYSTEMD_UNIT}'
        assert unit.is_file()
        assert (root / f'usr/share/polkit-1/actions/{POLKIT_POLICY}').is_file()
        analyzer = shutil.which('systemd-analyze')
        if analyzer:
            # verify checks ExecStart against the host filesystem, but the
            # packaged binary lives in this extracted payload. Point a copy of
            # the unit at the payload so the check does not depend on Oink
            # being installed on the build host.
            text = unit.read_text()
            for target in re.findall(r'^ExecStart=(/[^\s]+)', text, re.M):
                packaged = root / target.lstrip('/')
                if packaged.exists():
                    text = text.replace(f'ExecStart={target}', f'ExecStart={packaged}')
            checked_unit = root / 'verify' / SYSTEMD_UNIT
            checked_unit.parent.mkdir()
            checked_unit.write_text(text)
            checked = subprocess.run([analyzer, 'verify', str(checked_unit)],
                                     capture_output=True, text=True)
            if checked.returncode != 0:
                raise ValueError(f'systemd-analyze verify failed: {checked.stderr.strip()}')
        if not smoke:
            return
        for name in BINARIES:
            binary = root / 'opt/oink' / name
            listing = subprocess.run(['ldd', str(binary)], capture_output=True, text=True)
            missing = [line for line in (listing.stdout + listing.stderr).splitlines()
                       if 'not found' in line]
            if missing:
                raise ValueError(f'{name} has unresolved libraries: {missing}')
        version_out = subprocess.check_output([str(root / 'opt/oink/oink-agent'), '--version'], text=True)
        if version not in version_out:
            raise ValueError(f'staged agent reports {version_out!r}, expected {version}')


def build_deb(binaries_dir, output, version, build, source_tree_sha256,
              architecture='amd64', floor_path=LINUX / 'build-floor.json',
              allow_nonmonotonic=False, smoke=True):
    if not re.fullmatch(r'[0-9a-f]{64}', source_tree_sha256):
        raise ValueError('source-tree-sha256 must be 64 lowercase hexadecimal characters')
    check_build(build, floor_path, allow_nonmonotonic)
    depends = depends_for([Path(binaries_dir) / name for name in BINARIES])
    with tempfile.TemporaryDirectory() as temp:
        tree = Path(temp) / 'tree'
        stage(tree, binaries_dir, version, build, architecture, source_tree_sha256)
        debian = tree / 'DEBIAN'
        (debian / 'control').write_text(
            control_text(version, build, architecture, source_tree_sha256, depends))
        (debian / 'control').chmod(0o644)
        Path(output).parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(['dpkg-deb', '--root-owner-group', '--build', str(tree), str(output)],
                       check=True)
    verify(output, version, build, architecture, source_tree_sha256, smoke=smoke)
    return output


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binaries', required=True, type=Path, help='directory with the release binaries')
    p.add_argument('--output', required=True, type=Path)
    p.add_argument('--version', required=True)
    p.add_argument('--build', required=True, type=int)
    p.add_argument('--source-tree-sha256', required=True)
    p.add_argument('--architecture', default='amd64', choices=sorted(set(DEB_ARCH.values())))
    p.add_argument('--allow-nonmonotonic-build', action='store_true',
                   help='bypass the shipped-build floor (throwaway packages only)')
    a = p.parse_args()
    try:
        build_deb(a.binaries, a.output, a.version, a.build, a.source_tree_sha256,
                  a.architecture, allow_nonmonotonic=a.allow_nonmonotonic_build)
    except (ValueError, AssertionError) as error:
        p.error(str(error))
    print(a.output)


if __name__ == '__main__':
    main()
