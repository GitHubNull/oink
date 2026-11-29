"""Chromium ui/gfx/x/window_cache.cc GetWindowAtPointImpl replica for Xephyr gates.

Replicates the exact hit-test Chromium performs during XDND drags (revision
724049f9a4d75debf91a4971ac08534eb2222e60): mapped + rect + BOTH shape regions
(bounding AND input) + top-first children + has_wm_name. Only used inside the
private linux-native-test.py session; loads system libX11/libXext at connect
time against the private DISPLAY.
"""
import ctypes as C
import ctypes.util

from linux_dnd_protocol import Failure, check

SHAPE_BOUNDING = 0
SHAPE_INPUT = 2


class XRectangle(C.Structure):
    _fields_ = [('x', C.c_short), ('y', C.c_short), ('width', C.c_ushort), ('height', C.c_ushort)]

    def contains(self, px, py):
        return self.x <= px < self.x + self.width and self.y <= py < self.y + self.height


class XWindowAttributes(C.Structure):
    _fields_ = [('x', C.c_int), ('y', C.c_int), ('width', C.c_int), ('height', C.c_int),
                ('border_width', C.c_int), ('depth', C.c_int), ('visual', C.c_void_p),
                ('root', C.c_ulong), ('class', C.c_int), ('bit_gravity', C.c_int),
                ('win_gravity', C.c_int), ('backing_store', C.c_int), ('backing_planes', C.c_ulong),
                ('backing_pixel', C.c_ulong), ('save_under', C.c_bool), ('colormap', C.c_ulong),
                ('map_installed', C.c_bool), ('map_state', C.c_int), ('all_event_masks', C.c_long),
                ('your_event_mask', C.c_long), ('do_not_propagate_mask', C.c_long),
                ('override_redirect', C.c_bool), ('screen', C.c_void_p)]


class XSetWindowAttributes(C.Structure):
    _fields_ = [('background_pixmap', C.c_ulong), ('background_pixel', C.c_ulong),
                ('border_pixmap', C.c_ulong), ('border_pixel', C.c_ulong),
                ('bit_gravity', C.c_int), ('win_gravity', C.c_int),
                ('backing_store', C.c_int), ('backing_planes', C.c_ulong),
                ('backing_pixel', C.c_ulong), ('save_under', C.c_bool),
                ('event_mask', C.c_long), ('do_not_propagate_mask', C.c_long),
                ('override_redirect', C.c_bool), ('colormap', C.c_ulong),
                ('cursor', C.c_ulong)]


class XEvent(C.Union):
    _fields_ = [('type', C.c_int), ('pad', C.c_long * 24)]


