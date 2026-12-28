"""Writes `shapes/buildings.bin`: what of every building stands at walking height, for who walks through a village.

    python crates/flanders-bevy/tools/building-shapes.py <folder with the asset pack>

For every kind and tier the model is cut between knee and head height, on squares of 0.1. Rooms that nobody can get into
are filled up. Below the knee it notes how high a pavement or a step lies above the building's foot. What can be added to a
building (benches, barrels, a porch) has a shape of its own. Run it again when the building models change.

The file: "FLSH" and how many shapes follow (u16). Each shape: the kind, the tier, what was added (0 for the building itself, else its option bit + 1; u8 each), half its width and depth in
squares (u16 each), how many runs it has (u32), and the runs: a value (u8) and for how many squares it goes on (u16), row
after row, x fastest. The value is 255 for solid, else the height of the floor in twentieths. All little endian.
"""

import json
import struct
import sys
from pathlib import Path

import numpy as np

LOW, HIGH = 0.45, 1.72
CELL = 0.1
REACH = 340  # squares to each side of the middle at most
ROOM = 0.26  # what a walker keeps clear (`HOUSE_ROOM` in close_camera.rs)
# Walls, gates, bridges, water, roads and ground works are walked on or barred by other rules.
OTHERS = {2, 21, 22, 23, 24, 32, 33, 34, 37, 38}
CROPS = {30}  # beds of small plants, which nobody has to walk round

TYPES = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDE = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def load(path):
    data = path.read_bytes()
    size = struct.unpack("<I", data[12:16])[0]
    return json.loads(data[20 : 20 + size]), memoryview(data)[20 + size + 8 :]


def accessor(doc, data, index):
    entry = doc["accessors"][index]
    view = doc["bufferViews"][entry["bufferView"]]
    kind, width = np.dtype(TYPES[entry["componentType"]]), WIDE[entry["type"]]
    start = view.get("byteOffset", 0) + entry.get("byteOffset", 0)
    stride = view.get("byteStride") or kind.itemsize * width
    rows = np.ndarray((entry["count"], width), kind, data, start, (stride, kind.itemsize))
    return rows / np.iinfo(kind).max if entry.get("normalized") else rows


