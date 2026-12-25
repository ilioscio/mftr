# SPDX-License-Identifier: AGPL-3.0-or-later
"""The creator's plain clothes (20 §7, 22 §4): what anyone might wear, each a function here that
makes its item's `item.blend` round the reference body, as the champions' own items' `build.py`s do.
They took over the ids of the first block-outs, so every saved champion wears them.

    blender -b --factory-startup --python art/wardrobe/basics.py                    all of them
    blender -b --factory-startup --python art/wardrobe/basics.py -- feet.boots      just those

They share a champion's 10,000 triangles with a body, a face and hair: most take 200 to 700.
A piece's first color is the block-out's, so a saved paint job still lands on it.
"""

import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "blender"))

import bmesh  # noqa: E402
import bpy  # noqa: E402
from mathutils import Matrix, Vector  # noqa: E402
from mathutils.bvhtree import BVHTree  # noqa: E402

from mftr_blender import armory, cc0_body, plates, sewing  # noqa: E402

LEATHER = ((0.36, 0.22, 0.12), "cloth")
LEATHER_DARK = ((0.20, 0.12, 0.07), "cloth")
SOLE = ((0.10, 0.07, 0.05), "cloth")
CLOTH = ((0.42, 0.40, 0.36), "cloth")
CLOTH_SHADE = ((0.30, 0.28, 0.25), "cloth")
CLOTH_DARK = ((0.22, 0.21, 0.24), "cloth")
CLOTH_BLACK = ((0.11, 0.105, 0.13), "cloth")
CLOTH_RED = ((0.45, 0.10, 0.08), "cloth")
RED_DARK = ((0.26, 0.05, 0.045), "cloth")
CLOTH_BLUE = ((0.14, 0.18, 0.36), "cloth")
BLUE_DARK = ((0.075, 0.095, 0.21), "cloth")
FUR = ((0.48, 0.40, 0.30), "cloth")
FUR_LIGHT = ((0.60, 0.52, 0.41), "cloth")
FUR_DARK = ((0.30, 0.24, 0.17), "cloth")
IRON = ((0.42, 0.43, 0.47), "metal")
IRON_DARK = ((0.22, 0.23, 0.27), "metal")
GOLD = ((0.66, 0.50, 0.20), "metal")
WOOD = ((0.32, 0.20, 0.10), "cloth")
HORN = ((0.62, 0.56, 0.44), "cloth")
HORN_DARK = ((0.32, 0.26, 0.18), "cloth")
STONE = ((0.46, 0.44, 0.41), "metal")
STONE_DARK = ((0.33, 0.32, 0.30), "metal")
MOSS = ((0.16, 0.25, 0.09), "cloth")
ACCENT = ((0.18, 0.52, 0.95), "accent")
GLOW = ((0.55, 0.85, 1.0), "emissive")

# A garment's facets are set by its panels' spacing, not by reducing it after: that bites into its hems.
WHOLE = 100000

UP = Vector((0.0, 0.0, 1.0))
FRONT = Vector((0.0, -1.0, 0.0))


# --- The body and what lies on it ------------------------------------------------------------

def body_tree(*over):
    """The reference body's surface, with the garments in `over` on it: what the next piece lies on."""
    body = cc0_body.load("male")
    verts, tris = [], []
    for o in (body, *over):
        n = len(verts)
        verts += [v.co.copy() for v in o.data.vertices]
        tris += [tuple(i + n for i in p.vertices) for p in o.data.polygons]
    bpy.data.objects.remove(body)
    return BVHTree.FromPolygons(verts, tris)


def round_the(tree, z, x=0.0, y=0.0):
    return plates.ray_centre(tree, z, (x, y))


def belt(tree, rows, lift, color, sides=18, thickness=0.006, smooth=5, sag=0.0):
    """A band round the hips or the waist: `rows` (heights), `lift(r)`, `color(r)`; `sag` drops
    its front."""
    bm, faces = bmesh.new(), {}
    plates.lathe(bm, faces, tree, len(rows) - 1, [360.0 * c / sides for c in range(sides)],
                 lambda r, a: rows[r] - sag * (1 + math.cos(math.radians(a))) / 2, lambda z: round_the(tree, z),
                 lambda r, _c: lift(r), lambda r, _c: color(r), smooth=smooth)
    return plates.finish(bm, faces, lambda c: Vector((0.0, -0.03, c.z)), thickness, "belt", inner="none")


def strap(tree, guide, width, lift, color, closed=False, thickness=0.005, steps=4, ease=3, taper=None):
    """A strap over the body along `guide`, points near its skin: laid on it, `lift` off, its
    corners eased. `taper(t)` scales its width along it."""
    pts = [Vector(p) for p in guide]
    n = len(pts)
    fine = []
    for i in range(n if closed else n - 1):
        a, b, c, d = pts[(i - 1) % n if closed else max(i - 1, 0)], pts[i], pts[(i + 1) % n], \
            pts[(i + 2) % n if closed else min(i + 2, n - 1)]
        for k in range(steps):
            t = k / steps
            fine.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t
                               + (3 * b - a - 3 * c + d) * t ** 3))
    if not closed:
        fine.append(pts[-1])
    m = len(fine)
    on = []
    for p in fine:
        q, nrm, _i, _d = tree.find_nearest(p)
        # Off to the side the guide is on, not the nearest facet's own.
        out = p - q
        on.append([q, (nrm + (out.normalized() * 0.5 if out.length > 1e-4 and out.dot(nrm) > 0 else Vector()))])
    for _ in range(ease):
        on = [[p, (on[(i - 1) % m if closed else max(i - 1, 0)][1] + 2 * nn + on[(i + 1) % m if closed else min(i + 1, m - 1)][1])]
              for i, (p, nn) in enumerate(on)]
    path = [p + nn.normalized() * lift for p, nn in on]
    for _ in range(ease):
        path = [p if not closed and i in (0, m - 1) else
                (path[(i - 1) % m] + 2 * p + path[(i + 1) % m]) / 4 for i, p in enumerate(path)]
    for i, p in enumerate(path):
        q, nrm, _i, _d = tree.find_nearest(p)
        s = (p - q).dot(nrm)
        if s < lift:
            path[i] = p + nrm * (lift - s)
    bm, faces = bmesh.new(), {}
    rails = []
    for i, p in enumerate(path):
        a = path[(i - 1) % m if closed else max(i - 1, 0)]
        b = path[(i + 1) % m if closed else min(i + 1, m - 1)]
        t = (b - a).normalized()
        nn = on[i][1].normalized()
        side = nn.cross(t).normalized() * width / 2 * (taper(i / (m - 1)) if taper else 1.0)
        rails.append((bm.verts.new(p - side), bm.verts.new(p + side), nn))
    under = {}
    for i in range(m if closed else m - 1):
        a, b = rails[i], rails[(i + 1) % m]
        f = bm.faces.new((a[0], a[1], b[1], b[0]))
        faces[f] = color
        c = f.calc_center_median()
        under[tuple(round(x, 5) for x in c)] = c - (a[2] + b[2]).normalized() * 0.05
    return plates.finish(bm, faces, lambda c: under[tuple(round(x, 5) for x in c)], thickness, "strap", inner="none"), path


class Hard:
    """Closed pieces: buckles, buttons, pouches, rolls."""

    def __init__(self):
        self.bm, self.faces = bmesh.new(), {}

    def box(self, at, size, color, out=FRONT, bevel=0.2, up=UP, taper=1.0):
        """`size` (across, out, up), its back at `at`, looking `out`; its bottom `taper` as wide."""
        out = Vector(out).normalized()
        side = Vector(up).cross(out).normalized()
        up = out.cross(side).normalized()
        before = set(self.bm.faces)
        vs = bmesh.ops.create_cube(self.bm, size=1.0)["verts"]
        for v in vs:
            k = taper if v.co.z < 0 else 1.0
            v.co = Vector(at) + side * v.co.x * size[0] * k + out * (v.co.y + 0.5) * size[1] + up * v.co.z * size[2]
        bmesh.ops.recalc_face_normals(self.bm, faces=[f for f in self.bm.faces if f not in before])
        if bevel:
            bmesh.ops.bevel(self.bm, geom=vs + list({e for v in vs for e in v.link_edges}), offset=bevel * min(size),
                            segments=1, affect="EDGES", profile=0.5)
        for f in self.bm.faces:
            if f not in before:
                self.faces[f] = color

    def tube(self, path, color, sides=6, up=UP, squash=1.0, closed=False):
        """[(point, radius)] from end to end, closed at both (a radius of 0 ends it in a point)."""
        n = len(path)
        rings = []
        u = Vector(up)
        for i, (p, r) in enumerate(path):
            a = path[(i - 1) % n if closed else max(i - 1, 0)][0]
            b = path[(i + 1) % n if closed else min(i + 1, n - 1)][0]
            t = (Vector(b) - Vector(a)).normalized()
            u = u - t * t.dot(u)
            u = u.normalized() if u.length > 1e-5 else t.orthogonal().normalized()
            w = t.cross(u)
            if r <= 1e-6:
                rings.append([self.bm.verts.new(p)])
                continue
            rings.append([self.bm.verts.new(Vector(p) + (u * math.cos(2 * math.pi * (k + 0.5) / sides)
                                                          + w * squash * math.sin(2 * math.pi * (k + 0.5) / sides)) * r)
                          for k in range(sides)])
        col = color if callable(color) else (lambda _i: color)
        for i in range(n if closed else n - 1):
            lo, hi = rings[i], rings[(i + 1) % n]
            for k in range(sides):
                k2 = (k + 1) % sides
                if len(lo) == 1:
                    f = self.bm.faces.new((lo[0], hi[k2], hi[k]))
                elif len(hi) == 1:
                    f = self.bm.faces.new((lo[k], lo[k2], hi[0]))
                else:
                    f = self.bm.faces.new((lo[k], lo[k2], hi[k2], hi[k]))
                self.faces[f] = col(i)
        if not closed:
            if len(rings[0]) > 1:
                self.faces[self.bm.faces.new(list(reversed(rings[0])))] = col(0)
            if len(rings[-1]) > 1:
                self.faces[self.bm.faces.new(rings[-1])] = col(n - 2)

    def stud(self, at, out, r, h, color, sides=6):
        out = Vector(out).normalized()
        self.tube([(Vector(at), r), (Vector(at) + out * h * 0.6, r * 0.85), (Vector(at) + out * h, 0.0)], color, sides,
                  up=out.orthogonal())

    def buckle(self, at, out, w, h, color=GOLD, t=0.006):
        """A square frame with its tongue."""
        out = Vector(out).normalized()
        side = UP.cross(out).normalized()
        c = Vector(at) + out * t
        r = t * 0.75
        self.tube([(c + side * sx * w / 2 + UP * sz * h / 2, r) for sx, sz in ((1, 1), (-1, 1), (-1, -1), (1, -1))], color, 4,
                  up=out, closed=True)
        self.tube([(c + side * w * 0.5 + out * r, r * 0.6), (c - side * w * 0.42 + out * r * 1.3, r * 0.6)], color, 4, up=out)

    def rock(self, at, size, color, seed, cuts=7, top=None, fine=2):
        """A cut stone: a ball with flat faces struck off it; what looks up `top`."""
        rng = random.Random(seed)
        before = set(self.bm.faces)
        vs = bmesh.ops.create_icosphere(self.bm, subdivisions=fine, radius=1.0)["verts"]
        for _ in range(cuts):
            n = Vector((rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(0, 1))).normalized()
            d = 0.62 + 0.2 * rng.random()
            for v in vs:
                over = v.co.dot(n) - d
                if over > 0:
                    v.co -= n * over
        for v in vs:
            v.co = Vector(at) + Vector([v.co[k] * size[k] for k in range(3)])
        new = [f for f in self.bm.faces if f not in before]
        # The flats' own triangles melt into one face each.
        bmesh.ops.dissolve_limit(self.bm, angle_limit=0.12, use_dissolve_boundaries=False,
                                 verts=vs, edges=list({e for f in new for e in f.edges}))
        for f in self.bm.faces:
            if f not in before:
                f.normal_update()
                self.faces[f] = top if top and f.normal.z > 0.62 else color

    def done(self):
        self.faces = {f: c for f, c in self.faces.items() if f.is_valid}
        return plates.finish(self.bm, self.faces, None, None, "hard")


