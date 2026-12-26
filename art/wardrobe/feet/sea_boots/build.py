# SPDX-License-Identifier: AGPL-3.0-or-later
"""Sea boots (Kedge's): heavy tarred leather to the knee, their long tops folded down over the
shin in a broad cuff that shows its pale canvas lining, a rope's turn round the ankle, thick
soles. The veteran's boots' build (`mftr_blender.plates`), without iron.

    blender -b --python art/wardrobe/feet/sea_boots/build.py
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

TAR = ((0.060, 0.062, 0.070), "cloth")
CANVAS = ((0.50, 0.43, 0.31), "cloth")
CANVAS_DARK = ((0.34, 0.28, 0.19), "cloth")
SOLE = ((0.10, 0.07, 0.05), "cloth")
ROPE = ((0.60, 0.52, 0.37), "cloth")

# The shaft's rings: (m up, off the skin). Up to the knee, then folded outward and back down.
SHAFT = [(0.085, 0.026), (0.112, 0.022), (0.134, 0.026), (0.156, 0.022), (0.24, 0.018), (0.34, 0.017), (0.43, 0.013),
         (0.446, 0.017), (0.444, 0.030), (0.39, 0.042), (0.325, 0.052)]
ANKLE = (1, 2)          # the rope's turns, between these rings
FOLD, HEM = 7, 9        # the lining shows from here, and its darker hem
SIDES = 10


def color(r):
    if r in ANKLE:
        return ROPE
    if r >= HEM:
        return CANVAS_DARK
    return CANVAS if r >= FOLD else TAR


def shafts(tree):
    objs = []
    for s in (1, -1):
        bm, faces = bmesh.new(), {}
        centres = {z: plates.ray_centre(tree, z, (s * 0.165, 0.04)) for z, _l in SHAFT}
        plates.lathe(bm, faces, tree, len(SHAFT) - 1, [360.0 * c / SIDES for c in range(SIDES)],
                     lambda r, _a: SHAFT[r][0], lambda z, centres=centres: centres[z], lambda r, _c: SHAFT[r][1],
                     lambda r, _c: color(r), smooth=3)
        # Out from the leg's middle at mid height: the fold's top faces up and out, never in.
        objs.append(plates.finish(bm, faces, lambda c: plates.ray_centre(tree, min(c.z, 0.40) - 0.03,
                                                                         (math.copysign(0.165, c.x), 0.04), rounds=1),
                                  0.005, "shaft", inner="edge"))
    return objs


def feet():
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        plates.foot(bm, faces, s, lambda _i, part: SOLE if part == "sole" else TAR, bulk=0.011)
    return plates.finish(bm, faces, None, None, "feet")


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    objs = [feet()] + shafts(tree)
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
