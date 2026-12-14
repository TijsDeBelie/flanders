"""Build original weighted figures and a shared animation library in Blender."""

from array import array
import math
import sys
from pathlib import Path

import bpy


JOINTS = {
    "pelvis": (None, (0, .8, 0)),
    "torso": (None, (0, .8, 0)),
    "head": ("torso", (0, 1.42, 0)),
}
for side, sign in (("l", 1), ("r", -1)):
    JOINTS[f"thigh-{side}"] = ("pelvis", (sign * .11, .8, 0))
    JOINTS[f"shin-{side}"] = (f"thigh-{side}", (sign * .11, .4, 0))
    JOINTS[f"arm-{side}"] = ("torso", (sign * .29, 1.36, 0))
    JOINTS[f"fore-{side}"] = (f"arm-{side}", (sign * .29, 1.07, 0))

SURFACES = ("linen", "hose", "skin", "leather", "hair", "eyes")
COLORS = ((.41, .24, .12, 1), (.19, .16, .13, 1), (.70, .44, .30, 1),
          (.19, .092, .047, 1), (.19, .10, .055, 1), (.087, .054, .038, 1))


def blender(point):
    x, y, z = point
    return x, -z, y


class FigureMesh:
    def __init__(self):
        self.vertices = []
        self.faces = []
        self.groups = []
        self.weights = []
        self.uv = []

    def add_profile(self, sections, count, material):
        start = len(self.vertices)
        height = len(sections)
        for i, (x, y, z, width, depth, weights) in enumerate(sections):
            for j in range(count):
                turn = j * math.tau / count
                self.vertices.append(blender((x + width * math.cos(turn), y, z + depth * math.sin(turn))))
                self.weights.append(weights)
                self.uv.append((j / count, i / max(height - 1, 1)))
        for i in range(height - 1):
            for j in range(count):
                a = start + i * count + j
                b = start + i * count + (j + 1) % count
                self.faces.append((a, a + count, b + count, b))
                self.groups.append(material)
        self.faces.extend([
            tuple(start + j for j in range(count)),
            tuple(start + height * count - 1 - j for j in range(count)),
        ])
        self.groups.extend([material, material])

    def ellipsoid(self, centre, radii, radial, rows, material, weights):
        x, y, z = centre
        w, h, d = radii
        self.add_profile([
            (x, y + h * math.sin(a), z, max(.0001, w * math.cos(a)), max(.0001, d * math.cos(a)), weights)
            for i in range(rows + 1) for a in ((i / rows - .5) * math.pi,)
        ], radial, material)

    def make_object(self, name, armature, materials, joints=JOINTS):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.vertices, [], self.faces)
        mesh.update()
        for material in materials:
            mesh.materials.append(material)
        uv = mesh.uv_layers.new(name="Cloth grain")
        for poly, group in zip(mesh.polygons, self.groups):
            poly.material_index = group
            poly.use_smooth = len(poly.vertices) == 4
            opened = any(self.uv[i][0] == 0 for i in poly.vertices) and any(self.uv[i][0] > .75 for i in poly.vertices)
            for loop in poly.loop_indices:
                u, v = self.uv[mesh.loops[loop].vertex_index]
                uv.data[loop].uv = (1.0 if opened and u == 0 else u, v)
        figure = bpy.data.objects.new(name, mesh)
        bpy.context.collection.objects.link(figure)
        groups = {name: figure.vertex_groups.new(name=name) for name in joints}
        for i, weights in enumerate(self.weights):
            for joint, intensity in weights.items():
                groups[joint].add([i], intensity, "REPLACE")
        modifier = figure.modifiers.new("Skin", "ARMATURE")
        modifier.object = armature
        figure.parent = armature
        return figure


def rig(name="person", joints=JOINTS):
    data = bpy.data.armatures.new(f"{name} skeleton")
    obj = bpy.data.objects.new(f"{name}-rig", data)
    bpy.context.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    for name, (parent, point) in joints.items():
        bone = data.edit_bones.new(name)
        bone.head = blender(point)
        x, y, z = point
        bone.tail = blender((x, y + (.12 if name in ("pelvis", "torso", "head", "body") else -.12), z))
        if parent:
            bone.parent = data.edit_bones[parent]
    bpy.ops.object.mode_set(mode="OBJECT")
    return obj