def skin_at(tree, x, z, back=False):
    """The surface in front (or behind) at (x, z), and its outward normal."""
    s = 1.0 if back else -1.0
    hit, n, _i, _d = tree.ray_cast(Vector((x, s, z)), Vector((0.0, -s, 0.0)))
    return (hit, n) if hit is not None else (Vector((x, s * 0.1, z)), Vector((0.0, s, 0.0)))


def skin_round(tree, a, z):
    """The surface `a` degrees round the waist from the front (toward +x), and the way out."""
    o = round_the(tree, z)
    d = Vector((math.sin(math.radians(a)), -math.cos(math.radians(a)), 0.0))
    hit, _n, _i, _d = tree.ray_cast(o + d * 0.6, -d)
    return hit if hit is not None else o + d * 0.15, d


# --- Sewn clothes ---------------------------------------------------------------------------

def sew(garment, sheet=None, ironed=4):
    """`garment` simulated on the reference body, its crumples ironed out and reduced to `sheet`
    triangles, not yet trimmed or lined."""
    body = cc0_body.load("male")
    obj = sewing.simulate(garment, body)
    bpy.data.objects.remove(body)
    tree = body_tree()
    press(obj, tree, ironed)
    if sheet:
        thin(obj, sheet)
        press(obj, tree, 1)
    return obj


def press(obj, tree, rounds, clear=0.011):
    """The sheet's crumples ironed out, its folds kept: each point eased toward its neighbours and
    then a little back (so it doesn't shrink), never nearer the skin than `clear`. The open edges
    ease along themselves, so they stay where they were cut."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    near = {}
    for v in bm.verts:
        on = [e.other_vert(v) for e in v.link_edges if e.is_boundary or not v.is_boundary]
        if v.is_boundary and (len(on) != 2 or (on[0].co - v.co).normalized().dot((on[1].co - v.co).normalized()) > 0.1):
            continue
        near[v] = on
    for _ in range(rounds):
        for k in (0.5, -0.45):
            moved = {v: v.co.lerp(sum((o.co for o in on), Vector()) / len(on), k) for v, on in near.items()}
            for v, c in moved.items():
                v.co = c
        for v in bm.verts:
            q, n, _i, d = tree.find_nearest(v.co)
            s = (v.co - q).dot(n)
            if d < 0.05 and s < clear:
                v.co += n * (clear - s)
        # And no facet cuts across the body between its corners.
        for f in bm.faces:
            c = f.calc_center_median()
            q, n, _i, d = tree.find_nearest(c)
            s = (c - q).dot(n)
            if d < 0.05 and s < clear * 0.7:
                for v in f.verts:
                    v.co += n * (clear * 0.7 - s)
    bm.to_mesh(obj.data)
    bm.free()


def thin(obj, triangles):
    """`obj` reduced to about `triangles`, its open edges and what's beside them untouched."""
    me = obj.data
    tris = sum(len(p.vertices) - 2 for p in me.polygons)
    if tris <= triangles:
        return
    bm = bmesh.new()
    bm.from_mesh(me)
    held = {v.index for v in bm.verts if v.is_boundary}
    held |= {o.index for v in bm.verts if v.is_boundary for e in v.link_edges for o in e.verts}
    bm.free()
    g = obj.vertex_groups.new(name="thin")
    g.add([v.index for v in me.vertices if v.index not in held], 1.0, "REPLACE")
    m = obj.modifiers.new("Decimate", "DECIMATE")
    m.vertex_group = "thin"
    m.ratio = triangles / tris
    sewing._apply(obj, m)
    obj.vertex_groups.clear()


def outside(*objs):
    """The garments' own surface: what a belt over them is drawn round."""
    verts, tris = [], []
    for o in objs:
        n = len(verts)
        verts += [v.co.copy() for v in o.data.vertices]
        tris += [tuple(i + n for i in p.vertices) for p in o.data.polygons]
    return BVHTree.FromPolygons(verts, tris)


def cinch(obj, tree, z, reach, lift, sag=0.0):
    """`obj` drawn in under a belt at `z`: its folds pressed to `lift` off the body there, easing
    out over `reach` above and below, so the cloth blouses over the belt and flares under it."""
    centre = round_the(tree, z)
    for v in obj.data.vertices:
        a = math.atan2(v.co.x, -(v.co.y - centre.y))
        t = abs(v.co.z - (z - sag * (1 + math.cos(a)) / 2)) / reach
        if t >= 1.0:
            continue
        k = (1 - t * t) ** 2
        d = Vector((v.co.x - centre.x, v.co.y - centre.y, 0.0))
        r = d.length
        d.normalize()
        hit, _n, _i, _d = tree.ray_cast(Vector((centre.x, centre.y, v.co.z)), d)
        if hit is None or r < 1e-5:
            continue
        want = (Vector((hit.x - centre.x, hit.y - centre.y, 0.0))).length + lift
        # (What hangs farther out is a sleeve beside the hip, not the skirt.)
        if want < r < want + 0.085:
            v.co += d * (want - r) * k


SHOULDER, WRIST = (0.215, 1.296), (0.345, 0.965)     # the reference arm's line, seen from the front


def sleeves(length, radius, pit=1.16, color=None, line=(SHOULDER, WRIST)):
    """Two sleeves' panels and their seams to a body whose armholes run `shoulder_*` to `under_*`."""
    (sx, sz), (wx, wz) = line
    n = math.hypot(wx - sx, wz - sz)
    d = ((wx - sx) / n, (wz - sz) / n)
    up = (-d[1], d[0])
    c = (sx + d[0] * length, sz + d[1] * length)
    pts = [("top", 0.20, 1.405), ("cuff_top", c[0] + up[0] * radius, c[1] + up[1] * radius),
           ("cuff_under", c[0] - up[0] * radius, c[1] - up[1] * radius), ("pit", 0.22 if pit < 1.17 else 0.205, pit)]
    panels, seams = [], []
    for side, s in (("l", -1), ("r", 1)):
        out = [(name, s * x, z) for name, x, z in pts]
        out = list(reversed(out)) if s > 0 else out
        for end, y in (("f", -0.06), ("b", 0.08)):
            panels.append(sewing.Panel(f"sleeve_{side}_{end}", out, y=y, front=end == "f", color=color))
        seams += [((f"sleeve_{side}_f", "top", "cuff_top"), (f"sleeve_{side}_b", "top", "cuff_top")),
                  ((f"sleeve_{side}_f", "pit", "cuff_under"), (f"sleeve_{side}_b", "pit", "cuff_under"))]
        for end, whole in (("f", "front"), ("b", "back")):
            seams.append(((f"sleeve_{side}_{end}", "top", "pit"), (whole, f"shoulder_{side}", f"under_{side}")))
    return panels, seams


def shirt(neck, hem, hip=0.24):
    """A body panel for sleeves: `neck` its middle's height, `hem` (half-width, height)."""
    half = [("hem_r", hem[0], hem[1]), ("hip_r", hip, 0.92), ("under_r", 0.22, 1.16), ("arm_r", 0.205, 1.30),
            ("shoulder_r", 0.20, 1.405), ("neck_r", 0.085, 1.45)]
    return ([(n[:-1] + "l", -x, z) for n, x, z in half[:1]] + half + [("neck_c", 0.0, neck)]
            + [(n[:-1] + "l", -x, z) for n, x, z in reversed(half[1:])])


BODY_SEAMS = [(("front", "shoulder_r", "neck_r"), ("back", "shoulder_r", "neck_r")),
              (("front", "neck_l", "shoulder_l"), ("back", "neck_l", "shoulder_l")),
              (("front", "hem_r", "under_r"), ("back", "hem_r", "under_r")),
              (("front", "under_l", "hem_l"), ("back", "under_l", "hem_l"))]


def knot(hard, tree, a, z, lift, color, tails):
    """A sash's knot `a` degrees round, and the tails that hang from it [(lean, length)]."""
    at, out = skin_round(tree, a, z)
    side = UP.cross(out).normalized()
    p = at + out * lift
    hard.box(p, (0.040, 0.026, 0.046), color, out=out, bevel=0.3)
    for lean, length in tails:
        path = []
        for k in range(4):
            t = k / 3
            low = p + side * lean * t * length + UP * (-0.015 - length * t)
            q, o = skin_round(tree, a + lean * 25 * t, low.z)
            r = max((low - round_the(tree, low.z)).dot(o), (q - round_the(tree, low.z)).dot(o) + lift * 0.7)
            low += o * (r - (low - round_the(tree, low.z)).dot(o))
            path.append((low, 0.020 + 0.010 * t))
        hard.tube(path, color, 4, up=side, squash=0.28)


def torso_tunic():
    """A belted tunic to the thigh, short sleeves, a slit neck, a sash in the team's color."""
    sl, seams = sleeves(0.20, 0.080)
    g = sewing.Garment([sewing.Panel("front", shirt(1.33, (0.31, 0.60)), y=-0.17),
                        sewing.Panel("back", shirt(1.44, (0.31, 0.60)), y=0.15, front=False)] + sl,
                       BODY_SEAMS + seams, spacing=0.043, budget=WHOLE, cloth=CLOTH[0], trim_color=CLOTH_SHADE[0], trim_slot="cloth",
                       trim=0.020, lining=0.03)
    obj = sew(g, 640)
    skin = body_tree()
    cinch(obj, skin, 0.985, 0.13, 0.014)
    sewing.finish(obj, g)
    tree = body_tree(obj)
    objs = [obj, belt(outside(obj), [0.955, 0.985, 1.015], lambda r: 0.016 if r == 1 else 0.011, lambda _r: ACCENT, 16, 0.005, 3)]
    h = Hard()
    knot(h, tree, 38.0, 0.985, 0.010, ACCENT, ((0.25, 0.17), (-0.15, 0.13)))
    return objs + [h.done()]


