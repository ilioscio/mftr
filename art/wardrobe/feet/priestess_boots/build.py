# SPDX-License-Identifier: AGPL-3.0-or-later
"""A priestess's boots (Lumen's): soft ivory leather to above the ankle, thin pale soles, two gold
straps across the foot, a gold cuff, and a gold anklet above it.

Made as the veteran's boots are (`mftr_blender.plates`): the feet are tubes from the heel to the
toes round the reference feet, the shafts lathed round each leg from over the foot's top to above
the ankle. (Open sandals came first, a sole and straps; on the slim masculine base the skin by
their edges came through them, 22 §4.8.)

    blender -b --python art/wardrobe/feet/priestess_boots/build.py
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

IVORY = ((0.60, 0.57, 0.52), "cloth")
SOLE = ((0.42, 0.34, 0.24), "cloth")
GOLD = ((0.70, 0.54, 0.22), "metal")

# The shaft's rings (m up), from over the foot's top to the cuff; the cuff's row gold, and an
# anklet above it, apart.
RINGS = [0.085, 0.12, 0.155, 0.17]
ANKLET = (0.20, 0.212)
SHAFT_SIDES = 8


# The foot's quads (`plates.foot`, heel to toes) that are straps across it.
STRAPS = {3, 6}


def foot_color(i, part):
    if part == "sole":
        return SOLE
    return GOLD if i in STRAPS else IVORY


def ring_lift(r):
    z = RINGS[r]
    lift = 0.014
    if z <= 0.12:
        # Over the foot's top edge, which it covers.
        lift += 0.008 * (0.12 - z) / 0.035
    return lift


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
        centres = {z: leg_centre(tree, z, s) for z in RINGS + list(ANKLET)}
        plates.lathe(bm, faces, tree, len(RINGS) - 1, [360.0 * c / SHAFT_SIDES for c in range(SHAFT_SIDES)],
                     lambda r, _a: RINGS[r], lambda z, centres=centres: centres[z], lambda r, _c: ring_lift(r),
                     lambda r, _c: GOLD if r == len(RINGS) - 2 else IVORY, smooth=4)
        plates.lathe(bm, faces, tree, 1, [360.0 * c / SHAFT_SIDES for c in range(SHAFT_SIDES)],
                     lambda r, _a: ANKLET[r], lambda z, centres=centres: centres[z], lambda _r, _c: 0.010,
                     lambda _r, _c: GOLD, smooth=2)
    objs.append(plates.finish(bm, faces, lambda c: leg_centre(tree, c.z, math.copysign(1.0, c.x)), 0.004, "shafts"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
