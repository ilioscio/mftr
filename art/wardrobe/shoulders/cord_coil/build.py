# SPDX-License-Identifier: AGPL-3.0-or-later
"""Coils of cord (Troth's): a hank of thick cord worn over the right shoulder only, across the
chest and the back to the left hip: four turns side by side, three jet black, one chalk white,
bound together on the breast with a walnut toggle.

Plates (`mftr_blender.plates`): each turn a tube along where a slanting plane cuts the reference
body, stood off it.

    blender -b --python art/wardrobe/shoulders/cord_coil/build.py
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

JET = ((0.012, 0.011, 0.014), "cloth")
JET_WORN = ((0.045, 0.042, 0.050), "cloth")
CHALK = ((0.86, 0.83, 0.75), "cloth")
WALNUT = ((0.19, 0.105, 0.060), "cloth")

# The hank's plane: through the shoulder's top and the other hip. The character's right is -x.
TOP, LOW = Vector((-0.115, 0.0, 1.40)), Vector((0.165, 0.0, 1.03))
TURNS = [(-0.034, 0.018, JET), (-0.010, 0.019, JET_WORN), (0.014, 0.018, CHALK), (0.037, 0.017, JET)]
AROUND, SIDES = 30, 5
LIFT = 0.024


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    along = (LOW - TOP).normalized()
    across = Vector((along.z, 0.0, -along.x))           # in the front view, square to the hank
    if across.x < 0:
        across = -across
    mid = (TOP + LOW) / 2
    mid.y = plates.ray_centre(tree, mid.z, (0.0, 0.0)).y
    bm, faces = bmesh.new(), {}
    toggle = []
    for offset, r, color in TURNS:
        o = mid + across * offset
        dist = []
        for i in range(AROUND):
            a = 2 * math.pi * i / AROUND
            d = along * math.cos(a) + Vector((0.0, -1.0, 0.0)) * math.sin(a)
            hit, _n, _i, _d = tree.ray_cast(o, d)
            reach = (hit - o).length if hit is not None else 0.2
            dist.append((d, min(reach, 0.30)))
        # A cord bridges a hollow: smoothed, never inside the skin.
        skin = [x for _d, x in dist]
        run = skin[:]
        for _ in range(6):
            run = [max(skin[i], (run[i - 1] + 2 * run[i] + run[(i + 1) % AROUND]) / 4) for i in range(AROUND)]
        path = [o + d * (run[i] + LIFT + 0.006 * math.sin(i * 2.1 + offset * 90)) for i, (d, _x) in enumerate(dist)]
        toggle.append(path[AROUND // 4 + 1])
        rings = []
        for i, p in enumerate(path):
            t = (path[(i + 1) % AROUND] - path[i - 1]).normalized()
            out = (p - o).normalized()
            out = (out - t * out.dot(t)).normalized()
            side = t.cross(out)
            rings.append([bm.verts.new(p + (out * math.cos(q) + side * math.sin(q)) * r)
                          for q in (2 * math.pi * k / SIDES + 0.5 * i for k in range(SIDES))])
        # (Each ring turned a little on from the last: the twist of a cord. The seam meets a turn later.)
        for i in range(AROUND):
            lo, hi = rings[i], rings[(i + 1) % AROUND]
            shift = 0
            if i == AROUND - 1:
                shift = min(range(SIDES), key=lambda n: (hi[n % SIDES].co - lo[0].co).length)
            for k in range(SIDES):
                f = bm.faces.new((lo[k], lo[(k + 1) % SIDES], hi[(k + 1 + shift) % SIDES], hi[(k + shift) % SIDES]))
                faces[f] = color
    cords = plates.finish(bm, faces, None, None, "cords")
    # The toggle and its lashing across the four turns on the breast.
    bm, faces = bmesh.new(), {}
    at = sum(toggle, Vector()) / len(toggle) + Vector((0.0, -0.020, 0.0))
    peg = plates.Dome(at, across, (0.0, -1.0, 0.0), (0.072, 0.013, 0.013))
    plates.dome(bm, faces, peg, lambda _ph: math.pi, 5, 6, WALNUT)
    wrap = plates.Dome(at + Vector((0.0, 0.004, 0.0)), across, (0.0, -1.0, 0.0), (0.020, 0.022, 0.024))
    plates.dome(bm, faces, wrap, lambda _ph: math.pi, 4, 6, CHALK)
    objs = [cords, plates.finish(bm, faces, None, None, "toggle")]
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