def torso_robe():
    """A robe to the ankle, wide-sleeved, its collar and cuffs dark, a sash in the team's color."""
    sl, seams = sleeves(0.50, 0.125)
    g = sewing.Garment([sewing.Panel("front", shirt(1.31, (0.37, 0.09)), y=-0.19),
                        sewing.Panel("back", shirt(1.45, (0.37, 0.09)), y=0.17, front=False)] + sl,
                       BODY_SEAMS + seams, spacing=0.043, budget=WHOLE, cloth=CLOTH_BLUE[0], trim_color=BLUE_DARK[0],
                       trim_slot="cloth", trim=0.032, lining=0.035)
    obj = sew(g, 860)
    skin = body_tree()
    cinch(obj, skin, 0.985, 0.15, 0.016)
    sewing.finish(obj, g)
    tree = body_tree(obj)
    objs = [obj, belt(outside(obj), [0.945, 0.975, 1.005, 1.03], lambda r: 0.016 if r in (1, 2) else 0.011, lambda _r: ACCENT, 16, 0.005, 3)]
    h = Hard()
    knot(h, tree, 0.0, 0.985, 0.010, ACCENT, ((0.12, 0.34), (-0.12, 0.30)))
    return objs + [h.done()]


def torso_coat():
    """A long coat, open over the chest and below the belt, with lapels and two rows of buttons."""
    half = [("front_r", 0.085, 0.40), ("hem_r", 0.36, 0.40), ("hip_r", 0.245, 0.92), ("under_r", 0.22, 1.16),
            ("arm_r", 0.205, 1.30), ("shoulder_r", 0.20, 1.405), ("neck_r", 0.085, 1.45), ("lapel_r", 0.012, 1.24),
            ("waist_r", 0.010, 0.95)]
    right = half
    left = [(n[:-1] + "l", -x, z) for n, x, z in reversed(half)]
    sl, seams = sleeves(0.53, 0.095)
    for i, (a, b) in enumerate(seams):
        # The fronts are two: each sleeve is sewn to its own.
        if b[0] == "front":
            seams[i] = (a, ("front_" + b[1][-1], b[1], b[2]))
    seams += [(("front_r", "shoulder_r", "neck_r"), ("back", "shoulder_r", "neck_r")),
              (("front_l", "neck_l", "shoulder_l"), ("back", "neck_l", "shoulder_l")),
              (("front_r", "hem_r", "under_r"), ("back", "hem_r", "under_r")),
              (("front_l", "under_l", "hem_l"), ("back", "under_l", "hem_l")),
              (("front_r", "waist_r", "lapel_r"), ("front_l", "waist_l", "lapel_l"))]
    g = sewing.Garment([sewing.Panel("front_r", right, y=-0.17), sewing.Panel("front_l", left, y=-0.17),
                        sewing.Panel("back", shirt(1.45, (0.36, 0.40)), y=0.15, front=False)] + sl,
                       seams, spacing=0.043, budget=WHOLE, cloth=CLOTH_DARK[0], trim_color=CLOTH_BLACK[0], trim_slot="cloth",
                       trim=0.026, lining=0.03)
    obj = sew(g, 900)
    skin = body_tree()
    cinch(obj, skin, 0.985, 0.13, 0.014)
    sewing.finish(obj, g)
    tree = body_tree(obj)
    objs = [obj, belt(outside(obj), [0.960, 0.985, 1.010], lambda r: 0.015 if r == 1 else 0.011, lambda _r: ACCENT, 16, 0.005, 3)]
    h = Hard()
    at, out = skin_round(tree, 0.0, 0.985)
    h.buckle(at + out * 0.012, out, 0.044, 0.050)
    for x in (0.055, -0.055):
        for z in (1.06, 1.125, 1.19):
            q, n = skin_at(tree, x, z)
            h.stud(q, n, 0.010, 0.007, GOLD)
    return objs + [h.done()]


def torso_jerkin():
    """A sleeveless leather jerkin in panels, laced up the front, a buckled strap across it."""
    tree = body_tree()
    rows, cols = 7, 20
    angles = [360.0 * c / cols for c in range(cols)]

    def top(a):
        side, front = abs(math.sin(math.radians(a))), math.cos(math.radians(a)) > 0
        t = min(1.0, max(0.0, (side - 0.60) / 0.36))
        t = t * t * (3 - 2 * t)
        # A slit at the throat, high shoulders, deep armholes.
        return (1.395 if front else 1.415) - (0.085 * max(0.0, 1.0 - side / 0.45) if front else 0.0) - 0.215 * t

    def lift(r, c):
        t = r / rows
        return 0.017 + 0.014 * max(0.0, 1.0 - abs(t - 0.62) / 0.4) + 0.016 * max(0.0, 1.0 - t / 0.25) + (0.004 if r in (0, rows) else 0.0)

    def color(r, c):
        # Dark facings: the hem, the armholes, down the front.
        return LEATHER_DARK if r in (0, rows - 1) or c in (0, cols - 1) else LEATHER
    bm, faces = bmesh.new(), {}
    plates.lathe(bm, faces, tree, rows, angles, lambda r, a: 0.875 + (top(a) - 0.875) * (0.05 if r == 1 else 0.94 if r == rows - 1 else r / rows),
                 lambda z: Vector((0.0, -0.025, z)), lift, color, smooth=8)
    obj = plates.finish(bm, faces, lambda c: Vector((0.0, -0.025, c.z)), 0.006, "jerkin", inner="edge")
    objs = [obj]
    for s in (1, -1):
        band, _p = strap(tree, [(s * 0.120, -0.14, 1.285), (s * 0.130, -0.10, 1.37), (s * 0.134, -0.03, 1.43), (s * 0.132, 0.03, 1.43), (s * 0.126, 0.09, 1.37), (s * 0.118, 0.12, 1.30)],
                         0.084, 0.012, LEATHER, steps=2, thickness=0.007)
        objs.append(band)
    # The lacing: crosses down the breast.
    over = outside(obj)
    bm, faces = bmesh.new(), {}
    h = Hard()
    for k in range(5):
        z = 1.055 + 0.045 * k
        for s in (1, -1):
            plates.ribbon(bm, faces, over, [(s * -0.030, z - 0.020), (0.0, z), (s * 0.030, z + 0.020)], 0.009,
                          0.006 if s > 0 else 0.009, FUR)
            q, n = skin_at(over, s * 0.034, z - 0.022)
            h.stud(q, n, 0.006, 0.005, GOLD, 5)
    objs.append(plates.finish(bm, faces, lambda c: c + Vector((0, 0.05, 0)), 0.003, "laces", inner="none"))
    # The strap, from the right shoulder round under the left arm.
    guide = []
    for k in range(12):
        t = 2 * math.pi * k / 12
        guide.append(Vector((-0.125 * math.cos(t) + 0.02, -0.18 * math.sin(t), 1.255 + 0.175 * math.cos(t))))
    band, path = strap(outside(*objs[:3]), guide, 0.040, 0.012, LEATHER_DARK, closed=True, steps=2)
    objs.append(band)
    p = min(path, key=lambda q: abs(q.z - 1.20) + (10 if q.y > 0 else 0))
    _q, n, _i, _d = over.find_nearest(p)
    h.buckle(p, n, 0.046, 0.046)
    return objs + [h.done()]


def shoulders_mantle():
    """A short mantle over both shoulders, clasped at the throat."""
    def panel(neck, low):
        half = [("hem_r", 0.35, 1.12), ("arm_r", 0.33, 1.25), ("shoulder_r", 0.215, 1.41), ("neck_r", 0.090, 1.45)]
        return ([("hem_c", 0.0, low), ("hem_r", 0.35, 1.12)] + half[1:] + [("neck_c", 0.0, neck)]
                + [(n[:-1] + "l", -x, z) for n, x, z in reversed(half)])
    seams = [(("front", f"neck_{s}", f"hem_{s}"), ("back", f"neck_{s}", f"hem_{s}")) for s in ("r", "l")]
    g = sewing.Garment([sewing.Panel("front", panel(1.385, 1.10), y=-0.17), sewing.Panel("back", panel(1.45, 1.00), y=0.15, front=False)],
                       seams, spacing=0.046, budget=WHOLE, cloth=CLOTH_RED[0], trim_color=RED_DARK[0], trim_slot="cloth", trim=0.026,
                       lining=0.06, thickness=0.006)
    obj = sew(g, 460)
    sewing.finish(obj, g)
    h = Hard()
    q, n = skin_at(body_tree(obj), 0.0, 1.365)
    h.stud(q + n * -0.002, n, 0.024, 0.012, GOLD, 8)
    return [obj, h.done()]


def back_cape():
    """A long plain cape on two clasps, a cord between them."""
    back = [("hem_l", -0.42, 0.24), ("hem_r", 0.42, 0.24), ("side_r", 0.27, 1.05), ("shoulder_r", 0.17, 1.415),
            ("neck_r", 0.095, 1.44), ("neck_l", -0.095, 1.44), ("shoulder_l", -0.17, 1.415), ("side_l", -0.27, 1.05)]
    collar = [("low_l", -0.15, 1.345), ("low_c", 0.0, 1.335), ("low_r", 0.15, 1.345), ("shoulder_r", 0.17, 1.415),
              ("neck_r", 0.095, 1.44), ("throat", 0.0, 1.385), ("neck_l", -0.095, 1.44), ("shoulder_l", -0.17, 1.415)]
    g = sewing.Garment([sewing.Panel("back", back, y=0.19, front=False), sewing.Panel("collar", collar, y=-0.17)],
                       [(("collar", f"shoulder_{s}", f"neck_{s}"), ("back", f"shoulder_{s}", f"neck_{s}")) for s in ("r", "l")],
                       spacing=0.062, budget=WHOLE, cloth=CLOTH_RED[0], trim_color=RED_DARK[0], trim_slot="cloth", thickness=0.005,
                       trim=0.024, lining=2.0, mirror=None)
    obj = sew(g)
    sewing.finish(obj, g)
    tree = body_tree(obj)
    h = Hard()
    ends = []
    for x in (0.085, -0.085):
        q, n = skin_at(tree, x, 1.37)
        h.stud(q, n, 0.020, 0.010, GOLD, 8)
        ends.append(q + n * 0.006)
    mid, n = skin_at(tree, 0.0, 1.335)
    h.tube([(ends[0], 0.005), (ends[0].lerp(mid + n * 0.012, 0.6), 0.005), (mid + n * 0.012, 0.005),
            (ends[1].lerp(mid + n * 0.012, 0.6), 0.005), (ends[1], 0.005)], GOLD, 4)
    return [obj, h.done()]


# --- Plate and hide ---------------------------------------------------------------------------

