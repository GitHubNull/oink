#!/usr/bin/env python3
"""T1 gate: the product XDND catcher strip must be click-transparent at rest
and remain visible to Chromium's WindowCache walk while a drag is in flight.

Runs only inside build-support/linux-native-test.py (private Xephyr session).
Build the probe first: cargo build --locked -p oink-clipboard --example phase5_dnd_probe

Design evidence: doc/linux-x11/2026-11-29-window-cache-input-region.md —
Chromium GetWindowAtPointImpl requires the point inside BOTH shape regions
(bounding AND input), so the catcher toggles its input region: empty at rest
(press AND release pass through), full while a button is held and the pointer
has strayed >=4px into the strip. This gate verifies both halves live.
"""
import argparse
import json
import subprocess
import sys
import time

from linux_app_x11 import X11
from linux_dnd_protocol import Failure, check
from linux_dnd_windowcache import SHAPE_INPUT, WindowCache

PROBE_POINT = (100, 400)   # parks the catcher as the left-edge 8px strip
STRIP_POINT = (4, 350)     # inside the strip and inside the sink window below
PRESS_START = (100, 300)   # press origin outside the strip
CLICK_MASK = (1 << 2) | (1 << 3)  # ButtonPressMask | ButtonReleaseMask


class Probe:
    def __init__(self, binary, *args):
        self.process = subprocess.Popen([binary, *args], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                        text=True, bufsize=1, start_new_session=True)

    def event(self, name, timeout=15):
        import select
        err = b''
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            ready = select.select([self.process.stdout], [], [], 1)[0]
            if not ready:
                continue
            line = self.process.stdout.readline()
            check(line, f'probe exited without events: {err!r}')
            value = json.loads(line)
            if value.get('event') == name:
                return value
            check(value.get('event') != 'error', f'probe error: {value}')
        raise Failure(f'timeout waiting for probe event {name}')

    def send(self, command):
        self.process.stdin.write(json.dumps(command) + '\n')
        self.process.stdin.flush()

    def stop(self):
        if self.process.poll() is None:
            try:
                self.send({'cmd': 'quit'})
                self.process.wait(timeout=3)
            except (OSError, subprocess.SubprocessError, BrokenPipeError):
                self.process.kill()
                self.process.wait(timeout=3)


def wait_catcher(cache, timeout=10):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            return cache.find_catcher()
        except Failure:
            time.sleep(0.1)
    raise Failure('product catcher window never appeared')


def assert_strip_geometry(cache, catcher):
    attrs = cache.attributes(catcher)
    check(attrs is not None, 'catcher attributes')
    check((attrs.x, attrs.y, attrs.width, attrs.height) == (0, 0, 8, 800),
          f'catcher geometry: {attrs.x},{attrs.y} {attrs.width}x{attrs.height}')
    check(cache.read_cardinal(catcher, cache.xdnd_aware) == 5, 'catcher must advertise XdndAware 5')


def click_through(x11, cache, sink):
    """XTEST click on the strip; both press and release must reach the sink."""
    x11.motion(*STRIP_POINT)
    x11.button(True)
    time.sleep(0.1)
    x11.button(False)
    time.sleep(0.1)
    events = cache.drain_button_events(sink, 1)
    check(events == [4, 5], f'static click must reach the window below; got {events}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--probe', required=True, help='absolute phase5_dnd_probe path')
    args = parser.parse_args()
    check(args.probe.startswith('/') and subprocess.run(['test', '-x', args.probe]).returncode == 0,
          '--probe must be an absolute executable')
    env = dict(__import__('os').environ)
    x11 = X11(env)
    cache = WindowCache(env)
    probe = None
    try:
        # The sink is mapped before the probe so the probe's map+raise keeps
        # its catcher strictly above it in the stack.
        sink = cache.create_sink_window(0, 300, 100, 100, CLICK_MASK)
        probe = Probe(args.probe, 'catcher', '--x', str(PROBE_POINT[0]), '--y', str(PROBE_POINT[1]))
        probe.event('ready')
        catcher = wait_catcher(cache)
        assert_strip_geometry(cache, catcher)

        # At rest the strip must be fully click-transparent: press AND release
        # reach the sink, and Chromium's walk would skip the catcher.
        click_through(x11, cache, sink)
        hit = cache.walk(*STRIP_POINT)
        check(hit != catcher, f'rest walk must skip the transparent catcher; hit={hit}')
        input_rects = cache.shape_rects(catcher, SHAPE_INPUT)
        check(input_rects is not None and not any(rect.width and rect.height for rect in input_rects),
              f'rest input region must be empty; got {len(input_rects or [])} rects')

        # A drag holds the button and strays >=4px into the strip: the walk
        # (Chromium during a real XDND drag) must hit the catcher again.
        x11.motion(*PRESS_START)
        x11.button(True)
        time.sleep(0.15)
        x11.motion(*STRIP_POINT)
        deadline = time.monotonic() + 5
        hit = None
        while time.monotonic() < deadline:
            hit = cache.walk(*STRIP_POINT)
            if hit == catcher:
                break
            time.sleep(0.05)
        check(hit == catcher, f'drag walk must hit the catcher; last hit={hit}')

        # After the release the strip returns to click-transparent.
        x11.button(False)
        time.sleep(0.3)
        hit = cache.walk(*STRIP_POINT)
        check(hit != catcher, f'post-release walk must skip the catcher again; hit={hit}')
        click_through(x11, cache, sink)

        probe.stop()
        cache.sync()
        print(json.dumps({'result': 'PASS', 'scenario': 'catcher-shape',
                          'strip': {'x': 0, 'y': 0, 'width': 8, 'height': 800},
                          'scope': 'product_catcher_input_region'}), flush=True)
        return 0
    except (Failure, OSError, ValueError, subprocess.SubprocessError) as error:
        print(json.dumps({'result': 'FAIL', 'scenario': 'catcher-shape', 'reason': str(error)}),
              flush=True)
        return 1
    finally:
        if probe is not None:
            probe.stop()
        cache.close()
        x11.close()


if __name__ == '__main__':
    sys.exit(main())