def body(level, armature, materials):
    art = FigureMesh()
    radial, face_rows = ((24, 16), (12, 8), (6, 5))[level]
    core = {"torso": 1.0}
    hips = {"pelvis": 1.0}
    head = {"head": 1.0}
    art.add_profile([
        (0, .69, 0, .244, .146, hips),
        (0, .83, 0, .207, .134, {"pelvis": .6, "torso": .4}),
        (0, .99, 0, .193, .121, core),
        (0, 1.16, 0, .229, .143, core),
        (0, 1.32, 0, .260, .132, core),
        (0, 1.38, 0, .116, .090, core),
    ], radial, 0)
    art.add_profile([(0, y, 0, .211, .139, core) for y in (.89, .949)], radial, 3)
    art.ellipsoid((0, 1.465, 0), (.077, .105, .078), radial, max(3, face_rows // 2), 2, head)
    art.ellipsoid((0, 1.60, .013), (.117, .144, .108), radial, face_rows, 2, head)
    art.ellipsoid((0, 1.678, -.026), (.119, .091, .105), radial, max(3, face_rows // 2), 4, head)
    if level < 2:
        art.ellipsoid((0, 1.588, .121), (.024, .031, .031), radial // 2, 4, 2, head)
        for sign in (-1, 1):
            art.ellipsoid((sign * .114, 1.574, .007), (.021, .042, .025), radial // 2, 4, 2, head)
            art.ellipsoid((sign * .047, 1.626, .104), (.019, .008, .009), radial // 2, 3, 5, head)
        art.ellipsoid((0, 1.534, .101), (.034, .005, .006), radial // 2, 3, 5, head)
    for side, sign in (("l", 1), ("r", -1)):
        upper = {f"thigh-{side}": 1.0}
        lower = {f"shin-{side}": 1.0}
        knee = {f"thigh-{side}": .5, f"shin-{side}": .5}
        x = sign * .113
        art.add_profile([(x, y, 0, w, d, weights) for y, w, d, weights in (
            (.075, .068, .064, lower), (.25, .079, .071, lower),
            (.40, .078, .080, knee), (.53, .089, .091, upper),
            (.76, .105, .110, upper), (.83, .093, .10, hips),
        )], radial, 1)
        art.ellipsoid((x, .058, .047), (.076, .058, .132), radial, max(3, face_rows // 3), 3, lower)
        upper = {f"arm-{side}": 1.0}
        lower = {f"fore-{side}": 1.0}
        elbow = {f"arm-{side}": .5, f"fore-{side}": .5}
        x = sign * .29
        art.add_profile([(x, y, 0, w, d, weights) for y, w, d, weights in (
            (.823, .044, .044, lower), (.94, .054, .057, lower), (1.07, .060, .065, elbow),
            (1.24, .076, .079, upper), (1.36, .082, .084, upper), (1.41, .060, .055, core),
        )], radial, 0)
        art.ellipsoid((x, .788, .004), (.046, .068, .043), radial, max(3, face_rows // 3), 2, lower)
    art.make_object(f"person-lod-{level}", armature, materials)


def animation(armature, name, stride=0, activity=0, lean=0, quadruped=False):
    action = bpy.data.actions.new(name)
    armature.animation_data_create()
    armature.animation_data.action = action
    for frame in range(1, 26, 3):
        phase = (frame - 1) / 24 * math.tau
        for bone in armature.pose.bones:
            side = -1 if bone.name.endswith("-r") else 1
            wave = math.sin(phase) * side
            x = 0.0
            if bone.name.startswith("thigh"):
                x = stride * wave
            elif bone.name.startswith("shin"):
                x = stride * .7 * max(0, -wave)
            elif bone.name.startswith("arm"):
                x = -stride * .6 * wave + activity * (1.0 + .6 * wave) * (1 if side > 0 else .5)
            elif bone.name.startswith("fore"):
                x = -(abs(stride * wave) * .32 + activity * .5)
            elif bone.name == "torso":
                x = lean + activity * math.cos(phase) * .08
            elif bone.name.startswith("leg-"):
                leg = int(bone.name[-1])
                x = stride * math.sin(phase + math.pi * (1 if leg in (1, 2) else 0))
            elif bone.name == "head" and quadruped:
                x = activity * (.42 + math.cos(phase * 2) * .09) + stride * math.sin(phase) * .08
            bone.rotation_mode = "XYZ"
            bone.rotation_euler = (x, 0, 0)
            bone.keyframe_insert(data_path="rotation_euler", frame=frame, group=bone.name)
    armature.animation_data.action = None
    track = armature.animation_data.nla_tracks.new()
    track.name = name
    track.strips.new(name, 1, action)


ANIMALS = {
    # body centre, body radii, neck pivot, leg mounts (height, lateral and fore/aft offsets)
    "horse": ((0, 1.05, -.03), (.27, .33, .71), (0, 1.33, .52), (.88, .18, .45, -.46)),
    "ox": ((0, .98, -.02), (.32, .35, .68), (0, 1.12, .53), (.77, .19, .40, -.45)),
    "sheep": ((0, .56, -.03), (.28, .30, .49), (0, .72, .36), (.43, .14, .26, -.28)),
    "pig": ((0, .48, -.10), (.26, .28, .54), (0, .58, .34), (.42, .16, .24, -.39)),
    "chicken": ((0, .27, -.04), (.105, .13, .18), (0, .36, .12), (.20, .051, 0, 0)),
}

VAT_CLIPS = ("idle", "walk", "run", "carry", "hammer", "slash", "shoot", "reap")
VAT_FRAMES = 16


def bake_motion(output, armature):
    figure = bpy.data.objects["person-lod-2"]
    width = 1 << (len(figure.data.vertices) - 1).bit_length()
    rows = len(VAT_CLIPS) * VAT_FRAMES
    data = array("f", (0.0,)) * (width * rows * 4)
    uv = figure.data.uv_layers.new(name="Motion texel")
    for loop in figure.data.loops:
        uv.data[loop.index].uv = ((loop.vertex_index + .5) / width, .5)
    animator = armature.animation_data
    for track in animator.nla_tracks:
        track.mute = True
    scene = bpy.context.scene
    for clip, name in enumerate(VAT_CLIPS):
        animator.action = bpy.data.actions[name]
        for sample in range(VAT_FRAMES):
            time = 1 + 24 * sample / VAT_FRAMES
            scene.frame_set(int(time), subframe=time % 1)
            actor = figure.evaluated_get(bpy.context.evaluated_depsgraph_get())
            deformed = actor.to_mesh()
            row = rows - 1 - (clip * VAT_FRAMES + sample)
            for vertex in deformed.vertices:
                x, z, y = vertex.co
                index = 4 * (row * width + vertex.index)
                data[index:index + 4] = array("f", (x * .5 + .5, (y + .2) / 2.3, .5 - z * .5, 1.0))
            actor.to_mesh_clear()
    animator.action = None
    for track in animator.nla_tracks:
        track.mute = False
    scene.frame_set(1)
    image = bpy.data.images.new("Distant figure motion", width=width, height=rows, alpha=True)
    image.colorspace_settings.name = "Non-Color"
    image.pixels.foreach_set(data)
    image.filepath_raw = str(output)
    image.file_format = "PNG"
    image.save()


def animal(name, materials):
    centre, radii, neck, mounts = ANIMALS[name]
    h, x, front, back = mounts
    legs = [(side * x, h, z) for z in ([front] if name == "chicken" else [front, back]) for side in [1, -1]]
    joints = {"body": (None, (0, 0, 0)), "head": ("body", neck)}
    for i, spot in enumerate(legs):
        joints[f"leg-{i}"] = ("body", spot)
    armature = rig(name, joints)
    body_weight, head_weight = {"body": 1.0}, {"head": 1.0}
    for level, radial in enumerate((16, 10, 6)):
        mesh = FigureMesh()
        mesh.ellipsoid(centre, radii, radial, radial // 2, 0, body_weight)
        nx, ny, nz = neck
        scale = max(radii[0] * .64, .06)
        raise_head = scale * (.9 if name in ("horse", "chicken") else .23)
        mesh.ellipsoid((nx, ny + raise_head * .3, nz + .06), (scale, scale * 1.28, scale * 1.07), radial, radial // 2, 0, head_weight)
        mx, my, mz = nx, ny + raise_head, nz + scale * .78
        mesh.ellipsoid((mx, my, mz), (scale * .83, scale * .86, scale * 1.51), radial, radial // 2, 0, head_weight)
        mesh.ellipsoid((mx, my - scale * .2, mz + scale * 1.24),
                       (scale * .63, scale * .45, scale * .42), radial, 3, 3 if name != "pig" else 2, head_weight)
        for side in (-1, 1):
            mesh.ellipsoid((mx + side * scale * .58, my + scale * .73, mz - scale * .45),
                           (scale * .26, scale * .74, scale * .19), radial, 4, 0, head_weight)
            mesh.ellipsoid((mx + side * scale * .83, my + scale * .18, mz + scale * .26),
                           (scale * .14, scale * .12, scale * .15), radial, 3, 5, head_weight)
            if name == "ox":
                mesh.add_profile([
                    (mx + side * scale * .62, my + scale * .56, mz - scale * .55, scale * .2, scale * .23, head_weight),
                    (mx + side * scale * 1.16, my + scale * .92, mz - scale * .54, scale * .13, scale * .15, head_weight),
                    (mx + side * scale * 1.36, my + scale * 1.32, mz - scale * .58, .003, .005, head_weight),
                ], 6, 2)
        if name == "chicken":
            mesh.ellipsoid((0, my + scale * 1.1, mz - .024), (.026, .035, .043), radial, 4, 4, head_weight)
        for i, (x, y, z) in enumerate(legs):
            foot = {"leg-" + str(i): 1.0}
            width = max(radii[0] * (.16 if name == "chicken" else .25), .011)
            mesh.add_profile([(x, y * t, z, width * girth, width * depth, foot)
                              for t, girth, depth in ((.05, .67, .81), (.46, .71, .76), (.72, .88, 1.1), (1.04, 1.23, 1.31))], radial, 0)
            mesh.ellipsoid((x, .045, z + width * .28), (width * .84, .041, width * 1.23), radial, 3, 3, foot)
        tail_y = centre[1] + radii[1] * .68
        tail_z = -radii[2] * .85
        mesh.add_profile([
            (0, tail_y - radii[1] * .91, tail_z - radii[2] * .44, .016, .018, body_weight),
            (0, tail_y - radii[1] * .35, tail_z - radii[2] * .4, .037, .032, body_weight),
            (0, tail_y, tail_z - radii[2] * .04, .052, .050, body_weight),
        ], radial, 4)
        mesh.make_object(f"{name}-lod-{level}", armature, materials, joints)
    for suffix, stride, activity in (("idle", 0, .76), ("walk", .52, .13), ("run", .94, 0)):
        animation(armature, f"{name}-{suffix}", stride, activity, quadruped=True)


def main(output):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    materials = []
    for name, color in zip(SURFACES, COLORS):
        material = bpy.data.materials.new(name)
        material.diffuse_color = color
        materials.append(material)
    armature = rig()
    for level in range(3):
        body(level, armature, materials)
    for name, stride, activity, lean in (
        ("idle", 0, .04, 0), ("walk", .54, 0, .06), ("run", .93, 0, .18),
        ("carry", .42, .58, .08), ("hammer", 0, .96, .13), ("sow", .12, .43, .23),
        ("reap", 0, .8, .36), ("fish", 0, .32, .03), ("chop", 0, 1.08, .20),
        ("saw", 0, .71, .31), ("smith", 0, 1.22, .09), ("churn", 0, .67, .18),
        ("sit", 0, 0, -.16), ("talk", 0, .25, .06), ("wave", 0, .8, 0),
        ("thrust", .12, 1.1, .2), ("slash", .15, 1.3, .11), ("block", 0, .8, -.08),
        ("shoot", 0, 1.02, .04), ("reload", 0, .48, .29), ("die", 0, .03, 1.3),
    ):
        animation(armature, name, stride, activity, lean)
    output.parent.mkdir(parents=True, exist_ok=True)
    bake_motion(output.with_name("motion.png"), armature)
    for name in ANIMALS:
        animal(name, materials)
    bpy.ops.export_scene.gltf(
        filepath=str(output), export_format="GLB", export_animation_mode="NLA_TRACKS",
    )


if __name__ == "__main__":
    main(Path(sys.argv[sys.argv.index("--") + 1]).resolve())
