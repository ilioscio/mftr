# SPDX-License-Identifier: AGPL-3.0-or-later
"""A docker's arms (Kedge's): a jersey's sleeves rolled up over the elbows in a thick double roll,
the great forearms bare below them, and a length of bleached rope wound round each wrist, as those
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
TURNS = [((0.3355, -0.021, 0.985), 0.001), ((0.338, -0.023, 0.978), 0.008), ((0.3415, -0.025, 0.970), 0.003),
         ((0.345, -0.027, 0.962), 0.008), ((0.3485, -0.030, 0.954), 0.003), ((0.352, -0.033, 0.946), 0.008),
         ((0.355, -0.036, 0.939), 0.001)]
SIDES = 10


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    objs, mids = [], []
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        for line, color in ((ROLL, lambda i, _c: WOOL_LIGHT if i in (0, 1, 2) else WOOL),
                            (TURNS, lambda i, _c: ROPE if i in (0, 1, 4, 5) else ROPE_DARK)):
            pts = [(s * x, y, z) for (x, y, z), _l in line]
            mids += pts
            plates.tube(bm, faces, tree, pts, (0.0, -1.0, 0.0), SIDES, lambda i, _c, line=line: line[i][1], color,
                        smooth=2, caps=(False, False), reach=0.10)
    objs.append(plates.finish(bm, faces, lambda c: Vector(min(mids, key=lambda p: (Vector(p) - c).length)), 0.004, "wraps",
                              inner="none"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