def torso_breastplate():
    """A cuirass, front and back in one, cut away for the arms, with two lames at the waist and
    straps over the shoulders."""
    tree = body_tree()
    rows, cols = 7, 20

    def top(a):
        side = abs(math.sin(math.radians(a)))
        neck = 1.375 if math.cos(math.radians(a)) > 0 else 1.40
        # Down under the arms, a scoop at the throat.
        t = min(1.0, max(0.0, (side - 0.62) / 0.34))
        t = t * t * (3 - 2 * t)
        scoop = 0.030 * max(0.0, 1.0 - side / 0.5) if math.cos(math.radians(a)) > 0 else 0.0
        return neck - scoop - 0.195 * t

    angles = [360.0 * c / cols for c in range(cols)]

    def lift(r, c):
        front = max(0.0, math.cos(math.radians(angles[c])))
        t = r / rows
        # A keel down the front, fuller at the breast, drawn in at the waist.
        return 0.020 + (0.016 * front + 0.010 * front ** 8) * max(0.0, 1.0 - abs(t - 0.52) / 0.5) + (0.006 if r == rows else 0.0)

    bm, faces = bmesh.new(), {}
    plates.lathe(bm, faces, tree, rows, angles, lambda r, a: 1.055 + (top(a) - 1.055) * r / rows,
                 lambda z: Vector((0.0, -0.02, z)), lift, lambda r, _c: IRON_DARK if r in (0, rows - 1) else IRON, smooth=8)
    for k, (z0, z1) in enumerate(((1.010, 1.066), (0.965, 1.021))):
        plates.lathe(bm, faces, tree, 1, [360.0 * c / 18 for c in range(18)], lambda r, _a, z0=z0, z1=z1: (z0, z1)[r],
                     lambda z: Vector((0.0, -0.03, z)), lambda r, _c, k=k: 0.028 + 0.005 * k - 0.010 * r, lambda _r, _c: IRON, smooth=6)
    objs = [plates.finish(bm, faces, lambda c: Vector((0.0, -0.02, c.z)), 0.007, "cuirass", inner="edge")]
    h = Hard()
    for s in (1, -1):
        band, path = strap(tree, [(s * 0.115, -0.13, 1.345), (s * 0.125, -0.06, 1.42), (s * 0.125, 0.0, 1.44), (s * 0.12, 0.07, 1.40),
                                  (s * 0.115, 0.12, 1.34)], 0.046, 0.022, LEATHER, steps=2, thickness=0.007)
        objs.append(band)
        h.stud(path[1], Vector((0.0, -0.6, 0.8)), 0.011, 0.007, GOLD)
    return objs + [h.done()]


def pauldron(bm, faces, s, radii, end, color, rim, lames, centre=(0.225, 0.0, 1.285), tilt=0.43, rows=4, sides=12):
    d = plates.Dome((s * centre[0], centre[1], centre[2]), (s * tilt, 0.0, 0.9), (s * 0.9, 0.0, -tilt), radii)
    plates.dome(bm, faces, d, end, rows, sides, color, rim=rim)
    outer = [-1.2 + 2.4 * i / 4 for i in range(5)]
    for k, (t0, t1, grow, col) in enumerate(lames):
        plates.strip(bm, faces, d, outer, lambda ph, t0=t0: end(ph) + t0, lambda ph, t1=t1: end(ph) + t1, 1, col, k=grow)
    return d


def shoulders_pauldrons():
    """Round iron pauldrons with a rolled rim, two lames each down the arm."""
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        pauldron(bm, faces, s, (0.148, 0.132, 0.142), lambda ph: 0.72 + 0.42 * (1 + math.cos(ph)) / 2, IRON, IRON_DARK,
                 ((-0.04, 0.26, 1.045, IRON), (0.20, 0.48, 1.075, IRON)))
    objs = [plates.finish(bm, faces, lambda c: Vector((math.copysign(0.225, c.x), 0.0, 1.27)), 0.008, "pauldrons", inner="edge")]
    h = Hard()
    for s in (1, -1):
        h.stud(Vector((s * 0.285, 0.0, 1.415)), (s * 0.43, 0.0, 0.9), 0.020, 0.016, GOLD, 8)
    return objs + [h.done()]


def shoulders_slabs():
    """Slab pauldrons: a great faceted slab on each shoulder, a second and a third stepping down the
    arm under it, each with a dark low edge; a guard standing up at the neck."""
    bm, faces = bmesh.new(), {}
    h = Hard()
    ys = (-1.0, -0.62, 0.0, 0.62, 1.0)
    for s in (1, -1):
        # Each lame: its top's middle and its low edge's (x, z), how deep, how thick.
        for k, (x0, z0, x1, z1, deep) in enumerate(((0.270, 1.335, 0.392, 1.205, 0.128), (0.228, 1.375, 0.362, 1.270, 0.140), (0.135, 1.425, 0.330, 1.345, 0.148))):
            down = Vector((s * (x1 - x0), 0.0, z1 - z0))
            out = Vector((s * -(z1 - z0), 0.0, x1 - x0)).normalized()
            top = Vector((s * x0, 0.0, z0))
            grid = []
            for t, bulge in ((0.0, 0.0), (0.30, 0.026), (0.84, 0.024), (0.845, 0.034), (1.0, 0.030)):
                row = []
                for y in ys:
                    edge = abs(y)
                    p = top + down * (t - 0.10 * (edge > 0.9) * (t > 0.5)) + Vector((0.0, y * deep * (0.86 if t == 0 else 1.0), 0.0))
                    row.append(bm.verts.new(p + out * (bulge - 0.045 * edge ** 2.5)))
                grid.append(row)
            for r in range(4):
                for c in range(4):
                    faces[bm.faces.new((grid[r][c], grid[r][c + 1], grid[r + 1][c + 1], grid[r + 1][c]))] = IRON_DARK if r >= 2 else IRON
            if k == 2:
                for y in (-0.62, 0.62):
                    h.stud(top + down * 0.60 + Vector((0.0, y * deep, 0.0)) + out * 0.006, out, 0.017, 0.012, GOLD)
        # The guard, curving round the side of the neck.
        rows = []
        for a in (-52, -26, 0, 26, 52):
            d = Vector((s * math.cos(math.radians(a)), math.sin(math.radians(a)), 0.0))
            at = Vector((0.0, 0.0, 1.400)) + d * 0.142
            tall = 0.092 - 0.030 * abs(a) / 52
            rows.append([bm.verts.new(at), bm.verts.new(at + d * 0.018 + UP * tall * 0.80), bm.verts.new(at + d * 0.026 + UP * tall)])
        for a, b in zip(rows, rows[1:]):
            faces[bm.faces.new((a[0], b[0], b[1], a[1]))] = IRON
            faces[bm.faces.new((a[1], b[1], b[2], a[2]))] = IRON_DARK
    return [plates.finish(bm, faces, lambda c: Vector((math.copysign(0.13 if c.z > 1.40 and abs(c.x) < 0.175 else 0.20, c.x) if abs(c.x) >= 0.175 else 0.0, 0.0, 1.25 if abs(c.x) >= 0.175 else c.z)),
                          0.014, "slabs"), h.done()]


def shoulders_boulders():
    """Stone shoulders: a great cut stone on each and smaller ones wedged round it, moss on top."""
    h = Hard()
    for s in (1, -1):
        h.rock((s * 0.265, 0.0, 1.375), (0.135, 0.150, 0.112), STONE, 3 if s > 0 else 8, 9, top=MOSS)
        h.rock((s * 0.345, -0.055, 1.285), (0.080, 0.092, 0.085), STONE_DARK, 11 if s > 0 else 12, 6)
        h.rock((s * 0.335, 0.075, 1.295), (0.082, 0.085, 0.080), STONE, 21 if s > 0 else 22, 6)
        h.rock((s * 0.175, 0.085, 1.395), (0.068, 0.070, 0.058), STONE_DARK, 31 if s > 0 else 32, 6, top=MOSS)
    obj = h.done()
    plates.grain(obj, plates.STONE_GRAIN)
    return [obj]


def shoulders_fur():
    """A fur collar: three rows of overlapping locks round the neck, out and down."""
    tree = body_tree()
    bm, faces = bmesh.new(), {}
    rng = random.Random(7)
    # The roll the locks grow from.
    rows = [1.325, 1.375, 1.425, 1.455]
    plates.lathe(bm, faces, tree, 3, [360.0 * c / 14 for c in range(14)],
                 lambda r, a: rows[r] - (0.035 if r == 3 else 0.02) * max(0.0, math.cos(math.radians(a))),
                 lambda z: Vector((0.0, -0.005, z)), lambda r, _c: (0.012, 0.040, 0.038, 0.014)[r], lambda _r, _c: FUR_DARK, smooth=4)
    objs = [plates.finish(bm, faces, lambda c: Vector((0.0, 0.0, c.z)), 0.006, "roll", inner="none")]
    h = Hard()
    for row, (z, n, length, wide, col) in enumerate(((1.350, 26, 0.165, 0.040, FUR_DARK), (1.390, 24, 0.150, 0.038, FUR), (1.435, 18, 0.110, 0.032, FUR_LIGHT))):
        for k in range(n):
            a = 360.0 * (k + 0.5 * (row % 2) + 0.3 * rng.random()) / n
            f = max(0.0, math.cos(math.radians(a)))
            o = Vector((0.0, -0.005, z - 0.03 * f))
            d = Vector((math.sin(math.radians(a)), -math.cos(math.radians(a)), 0.0))
            hit, _n, _i, _d = tree.ray_cast(o, d)
            root = o + d * (min((hit - o).length, 0.19) if hit is not None else 0.1) + d * 0.022
            ln = length * (0.8 + 0.4 * rng.random())
            lean = UP.cross(d) * (rng.random() - 0.5) * 0.9
            mid = root + (d * 0.62 + UP * 0.04 + lean * 0.4) * ln * 0.5
            q, nn, _i, _d = tree.find_nearest(mid)
            if (mid - q).dot(nn) < 0.03:
                mid += nn * (0.03 - (mid - q).dot(nn))
            tip = mid + (d * 0.35 - UP * 0.80 + lean) * ln * 0.6
            q, nn, _i, _d = tree.find_nearest(tip)
            if (tip - q).dot(nn) < 0.018:
                tip += nn * (0.018 - (tip - q).dot(nn))
            h.tube([(root - d * 0.02, wide * 0.5), (mid, wide * 0.52), (tip, 0.0)], col, 3, up=UP, squash=1.25)
    return objs + [h.done()]


FOREARM = [(0.283, 0.006, 1.106), (0.300, 0.000, 1.068), (0.316, -0.009, 1.030), (0.330, -0.018, 0.996),
           (0.345, -0.027, 0.962), (0.360, -0.041, 0.926)]


def arms_bracers():
    """Leather bracers, a band in the team's color between two rolled edges, laced on the inside."""
    tree = body_tree()
    bm, faces = bmesh.new(), {}
    mids = []
    for s in (1, -1):
        pts = [(s * x, y, z) for x, y, z in FOREARM]
        mids += [Vector(p) for p in pts]
        plates.tube(bm, faces, tree, pts, (0.0, -1.0, 0.0), 8, lambda i, _c: (0.026, 0.017, 0.019, 0.019, 0.015, 0.020)[i],
                    lambda i, _c: ACCENT if i == 2 else LEATHER_DARK if i in (0, 4) else LEATHER, smooth=3, caps=(False, False), reach=0.10)
    return [plates.finish(bm, faces, lambda c: min(mids, key=lambda p: (p - c).length), 0.005, "bracers", inner="none")]


