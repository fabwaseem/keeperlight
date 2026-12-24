# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum

"""Renders the group portrait of the sample shoot. The people are invented figures.
blender -b --factory-startup -P scripts/sample-portrait.py -- <output folder> [first last]
Add --draft for a quick look. scripts/sample-exif.py then adds the shooting data.
"""
import math, random, sys
from pathlib import Path
import bpy
from mathutils import Vector

args = sys.argv[sys.argv.index("--") + 1:]
out = Path(args[0]); out.mkdir(parents=True, exist_ok=True)
first, last = (int(args[1]), int(args[2])) if len(args) > 2 else (0, 7)
S = bpy.context.scene
for o in list(bpy.data.objects): bpy.data.objects.remove(o)

def mat(name, rgb, rough=.55, sub=0.0, coat=0.0):
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*rgb, 1); b.inputs["Roughness"].default_value = rough
    b.inputs["Subsurface Weight"].default_value = sub
    b.inputs["Subsurface Radius"].default_value = (.06, .025, .015)
    b.inputs["Coat Weight"].default_value = coat
    return m
def ball(name, at, size, m, parent=None, rot=(0, 0, 0), seg=128):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=seg, ring_count=seg // 2, location=at, rotation=rot)
    o = bpy.context.object; o.name = name; o.scale = size; o.data.materials.append(m)
    bpy.ops.object.shade_smooth(); o.parent = parent
    return o
def slice_(o, at, up):
    """Cuts a sphere along a plane and keeps the upper side."""
    import bmesh
    b = bmesh.new(); b.from_mesh(o.data)
    bmesh.ops.bisect_plane(b, geom=[*b.verts, *b.edges, *b.faces], plane_co=at, plane_no=up, clear_inner=True)
    b.to_mesh(o.data); b.free()
def curve(name, pts, r, m, parent):
    c = bpy.data.curves.new(name, "CURVE"); c.dimensions = "3D"; c.bevel_depth = r; c.bevel_resolution = 4; c.use_fill_caps = True
    s = c.splines.new("NURBS"); s.points.add(len(pts) - 1); s.use_endpoint_u = True; s.order_u = 3
    for p, q in zip(s.points, pts): p.co = (*q, 1)
    o = bpy.data.objects.new(name, c); o.data.materials.append(m); o.parent = parent; S.collection.objects.link(o)
    return o

white, black = mat("white", (.86, .86, .84), .12, coat=1), mat("pupil", (.006, .006, .008), .08, coat=1)
def person(i, x, y, z, skin, hair, cloth, iris, style, turn):
    root = bpy.data.objects.new(f"p{i}", None); S.collection.objects.link(root); root.location = (x, y, z); root.rotation_euler = (0, 0, turn)
    sk, hr, cl = mat(f"skin{i}", skin, .5, .25), mat(f"hair{i}", hair, .45), mat(f"cloth{i}", cloth, .85)
    lip = mat(f"lip{i}", (skin[0] * .72, skin[1] * .38, skin[2] * .38), .4)
    ir = mat(f"iris{i}", iris, .15, coat=1)
    ball("head", (0, 0, 0), (.80, .88, 1.05), sk, root)
    ball("jaw", (0, -.12, -.42), (.60, .66, .62), sk, root)
    for s in (-1, 1):
        ball("ear", (s * .80, .02, -.06), (.10, .18, .25), sk, root)
    ball("nose", (0, -.90, -.20), (.12, .17, .13), sk, root)
    ball("bridge", (0, -.82, -.04), (.075, .13, .22), sk, root)
    ball("neck", (0, .08, -1.15), (.33, .33, .6), sk, root)
    ball("body", (0, .16, -2.65), (1.12, .72, 1.45), cl, root)
    lids = []
    for s in (-1, 1):
        e = (s * .31, -.70, .06)
        ball("eye", e, (.195, .195, .195), white, root)
        ball("iris", (e[0], e[1] - .132, e[2]), (.108, .078, .108), ir, root)
        ball("pupil", (e[0], e[1] - .168, e[2]), (.056, .040, .056), black, root)
        up = ball("lid", e, (.216, .216, .216), sk, root); slice_(up, (0, 0, -.013), (0, 0, 1))
        lo = ball("lower", e, (.210, .210, .210), sk, root, (math.radians(34), 0, 0)); slice_(lo, (0, 0, .013), (0, 0, -1))
        lash = curve("lash", [(e[0] + .218 * math.sin(a), e[1] - .218 * math.cos(a), e[2] - .004) for a in [k * .25 - 1.1 for k in range(10)]], .011, hr, None)
        lash.parent = up; lash.matrix_parent_inverse = up.matrix_basis.inverted()
        lids.append(up)
        curve("brow", [(s * .15, -.92, .36), (s * .30, -.91, .425), (s * .48, -.78, .37)], .034, hr, root)
    w = .23
    curve("mouth", [(-w, -.735, -.50), (-w * .5, -.835, -.575), (0, -.865, -.60), (w * .5, -.835, -.575), (w, -.735, -.50)], .036, lip, root)
    cap = ball("hair", (0, .07, .10), (.90, .95, 1.06), hr, root)
    front, back = {"short": (.50, -.42), "long": (.47, -.8), "bun": (.52, -.35)}[style]
    slice_(cap, (0, -1, front), (0, (front - back) / 2, 1))
    if style == "long":
        for s in (-1, 1): ball("lock", (s * .80, .16, -.55), (.22, .36, .95), hr, root)
    if style == "bun": ball("bun", (0, .35, 1.10), (.36, .36, .32), hr, root)
    return root, lids

