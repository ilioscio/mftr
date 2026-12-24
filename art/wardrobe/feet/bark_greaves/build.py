# SPDX-License-Identifier: AGPL-3.0-or-later
"""Bark greaves (Cairn's): heavy brown leather boots, thick soles, a dark strap across each
foot, shafts to under the knee bound at the top; and over each shin a greave of bark strips from
the ankle to the knee, each strip its own shade.

Made as Shade's boots are (`mftr_blender.plates`): the feet are tubes from the heel to the toes
round the reference feet, the shafts lathed round each leg from over the foot's top; the
greaves the front half of a second lathe, further out.

    blender -b --python art/wardrobe/feet/bark_greaves/build.py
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

BLACK = ((0.20, 0.13, 0.072), "cloth")      # the boots' leather
SOLE = ((0.12, 0.08, 0.05), "cloth")
WRAP = ((0.12, 0.075, 0.042), "cloth")     # straps and bands
# Vertex colors are linear; the tones sit close, and the grain (`plates.grain`) does the rest.
BARK = [((0.150, 0.088, 0.048), "cloth"), ((0.185, 0.112, 0.064), "cloth"), ((0.115, 0.066, 0.037), "cloth")]

# The shaft's rings (m up), from over the foot's top to under the knee: a band in the rows
# listed in WOUND, at the top.
RINGS = [0.085, 0.13, 0.25, 0.38, 0.44]
WOUND = {3}
SHAFT_SIDES = 8
# The greave: rings up the shin, the front half of the leg (columns within GREAVE_HALF degrees
# of the front), standing further out than the shaft.
GREAVE = [0.13, 0.24, 0.36, 0.47]
GREAVE_HALF = 80.0
GREAVE_LIFT = 0.030


# The foot's quads (`plates.foot`, heel to toes) that are straps across it.
STRAPS = {3, 5}


def foot_color(i, part):
    if part == "sole":
        return SOLE
    return WRAP if i in STRAPS else BLACK


def ring_lift(r):
    z = RINGS[r]
    lift = 0.016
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
        plates.foot(bm, faces, s, foot_color, bulk=0.004)
    objs.append(plates.finish(bm, faces, None, None, "feet"))
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        centres = {z: leg_centre(tree, z, s) for z in RINGS}
        plates.lathe(bm, faces, tree, len(RINGS) - 1, [360.0 * c / SHAFT_SIDES for c in range(SHAFT_SIDES)],
                     lambda r, _a: RINGS[r], lambda z, centres=centres: centres[z], lambda r, _c: ring_lift(r),
                     lambda r, _c: WRAP if r in WOUND else BLACK, smooth=4)
    objs.append(plates.finish(bm, faces, lambda c: leg_centre(tree, c.z, math.copysign(1.0, c.x)), 0.004, "shafts"))
    bm, faces = bmesh.new(), {}
    sides = 10

    def front(c):
        a = 360.0 * (c + 0.5) / sides
        return min(a, 360.0 - a) < GREAVE_HALF

    for s in (1, -1):
        centres = {z: leg_centre(tree, z, s) for z in GREAVE}
        plates.lathe(bm, faces, tree, len(GREAVE) - 1, [360.0 * c / sides for c in range(sides)],
                     lambda r, _a: GREAVE[r], lambda z, centres=centres: centres[z],
                     lambda r, c: GREAVE_LIFT + 0.003 * (c % 2), lambda r, c: BARK[c % 3] if front(c) else None,
                     smooth=4)
    objs.append(plates.finish(bm, faces, lambda c: leg_centre(tree, c.z, math.copysign(1.0, c.x)), 0.006, "greaves"))
    plates.grain(objs[-1], plates.BARK_GRAIN)
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