def arms_stone_fists():
    """Fists of stone: a block over each hand, four knuckle stones, a thumb, a broken cuff."""
    h = Hard()
    for s in (1, -1):
        w, k = Vector((s * 0.362, -0.045, 0.920)), Vector((s * 0.405, -0.085, 0.805))
        line = (k - w).normalized()
        side = Vector((0.0, -1.0, 0.0))
        side = (side - line * line.dot(side)).normalized()
        flat = line.cross(side)
        sd = 0 if s > 0 else 50
        mid = w.lerp(k, 0.62)
        h.rock(mid, (0.082, 0.100, 0.100), STONE, 41 + sd, 9)
        for i in range(4):
            at = k + side * (i - 1.5) * 0.044 + line * 0.036 + flat * 0.0
            h.rock(at, (0.056, 0.036, 0.052), STONE if i % 2 else STONE_DARK, 60 + i + sd, 5, fine=1)
        h.rock(mid + side * 0.096 + line * 0.02 - flat * 0.012 * s, (0.040, 0.038, 0.056), STONE_DARK, 70 + sd, 5, fine=1)
        for i in range(5):
            a = 2 * math.pi * i / 5
            at = w - line * 0.02 + (side * math.cos(a) + flat * math.sin(a)) * 0.045
            h.rock(at, (0.032, 0.032, 0.040), STONE_DARK if i % 2 else STONE, 80 + i + sd, 5, fine=1)
    obj = h.done()
    plates.grain(obj, plates.STONE_GRAIN)
    return [obj]


def pouch(h, tree, a, z, size, lift, body=LEATHER, flap=LEATHER_DARK):
    at, out = skin_round(tree, a, z)
    at = at + out * lift
    h.box(at, size, body, out=out, bevel=0.25, taper=1.08)
    top = at + UP * size[2] * 0.27 - out * 0.002
    h.box(top, (size[0] * 1.08, size[1] + 0.009, size[2] * 0.52), flap, out=out, bevel=0.2, taper=0.8)
    h.stud(top - UP * size[2] * 0.16 + out * (size[1] + 0.006), out, 0.008, 0.006, GOLD)


def waist_belt():
    """A broad belt, buckled, with two pouches at the hip and a small one behind."""
    tree = body_tree()
    objs = [belt(tree, [0.942, 0.952, 0.988, 0.998], lambda r: 0.020 if r in (1, 2) else 0.016,
                 lambda _r: LEATHER_DARK, 18, 0.007, sag=0.018)]
    h = Hard()
    at, out = skin_round(tree, 0.0, 0.953)
    h.buckle(at + out * 0.022, out, 0.058, 0.058)
    pouch(h, tree, 48.0, 0.915, (0.078, 0.040, 0.092), 0.014)
    pouch(h, tree, 92.0, 0.925, (0.058, 0.034, 0.074), 0.014)
    pouch(h, tree, -128.0, 0.925, (0.066, 0.034, 0.066), 0.014)
    return objs + [h.done()]


def hung(tree, top, lift, flare, n=72):
    """The points of a skirt hung round the hips: `at(u, z)`, u from 0 (the front) to 1 toward +x."""
    centre = round_the(tree, top)
    ring = []
    for k in range(n):
        a = 2 * math.pi * k / n
        d = Vector((math.sin(a), -math.cos(a), 0.0))
        # The widest of the hips it falls past, or they come through it.
        far = 0.0
        for z in (top, top - 0.05, top - 0.10, top - 0.15):
            o = Vector((centre.x, centre.y, z))
            hit, _n, _i, _d = tree.ray_cast(o, d, 0.25)
            if hit is not None:
                far = max(far, (hit - o).length - lift * 0.6 * (top - z) / 0.15)
        ring.append(far or 0.15)
    for _ in range(4):
        ring = [(ring[k - 1] + 2 * ring[k] + ring[(k + 1) % n]) / 4 for k in range(n)]

    def at(u, z, out=0.0):
        f = (u % 1.0) * n
        k = int(f) % n
        t = f - int(f)
        r = (ring[k] * (1 - t) + ring[(k + 1) % n] * t + lift) * (1.0 + flare * (top - z)) + out
        a = 2 * math.pi * u
        return Vector((centre.x + math.sin(a) * r, centre.y - math.cos(a) * r, z))
    return at, centre


def waist_skirt():
    """A soldier's strip skirt: leather strips with studded ends over a shorter red row."""
    tree = body_tree()
    objs = [belt(tree, [0.950, 0.975, 1.000], lambda _r: 0.026, lambda _r: LEATHER, 16, 0.007)]
    h = Hard()
    for n, bottom, lift, col, gap, shift in ((10, 0.660, 0.018, CLOTH_RED, 0.02, 0.5), (12, 0.700, 0.028, LEATHER, 0.20, 0.0)):
        at, centre = hung(tree, 0.965, lift, 0.85)
        bm, faces = bmesh.new(), {}
        for s in range(n):
            u0, u1 = (s + shift - 0.5 + gap / 2) / n, (s + shift + 0.5 - gap / 2) / n
            low = bottom + 0.018 * ((s * 5) % 3 - 1)
            zs = [0.965, 0.87, low + 0.03, low]
            grid = [[bm.verts.new(at(u, z)) for u in (u0, u1)] for z in zs[:3]]
            tip = bm.verts.new(at((u0 + u1) / 2, low))
            for r in range(2):
                faces[bm.faces.new((grid[r][0], grid[r][1], grid[r + 1][1], grid[r + 1][0]))] = col
            faces[bm.faces.new((grid[2][0], grid[2][1], tip))] = col
            if col is LEATHER:
                p = at((u0 + u1) / 2, low + 0.036, 0.002)
                o = Vector((p.x - centre.x, p.y - centre.y, 0.0))
                h.stud(p, o, 0.013, 0.007, GOLD)
        objs.append(plates.finish(bm, faces, lambda c, centre=centre: Vector((centre.x, centre.y, c.z)), 0.006, "strips", inner="edge"))
    return objs + [h.done()]


def waist_tassets():
    """Plate tassets: three lames a side over the thighs and one behind, from a belt in the
    team's color."""
    tree = body_tree()
    objs = [belt(tree, [0.950, 0.978, 1.006], lambda r: 0.028 if r == 1 else 0.022, lambda _r: ACCENT, 16, 0.007)]
    at, centre = hung(tree, 0.960, 0.020, 0.62)
    bm, faces = bmesh.new(), {}
    h = Hard()
    for mid, wide, n in ((0.115, 0.150, 3), (-0.115, 0.150, 3), (0.285, 0.130, 2), (-0.285, 0.130, 2), (0.5, 0.17, 2)):
        for k in range(n - 1, -1, -1):
            top, low = 0.972 - 0.085 * k, 0.972 - 0.085 * (k + 1) - 0.020
            w = wide * (1.0 - 0.07 * k)
            cols = 4
            grid = []
            for r, z in enumerate((top, (top + low) / 2 + 0.008, low)):
                row = []
                for c in range(cols + 1):
                    v = 2 * c / cols - 1
                    # A dip in the middle of the low edge, a keel down it.
                    dip = 0.020 * (1 - abs(v)) if r == 2 else 0.0
                    row.append(bm.verts.new(at(mid + v * w / 2, z - dip, 0.014 - 0.006 * k + 0.012 * (1 - abs(v)) + (0.006 if r == 2 else 0.0))))
                grid.append(row)
            for r in range(2):
                for c in range(cols):
                    faces[bm.faces.new((grid[r][c], grid[r][c + 1], grid[r + 1][c + 1], grid[r + 1][c]))] = IRON if r == 0 or k < n - 1 else IRON_DARK
        for v in (-0.3, 0.3):
            p = at(mid + v * wide, 0.945, 0.022)
            h.stud(p, Vector((p.x - centre.x, p.y - centre.y, 0.0)), 0.010, 0.007, GOLD)
    objs.append(plates.finish(bm, faces, lambda c: Vector((centre.x, centre.y, c.z)), 0.006, "tassets", inner="edge"))
    return objs + [h.done()]


def legs_greaves():
    """Greaves: a keeled plate over each shin, flared at the knee, two straps round the calf."""
    tree = body_tree()
    bm, faces = bmesh.new(), {}
    sm, sfaces = bmesh.new(), {}
    zs = [0.115, 0.16, 0.24, 0.32, 0.39, 0.435]
    for s in (1, -1):
        cs = {z: round_the(tree, z, s * 0.165, 0.04) for z in zs + [0.19, 0.215, 0.33, 0.355]}
        near = lambda z, cs=cs: cs[min(cs, key=lambda q: abs(q - z))]  # noqa: E731
        span = [-112, -80, -48, -18, 0, 18, 48, 80, 112]
        plates.lathe(bm, faces, tree, 5, span,
                     lambda r, a: zs[r] + (0.030 * (1 - abs(a) / 112) if r == 5 else 0.022 * (abs(a) / 112) if r == 0 else 0.0),
                     near, lambda r, c: 0.013 + (0.014 if c == 4 else 0.004 if c in (3, 5) else 0.0) + (0.014 if r == 5 else 0.004 if r == 0 else 0.0),
                     lambda r, _c: IRON_DARK if r in (0, 4) else IRON, loop=False, smooth=4)
        for z0, z1 in ((0.19, 0.215), (0.33, 0.355)):
            plates.lathe(sm, sfaces, tree, 1, [104, 128, 154, 180, 206, 232, 256], lambda r, _a, z0=z0, z1=z1: (z0, z1)[r],
                         near, lambda _r, _c: 0.011, lambda _r, _c: LEATHER_DARK, loop=False, smooth=2)

    def inside(c):
        return round_the(tree, c.z, math.copysign(0.165, c.x), 0.04)
    return [plates.finish(bm, faces, inside, 0.006, "greaves", inner="none"), plates.finish(sm, sfaces, inside, 0.004, "straps", inner="none")]


def boot_shafts(tree, rings, lift, color, sides=10, thickness=0.005):
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        centres = {z: round_the(tree, z, s * 0.165, 0.04) for z in rings}
        plates.lathe(bm, faces, tree, len(rings) - 1, [360.0 * c / sides for c in range(sides)], lambda r, _a: rings[r],
                     lambda z, centres=centres: centres[z], lambda r, _c: lift(r), lambda r, _c: color(r), smooth=4)
    return plates.finish(bm, faces, lambda c: round_the(tree, c.z, math.copysign(0.165, c.x), 0.04), thickness, "shafts", inner="none")


