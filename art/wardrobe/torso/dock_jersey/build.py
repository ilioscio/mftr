# SPDX-License-Identifier: AGPL-3.0-or-later
"""A docker's jersey (Kedge's): thick navy wool close to the body, a rolled neck, a ribbed waist over
the hips, sleeves to above the elbows. Lathed round the reference body (`mftr_blender.plates`): the
body and the sleeves are pieces of their own that meet at the shoulder, as thick knitting does.

    blender -b --python art/wardrobe/torso/dock_jersey/build.py
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

import bmesh  # noqa: E402
import bpy  # noqa: E402
from mathutils import Vector  # noqa: E402
from mathutils.bvhtree import BVHTree  # noqa: E402

from mftr_blender import cc0_body, plates  # noqa: E402

WOOL = ((0.018, 0.026, 0.060), "cloth")
RIB = ((0.036, 0.048, 0.098), "cloth")

# Up the body: (m, off the skin, half its width at most). Above the armpits the width is held to the chest's, so
# the rings close over the shoulders instead of running out along the arms.
RINGS = [(0.875, 0.012, 0.30), (0.905, 0.017, 0.30), (0.945, 0.012, 0.30), (1.02, 0.013, 0.30), (1.10, 0.013, 0.30),
         (1.18, 0.013, 0.190), (1.26, 0.013, 0.188), (1.33, 0.013, 0.184), (1.385, 0.012, 0.165), (1.412, 0.012, 0.115),
         (1.422, 0.018, 0.090), (1.434, 0.018, 0.090), (1.438, 0.006, 0.090)]
RIBBED = (0, 1, 9, 10, 11)
SIDES = 20
# Down the left arm: (middle, off the skin); the right mirrors it.
SLEEVE = [((0.165, 0.022, 1.375), 0.004), ((0.195, 0.018, 1.330), 0.005), ((0.218, 0.015, 1.275), 0.006),
          ((0.238, 0.013, 1.225), 0.009), ((0.254, 0.011, 1.180), 0.012), ((0.266, 0.009, 1.150), 0.010)]


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    objs = []
    bm, faces = bmesh.new(), {}
    centres = [plates.ray_centre(tree, min(z, 1.46), (0.0, 0.0)) for z, _l, _w in RINGS]
    grid = []
    for (z, _lift, wide), c in zip(RINGS, centres):
        row = []
        for k in range(SIDES):
            a = 2 * math.pi * k / SIDES
            d = Vector((math.sin(a), -math.cos(a), 0.0))
            o = Vector((c.x, c.y, z))
            hit, _n, _i, _d = tree.ray_cast(o, d)
            dist = (hit - o).length if hit is not None else 0.10
            row.append([o, d, min(dist, wide / max(abs(d.x), 1e-3))])
        grid.append(row)
    plates._smooth(grid, True, 2)
    v = [[bm.verts.new(o + d * (dist + RINGS[r][1])) for o, d, dist in row] for r, row in enumerate(grid)]
    for r in range(len(v) - 1):
        for k in range(SIDES):
            k2 = (k + 1) % SIDES
            faces[bm.faces.new((v[r][k], v[r][k2], v[r + 1][k2], v[r + 1][k]))] = RIB if r in RIBBED else WOOL
    objs.append(plates.finish(bm, faces, lambda c: Vector((0.0, 0.01, c.z)), 0.004, "body", inner="none"))
    bm, faces, mids = bmesh.new(), {}, []
    for s in (1, -1):
        pts = [(s * x, y, z) for (x, y, z), _l in SLEEVE]
        mids += pts
        plates.tube(bm, faces, tree, pts, (0.0, -1.0, 0.0), 12, lambda i, _c: SLEEVE[i][1], lambda _i, _c: WOOL, smooth=2,
                    caps=(False, False), reach=0.12)
    objs.append(plates.finish(bm, faces, lambda c: Vector(min(mids, key=lambda p: (Vector(p) - c).length)), 0.004, "sleeves",
                              inner="none"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
