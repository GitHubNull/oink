#!/usr/bin/env python3
"""Hosted-drag file drop into a real Nemo folder window.

The product drag backend (phase7_dnd_ghost_probe) runs as the X11 source of a
uri-list drag whose synthetic press starts inside the Nemo list area, over
rows. Nemo must copy the offered file into the displayed folder and the ghost
must not outlive the session. Run only inside build-support/linux-native-test.py
so DISPLAY and every selection belong to a disposable Xephyr session.
"""
import argparse
import hashlib
import json
import os
import tempfile
import time
from pathlib import Path

import linux_app_harness as harness
import linux_phase5_dnd_scenarios as phase5
from linux_app_x11 import X11
from linux_dnd_ghost_scenarios import png_rgba, wait_ghost, wait_no_ghost
from linux_dnd_protocol import Failure, check

FIXTURES = 25
GHOST_SIZE = (24, 24)
GHOST_HOTSPOT = (4, 4)


def press_point(window):
    """A point inside the list rows, below the headerbar/toolbar band."""
    return window['x'] + window['width'] // 2, window['y'] + 90


def wait_file(path, seconds=10):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if path.is_file():
            return
        time.sleep(.1)
    raise Failure(f'nemo never copied the payload into {path.parent.name}/')


def scenario_file_into_folder(tmp):
    env = dict(os.environ)
    x11 = X11(env)
    probe = app = None
    try:
        root = Path(env['OINK_NATIVE_TEST_ROOT'])
        tree_dir = root / 'hosted-tree'
        tree_dir.mkdir(mode=0o700)
        for index in range(FIXTURES):
            (tree_dir / f'fixture-{index:02d}.txt').write_text(f'oink host fixture {index}\n')
        payload = root / 'hosted-payload.txt'
        payload.write_text('oink phase7 hosted file drop\n')
        digest = hashlib.sha256(payload.read_bytes()).hexdigest()
        app = harness.launch('nemo', str(tree_dir), env)
        window = x11.wait_window('Nemo')[0]
        px, py = press_point(window)
        image = tmp / 'ghost.png'
        image.write_bytes(png_rgba(8, 8, (30, 180, 90, 220)))
        probe = phase5.Probe(
            'probe', '--x', str(px), '--y', str(py), '--image', str(image),
            '--w', str(GHOST_SIZE[0]), '--h', str(GHOST_SIZE[1]),
            '--hx', str(GHOST_HOTSPOT[0]), '--hy', str(GHOST_HOTSPOT[1]),
            '--file', str(payload))
        ack = probe.event('begin-ack')
        check(ack['selection_owner'], ack)
        wait_ghost(probe, lambda w: w['x'] == px - GHOST_HOTSPOT[0]
                   and w['y'] == py - GHOST_HOTSPOT[1])
        # The press starts over Nemo rows: without the source-side pointer
        # grab, Nemo's own drag gesture takes the selection right here.
        for step in range(6):
            probe.send({'cmd': 'move', 'x': px + (20 if step % 2 else -20), 'y': py})
            time.sleep(.15)
        probe.send({'cmd': 'move', 'x': px, 'y': py})
        time.sleep(.25)
        probe.send({'cmd': 'release'})
        ended = probe.event('ended')
        check(ended['dropped'], ended)
        arrived = tree_dir / payload.name
        wait_file(arrived)
        check(hashlib.sha256(arrived.read_bytes()).hexdigest() == digest,
              'copied payload digest mismatch')
        wait_no_ghost(probe)
        probe.send({'cmd': 'quit'})
        probe.finish()
        print(json.dumps({'scenario': 'hosted-file-folder-drop', 'result': 'PASS',
                          'rows': FIXTURES + 1, 'bytes': payload.stat().st_size,
                          'ghost': list(GHOST_SIZE)}, sort_keys=True), flush=True)
    finally:
        if probe:
            probe.stop()
        if app:
            app.close()
        x11.close()


SCENARIOS = [
    ('hosted-file-folder-drop', scenario_file_into_folder),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--only', action='append', default=None)
    args = parser.parse_args()
    probe = Path(args.probe)
    check(probe.is_absolute() and probe.is_file(), f'--probe must be an absolute binary: {probe}')
    phase5.PROBE = str(probe)
    selected = [item for item in SCENARIOS if not args.only or item[0] in args.only]
    check(selected, f'no scenario matched {args.only}')
    failures = 0
    with tempfile.TemporaryDirectory(prefix='oink-hosted-') as scratch:
        tmp = Path(scratch)
        for name, function in selected:
            started = time.monotonic()
            mark = len(phase5.CLIENTS)
            try:
                function(tmp)
            except (Failure, OSError, ValueError, KeyError) as error:
                failures += 1
                stderr = ' | '.join(client.stderr() for client in phase5.CLIENTS[mark:]
                                    if client.stderr())
                detail = f'{error} | probe stderr: {stderr}' if stderr else str(error)
                print(json.dumps({'result': 'FAIL', 'scenario': name, 'detail': detail},
                                 sort_keys=True), flush=True)
            else:
                print(json.dumps({'result': 'PASS', 'scenario': name,
                                  'seconds': round(time.monotonic() - started, 3)},
                                 sort_keys=True), flush=True)
            finally:
                for client in phase5.CLIENTS[mark:]:
                    client.stop()
                del phase5.CLIENTS[mark:]
    print(json.dumps({'result': 'FAIL' if failures else 'PASS', 'scenarios': len(selected),
                      'failures': failures}, sort_keys=True), flush=True)
    return 1 if failures else 0


if __name__ == '__main__':
    raise SystemExit(main())