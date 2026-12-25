"""Build original weighted figures and a shared animation library in Blender."""

from array import array
import math
import sys
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
import people_base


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

SURFACES = ("linen", "hose", "skin", "leather", "hair", "eyes", "sclera", "trim")
COLORS = ((.41, .24, .12, 1), (.19, .16, .13, 1), (.70, .44, .30, 1),
          (.19, .092, .047, 1), (.19, .10, .055, 1), (.087, .054, .038, 1),
          (.53, .49, .43, 1), (.31, .19, .12, 1))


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
        self.tint = []

    def add_profile(self, sections, count, material, sculpt=None):
        start = len(self.vertices)
        height = len(sections)
        for x, y, z, width, depth, weights in sections:
            for j in range(count):
                turn = j * math.tau / count
                point = (x + width * math.cos(turn), y, z + depth * math.sin(turn))
                point, tint = sculpt(point, turn) if sculpt else (point, (1, 1, 1))
                self.vertices.append(blender(point))
                self.weights.append(weights)
                self.tint.append((*tint, 1))
                self.uv.append((j / count, (y - sections[0][1]) / max(sections[-1][1] - sections[0][1], .001)))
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
        color = mesh.color_attributes.new(name="Surface tint", type="FLOAT_COLOR", domain="POINT")
        mesh.color_attributes.active_color = color
        for value, tint in zip(color.data, self.tint):
            value.color = tint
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


def gaussian(x, y, cx, cy, width, height):
    return math.exp(-((x - cx) / width) ** 2 - ((y - cy) / height) ** 2)


def face_surface(point, turn):
    x, y, z = point
    front = max(0, math.sin(turn)) ** 4
    u = abs(x)
    brow = gaussian(u, y, .039, 1.640, .029, .011)
    eye = gaussian(u, y, .040, 1.625, .022, .014)
    cheek = gaussian(u, y, .059, 1.601, .029, .023)
    nose = gaussian(x, y, 0, 1.603, .017, .014)
    bridge = gaussian(x, y, 0, 1.621, .013, .029)
    nostrils = gaussian(u, y, .014, 1.596, .008, .008)
    mouth = gaussian(x, y, 0, 1.564, .031, .009)
    crease = gaussian(x, y, 0, 1.563, .028, .0028)
    chin = gaussian(x, y, 0, 1.539, .040, .014)
    z += front * (.011 * brow - .015 * eye + .014 * cheek + .024 * nose
                  + .016 * bridge + .010 * nostrils + .011 * mouth - .006 * crease + .010 * chin)
    beard = front * gaussian(x, y, 0, 1.550, .074, .032)
    tone = 1 - front * (.19 * eye + .29 * crease) - .07 * beard
    return (x, y, z), (tone, tone - front * (.08 * mouth + .04 * cheek), tone - .03 * front * mouth)


def human_head(art, level, weights):
    # Jaw, cheeks and cranium share a continuous mesh. +Z is the face direction.
    rings = [
        (1.516, .009, .015, .034), (1.525, .045, .055, .025),
        (1.541, .066, .075, .018), (1.561, .080, .086, .010),
        (1.584, .090, .092, .005), (1.610, .095, .097, .001),
        (1.637, .095, .099, -.003), (1.660, .096, .100, -.006),
        (1.683, .094, .098, -.007), (1.704, .082, .088, -.009),
        (1.722, .060, .065, -.011), (1.735, .028, .035, -.012),
        (1.739, .001, .001, -.012),
    ]
    steps = (3, 2, 1)[level]
    profile = []
    for bottom, top in zip(rings, rings[1:]):
        for index in range(steps):
            y, w, d, z = (a + (b - a) * index / steps for a, b in zip(bottom, top))
            profile.append((0, y, z, w, d, weights))
    y, w, d, z = rings[-1]
    profile.append((0, y, z, w, d, weights))
    art.add_profile(profile, (48, 28, 12)[level], 2, face_surface)
    # Hair hugs the back of the cranium, tapering at the temples instead of bulging through the cap.
    art.ellipsoid((0, 1.666, -.053), (.091, .070, .061), (32, 20, 10)[level], (12, 8, 4)[level], 4, weights)
    if level == 2:
        return
    for side in (-1, 1):
        x = side * .039
        art.ellipsoid((side * .094, 1.587, -.004), (.018, .031, .017), 16, 8, 2, weights)
        art.ellipsoid((side * .103, 1.586, .006), (.008, .017, .010), 12, 6, 2, weights)
        art.ellipsoid((x, 1.625, .081), (.017, .0064, .011), 16, 8, 6, weights)
        art.ellipsoid((x, 1.625, .091), (.0058, .0054, .0028), 12, 6, 5, weights)
        art.ellipsoid((side * .039, 1.642, .087), (.021, .0036, .0036), 16, 6, 4, weights)


