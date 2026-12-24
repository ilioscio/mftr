# SPDX-License-Identifier: AGPL-3.0-or-later
"""Ember's boots: slim soot-black leather to under the knee, pointed toes turning up a little,
thin soles, a gold hem round the top and a gold plate domed over each knee.

Made as the shadow boots are (`feet/shadow_boots`, `mftr_blender.plates`): the feet are the
shared boot foot (`plates.foot`) with its toes drawn out, the shafts lathed round each leg from
over the foot's top, a little fuller toward the top; the knee plates domes in front of the knees (the veteran's boots' cops, smaller).

    blender -b --python art/wardrobe/feet/ember_boots/build.py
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

BLACK = ((0.05, 0.045, 0.045), "cloth")
SOLE = ((0.11, 0.07, 0.05), "cloth")
GOLD = ((0.60, 0.40, 0.12), "metal")

# The shared foot, its toes drawn out to a point turning up a little.
STATIONS = plates.FOOT[:7] + [(-0.126, 0.230, 0.044, 0.050), (-0.152, 0.229, 0.027, 0.043), (-0.178, 0.228, 0.013, 0.041)]
TIP = (-0.200, 0.228, 0.036)

# The shaft's rings (m up), from over the foot's top to under the knee, a gold hem at the top.
RINGS = [0.085, 0.13, 0.24, 0.35, 0.415, 0.435]
SHAFT_SIDES = 8
# The knee plates: a shallow cap in front of each reference knee (its middle at x 0.125, y 0.016,
# z 0.485), a little behind and below it so the cap lies flat over the kneecap.
KNEE = Vector((0.125, 0.030, 0.470))
PLATE = (0.098, 0.056, 0.074)   # along its axis (forward), across, and up


def ring_lift(r):
    z = RINGS[r]
    lift = 0.012 + 0.010 * max(0.0, z - 0.13) / 0.30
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
        plates.foot(bm, faces, s, lambda _i, part: SOLE if part == "sole" else BLACK, STATIONS, TIP)
    objs.append(plates.finish(bm, faces, None, None, "feet"))
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        centres = {z: leg_centre(tree, z, s) for z in RINGS}
        plates.lathe(bm, faces, tree, len(RINGS) - 1, [360.0 * c / SHAFT_SIDES for c in range(SHAFT_SIDES)],
                     lambda r, _a: RINGS[r], lambda z, centres=centres: centres[z], lambda r, _c: ring_lift(r),
                     lambda r, _c: GOLD if r == len(RINGS) - 2 else BLACK, smooth=4)
    objs.append(plates.finish(bm, faces, lambda c: leg_centre(tree, c.z, math.copysign(1.0, c.x)), 0.004, "shafts"))
    # The knee plates.
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        d = plates.Dome((s * KNEE.x, KNEE.y, KNEE.z), (0.0, -1.0, -0.12), (1.0, 0.0, 0.0), PLATE)
        plates.dome(bm, faces, d, lambda _ph: 0.95, 3, 8, GOLD)
    objs.append(plates.finish(bm, faces, lambda c: Vector((math.copysign(KNEE.x, c.x), KNEE.y, KNEE.z)), 0.004, "plates"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