people = [
    person(0, -3.0, .5, .25, (.62, .36, .23), (.035, .018, .010), (.10, .17, .30), (.10, .05, .02), "short", .16),
    person(1, -1.05, -.35, .0, (.78, .50, .37), (.28, .11, .035), (.80, .76, .70), (.05, .16, .24), "long", .06),
    person(2, 1.0, -.30, .22, (.22, .105, .06), (.012, .010, .010), (.05, .05, .06), (.05, .025, .012), "short", -.05),
    person(3, 2.95, .5, -.10, (.70, .44, .30), (.42, .38, .34), (.36, .09, .10), (.10, .17, .09), "bun", -.17),
    person(4, 0.0, 1.9, 1.42, (.55, .31, .19), (.05, .028, .018), (.14, .26, .19), (.08, .04, .02), "short", .02),
]
OPEN, SHUT, HALF = math.radians(-48), math.radians(40), math.radians(6)
# Frame by frame: who blinks. Only the fourth frame has everybody's eyes open.
BLINK = [[SHUT, OPEN, OPEN, OPEN, OPEN], [OPEN, OPEN, SHUT, OPEN, HALF], [OPEN, HALF, OPEN, OPEN, SHUT],
         [OPEN] * 5, [OPEN, SHUT, OPEN, SHUT, OPEN], [HALF, OPEN, OPEN, SHUT, OPEN], [OPEN, OPEN, SHUT, OPEN, OPEN], [OPEN] * 5]

wall = mat("wall", (.30, .36, .33), .9)
bpy.ops.mesh.primitive_plane_add(size=60, location=(0, 9, 0), rotation=(math.pi / 2, 0, 0)); bpy.context.object.data.materials.append(wall)
random.seed(4)
for k in range(130):
    m = bpy.data.materials.new("glow"); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]; b.inputs["Emission Color"].default_value = (1, .66 + random.random() * .2, .32, 1); b.inputs["Emission Strength"].default_value = 9
    ball("bulb", (random.uniform(-13, 13), 7.5, random.uniform(-4, 6)), (.05,) * 3, m, seg=16)
def light(at, size, power, col):
    d = bpy.data.lights.new("l", "AREA"); d.size = size; d.energy = power; d.color = col
    o = bpy.data.objects.new("l", d); S.collection.objects.link(o); o.location = at
    o.rotation_euler = (Vector((0, 0, 0)) - Vector(at)).to_track_quat("-Z", "Y").to_euler()
light((-6, -9, 7), 5, 1500, (1, .93, .84)); light((8, -7, 3), 6, 520, (.86, .92, 1)); light((3, 6, 7), 3, 900, (1, .82, .6))
S.world = bpy.data.worlds.new("w"); S.world.use_nodes = True
S.world.node_tree.nodes["Background"].inputs[0].default_value = (.5, .56, .62, 1); S.world.node_tree.nodes["Background"].inputs[1].default_value = .28
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); S.collection.objects.link(cam); S.camera = cam
cam.data.sensor_width = 36; cam.data.dof.use_dof = True

S.render.engine = "CYCLES"; S.cycles.samples = 64; S.cycles.use_denoising = True; S.render.threads_mode = "FIXED"; S.render.threads = 6
S.render.resolution_x, S.render.resolution_y = 2400, 1600
if "--draft" in args: S.cycles.samples = 24; S.render.resolution_percentage = 40
prefs = bpy.context.preferences.addons["cycles"].preferences
for kind in ("OPTIX", "CUDA", "NONE"):
    try: prefs.compute_device_type = kind
    except TypeError: continue
    prefs.get_devices()
    if any(d.type == kind for d in prefs.devices): break
for d in prefs.devices: d.use = d.type != "CPU"
S.cycles.device = "GPU"
S.view_settings.view_transform = "AgX"; S.view_settings.look = "AgX - Medium High Contrast"; S.view_settings.exposure = .35
S.render.image_settings.file_format = "JPEG"; S.render.image_settings.quality = 90
for n in range(first, last + 1):
    side = n >= 6
    at = (7.5, -15.5, 1.6) if side else (.06 * n, -19 + .02 * n, .75 + .03 * math.sin(n * 2))
    cam.location = at; cam.data.lens = 62 if side else 78
    aim = Vector((0, 0, -.25)) if side else Vector((.05 * math.sin(n * 1.7), 0, -.2 + .04 * math.cos(n)))
    cam.rotation_euler = (aim - Vector(at)).to_track_quat("-Z", "Y").to_euler()
    cam.data.dof.focus_distance = (Vector((0, 0, 0)) - Vector(at)).length - .6 + (4.5 if n == 5 else 0)
    cam.data.dof.aperture_fstop = .55 if n == 5 else 2.2
    for (root, lids), a, i in zip(people, BLINK[n], range(5)):
        root.rotation_euler = (.03 * math.sin(n * 1.3 + i), .035 * math.sin(n + i * 2), root.rotation_euler.z)
        for l in lids: l.rotation_euler = (a, 0, 0)
    S.render.filepath = str(out / f"{n}.jpg"); bpy.ops.render.render(write_still=True)
