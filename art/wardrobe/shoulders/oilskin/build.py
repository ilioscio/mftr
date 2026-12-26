# SPDX-License-Identifier: AGPL-3.0-or-later
"""A short oilskin cape (Kedge's): stiff weathered ochre from the neck to above the elbows, longer
behind, a collar standing up round the back of the neck and open at the throat, lined in navy; a
storm flap down the front closed by two wooden toggles; a darker, wetter hem.

The grave shawl's build (`shoulders/grave_shawl`): each ray cast in from outside, so below the
shoulders it lies over the arms. Oilskin is stiff: it stands off the body as it goes down, in a few
broad folds.

    blender -b --python art/wardrobe/shoulders/oilskin/build.py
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

OCHRE = ((0.36, 0.205, 0.060), "cloth")
OCHRE_DARK = ((0.190, 0.098, 0.032), "cloth")
NAVY = ((0.018, 0.026, 0.060), "cloth")
WOOD = ((0.40, 0.25, 0.13), "cloth")
ROPE = ((0.60, 0.52, 0.37), "cloth")

TOP, DIP = 1.440, 0.050
FRONT, SIDE, BACK = 1.150, 1.235, 1.060
COLS, ROWS = 28, 6
LIFT_TOP, LIFT_HEM = 0.022, 0.052
FOLDS, FOLD = 7, 0.011           # broad folds round it, and how deep at the hem
COLLAR, FLARE = 0.075, 0.030     # how high the collar stands behind, and how far out
THICKNESS = 0.007


def near(a):
    """1 at the front, 0 at the back."""
    return (1 + math.cos(math.radians(a))) / 2


def top_z(a):
    return TOP - DIP * near(a) ** 2


def hem_z(a):
    side = math.sin(math.radians(a)) ** 2
    z = FRONT + (SIDE - FRONT) * side
    k = 1 - near(a)
    return z + (BACK - z) * max(0.0, (k - 0.5) / 0.5) ** 1.2


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    centres = {}

    def centre(z):
        k = round(z, 3)
        if k not in centres:
            centres[k] = plates.ray_centre(tree, min(max(z, 1.30), 1.44), (0.0, 0.0))
        c = centres[k]
        return Vector((c.x, c.y, z))

    angles = [360.0 * c / COLS for c in range(COLS)]
    grid = []
    for r in range(ROWS + 1):
        row = []
        for a in angles:
            t = r / ROWS
            # The last row but one is the darker hem's edge.
            t = [0.0, 0.16, 0.34, 0.54, 0.74, 0.90, 1.0][r]
            z = top_z(a) + (hem_z(a) - top_z(a)) * t
            d = Vector((math.sin(math.radians(a)), -math.cos(math.radians(a)), 0.0))
            o = centre(z)
            hit, _n, _i, _d = tree.ray_cast(o + d * 0.8, -d)
            dist = (hit - o).dot(d) if hit is not None else 0.12
            row.append([o, d, max(dist, 0.04)])
        grid.append(row)
    plates._smooth(grid, True, 7)

    def lift(r, c):
        t = r / ROWS
        fold = FOLD * t * math.cos(math.radians(angles[c]) * FOLDS)
        return LIFT_TOP + (LIFT_HEM - LIFT_TOP) * min(1.0, t * 1.8) + fold

    bm, faces = bmesh.new(), {}
    verts = [[bm.verts.new(o + d * (dist + lift(r, c))) for c, (o, d, dist) in enumerate(row)]
             for r, row in enumerate(grid)]
    for r in range(ROWS):
        for c in range(COLS):
            c2 = (c + 1) % COLS
            f = bm.faces.new((verts[r][c], verts[r][c2], verts[r + 1][c2], verts[r + 1][c]))
            faces[f] = OCHRE_DARK if r == ROWS - 1 else OCHRE
    fronts = [verts[r][0].co.copy() for r in range(ROWS + 1)]
    necks = [(verts[0][c].co.copy(), grid[0][c][1]) for c in range(COLS)]
    objs = [plates.finish(bm, faces, lambda p: centre(p.z), THICKNESS, "cape", inner="edge")]

    # The collar: up from the cape's top, higher behind, two leaves that part at the throat. Navy
    # inside, ochre out: two skins back to back.
    bm, faces = bmesh.new(), {}
    first, last = 3, COLS - 3
    rows = []
    for k in (0.0, 0.55, 1.0):
        ring = []
        for c in range(first, last + 1):
            p, d = necks[c]
            h = COLLAR * (0.55 + 0.45 * (1 - near(angles[c])) ** 0.7) * k
            ring.append(p - d * 0.004 + Vector((0, 0, h)) + d * (FLARE * k ** 1.6))
        rows.append(ring)
    for skin, col in ((0.004, OCHRE), (-0.004, NAVY)):
        g = [[bm.verts.new(p + necks[first + i][1] * skin) for i, p in enumerate(ring)] for ring in rows]
        for r in range(2):
            for i in range(last - first):
                q = (g[r][i], g[r][i + 1], g[r + 1][i + 1], g[r + 1][i])
                faces[bm.faces.new(q if skin > 0 else q[::-1])] = col
        if skin > 0:
            outer = g
        else:
            for i in range(last - first):
                faces[bm.faces.new((outer[2][i], outer[2][i + 1], g[2][i + 1], g[2][i]))] = OCHRE_DARK
            for i in (0, last - first):
                for r in range(2):
                    faces[bm.faces.new((outer[r][i], outer[r + 1][i], g[r + 1][i], g[r][i]))] = OCHRE_DARK
    objs.append(plates.finish(bm, faces, None, None, "collar"))

    # The storm flap down the front, and its toggles on their loops.
    bm, faces = bmesh.new(), {}
    rail = []
    for r, p in enumerate(fronts):
        w = 0.030
        rail.append([bm.verts.new(p + Vector((x, y, 0.0))) for x, y in ((-w, 0.012), (-w, -0.007), (w, -0.007), (w, 0.012))])
    for a, b in zip(rail, rail[1:]):
        for i in range(3):
            faces[bm.faces.new((a[i], a[i + 1], b[i + 1], b[i]))] = OCHRE_DARK
    faces[bm.faces.new(rail[0])] = OCHRE_DARK
    faces[bm.faces.new(rail[-1][::-1])] = OCHRE_DARK
    for t in (1.0, 3.0):
        r = int(t)
        at = fronts[r].lerp(fronts[r + 1], 0.35) + Vector((0.0, -0.016, 0.0))
        peg = plates.Dome(at, (1.0, 0.0, 0.10), (0.0, -1.0, 0.0), (0.044, 0.012, 0.012))
        plates.dome(bm, faces, peg, lambda _ph: math.pi, 4, 6, WOOD)
        loop = plates.Dome(at + Vector((0.0, 0.004, 0.0)), (0.0, -1.0, 0.0), (0.0, 0.0, 1.0), (0.014, 0.017, 0.013))
        plates.dome(bm, faces, loop, lambda _ph: math.pi / 2, 2, 6, ROPE)
    objs.append(plates.finish(bm, faces, None, None, "flap"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
