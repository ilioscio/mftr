# SPDX-License-Identifier: AGPL-3.0-or-later
"""A pleated apron (Troth's): undyed linen in knife pleats from a high waist to the ankles, close
over the hips and wide at the hem, its hem bound in chalk white over jet black; a band of black
cord round the waist over a team-colored one, its two ends hanging in front.

Plates (`mftr_blender.plates`), hung from a ring stood off the hips as the rag skirt is, but one
cloth all round: every other column stands in, so it falls in folds.

    blender -b --python art/wardrobe/waist/pleated_apron/build.py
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

LINEN = ((0.52, 0.45, 0.34), "cloth")
FOLD = ((0.36, 0.30, 0.22), "cloth")
JET = ((0.012, 0.011, 0.014), "cloth")
CHALK = ((0.86, 0.83, 0.75), "cloth")
TEAM = ((1.0, 1.0, 1.0), "accent")

PLEATS = 14
TOP, BOTTOM = 1.035, 0.135
LIFT = 0.022
# How far out it is, as a share of the hips' ring, at each row down: close, then wide.
ROWS = [(1.035, 1.00), (0.91, 1.22), (0.79, 1.44), (0.66, 1.62), (0.52, 1.76), (0.36, 1.90), (0.195, 2.02), (0.165, 2.05),
        (0.135, 2.08)]
DEEP = 0.036                     # how deep the pleats are at the hem (m); less further up
THICKNESS = 0.005


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    centre = plates.ray_centre(tree, 1.0, (0.0, 0.0))
    n = PLEATS * 2

    def skin(z, a):
        o = Vector((centre.x, centre.y, z))
        hit, _n, _i, _d = tree.ray_cast(o, Vector((math.sin(a), -math.cos(a), 0.0)))
        return (hit - o).length if hit is not None and (hit - o).length < 0.26 else 0.15

    # The ring it hangs from: what the hips and the seat need of it, smoothed.
    ring = []
    for c in range(n):
        a = 2 * math.pi * c / n
        ring.append(max((skin(z, a) + LIFT) / k for z, k in ROWS[:4]))
    for _ in range(4):
        ring = [max(ring[c], (ring[c - 1] + 2 * ring[c] + ring[(c + 1) % n]) / 4) for c in range(n)]

    bm, faces = bmesh.new(), {}
    grid = []
    for z, k in ROWS:
        t = (TOP - z) / (TOP - BOTTOM)
        row = []
        for c in range(n):
            # A knife pleat: the inner edge lies under the next fold, not halfway between two.
            a = 2 * math.pi * (c + (0.30 if c % 2 else 0.0)) / n
            r = ring[c] * k - (DEEP * min(1.0, 0.12 + t) if c % 2 else 0.0)
            row.append(bm.verts.new((centre.x + math.sin(a) * r, centre.y - math.cos(a) * r, z)))
        grid.append(row)
    last = len(ROWS) - 2
    for r in range(len(ROWS) - 1):
        for c in range(n):
            c2 = (c + 1) % n
            color = CHALK if r == last else JET if r == last - 1 else FOLD if c % 2 else LINEN
            faces[bm.faces.new((grid[r][c], grid[r][c2], grid[r + 1][c2], grid[r + 1][c]))] = color
    objs = [plates.finish(bm, faces, lambda p: Vector((centre.x, centre.y, p.z)), THICKNESS, "apron")]

    # The band at the waist: a team-colored strip, and three turns of cord over it.
    bm, faces = bmesh.new(), {}

    def at(c, z, out):
        a = 2 * math.pi * c / n
        r = ring[c % n] * 1.0 + out
        return Vector((centre.x + math.sin(a) * r, centre.y - math.cos(a) * r, z))

    rows = [[bm.verts.new(at(c, z, 0.010)) for c in range(0, n, 2)] for z in (1.058, 1.012)]
    m = len(rows[0])
    for c in range(m):
        faces[bm.faces.new((rows[0][c], rows[0][(c + 1) % m], rows[1][(c + 1) % m], rows[1][c]))] = TEAM
    objs.append(plates.finish(bm, faces, lambda p: Vector((centre.x, centre.y, p.z)), 0.004, "team"))
    bm, faces = bmesh.new(), {}
    for z, r, color in ((1.066, 0.011, JET), (1.004, 0.012, JET), (0.984, 0.010, CHALK)):
        rings = []
        for c in range(0, n, 2):
            p = at(c, z, 0.013)
            out = (p - Vector((centre.x, centre.y, z))).normalized()
            rings.append([bm.verts.new(p + (out * math.cos(q) + Vector((0, 0, 1)) * math.sin(q)) * r)
                          for q in (0.0, math.pi / 2, math.pi, 3 * math.pi / 2)])
        for i in range(m):
            lo, hi = rings[i], rings[(i + 1) % m]
            for q in range(4):
                faces[bm.faces.new((lo[q], hi[q], hi[(q + 1) % 4], lo[(q + 1) % 4]))] = color
    objs.append(plates.finish(bm, faces, None, None, "cords"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
