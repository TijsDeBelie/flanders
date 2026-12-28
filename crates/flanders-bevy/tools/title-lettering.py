"""Draws the title screen's lettering and paper: `src/title/title.png` and `src/title/parchment.png`.

The title is an illuminated initial (gold on a blue and red field with a vine) followed by gilded small capitals, in
the game's own IM Fell fonts. The parchment is a sheet with a ragged edge, stretched in nine parts behind the pages.

Run it from this folder: `python title-lettering.py`.
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
FONTS = HERE / "../fonts"
OUT = HERE / "../src/title"
rng = np.random.default_rng(1302)
NAME = "Belfry"


def blur(a, r):
    pad = int(r * 3) + 2
    b = np.pad(a, pad, mode="edge")
    k = np.exp(-0.5 * (np.arange(-pad, pad + 1) / r) ** 2)
    k /= k.sum()
    b = np.apply_along_axis(lambda v: np.convolve(v, k, "same"), 0, b)
    b = np.apply_along_axis(lambda v: np.convolve(v, k, "same"), 1, b)
    return b[pad:-pad, pad:-pad]


def fibres(shape, scale):
    """Soft cloudy noise from -1 to 1."""
    h, w = shape
    total = np.zeros(shape)
    weight = 1.0
    for _ in range(5):
        small = rng.random((max(int(h / scale) + 2, 2), max(int(w / scale) + 2, 2)))
        layer = np.asarray(Image.fromarray(np.uint8(small * 255)).resize((w, h), Image.BICUBIC), float) / 255 - 0.5
        total += layer * weight
        weight *= 0.55
        scale = max(scale / 2, 1)
    return total / np.abs(total).max()


def gilt(mask, relief, base_dark, base_light, shine):
    """Gold leaf laid on gesso: the shape swells, catches the light at the upper left, and is a little uneven."""
    height = blur(mask, relief) * mask + 0.35 * blur(mask, relief * 2.6)
    gy, gx = np.gradient(height * relief * 2.4)
    leaf = fibres(mask.shape, 90)
    fine = fibres(mask.shape, 9)
    light = (gx * 0.62 + gy * 0.78) * 1.9 + 0.50 + leaf * 0.10 + fine * 0.045
    rows = np.linspace(0, 1, mask.shape[0])[:, None]
    light = (light + 0.16 * np.sin(rows * 7.0 + 0.6)).clip(0, 1)[..., None]
    colour = np.array(base_dark) * (1 - light) + np.array(base_light) * light
    glint = ((light - 0.80) / 0.20).clip(0, 1) ** 1.6
    return colour * (1 - glint) + np.array(shine) * glint


def over(canvas, colour, mask):
    a = mask[..., None]
    rgb, alpha = canvas[..., :3], canvas[..., 3:]
    out = a + alpha * (1 - a)
    canvas[..., :3] = np.where(out > 1e-6, (colour * a + rgb * alpha * (1 - a)) / np.maximum(out, 1e-6), rgb)
    canvas[..., 3:] = out


def spiral(draw, x, y, size, start, turns, way, width, leaves):
    """A vine tendril curling inwards, with a trefoil at its heart and buds along it."""
    points = []
    for i in range(140):
        f = i / 139
        r = size * (1 - f) ** 0.82 + size * 0.10
        a = start + way * f * turns * np.pi * 2
        points.append((x + np.cos(a) * r, y + np.sin(a) * r))
    for i, (px, py) in enumerate(points):
        w = width * (1.15 - 0.55 * i / 139)
        draw.ellipse([px - w, py - w, px + w, py + w], fill=255)
    ex, ey = points[-1]
    for k in range(3):
        a = start + k * 2.094
        q = size * 0.17
        cx, cy = ex + np.cos(a) * q * 0.8, ey + np.sin(a) * q * 0.8
        draw.ellipse([cx - q, cy - q, cx + q, cy + q], fill=255)
    for f in leaves:
        i = int(f * 139)
        px, py = points[i]
        a = np.arctan2(py - y, px - x)
        q = size * 0.115
        cx, cy = px + np.cos(a) * q * 1.5, py + np.sin(a) * q * 1.5
        draw.ellipse([cx - q, cy - q, cx + q, cy + q], fill=255)


def title():
    S = 2
    W, H = 1380 * S, 330 * S
    canvas = np.zeros((H, W, 4))
    yy, xx = np.mgrid[0:H, 0:W].astype(float)

    def layer(paint):
        image = Image.new("L", (W, H), 0)
        paint(ImageDraw.Draw(image))
        return np.asarray(image, float) / 255

    dark, light, shine = (0.36, 0.19, 0.045), (0.93, 0.70, 0.30), (1.0, 0.95, 0.76)
    # The initial's box.
    x0, y0, side = 16 * S, 18 * S, 292 * S
    x1, y1 = x0 + side, y0 + side

    def box(inset, radius=0):
        return layer(lambda d: d.rounded_rectangle([x0 + inset, y0 + inset, x1 - inset, y1 - inset], radius, fill=255))

    shadow = blur(box(0, 6 * S), 9 * S)
    over(canvas, np.array([0.02, 0.012, 0.006]), np.roll(shadow, (5 * S, 3 * S), (0, 1)) * 0.75)
    over(canvas, np.array([0.10, 0.055, 0.02]), box(0, 5 * S))
    frame = box(3 * S, 4 * S) * (1 - box(17 * S))
    over(canvas, gilt(frame, 5 * S, dark, light, shine), frame)
    # Beads let into the frame.
    def beads(d):
        n = 13
        for i in range(n + 1):
            at = x0 + 10 * S + (side - 20 * S) * i / n
            bt = y0 + 10 * S + (side - 20 * S) * i / n
            r = 3.1 * S if i % 2 else 2.0 * S
            for cx, cy in ((at, y0 + 10 * S), (at, y1 - 10 * S), (x0 + 10 * S, bt), (x1 - 10 * S, bt)):
                d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=255)
    bead = layer(beads)
    over(canvas, np.array([0.42, 0.055, 0.045]), blur(bead, 0.8 * S))
    over(canvas, np.array([0.95, 0.52, 0.40]), np.roll(blur(bead, 1.0 * S) ** 6, (-S, -S), (0, 1)) * 0.8)
    field = box(18 * S)
    paper = fibres((H, W), 60)[..., None]
    diagonal = ((xx - x0) + (yy - y0) < side)[..., None]
    blue = np.array([0.055, 0.135, 0.36]) * (1 + 0.20 * paper)
    red = np.array([0.45, 0.065, 0.05]) * (1 + 0.20 * paper)
    ring = box(18 * S) * (1 - box(34 * S))
    over(canvas, blue, field)
    over(canvas, red, ring)
    # A diaper of tiny gold points on the blue.
    step = 13.0 * S
    u = ((xx - x0) + (yy - y0)) / step
    v = ((xx - x0) - (yy - y0)) / step
    dots = np.exp(-(((u % 1) - 0.5) ** 2 + ((v % 1) - 0.5) ** 2) * 90) * box(36 * S)
    over(canvas, np.array([0.80, 0.62, 0.30]), dots * 0.55)
    line = box(33 * S) * (1 - box(35.4 * S))
    over(canvas, np.array([0.93, 0.74, 0.38]), line)

    # The vine, white and green as in Flemish manuscripts, winding behind the letter.
    def at(fx, fy):
        return x0 + side * fx, y0 + side * fy
    def vine(d):
        spiral(d, *at(0.265, 0.30), side * 0.118, 2.4, 1.45, 1, 3.0 * S, (0.12, 0.34, 0.55))
        spiral(d, *at(0.735, 0.655), side * 0.150, -0.9, 1.55, -1, 3.2 * S, (0.10, 0.30, 0.50, 0.66))
        spiral(d, *at(0.240, 0.735), side * 0.110, -2.2, 1.40, -1, 2.9 * S, (0.15, 0.40, 0.60))
        spiral(d, *at(0.770, 0.250), side * 0.072, 0.6, 1.30, 1, 2.4 * S, (0.15, 0.45))
        for pts in ([(0.17, 0.42), (0.16, 0.50), (0.17, 0.62)], [(0.60, 0.80), (0.48, 0.855), (0.33, 0.83)],
                    [(0.80, 0.34), (0.86, 0.42), (0.84, 0.53)], [(0.36, 0.19), (0.52, 0.155), (0.69, 0.19)]):
            pts = [at(*p) for p in pts]
            for i in range(60):
                f = i / 59
                px = (1 - f) ** 2 * pts[0][0] + 2 * f * (1 - f) * pts[1][0] + f * f * pts[2][0]
                py = (1 - f) ** 2 * pts[0][1] + 2 * f * (1 - f) * pts[1][1] + f * f * pts[2][1]
                d.ellipse([px - 2.8 * S, py - 2.8 * S, px + 2.8 * S, py + 2.8 * S], fill=255)
    stem = layer(vine) * box(35 * S)
    over(canvas, np.array([0.02, 0.045, 0.12]), (blur(stem, 1.7 * S) * 1.7).clip(0, 1) * box(35 * S))
    shade = np.gradient(blur(stem, 2.6 * S), axis=0)
    tone = (0.62 + shade * 9 * S).clip(0, 1)[..., None]
    over(canvas, np.array([0.30, 0.42, 0.24]) * (1 - tone) + np.array([0.92, 0.89, 0.70]) * tone, stem)

    # The letter itself.
    big = ImageFont.truetype(str(FONTS / "im-fell-english-sc-regular.ttf"), int(322 * S))
    left, top, right, bottom = big.getbbox(NAME[0])
    letter = layer(lambda d: d.text((x0 + side * 0.515 - (left + right) / 2, y0 + side * 0.505 - (top + bottom) / 2), NAME[0], font=big, fill=255))
    over(canvas, np.array([0.05, 0.022, 0.008]), (blur(letter, 3.0 * S) * 2.6).clip(0, 1) * box(18 * S))
    over(canvas, gilt(letter, 6 * S, dark, (0.97, 0.76, 0.35), shine), letter)

    # The rest of the name.
    font = ImageFont.truetype(str(FONTS / "im-fell-english-sc-regular.ttf"), int(300 * S))
    word = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(word)
    x = x1 + 16 * S
    base = y1 - 42 * S
    for ch in NAME[1:]:
        d.text((x, base), ch, font=font, fill=255, anchor="ls")
        x += font.getlength(ch) + 3 * S
    word = np.asarray(word, float) / 255
    over(canvas, np.array([0.015, 0.008, 0.003]), (np.roll(blur(word, 6 * S), (5 * S, 3 * S), (0, 1)) * 1.25).clip(0, 1) * 0.8)
    over(canvas, np.array([0.10, 0.045, 0.012]), (blur(word, 1.6 * S) * 2.4).clip(0, 1))
    over(canvas, gilt(word, 4.2 * S, dark, light, shine), word)
    print("right edge of the word", x / S, "of", W / S)
    # A pen flourish under it.
    def pen(d):
        a, b, y = x1 + 20 * S, x - 6 * S, y1 - 13 * S
        for i in range(900):
            f = i / 899
            w = (0.7 + 2.3 * np.sin(np.pi * f) ** 0.7) * S
            px, py = a + (b - a) * f, y + np.sin(f * np.pi * 2) * 3.2 * S
            d.ellipse([px - w, py - w, px + w, py + w], fill=255)
        c = (a + b) / 2
        for k, q in ((-1, 5), (0, 9), (1, 5)):
            cx = c + k * 22 * S
            q *= S
            d.polygon([(cx - q, y), (cx, y - q), (cx + q, y), (cx, y + q)], fill=255)
    pen_ = layer(pen)
    over(canvas, np.array([0.03, 0.015, 0.005]), (np.roll(blur(pen_, 2.5 * S), 2 * S, 0) * 1.3).clip(0, 1) * 0.8)
    over(canvas, gilt(pen_, 2.2 * S, dark, light, shine), pen_)

    image = Image.fromarray(np.uint8(canvas.clip(0, 1) * 255), "RGBA").resize((W // S, H // S), Image.LANCZOS)
    image.save(OUT / "title.png", optimize=True)
    print("title", image.size, (OUT / "title.png").stat().st_size)


def parchment():
    W, H = 640, 640
    yy, xx = np.mgrid[0:H, 0:W].astype(float)
    edge = np.minimum(np.minimum(xx, W - 1 - xx), np.minimum(yy, H - 1 - yy))
    ragged = edge - 7 - 4.5 * fibres((H, W), 46) - 2.2 * fibres((H, W), 11)
    alpha = (ragged / 1.6).clip(0, 1)
    inner = ragged.clip(0, 200)
    tone = 0.5 + 0.5 * fibres((H, W), 150)
    grain = fibres((H, W), 6)
    colour = (np.array([0.925, 0.858, 0.705]) * (1 - tone[..., None] * 0.35) + np.array([0.880, 0.785, 0.600]) * tone[..., None] * 0.35)
    colour *= (1 + 0.022 * grain)[..., None]
    burn = np.exp(-inner / 9)[..., None]
    age = np.exp(-inner / 46)[..., None]
    colour = colour * (1 - 0.26 * age) * (1 - 0.40 * burn) + np.array([0.24, 0.125, 0.04]) * (0.13 * age + 0.20 * burn)
    veins = np.exp(-((fibres((H, W), 80) / 0.022) ** 2))[..., None]
    colour = colour * (1 - 0.028 * veins)
    out = np.dstack([colour, alpha])
    Image.fromarray(np.uint8(out.clip(0, 1) * 255), "RGBA").save(OUT / "parchment.png", optimize=True)
    print("parchment", (OUT / "parchment.png").stat().st_size)


OUT.mkdir(exist_ok=True)
title()
parchment()
