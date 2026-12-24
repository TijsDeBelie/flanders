"""Makes `src/title/masks.png`: what moves and what glows in the painting behind the title (`loading-cover.jpg`).

The picture holds two maps under each other, each 640 x 360:
  above: R how far leaves and reeds sway, G water, B open sky, A how near it is (for the pointer's parallax)
  below: R the window panes, G their glow on the wall, B when a window lights while a village loads

Run it from this folder after changing the painting: `python title-masks.py`.
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
COVER = HERE / "../src/graphics/loading-cover.jpg"
OUT = HERE / "../src/title/masks.png"
W, H = 1600, 900
SMALL = (640, 360)

cover = Image.open(COVER).convert("RGB")
assert cover.size == (W, H)
rgb = np.asarray(cover, np.float32) / 255
luma = rgb @ np.array([0.2126, 0.7152, 0.0722], np.float32)
yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)


def poly(*shapes):
    image = Image.new("L", (W, H), 0)
    draw = ImageDraw.Draw(image)
    for shape in shapes:
        draw.polygon(shape, fill=255)
    return np.asarray(image, np.float32) / 255


def blur(a, r):
    return np.asarray(Image.fromarray(np.uint8(a.clip(0, 1) * 255)).filter(ImageFilter.GaussianBlur(r)), np.float32) / 255


def shrink(a, r):
    return np.asarray(Image.fromarray(np.uint8(a.clip(0, 1) * 255)).filter(ImageFilter.MinFilter(r)), np.float32) / 255


def step(a, lo, hi):
    t = ((a - lo) / (hi - lo)).clip(0, 1)
    return t * t * (3 - 2 * t)


# Sky: bright enough, above the roofs. Shrunk a little, so clouds drifting past an edge never drag a roof along.
above = poly([(225, 0), (225, 70), (250, 98), (313, 66), (345, 105), (500, 60), (600, 100), (660, 118), (840, 135),
              (905, 150), (908, 110), (932, 40), (955, 110), (958, 180), (1030, 182), (1045, 150), (1190, 205),
              (1450, 212), (1600, 212), (1600, 0)])
sky = blur(shrink(above * step(blur(luma, 2), 0.47, 0.56), 7), 5)

# Water: the river from under the bridge to the far bend, less the reeds in front of it.
river = poly(
    [(556, 366), (700, 372), (740, 360), (830, 372), (1000, 388), (1090, 384), (1220, 372), (1290, 346), (1345, 330),
     (1290, 316), (1170, 308), (1250, 302), (1400, 311), (1448, 324), (1432, 341), (1384, 350), (1330, 362), (1262, 384),
     (1200, 398), (1128, 402), (1070, 402), (1050, 440), (1130, 452), (1270, 454), (1380, 486), (1420, 500), (1600, 505),
     (1600, 540), (1420, 556), (1310, 546), (1235, 526), (1140, 504), (1050, 480), (950, 462), (800, 446), (640, 436),
     (570, 424)])
water = blur(river, 4)

# Sway: the oak's leaves (orange against the sky), the reeds from their feet up, trees and the grass on the near bank.
orange = step(blur(rgb[..., 0] - rgb[..., 2], 2), 0.16, 0.34)
oak = blur(orange * poly([(0, 0), (715, 0), (640, 60), (600, 110), (500, 165), (430, 160), (330, 130), (230, 150),
                          (215, 290), (110, 300), (150, 120), (0, 120)]), 5)
reeds = poly([(1120, 420), (1190, 385), (1300, 352), (1450, 330), (1600, 326), (1600, 508), (1400, 500), (1290, 460),
              (1120, 450)]) * ((505 - yy) / 160).clip(0, 1)
crowns = sum(poly(shape) * power for shape, power in [
    ([(800, 300), (800, 200), (850, 172), (905, 200), (920, 240), (900, 300)], 0.35),
    ([(905, 250), (960, 252), (975, 330), (900, 330)], 0.35),
    ([(1050, 300), (1065, 240), (1105, 222), (1145, 250), (1145, 300)], 0.35),
    ([(1448, 270), (1455, 180), (1500, 140), (1570, 150), (1595, 200), (1560, 290), (1500, 280)], 0.5),
    ([(665, 160), (680, 60), (720, 45), (780, 90), (785, 150)], 0.25),
    ([(430, 280), (440, 180), (480, 165), (505, 210), (500, 275)], 0.4),
])
verge = poly([(560, 440), (800, 452), (1000, 478), (1300, 552), (1290, 575), (1000, 530), (700, 490), (560, 470)]) * 0.45
sway = blur((oak + blur(reeds, 6) + blur(crowns, 8) + blur(verge, 8)).clip(0, 1), 3)

# Near and far: the ground comes closer from the horizon down; the oak and its branches hang in front.
near = step(yy, 285, 900) * 0.95
near = np.maximum(near, poly([(150, 330), (150, 60), (330, 70), (650, 130), (650, 280), (390, 300)]) * 0.26)
near = np.maximum(near, poly([(365, 385), (365, 305), (600, 265), (860, 310), (860, 385)]) * 0.34)
near = np.maximum(near, poly([(0, 0), (715, 0), (600, 100), (470, 150), (230, 120), (150, 330), (0, 420)]) * 0.62)
near = blur(near, 26)

# Windows: left, top, right, bottom, and the share of the loading at which someone lights a candle there.
WINDOWS = [
    (296, 184, 328, 218, 0.00), (293, 257, 319, 294, 0.10), (204, 252, 218, 273, 0.62), (351, 227, 362, 250, 0.30),
    (363, 265, 374, 293, 0.18), (382, 271, 388, 293, 0.74), (416, 222, 427, 244, 0.42), (403, 257, 417, 286, 0.06),
    (526, 187, 540, 211, 0.54), (511, 230, 527, 259, 0.14), (542, 232, 556, 261, 0.36), (621, 210, 633, 229, 0.66),
    (615, 249, 631, 269, 0.22), (703, 254, 713, 273, 0.48), (1032, 265, 1040, 276, 0.58), (1026, 281, 1033, 292, 0.26),
    (1039, 281, 1045, 292, 0.80), (972, 282, 977, 292, 0.70), (982, 281, 989, 294, 0.40), (959, 217, 968, 239, 0.84),
    (978, 217, 988, 243, 0.88), (1000, 217, 1008, 243, 0.92), (1021, 216, 1029, 244, 0.96), (1134, 279, 1138, 288, 0.50),
    (1148, 279, 1153, 289, 0.76), (1336, 263, 1340, 272, 0.60), (1351, 264, 1355, 272, 0.86),
]
panes = np.zeros((H, W), np.float32)
halo = np.zeros((H, W), np.float32)
order = np.zeros((H, W), np.float32)
for left, top, right, bottom, when in WINDOWS:
    panes[top:bottom, left:right] = 1
    cx, cy, size = (left + right) / 2, (top + bottom) / 2, max(right - left, bottom - top)
    distance = np.hypot((xx - cx) / size, (yy - cy) / size)
    fall = np.exp(-(distance * 0.95) ** 2) * min(size / 26, 1)
    order = np.where(fall > halo, when, order)
    halo = np.maximum(halo, fall)
panes = blur(panes, 1)


def small(a):
    return np.uint8((np.asarray(Image.fromarray(np.uint8(a.clip(0, 1) * 255)).resize(SMALL, Image.BOX), np.float32)))


upper = np.dstack([small(sway), small(water), small(sky), small(near)])
nearest = np.uint8(np.asarray(Image.fromarray(np.uint8(order * 255)).resize(SMALL, Image.NEAREST)))
lower = np.dstack([small(panes), small(halo), nearest, np.full(SMALL[::-1], 255, np.uint8)])
OUT.parent.mkdir(exist_ok=True)
Image.fromarray(np.vstack([upper, lower]), "RGBA").save(OUT, optimize=True)
print(OUT, OUT.stat().st_size)
