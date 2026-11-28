#!/usr/bin/env python3
"""Phase 7 drag ghost gate: the product source shows a depth-32 override
window that follows the pointer without swallowing the target's XDND session.

Run only inside build-support/linux-native-test.py so DISPLAY and every
selection belong to a disposable Xephyr session. Build the probe first:

  cargo build --locked -p oink-clipboard --example phase7_dnd_ghost_probe

Assertions use window geometry, lengths and SHA-256 words only.
"""
import argparse
import hashlib
import json
import struct
import sys
import tempfile
import time
import zlib
from pathlib import Path

import linux_phase5_dnd_scenarios as phase5
from linux_dnd_protocol import ARM, FREE, STATUS, Failure, check
from linux_dnd_scenarios import Group, clipboard, evidence, exact, wait

TARGET_POINT = phase5.TARGET_POINT
TEXT = b"oink-phase7-ghost-text"
GHOST_SIZE = (24, 24)
GHOST_HOTSPOT = (4, 4)


def png_rgba(width, height, pixel):
    """Minimal RGBA8 PNG encoder; payload pixels are synthetic constants."""
    def chunk(kind, payload):
        raw = kind + payload
        return struct.pack('>I', len(payload)) + raw + struct.pack('>I', zlib.crc32(raw) & 0xFFFFFFFF)
    header = struct.pack('>IIBBBBB', width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress((b'\x00' + bytes(pixel) * width) * height)
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) + chunk(b'IDAT', idat)
            + chunk(b'IEND', b''))


def ghosts(probe):
    probe.send({'cmd': 'inspect'})
    return [window for window in probe.event('ghost')['windows']
            if window['depth'] == 32 and window['viewable'] and window['override']]


def wait_ghost(probe, predicate, seconds=5):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        for window in ghosts(probe):
            if predicate(window):
                return window
        time.sleep(.05)
    raise Failure('no ghost window satisfied the predicate')


def wait_no_ghost(probe, seconds=5):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if not ghosts(probe):
            return
        time.sleep(.05)
    raise Failure(f'ghost windows outlived the drag: {ghosts(probe)}')


def start_ghost_probe(group, image, extra=()):
    sentinel = group.add('sentinel', phase5.env())
    target = group.add('target', phase5.env())
    clipboard(sentinel, target)
    args = ('--x', str(TARGET_POINT[0]), '--y', str(TARGET_POINT[1]),
            '--image', str(image), '--w', str(GHOST_SIZE[0]), '--h', str(GHOST_SIZE[1]),
            '--hx', str(GHOST_HOTSPOT[0]), '--hy', str(GHOST_HOTSPOT[1]), *extra)
    probe = phase5.Probe('probe', *args)
    return sentinel, target, probe


def scenario_ghost_follow_drop(tmp):
    generation = 21
    image = tmp / 'ghost.png'
    image.write_bytes(png_rgba(8, 8, (200, 40, 40, 255)))
    smaller = tmp / 'smaller.png'
    smaller.write_bytes(png_rgba(4, 4, (40, 200, 40, 255)))
    with Group(phase5.ROLES) as group:
        sentinel, target, probe = start_ghost_probe(group, image, ('--gen', str(generation)))
        ack = probe.event('begin-ack')
        check(ack['selection_owner'] and ack['generation'] == generation, ack)
        target.command(ARM, ack['selection_owner'], generation=generation)
        ghost = wait_ghost(probe, lambda w: True)
        check((ghost['width'], ghost['height']) == GHOST_SIZE, ghost)
        check(ghost['x'] == TARGET_POINT[0] - GHOST_HOTSPOT[0]
              and ghost['y'] == TARGET_POINT[1] - GHOST_HOTSPOT[1],
              f"ghost must anchor at press minus hotspot: {ghost}")
        probe.send({'cmd': 'move', 'x': TARGET_POINT[0] + 1, 'y': TARGET_POINT[1] + 1})
        # The pointer sits inside the ghost rect; the target must still own
        # the session, which only holds when the hit test sees through it.
        report = wait(target, lambda r: r['visits'] == 1 and r['motions'] >= 1,
                      'armed target accepts the source under the ghost')
        check(report['visits'] == 1, report)
        wait_ghost(probe, lambda w: w['x'] == TARGET_POINT[0] + 1 - GHOST_HOTSPOT[0]
                   and w['y'] == TARGET_POINT[1] + 1 - GHOST_HOTSPOT[1])
        probe.send({'cmd': 'image', 'path': str(smaller), 'w': '16', 'h': '16', 'hx': '2', 'hy': '2'})
        probe.event('image-ack')
        wait_ghost(probe, lambda w: (w['width'], w['height']) == (16, 16)
                   and w['x'] == TARGET_POINT[0] + 1 - 2 and w['y'] == TARGET_POINT[1] + 1 - 2)
        probe.send({'cmd': 'release'})
        ended = probe.event('ended')
        check(ended['dropped'], ended)
        report = wait(target, lambda r: r['received'] == 1, 'target read the XdndSelection')
        exact(report, drop=1, stale=0)
        check(report['length'] == len(TEXT), f"target length {report['length']}")
        check([report[f'digest{i}'] for i in range(8)]
              == phase5.digest_words(hashlib.sha256(TEXT).hexdigest()),
              f'target payload digest mismatch: {report}')
        wait_no_ghost(probe)
        target.command(FREE)
        clipboard(sentinel, target)
        probe.send({'cmd': 'quit'})
        probe.finish()
        evidence('probe-ghost-follow-drop', target=target, sentinel=sentinel)


