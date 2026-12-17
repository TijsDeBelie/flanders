"""Bake an evolving soft smoke puff to a 4 by 4 sprite atlas in Blender."""
import math
from pathlib import Path
import sys
import bpy
from mathutils import Vector, noise

if "--" not in sys.argv:
    raise SystemExit("usage: blender -b -t 2 -P bake-smoke.py -- path/to/smoke.png")
output = Path(sys.argv[sys.argv.index("--") + 1])
output.parent.mkdir(parents=True, exist_ok=True)
grid, tile, steps = 4, 64, 18
side = grid * tile
rgba = [0.0] * (side * side * 4)
for frame in range(grid * grid):
    age = frame / 15
    for y in range(tile):
        for x in range(tile):
            u = (x + .5) / tile * 2 - 1
            v = (y + .5) / tile * 2 - 1
            optical_depth = 0.0
            for z in range(steps):
                w = (z + .5) / steps * 2 - 1
                radius = math.sqrt(u*u + v*v + w*w)
                if radius >= .97:
                    continue
                sample = Vector((u * 2.45 + 1.7 * age, v * 3.1 - age, w * 2.55 + age * .28))
                detail = noise.fractal(sample, 1.0, 2.0, 4)
                radial = max(0.0, 1.0 - radius / .97) ** (1.55 - age * .39)
                optical_depth += radial * max(0.04, detail * .65 + .44)
            opacity = min(1.0, 1.0 - math.exp(-optical_depth * .35))
            col = x + (frame % grid) * tile
            row = y + (grid - 1 - frame // grid) * tile
            index = (row * side + col) * 4
            rgba[index:index + 4] = (opacity, opacity, opacity, 1.0)
image = bpy.data.images.new("Smoke flipbook", width=side, height=side, alpha=False)
image.colorspace_settings.name = "Non-Color"
image.pixels.foreach_set(rgba)
image.file_format = "PNG"
image.filepath_raw = str(output)
image.save()
print(f"Baked {grid*grid} smoke frames into {output}")