class WindowCache:
    """A live X connection plus the replicated Chromium walk."""

    def __init__(self, environment):
        root = environment.get('OINK_NATIVE_TEST_ROOT', '')
        check(root.startswith('/tmp/oink-native-'), 'walk requires the private runner root')
        display = environment.get('DISPLAY', '')
        check(display.startswith(':') and display not in (':0', ':0.0'), 'refusing host/remote DISPLAY')
        found = {name: ctypes.util.find_library(name) for name in ('X11', 'Xext')}
        check(all(found.values()), f'missing X11 runtime library: {found}')
        self.x11 = C.CDLL(found['X11'])
        self.xext = C.CDLL(found['Xext'])
        self._signatures()
        self.display = self.x11.XOpenDisplay(None)
        check(self.display, 'connect private X server')
        self.root = self.x11.XDefaultRootWindow(self.display)
        self.init_shape()
        self.wm_name = self.atom('WM_NAME')
        self.xdnd_aware = self.atom('XdndAware')
        self.cardinal = self.atom('CARDINAL')

    def _signatures(self):
        x11 = self.x11
        x11.XOpenDisplay.restype = C.c_void_p
        x11.XOpenDisplay.argtypes = [C.c_char_p]
        x11.XDefaultRootWindow.restype = C.c_ulong
        x11.XDefaultRootWindow.argtypes = [C.c_void_p]
        x11.XInternAtom.restype = C.c_ulong
        x11.XInternAtom.argtypes = [C.c_void_p, C.c_char_p, C.c_bool]
        x11.XGetWindowAttributes.restype = C.c_bool
        x11.XGetWindowAttributes.argtypes = [C.c_void_p, C.c_ulong, C.POINTER(XWindowAttributes)]
        x11.XQueryTree.restype = C.c_bool
        x11.XQueryTree.argtypes = [C.c_void_p, C.c_ulong, C.POINTER(C.c_ulong), C.POINTER(C.c_ulong),
                                   C.POINTER(C.POINTER(C.c_ulong)), C.POINTER(C.c_uint)]
        x11.XGetWindowProperty.restype = C.c_int
        x11.XGetWindowProperty.argtypes = [C.c_void_p, C.c_ulong, C.c_ulong, C.c_long, C.c_long,
                                           C.c_bool, C.c_ulong, C.POINTER(C.c_ulong), C.POINTER(C.c_int),
                                           C.POINTER(C.c_ulong), C.POINTER(C.c_ulong),
                                           C.POINTER(C.POINTER(C.c_ulong))]
        x11.XFree.argtypes = [C.c_void_p]
        x11.XSync.restype = C.c_int
        x11.XSync.argtypes = [C.c_void_p, C.c_bool]
        x11.XCloseDisplay.argtypes = [C.c_void_p]
        x11.XCreateWindow.restype = C.c_ulong
        x11.XCreateWindow.argtypes = [C.c_void_p, C.c_ulong, C.c_int, C.c_int, C.c_uint, C.c_uint,
                                      C.c_uint, C.c_int, C.c_uint, C.c_void_p, C.c_ulong,
                                      C.POINTER(XSetWindowAttributes)]
        x11.XMapWindow.restype = C.c_int
        x11.XMapWindow.argtypes = [C.c_void_p, C.c_ulong]
        x11.XDestroyWindow.restype = C.c_int
        x11.XDestroyWindow.argtypes = [C.c_void_p, C.c_ulong]
        x11.XPending.restype = C.c_int
        x11.XPending.argtypes = [C.c_void_p]
        x11.XNextEvent.restype = C.c_int
        x11.XNextEvent.argtypes = [C.c_void_p, C.POINTER(XEvent)]
        x11.XSelectInput.restype = C.c_int
        x11.XSelectInput.argtypes = [C.c_void_p, C.c_ulong, C.c_long]
        self.xext.XShapeGetRectangles.restype = C.POINTER(XRectangle)
        self.xext.XShapeGetRectangles.argtypes = [C.c_void_p, C.c_ulong, C.c_int,
                                                  C.POINTER(C.c_int), C.POINTER(C.c_int)]
        self.xext.XShapeQueryExtension.restype = C.c_bool
        self.xext.XShapeQueryExtension.argtypes = [C.c_void_p, C.POINTER(C.c_int), C.POINTER(C.c_int)]

    def init_shape(self):
        event_base = C.c_int()
        error_base = C.c_int()
        check(self.xext.XShapeQueryExtension(self.display, C.byref(event_base), C.byref(error_base)),
              'XShape extension unavailable on the private display')

    def atom(self, name):
        return self.x11.XInternAtom(self.display, name.encode(), False)

    def sync(self):
        self.x11.XSync(self.display, False)

    def attributes(self, window):
        attrs = XWindowAttributes()
        if not self.x11.XGetWindowAttributes(self.display, window, C.byref(attrs)):
            return None
        return attrs

    def children(self, window):
        root_return = C.c_ulong()
        parent = C.c_ulong()
        kids = C.POINTER(C.c_ulong)()
        count = C.c_uint()
        if not self.x11.XQueryTree(self.display, window, C.byref(root_return), C.byref(parent),
                                   C.byref(kids), C.byref(count)):
            return []
        if not kids:
            return []
        result = [kids[index] for index in range(count.value)]
        self.x11.XFree(kids)
        return result

    def shape_rects(self, window, kind):
        count = C.c_int()
        ordering = C.c_int()
        rects = self.xext.XShapeGetRectangles(self.display, window, kind,
                                              C.byref(count), C.byref(ordering))
        if not rects:
            # libXext returns NULL with count=0 for an explicitly emptied
            # region; Chromium's any_of over an empty list is false, so this
            # is an empty region, not "no shape information".
            return []
        # ctypes pointer indexing yields VIEWS into the buffer, not copies;
        # deep-copy each rect before XFree or callers read freed memory.
        result = [XRectangle(rects[index].x, rects[index].y,
                             rects[index].width, rects[index].height)
                  for index in range(count.value)]
        self.x11.XFree(C.cast(rects, C.c_void_p))
        return result

    def has_wm_name(self, window):
        actual = C.c_ulong()
        fmt = C.c_int()
        count = C.c_ulong()
        remaining = C.c_ulong()
        data = C.POINTER(C.c_ulong)()
        status = self.x11.XGetWindowProperty(self.display, window, self.wm_name, 0, 1, False,
                                             self.cardinal, C.byref(actual), C.byref(fmt),
                                             C.byref(count), C.byref(remaining), C.byref(data))
        if data:
            self.x11.XFree(data)
        return status == 0 and fmt.value != 0

    def read_cardinal(self, window, atom):
        actual = C.c_ulong()
        fmt = C.c_int()
        count = C.c_ulong()
        remaining = C.c_ulong()
        data = C.POINTER(C.c_ulong)()
        status = self.x11.XGetWindowProperty(self.display, window, atom, 0, 1, False,
                                             0, C.byref(actual), C.byref(fmt),  # AnyPropertyType
                                             C.byref(count), C.byref(remaining), C.byref(data))
        check(status == 0, 'property read failed')
        if not count.value:
            return None
        check(count.value == 1 and fmt.value == 32 and remaining.value == 0, 'cardinal shape')
        value = data.contents.value
        self.x11.XFree(data)
        return value

    def wm_name_text(self, window):
        actual = C.c_ulong()
        fmt = C.c_int()
        count = C.c_ulong()
        remaining = C.c_ulong()
        data = C.POINTER(C.c_char)()
        status = self.x11.XGetWindowProperty(self.display, window, self.wm_name, 0, 64, False,
                                             0, C.byref(actual), C.byref(fmt),
                                             C.byref(count), C.byref(remaining),
                                             C.cast(C.byref(data), C.POINTER(C.POINTER(C.c_ulong))))
        check(status == 0, 'WM_NAME read failed')
        if not count.value or not data:
            return None
        text = C.string_at(C.cast(data, C.POINTER(C.c_char)), count.value).decode('utf-8', 'replace')
        self.x11.XFree(C.cast(data, C.c_void_p))
        return text

    def find_catcher(self):
        """Locate the 'Oink drag catcher' window anywhere below the root."""
        stack = [self.root]
        while stack:
            window = stack.pop()
            if window != self.root and self.wm_name_text(window) == 'Oink drag catcher':
                return window
            stack.extend(self.children(window))
        raise Failure('no Oink drag catcher window on the private display')

    def walk(self, px, py):
        """Replicate GetWindowAtPointImpl: return the window Chromium would hit."""
        def impl(window, point_x, point_y):
            attrs = self.attributes(window)
            if attrs is None or attrs.map_state == 0:
                return None
            if not (attrs.x - attrs.border_width <= point_x < attrs.x + attrs.width + attrs.border_width
                    and attrs.y - attrs.border_width <= point_y
                    < attrs.y + attrs.height + attrs.border_width):
                return None
            local_x = point_x - attrs.x
            local_y = point_y - attrs.y
            bounding = self.shape_rects(window, SHAPE_BOUNDING)
            input_rects = self.shape_rects(window, SHAPE_INPUT)
            if bounding is not None and input_rects is not None:
                if not any(rect.contains(local_x, local_y) for rect in bounding):
                    return None
                if not any(rect.contains(local_x, local_y) for rect in input_rects):
                    return None
            for child in reversed(self.children(window)):
                hit = impl(child, local_x, local_y)
                if hit:
                    return hit
            if self.has_wm_name(window):
                return window
            return None
        return impl(self.root, px, py)

    def create_sink_window(self, x, y, width, height, event_mask):
        """Override-redirect InputOutput window used as the click-through sink."""
        attrs = XSetWindowAttributes()
        attrs.override_redirect = True
        attrs.event_mask = event_mask
        window = self.x11.XCreateWindow(self.display, self.root, x, y, width, height, 0, 0,
                                        1, None,  # 1 = InputOutput, CopyFromParent visual
                                        (1 << 9) | (1 << 11),  # CWOverrideRedirect | CWEventMask
                                        C.byref(attrs))
        check(window, 'XCreateWindow failed')
        self.x11.XMapWindow(self.display, window)
        self.sync()
        return window

    def drain_button_events(self, window, seconds):
        """Collect ButtonPress(4)/ButtonRelease(5) type codes for `window`."""
        import time
        seen = []
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            while self.x11.XPending(self.display):
                event = XEvent()
                self.x11.XNextEvent(self.display, C.byref(event))
                if event.type in (4, 5):
                    seen.append(event.type)
            if len(seen) >= 2:
                break
            time.sleep(0.01)
        return seen

    def close(self):
        if getattr(self, 'display', None):
            self.x11.XCloseDisplay(self.display)
            self.display = None
