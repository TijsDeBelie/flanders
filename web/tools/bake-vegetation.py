"""Bake the native tree mesh library with Blender 4.3 or later."""

import argparse
import math
from pathlib import Path
import random
import sys

import bpy
from mathutils import Vector
import numpy as np

STYLES = {
    "oak": (4.6, 2.25, 0.62, (0.25, 0.40, 0.075), (0.20, 0.12, 0.064)),
    "beech": (5.6, 1.74, 0.71, (0.31, 0.48, 0.12), (0.36, 0.31, 0.25)),
    "birch": (5.2, 1.60, 0.72, (0.39, 0.53, 0.15), (0.66, 0.62, 0.53)),
    "willow": (3.9, 2.32, 0.45, (0.34, 0.48, 0.21), (0.27, 0.20, 0.13)),
}


class TreeMesh:
    def __init__(self):
        self.vertices = []
        self.faces = []
        self.colors = []

    def face(self, coords, color):
        start = len(self.vertices)
        self.vertices.extend(coords)
        self.colors.extend([color] * len(coords))
        self.faces.append(tuple(range(start, len(self.vertices))))

    def tube(self, base, tip, lower, upper, sides, bark):
        normal = (tip - base).normalized()
        axis = normal.cross(Vector((0, 1, 0))).normalized()
        across = normal.cross(axis)
        points = [
            axis * math.cos(i * math.tau / sides) + across * math.sin(i * math.tau / sides)
            for i in range(sides)
        ]
        for left, right in zip(points, points[1:] + points[:1]):
            shade = 0.80 + 0.22 * (left.x * 0.5 + 0.5)
            self.face([base + left * lower, base + right * lower,
                       tip + right * upper, tip + left * upper],
                      tuple(channel * shade for channel in bark))

    def leaf(self, at, direction, length, width, color):
        axis = direction.normalized() * length
        across = direction.cross(Vector((0, 0, 1))).normalized() * width
        self.face([at - axis, at - axis * 0.15 + across, at + axis,
                   at - axis * 0.15 - across], color)

    def object(self, name, material):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.vertices, [], self.faces)
        mesh.update()
        colors = mesh.color_attributes.new(name="Tint", type="FLOAT_COLOR", domain="POINT")
        for vertex, color in zip(colors.data, self.colors):
            vertex.color = (*color, 1.0)
        mesh.materials.append(material)
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.collection.objects.link(obj)
        return obj


def broadleaf(species, level, material, leafy=True):
    height, radius, crown, foliage, bark = STYLES[species]
    rng = random.Random(4200 + list(STYLES).index(species))
    tree = TreeMesh()
    sides = [8, 6, 5][level]
    segments = [6, 5, 4][level]
    trunk = [Vector((0.16 * (i / segments) ** 2, 0.05 * i, i / segments * height))
             for i in range(segments + 1)]
    for i, (start, end) in enumerate(zip(trunk, trunk[1:])):
        r = (0.16 if species == "birch" else 0.24) * (1.0 - i / (segments + 0.5))
        band = 0.62 if species == "birch" and i % 2 == 1 else 1.0
        tree.tube(start, end, r, r * 0.77, sides, tuple(c * band for c in bark))
    for branch in range([22, 14, 8][level]):
        angle = branch * 2.399963 + rng.uniform(-0.15, 0.15)
        axis = Vector((math.cos(angle), math.sin(angle), 0))
        z = rng.uniform(crown - 0.13, 0.92)
        origin = Vector((0.10 * z, 0.14 * z, z * height))
        spread = radius * (1.0 - ((z - crown) / max(0.45, 1.0 - crown)) ** 2 * 0.68)
        tip = origin + axis * (spread * rng.uniform(0.60, 1.0)) + Vector((0, 0, rng.uniform(0.2, 0.7)))
        elbow = origin.lerp(tip, 0.48) + (Vector((0, 0, 0.12)) if species == "willow" else Vector())
        tree.tube(origin, elbow, 0.06, 0.034, sides, bark)
        tree.tube(elbow, tip, 0.035, 0.009, sides, bark)
        if not leafy:
            continue
        leaf_rng = random.Random(4200 + branch)
        for _ in range([30, 17, 7][level]):
            offset = Vector((leaf_rng.uniform(-0.75, 0.75), leaf_rng.uniform(-0.75, 0.75),
                             leaf_rng.uniform(-0.56 if species == "willow" else -0.3, 0.49)))
            anchor = elbow.lerp(tip, leaf_rng.uniform(0.40, 1.05)) + offset
            axis = Vector((leaf_rng.uniform(-1, 1), leaf_rng.uniform(-1, 1),
                           leaf_rng.uniform(-1.6, -0.2) if species == "willow" else leaf_rng.uniform(-0.8, 0.8)))
            shade = leaf_rng.uniform(0.68, 1.12)
            # Broader cards at lower LODs preserve the crown as small leaves disappear.
            length = leaf_rng.uniform(0.15, 0.32) * (1.0, 1.42, 1.85)[level]
            width = length * (0.42 if species == "willow" else 0.77)
            tree.leaf(anchor, axis, length, width, tuple(c * shade for c in foliage))
    return tree.object("tree", material)