def cloth_surface(point, turn):
    x, y, z = point
    wrinkle = .47 * math.sin(turn * 5 + y * 8) + .28 * math.sin(turn * 9 - y * 17)
    wrinkle += .25 * math.sin(y * 62 + turn * 2.5)
    compression = .45 + .55 * math.exp(-((y - .95) / .16) ** 2)
    factor = 1 + .071 * compression * wrinkle
    shade = .91 + .075 * wrinkle
    return (x * factor, y, z * factor), (shade, shade, shade)


def body(level, armature, materials):
    art = FigureMesh()
    radial, face_rows = ((32, 16), (20, 8), (8, 5))[level]
    core = {"torso": 1.0}
    hips = {"pelvis": 1.0}
    head = {"head": 1.0}
    art.add_profile([
        (0, .72, 0, .220, .136, hips), (0, .744, 0, .224, .140, hips),
        (0, .81, 0, .202, .128, {"pelvis": .7, "torso": .3}),
        (0, .88, 0, .184, .122, {"pelvis": .5, "torso": .5}),
        (0, .94, 0, .173, .117, core), (0, .99, 0, .180, .124, core),
        (0, 1.04, 0, .188, .127, core), (0, 1.10, 0, .196, .129, core),
        (0, 1.16, 0, .207, .139, core), (0, 1.22, -.004, .224, .140, core),
        (0, 1.28, -.006, .235, .134, core), (0, 1.33, -.006, .227, .121, core),
        (0, 1.36, -.004, .174, .099, core), (0, 1.394, 0, .084, .073, core),
    ], radial, 0, cloth_surface)
    art.add_profile([(0, y, 0, .192, .136, core) for y in (.908, .936)], radial, 3)
    art.add_profile([(0, y, 0, w, d, weights) for y, w, d, weights in (
        (1.374, .075, .062, core), (1.417, .061, .055, {"torso": .55, "head": .45}),
        (1.480, .055, .058, head), (1.533, .063, .056, head),
    )], radial, 2)
    if level < 2:
        art.ellipsoid((0, .922, .140), (.028, .020, .009), 16, 6, 3, core)
        art.add_profile([(0, y, 0, w, d, core) for y, w, d in (
            (1.372, .103, .080), (1.390, .087, .075), (1.402, .071, .069),
        )], radial, 7)
        art.ellipsoid((0, 1.259, .143), (.016, .119, .009), 14, 8, 7, core)
    human_head(art, level, head)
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
        art.add_profile([(sign * centre, y, 0, w, d, weights) for y, centre, w, d, weights in (
            (.823, .29, .034, .037, lower), (.87, .29, .036, .038, lower),
            (.94, .29, .046, .044, lower), (1.02, .29, .050, .049, lower),
            (1.07, .29, .049, .053, elbow), (1.13, .29, .057, .055, upper),
            (1.23, .29, .065, .065, upper), (1.31, .274, .078, .072, upper),
            (1.35, .249, .082, .070, {f"arm-{side}": .55, "torso": .45}),
            (1.388, .213, .058, .055, core), (1.406, .186, .025, .030, core),
        )], radial, 0)
        art.ellipsoid((x, .783, .003), (.031, .047, .027), radial, max(3, face_rows // 3), 2, lower)
        if level < 2:
            art.add_profile([(x, y, 0, .037, .039, lower) for y in (.831, .850)], 16, 7)
            art.ellipsoid((x - sign * .024, .789, .021), (.015, .030, .015), 14, 8, 2, lower)
    art.make_object(f"person-lod-{level}", armature, materials)


def animation(armature, name, stride=0, activity=0, lean=0, quadruped=False, hopper=False):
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
            elif bone.name.startswith(("leg-", "ankle-")):
                leg = int(bone.name[-1])
                offset = (math.pi if leg >= 2 else 0) if hopper else (0, math.pi, math.pi * .78, math.pi * 1.78)[leg]
                swing = math.sin(phase + offset)
                x = stride * (swing if bone.name.startswith("leg-") else .78 * max(0, -swing))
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
    # Body centre and radii, neck pivot, hip positions, and muzzle proportions.
    # The last two colours are linear coat and underside tones.
    "horse": ((0, 1.06, -.03), (.288, .36, .72), (0, 1.32, .53), (.91, .18, .45, -.46), (1.61, .77, .135, .166, .30), (.32, .18, .096), (.44, .29, .16)),
    "ox": ((0, .98, -.02), (.36, .39, .68), (0, 1.15, .54), (.78, .192, .42, -.45), (1.27, .73, .181, .166, .23), (.31, .173, .093), (.44, .32, .20)),
    "sheep": ((0, .55, -.03), (.288, .288, .47), (0, .70, .37), (.43, .14, .26, -.28), (.78, .49, .105, .111, .133), (.65, .57, .43), (.81, .73, .59)),
    "pig": ((0, .47, -.10), (.263, .276, .53), (0, .57, .35), (.42, .165, .24, -.39), (.57, .49, .124, .112, .198), (.56, .28, .23), (.70, .41, .32)),
    "chicken": ((0, .27, -.04), (.109, .132, .18), (0, .36, .12), (.20, .051, 0, 0), (.43, .166, .048, .052, .050), (.36, .119, .038), (.47, .24, .10)),
    "deer": ((0, 1.02, -.03), (.25, .276, .59), (0, 1.15, .45), (.92, .14, .38, -.40), (1.39, .60, .112, .130, .161), (.37, .196, .104), (.62, .47, .32)),
    "boar": ((0, .57, -.03), (.243, .336, .55), (0, .64, .39), (.47, .16, .31, -.31), (.65, .53, .133, .127, .217), (.137, .108, .08), (.21, .156, .11)),
    "wolf": ((0, .78, -.046), (.19, .237, .53), (0, .92, .43), (.73, .12, .34, -.34), (1.013, .57, .111, .106, .206), (.28, .244, .184), (.56, .49, .37)),
    "rabbit": ((0, .18, -.07), (.114, .148, .221), (0, .269, .11), (.156, .071, .09, -.16), (.306, .176, .060, .062, .083), (.34, .229, .147), (.61, .53, .405)),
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
    centre, radii, neck, mounts, head, coat, underside = ANIMALS[name]
    height, spread, front, back = mounts
    bird = name == "chicken"
    hopper = name == "rabbit"
    feet = [(side * spread, height, z) for z in ([front] if bird else [front, back]) for side in [1, -1]]
    joints = {"body": (None, (0, 0, 0)), "head": ("body", neck)}
    knees = []
    for i, spot in enumerate(feet):
        x, y, z = spot
        knee = (x, y * (.52 if i < 2 else .46), z + y * (-.15 if i < 2 else .17))
        joints[f"leg-{i}"] = ("body", spot)
        joints[f"ankle-{i}"] = (f"leg-{i}", knee)
        knees.append(knee)
    armature = rig(name, joints)
    body_weight, head_weight = {"body": 1.0}, {"head": 1.0}
    cx, cy, cz = centre
    width, rise, length = radii
    nx, ny, nz = neck
    head_y, head_z, cheek, jaw, muzzle = head
    dark = (.16, .105, .078)
    tip = (.52, .43, .35) if name in ("ox", "sheep", "deer", "boar") else dark
    if name == "chicken":
        tip = (.76, .35, .065)
    # The rider's coat colour comes from the game. Keep its vertex colours relative.
    if name == "horse":
        coat, underside, tip = (.91, .88, .82), (.96, .91, .82), (.54, .49, .43)
    for level, radial in enumerate((28, 16, 8)):
        mesh = FigureMesh()

        def loft(points, material, weights, shade, horizontal=False, rings=radial, texture=0):
            if horizontal:
                sections = [(x, z, -y, w, d, weights) for x, y, z, w, d in sorted(points, key=lambda p: p[2])]
            else:
                sections = [(x, y, z, w, d, weights) for x, y, z, w, d in points]
            def finish(p, turn):
                x, y, z = (p[0], -p[2], p[1]) if horizontal else p
                grain = math.sin(89 * z + 6.0 * math.cos(turn * 5 + y * 42))
                grain *= math.cos(turn * 7 - y * 101 + z * 17)
                pale = max(0, min(1, .52 - (y - cy) / max(rise, .06) * .75))
                belly = tuple(a + (b - a) * pale for a, b in zip(coat, underside))
                color = belly if shade is None else shade
                mottling = 1 + .11 * grain + .09 * math.sin(x * 14 + z * 9.0 - y * 4)
                adjusted = tuple(max(0, min(1, c * mottling)) for c in color)
                if texture and level < 2:
                    x *= 1 + texture * grain
                    y += texture * rise * grain * .47
                return (x, y, z), adjusted
            mesh.add_profile(sections, rings, material, finish)

        def oval(pos, dims, mat, weights, shade, rings=None):
            x, y, z = pos
            w, h, d = dims
            steps = (8, 5, 3)[level]
            points = []
            for j in range(steps + 1):
                a = (j / steps - .5) * math.pi
                points.append((x, y + h * math.sin(a), z, max(.0001, w * math.cos(a)), max(.0001, d * math.cos(a))))
            loft(points, mat, weights, shade, rings=rings or radial)

        # Rump, flank, rib cage, shoulder and brisket are distinct sections of the same skin.
        body_sections = [
            (-1.0, .30, .055, .074), (-.88, .11, .65, .64), (-.68, -.045, .92, .91),
            (-.45, -.065, .91, .97), (-.21, -.12, .85, .92), (.02, -.09, .92, .99),
            (.27, -.03, 1, 1), (.46, .06, .95, .96), (.61, .10, .89, .86),
            (.79, .13, .70, .73), (.96, .20, .43, .49), (1.05, .26, .12, .20),
        ]
        if level == 2:
            body_sections = body_sections[::2] + [body_sections[-1]]
        loft([(cx, cy + dy * rise, cz + z * length, w * width, h * rise)
              for z, dy, w, h in body_sections], 0, body_weight, None, horizontal=True,
              texture=.09 if name == "sheep" else .019 if not bird else .036)
        loft([(0, cy + rise * .29, nz - cheek * .48, cheek * 1.24, cheek * 1.12),
              (0, ny, nz, cheek * 1.18, cheek * 1.04),
              (0, (ny + head_y) * .5, (nz + head_z) * .5, cheek * .93, cheek * .87),
              (0, head_y + jaw * .23, head_z, cheek * .62, cheek * .59)],
             0, head_weight, coat)
        if name in ("sheep", "rabbit", "wolf", "deer"):
            face = tuple((a * .53 + b * .47) for a, b in zip(coat, underside))
        else:
            face = coat
        loft([(0, head_y + jaw * .13, head_z - muzzle * .57, cheek * .48, jaw * .76),
              (0, head_y + jaw * .085, head_z - muzzle * .28, cheek * .91, jaw),
              (0, head_y, head_z, cheek, jaw * .97),
              (0, head_y - jaw * .16, head_z + muzzle * .38, cheek * .76, jaw * .69),
              (0, head_y - jaw * .32, head_z + muzzle * .80, cheek * .56, jaw * .47),
              (0, head_y - jaw * .36, head_z + muzzle, cheek * .51, jaw * .45)],
             0, head_weight, face, horizontal=True)
        if bird:
            my, mz = head_y - jaw * .23, head_z + muzzle * .72
            loft([(0, my, mz, cheek * .65, jaw * .45),
                  (0, my - jaw * .13, mz + .041, cheek * .33, jaw * .24),
                  (0, my - jaw * .28, mz + .070, .001, .001)],
                 4, head_weight, tip, horizontal=True)
            red = (.53, .038, .025)
            for i in range(4 if level == 0 else 2):
                oval((0, head_y + jaw * 1.07 + (i % 2) * .009, head_z - .027 + .018 * i),
                     (.012, .023 - i * .0025, .012), 2, head_weight, red, 6)
            oval((0, head_y - jaw * 1.13, mz), (.015, .034, .019), 2, head_weight, red, 6)
        else:
            oval((0, head_y - jaw * .36, head_z + muzzle * .98),
                 (cheek * .49, jaw * .39, muzzle * .135), 3, head_weight,
                 (.45, .21, .17) if name in ("pig", "boar") else dark)
        for side in (-1, 1):
            ex, ey, ez = side * cheek * .9, head_y + jaw * .24, head_z + muzzle * .09
            eye = max(.008, cheek * .159)
            oval((ex, ey, ez), (eye * .46, eye, eye), 5, head_weight, (.027, .015, .010), 6)
            if not bird:
                ear_length = cheek * {"rabbit": 2.85, "deer": 1.50, "wolf": 1.28, "sheep": .75, "ox": .73, "boar": 1.16, "pig": .96}.get(name, 1.24)
                sweep = cheek * (.88 if name in ("ox", "sheep", "deer") else .34)
                points = [(side * cheek * .54, head_y + jaw * .58, head_z - muzzle * .26, cheek * .24, cheek * .20),
                          (side * (cheek * .64 + sweep * .48), head_y + jaw * .65 + ear_length * .45, head_z - muzzle * .31, cheek * .32, cheek * .11),
                          (side * (cheek * .68 + sweep), head_y + jaw * .65 + ear_length, head_z - muzzle * .45, .001, .002)]
                loft(points, 0, head_weight, coat, rings=max(6, radial // 2))
                mid = points[1]
                if level < 2:
                    oval((mid[0], mid[1], mid[2] + cheek * .072),
                         (cheek * .166, ear_length * .34, cheek * .074), 2, head_weight,
                         tuple((a + b) * .42 for a, b in zip(face, (.42, .16, .145))), 8)
            if name in ("ox", "deer", "boar"):
                if name == "boar":
                    bx, by, bz = side * cheek * .52, head_y - jaw * .70, head_z + muzzle * .72
                    horn = [(bx, by, bz, .015, .015), (bx + side * .023, by + .027, bz + .010, .013, .013),
                            (bx + side * .029, by + .071, bz - .009, .002, .003)]
                else:
                    bx, by, bz = side * cheek * .63, head_y + jaw * .68, head_z - muzzle * .41
                    horn = [(bx, by, bz, cheek * .29, cheek * .23),
                            (bx + side * cheek * .55, by + cheek * .73, bz - cheek * .37, cheek * .17, cheek * .14),
                            (bx + side * cheek * (.8 if name == "ox" else 1.11), by + cheek * (1.33 if name == "ox" else 2.54), bz - cheek * .73, .003, .004)]
                loft(horn, 4, head_weight, tip, rings=6)
                if name == "deer" and level < 2:
                    x, y, z = horn[1][:3]
                    loft([(x, y, z, .017, .015), (x + side * .017, y + .083, z + .061, .012, .010),
                          (x + side * .041, y + .145, z + .077, .003, .003)], 4, head_weight, tip, rings=6)
        for i, ((x, y, z), (kx, ky, kz)) in enumerate(zip(feet, knees)):
            upper, lower = {f"leg-{i}": 1.0}, {f"ankle-{i}": 1.0}
            w = max(width * (.19 if bird else .27), .007)
            if hopper and i >= 2:
                w *= 1.34
            fx, fz = x, z + w * (.91 if hopper else .31)
            leg_tone = tip if bird else coat
            loft([(kx, ky - .012, kz, w * .53, w * .64),
                  (x, (y + ky) * .54, (z + kz) * .49, w * .82, w * .98),
                  (x, y + .06, z, w * 1.21, w * 1.40)], 0, upper, leg_tone, rings=max(6, radial // 2))
            loft([(fx, .021, fz, w * .42, w * .54), (fx, ky * .49, fz - .01, w * .42, w * .53),
                  (kx, ky + .024, kz, w * .63, w * .69)], 0, lower, leg_tone, rings=max(6, radial // 2))
            if bird and level < 2:
                for toe in (-1, 0, 1):
                    oval((fx + toe * .012, .013, fz + .023 - .004 * abs(toe)),
                         (.006, .012, .028), 4, lower, tip, 6)
            else:
                paw = name in ("rabbit", "wolf")
                for toe in (-1, 1) if name in ("ox", "sheep", "pig", "boar", "deer") and level < 2 else (0,):
                    oval((fx + toe * w * .28, w * .44, fz + w * (.65 if paw else .27)),
                         (w * (.31 if toe else .66), w * .44, w * (1.32 if paw else .87)),
                         3, lower, leg_tone if paw else dark, 6)
        rear = cz - length * .84
        if bird:
            for side in (-1, 1):
                for i in range(3 if level < 2 else 1):
                    oval((side * (width * .71 - i * .009), cy + rise * (.04 + i * .10), cz - .022 - i * .026),
                         (.046, .069, .135 - i * .022), 0, body_weight, coat, max(6, radial // 2))
            loft([(0, cy + rise * .61, rear + .034, .050, .047),
                  (0, cy + rise * .96, rear - .057, .044, .079),
                  (0, cy + rise * 1.38, rear - .15, .005, .029)], 0, body_weight,
                 (.11, .041, .023), horizontal=True, rings=max(6, radial // 2))
        elif hopper or name in ("sheep", "deer", "pig", "boar"):
            oval((0, cy + rise * .40, rear - .059), (width * .25, rise * .26, length * .13),
                 0, body_weight, underside, max(6, radial // 2))
        else:
            loft([(0, cy + rise * .22, rear, width * .23, width * .24),
                  (0, cy + rise * .09, rear - length * .34, width * .20, width * .26),
                  (0, cy - rise * .57, rear - length * (.79 if name == "wolf" else .32), .009, .015)],
                 4, body_weight, coat if name == "wolf" else dark, rings=max(6, radial // 2))
        if name in ("horse", "boar", "wolf") and level < 2:
            for j in range(5):
                oval((0, ny + cheek * (.65 - .15 * j), nz - cheek * (.24 + j * .24)),
                     (cheek * .37, cheek * (.56 - .035 * j), cheek * .53), 4, head_weight,
                     tuple(c * .62 for c in coat), max(6, radial // 2))
        mesh.make_object(f"{name}-lod-{level}", armature, materials, joints)
    for suffix, stride, activity in (("idle", 0, .76), ("walk", .48, .13), ("run", .86, 0)):
        animation(armature, f"{name}-{suffix}", stride, activity, quadruped=True, hopper=hopper)


def main(output):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    materials = []
    for name, color in zip(SURFACES, COLORS):
        material = bpy.data.materials.new(name)
        material.diffuse_color = color
        materials.append(material)
    # A CC0 base body (people-base/) dressed in code; the hand-lofted figure remains the fallback.
    base = people_base.fit_joints(JOINTS) if people_base.BASE.exists() else None
    armature = rig()
    if base:
        people_base.build(base, armature, materials)
    else:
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
        export_vertex_color="ACTIVE",
    )


if __name__ == "__main__":
    main(Path(sys.argv[sys.argv.index("--") + 1]).resolve())
