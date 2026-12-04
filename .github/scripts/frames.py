import ctypes
import ctypes.wintypes as wt
import json
import os
import subprocess
import sys
import time

import cv2
import numpy as np
from windows_capture import WindowsCapture

user = ctypes.WinDLL("user32", use_last_error=True)
user.GetForegroundWindow.restype = wt.HWND
user.GetParent.restype = wt.HWND

MOVE, ABSOLUTE, VIRTUAL_DESK, LEFT_DOWN, LEFT_UP, WHEEL = 0x1, 0x8000, 0x4000, 0x2, 0x4, 0x800
UNICODE, KEY_UP = 0x4, 0x2
NOTCH = 120
TILE = 8
STRONG = 40
CHANGED_TILES = 15
SHORT_MS = 60
ACCENT_COLUMNS = 3


class MouseInput(ctypes.Structure):
    _fields_ = [
        ("dx", ctypes.c_long),
        ("dy", ctypes.c_long),
        ("mouseData", wt.DWORD),
        ("dwFlags", wt.DWORD),
        ("time", wt.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class KeyInput(ctypes.Structure):
    _fields_ = [
        ("wVk", wt.WORD),
        ("wScan", wt.WORD),
        ("dwFlags", wt.DWORD),
        ("time", wt.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class Input(ctypes.Structure):
    class Union(ctypes.Union):
        _fields_ = [("mi", MouseInput), ("ki", KeyInput), ("padding", ctypes.c_byte * 32)]

    _anonymous_ = ("union",)
    _fields_ = [("type", wt.DWORD), ("union", Union)]


def desk():
    return [user.GetSystemMetrics(index) for index in (76, 77, 78, 79)]


def send(flags, x=0, y=0, data=0):
    if flags & ABSOLUTE:
        left, top, width, height = desk()
        x = int((x - left) * 65535 / (width - 1))
        y = int((y - top) * 65535 / (height - 1))
    event = Input(type=0)
    event.mi = MouseInput(x, y, data & 0xFFFFFFFF, flags, 0, 0)
    user.SendInput(1, ctypes.byref(event), ctypes.sizeof(Input))


def cursor():
    point = wt.POINT()
    user.GetCursorPos(ctypes.byref(point))
    return point.x, point.y


def glide(x, y, ms=250):
    start = cursor()
    steps = max(2, ms // 16)
    for step in range(1, steps + 1):
        t = step / steps
        eased = t * t * (3 - 2 * t)
        send(MOVE | ABSOLUTE | VIRTUAL_DESK, start[0] + (x - start[0]) * eased, start[1] + (y - start[1]) * eased)
        time.sleep(0.016)


def click(point):
    glide(*point)
    time.sleep(0.15)
    send(LEFT_DOWN)
    time.sleep(0.09)
    send(LEFT_UP)


def type_text(text):
    for letter in text:
        for flags in (UNICODE, UNICODE | KEY_UP):
            event = Input(type=1)
            event.ki = KeyInput(0, ord(letter), flags, 0, 0)
            user.SendInput(1, ctypes.byref(event), ctypes.sizeof(Input))
        time.sleep(0.06)


def wheel(notches):
    for _ in range(abs(notches)):
        send(WHEEL, data=-NOTCH if notches > 0 else NOTCH)
        time.sleep(0.12)


def children(top):
    found = []
    callback = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

    def collect(hwnd, _):
        text = ctypes.create_unicode_buffer(200)
        user.GetWindowTextW(hwnd, text, 200)
        kind = ctypes.create_unicode_buffer(64)
        user.GetClassNameW(hwnd, kind, 64)
        bounds = wt.RECT()
        user.GetWindowRect(hwnd, ctypes.byref(bounds))
        if user.IsWindowVisible(hwnd):
            found.append(
                {
                    "text": text.value,
                    "kind": kind.value,
                    "rect": (bounds.left, bounds.top, bounds.right, bounds.bottom),
                }
            )
        return True

    user.EnumChildWindows(top, callback(collect), 0)
    return found


def centre(control):
    left, top, right, bottom = control["rect"]
    return (left + right) // 2, (top + bottom) // 2


def inside(window, control):
    bounds = wt.RECT()
    user.GetClientRect(window, ctypes.byref(bounds))
    origin = wt.POINT()
    user.ClientToScreen(window, ctypes.byref(origin))
    x, y = centre(control)
    return origin.y + 4 < y < origin.y + bounds.bottom - 4


class Recorder:
    def __init__(self, window, out):
        self.out = out
        self.step = "start"
        self.count = 0
        self.log = []
        self.frames = []
        self.last = None
        capture = WindowsCapture(
            cursor_capture=False, draw_border=False, minimum_update_interval=1, window_hwnd=window
        )

        @capture.event
        def on_frame_arrived(frame, control):
            pixels = frame.frame_buffer[:, :, :3]
            if self.last is not None and self.last.shape == pixels.shape and np.array_equal(self.last, pixels):
                return
            self.last = pixels.copy()
            name = f"{self.count:05d}.png"
            self.count += 1
            self.log.append({"file": name, "t": time.perf_counter(), "step": self.step})
            self.frames.append(self.last)

        @capture.event
        def on_closed():
            pass

        self.control = capture.start_free_threaded()

    def stop(self):
        self.control.stop()
        for entry, pixels in zip(self.log, self.frames):
            cv2.imwrite(os.path.join(self.out, entry["file"]), pixels, [cv2.IMWRITE_PNG_COMPRESSION, 1])
        with open(os.path.join(self.out, "frames.json"), "w") as file:
            json.dump(self.log, file)


def drive(window, recorder):
    def at(step):
        if user.GetForegroundWindow() != window:
            raise RuntimeError("the Settings window lost the foreground")
        recorder.step = step

    kids = children(window)
    left = min(kid["rect"][0] for kid in kids)
    nav = sorted(
        [kid for kid in kids if kid["kind"] == "Button" and kid["text"] and kid["rect"][0] - left < 30],
        key=lambda kid: kid["rect"][1],
    )
    at("enter")
    glide(*centre(nav[0]), 400)
    time.sleep(0.6)
    at("hover-sidebar")
    for item in nav:
        glide(*centre(item), 180)
        time.sleep(0.25)
    for item in nav[1:] + nav[:1]:
        at(f"click:{item['text']}")
        click(centre(item))
        time.sleep(0.9)
        at(f"hover:{item['text']}")
        page = [kid for kid in children(window) if kid["rect"][0] - left > 150 and inside(window, kid)]
        for kid in sorted(page, key=lambda kid: kid["rect"][1])[:6]:
            glide(*centre(kid), 160)
            time.sleep(0.2)
        at(f"scroll:{item['text']}")
        wheel(3)
        time.sleep(0.4)
        wheel(-3)
        time.sleep(0.5)
        glide(*centre(item), 300)
    at("general")
    click(centre(nav[1]))
    time.sleep(0.8)
    buttons = sorted(
        [kid for kid in children(window) if kid["rect"][0] - left > 150 and kid["kind"] == "Button" and inside(window, kid)],
        key=lambda kid: kid["rect"][1],
    )
    for kid in buttons[:6]:
        at(f"press:{kid['text'] or 'control'}")
        click(centre(kid))
        time.sleep(0.7)
    about = next(item for item in nav if item["text"] == "About you")
    at("click:About you")
    click(centre(about))
    time.sleep(0.8)
    fields = [kid for kid in children(window) if "edit" in kid["kind"].lower() and inside(window, kid)]
    if fields:
        at("type")
        click(centre(fields[0]))
        time.sleep(0.3)
        type_text(" Testing frames.")
        time.sleep(0.8)
    at("end")
    time.sleep(0.4)


def record(host, out):
    os.makedirs(out, exist_ok=True)
    process = subprocess.Popen([host, "--active"], stdout=subprocess.PIPE, text=True)
    window = int(process.stdout.readline().strip())
    time.sleep(1.5)
    recorder = Recorder(window, out)
    try:
        time.sleep(0.8)
        drive(window, recorder)
    finally:
        recorder.stop()
        process.kill()


def tile_max(difference):
    strongest = difference.max(axis=2)
    height, width = strongest.shape
    cropped = strongest[: height // TILE * TILE, : width // TILE * TILE]
    return cropped.reshape(height // TILE, TILE, width // TILE, TILE).max(axis=(1, 3))


def changed(before, after):
    mask = tile_max(np.abs(after - before)) > STRONG
    mask[:, :ACCENT_COLUMNS] = False
    return mask


def detect(out):
    with open(os.path.join(out, "frames.json")) as file:
        log = json.load(file)
    frames = [cv2.imread(os.path.join(out, entry["file"])).astype(np.int16) for entry in log]
    found = []
    for index in range(1, len(frames) - 1):
        before, now, after = frames[index - 1], frames[index], frames[index + 1]
        if before.shape != now.shape or now.shape != after.shape:
            continue
        shown = (log[index + 1]["t"] - log[index]["t"]) * 1000
        if shown > SHORT_MS:
            continue
        arrived, left = changed(before, now), changed(now, after)
        if arrived.sum() >= CHANGED_TILES and left.sum() >= CHANGED_TILES:
            rows, columns = np.nonzero(left)
            found.append(
                {
                    "frame": index,
                    "step": log[index]["step"],
                    "shown_ms": round(shown),
                    "tiles": int(left.sum()),
                    "box": [
                        int(columns.min() * TILE),
                        int(rows.min() * TILE),
                        int(columns.max() * TILE + TILE),
                        int(rows.max() * TILE + TILE),
                    ],
                }
            )
    with open(os.path.join(out, "transients.json"), "w") as file:
        json.dump(found, file, indent=1)
    sheets(out, log, found)
    print(f"{len(found)} short-lived in-between frames out of {len(frames)}")
    for item in found:
        print(item)
    if found:
        sys.exit(1)


def sheets(out, log, found):
    folder = os.path.join(out, "sheets")
    os.makedirs(folder, exist_ok=True)
    for item in found:
        index = item["frame"]
        tiles = []
        for neighbour in (index - 1, index, index + 1):
            image = cv2.imread(os.path.join(out, log[neighbour]["file"]))
            label = f"#{neighbour} {log[neighbour]['step']}"
            cv2.putText(image, label, (8, 24), cv2.FONT_HERSHEY_SIMPLEX, 0.6, (0, 0, 255), 2)
            tiles.append(image)
        cv2.imwrite(os.path.join(folder, f"{index:05d}.png"), np.hstack(tiles))


def main():
    command, rest = sys.argv[1], sys.argv[2:]
    if command == "record":
        record(*rest)
    elif command == "detect":
        detect(*rest)


if __name__ == "__main__":
    main()