def feet_boots():
    """Tall riding boots: a turned cuff, two buckled straps, a sole with a heel."""
    tree = body_tree()
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        plates.foot(bm, faces, s, lambda i, part: SOLE if part == "sole" else LEATHER, bulk=0.006)
    objs = [plates.finish(bm, faces, None, None, "feet")]
    rings = [0.085, 0.125, 0.145, 0.24, 0.31, 0.335, 0.400]
    lifts = [0.023, 0.020, 0.018, 0.016, 0.016, 0.026, 0.034]
    objs.append(boot_shafts(tree, rings, lambda r: lifts[r], lambda r: LEATHER_DARK if r in (1, 5) else LEATHER))
    h = Hard()
    for s in (1, -1):
        for z in (0.135,):
            o = round_the(tree, z, s * 0.165, 0.04)
            d = Vector((s * 0.85, -0.5, 0.0)).normalized()
            hit, _n, _i, _d = tree.ray_cast(o, d)
            h.buckle(hit + d * 0.020, d, 0.026, 0.028, t=0.005)
    return objs + [h.done()]


def feet_wraps():
    """Cloth wound round the foot and up the shin, each turn over the last, its end tucked in."""
    tree = body_tree()
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        plates.foot(bm, faces, s, lambda i, part: LEATHER_DARK if part == "sole" else CLOTH_SHADE if i % 3 == 2 else CLOTH, bulk=0.0)
    objs = [plates.finish(bm, faces, None, None, "feet")]
    n = 7
    zs = [0.085 + 0.034 * k for k in range(n + 1)]
    bm, faces = bmesh.new(), {}
    for s in (1, -1):
        cs = {}

        def centre(z, s=s, cs=cs):
            k = round(z, 2)
            if k not in cs:
                cs[k] = round_the(tree, k, s * 0.165, 0.04)
            return cs[k]
        # Each turn is a band of its own: leaning, its low edge standing over the one below.
        for k in range(n):
            lean = 0.012 if k % 2 else -0.010
            plates.lathe(bm, faces, tree, 1, [360.0 * c / 9 for c in range(9)],
                         lambda r, a, k=k, lean=lean: (zs[k], zs[k + 1] + 0.006)[r] + lean * math.sin(math.radians(a)) * (0 if k == 0 else 1), centre,
                         lambda r, _c, k=k: 0.017 - 0.009 * r + (0.004 if k == 0 else 0.0), lambda _r, _c, k=k: CLOTH_SHADE if k % 3 == 1 else CLOTH, smooth=2)
    objs.append(plates.finish(bm, faces, lambda c: round_the(tree, c.z, math.copysign(0.165, c.x), 0.04), 0.004, "turns", inner="none"))
    return objs


# --- On the back and in the hand --------------------------------------------------------------

def back_quiver():
    """A stitched leather quiver over the right shoulder, six arrows, a strap across the chest."""
    tree = body_tree()
    low, high = Vector((0.12, 0.0, 0.98)), Vector((-0.125, 0.0, 1.46))
    low.y = skin_at(tree, low.x, low.z, True)[0].y + 0.066
    high.y = skin_at(tree, high.x, 1.40, True)[0].y + 0.074
    axis = (high - low)
    h = Hard()

    def along(t):
        return low + axis * t
    h.tube([(along(-0.03), 0.030), (along(0.02), 0.044), (along(0.10), 0.046), (along(0.105), 0.050), (along(0.15), 0.050), (along(0.155), 0.047),
            (along(0.84), 0.055), (along(0.845), 0.061), (along(0.97), 0.063), (along(0.975), 0.054), (along(0.90), 0.048)],
           lambda i: LEATHER_DARK if i in (0, 1, 3, 4, 7, 8, 9) else LEATHER, 9, up=(0, 1, 0))
    rng = random.Random(4)
    d = axis.normalized()
    out = (Vector((0, 1, 0)) - d * d.y).normalized()
    across = d.cross(out)
    for k in range(6):
        a = 2 * math.pi * k / 6
        off = (out * math.cos(a) + across * math.sin(a)) * (0.026 if k else 0.0)
        base, dd = along(0.92) + off, (d + off * 1.6).normalized()
        end = base + dd * (0.17 + 0.05 * rng.random())
        h.tube([(base, 0.0045), (end, 0.0045)], WOOD, 3)
        for side in (dd.orthogonal().normalized(), dd.cross(dd.orthogonal()).normalized()):
            p0, p1 = end - dd * 0.085, end - dd * 0.012
            h.tube([(p0, 0.0), (p0 + dd * 0.022, 0.021), (p1, 0.017), (p1 + dd * 0.006, 0.0)], GLOW, 4, up=side, squash=0.09)
    # The strap, round the torso in the quiver's own plane.
    guide = []
    c = Vector((0.0, -0.01, 1.22))
    u = Vector((axis.x, 0.0, axis.z)).normalized()
    for k in range(12):
        t = 2 * math.pi * k / 12
        guide.append(c + u * math.cos(t) * 0.23 - Vector((0, 1, 0)) * math.sin(t) * 0.14)
    band, path = strap(tree, guide, 0.036, 0.022, LEATHER_DARK, closed=True, steps=2)
    p = min(path, key=lambda q: abs(q.z - 1.24) + (10 if q.y > 0 else 0))
    _q, n, _i, _d = tree.find_nearest(p)
    h.buckle(p, n, 0.042, 0.042)
    return [h.done(), band]


def back_backpack():
    """A traveler's pack: a full bag with its flap buckled down, side pockets, a bedroll on top."""
    tree = body_tree()
    back = max(skin_at(tree, x, z, True)[0].y for x in (-0.1, 0.0, 0.1) for z in (1.05, 1.2, 1.32))
    h = Hard()

    def sack(cx, cy, stations, color, sides=10):
        rings = []
        for z, w, d in stations:
            ring = []
            for k in range(sides):
                a = 2 * math.pi * (k + 0.5) / sides
                c, s = math.cos(a), math.sin(a)
                ring.append(h.bm.verts.new((cx + w * math.copysign(abs(c) ** 0.6, c), cy + d * math.copysign(abs(s) ** 0.6, s), z)))
            rings.append(ring)
        for lo, hi in zip(rings, rings[1:]):
            for k in range(sides):
                h.faces[h.bm.faces.new((lo[k], lo[(k + 1) % sides], hi[(k + 1) % sides], hi[k]))] = color
        h.faces[h.bm.faces.new(list(reversed(rings[0])))] = color
        h.faces[h.bm.faces.new(rings[-1])] = color
    y = back + 0.092
    sack(0.0, y, [(0.985, 0.115, 0.055), (1.005, 0.145, 0.074), (1.10, 0.158, 0.084), (1.22, 0.150, 0.078), (1.325, 0.135, 0.066), (1.35, 0.110, 0.048)], LEATHER)
    for s in (1, -1):
        sack(s * 0.166, y, [(1.01, 0.022, 0.040), (1.025, 0.034, 0.055), (1.105, 0.036, 0.057), (1.14, 0.030, 0.050)], LEATHER_DARK, 8)
    # The bedroll, two straps round it.
    r = 0.056
    c = Vector((0.0, y + 0.004, 1.35 + r * 0.86))
    X = Vector((1, 0, 0))
    h.tube([(c - X * 0.176, r * 0.45), (c - X * 0.186, r * 0.88), (c - X * 0.172, r), (c + X * 0.172, r), (c + X * 0.186, r * 0.88), (c + X * 0.176, r * 0.45)], CLOTH_RED, 9)
    for x in (-0.095, 0.095):
        h.tube([(c + X * (x - 0.012), r * 1.08), (c + X * (x + 0.012), r * 1.08)], LEATHER_DARK, 9)
    objs = [h.done()]
    # The flap: over the top and down the back, its two straps.
    bm, faces = bmesh.new(), {}
    prof = [(-0.040, 1.357), (0.030, 1.361), (0.068, 1.340), (0.087, 1.28), (0.094, 1.205), (0.096, 1.175)]
    grid = [[bm.verts.new((x * (1.0 - 0.10 * (i == 5)), y + dy - 0.012 * abs(x / 0.14) ** 4, z - (0.0 if i < 5 else 0.014 * (1 - abs(x) / 0.14))))
             for x in (-0.142, -0.075, 0.0, 0.075, 0.142)] for i, (dy, z) in enumerate(prof)]
    for i in range(5):
        for k in range(4):
            faces[bm.faces.new((grid[i][k], grid[i][k + 1], grid[i + 1][k + 1], grid[i + 1][k]))] = LEATHER_DARK
    objs.append(plates.finish(bm, faces, lambda c: Vector((0.0, y, 1.20)), 0.006, "flap"))
    h = Hard()
    for x in (-0.075, 0.075):
        h.box((x, y + 0.088, 1.160), (0.026, 0.012, 0.120), LEATHER, out=(0, 1, 0), bevel=0.15)
        h.buckle((x, y + 0.099, 1.165), (0, 1, 0), 0.034, 0.030, t=0.005)
    objs.append(h.done())
    for s in (1, -1):
        band, _p = strap(tree, [(s * 0.075, 0.12, 1.34), (s * 0.105, 0.04, 1.44), (s * 0.115, -0.05, 1.43), (s * 0.125, -0.14, 1.32), (s * 0.150, -0.14, 1.20),
                                (s * 0.185, -0.03, 1.09), (s * 0.135, 0.09, 1.04)], 0.040, 0.020, LEATHER, steps=2)
        objs.append(band)
    return objs


def offhand_bow():
    """A plain recurve of dark wood: bound grip, horn tips, a string."""
    k = armory.Kit()
    half = 0.74

    def c(s):
        u = abs(s) / half
        return Vector((0.0, 0.19 * u * u - 0.10 * u ** 6, s))
    for sgn in (1, -1):
        path = [(c(sgn * s), r) for s, r in ((0.05, 0.019), (0.13, 0.021), (0.26, 0.019), (0.42, 0.016), (0.56, 0.013), (0.66, 0.011))]
        k.branch(path, WOOD[0], sides=6)
        k.branch([(c(sgn * 0.655), 0.014), (c(sgn * 0.70), 0.011), (c(sgn * half) + Vector((0, -0.012, 0)), 0.0)], HORN[0], sides=6)
        k.lathe([(-0.006, 0.0255), (0.006, 0.0255)], LEATHER_DARK[0], sides=6, at=c(sgn * 0.075), axis=(0, 0, 1))
        k.lathe([(-0.006, 0.0215), (0.006, 0.0215)], LEATHER_DARK[0], sides=6, at=c(sgn * 0.30), axis=(0, 0.35 * sgn, 1))
    k.lathe([(-0.07, 0.022), (-0.03, 0.025), (0.03, 0.025), (0.07, 0.022)], LEATHER[0], sides=8)
    k.branch([(c(-0.69), 0.0028), (c(0.69), 0.0028)], (0.85, 0.82, 0.72), sides=3)
    return k


# --- On the head: made in the head bone's frame (the item's `grip`) ---------------------------

HEAD_BASE = os.path.join(ROOT, "art", "creator", "humanoid_slim", "humanoid_slim_masculine.blend")
SKULL = Vector((0.0, 0.012, 0.115))


