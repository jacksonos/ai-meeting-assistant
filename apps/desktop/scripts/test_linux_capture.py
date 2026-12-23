"""Test cases of test-linux-capture.sh. Runs inside its private GNOME session."""

import ctypes as C
import glob
import os
import re
import subprocess
import sys
import time

import gi

gi.require_version("Gst", "1.0")
from gi.repository import Gio, GLib, Gst  # noqa: E402
from PIL import Image, ImageChops  # noqa: E402

OUT = os.environ["OUT"]
EXTENSION = os.environ["EXTENSION"]
CAST = "org.gnome.Mutter.ScreenCast"
SHELL_LOG = f"{OUT}/shell.log"
AREA = (0, 40, 1280, 800)  # without the top bar: clock and share indicator
CURSOR_HIDDEN, CURSOR_EMBEDDED, CURSOR_METADATA = 0, 1, 2

Gst.init(None)
bus = Gio.bus_get_sync(Gio.BusType.SESSION)


class DmaReader:
    """Reads a DMA-BUF with EGL/GLES, as a video call would import it."""

    def __init__(self):
        self.egl, self.gl = C.CDLL("libEGL.so.1"), C.CDLL("libGLESv2.so.2")
        self.video = C.CDLL("libgstvideo-1.0.so.0")
        self.alloc = C.CDLL("libgstallocators-1.0.so.0")
        self.video.gst_buffer_get_video_meta.restype = C.c_void_p
        self.video.gst_buffer_get_video_meta.argtypes = [C.c_void_p]
        self.alloc.gst_dmabuf_memory_get_fd.argtypes = [C.c_void_p]
        p, i, u = C.c_void_p, C.c_int, C.c_uint
        self.egl.eglGetProcAddress.restype = p
        self.egl.eglGetProcAddress.argtypes = [C.c_char_p]
        self.egl.eglCreateContext.restype = p
        self.egl.eglCreateContext.argtypes = [p] * 4
        self.egl.eglMakeCurrent.argtypes = [p] * 4
        surfaceless = 0x31DD
        self.display = p(self._proc(b"eglGetPlatformDisplayEXT", p, u, p, p)(surfaceless, None, None))
        assert self.egl.eglInitialize(self.display, None, None), "no EGL display"
        self.egl.eglBindAPI(0x30A0)
        context = self.egl.eglCreateContext(self.display, None, None, (i * 3)(0x3098, 3, 0x3038))
        assert self.egl.eglMakeCurrent(self.display, None, None, context), "no GLES context"
        self.create = self._proc(b"eglCreateImageKHR", p, p, p, u, p, p)
        self.destroy = self._proc(b"eglDestroyImageKHR", u, p, p)
        self.target = self._proc(b"glEGLImageTargetTexture2DOES", None, u, p)

    def _proc(self, name, result, *args):
        return C.CFUNCTYPE(result, *args)(self.egl.eglGetProcAddress(name))

    def read(self, buffer, drm_format, width, height):
        meta = self.video.gst_buffer_get_video_meta(hash(buffer))
        offset = C.c_size_t.from_address(meta + 48).value
        stride = C.c_int.from_address(meta + 80).value
        fd = self.alloc.gst_dmabuf_memory_get_fd(hash(buffer.peek_memory(0)))
        fourcc, _, modifier = drm_format.partition(":")
        modifier = int(modifier or "0", 16)
        half = [C.c_int(modifier & 0xFFFFFFFF).value, C.c_int(modifier >> 32).value]
        attributes = [0x3057, width, 0x3056, height]
        attributes += [0x3271, int.from_bytes(fourcc.encode(), "little")]
        attributes += [0x3272, fd, 0x3273, offset, 0x3274, stride]
        attributes += [0x3443, half[0], 0x3444, half[1], 0x3038]
        array = (C.c_int * len(attributes))(*attributes)
        image = self.create(self.display, None, 0x3270, None, array)
        assert image, "cannot import the DMA-BUF"
        gl, texture, fbo = self.gl, C.c_uint(), C.c_uint()
        gl.glGenTextures(1, C.byref(texture))
        gl.glBindTexture(0x0DE1, texture)
        self.target(0x0DE1, image)
        gl.glGenFramebuffers(1, C.byref(fbo))
        gl.glBindFramebuffer(0x8D40, fbo)
        gl.glFramebufferTexture2D(0x8D40, 0x8CE0, 0x0DE1, texture, 0)
        pixels = C.create_string_buffer(width * height * 4)
        gl.glReadPixels(0, 0, width, height, 0x1908, 0x1401, pixels)
        gl.glDeleteFramebuffers(1, C.byref(fbo))
        gl.glDeleteTextures(1, C.byref(texture))
        self.destroy(self.display, image)
        return Image.frombytes("RGBA", (width, height), pixels.raw).convert("RGB")


