#!/usr/bin/env python3
"""Draws Scry's app icon "S1" (crystal ball) into app/icons.

White lines with round ends on a transparent background, no tile: the symbol of the shared
Latinum set (108-unit grid of the adaptive icons, lines 3.2 wide), cropped to a square around
its visible area so that it fills the icon. Small sizes get thicker lines (STROKE_MIN_PX) so
that they stay legible: 16 and 24 px directly, and 32 px because Tauri loads the window and tray
icon from the exe at the system's large icon size (32 px at 100 %) and Windows shrinks it to
16 px for the title bar and the notification area.

Writes 32x32.png, 128x128.png, 256x256.png, icon.png (256) and icon.ico (PNG entries). Needs
Pillow and NumPy:

    python scripts/make-icons.py
"""

import io
import math
import struct
from pathlib import Path

import numpy as np
from PIL import Image

OUT = Path(__file__).resolve().parent.parent / "app" / "icons"

# Geometry on the 108 grid (same numbers as ui/src/lib/ScryMark.svelte).
BALL = (54.0, 48.4, 17.6)  # centre x, y and radius of the ball
GLINT = (10.4, 180.0, 237.5)  # radius, start and end angle (degrees, y down) of the glint arc
STAND = (41.2, 68.4, 66.8, 75.6, 2.4)  # x0, y0, x1, y1 and corner radius of the stand
DOT = (60.4, 42.8, 2.72)  # centre x, y and radius of the filled dot
STROKE = 3.2

# The visible area spans x 34.8..73.2 and y 29.2..77.2 (48 units high); the square shows 55
# units around its centre, so the symbol keeps a margin of a sixteenth of the size on every
# side, like every Latinum app icon.
VIEW = 55.0
CENTRE = (54.0, 53.2)

STROKE_MIN_PX = {16: 1.5, 24: 1.5, 32: 2.5}  # line width in pixels at least
SAMPLES = 8  # samples per pixel along each axis (anti-aliasing)

PNGS = {"32x32.png": 32, "128x128.png": 128, "256x256.png": 256, "icon.png": 256}
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]


def ink(size: int) -> np.ndarray:
    """Coverage (0..1) of the symbol on a size x size canvas."""
    scale = size / VIEW
    stroke = max(STROKE, STROKE_MIN_PX.get(size, 0) / scale)
    half = stroke / 2
    n = size * SAMPLES
    axis = (np.arange(n) + 0.5) / SAMPLES / scale
    x = axis[None, :] + CENTRE[0] - VIEW / 2
    y = axis[:, None] + CENTRE[1] - VIEW / 2

    cx, cy, r = BALL
    dist = np.hypot(x - cx, y - cy)
    on = np.abs(dist - r) <= half

    gr, a0, a1 = GLINT
    angle = np.degrees(np.arctan2(y - cy, x - cx)) % 360
    on |= (angle >= a0) & (angle <= a1) & (np.abs(dist - gr) <= half)
    for a in (a0, a1):  # round ends
        ex, ey = cx + gr * math.cos(math.radians(a)), cy + gr * math.sin(math.radians(a))
        on |= np.hypot(x - ex, y - ey) <= half

    x0, y0, x1, y1, rr = STAND
    qx = np.abs(x - (x0 + x1) / 2) - (x1 - x0) / 2 + rr
    qy = np.abs(y - (y0 + y1) / 2) - (y1 - y0) / 2 + rr
    rect = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - rr
    on |= np.abs(rect) <= half

    dx, dy, dr = DOT
    on |= np.hypot(x - dx, y - dy) <= dr

    return on.reshape(size, SAMPLES, size, SAMPLES).mean(axis=(1, 3))


def image(size: int) -> Image.Image:
    alpha = np.round(ink(size) * 255).astype(np.uint8)
    rgb = np.where(alpha > 0, 255, 0).astype(np.uint8)
    return Image.fromarray(np.dstack([rgb, rgb, rgb, alpha]), "RGBA")


def png(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, "PNG", optimize=True)
    return buf.getvalue()


def ico(sizes: list[int]) -> bytes:
    blobs = [png(image(s)) for s in sizes]
    out = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    for s, blob in zip(sizes, blobs):
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    return out + b"".join(blobs)


def main() -> None:
    for name, size in PNGS.items():
        (OUT / name).write_bytes(png(image(size)))
    (OUT / "icon.ico").write_bytes(ico(ICO_SIZES))


if __name__ == "__main__":
    main()