def head_tree():
    """The slim masculine base's head and neck in the head bone's frame (+y back, +z up)."""
    with bpy.data.libraries.load(HEAD_BASE, link=False) as (src, dst):
        dst.objects = [n for n in src.objects if not n.startswith("part.")]
    arm = next(o for o in dst.objects if o and o.type == "ARMATURE")
    body = next(o for o in dst.objects if o and o.type == "MESH")
    inv = (arm.matrix_world @ arm.data.bones["head"].matrix_local).inverted()
    pts = []
    for v in body.data.vertices:
        p = inv @ (body.matrix_world @ v.co)
        pts.append(Vector((p.x, -p.z, p.y)))
    tris = [tuple(p.vertices) for p in body.data.polygons]
    for o in dst.objects:
        if o:
            bpy.data.objects.remove(o)
    return BVHTree.FromPolygons(pts, tris)


class _narrow:
    """A tree whose rays stop `reach` out: the neck without the shoulders under it."""

    def __init__(self, tree, reach):
        self.tree, self.reach = tree, reach

    def ray_cast(self, o, d):
        hit, n, i, dist = self.tree.ray_cast(o, d, self.reach)
        return (hit, n, i, dist) if hit is not None else (o + d * self.reach, -d, 0, self.reach)


def ray(e, a):
    e, a = math.radians(e), math.radians(a)
    return Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)))


def off(a):
    """How many degrees `a` is from the front."""
    return abs((a + 180.0) % 360.0 - 180.0)


def headpiece(tree, elevs, azims, lift, color, loop=True, smooth=4, crown=None, thickness=0.006, name="shell", elev=None, inner="edge"):
    """A shell round the head: rays out from the skull's middle, `lift(e, a)` off the skin; its rows
    at `elevs` (or `elev(r, a)`), closed over the top by a point if `crown` (its lift) is given."""
    elev = elev or (lambda r, _a: elevs[r])
    grid = []
    for r in range(len(elevs)):
        row = []
        for a in azims:
            d = ray(elev(r, a), a)
            hit, _n, _i, _d = tree.ray_cast(SKULL, d)
            row.append([SKULL, d, (hit - SKULL).length if hit is not None else 0.11])
        grid.append(row)
    plates._smooth(grid, loop, smooth)
    pts = [[o + d * (dist + lift(elevs[r], azims[c])) for c, (o, d, dist) in enumerate(row)] for r, row in enumerate(grid)]
    bm, faces = bmesh.new(), {}
    verts = [[bm.verts.new(p) for p in row] for row in pts]
    n = len(azims)
    for r in range(len(elevs) - 1):
        for c in range(n if loop else n - 1):
            col = color(r, c)
            if col:
                c2 = (c + 1) % n
                faces[bm.faces.new((verts[r][c], verts[r][c2], verts[r + 1][c2], verts[r + 1][c]))] = col
    if crown is not None:
        hit, _n, _i, _d = tree.ray_cast(SKULL, UP)
        tip = bm.verts.new(hit + UP * crown)
        for c in range(n):
            faces[bm.faces.new((verts[-1][c], verts[-1][(c + 1) % n], tip))] = color(len(elevs) - 1, c)
    return plates.finish(bm, faces, lambda c: Vector((0.0, SKULL.y, min(c.z, SKULL.z + 0.02))), thickness, name, inner), pts


def head_hood():
    """A traveler's hood: soft over the crown, its point behind, open round the face."""
    tree = head_tree()
    n = 16
    az = [360.0 * c / n for c in range(n)]
    el = [-78, -52, -28, -6, 16, 36, 56, 74]

    def lift(e, a):
        o = off(a)
        out = 0.020 + 0.016 * max(0.0, e) / 74.0 + 0.026 * max(0.0, o - 100.0) / 80.0 * max(0.0, 1.0 - abs(e - 25) / 70.0)
        if e < 0 and o < 100:
            out += 0.016 * (1.0 - o / 100.0) * min(1.0, -e / 50.0)
        if o < 80 and e > 20:
            out += 0.016 * (1.0 - o / 80.0)
        return out
    opening = lambda r, c: 1 <= r < 5 and off(az[c] + 180.0 / n) < 60.0  # noqa: E731
    shell_, pts = headpiece(tree, el, az, lift, lambda r, c: None if opening(r, c) else CLOTH_DARK, crown=0.040)
    # Its edge, rolled.
    cols = [c for c in range(n) if opening(1, c)]
    start = next(c for c in cols if not opening(1, (c - 1) % n))
    cols = [(start + k) % n for k in range(len(cols))]
    last = (cols[-1] + 1) % n
    edge = [pts[1][c] for c in cols] + [pts[r][last] for r in range(1, 6)] + [pts[5][c] for c in reversed(cols)] + [pts[r][start] for r in range(4, 1, -1)]
    for _ in range(2):
        edge = [(edge[i - 1] + 2 * p + edge[(i + 1) % len(edge)]) / 4 for i, p in enumerate(edge)]
    h = Hard()
    h.tube([(p + (p - SKULL).normalized() * 0.004, 0.010) for p in edge], CLOTH_BLACK, 5, closed=True)
    # The point, fallen behind the head.
    h.tube([(Vector((0.0, 0.080, 0.215)), 0.062), (Vector((0.0, 0.150, 0.200)), 0.052), (Vector((0.0, 0.198, 0.150)), 0.034), (Vector((0.0, 0.212, 0.085)), 0.0)],
           CLOTH_DARK, 7)
    return [shell_, h.done()]


def head_helmet():
    """An open iron helmet: a skull in four plates under crossed bands, a brow band, a nasal,
    cheek guards, a skirt of plate over the nape."""
    tree = head_tree()
    n = 20
    az = [360.0 * c / n for c in range(n)]
    el = [14, 24, 42, 60, 76]

    def lift(e, a):
        return 0.018 + 0.008 * max(0.0, e - 20.0) / 56.0 + (0.006 if e < 30 else 0.0)
    dome_, _p = headpiece(tree, el, az, lift, lambda r, c: IRON_DARK if r == 0 else IRON, crown=0.034,
                          elev=lambda r, a: el[r] - (18.0 * max(0.0, (off(a) - 70.0) / 110.0) if r < 2 else 0.0))
    objs = [dome_]
    # The crossed bands and the spike's seat.
    bm, faces = bmesh.new(), {}
    for turn in (0.0, 90.0):
        rows = []
        for k in range(13):
            t = -66 + 132 * k / 12
            d = Matrix.Rotation(math.radians(turn), 3, "Z") @ Vector((0.0, -math.sin(math.radians(t)), math.cos(math.radians(t))))
            side = Matrix.Rotation(math.radians(turn), 3, "Z") @ Vector((1.0, 0.0, 0.0))
            hit, _n, _i, _d = tree.ray_cast(SKULL, d)
            e = 90 - abs(t)
            p = hit + d * (lift(e, 0) + 0.009 + (0.003 if turn else 0.0))
            rows.append([bm.verts.new(p + side * x) for x in (-0.011, 0.011)])
        for a, b in zip(rows, rows[1:]):
            faces[bm.faces.new((a[0], a[1], b[1], b[0]))] = IRON_DARK
    objs.append(plates.finish(bm, faces, lambda _c: SKULL, 0.006, "bands", inner="none"))
    h = Hard()
    top = tree.ray_cast(SKULL, UP)[0]
    h.tube([(top + UP * 0.030, 0.020), (top + UP * 0.050, 0.014), (top + UP * 0.085, 0.0)], IRON_DARK, 6, up=(1, 0, 0))
    # The nasal, down from the brow.
    brow = tree.ray_cast(SKULL, ray(18, 0))[0]
    tip = tree.ray_cast(SKULL, ray(-14, 0))[0]
    y = min(brow.y, tip.y) - 0.016
    h.box(Vector((0.0, y, (brow.z + tip.z) / 2 + 0.010)), (0.022, 0.012, brow.z - tip.z + 0.020), IRON_DARK, out=Vector((0, -1, 0)), bevel=0.3)
    objs.append(h.done())
    # The cheeks.
    for s in (1, -1):
        cheek, _p = headpiece(tree, [-34, -18, 0, 20], [s * a for a in (44, 58, 74, 90)], lambda e, a: 0.016, lambda r, c: IRON, loop=False, smooth=3,
                              elev=lambda r, a: (-34, -18, 0, 20)[r] + (14.0 if r == 0 and off(a) > 80 else 0.0), name="cheek")
        objs.append(cheek)
    nape, _p = headpiece(tree, [-30, -14, 4], [108, 126, 144, 162, 180, 198, 216, 234, 252], lambda e, a: 0.020 + 0.016 * max(0.0, -e) / 30.0,
                         lambda r, c: IRON, loop=False, smooth=3, name="nape")
    return objs + [nape]