reader = None


class Share:
    """A full-screen share, as the portal starts it for a video call."""

    MODIFIERS = "0x0200000000201b03,0x0100000000000002,0x0100000000000004,0x0000000000000000"

    def __init__(self, name, gpu, cursor=CURSOR_EMBEDDED):
        self.name, self.gpu, self.frames, self.pipeline = name, gpu, [], None
        state = self._call("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig",
                           "org.gnome.Mutter.DisplayConfig", "GetCurrentState")
        connector = state[1][0][0][0]
        self.session = self._cast("/org/gnome/Mutter/ScreenCast", CAST, "CreateSession",
                                  GLib.Variant("(a{sv})", ({},)))[0]
        options = {"cursor-mode": GLib.Variant("u", cursor)}
        stream = self._cast(self.session, f"{CAST}.Session", "RecordMonitor",
                            GLib.Variant("(sa{sv})", (connector, options)))[0]
        bus.signal_subscribe(CAST, f"{CAST}.Stream", "PipeWireStreamAdded", stream, None, 0,
                             lambda *a: self._play(a[5].unpack()[0]))
        self._cast(self.session, f"{CAST}.Session", "Start")

    @staticmethod
    def _call(name, path, interface, method, args=None):
        return bus.call_sync(name, path, interface, method, args, None, 0, 5000, None).unpack()

    def _cast(self, *args):
        return self._call(CAST, *args)

    def _play(self, node):
        caps = "video/x-raw,format=BGRA"
        if self.gpu:
            formats = ",".join(f"{f}:{m}" for m in self.MODIFIERS.split(",") for f in ("XR24", "AR24"))
            caps = f"video/x-raw(memory:DMABuf),format=DMA_DRM,drm-format=(string){{{formats}}}"
        self.pipeline = Gst.parse_launch(
            f"pipewiresrc path={node} ! {caps} ! appsink name=sink sync=false max-buffers=2")
        self.pipeline.set_state(Gst.State.PLAYING)

    def collect(self, seconds):
        """Returns the frames received meanwhile."""
        global reader
        end, frames = time.monotonic() + seconds, []
        while time.monotonic() < end:
            wait(0.02)
            sink = self.pipeline and self.pipeline.get_by_name("sink")
            sample = sink and sink.emit("try-pull-sample", 0)
            if not sample:
                continue
            caps, buffer = sample.get_caps().get_structure(0), sample.get_buffer()
            size = caps.get_int("width")[1], caps.get_int("height")[1]
            if self.gpu:
                reader = reader or DmaReader()
                image = reader.read(buffer, caps.get_string("drm-format"), *size)
            else:
                data = buffer.extract_dup(0, size[0] * size[1] * 4)
                image = Image.frombytes("RGBA", size, data, "raw", "BGRA").convert("RGB")
            image.save(f"{OUT}/{self.name}-{len(self.frames):03}.png")
            self.frames.append(image)
            frames.append(image)
        return frames

    def stop(self):
        if self.pipeline:
            self.pipeline.set_state(Gst.State.NULL)
        self._cast(self.session, f"{CAST}.Session", "Stop")


def wait(seconds):
    context, end = GLib.MainContext.default(), time.monotonic() + seconds
    while time.monotonic() < end:
        while context.iteration(False):
            pass
        time.sleep(0.005)


