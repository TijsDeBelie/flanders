"""Dress the Quaternius Universal Base Characters (CC0) as a medieval villager on the game's 11-joint rig.

Used by bake-people.py. The base is read from people-base/, posed with its arms down, scaled to the game's
height, and its 65 bones are merged onto the 11 game joints, so every animation clip, the foot IK and the
distant-crowd motion texture keep working. Clothes are painted onto the body surface (by region and weight)
and inflated a little along the normals, which keeps one skinned mesh and one draw call per actor.
"""

import math
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

BASE = Path(__file__).with_name("people-base") / "Superhero_Male_FullBody.gltf"
HEIGHT = 1.74
HEM = .62
ARM_DROP = math.radians(78)

LINEN, HOSE, SKIN, LEATHER, HAIR, EYES, SCLERA, TRIM = range(8)

MERGE = {"root": {"pelvis": 1.0}, "pelvis": {"pelvis": 1.0},
         "spine_01": {"pelvis": .5, "torso": .5}, "spine_02": {"torso": 1.0}, "spine_03": {"torso": 1.0},
         "neck_01": {"torso": .5, "head": .5}, "Head": {"head": 1.0}}
for _s in "lr":
    MERGE[f"clavicle_{_s}"] = {"torso": 1.0}
    MERGE[f"upperarm_{_s}"] = {f"arm-{_s}": 1.0}
    MERGE[f"thigh_{_s}"] = {f"thigh-{_s}": 1.0}
    for _n in ("calf", "foot", "ball", "ball_leaf"):
        MERGE[f"{_n}_{_s}"] = {f"shin-{_s}": 1.0}
    for _n in ("lowerarm", "hand"):
        MERGE[f"{_n}_{_s}"] = {f"fore-{_s}": 1.0}
    for _f in ("index", "middle", "pinky", "ring", "thumb"):
        for _i in ("01", "02", "03", "04_leaf"):
            MERGE[f"{_f}_{_i}_{_s}"] = {f"fore-{_s}": 1.0}


def region(group, z, normal, forward):
    """Surface index and how far to push it out, for a face whose weight group, height and normal are given."""
    if group == "Head":
        front = normal.dot(forward)
        if z > 1.60 and (front < .35 or z > 1.70) or z > 1.66 and front < .75:
            return HAIR, .011
        return SKIN, 0.0
    if group == "neck_01" or group.startswith(("hand_", "index", "middle", "pinky", "ring", "thumb")):
        return SKIN, 0.0
    if group.startswith(("foot_", "ball")):
        return LEATHER, .013
    if group.startswith("calf"):
        return (LEATHER, .012) if z < .30 else (HOSE, .006)
    if group.startswith("thigh"):
        return (LINEN, .020) if z > HEM else (HOSE, .006)
    if .955 < z < 1.02 and group in ("pelvis", "root", "spine_01", "spine_02"):
        return LEATHER, .021
    if group in ("pelvis", "root"):
        return (LINEN, .020) if z > .80 else (HOSE, .007)
    return LINEN, .026 if z > 1.05 else .020


