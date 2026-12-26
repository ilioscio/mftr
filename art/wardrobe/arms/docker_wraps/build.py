# SPDX-License-Identifier: AGPL-3.0-or-later
"""A docker's arms (Kedge's): a jersey's sleeves rolled up over the elbows in a thick double roll,
the great forearms bare below them, and a length of bleached rope wound round each forearm above the wrist, as those
wear it who haul on rope all day.

Tubes round the reference arm's own line (`mftr_blender.plates`), as the shadow wraps are.

    blender -b --python art/wardrobe/arms/docker_wraps/build.py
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
WOOL_LIGHT = ((0.036, 0.048, 0.098), "cloth")
ROPE = ((0.60, 0.52, 0.37), "cloth")
ROPE_DARK = ((0.42, 0.34, 0.22), "cloth")

# Down the left arm (measured on the CC0 male; the right mirrors it): (middle, off the skin, color
# to the next ring). The roll bulges twice; the skin shows to the rope's three turns.
ROLL = [((0.252, 0.011, 1.188), 0.010), ((0.258, 0.010, 1.172), 0.024), ((0.264, 0.009, 1.156), 0.028),
        ((0.269, 0.008, 1.143), 0.018), ((0.275, 0.007, 1.126), 0.029), ((0.281, 0.006, 1.108), 0.026),
        ((0.287, 0.005, 1.092), 0.010)]
TURNS = [((0.3181, -0.0077, 1.022), 0), ((0.3217, -0.0099, 1.014), 0.004), ((0.3252, -0.0123, 1.006), -0.001),
         ((0.3288, -0.0147, 0.998), 0.004), ((0.3323, -0.0173, 0.99), -0.001), ((0.3359, -0.0200, 0.982), 0.004),
         ((0.3390, -0.0224, 0.975), -0.001)]


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    objs = []
    # A roll stands off a bent elbow, so its inside shows at the edges; the rope's never does.
    for line, color, sides, inner in (
            (ROLL, lambda i, _c: WOOL_LIGHT if i in (0, 1, 2) else WOOL, 8, "edge"),
            (TURNS, lambda i, _c: ROPE if i in (0, 1, 4, 5) else ROPE_DARK, 8, "none")):
        bm, faces, mids = bmesh.new(), {}, []
        for s in (1, -1):
            pts = [(s * x, y, z) for (x, y, z), _l in line]
            mids += pts
            plates.tube(bm, faces, tree, pts, (0.0, -1.0, 0.0), sides, lambda i, _c, line=line: line[i][1], color,
                        smooth=2, caps=(False, False), reach=0.10)
        objs.append(plates.finish(bm, faces, lambda c, mids=mids: Vector(min(mids, key=lambda p: (Vector(p) - c).length)),
                                  0.004, "wraps", inner=inner))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
