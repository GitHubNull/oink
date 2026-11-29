import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "build-support"), str(ROOT / "build-support/update")]
"""Exercise the Linux .deb assembly without cargo, npm or real ELF payloads."""
import importlib.util
import json
import os
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location('linux_deb', ROOT / 'packaging/linux/deb.py')
D = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(D)
TREE = 'a' * 64


class Depends(unittest.TestCase):
    def test_dlopen_audit_is_always_present_and_unknown_sonames_fail(self):
        with patch.object(D, 'needed_sonames', return_value=['libwebkit2gtk-4.1.so.0', 'libc.so.6']):
            packages = D.depends_for(['binary'])
        self.assertIn('libwebkit2gtk-4.1-0', packages)
        self.assertIn('libxtst6', packages)
        self.assertIn('libxfixes3', packages)
        self.assertIn('libxss1', packages)
        self.assertNotIn(None, packages)
        with patch.object(D, 'needed_sonames', return_value=['libmystery.so.9']):
            with self.assertRaisesRegex(ValueError, 'libmystery.so.9'):
                D.depends_for(['binary'])


class BuildFloor(unittest.TestCase):
    def test_floor_refuses_shipped_or_lower_builds_unless_overridden(self):
        with tempfile.TemporaryDirectory() as temp:
            floor = Path(temp) / 'floor.json'
            floor.write_text(json.dumps({'exclusive_floor': 900003}))
            D.check_build(900004, floor, False)
            for build in (900003, 900001, 1):
                with self.subTest(build=build), self.assertRaisesRegex(ValueError, 'floor'):
                    D.check_build(build, floor, False)
            D.check_build(900003, floor, True)
            for build in (0, -5, 2**31):
                with self.subTest(build=build), self.assertRaisesRegex(ValueError, 'integer'):
                    D.check_build(build, floor, True)


class Rendering(unittest.TestCase):
    def test_control_carries_the_five_contract_fields(self):
        text = D.control_text('0.3.7', 900004, 'amd64', TREE, ['libxtst6', 'libx11-6'])
        for line in ('Package: oink', 'Version: 0.3.7', 'Architecture: amd64',
                     'X-Oink-Build: 900004', f'X-Oink-Source-Tree: {TREE}',
                     'Depends: libxtst6, libx11-6'):
            self.assertIn(line, text.splitlines())

    def test_receipt_matches_the_packaged_marker_shape(self):
        value = json.loads(D.receipt('0.3.7', 900004, 'amd64', TREE))
        self.assertEqual(value['schema'], 1)
        self.assertEqual(value['product'], 'Oink')
        self.assertEqual(value['build'], 900004)
        self.assertEqual(value['source_tree_sha256'], TREE)
        self.assertEqual(value['components'], ['oink', 'oink-backend', 'oink-agent'])


class Staging(unittest.TestCase):
    def fixture_binaries(self, root):
        binaries = root / 'bin'
        binaries.mkdir()
        for name in D.BINARIES:
            script = binaries / name
            script.write_text('#!/bin/sh\nexit 0\n')
        return binaries

    @unittest.skipIf(os.name == 'nt', 'POSIX mode and symlink semantics')
    def test_stage_lays_out_payload_and_normalizes_permissions(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tree = root / 'tree'
            D.stage(tree, self.fixture_binaries(root), '0.3.7', 900004, 'amd64', TREE)
            opt = tree / 'opt/oink'
            for name in D.BINARIES:
                self.assertEqual((opt / name).stat().st_mode & 0o777, 0o755)
            self.assertEqual((opt / 'installed.json').stat().st_mode & 0o777, 0o644)
            self.assertEqual((opt / 'installed.json').parent.stat().st_mode & 0o777, 0o755)
            self.assertEqual((tree / 'usr/bin/oink').readlink(), Path('/opt/oink/oink'))
            desktop = tree / 'usr/share/applications/oink.desktop'
            self.assertEqual(desktop.stat().st_mode & 0o777, 0o644)
            for size in ('32x32', '128x128', '256x256', '512x512'):
                icon = tree / f'usr/share/icons/hicolor/{size}/apps/oink.png'
                self.assertTrue(icon.is_file(), size)
                self.assertEqual(icon.stat().st_mode & 0o777, 0o644)

    def test_missing_binary_fails_before_staging(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaisesRegex(ValueError, 'missing release binary'):
                D.stage(Path(temp) / 'tree', Path(temp), '0.3.7', 900004, 'amd64', TREE)

    @unittest.skipUnless(shutil.which('dpkg-deb'), 'dpkg-deb unavailable')
    def test_build_produces_a_package_with_contract_fields(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            output = root / 'out/oink.deb'
            with patch.object(D, 'needed_sonames', return_value=['libc.so.6']):
                D.build_deb(self.fixture_binaries(root), output, '0.3.7', 900004, TREE,
                            floor_path=self.floor(root), smoke=False)
            fields = subprocess.check_output(['dpkg-deb', '--field', str(output)], text=True)
            self.assertIn('X-Oink-Build: 900004', fields)
            listing = subprocess.check_output(['dpkg-deb', '--contents', str(output)], text=True)
            self.assertIn('./opt/oink/installed.json', listing)
            self.assertIn('./usr/share/applications/oink.desktop', listing)
            owners = {line.split()[1] for line in listing.splitlines()}
            self.assertEqual(owners, {'root/root'})

    def floor(self, root):
        floor = root / 'floor.json'
        floor.write_text(json.dumps({'exclusive_floor': 900003}))
        return floor

    def test_build_refuses_a_source_tree_hash_that_is_not_hex(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaisesRegex(ValueError, 'hexadecimal'):
                D.build_deb(Path(temp), Path(temp) / 'x.deb', '0.3.7', 900004, 'XYZ')


if __name__ == '__main__':
    unittest.main()
