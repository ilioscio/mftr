# SPDX-License-Identifier: AGPL-3.0-or-later
"""A knitted cap (Kedge's): navy wool pulled down to the brow and over the tops of the ears, its edge
turned up in a thick ribbed fold, the crown slouching a little behind.

Worn on the head bone, rigid, scaled to each base's head (`grip_scale`), modelled round the heavy
feminine base's: rings of rays out from the skull's middle find the head, smoothed, and the wool
stands off it. Its frame is the head bone's at its joint: +Z up the head, +Y toward the back.

    blender -b --python art/wardrobe/head/knit_cap/build.py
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

from mftr_blender import armory, plates  # noqa: E402

WOOL = (0.018, 0.026, 0.060)
RIB = (0.036, 0.048, 0.098)
RIB_DARK = (0.011, 0.016, 0.040)

BASE = os.path.join(ROOT, "art", "creator", "humanoid_heavy", "humanoid_heavy_feminine.blend")
COLS = 24
# The rings, from the fold's underside round it and up to the crown: (degrees up, off the head).
RINGS = [(2.0, 0.008), (1.0, 0.026), (9.0, 0.032), (19.0, 0.031), (22.0, 0.018), (36.0, 0.019), (52.0, 0.021),
         (68.0, 0.023), (81.0, 0.022)]
FOLD = 4                        # rings up to here are the fold's
TILT, BACK = 13.0, 0.022        # lower behind than in front (degrees), and how far it slouches there


def head_tree():
    bpy.ops.wm.open_mainfile(filepath=BASE)
    arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    inv = (arm.matrix_world @ arm.data.bones["head"].matrix_local).inverted()
    body = next(o for o in bpy.data.objects if o.type == "MESH" and not o.name.startswith("part."))
    pts = [inv @ (body.matrix_world @ v.co) for v in body.data.vertices]
    pts = [Vector((p.x, -p.z, p.y)) for p in pts]
    return BVHTree.FromPolygons(pts, [tuple(p.vertices) for p in body.data.polygons]), arm.data.bones["head"].length


tree, length = head_tree()
print("grip_scale", round(length, 4))
MID = Vector((0.0, 0.012, 0.125)) * (length / 0.2352)
grid = []
for up, _lift in RINGS:
    row = []
    for c in range(COLS):
        a = 2 * math.pi * c / COLS
        e = math.radians(up - TILT * (1 - math.cos(a)) / 2 * (1.0 if up < 40 else 0.4) + 8.0 * (1 + math.cos(a)) / 2 * (up < 40))
        d = Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)))
        hit, _n, _i, _d = tree.ray_cast(MID, d)
        row.append([MID, d, (hit - MID).length if hit is not None else 0.13])
    grid.append(row)
plates._smooth(grid, True, 3)
k = armory.Kit()
verts = []
for r, row in enumerate(grid):
    ring = []
    for c, (o, d, dist) in enumerate(row):
        rib = 0.0035 * (1 if c % 2 else -1) if 1 <= r <= 3 else 0.0
        back = max(0.0, d.y) * BACK * min(1.0, max(0.0, (RINGS[r][0] - 20) / 40))
        ring.append(k.bm.verts.new(o + d * (dist + RINGS[r][1] + rib + back)))
    verts.append(ring)
for r in range(len(verts) - 1):
    for c in range(COLS):
        c2 = (c + 1) % COLS
        k._face((verts[r][c], verts[r][c2], verts[r + 1][c2], verts[r + 1][c]),
                (RIB if c % 2 else RIB_DARK) if r < FOLD else WOOL, "cloth")
top = sum((v.co for v in verts[-1]), Vector()) / COLS + Vector((0.0, 0.0, 0.012))
tip = k.bm.verts.new(top)
for c in range(COLS):
    k._face((verts[-1][c], verts[-1][(c + 1) % COLS], tip), WOOL, "cloth")
# Closed underneath, inside the head: a shell knows which way is out.
low = k.bm.verts.new(MID)
for c in range(COLS):
    k._face((verts[0][(c + 1) % COLS], verts[0][c], low), RIB_DARK, "cloth")
k.save(os.path.join(HERE, "item.blend"))
