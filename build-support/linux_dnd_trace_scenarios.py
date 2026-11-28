#!/usr/bin/env python3
"""Phase 7 C4 gate: the numeric oink_dnd_x11 session trace fires end to end
under a real GTK XDND source, in the order the user's browser-drag retest
will produce, and never carries payload bytes, atom names or type strings.

Run only inside build-support/linux-native-test.py so DISPLAY and every
selection belong to a disposable Xephyr session. Build the probe first:

  cargo build --locked -p oink-clipboard --example phase5_dnd_probe
"""
import argparse
import json
import os
import sys
import time
import traceback
from pathlib import Path

import linux_phase5_dnd_scenarios as phase5
from linux_dnd_protocol import Failure, check
from linux_dnd_scenarios import Group, clipboard, evidence

CATCHER_POINT = phase5.CATCHER_POINT
# kind values from crates/oink-clipboard/src/linux/dnd/trace.rs, in the order
# a catcher text drop emits them.
EXPECTED_ORDER = (15, 10, 14, 12, 13, 16)
LEAK_MARKERS = ('oink-phase5-dnd-text', 'UTF8_STRING', 'text/plain', 'text/uri-list',
                'text/html', 'image/png')


def traced_kinds(lines):
    found = []
    for line in lines:
        if 'oink_dnd_x11' not in line:
            continue
        for word in line.split():
            if word.startswith('kind='):
                found.append(int(word.split('=', 1)[1]))
    return found


def scenario_catcher_trace():
    os.environ['OINK_DND_TRACE_STDERR'] = '1'
    with Group(phase5.ROLES) as group:
        sentinel = group.add('sentinel', phase5.env())
        source = group.add('source', phase5.env())
        clipboard(sentinel, source)
        probe = phase5.Probe('probe', 'catcher', '--x', str(CATCHER_POINT[0]),
                             '--y', str(CATCHER_POINT[1]))
        del os.environ['OINK_DND_TRACE_STDERR']
        probe.event('ready')
        phase5.start_source_drag(source)
        phase5.enter_probe_catcher(source)
        detected = probe.event('detected')
        probe.send({'cmd': 'finish', 'accept': True})
        probe.event('finish-ack')
        ended = probe.event('source-ended')
        check(ended['operation'] == detected['operation'] and ended['accepted'], ended)
        phase5.cleanup_source(source)
        clipboard(sentinel, source)
        probe.send({'cmd': 'unprobe'})
        probe.send({'cmd': 'quit'})
        probe.finish()
        deadline = time.monotonic() + 2
        while time.monotonic() < deadline and 16 not in traced_kinds(probe.errors):
            time.sleep(.05)
        lines = list(probe.errors)
        evidence('probe-catcher-trace', source=source, sentinel=sentinel)
    seen = traced_kinds(lines)
    positions = [seen.index(kind) if kind in seen else -1 for kind in EXPECTED_ORDER]
    check(all(position >= 0 for position in positions) and positions == sorted(positions),
          f'oink_dnd_x11 kinds missing or out of order: {seen}')
    trace_lines = [line for line in lines if 'oink_dnd_x11' in line]
    for marker in LEAK_MARKERS:
        check(not any(marker in line for line in trace_lines),
              f'trace line leaked {marker!r}')
    print(json.dumps({'result': 'PASS', 'kind': 'trace_kinds', 'kinds': seen},
                     sort_keys=True), flush=True)


SCENARIOS = [
    ('catcher-trace', scenario_catcher_trace),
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
    for name, function in selected:
        started = time.monotonic()
        mark = len(phase5.CLIENTS)
        try:
            function()
        except (Failure, OSError, ValueError, KeyError) as error:
            failures += 1
            stderr = ' | '.join(client.stderr() for client in phase5.CLIENTS[mark:]
                                if client.stderr())
            detail = f'{error} | probe stderr: {stderr}' if stderr else str(error)
            detail += ' | ' + traceback.format_exc().replace('\n', ' <- ')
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
