"""Draws the game's icon: `assets/flanders.ico` for Windows and `assets/flanders-icon.rgba` for the window.

A belfry in gold and red with its bell, on the menu's dark brown. The small sizes leave out what would only blur.

Run it from this folder: `python icon.py`. (The files keep the name that the game had first.)
"""
import struct
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageDraw

ASSETS = Path(__file__).resolve().parent / "../assets"
DARK, GOLD, RED = (42, 33, 25, 255), (217, 185, 104, 255), (184, 64, 48, 255)
SIZES = (16, 24, 32, 48, 64, 128, 256)


def icon(size):
    s = 8 if size > 48 else 32
    side = size * s
    u = side / 512
    image = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    d = ImageDraw.Draw(image)
    small = size <= 32
    line = 34 if small else 24

    def shape(points, colour):
        d.polygon([(x * u, y * u) for x, y in points], fill=colour)

    def block(left, top, right, bottom, colour):
        d.rectangle([left * u, top * u, right * u - 1, bottom * u - 1], fill=colour)

    def arch(left, top, right, bottom, colour):
        r = (right - left) / 2
        d.ellipse([left * u, top * u, right * u - 1, (top + 2 * r) * u - 1], fill=colour)
        block(left, top + r, right, bottom, colour)

    d.rounded_rectangle([0, 0, side - 1, side - 1], 92 * u, fill=DARK)
    # the spire, with a gilded ball on it
    shape([(256, 58), (364, 214), (148, 214)], GOLD)
    if not small:
        shape([(256, 100), (318, 190), (194, 190)], RED)
        d.ellipse([(256 - 17) * u, 38 * u, (256 + 17) * u, 72 * u], fill=GOLD)
    # the foot of the tower and its door
    block(164, 330, 348, 462, GOLD)
    block(164 + line, 330, 348 - line, 462, RED)
    arch(228, 386, 284, 462, DARK)
    # the room of the bell
    block(148, 206, 364, 350, GOLD)
    if small:
        arch(196, 232, 316, 350, DARK)
    else:
        block(172, 226, 340, 336, RED)
        arch(194, 228, 318, 336, DARK)
    # the walk around it, with its battlements
    block(132, 336, 380, 366, GOLD)
    if not small:
        for x in (132, 169, 317, 354):
            block(x, 314, x + 26, 340, GOLD)
    # the bell
    if small:
        shape([(234, 268), (278, 268), (298, 326), (214, 326)], GOLD)
    else:
        arch(234, 244, 278, 276, GOLD)
        shape([(234, 264), (278, 264), (296, 306), (216, 306)], GOLD)
        block(208, 302, 304, 312, GOLD)
    return image.resize((size, size), Image.LANCZOS)


def bitmap(image):
    """One picture of an .ico: 32 bits, from the bottom up, and an empty mask after it."""
    size = image.width
    pixels = image.transpose(Image.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    mask = bytes(((size + 31) // 32 * 4) * size)
    return struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(pixels) + len(mask), 0, 0, 0, 0) + pixels + mask


def png(image):
    out = BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


def main():
    pictures = [icon(size) for size in SIZES]
    data = [png(p) if p.width == 256 else bitmap(p) for p in pictures]
    start = 6 + 16 * len(data)
    head = struct.pack("<HHH", 0, 1, len(data))
    for picture, bytes_ in zip(pictures, data):
        head += struct.pack("<BBBBHHII", picture.width % 256, picture.width % 256, 0, 0, 1, 32, len(bytes_), start)
        start += len(bytes_)
    (ASSETS / "flanders.ico").write_bytes(head + b"".join(data))
    (ASSETS / "flanders-icon.rgba").write_bytes(icon(64).tobytes())
    print("icon", start, "bytes")


main()
