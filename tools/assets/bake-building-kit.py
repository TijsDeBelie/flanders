"""Bake the common building parts used by the native model exporter."""
import math
import random
import sys
from pathlib import Path

import bpy


def clipped_box(name, bevel, seed, tint, uneven=0, facing=False):
    """A beveled solid, or just its exposed front when mounted on a wall."""
    rng = random.Random(seed)
    border = (
        (-.5 + bevel, -.5), (.5 - bevel, -.5), (.5, -.5 + bevel),
        (.5, .5 - bevel), (.5 - bevel, .5), (-.5 + bevel, .5),
        (-.5, .5 - bevel), (-.5, -.5 + bevel),
    )
    points = []
    rings = ((-.5, 0), (.5, bevel)) if facing else ((-.5, bevel), (-.5 + bevel, 0), (.5 - bevel, 0), (.5, bevel))
    for z, inset in rings:
        for x, y in border:
            dx = rng.uniform(-uneven, uneven)
            dy = rng.uniform(-uneven, uneven)
            points.append((x * (1 - 2 * inset) + dx, y * (1 - 2 * inset) + dy, z))
    end = len(points)
    faces = [tuple(range(end - 8, end))]
    if not facing:
        faces.append(tuple(reversed(range(8))))
    for layer in range(len(rings) - 1):
        for j in range(8):
            a, b = 8 * layer + j, 8 * layer + (j + 1) % 8
            faces.append((a, b, b + 8, a + 8))
    return part(name, points, faces, tint)


def part(name, points, faces, tint):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(points, [], faces)
    mesh.update()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    colors = mesh.color_attributes.new(name="Finish", type="FLOAT_COLOR", domain="CORNER")
    uv = mesh.uv_layers.new(name="Grain")
    for face in mesh.polygons:
        # Map each face on its dominant plane so the grain stays aligned with the part.
        normal = face.normal
        axis = max(range(3), key=lambda i: abs(normal[i]))
        u, v = [k for k in range(3) if k != axis]
        shade = 0.91 + 0.07 * normal.z + 0.02 * normal.y
        for index in face.loop_indices:
            vertex = mesh.vertices[mesh.loops[index].vertex_index]
            uv.data[index].uv = (vertex.co[u] + .5, vertex.co[v] + .5)
            colors.data[index].color = (*(max(.0, min(1., c * shade)) for c in tint), 1.)
    return obj


def curved_tile(name, ridge=False):
    """An overlapping pan with a rolled edge, or a half-round ridge cap."""
    steps = 8 if ridge else 5
    points = []
    for y, taper in ((-.5, 1.), (.5, .87)):
        for step in range(steps + 1):
            x = step / steps - .5
            angle = x * math.pi
            z = .5 * math.cos(angle) if ridge else .27 * math.cos(angle * 2)
            points.append((x * taper, y, z))
    faces = [(j, j + 1, j + steps + 2, j + steps + 1) for j in range(steps)]
    return part(name, points, faces, (.91, .86, .8))


def main(output):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    for variant, tone in enumerate((.76, .86, .95, 1.0)):
        clipped_box(f"ashlar-{variant}", .12, variant, (tone, tone * .98, tone * .94), .035, facing=True)
    clipped_box("timber", .06, 3, (.93, .88, .8), .01)
    clipped_box("daub", .045, 4, (.97, .94, .88), .012, facing=True)
    clipped_box("shingle", .045, 5, (.94, .94, .94), .022, facing=True)
    clipped_box("thatch", .13, 6, (.96, .91, .8), .04, facing=True)
    clipped_box("iron", .16, 7, (.65, .66, .64))
    clipped_box("glass", .025, 8, (.95, .97, .98))
    curved_tile("tile")
    curved_tile("ridge", ridge=True)
    # A vertex-color material makes Blender include the finish attribute in glTF.
    # The assembler replaces this material with the game's shared textured families.
    material = bpy.data.materials.new("Kit finish")
    material.use_nodes = True
    nodes = material.node_tree.nodes
    color = nodes.new("ShaderNodeVertexColor")
    color.layer_name = "Finish"
    material.node_tree.links.new(color.outputs["Color"], nodes.get("Principled BSDF").inputs["Base Color"])
    for obj in bpy.context.scene.objects:
        obj.data.materials.append(material)
    output.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=str(output), export_format="GLB", export_yup=False,
    )


if __name__ == "__main__":
    main(Path(sys.argv[sys.argv.index("--") + 1]).resolve())
