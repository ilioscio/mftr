# SPDX-License-Identifier: AGPL-3.0-or-later
"""A braid pinned up like a crown (Troth's): one thick grey plait round the head from the brow to
behind the crown, bound at the nape with black thread, two bone pins through it.

Modelled in the head bone's frame, as the priestess's circlet is, over a short cap of hair.

    blender -b --python art/wardrobe/head/braid_crown/build.py
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "blender"))

import bpy  # noqa: E402
from mathutils import Vector  # noqa: E402
from mathutils.bvhtree import BVHTree  # noqa: E402

from mftr_blender import armory  # noqa: E402

BASE = os.path.join(ROOT, "art", "creator", "humanoid_slim", "humanoid_slim_feminine.blend")
# Where the plait runs (m up the head from its joint): over the brow at the front, higher at the
# back; how far its middle stands off the skin, how far the strands weave, and how thick each is.
FRONT_Z, BACK_Z = 0.168, 0.196
LIFT, WAVE, STRAND = 0.030, 0.021, 0.019
SIDES = 20


def head_rays():
    """The slim feminine base's head in the head bone's frame (as `item`'s): for each of the
    band's angles, the skin's distance from the head's middle at the band's height."""
    bpy.ops.wm.open_mainfile(filepath=BASE)
    arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    m = arm.matrix_world @ arm.data.bones["head"].matrix_local
    # The bone's +Y is up the head, its +Z the face's front: the item's frame turns them.
    to_item = lambda p: Vector((p.x, -p.z, p.y))  # noqa: E731
    inv = m.inverted()
    body = next(o for o in bpy.data.objects if o.type == "MESH" and not o.name.startswith("part."))
    pts = [to_item(inv @ (body.matrix_world @ v.co)) for v in body.data.vertices]
    tree = BVHTree.FromPolygons(pts, [tuple(p.vertices) for p in body.data.polygons])
    out = []
    for i in range(SIDES):
        a = 2 * math.pi * i / SIDES
        z = FRONT_Z + (BACK_Z - FRONT_Z) * (1 - math.cos(a)) / 2
        # The middle of the skull at this height, found from its front and back.
        f, _n, _i, _d = tree.ray_cast(Vector((0, 0.0, z)), Vector((0, -1, 0)))
        b, _n, _i, _d = tree.ray_cast(Vector((0, 0.0, z)), Vector((0, 1, 0)))
        cy = (f.y + b.y) / 2 if f and b else 0.0
        d = Vector((math.sin(a), -math.cos(a), 0.0))
        o = Vector((0.0, cy, z))
        hit, _n, _i, _d = tree.ray_cast(o, d)
        out.append((o, d, (hit - o).length if hit else 0.09))
    bone = arm.data.bones["head"].length
    return out, bone


GREY = (0.40, 0.39, 0.38)
GREY_DARK = (0.25, 0.245, 0.25)
JET = (0.012, 0.011, 0.014)
BONE = (0.72, 0.67, 0.55)

rays, bone_length = head_rays()
k = armory.Kit()


def on(t):
    """The plait's middle at `t` round the head (0 the brow), and which way is out."""
    f = (t % 1.0) * SIDES
    i = int(f) % SIDES
    u = f - int(f)
    (o0, d0, r0), (o1, d1, r1) = rays[i], rays[(i + 1) % SIDES]
    o, d, r = o0.lerp(o1, u), d0.lerp(d1, u).normalized(), r0 + (r1 - r0) * u
    return o + d * (r + LIFT), d


# Three strands, each weaving in and out and up and down past the others: a plait's figure of eight.
STEPS, TURNS = 52, 6
for s in range(3):
    ring = []
    for n in range(STEPS):
        t = n / STEPS
        p, d = on(t)
        a = 2 * math.pi * (TURNS * t + s / 3)
        # Fullest over the brow, thinner where it meets behind.
        full = 0.72 + 0.28 * (0.5 + 0.5 * math.cos(2 * math.pi * t))
        c = p + Vector((0, 0, 1)) * (WAVE * full * math.sin(a)) + d * (WAVE * 0.42 * full * math.sin(2 * a))
        ring.append((c, d, STRAND * full))
    rows = []
    for n, (c, d, r) in enumerate(ring):
        on_ = (ring[(n + 1) % STEPS][0] - ring[n - 1][0]).normalized()
        side = on_.cross(d).normalized()
        out = side.cross(on_).normalized()
        rows.append([k.bm.verts.new(c + (out * math.cos(q) + side * math.sin(q)) * r)
                     for q in (0.0, math.pi / 2, math.pi, 3 * math.pi / 2)])
    for n in range(STEPS):
        lo, hi = rows[n], rows[(n + 1) % STEPS]
        for q in range(4):
            k._face((lo[q], lo[(q + 1) % 4], hi[(q + 1) % 4], hi[q]), GREY_DARK if s == 2 else GREY, "cloth")
# Black thread binds it behind.
p, d = on(0.5)
for x in (-0.012, 0.0, 0.012):
    k.ring(p + Vector((x, 0, 0)), WAVE + STRAND * 0.75, 0.005, JET, "cloth", axis=(1, 0, 0), sides=8, tube_sides=3)
# Two bone pins, crossed through it at the back, standing up past the head.
for s in (1, -1):
    base, _ = on(0.5 + 0.07 * s)
    up = Vector((-s * 0.35, 0.25, 1.0)).normalized()
    k.lathe([(-0.05, 0.0), (-0.03, 0.005), (0.10, 0.006), (0.115, 0.013), (0.13, 0.0)], BONE, sides=5, at=base, axis=up)
k.save(os.path.join(HERE, "item.blend"))
print(f"head bone {bone_length:.4f} m")