def head_great_helm():
    """A knight's great helm: a flat-crowned barrel over the whole head, a glowing slit, breaths
    down one side, a crest in the team's color."""
    tree = head_tree()
    n = 16
    levels = [(-0.055, 0.112, 0.130), (0.020, 0.104, 0.124), (0.112, 0.101, 0.126), (0.140, 0.101, 0.126), (0.205, 0.097, 0.117), (0.262, 0.078, 0.095)]
    at = Vector((0.0, 0.006, 0.0))
    # Room for the biggest thing under it: the nose, the ears, the nape.
    pts = []
    for z, w, d in levels:
        row = []
        for k in range(n):
            a = 2 * math.pi * k / n
            v = Vector((math.sin(a), -math.cos(a), 0.0))
            r = 1.0 / math.sqrt((v.x / w) ** 2 + (v.y / d) ** 2)
            if z < 0.0:
                r += 0.006
            hit, _n, _i, _d = tree.ray_cast(at + UP * z, v)
            if hit is not None and z > -0.03:
                r = max(r, (hit - at - UP * z).length + 0.010)
            # The keel in front.
            r += 0.016 if k == 0 else 0.0
            row.append(at + UP * z + v * r)
        pts.append(row)
    bm, faces = bmesh.new(), {}
    verts = [[bm.verts.new(p) for p in row] for row in pts]
    for r in range(len(levels) - 1):
        for k in range(n):
            slit = r == 2 and (k in (0, 1, 2, n - 1, n - 2, n - 3))
            col = None if slit else IRON_DARK if r == 0 else IRON
            if col:
                k2 = (k + 1) % n
                faces[bm.faces.new((verts[r][k], verts[r][k2], verts[r + 1][k2], verts[r + 1][k]))] = col
    top = bm.verts.new(at + UP * 0.276)
    for k in range(n):
        faces[bm.faces.new((verts[-1][k], verts[-1][(k + 1) % n], top))] = IRON
    mid = lambda c: at + UP * min(max(c.z, 0.0), 0.18)  # noqa: E731
    objs = [plates.finish(bm, faces, mid, 0.008, "helm", inner="edge")]
    # What glows behind the slit.
    bm, faces = bmesh.new(), {}
    ks = [n - 3, n - 2, n - 1, 0, 1, 2, 3]
    lo = [bm.verts.new(pts[2][k % n].lerp(at + UP * 0.112, 0.10) - UP * 0.004) for k in ks]
    hi = [bm.verts.new(pts[3][k % n].lerp(at + UP * 0.140, 0.10) + UP * 0.004) for k in ks]
    for i in range(len(ks) - 1):
        faces[bm.faces.new((lo[i], lo[i + 1], hi[i + 1], hi[i]))] = GLOW
    objs.append(plates.finish(bm, faces, mid, 0.003, "slit"))
    h = Hard()
    # The cross in brass over the face: down the keel and round the slit's edges.
    front = [Vector((0.0, pts[r][0].y - 0.003, levels[r][0])) for r in range(6)]
    for a, b, w in ((0, 2, 0.026), (3, 5, 0.026)):
        for r in range(a, b):
            p, q = front[r], front[r + 1]
            h.tube([(p, w / 2), (q, w / 2)], GOLD, 4, up=(1, 0, 0), squash=0.35)
    for r in (2, 3):
        path = [(pts[r][k % n] + Vector((0, 0, -0.005 if r == 2 else 0.005)), 0.0075) for k in ks]
        h.tube(path, GOLD, 4)
    for s, m in ((1, 3), (-1, 3)):
        for i in range(m):
            for j in range(2):
                p = pts[1][(s * (1 + j)) % n].lerp(pts[2][(s * (1 + j)) % n], 0.15 + 0.25 * i)
                q = pts[1][(s * (2 + j)) % n].lerp(pts[2][(s * (2 + j)) % n], 0.15 + 0.25 * i)
                c = (p + q) / 2
                h.box(c - (c - at).normalized() * 0.003, (0.008, 0.0045, 0.013), CLOTH_BLACK, out=Vector((c.x, c.y - at.y, 0)), bevel=0)
    # The crest: a fin from the brow over the top.
    fin = [(-0.118, 0.205, 0.246), (-0.088, 0.255, 0.306), (-0.040, 0.264, 0.334), (0.015, 0.266, 0.338), (0.070, 0.258, 0.318), (0.108, 0.222, 0.262)]
    before = [h.bm.verts.new((x, y, z)) for y, z, _hi in fin for x in (0.013, -0.013)]
    ridge = [h.bm.verts.new((0.0, y + 0.010, hi)) for y, _z, hi in fin]
    for i in range(len(fin) - 1):
        r, le, r2, l2 = before[2 * i], before[2 * i + 1], before[2 * i + 2], before[2 * i + 3]
        for vs in ((r, r2, ridge[i + 1], ridge[i]), (l2, le, ridge[i], ridge[i + 1]), (le, l2, r2, r)):
            h.faces[h.bm.faces.new(vs)] = ACCENT
    h.faces[h.bm.faces.new((before[1], before[0], ridge[0]))] = ACCENT
    h.faces[h.bm.faces.new((before[-2], before[-1], ridge[-1]))] = ACCENT
    return objs + [h.done()]


def head_horns():
    """Two ridged horns from the brow, back and up."""
    tree = head_tree()
    h = Hard()
    for s in (1, -1):
        d = ray(38, s * 48)
        root = tree.ray_cast(SKULL, d)[0]
        ctrl = [root - d * 0.012, root + d * 0.050, root + Vector((s * 0.085, 0.030, 0.075)), root + Vector((s * 0.100, 0.070, 0.135)), root + Vector((s * 0.080, 0.082, 0.205))]

        def at(t, ctrl=ctrl):
            pts = ctrl[:]
            while len(pts) > 1:
                pts = [a.lerp(b, t) for a, b in zip(pts, pts[1:])]
            return pts[0]
        path = []
        for k in range(8):
            t = k / 8
            r = 0.027 * (1 - t) ** 0.8 + 0.003
            path += [(at(t), r), (at(t + 0.085), r * 1.13)] if k < 6 else [(at(t), r)]
        path.append((at(1.0), 0.0))
        h.tube(path, lambda i, n=len(path): HORN_DARK if i > n - 5 else HORN, 7)
        h.tube([(root - d * 0.010, 0.036), (root + d * 0.010, 0.032)], HORN_DARK, 7)
    return [h.done()]


def face_mask():
    """A face of its own: a smooth mask from the brow to the chin, eye holes, a nose, a seam of paint."""
    tree = head_tree()
    el = [-56, -44, -30, -16, -7, 4, 14, 28, 40]
    az = [-72, -58, -42, -28, -12, 0, 12, 28, 42, 58, 72]
    eyes = (3, 6)

    def lift(e, a):
        chin = 0.007 * max(0.0, 1 - off(a) / 30.0) * min(1.0, max(0.0, (-34 - e) / 12.0))
        nose = 0.006 * max(0.0, 1 - off(a) / 12.0) * (1.0 if -22 < e < 14 else 0.2)
        brow = 0.005 * max(0.0, 1 - abs(e - 14) / 12.0)
        return 0.011 + nose + brow + chin

    def color(r, c):
        if r == 4 and c in (eyes[0], eyes[1], eyes[0] - 1, eyes[1] + 1):
            return None
        return CLOTH_DARK

    m, pts = headpiece(tree, el, az, lift, color, loop=False, smooth=5, thickness=0.005,
                       elev=lambda r, a: el[r] + (8.0 * (off(a) / 72.0) ** 2 if r == 4 else 5.0 * (off(a) / 72.0) ** 2 if r == 5 else 0.0)
                       + (22.0 * (off(a) / 72.0) ** 2 if r == 0 else 9.0 * (off(a) / 72.0) ** 2 if r == 1 else -8.0 * (off(a) / 72.0) ** 2 if r == 8 else 0.0))
    h = Hard()
    # Three strokes: down from each eye, and the brow's.
    for s in (1, -1):
        a = pts[3][5 + s * 2] + Vector((0, -0.002, 0))
        b = pts[1][5 + s * 2] + Vector((0, -0.002, 0))
        h.tube([(a, 0.0055), (a.lerp(b, 0.5) + Vector((0, -0.003, 0)), 0.004), (b, 0.0)], CLOTH_RED, 4, up=(1, 0, 0), squash=0.4)
    a, b = pts[6][5], pts[8][5]
    h.tube([(a + Vector((0, -0.002, 0)), 0.0), (a.lerp(b, 0.5) + Vector((0, -0.005, 0)), 0.007), (b + Vector((0, -0.001, 0)), 0.0)], CLOTH_RED, 4, up=(1, 0, 0), squash=0.4)
    # The cord behind.
    cord = []
    for a in range(64, 300, 22):
        d = ray(6, a)
        cord.append((tree.ray_cast(SKULL, d)[0] + d * 0.006, 0.0045))
    h.tube(cord, CLOTH_BLACK, 4)
    return [m, h.done()]


def face_scarf():
    """A scarf drawn up over the nose, falling to a point on the breast, knotted at the nape."""
    tree = head_tree()
    n = 16
    az = [360.0 * c / n for c in range(n)]
    el = [-80, -62, -44, -28, -13]

    def lift(e, a):
        o = off(a)
        loose = 0.010 * math.sin(math.radians(a * 3.0 + e * 4.0))
        return 0.013 + (0.022 if e < -70 else 0.020 if e < -55 else 0.012 if e < -40 and o < 60 else 0.0) + (loose if -70 < e < -20 else 0.0) * 0.6 + 0.004 * (o < 30)
    wrap, pts = headpiece(tree, el, az, lift, lambda r, _c: RED_DARK if r == 3 else CLOTH_RED, smooth=4, thickness=0.005,
                          elev=lambda r, a: el[r] + (-14.0 * (1 - math.cos(math.radians(a))) / 2 if r >= 3 else 0.0))
    bm, faces = bmesh.new(), {}
    # Its slack, wound round the neck in two loose turns, and the point that falls on the breast.
    rows = [(-0.135, 0.030), (-0.105, 0.052), (-0.070, 0.044), (-0.066, 0.034), (-0.040, 0.046), (-0.012, 0.030)]
    neck = lambda z: Vector((0.0, 0.030, z))  # noqa: E731
    slim = _narrow(tree, 0.085)
    around = [360.0 * c / 14 for c in range(14)]
    plates.lathe(bm, faces, slim, 5, around, lambda r, a: rows[r][0] - 0.030 * (1 + math.cos(math.radians(a))) / 2 + 0.006 * math.sin(math.radians(a * 2 + 40)),
                 neck, lambda r, c: rows[r][1] * (0.75 + 0.25 * math.cos(math.radians(around[c]))), lambda r, _c: RED_DARK if r == 2 else CLOTH_RED, smooth=5)
    low = [neck(-0.140) + Vector((x, -0.105 + 0.5 * abs(x), 0.0)) for x in (-0.062, -0.028, 0.0, 0.028, 0.062)]
    tip = bm.verts.new((0.0, -0.135, -0.235))
    b = [bm.verts.new(p) for p in low]
    for i in range(4):
        faces[bm.faces.new((b[i], b[i + 1], tip))] = CLOTH_RED if i % 3 else RED_DARK
    fall = plates.finish(bm, faces, lambda c: Vector((0.0, 0.05, c.z)), 0.005, "fall", inner="edge")
    h = Hard()
    nape = pts[2][n // 2]
    h.box(nape, (0.036, 0.022, 0.032), RED_DARK, out=(0, 1, 0), bevel=0.3)
    for s in (1, -1):
        h.tube([(nape + Vector((s * 0.006, 0.014, -0.004)), 0.010), (nape + Vector((s * 0.030, 0.034, -0.045)), 0.020), (nape + Vector((s * 0.040, 0.030, -0.105)), 0.022)],
               CLOTH_RED, 4, up=(1, 0, 0), squash=0.25)
    return [wrap, fall, h.done()]


FOLDERS = {"torso.tunic": "torso/belted_tunic", "torso.coat": "torso/buttoned_coat", "waist.skirt": "waist/strip_skirt", "back.cape": "back/plain_cape"}
IDS = ["torso.tunic", "torso.robe", "torso.coat", "torso.jerkin", "torso.breastplate", "shoulders.pauldrons", "shoulders.mantle", "shoulders.fur",
       "shoulders.slabs", "shoulders.boulders", "arms.bracers", "arms.stone_fists", "waist.belt", "waist.skirt", "waist.tassets", "legs.greaves",
       "feet.boots", "feet.wraps", "back.cape", "back.quiver", "back.backpack", "offhand.bow", "head.hood", "head.helmet", "head.great_helm",
       "head.horns", "face.mask", "face.scarf"]


def main():
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    for pid in args or IDS:
        bpy.ops.wm.read_homefile(use_empty=True)
        bpy.context.scene.render.fps = 24
        path = os.path.join(HERE, *FOLDERS.get(pid, pid.replace(".", "/")).split("/"), "item.blend")
        print("==", pid)
        made = globals()[pid.replace(".", "_")]()
        if isinstance(made, armory.Kit):
            made.save(path)
        else:
            plates.save(made, path)


main()