def scanned_conifer(path, kind, material):
    old = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(path))
    models = [obj for obj in bpy.data.objects if obj not in old and obj.type == "MESH"]
    source = sorted(models, key=lambda obj: obj.name)[0]
    bpy.context.view_layer.objects.active = source
    bpy.ops.object.select_all(action="DESELECT")
    source.select_set(True)
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    lo = Vector(tuple(min(vertex.co[i] for vertex in source.data.vertices) for i in range(3)))
    hi = Vector(tuple(max(vertex.co[i] for vertex in source.data.vertices) for i in range(3)))
    pivot = Vector(((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z))
    for vertex in source.data.vertices:
        vertex.co = (vertex.co - pivot) * ((5.5 if kind == 0 else 5.1) / (hi.z - lo.z))
    for level, faces in enumerate((13_000, 4_000, 1_050)):
        tree = source.copy()
        tree.data = source.data.copy()
        bpy.context.collection.objects.link(tree)
        bpy.context.view_layer.objects.active = tree
        bpy.ops.object.select_all(action="DESELECT")
        tree.select_set(True)
        simplify = tree.modifiers.new(name="Tree LOD", type="DECIMATE")
        simplify.ratio = min(faces / len(tree.data.polygons), 1.0)
        bpy.ops.object.modifier_apply(modifier=simplify.name)
        for attribute in list(tree.data.color_attributes):
            tree.data.color_attributes.remove(attribute)
        colors = tree.data.color_attributes.new(name="Tint", type="FLOAT_COLOR", domain="CORNER")
        for face in tree.data.polygons:
            needles = "twig" in tree.data.materials[face.material_index].name.lower()
            palette = ((0.15, 0.31, 0.07) if kind == 0 else (0.21, 0.36, 0.11)) if needles else (0.27, 0.17, 0.09)
            for loop in face.loop_indices:
                colors.data[loop].color = (*palette, 1.0)
            face.material_index = 0
        tree.data.materials.clear()
        tree.data.materials.append(material)
        tree.name = f"native-tree-{kind}-{level}"
        tree.data.name = tree.name
    for model in models:
        bpy.data.objects.remove(model, do_unlink=True)


def octahedral_direction(x, y):
    z = 1.0 - abs(x) - abs(y)
    if z < 0.0:
        x, y = math.copysign(1.0 - abs(y), x), math.copysign(1.0 - abs(x), y)
    return Vector((x, y, z)).normalized()


def bake_impostor(source, name):
    mesh = source.data
    mesh.calc_loop_triangles()
    vertices = np.asarray([tuple(vertex.co) for vertex in mesh.vertices], dtype=np.float32)
    triangles = mesh.loop_triangles
    positions = np.asarray([tuple(triangle.vertices) for triangle in triangles], dtype=np.int32)
    loops = np.asarray([tuple(triangle.loops) for triangle in triangles], dtype=np.int32)
    tint = mesh.color_attributes["Tint"]
    colors = np.asarray([tuple(sample.color) for sample in tint.data], dtype=np.float32)
    face_colors = colors[loops if tint.domain == "CORNER" else positions].mean(axis=1)
    normals = np.asarray([tuple(triangle.normal) for triangle in triangles], dtype=np.float32)
    face_colors[:, :3] *= (0.86 + np.abs(normals @ np.array((0.3, -0.5, 0.81))) * 0.21)[:, None]
    middle = float((vertices[:, 2].min() + vertices[:, 2].max()) * 0.5)
    vertices[:, 2] -= middle
    span = float(np.linalg.norm(vertices, axis=1).max() * 2.12)
    frames, side = 4, 80
    atlas = np.zeros((frames * side, frames * side, 4), dtype=np.float32)
    for row in range(frames):
        for column in range(frames):
            toward = octahedral_direction((column + 0.5) * 2 / frames - 1, (row + 0.5) * 2 / frames - 1)
            right = Vector((0, 0, 1)).cross(toward).normalized()
            up = toward.cross(right)
            image = atlas[row * side:(row + 1) * side, column * side:(column + 1) * side]
            depth = np.full((side, side), -np.inf, dtype=np.float32)
            points = np.column_stack((vertices @ right, vertices @ up)) * (side / span) + side / 2
            heights = vertices @ toward
            for corner, color in zip(positions, face_colors):
                a, b, c = points[corner]
                vectors = np.array((b - a, c - a))
                determinant = vectors[0, 0] * vectors[1, 1] - vectors[0, 1] * vectors[1, 0]
                if abs(determinant) < 0.001:
                    continue
                first = np.maximum(0, np.minimum(np.minimum(a, b), c).astype(np.int32))
                last = np.minimum(side, np.ceil(np.maximum(np.maximum(a, b), c)).astype(np.int32))
                if np.any(last <= first):
                    continue
                x, y = np.meshgrid(np.arange(first[0], last[0]) + 0.5,
                                   np.arange(first[1], last[1]) + 0.5)
                ux = ((x - a[0]) * vectors[1, 1] - (y - a[1]) * vectors[1, 0]) / determinant
                uy = ((y - a[1]) * vectors[0, 0] - (x - a[0]) * vectors[0, 1]) / determinant
                z0, z1, z2 = heights[corner]
                z = z0 + ux * (z1 - z0) + uy * (z2 - z0)
                clip = (slice(first[1], last[1]), slice(first[0], last[0]))
                visible = (ux >= 0.0) & (uy >= 0.0) & (ux + uy <= 1.0) & (z > depth[clip])
                depth[clip][visible] = z[visible]
                image[clip][visible] = color

    image = bpy.data.images.new(name, width=frames * side, height=frames * side, alpha=True)
    image.pixels.foreach_set(atlas.ravel())
    image.pack()
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    nodes = material.node_tree.nodes
    sample = nodes.new("ShaderNodeTexImage")
    sample.image = image
    shader = nodes.get("Principled BSDF")
    material.node_tree.links.new(sample.outputs["Color"], shader.inputs["Base Color"])
    material.node_tree.links.new(sample.outputs["Alpha"], shader.inputs["Alpha"])
    half = span * 0.5
    geometry = TreeMesh()
    geometry.face([(-half, 0, middle - half), (half, 0, middle - half),
                   (half, 0, middle + half), (-half, 0, middle + half)], (1, 1, 1))
    card = geometry.object(name, material)
    uv = card.data.uv_layers.new(name="UVMap")
    for corner, point in zip(uv.data, ((0, 0), (1, 0), (1, 1), (0, 1))):
        corner.uv = point


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("sources", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:])
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    material = bpy.data.materials.new(name="Native tree vertex colour")
    material.use_nodes = True
    nodes = material.node_tree.nodes
    vertex_color = nodes.new("ShaderNodeVertexColor")
    vertex_color.layer_name = "Tint"
    shader = nodes.get("Principled BSDF")
    shader.inputs["Roughness"].default_value = 0.85
    material.node_tree.links.new(vertex_color.outputs["Color"], shader.inputs["Base Color"])
    for kind, asset in enumerate(("fir_sapling", "pine_sapling_small")):
        scanned_conifer(args.sources / asset / "model.gltf", kind, material)
    for kind, species in enumerate(STYLES, start=2):
        for level in range(3):
            for suffix in ("", "-winter"):
                tree = broadleaf(species, level, material, leafy=not suffix)
                tree.name = f"native-tree-{kind}-{level}{suffix}"
                tree.data.name = tree.name
    for kind in range(6):
        for suffix in ("", "-winter") if kind >= 2 else ("",):
            source = bpy.data.objects[f"native-tree-{kind}-1{suffix}"]
            bake_impostor(source, f"native-tree-{kind}-3{suffix}")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.export_scene.gltf(filepath=str(args.output), export_format="GLB")


if __name__ == "__main__":
    main()
