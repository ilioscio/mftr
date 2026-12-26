# SPDX-License-Identifier: AGPL-3.0-or-later
"""Kedge's anchor (docs/design/new-champion-kedge.md): what the last ship left behind. As tall as she
is: a wrought iron shank going to rust below, two arms curving up to broad flukes with a ridge down
each, a crossbeam of sea-worn wood in iron bands, a ring served in bleached rope with a frayed end,
and a few barnacles that came along.

It stands on its crown at the origin, its arms along x, the crossbeam along y, the ring at 2 m
(`client/scripts/kedge_fx.gd` puts it in her hands, throws it and plants it).

    blender -b --python art/props/kedge_anchor/build.py
    blender -b art/props/kedge_anchor/kedge_anchor.blend --python tools/blender/run.py -- export --id kedge_anchor --kind prop
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "tools", "blender")))

from mathutils import Vector  # noqa: E402

from mftr_blender import prop  # noqa: E402

IRON = (0.070, 0.074, 0.085)
WORN = (0.190, 0.195, 0.210)
RUST = (0.250, 0.092, 0.034)
RUST_DARK = (0.120, 0.045, 0.022)
WOOD = (0.215, 0.120, 0.056)
WOOD_PALE = (0.370, 0.275, 0.170)
ROPE = (0.600, 0.520, 0.370)
ROPE_DARK = (0.340, 0.265, 0.165)
SHELL = (0.560, 0.540, 0.480)
TALL = 2.0


def mix(a, b, t):
    t = max(0.0, min(1.0, t))
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def section(at, along, across, w, d):
    """A bar's section at `at`, square to `along`: `w` half across, `d` half the other way, its
    corners taken off."""
    t = Vector(along).normalized()
    u = (Vector(across) - t * t.dot(Vector(across))).normalized()
    v = t.cross(u)
    k = 0.45
    return [Vector(at) + u * (w * x) + v * (d * y)
            for x, y in ((1, k), (k, 1), (-k, 1), (-1, k), (-1, -k), (-k, -1), (k, -1), (1, -k))]


def bar(p, rings, colors, slot="metal", var=0.10, ends=(True, True)):
    for a, b, c in zip(rings, rings[1:], colors):
        p.quad_strip(a, b, slot, c, var)
    mid = sum((sum(r, Vector()) / len(r) for r in rings), Vector()) / len(rings)
    for r, c, on in ((rings[0], colors[0], ends[0]), (rings[-1], colors[-1], ends[1])):
        if on:
            p.face(r, slot, c, var, center=mid)


def arm(p, s):
    """One arm: from the crown out and up along an arc, ending in its bill."""
    mids, tangents = [], []
    for k in range(8):
        a = math.radians(4.0 + 86.0 * k / 7)
        mids.append(Vector((s * 0.80 * math.sin(a), 0.0, 0.10 + 0.76 * (1 - math.cos(a)))))
        tangents.append(Vector((s * 0.80 * math.cos(a), 0.0, 0.76 * math.sin(a))).normalized())
    mids.append(mids[-1] + Vector((s * 0.010, 0.0, 0.20)))      # the bill, past the fluke
    tangents.append(Vector((0.0, 0.0, 1.0)))
    rings, colors = [], []
    for k, (m, t) in enumerate(zip(mids, tangents)):
        w = 0.105 - 0.055 * k / 8
        rings.append(section(m, t, (0, 1, 0), w * 0.92, w))
        colors.append(mix(RUST_DARK, mix(RUST, IRON, 0.35), k / 6) if k < 7 else WORN)
    bar(p, rings, colors)
    # The fluke: a broad spade on the arm's inner side, a ridge down its middle, its edges worn bright.
    along = (mids[7] - mids[4]).normalized()
    inward = Vector((0, 1, 0)).cross(along) * (1 if s < 0 else -1)
    if inward.x * s > 0:
        inward = -inward
    foot = mids[4] + inward * 0.055 - along * 0.05
    outline = [(0.00, 0.060), (0.09, 0.190), (0.21, 0.285), (0.33, 0.270), (0.48, 0.175), (0.66, 0.0)]
    ridge, front, back = [], {1: [], -1: []}, {1: [], -1: []}
    for d, w in outline:
        c = foot + along * d
        ridge.append(c + inward * (0.075 if 0 < d < 0.6 else 0.030))
        for side in (1, -1):
            e = c + Vector((0, side * w, 0)) + inward * (0.055 * (w / 0.285) ** 2)
            front[side].append(e)
            back[side].append(e - inward * 0.030)
    mid = foot + along * 0.3 + inward * 0.02
    # Its back runs into the arm behind it, which bows away from it.
    spine = []
    for d, _w in outline:
        k = min(4 + 3.0 * d / 0.6, 6.999)
        spine.append(mids[int(k)].lerp(mids[int(k) + 1], k % 1))
    for side in (1, -1):
        for i in range(len(outline) - 1):
            tone = mix(RUST, IRON, 0.25 + 0.12 * i)
            for quad, c, out in (((ridge[i], ridge[i + 1], front[side][i + 1], front[side][i]), tone, inward),
                                 ((back[side][i], back[side][i + 1], spine[i + 1], spine[i]),
                                  RUST_DARK, -inward),
                                 ((front[side][i], front[side][i + 1], back[side][i + 1], back[side][i]), WORN, None)):
                pts = [q for k, q in enumerate(quad) if (q - quad[k - 1]).length > 1e-5]
                if len(pts) > 2:
                    p.face(pts, "metal", c, 0.10, out=out, center=mid if out is None else None)


def rope(p, path, radius, sides=5, start=0):
    """Rope along `path`: a tube whose strands turn round it, light and dark."""
    pts = [Vector(q) for q in path]
    u, rings = None, []
    for i, q in enumerate(pts):
        t = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        u = (t.orthogonal() if u is None else u - t * u.dot(t)).normalized()
        v = t.cross(u)
        rings.append([q + (u * math.cos(2 * math.pi * j / sides) + v * math.sin(2 * math.pi * j / sides)) * radius
                      for j in range(sides)])
    for i in range(len(rings) - 1):
        mid = (pts[i] + pts[i + 1]) / 2
        for j in range(sides):
            j2 = (j + 1) % sides
            c = ROPE_DARK if (i + j + start) % 3 == 0 else ROPE
            p.face((rings[i][j], rings[i][j2], rings[i + 1][j2], rings[i + 1][j]), "cloth", c, 0.06, center=mid)
    return rings


def build():
    p = prop.Prop("kedge_anchor", ao_height=1.2, seed=11)
    # The shank, thick at the crown and tapering up; rust climbs it from below.
    stations = [(0.0, 0.050, 0.075), (0.05, 0.125, 0.110), (0.24, 0.110, 0.095), (0.34, 0.082, 0.082), (0.80, 0.075, 0.075),
                (1.26, 0.068, 0.068), (1.36, 0.086, 0.086), (1.74, 0.080, 0.080), (1.80, 0.058, 0.058), (1.90, 0.050, 0.050)]
    rings = [section((0, 0, z), (0, 0, 1), (1, 0, 0), w, d) for z, w, d in stations]
    bar(p, rings, [mix(RUST_DARK, IRON, (z - 0.05) / 0.75) if z < 1.3 else WORN if z < 1.35 else IRON for z, _w, _d in stations])
    for z in (0.62, 1.08):          # two wrought bands
        bar(p, [section((0, 0, z + dz), (0, 0, 1), (1, 0, 0), w, w) for dz, w in ((0, 0.084), (0.02, 0.098), (0.06, 0.098), (0.08, 0.084))],
            [IRON, WORN, IRON], var=0.05)
    for s in (1, -1):
        arm(p, s)
    # The crossbeam: two halves of wood clamped round the shank, narrowing to the ends.
    z = TALL - 0.45
    ys = [-0.76, -0.73, -0.50, -0.24, 0.0, 0.24, 0.50, 0.73, 0.76]
    half = [0.050, 0.066, 0.080, 0.098, 0.106, 0.098, 0.080, 0.066, 0.050]
    wood = [section((0, y, z), (0, 1, 0), (1, 0, 0), w, w * 1.08) for y, w in zip(ys, half)]
    bar(p, wood, [mix(WOOD, WOOD_PALE, abs(i - 3.5) / 3.5 * 0.9) for i in range(8)], "cloth", 0.13)
    for y in (-0.60, -0.17, 0.17, 0.60):
        w = 0.092 if abs(y) > 0.4 else 0.116
        bar(p, [section((0, y + dy, z), (0, 1, 0), (1, 0, 0), w + g, (w + g) * 1.08) for dy, g in ((-0.032, -0.014), (-0.024, 0), (0.024, 0), (0.032, -0.014))],
            [IRON, WORN, IRON], var=0.05)
    # The ring through the shank's head, served in rope over its upper half; the rope's end hangs, frayed.
    c = Vector((0, 0, TALL - 0.06))
    n = 14
    pts = [c + Vector((0, math.sin(2 * math.pi * k / n) * 0.175, math.cos(2 * math.pi * k / n) * 0.175)) for k in range(n + 1)]
    iron = pts[3:n - 2]
    bar(p, [section(q, iron[min(i + 1, len(iron) - 1)] - iron[max(i - 1, 0)], (1, 0, 0), 0.032, 0.032) for i, q in enumerate(iron)],
        [IRON] * (len(iron) - 1), var=0.05, ends=(False, False))
    rope(p, pts[n - 3:n] + pts[0:4], 0.050)
    end = pts[3]
    tail = [end + Vector((0.01, 0.0, 0.03)), end + Vector((0.055, 0.045, -0.03)), end + Vector((0.075, 0.075, -0.16)),
            end + Vector((0.080, 0.080, -0.30)), end + Vector((0.072, 0.086, -0.40))]
    rings = rope(p, tail, 0.036, start=1)
    foot = tail[-1]
    for k in range(5):              # frayed
        a = 2 * math.pi * k / 5
        d = Vector((math.cos(a), math.sin(a), 0))
        side = Vector((-d.y, d.x, 0)) * 0.014
        tip = foot + d * 0.055 + Vector((0, 0, -0.11 - 0.02 * (k % 2)))
        b = foot + d * 0.026
        p.face((b - side, b + side, tip), "cloth", ROPE, 0.1, out=d)
        p.face((b + side, b - side, tip), "cloth", ROPE_DARK, 0.1, out=-d)
    # Barnacles about the crown.
    for x, y, zz, r in ((0.10, 0.088, 0.17, 0.034), (0.05, 0.096, 0.24, 0.026), (-0.09, 0.090, 0.13, 0.030), (-0.04, -0.100, 0.19, 0.036),
                        (0.06, -0.098, 0.12, 0.026)):
        out = Vector((0, math.copysign(1.0, y), 0))
        base = section((x, y - out.y * 0.01, zz), out, (1, 0, 0), r, r)
        top = section((x, y + out.y * 0.030, zz), out, (1, 0, 0), r * 0.5, r * 0.5)
        bar(p, [base, top], [SHELL], "cloth", 0.12, ends=(False, True))
    p.finish()


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    out = argv[argv.index("--out") + 1] if "--out" in argv else os.path.join(HERE, "kedge_anchor.blend")
    prop.build_and_save(build, out)