def wait_for(what, condition, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        result = condition()
        if result:
            return result
        wait(0.2)
    sys.exit(f"timed out waiting for {what}")


def record(name, gpu, seconds=1.5, **options):
    share = Share(name, gpu, **options)
    frames = share.collect(seconds)
    share.stop()
    wait(0.3)
    return frames


def difference(image, reference):
    """Pixels that clearly differ, below the top bar."""
    diff = ImageChops.difference(image.crop(AREA), reference.crop(AREA)).convert("L")
    return sum(diff.histogram()[12:])


def start_app():
    return subprocess.Popen([os.environ["APP"]], stdout=subprocess.DEVNULL,
                            stderr=open(f"{OUT}/app.log", "a"))


def extension(action):
    subprocess.run(["gnome-extensions", action, EXTENSION], check=True)
    wait(1.5)


failures = []


def check(name, frames, reference, visible):
    worst = [difference(f, reference) for f in frames]
    ok = bool(worst) and all((d > 5000) if visible else (d == 0) for d in worst)
    print(f"{'ok  ' if ok else 'FAIL'} {name}: {len(frames)} frames, changed pixels {worst[:8]}")
    if not ok:
        failures.append(name)


def main():
    display = wait_for("GNOME Shell", lambda: re.search(
        r"public X11 display (:\d+)", open(SHELL_LOG).read()))
    os.environ["DISPLAY"] = display.group(1)
    os.environ["WAYLAND_DISPLAY"] = "wl-test"
    os.environ["XAUTHORITY"] = glob.glob(f"{os.environ['XDG_RUNTIME_DIR']}/.mutter-Xwaylandauth.*")[0]
    wait_for("the ScreenCast service", lambda: bus.call_sync(
        "org.freedesktop.DBus", "/", "org.freedesktop.DBus", "NameHasOwner",
        GLib.Variant("(s)", (CAST,)), None, 0, 1000, None).unpack()[0])
    wait(4)  # startup animation

    empty = record("empty", gpu=True)[-1]
    layout_changes = []
    display_config = "org.gnome.Mutter.DisplayConfig"
    bus.signal_subscribe(display_config, display_config, "MonitorsChanged", None, None, 0,
                         lambda *_: layout_changes.append(1))

    # The app opens while the screen is already shared: no frame may show it.
    shares = [Share("opening-gpu", True), Share("opening-memory", False)]
    app = start_app()
    for _ in range(25):
        for share in shares:
            share.collect(0.1)
    for share in shares:
        check(f"app opened during a share ({share.name})", share.frames, empty, visible=False)
        share.stop()
    wait(0.5)

    layout_changes.clear()
    for cursor in (CURSOR_HIDDEN, CURSOR_EMBEDDED, CURSOR_METADATA):
        for gpu in (True, False):
            name = f"hidden-cursor{cursor}-{'gpu' if gpu else 'memory'}"
            check(name, record(name, gpu, cursor=cursor), empty, visible=False)
    print(f"{'FAIL' if layout_changes else 'ok  '} monitors rebuilt by a share: {len(layout_changes)}")
    if layout_changes:
        failures.append("monitors rebuilt by a share")

    # Without the extension the same recordings must show the overlay;
    # otherwise the checks above prove nothing.
    extension("disable")
    for gpu in (True, False):
        name = f"extension-off-{'gpu' if gpu else 'memory'}"
        check(name, record(name, gpu), empty, visible=True)
    extension("enable")
    check("extension on again", record("on-again", True), empty, visible=False)

    # A crash during a share: the window fades out without the app.
    share = Share("killed-gpu", True)
    share.collect(0.5)
    app.kill()
    app.wait()
    share.collect(3)
    check("app killed during a share", share.frames, empty, visible=False)
    share.stop()
    wait(0.5)
    check("app closed", record("closed", True), empty, visible=False)

    errors = [line for line in open(SHELL_LOG) if "JS ERROR" in line or EXTENSION in line]
    if errors:
        failures.append("shell errors")
        print("FAIL shell errors:", *errors[:5])
    sys.exit(1 if failures else 0)


main()
