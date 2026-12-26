# SPDX-License-Identifier: AGPL-3.0-or-later
"""A harbor hand's belt (Kedge's): a stiff leather apron to mid-thigh in front, a band of the team's
color, and over it two thick turns of bleached rope knotted at the front with both ends hanging; a
coil of line at the left hip and a wooden fid through the rope at the right.

Lathed round the reference body (`mftr_blender.plates`), the hanging things closed pieces.

    blender -b --python art/wardrobe/waist/rope_belt/build.py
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

LEATHER = ((0.24, 0.14, 0.075), "cloth")
LEATHER_DARK = ((0.13, 0.075, 0.042), "cloth")
ACCENT = ((0.50, 0.50, 0.50), "accent")
ROPE = ((0.60, 0.52, 0.37), "cloth")
ROPE_DARK = ((0.42, 0.34, 0.22), "cloth")
WOOD = ((0.40, 0.25, 0.13), "cloth")

# The belt's rings (m up, off the skin): the leather's edge, the team's band, the rope's two turns.
BELT = [(0.905, 0.026), (0.922, 0.030), (0.946, 0.030), (0.948, 0.036), (0.960, 0.054), (0.976, 0.056), (0.988, 0.040),
        (0.998, 0.054), (1.014, 0.054), (1.026, 0.034)]
SIDES = 20
APRON = [0.930, 0.83, 0.72, 0.605, 0.588]
APRON_HALF = [42.0, 50.0, 52.0, 50.0, 48.0]
APRON_LIFT = [0.024, 0.034, 0.046, 0.056, 0.058]


def twist(bm, faces, path, radius, sides=6):
    """A rope along `path`: a tube whose sides turn light and dark in a spiral, closed."""
    pts = [Vector(p) for p in path]
    rings = []
    u = None
    for i, p in enumerate(pts):
        t = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        u = (t.orthogonal() if u is None else u - t * u.dot(t)).normalized()
        w = t.cross(u)
        k = 0.7 if i in (0, len(pts) - 1) else 1.0
        rings.append([bm.verts.new(p + (u * math.cos(2 * math.pi * j / sides) + w * math.sin(2 * math.pi * j / sides))
                                   * radius * k) for j in range(sides)])
    for i in range(len(rings) - 1):
        for j in range(sides):
            j2 = (j + 1) % sides
            f = bm.faces.new((rings[i][j], rings[i][j2], rings[i + 1][j2], rings[i + 1][j]))
            faces[f] = ROPE_DARK if (i + j) % 3 == 0 else ROPE
    faces[bm.faces.new(rings[0][::-1])] = ROPE
    faces[bm.faces.new(rings[-1])] = ROPE


def build():
    bpy.ops.wm.read_homefile(use_empty=True)
    body = cc0_body.load("male")
    me = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(p.vertices) for p in me.polygons])
    objs = []
    bm, faces = bmesh.new(), {}

    def color(r, c):
        if r < 2:
            return LEATHER if r == 0 else ACCENT
        if r == 2:
            return LEATHER
        return ROPE_DARK if (c * 2 + r) % 4 == 0 else ROPE
    plates.lathe(bm, faces, tree, len(BELT) - 1, [360.0 * c / SIDES for c in range(SIDES)], lambda r, _a: BELT[r][0],
                 lambda z: plates.ray_centre(tree, z, (0.0, 0.0)), lambda r, _c: BELT[r][1], color, smooth=4)
    objs.append(plates.finish(bm, faces, lambda c: Vector((0.0, 0.0, c.z)), 0.006, "belt", inner="none"))

    # The apron: a stiff sheet from the belt to mid-thigh, across the front.
    bm, faces = bmesh.new(), {}
    grid = []
    for r, z in enumerate(APRON):
        row = []
        for c in range(9):
            a = math.radians(APRON_HALF[r] * (c / 4 - 1))
            d = Vector((math.sin(a), -math.cos(a), 0.0))
            o = Vector((0.0, 0.0, z))
            hit, _n, _i, _d = tree.ray_cast(o + d * 0.8, -d)
            # Between the thighs the ray falls through: the apron spans them.
            dist = (hit - o).dot(d) if hit is not None else 0.0
            row.append([o, d, min(max(dist, 0.105), 0.20)])
        grid.append(row)
    plates._smooth(grid, False, 5)
    v = [[bm.verts.new(o + d * (dist + APRON_LIFT[r])) for o, d, dist in row] for r, row in enumerate(grid)]
    for r in range(len(APRON) - 1):
        for c in range(8):
            edge = r == len(APRON) - 2 or c in (0, 7)
            faces[bm.faces.new((v[r][c], v[r][c + 1], v[r + 1][c + 1], v[r + 1][c]))] = LEATHER_DARK if edge else LEATHER
    objs.append(plates.finish(bm, faces, lambda c: Vector((0.0, 0.05, c.z)), 0.006, "apron"))

    # The knot and its ends; the coil at the left hip; the fid at the right.
    bm, faces = bmesh.new(), {}

    def at(a, z, off):
        d = Vector((math.sin(math.radians(a)), -math.cos(math.radians(a)), 0.0))
        # Out from inside the hips: from outside it would meet the arm hanging beside them.
        hit, _n, _i, _d = tree.ray_cast(Vector((0, 0, z)), d)
        return hit + d * off
    knot = plates.Dome(at(8, 0.987, 0.052), (0.1, -1.0, 0.0), (1.0, 0.0, 0.3), (0.030, 0.040, 0.034))
    plates.dome(bm, faces, knot, lambda _ph: math.pi, 5, 8, ROPE, rim=ROPE_DARK)
    for a, low in ((3, 0.80), (15, 0.74)):
        top = at(a, 0.97, 0.066)
        twist(bm, faces, [top, top + Vector((0, -0.012, -0.06)), Vector((top.x * 1.1, top.y - 0.014, (top.z + low) / 2)),
                          Vector((top.x * 1.15, top.y - 0.008, low))], 0.014)
    hip = at(82, 0.90, 0.062) - Vector((0.0, 0.0, 0.05))
    for k in range(3):
        o = hip + Vector((0.010 * k - 0.004, 0.012 * (k - 1), 0.0))
        twist(bm, faces, [o + Vector((0.012 * math.sin(t * 2), math.sin(t) * (0.066 + 0.005 * k), math.cos(t) * (0.094 + 0.006 * k)))
                          for t in [2 * math.pi * i / 12 for i in range(13)]], 0.013, sides=5)
    fid = plates.Dome(at(-74, 0.90, 0.058), (-0.05, 0.10, -1.0), (0.0, 1.0, 0.0), (0.135, 0.020, 0.020))
    plates.dome(bm, faces, fid, lambda _ph: math.pi, 6, 6, WOOD)
    objs.append(plates.finish(bm, faces, None, None, "gear"))
    bpy.data.objects.remove(body)
    plates.save(objs, os.path.join(HERE, "item.blend"))


build()
