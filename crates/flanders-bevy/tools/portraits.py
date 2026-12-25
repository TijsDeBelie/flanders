"""Cuts the pictures of the buildings for the upgrade page.

First let the game take them, in a village of its own (a few minutes):

    FLANDERS_PORTRAITS=<folder> flanders-bevy --village 0 --live --mute --graphics high --window 1600 1000 --panel portraits

then:

    python crates/flanders-bevy/tools/portraits.py <folder>

It writes one sheet per kind, its tiers side by side, to assets/portraits in this crate, one sheet
with a small picture of every kind for the build list, and the list that building_pictures.rs
includes. Needs Pillow.
"""

import re
import sys
from pathlib import Path

from PIL import Image, ImageEnhance

CRATE = Path(__file__).resolve().parent.parent
SIZE = (288, 192)
# The small pictures, and how many stand in a row.
SMALL = (120, 80)
ACROSS = 8
# The part of the window that a picture shows, as a share of its height.
SHARE = 0.62


def cut(path):
    image = Image.open(path).convert("RGB")
    width, height = image.size
    high = height * SHARE
    wide = high * SIZE[0] / SIZE[1]
    left, top = (width - wide) / 2, (height - high) / 2
    picture = image.resize(SIZE, Image.LANCZOS, (left, top, left + wide, top + high))
    # The haze of the open land greys them a little. All get the same treatment, so that the tiers of
    # a building look alike beside each other.
    return ImageEnhance.Color(ImageEnhance.Contrast(picture).enhance(1.18)).enhance(1.12)


def main():
    kinds = {}
    for path in Path(sys.argv[1]).glob("*.png"):
        name = re.fullmatch(r"(\d+)-(\d+)\.png", path.name)
        if name:
            kinds.setdefault(int(name[1]), {})[int(name[2])] = path
    target = CRATE / "assets" / "portraits"
    target.mkdir(parents=True, exist_ok=True)
    for kind, tiers in sorted(kinds.items()):
        if sorted(tiers) != list(range(len(tiers))):
            sys.exit(f"kind {kind}: a tier is missing, there are only {sorted(tiers)}")
        sheet = Image.new("RGB", (SIZE[0] * len(tiers), SIZE[1]))
        for tier, path in tiers.items():
            sheet.paste(cut(path), (tier * SIZE[0], 0))
        sheet.save(target / f"{kind}.jpg", quality=84, optimize=True, progressive=False)
    there = sorted(int(path.stem) for path in target.glob("*.jpg") if path.stem.isdigit())
    small = Image.new("RGB", (SMALL[0] * ACROSS, SMALL[1] * -(-len(there) // ACROSS)))
    for place, kind in enumerate(there):
        first = Image.open(target / f"{kind}.jpg").crop((0, 0, *SIZE)).resize(SMALL, Image.LANCZOS)
        small.paste(first, (place % ACROSS * SMALL[0], place // ACROSS * SMALL[1]))
    small.save(target / "small.jpg", quality=86, optimize=True, progressive=False)
    lines = [f'    ({kind}, include_bytes!("../assets/portraits/{kind}.jpg")),' for kind in there]
    text = "// Written by tools/portraits.py.\nconst SHEETS: &[(u8, &[u8])] = &[\n" + "\n".join(lines) + "\n];\n"
    text += 'const SMALL: &[u8] = include_bytes!("../assets/portraits/small.jpg");\n'
    (CRATE / "src" / "building_pictures_list.rs").write_text(text, encoding="utf8", newline="\n")
    size = sum(path.stat().st_size for path in target.glob("*.jpg"))
    print(f"{len(there)} sheets, {size / 1e6:.1f} MB")


main()
