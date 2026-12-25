# SPDX-License-Identifier: AGPL-3.0-or-later
"""A veteran's tabard (22 §4, M1; Rook's): long crimson panels front and back, hanging from a
band round the waist to just above the knee, open at the sides from the hip down, their edges and hems
in a darker crimson.

Made of plates, not simulated (its first version was: its edges came out ragged and its trim in
zigzags): the band is lathed over the hips and the gambeson, the panels grow out of its foot (one
piece: laid over or under it, their top edge showed as a seam) and hang straight from the furthest
point under them, in a few soft folds that deepen toward the hem.

    blender -b --python art/wardrobe/waist/veteran_tabard/build.py
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WARDROBE = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

import bmesh  # noqa: E402
import bpy  # noqa: E402
from mathutils import Vector  # noqa: E402
from mathutils.bvhtree import BVHTree  # noqa: E402

from mftr_blender import cc0_body, plates  # noqa: E402

CRIMSON = ((0.55, 0.06, 0.06), "cloth")
CRIMSON_DARK = ((0.28, 0.035, 0.04), "cloth")

# The band's rings (m up), the top one a dark binding; its sides, a side's middle at the front.
BAND = [0.850, 0.915, 0.990, 1.015]
BAND_LIFT = 0.020
# The panels: columns across (a fraction of the half-width; the outer ones the trim), rows down
# from under the band to the hem, the last the hem's trim.
ACROSS = [-1.0, -0.86, -0.45, 0.0, 0.45, 0.86, 1.0]
TOP, HEM = BAND[0], 0.505
ROWS = [0.80, 0.735, 0.67, 0.60, 0.532, 0.505]
HALF_TOP, HALF_HEM = 0.150, 0.165
LIFT = 0.036
POINT = 0.030      # how much lower the hem's middle hangs than its corners
FOLD = 0.013       # the folds' depth at the hem
THICKNESS = 0.006
SPREAD = 43.0      # how far round the band (degrees) a panel's edge leaves it


def tree_of(body):
    """The body without its arms, and the gambeson worn under the tabard, as one surface."""
    with bpy.data.libraries.load(os.path.join(WARDROBE, "torso/veteran_gambeson", "item.blend"), link=False) as (_src, dst):
        dst.objects = ["item"]
    under = dst.objects[0]
    pts, polys = [], []
    for me in (body.data, under.data):
        base = len(pts)
        pts += [v.co.copy() for v in me.vertices]
        polys += [tuple(base + i for i in p.vertices) for p in me.polygons
                  if not any(abs(me.vertices[i].co.x) > 0.26 for i in p.vertices)]
    bpy.data.objects.remove(under)
    return BVHTree.FromPolygons(pts, polys)


def panel(bm, faces, tree, way, foot):
    """The front panel (`way` -1) or the back one (1), from the band's foot (its points, by column)."""
    grid = []
    for u, start in zip(ACROSS, foot):
        col, furthest = [], start.co.y * way
        for z in ROWS:
            f = (TOP - z) / (TOP - HEM)
            wide = u * (HALF_TOP + (HALF_HEM - HALF_TOP) * f)
            x = start.co.x + (wide - start.co.x) * min(1.0, f * 2.0)
            hit, _n, _i, _d = tree.ray_cast(Vector((x, way * 1.0, z)), Vector((0.0, -way, 0.0)))
            if hit is not None:
                furthest = max(furthest, hit.y * way + LIFT * min(1.0, 0.6 + f))
            fold = FOLD * f * math.cos(u * math.pi * 2.0)
            col.append(Vector((x, way * (furthest + fold), z - POINT * f * (1.0 - abs(u)))))
        grid.append(col)
    # No kink where it leaves the hips: smoothed across, never inward.
    for _ in range(3):
        old = [[p.y * way for p in col] for col in grid]
        for c in range(len(grid)):
            for r in range(len(ROWS)):
                near = [old[k][r] for k in (c - 1, c + 1) if 0 <= k < len(grid)]
                grid[c][r].y = way * max(old[c][r], sum(near) / len(near) * 0.5 + old[c][r] * 0.5)
    verts = [[start] + [bm.verts.new(p) for p in col] for start, col in zip(foot, grid)]
    for c in range(len(ACROSS) - 1):
        for r in range(len(ROWS)):
            trim = c in (0, len(ACROSS) - 2) or r == len(ROWS) - 1
            f = bm.faces.new((verts[c][r], verts[c + 1][r], verts[c + 1][r + 1], verts[c][r + 1]))
            faces[f] = CRIMSON_DARK if trim else CRIMSON


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    tree = tree_of(body)
    bm, faces = bmesh.new(), {}
    centres = {z: plates.ray_centre(tree, z, (0.0, 0.02)) for z in BAND}
    fan = [math.degrees(math.atan(u * math.tan(math.radians(SPREAD)))) for u in ACROSS]
    angles = fan + [66.0, 90.0, 114.0] + [180.0 + a for a in fan] + [246.0, 270.0, 294.0]
    rings = plates.lathe(bm, faces, tree, len(BAND) - 1, angles,
                         lambda r, _a: BAND[r], lambda z: centres[z], lambda _r, _c: BAND_LIFT,
                         lambda r, _c: CRIMSON_DARK if r == len(BAND) - 2 else CRIMSON, smooth=6)
    n = len(ACROSS)
    panel(bm, faces, tree, -1, rings[0][:n])
    panel(bm, faces, tree, 1, rings[0][n + 3:2 * n + 3][::-1])   # round the back, +x comes first

    def inside(c):
        if c.z > TOP:
            return Vector((0.0, 0.02, c.z))
        return Vector((c.x, 0.02, c.z))
    objs = [plates.finish(bm, faces, inside, THICKNESS, "tabard")]
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