def placed(node):
    if "matrix" in node:
        return np.array(node["matrix"]).reshape(4, 4).T
    x, y, z, w = node.get("rotation", [0, 0, 0, 1])
    turn = np.array(
        [
            [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
        ]
    )
    all_ = np.eye(4)
    all_[:3, :3] = turn * np.array(node.get("scale", [1, 1, 1]))
    all_[:3, 3] = node.get("translation", [0, 0, 0])
    return all_


def triangles(doc, data, scene):
    out = []

    def go(index, matrix):
        node = doc["nodes"][index]
        matrix = matrix @ placed(node)
        if "mesh" in node:
            for part in doc["meshes"][node["mesh"]]["primitives"]:
                at = accessor(doc, data, part["attributes"]["POSITION"]).astype("f8") @ matrix[:3, :3].T + matrix[:3, 3]
                order = accessor(doc, data, part["indices"]).reshape(-1, 3) if "indices" in part else np.arange(len(at)).reshape(-1, 3)
                out.append(at[order.astype("i8")])
        for child in node.get("children", []):
            go(child, matrix)

    for index in scene["nodes"]:
        go(index, np.eye(4))
    return np.concatenate(out)


def points(tris, low, high):
    """Points on the triangles between two heights, closer together than a square."""
    found = []
    while len(tris):
        height = tris[:, :, 1]
        tris = tris[(height.max(1) > low) & (height.min(1) < high)]
        edges = np.linalg.norm(tris - np.roll(tris, -1, 1), axis=2)
        long = edges.max(1) > CELL * 0.9
        small = tris[~long]
        found += [small.mean(1), small.reshape(-1, 3)]
        tris, first = tris[long], edges[long].argmax(1)
        rows = np.arange(len(tris))
        a, b, c = (tris[rows, (first + k) % 3] for k in range(3))
        middle = (a + b) / 2
        tris = np.concatenate([np.stack([a, middle, c], 1), np.stack([middle, b, c], 1)])
    at = np.concatenate(found) if found else np.zeros((0, 3))
    at = at[(at[:, 1] > low) & (at[:, 1] < high)]
    cell = np.floor(at[:, [0, 2]] / CELL).astype(int) + REACH
    inside = ((cell >= 0) & (cell < 2 * REACH)).all(1)
    return cell[inside], at[inside, 1]


def shifted(grid, dx, dz):
    out = np.zeros_like(grid)
    n = len(grid)
    out[max(dx, 0) : n + min(dx, 0), max(dz, 0) : n + min(dz, 0)] = grid[max(-dx, 0) : n + min(-dx, 0), max(-dz, 0) : n + min(-dz, 0)]
    return out


def grown(grid, by):
    """Every square whose middle is nearer than this to that of a set one."""
    out, cells = grid.copy(), int(by / CELL) + 1
    for dx in range(-cells, cells + 1):
        for dz in range(-cells, cells + 1):
            if 0 < np.hypot(dx, dz) * CELL <= by:
                out |= shifted(grid, dx, dz)
    return out


def flooded(free):
    """The free squares that can be reached from the rim."""
    seen = np.zeros_like(free)
    seen[[0, -1], :] = free[[0, -1], :]
    seen[:, [0, -1]] |= free[:, [0, -1]]
    while True:
        before = seen.sum()
        for axis in (0, 1):  # (sweeps to and fro, so that long ways take few rounds)
            for order in (1, -1):
                a = np.moveaxis(seen, axis, 0)[::order]
                f = np.moveaxis(free, axis, 0)[::order]
                for k in range(1, len(a)):
                    a[k] |= a[k - 1] & f[k]
        if seen.sum() == before:
            return seen


def without_crumbs(grid, least):
    """Drops what is smaller than this many squares across, however it lies."""
    kept, near = np.zeros_like(grid), grown(grid, 0.15)
    left = near.copy()
    while left.any():
        i, k = np.argwhere(left)[0]
        part = np.zeros_like(grid)
        part[i, k] = True
        while True:
            more = grown(part, CELL) & left
            if (more == part).all():
                break
            part = more
        left &= ~part
        rows, columns = np.where(part)
        if max(np.ptp(rows), np.ptp(columns)) >= least:
            kept |= part & grid
    return kept


def shape(tris, kind):
    cell, _ = points(tris, LOW, HIGH)
    solid = np.zeros((2 * REACH, 2 * REACH), bool)
    solid[cell[:, 0], cell[:, 1]] = True
    if kind in CROPS:
        solid = without_crumbs(solid, 12)
    open_ = flooded(~grown(solid, ROOM + CELL / 2))
    solid |= ~grown(open_, ROOM + CELL)
    floor = np.zeros(solid.shape, "f8")
    cell, height = points(tris, 0.05, LOW)
    np.maximum.at(floor, (cell[:, 0], cell[:, 1]), height)
    floor[~grown(open_, CELL)] = 0
    return solid, np.round(floor * 20).astype("u1")


def packed(kind, tier, added, solid, floor):
    grid = np.where(solid, 255, floor).astype("u1").T  # (a row for each z, x runs along it)
    used = np.argwhere(grid)
    if not len(used):
        return b""
    half_z, half_x = np.max(np.maximum(used + 1 - REACH, REACH - used), axis=0)
    cells = grid[REACH - half_z : REACH + half_z, REACH - half_x : REACH + half_x].reshape(-1)
    starts = np.insert(np.flatnonzero(np.diff(cells)) + 1, 0, 0)
    out, count = bytearray(), 0
    for start, end in zip(starts, np.append(starts[1:], len(cells))):
        while start < end:
            long = min(end - start, 65535)
            out += struct.pack("<BH", cells[start], long)
            start, count = start + long, count + 1
    return struct.pack("<BBBHHI", kind, tier, added, half_x, half_z, count) + out


def main():
    folder = Path(sys.argv[1])
    shapes = {}
    for file, tail in (("flanders-buildings.glb", "-kit-1"), ("flanders-models.glb", "")):
        doc, data = load(folder / file)
        for scene in doc["scenes"]:
            parts = scene.get("name", "").split("-")
            if parts[-1] == "lod" or parts[0] not in ("building", "extra") or not scene["name"].endswith(tail):
                continue
            numbers = [int(part) for part in parts[1:] if part.isdigit()]
            if parts[0] == "extra":
                if len(numbers) < 3:
                    continue  # (the same thing beside another one)
                key = numbers[0], numbers[1], numbers[2] + 1
            else:
                key = numbers[0], numbers[1], 0
                # (as built first: no options, not damaged)
                if numbers[2] or numbers[4]:
                    continue
            if key[0] not in OTHERS and key not in shapes:
                shapes[key] = shape(triangles(doc, data, scene), key[0])
    target = Path(__file__).parent.parent / "shapes" / "buildings.bin"
    target.parent.mkdir(exist_ok=True)
    parts = [part for part in (packed(*key, *shapes[key]) for key in sorted(shapes)) if part]
    target.write_bytes(b"FLSH" + struct.pack("<H", len(parts)) + b"".join(parts))
    print(f"{len(parts)} shapes, {target.stat().st_size} bytes: {target}")


if __name__ == "__main__":
    main()
