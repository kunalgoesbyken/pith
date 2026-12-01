import re
import subprocess
import sys

import numpy as np
from PIL import Image

FPS = 60
START_OFFSET_S = 0.7
MARGIN_S = 1.5
WHITE_MIN = 250
WHITE_LIMIT = 0.30
BARE_LIMIT = 0.97
PAGE_SLACK = 6
STILL = ("sweep-pages-wheel-and-clicks", "sweep-slider-drag", "sweep-idle", "hover-outside")
KEPT = 5


def segments(log):
    record = None
    rect = None
    marks = []
    for line in log:
        found = re.search(r"RECORD (\d+)", line)
        if found:
            record = int(found.group(1))
        found = re.search(r"LIVE rect (-?\d+) (-?\d+) (-?\d+) (-?\d+)", line)
        if found:
            rect = tuple(int(value) for value in found.groups())
        found = re.search(r"LIVE (\d{13}) (\S+)", line)
        if found:
            marks.append((int(found.group(1)), found.group(2)))
    return record, rect, marks


def still_windows(record, marks):
    windows = []
    for (start, name), (end, _) in zip(marks, marks[1:]):
        if name.startswith(STILL):
            first = (start - record) / 1000 - START_OFFSET_S + MARGIN_S
            last = (end - record) / 1000 - START_OFFSET_S - MARGIN_S
            if last > first:
                windows.append((name, first, last))
    return windows


def page_color(theme):
    return (0x25, 0x22, 0x1E) if theme == "dark" else (0xFB, 0xF8, 0xF2)


def frames(video, rect, first, last):
    left, top, right, bottom = rect
    width, height = right - left, bottom - top
    command = [
        "ffmpeg", "-v", "error", "-ss", str(max(first, 0)), "-t", str(last - first),
        "-i", video, "-vf", f"crop={width}:{height}:{left}:{top}", "-r", str(FPS),
        "-f", "rawvideo", "-pix_fmt", "rgb24", "-",
    ]
    process = subprocess.Popen(command, stdout=subprocess.PIPE)
    size = width * height * 3
    index = 0
    while True:
        raw = process.stdout.read(size)
        if len(raw) < size:
            break
        yield index, np.frombuffer(raw, dtype=np.uint8).reshape(height, width, 3)
        index += 1
    process.wait()


def main():
    video, log_path, out, theme = sys.argv[1:5]
    record, rect, marks = segments(open(log_path, encoding="utf-8", errors="replace").read().splitlines())
    if record is None or rect is None:
        print("no recording or window rectangle in the log")
        return
    page = np.array(page_color(theme), dtype=np.int16)
    rows = []
    kept = 0
    for name, first, last in still_windows(record, marks):
        total = white = bare = 0
        for index, frame in frames(video, rect, first, last):
            total += 1
            share_white = float((frame >= WHITE_MIN).all(axis=2).mean())
            share_page = float((np.abs(frame.astype(np.int16) - page) <= PAGE_SLACK).all(axis=2).mean())
            is_white = share_white >= WHITE_LIMIT
            is_bare = theme == "dark" and share_page >= BARE_LIMIT
            white += is_white
            bare += is_bare
            if (is_white or is_bare) and kept < KEPT:
                Image.fromarray(frame).save(f"{out}/video-{name}-{index}.png")
                kept += 1
        rows.append((name, total, white, bare))
    table = "| segment | video frames | over 30% white | UI gone |\n|---|---|---|---|\n"
    for name, total, white, bare in rows:
        table += f"| {name} | {total} | {white} | {bare} |\n"
    print(table)
    open(f"{out}/video-frames.md", "w", encoding="utf-8").write(table)


main()