def load():
    """Read the base into plain lists. Returns the geometry and the joint positions for the game rig."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(BASE))
    added = [o for o in bpy.data.objects if o not in before]
    arm = next(o for o in added if o.type == "ARMATURE")
    meshes = {o.name: o for o in added if o.type == "MESH" and o.name in ("SuperHero_Male", "Eyes", "Eyebrows")}
    bpy.context.view_layer.objects.active = arm
    bpy.ops.object.mode_set(mode="POSE")
    world = arm.matrix_world
    for side, sign in (("l", 1), ("r", -1)):
        bone = arm.pose.bones[f"upperarm_{side}"]
        head = world @ bone.head
        turn = Matrix.Translation(head) @ Matrix.Rotation(sign * ARM_DROP, 4, "Y") @ Matrix.Translation(-head)
        bone.matrix = world.inverted() @ turn @ world @ bone.matrix
    bpy.ops.object.mode_set(mode="OBJECT")
    bpy.context.view_layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    rest_low = min((o.matrix_world @ v.co).z for o in meshes.values() for v in o.data.vertices)
    top = max((o.matrix_world @ v.co).z for o in meshes.values() for v in o.data.vertices)
    scale = HEIGHT / (top - rest_low)

    def fit(point):
        return Vector((point.x * scale, point.y * scale, (point.z - rest_low) * scale))

    def game(point):
        return (round(point.x, 4), round(point.z, 4), round(-point.y, 4))

    joints = {}
    for name, bone in (("pelvis", "pelvis"), ("torso", "spine_01"), ("head", "neck_01")):
        joints[name] = game(fit(world @ arm.pose.bones[bone].head))
    for side in "lr":
        for ours, theirs in ((f"thigh-{side}", f"thigh_{side}"), (f"shin-{side}", f"calf_{side}"),
                             (f"arm-{side}", f"upperarm_{side}"), (f"fore-{side}", f"lowerarm_{side}")):
            joints[ours] = game(fit(world @ arm.pose.bones[theirs].head))
    out = {"joints": joints, "verts": [], "faces": [], "kind": [], "uv": [], "weights": [], "group": [], "normal": [],
           "tag": []}
    for tag, obj in meshes.items():
        evaluated = obj.evaluated_get(graph)
        mesh = evaluated.to_mesh()
        mesh.calc_loop_triangles()
        names = {g.index: g.name for g in obj.vertex_groups}
        uv = obj.data.uv_layers[0].data if obj.data.uv_layers else None
        vertex_uv = {}
        if uv:
            for loop in obj.data.loops:
                vertex_uv.setdefault(loop.vertex_index, tuple(uv[loop.index].uv))
        start = len(out["verts"])
        for vertex, source in zip(mesh.vertices, obj.data.vertices):
            out["verts"].append(fit(obj.matrix_world @ vertex.co))
            out["normal"].append((obj.matrix_world.to_3x3() @ vertex.normal).normalized())
            merged, best, strongest = {}, "Head", 0.0
            for entry in source.groups:
                group = names[entry.group]
                if entry.weight > strongest:
                    best, strongest = group, entry.weight
                for target, share in MERGE.get(group, {"torso": 1.0}).items():
                    merged[target] = merged.get(target, 0.0) + entry.weight * share
            total = sum(merged.values()) or 1.0
            out["weights"].append({k: v / total for k, v in merged.items() if v / total > .01})
            out["group"].append(best)
            out["uv"].append(vertex_uv.get(source.index, (.5, .5)))
        for poly in mesh.polygons:
            out["faces"].append(tuple(start + i for i in poly.vertices))
            out["tag"].append(tag)
        evaluated.to_mesh_clear()
    for obj in added:
        bpy.data.objects.remove(obj, do_unlink=True)
    return out


def surfaces(data):
    """Material index per face and an offset per vertex (shared positions move together so seams stay shut)."""
    forward = Vector((0, -1, 0))
    verts, normals, groups = data["verts"], data["normal"], data["group"]
    kinds, amounts = [], [[] for _ in verts]
    for face, tag in zip(data["faces"], data["tag"]):
        if tag == "Eyebrows":
            kind, push = HAIR, .002
        elif tag == "Eyes":
            normal = sum((normals[i] for i in face), Vector()).normalized()
            kind, push = (EYES if normal.dot(forward) > .80 else SCLERA), 0.0
        else:
            votes = {}
            for i in face:
                votes[groups[i]] = votes.get(groups[i], 0) + 1
            group = max(votes, key=votes.get)
            centre = sum((verts[i] for i in face), Vector()) / len(face)
            normal = sum((normals[i] for i in face), Vector()).normalized()
            kind, push = region(group, centre.z, normal, forward)
        kinds.append(kind)
        for i in face:
            amounts[i].append(push)
    shift = {}
    for i, (point, normal) in enumerate(zip(verts, normals)):
        key = (round(point.x, 4), round(point.y, 4), round(point.z, 4))
        push = sum(amounts[i]) / len(amounts[i]) if amounts[i] else 0.0
        entry = shift.setdefault(key, [Vector(), 0.0, 0])
        entry[0] += normal
        entry[1] += push
        entry[2] += 1
    moved, flares = [], []
    for i, point in enumerate(verts):
        key = (round(point.x, 4), round(point.y, 4), round(point.z, 4))
        normal, push, count = shift[key]
        offset = normal.normalized() * (push / count) if normal.length else Vector()
        # The tunic hangs wider towards its hem.
        if groups[i] in ("thigh_l", "thigh_r", "pelvis", "root") and HEM <= point.z < .93:
            flare = ((.93 - point.z) / (.93 - HEM)) ** 1.2 * .07
            away = Vector((point.x, point.y - .03, 0))
            flares.append(away.normalized() * flare if away.length > 1e-4 else Vector())
        else:
            flares.append(Vector())
        moved.append(point + offset)
    relaxed = smooth_cloth(data, kinds, moved)
    return kinds, [p + f for p, f in zip(relaxed, flares)]


def smooth_cloth(data, kinds, points, rounds=8):
    """Relax the tunic, sleeves and hose so the muscle definition of the body does not show through them."""
    key = lambda p: (round(p.x, 4), round(p.y, 4), round(p.z, 4))
    cloth_kinds = (LINEN, HOSE)
    near, soft = {}, set()
    for face, kind in zip(data["faces"], kinds):
        keys = [key(data["verts"][i]) for i in face]
        for a, b in zip(keys, keys[1:] + keys[:1]):
            near.setdefault(a, set()).add(b)
            near.setdefault(b, set()).add(a)
        if kind in cloth_kinds:
            soft.update(keys)
    position = {}
    for i, p in enumerate(points):
        position.setdefault(key(data["verts"][i]), p.copy())
    for _ in range(rounds):
        step = {}
        for k in soft:
            ring = near.get(k)
            if ring:
                mean = sum((position[n] for n in ring), Vector()) / len(ring)
                step[k] = position[k].lerp(mean, .5)
        position.update(step)
    return [position[key(data["verts"][i])] for i in range(len(points))]


def mesh_object(name, data, kinds, points):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([tuple(p) for p in points], [], data["faces"])
    mesh.update()
    uv = mesh.uv_layers.new(name="Cloth grain")
    for poly, kind in zip(mesh.polygons, kinds):
        poly.material_index = kind
        poly.use_smooth = True
        for loop in poly.loop_indices:
            u, v = data["uv"][mesh.loops[loop].vertex_index]
            uv.data[loop].uv = (max(u, 1e-4) * 3.0, v * 3.0)
    figure = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(figure)
    groups = {}
    for i, weights in enumerate(data["weights"]):
        for joint, share in weights.items():
            if joint not in groups:
                groups[joint] = figure.vertex_groups.new(name=joint)
            groups[joint].add([i], share, "REPLACE")
    return figure


def decimate(source, name, ratio):
    figure = source.copy()
    figure.data = source.data.copy()
    figure.name = name
    figure.data.name = name
    bpy.context.collection.objects.link(figure)
    modifier = figure.modifiers.new("Decimate", "DECIMATE")
    modifier.ratio = ratio
    with bpy.context.temp_override(object=figure, active_object=figure, selected_objects=[figure]):
        bpy.ops.object.modifier_apply(modifier="Decimate")
    return figure


def finish(figure, armature, materials):
    """Colour variation, materials and the armature, in that order."""
    mesh = figure.data
    for material in materials:
        mesh.materials.append(material)
    color = mesh.color_attributes.new(name="Surface tint", type="FLOAT_COLOR", domain="POINT")
    mesh.color_attributes.active_color = color
    for vertex, value in zip(mesh.vertices, color.data):
        p = vertex.co
        grain = math.sin(p.x * 61 + p.y * 23) * math.sin(p.z * 47 - p.x * 17)
        tone = max(0.0, min(1.0, .955 + .045 * grain - .06 * max(0.0, .5 - p.z)))
        value.color = (tone, tone, tone, 1)
    modifier = figure.modifiers.new("Skin", "ARMATURE")
    modifier.object = armature
    figure.parent = armature


def fit_joints(joints_table):
    """Read the base once and move the game's joints to it. Returns the data for `build`."""
    data = load()
    joints_table.update({
        name: (joints_table[name][0], position) for name, position in data["joints"].items()
    })
    return data


def build(data, armature, materials):
    kinds, points = surfaces(data)
    full = mesh_object("person-lod-0", data, kinds, points)
    middle = decimate(full, "person-lod-1", .36)
    far = decimate(full, "person-lod-2", .10)
    for figure in (full, middle, far):
        finish(figure, armature, materials)