def scenario_ghost_cancel(tmp):
    generation = 23
    image = tmp / 'ghost.png'
    image.write_bytes(png_rgba(8, 8, (40, 40, 200, 255)))
    with Group(phase5.ROLES) as group:
        sentinel, target, probe = start_ghost_probe(group, image, ('--gen', str(generation)))
        ack = probe.event('begin-ack')
        target.command(ARM, ack['selection_owner'], generation=generation)
        probe.send({'cmd': 'move', 'x': TARGET_POINT[0] + 1, 'y': TARGET_POINT[1]})
        wait(target, lambda r: r['visits'] == 1, 'armed target accepts the source under the ghost')
        wait_ghost(probe, lambda w: True)
        probe.send({'cmd': 'cancel'})
        cancel = probe.event('cancel-ack')
        check(cancel['ok'], cancel)
        ended = probe.event('ended')
        check(not ended['dropped'], ended)
        wait_no_ghost(probe)
        target.command(FREE)
        report = target.command(STATUS)
        exact(report, drop=0, received=0, stale=0)
        clipboard(sentinel, target)
        probe.send({'cmd': 'quit'})
        probe.finish()
        evidence('probe-ghost-cancel', target=target, sentinel=sentinel)


def scenario_ghost_invalid_image(tmp):
    generation = 25
    image = tmp / 'broken.png'
    image.write_bytes(b'this is not a png payload')
    with Group(phase5.ROLES) as group:
        sentinel, target, probe = start_ghost_probe(group, image, ('--gen', str(generation)))
        ack = probe.event('begin-ack')
        target.command(ARM, ack['selection_owner'], generation=generation)
        probe.send({'cmd': 'move', 'x': TARGET_POINT[0] + 1, 'y': TARGET_POINT[1]})
        wait(target, lambda r: r['visits'] == 1 and r['motions'] >= 1,
             'a rejected image must not break the drag')
        check(not ghosts(probe), 'a rejected image must not map a ghost window')
        probe.send({'cmd': 'release'})
        ended = probe.event('ended')
        check(ended['dropped'], ended)
        wait(target, lambda r: r['received'] == 1, 'target read the XdndSelection')
        target.command(FREE)
        clipboard(sentinel, target)
        probe.send({'cmd': 'quit'})
        probe.finish()
        evidence('probe-ghost-invalid-image', target=target, sentinel=sentinel)


SCENARIOS = [
    ('ghost-follow-drop', scenario_ghost_follow_drop),
    ('ghost-cancel', scenario_ghost_cancel),
    ('ghost-invalid-image', scenario_ghost_invalid_image),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--roles', required=True)
    parser.add_argument('--only', action='append', default=None)
    args = parser.parse_args()
    probe = Path(args.probe)
    roles = Path(args.roles)
    check(probe.is_absolute() and probe.is_file(), f'--probe must be an absolute binary: {probe}')
    check(roles.is_absolute() and roles.is_file(), f'--roles must be an absolute binary: {roles}')
    phase5.PROBE = str(probe)
    phase5.ROLES = str(roles)
    selected = [item for item in SCENARIOS if not args.only or item[0] in args.only]
    check(selected, f'no scenario matched {args.only}')
    failures = 0
    with tempfile.TemporaryDirectory(prefix='oink-ghost-') as scratch:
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
    sys.exit(main())
