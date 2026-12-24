# SPDX-License-Identifier: AGPL-3.0-or-later
"""A ranger's boots (22 §4; Vesper's, Wren's and Quill's): knee-high leather, a folded cuff in
lighter leather flaring at the top, a dark strap round the ankle and another over the foot, and
dark soles. The feet are the shared boot foot (`plates.foot`), the shafts lathed round each leg
from over the foot's top.

    blender -b --python art/wardrobe/feet/ranger_boots/build.py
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

LEATHER = ((0.36, 0.22, 0.12), "cloth")
CUFF = ((0.48, 0.33, 0.20), "cloth")
STRAP = ((0.20, 0.12, 0.07), "cloth")
SOLE = ((0.12, 0.08, 0.05), "cloth")

# The shaft's rings (m up), from over the foot's top to under the knee; the strap's row, and the
# cuff's, which stands out over the shaft and flares.
RINGS = [0.085, 0.130, 0.158, 0.235, 0.315, 0.375, 0.376, 0.440]
STRAP_ROW, CUFF_FROM = 1, 6
FLARE = 0.012
SHAFT_SIDES = 10

# The foot's quads (`plates.foot`, heel to toes) that are straps across it.
STRAPS = {3}


def foot_color(i, part):
    if part == "sole":
        return SOLE
    return STRAP if i in STRAPS else LEATHER



def ring_lift(r):
    z = RINGS[r]
    lift = 0.012
    if z <= 0.12:
        # Over the foot's top edge, which it covers.
        lift += 0.010 * (0.12 - z) / 0.035
    if r in (STRAP_ROW, STRAP_ROW + 1):
        lift += 0.003
    if r >= CUFF_FROM:
        lift += 0.007 + FLARE * (z - RINGS[CUFF_FROM]) / (RINGS[-1] - RINGS[CUFF_FROM])
    return lift


def ring_color(r):
    return CUFF if r >= CUFF_FROM - 1 else STRAP if r == STRAP_ROW else LEATHER


def leg_centre(tree, z, s):
    return plates.ray_centre(tree, z, (s * 0.165, 0.04))


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    objs = []
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        plates.foot(bm, faces, s, foot_color)
    objs.append(plates.finish(bm, faces, None, None, "feet"))
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        centres = {z: leg_centre(tree, z, s) for z in RINGS}
        plates.lathe(bm, faces, tree, len(RINGS) - 1, [360.0 * c / SHAFT_SIDES for c in range(SHAFT_SIDES)],
                     lambda r, _a: RINGS[r], lambda z, centres=centres: centres[z], lambda r, _c: ring_lift(r),
                     lambda r, _c: ring_color(r), smooth=4)
    objs.append(plates.finish(bm, faces, lambda c: leg_centre(tree, c.z, math.copysign(1.0, c.x)), 0.004, "shafts"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
