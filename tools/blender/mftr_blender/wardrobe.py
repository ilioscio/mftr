# SPDX-License-Identifier: AGPL-3.0-or-later
"""The wardrobe (22 §4, BW5): clothing, armour and accessories authored once and fitted to every
humanoid base at build time.

**An item** lives in `art/wardrobe/<slot>/<name>/`:

- `item.ron`: what it is (`id`, `slot`, `name`, `layer`, `accent`, `rigid`), as the catalog lists it,
  its spring-bone chains if it hangs (`chains`, `chain_turn`, `chain_arc`, `chain_from`, `swing`:
  `chains.hang_cloth`), `hold`, a bone that what stands off the body rides whole (`_hold`), and
  `sleeves` (a torso item with sleeves is fitted to the arms too);
  `rides_shins` (an ankle-long one follows the shins below the knee, never the feet: `_ride_shins`);
  `on_cloth` (its belt, buttons and buckles keep their place on the garment, its biggest piece);
- `item.blend`: one mesh object, `item`, **authored around the reference body**: the CC0 male in
  its own space (`art/creator/bodies/body_source.blend`, `body_male`), standing as the bundle has
  it. Its faces use the material slots' names (`skin`, `cloth`, `metal`, `accent`…), its vertex
  colors (`Col`) are its paint regions.
- optionally `build.py`, which makes `item.blend` (a sewn garment's patterns, `sewing`).

**Fitting** (`fit_items`, from `creator.build`), per base:

1. Onto the base's sex: an item vertex is bound to the reference body's surface (its nearest
   faces, barycentric place and offset in each face's frame) and carried onto the female body's
   surface, which shares the male's topology.
2. Onto the base: the base's body remembers each vertex's place on its source body (`src_co`,
   `cc0_body.make`); the item is bound to the body there and carried to where the fit put it.
   The rig's proportions, the build's girth, the shoulders' drop all come along.
3. Pushed out: no vertex closer to the skin than its layer's offset (`LAYERS`).
4. Weighted: each vertex takes the biped weights of the body surface under it (two bones), then
   the helpers' (`body_rig.transfer`), so it follows the body sliders and the sculpting.

In the base it is a catalog part (`part.<slot>.<id>`) flagged `covers`: the forge hides the body
under it by its geometry (`mftr_forge::wardrobe`).
"""

import math
import os
import re

import bpy
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", "..", "art", "wardrobe"))

# How far off the skin each layer sits at least (m).
LAYERS = {"skin": 0.002, "under": 0.003, "over": 0.008, "armor": 0.012, "accessory": 0.004}


def items():
    """Every item's folder and its `item.ron` fields, sorted by id."""
    out = []
    if not os.path.isdir(ROOT):
        return out
    for slot in sorted(os.listdir(ROOT)):
        sdir = os.path.join(ROOT, slot)
        if not os.path.isdir(sdir):
            continue
        for name in sorted(os.listdir(sdir)):
            ron = os.path.join(sdir, name, "item.ron")
            if os.path.isfile(ron) and os.path.isfile(os.path.join(sdir, name, "item.blend")):
                out.append((os.path.join(sdir, name), read_item(ron)))
    return out


def read_item(path):
    """`item.ron`'s fields: strings, booleans, numbers and tuples of numbers of one flat struct."""
    text = re.sub(r"//[^\n]*", "", open(path, encoding="utf-8").read())
    out = {}
    num = r"-?[\d.]+"
    pattern = rf"(\w+)\s*:\s*(\"[^\"]*\"|true|false|\(\s*{num}(?:\s*,\s*{num})*\s*,?\s*\)|{num})"
    for key, val in re.findall(pattern, text):
        if val.startswith("("):
            out[key] = tuple(float(x) for x in re.findall(num, val))
        else:
            out[key] = val[1:-1] if val.startswith('"') else (val == "true" if val in ("true", "false") else float(val))
    for k in ("id", "slot", "name"):
        if k not in out:
            raise ValueError(f"{path}: needs `{k}`")
    out.setdefault("layer", "over")
    out.setdefault("accent", False)
    out.setdefault("rigid", False)
    return out


def load(folder):
    """The item's mesh object (a new copy in the scene)."""
    path = os.path.join(folder, "item.blend")
    with bpy.data.libraries.load(path, link=False) as (_src, dst):
        dst.objects = ["item"]
    obj = dst.objects[0]
    bpy.context.scene.collection.objects.link(obj)
    return obj


# --- Surface binding ------------------------------------------------------------------------

class Surface:
    """A triangulated surface given twice, at rest and moved (`rest`, `moved`: positions by
    vertex; `tris`: index triples): points bound to the rest one are carried to the moved one."""

    def __init__(self, rest, moved, tris):
        self.rest, self.moved, self.tris = rest, moved, tris
        self.tree = BVHTree.FromPolygons(rest, tris)

    @staticmethod
    def _frame(a, b, c):
        e1 = (b - a).normalized()
        n = (b - a).cross(c - a).normalized()
        return e1, n.cross(e1), n

    def carry(self, p, k=4):
        """Where `p` (near the rest surface) goes on the moved one: the mean, by closeness, of
        what each of its `k` nearest faces makes of it (its barycentric place there, and its
        offset in the face's frame)."""
        loc, _n, _i, d = self.tree.find_nearest(p)
        if loc is None:
            return p.copy()
        # Only faces about as near as the nearest: far off the body, a wider net reaches the
        # other side of the waist, which moves the other way, and the moves cancel.
        near = self.tree.find_nearest_range(p, d * 1.15 + 0.004)
        near.sort(key=lambda h: h[3])
        acc, tot = Vector(), 0.0
        for q, _n, fi, dist in near[:k]:
            ia, ib, ic = self.tris[fi]
            a, b, c = self.rest[ia], self.rest[ib], self.rest[ic]
            u, v, w = _bary(q, a, b, c)
            e1, e2, n = self._frame(a, b, c)
            off = p - q
            lo = (off.dot(e1), off.dot(e2), off.dot(n))
            A, B, C = self.moved[ia], self.moved[ib], self.moved[ic]
            q2 = A * u + B * v + C * w
            f1, f2, m = self._frame(A, B, C)
            wgt = 1.0 / (dist + 0.003) ** 2
            # Near the skin the offset turns with the face; far off it (a hem hanging free) only
            # moves with it: a small turn on a long lever would swing it far.
            turned = q2 + f1 * lo[0] + f2 * lo[1] + m * lo[2]
            moved = q2 + off
            t = min(1.0, max(0.0, (off.length - 0.01) / 0.03))
            acc += turned.lerp(moved, t) * wgt
            tot += wgt
        return acc / tot


def _bary(p, a, b, c):
    v0, v1, v2 = b - a, c - a, p - a
    d00, d01, d11 = v0.dot(v0), v0.dot(v1), v1.dot(v1)
    d20, d21 = v2.dot(v0), v2.dot(v1)
    den = d00 * d11 - d01 * d01
    if abs(den) < 1e-14:
        return 1.0, 0.0, 0.0
    v = (d11 * d20 - d01 * d21) / den
    w = (d00 * d21 - d01 * d20) / den
    return 1.0 - v - w, v, w


def _tris(me, keep=None):
    me.calc_loop_triangles()
    return [tuple(t.vertices) for t in me.loop_triangles if keep is None or all(keep[i] for i in t.vertices)]


def _armless(cos, upper=False):
    """Which of the source body's vertices (`cos`) aren't the arms below the shoulder: in the
    bundle's A pose, beyond the torso's widest (the shoulders' 20 cm) and below them. With
    `upper`, the shoulder caps stay (above 1.2 m, where a pauldron sits): the rest of the arm,
    the elbow on, goes."""
    top = 1.20 if upper else 1.38
    return [not (abs(c.x) > 0.19 and 0.95 < c.z < top) and not (abs(c.x) > 0.24 and c.z <= 0.95) for c in cos]


def _source_surfaces(sex, arms=True):
    """The reference body (the CC0 male) and, for a female base, the female body on the same
    topology: the surface that carries an item onto the base's sex. Without `arms`, an item
    beside the arms (a coat's side by the hands) isn't bound to them: each body's arms hang at
    their own angle and would carry it out with them."""
    from . import cc0_body
    male = cc0_body.load("male")
    tris = _tris(male.data, None if arms is True else _armless([v.co for v in male.data.vertices], arms == "upper"))
    rest = [v.co.copy() for v in male.data.vertices]
    if sex == "male":
        moved = rest
    else:
        female = cc0_body.load("female")
        moved = [v.co.copy() for v in female.data.vertices]
        bpy.data.objects.remove(female)
    bpy.data.objects.remove(male)
    return Surface(rest, moved, tris)


def _off_arms(body, arms=False):
    """Which of the base body's vertices aren't the arms an item without `arms` ignores: by the
    arms' bones; for "upper", by each vertex's place on its source body (`src_co`), as
    `_armless` draws the line on the reference body (the bones don't split the upper arm)."""
    if arms == "upper":
        return _armless([Vector(d.vector) for d in body.data.attributes["src_co"].data], upper=True)
    return [not a for a in _arm_bones(body)]


def _arm_bones(body):
    """Which of the base body's vertices the arms below the shoulder own (by their bones)."""
    names = {g.index: g.name for g in body.vertex_groups}
    out = []
    for v in body.data.vertices:
        on = sum(g.weight for g in v.groups if names[g.group].startswith(ARMS))
        out.append(on > 0.2)
    return out


ARMS = ("upperarm_", "forearm_", "hand_", "fingers_", "thumb_", "prop_")


def _base_surface(body, arms=True):
    """The base's body as it stood on its source body (`src_co`) and where the fit put it;
    without `arms`, as `_source_surfaces` (by the arms' bones, here)."""
    me = body.data
    src = me.attributes["src_co"].data
    ok = me.attributes["src_ok"].data
    keep = [d.value > 0.5 for d in ok]
    rest = [Vector(d.vector) for d in src]
    if arms is not True:
        keep = [k and a for k, a in zip(keep, _off_arms(body, arms))]
    moved = [v.co.copy() for v in me.vertices]
    return Surface(rest, moved, _tris(me, keep))


# --- Fitting ----------------------------------------------------------------------------------

def _body_keep(body, arms):
    """Which of the base body's vertices count for fitting (the head joined on later doesn't;
    nor the arms below the shoulder without `arms`)."""
    me = body.data
    keep = [d.value > 0.5 for d in me.attributes["src_ok"].data]
    if arms is not True:
        keep = [k and a for k, a in zip(keep, _off_arms(body, arms))]
    return keep


def _push_out(obj, body, offset, reach=0.05, arms=True):
    """No item vertex nearer the skin than `offset`: one inside or too close goes out along the
    skin's normal (the body's outward faces), those farther than `reach` (a hem hanging free)
    stay."""
    bme = body.data
    keep = _body_keep(body, arms)
    tris = _tris(bme, keep)
    tree = BVHTree.FromPolygons([v.co.copy() for v in bme.vertices], tris)
    moved = 0
    for v in obj.data.vertices:
        q, n, _i, d = tree.find_nearest(v.co)
        if q is None or d > reach:
            continue
        s = (v.co - q).dot(n)
        if s < offset:
            v.co = v.co + n * (offset - s)
            moved += 1
    return moved


# What's bound round bare skin stands this far off it at the least (m): under a flat between two of its
# corners the arm still bulges.
BOUND = 0.005


def _bind(obj, body, rest, pieces):
    """What lay on the reference body's bare skin (rope round a forearm: a piece nowhere `BOUND` + 3 mm
    off it) goes back on this body's: its layer's distance is for what's worn over clothes."""
    from . import cc0_body
    ref = cc0_body.load("male")
    skin = BVHTree.FromPolygons([v.co.copy() for v in ref.data.vertices], [tuple(p.vertices) for p in ref.data.polygons])
    bpy.data.objects.remove(ref)
    off = [skin.find_nearest(r)[3] for r in rest]
    loose = {k for k, d in zip(pieces, off) if d > BOUND + 0.003}
    keep = _body_keep(body, True)
    tree = BVHTree.FromPolygons([v.co.copy() for v in body.data.vertices], _tris(body.data, keep))
    for v, k, d in zip(obj.data.vertices, pieces, off):
        if k not in loose:
            q, n, _i, _d = tree.find_nearest(v.co)
            v.co = q + n * (BOUND + d)


# The most `_clear_peaks` moves any item vertex (m).
PEAK_CAP = 0.05


def _clear_peaks(obj, body, offset, rounds=8, arms=True, above=None):
    """From the body's side: a body vertex at or past the item's surface (a bust's tip, a
    shoulder's point, under the middle of one of the item's big faces, where no item vertex is
    near it) pushes that face's vertices out along the face's normal until it's `offset` under
    it. The item's lining (faces looking at the body) is left alone."""
    bme = body.data
    keep = _body_keep(body, arms)
    pts = [(v.co.copy(), v.normal.copy()) for v, k in zip(bme.vertices, keep) if k]
    me = obj.data
    # Only where the item is: a hem's rim must not be pushed by the foot below it.
    lo = min(v.co.z for v in me.vertices) + 0.03
    hi = max(v.co.z for v in me.vertices) - 0.03
    lo = lo if above is None else max(lo, above)
    pts = [(p, bn) for p, bn in pts if lo < p.z < hi]
    total = {}
    for _ in range(rounds):
        me.calc_loop_triangles()
        tris = [tuple(t.vertices) for t in me.loop_triangles]
        pos = [v.co.copy() for v in me.vertices]
        tree = BVHTree.FromPolygons(pos, tris)
        push = {}
        for p, bn in pts:
            hit = tree.find_nearest(p, 0.04)
            if hit[0] is None:
                continue
            q, n, fi, _d = hit
            if n.dot(bn) < 0.3:
                continue
            s = (p - q).dot(n)
            # Only a point under the face (its nearest point inside it, straight above), not one
            # beside it: a hip beside a coat's free-hanging side mustn't push it out.
            if ((p - q) - n * s).length > 0.004:
                continue
            if -offset < s < 0.02:
                need = n * (s + offset)
                for vi in tris[fi]:
                    if vi not in push or need.length > push[vi].length:
                        push[vi] = need
        if not push:
            break
        for vi, d in push.items():
            # At most `CAP` in all, over every round.
            had = total.get(vi, Vector())
            room = PEAK_CAP - had.length
            if room <= 0:
                continue
            if d.length > room:
                d = d.normalized() * room
            total[vi] = had + d
            me.vertices[vi].co += d
    return len(push)


def _clear_neck(obj, body, rest, offset=0.010):
    """A collar clear of the neck as it is: the neck is drawn to the authored head after the fit's
    surfaces were taken (`cc0_body.marry_neck`), and the collar of a cape ended up inside it."""
    names = {g.index: g.name for g in body.vertex_groups}
    neck = {v.index for v in body.data.vertices if sum(g.weight for g in v.groups if names[g.group] in ("neck", "head")) > 0.5}
    tris = [t for t in _tris(body.data) if all(i in neck for i in t)]
    collar = [v for v, r in zip(obj.data.vertices, rest) if r.z > 1.36 and abs(r.x) < 0.13]
    if not tris or not collar:
        return
    axis = sum((body.data.vertices[i].co for i in neck), Vector()) / len(neck)
    tree = BVHTree.FromPolygons([v.co.copy() for v in body.data.vertices], tris)
    for v in collar:
        # Out along its level line from the neck's middle, past the neck's outside there.
        d = Vector((v.co.x, v.co.y - axis.y, 0.0))
        if d.length < 1e-4:
            continue
        far = Vector((0.0, axis.y, v.co.z)) + d.normalized() * 0.3
        hit = tree.ray_cast(far, -d.normalized(), 0.3)[0]
        if hit is None:
            continue
        out = (hit - Vector((0.0, axis.y, v.co.z))).length + offset
        if d.length < out and out - d.length < 0.04:
            v.co += d.normalized() * (out - d.length)


# How far round a vertex its move is averaged, by slot (m): a boot or a skirt goes onto a base as
# one shape. Moved each by the face nearest it, a boot's vertices follow whichever toe that is, and
# a skirt goes in between the legs. What isn't listed (hats, hair) keeps its own move.
SMOOTH = {"feet": 0.055, "arms": 0.045, "shoulders": 0.05, "waist": 0.06, "legs": 0.03, "torso": 0.035, "back": 0.06}


def _pieces(me):
    """Which connected piece each vertex is in, vertices in one place counting as joined (a piece
    is split where its colors meet)."""
    at = list(range(len(me.vertices)))

    def root(i):
        while at[i] != i:
            at[i] = at[at[i]]
            i = at[i]
        return i
    seen = {}
    for v in me.vertices:
        key = tuple(round(c, 5) for c in v.co)
        at[root(v.index)] = root(seen.setdefault(key, v.index))
    for e in me.edges:
        at[root(e.vertices[0])] = root(e.vertices[1])
    return [root(i) for i in range(len(at))]


# A piece no longer than this is hard and small (a knee plate, a buckle, an anklet) and keeps its
# shape: it's moved, turned and scaled whole.
WHOLE = 0.17
# Below the hips a tunic's hem or a skirt spans both legs: there its moves are averaged this wide,
# so it doesn't go in between them.
HIPS, SPAN = 0.90, 0.14


def _whole(points, moves):
    """`moves` as the one stretch of the whole piece nearest them (least squares, held toward a
    plain shift)."""
    import numpy as np
    p = np.array([tuple(q) for q in points])
    m = np.array([tuple(q) for q in moves])
    c, mid = p.mean(axis=0), m.mean(axis=0)
    a = p - c
    hold = np.eye(3) * (len(p) * 0.015 ** 2)
    fit = np.linalg.solve(a.T @ a + hold, a.T @ (m - mid))
    return [Vector(q) for q in a @ fit + mid]


def _stiffen(obj, rest, pieces):
    """A small piece (`WHOLE`) rides its bones as one: every vertex takes the piece's mean
    weights, or a plate over a knee folds when the knee does."""
    members = {}
    for i, k in enumerate(pieces):
        members.setdefault(k, []).append(i)
    for ids in members.values():
        if max(max(rest[i][k] for i in ids) - min(rest[i][k] for i in ids) for k in range(3)) >= WHOLE:
            continue
        mean = {}
        for i in ids:
            for g in obj.data.vertices[i].groups:
                mean[g.group] = mean.get(g.group, 0.0) + g.weight
        top = sorted(mean.items(), key=lambda e: (-e[1], e[0]))[:4]
        total = sum(w for _, w in top)
        if total <= 0.0:
            continue
        for g in obj.vertex_groups:
            g.remove(ids)
        for g, w in top:
            obj.vertex_groups[g].add(ids, w / total, "REPLACE")


def _spread(rest, moves, pieces, radius):
    """`moves` averaged over each vertex's piece within reach of its `rest` place (a Gaussian of
    `radius(p)`); a small piece's as one."""
    from mathutils.kdtree import KDTree
    members = {}
    for i, k in enumerate(pieces):
        members.setdefault(k, []).append(i)
    done = {}
    for ids in members.values():
        size = max(max(rest[i][k] for i in ids) - min(rest[i][k] for i in ids) for k in range(3))
        if size < WHOLE:
            done.update(zip(ids, _whole([rest[i] for i in ids], [moves[i] for i in ids])))
    kd = KDTree(len(rest))
    for i, p in enumerate(rest):
        kd.insert(p, i)
    kd.balance()
    out = []
    for i, p in enumerate(rest):
        if i in done:
            out.append(done[i])
            continue
        acc, tot = Vector(), 0.0
        r = radius(p)
        for _co, j, d in kd.find_range(p, r * 2.0):
            if pieces[j] == pieces[i]:
                w = math.exp(-2.0 * (d / r) ** 2)
                acc += moves[j] * w
                tot += w
        out.append(acc / tot if tot > 0 else moves[i].copy())
    return out


def _clear_smoothly(obj, body, offset, rest, pieces, radius, arms, above=None, rounds=10):
    """`_push_out` and `_clear_peaks` as one smooth swelling: what they'd move each vertex, spread
    over its neighbours, over and over until nothing is left to move. A dent in the body under a
    plate then lifts the plate, not one corner of it."""
    me = obj.data
    for _ in range(rounds):
        before = [v.co.copy() for v in me.vertices]
        _push_out(obj, body, offset, arms=arms)
        _clear_peaks(obj, body, offset, rounds=1, arms=arms, above=above)
        moves = [v.co - b for v, b in zip(me.vertices, before)]
        worst = max(m.length for m in moves)
        # Averaged, a lone push shrinks: brought back to its own size where it was made.
        wide = _spread(rest, moves, pieces, lambda _p: radius * 0.6)
        size = _spread(rest, [Vector((m.length, 0.0, 0.0)) for m in moves], pieces, lambda _p: radius * 0.6)
        top = max((s.x for s in size), default=0.0)
        k = min(3.0, worst / top) if top > 1e-9 else 0.0
        for v, b, m in zip(me.vertices, before, wide):
            v.co = b + m * k
        if worst < 0.0007:
            break


def _skirt(info, rest):
    """The vertices of a sleeved garment's skirt (none if it hasn't sleeves): what hangs inside the
    arms, below the wrists' height. The arms fit its sleeves, but a robe's side beside a heavy
    build's hand must not go out with the hand."""
    if not info.get("sleeves", False):
        return set()
    return {i for i, p in enumerate(rest) if p.z < 0.84 or (p.z < 1.0 and abs(p.x) < 0.25)}


class Arms:
    """The reference body's arms and where a base has them, for its sleeves (`sewing.loft_sleeves`)."""

    def __init__(self, sex, body):
        from . import cc0_body, sewing
        male = cc0_body.load("male")
        co = [v.co.copy() for v in male.data.vertices]
        bpy.data.objects.remove(male)
        to_sex, to_base = _source_surfaces(sex, True), _base_surface(body, True)
        self.line = [Vector(c) for c, _r in sewing.ARM]
        self.at = {}
        for side in (1.0, -1.0):
            here = []
            for p in co:
                t, off = self.place(p, side)
                if side * p.x > 0.19 and off < 0.10 and -0.02 < t < 0.60:
                    here.append((t, p, to_base.carry(p if sex == "male" else to_sex.carry(p))))
            self.at[side] = here
        keep = _arm_bones(body)
        self.skin = BVHTree.FromPolygons([v.co.copy() for v in body.data.vertices], _tris(body.data, keep))

    def place(self, p, side):
        """How far down the arm `p` is (m) and how far from its middle."""
        # Along the straight line: along the arm's own bend, the points inside the elbow jump.
        p = Vector((side * p.x, p.y, p.z)) - self.line[0]
        d = (self.line[-1] - self.line[0]).normalized()
        t = p.dot(d)
        return t, (p - d * t).length

    def carry(self, points, near=0.05, stations=13):
        """`points` on the base: the one stretch of the arm's length beside each, so a ring round
        the arm stays one."""
        import numpy as np
        out = {}
        for side in (1.0, -1.0):
            mine = {i: self.place(p, side)[0] for i, p in points.items() if side * p.x > 0.0}
            if not mine:
                continue
            lo, hi = min(mine.values()), max(mine.values()) + 1e-6
            t = np.array([h[0] for h in self.at[side]])
            p = np.array([tuple(h[1]) for h in self.at[side]])
            m = np.array([tuple(h[2] - h[1]) for h in self.at[side]])
            fits = []
            for k in range(stations):
                w = np.exp(-((t - (lo + (hi - lo) * k / (stations - 1))) / near) ** 2)[:, None]
                c, mid = (p * w).sum(0) / w.sum(), (m * w).sum(0) / w.sum()
                a = p - c
                fits.append((c, mid, np.linalg.solve((a * w).T @ a + np.eye(3) * w.sum() * 0.012 ** 2, (a * w).T @ (m - mid))))
            for i, d in mine.items():
                x = (d - lo) / (hi - lo) * (stations - 1)
                k = min(stations - 2, int(x))
                q = np.array(tuple(points[i]))
                u, v = (q + (q - c) @ f + mid for c, mid, f in fits[k:k + 2])
                out[i] = Vector(u + (v - u) * (x - k))
        return out


def _sleeve_places(obj):
    """How far down its sleeve each vertex is (0 on the body, 1 at the cuff), by index."""
    a = obj.data.attributes.get("sleeve")
    return {i: d.value for i, d in enumerate(a.data) if d.value > 1e-3} if a else {}


def _ease_armholes(obj, sleeve, rounds=4):
    """The armholes and what's next to them eased toward their neighbours: the chest and the arm
    each push the points between them their own way, and a facet there folds over."""
    me = obj.data
    near = {}
    for e in me.edges:
        a, b = e.vertices
        near.setdefault(a, set()).add(b)
        near.setdefault(b, set()).add(a)
    ring = {i for i in near if i not in sleeve and any(j in sleeve for j in near[i])}
    beside = {j for i in ring for j in near[i]}
    cuff = max(sleeve.values()) * 0.8
    for _ in range(rounds):
        was = {i: me.vertices[i].co.copy() for i in range(len(me.vertices))}
        for i in ring | beside:
            if sleeve.get(i, 0.0) < cuff:
                mean = sum((was[j] for j in near[i]), Vector()) / len(near[i])
                me.vertices[i].co = was[i].lerp(mean, 0.5 if i in ring else 0.25)


def _to_arm(obj, sleeve, arms):
    """The sleeves laid on the arms' skin while they take its weights and its shapes (beside the
    hip, a cuff's nearest skin is the hip's). Returns what undoes it."""
    was = {}
    for i, s in sleeve.items():
        v = obj.data.vertices[i]
        was[i] = v.co.copy()
        q = arms.skin.find_nearest(v.co)[0]
        v.co = v.co.lerp(q, min(1.0, s / 0.2))
    return was


def _off_arm(obj, was):
    """`_to_arm` undone, its shape keys brought along."""
    me = obj.data
    for i, co in was.items():
        d = co - me.vertices[i].co
        for k in (me.shape_keys.key_blocks if me.shape_keys else ()):
            k.data[i].co += d
        me.vertices[i].co = co


def _on_cloth(obj, rest, pieces, sleeve=()):
    """What's worn on the garment (a belt, a buckle, buttons: every piece but the biggest) put back
    on it as it lay at rest, after the garment was fitted. Fitted to the body on their own, a belt and
    the cloth under it part, and the cloth comes through."""
    me = obj.data
    size = {}
    for p in me.polygons:
        k = pieces[p.vertices[0]]
        size[k] = size.get(k, 0.0) + p.area
    main = max(size, key=size.get)
    tris = [t for t in _tris(me) if pieces[t[0]] == main and not any(i in sleeve for i in t)]
    now = [v.co.copy() for v in me.vertices]
    cloth = Surface(rest, now, tris)
    members = {}
    for i, k in enumerate(pieces):
        if k != main:
            members.setdefault(k, []).append(i)
    bands = set()
    for k, ids in members.items():
        # A plate over the shoulder isn't on it.
        if max(cloth.tree.find_nearest(rest[i])[3] for i in ids) > 0.04:
            continue
        moves = [cloth.carry(rest[i]) - rest[i] for i in ids]
        extent = max(max(rest[i][k] for i in ids) - min(rest[i][k] for i in ids) for k in range(3))
        if extent < WHOLE:
            moves = _whole([rest[i] for i in ids], moves)
        elif max(rest[i].z for i in ids) - min(rest[i].z for i in ids) < 0.15:
            # (Taller, it's a lining, not a belt.)
            bands.add(k)
        for i, m in zip(ids, moves):
            me.vertices[i].co = rest[i] + m
    if not bands:
        return
    # A band draws in what's under it: a fold that still stands out through it goes behind it.
    pos = [v.co.copy() for v in me.vertices]
    tree = BVHTree.FromPolygons(pos, [t for t in _tris(me) if pieces[t[0]] in bands])
    for v, k in zip(me.vertices, pieces):
        if k != main or v.index in sleeve:
            continue
        q, n, _i, d = tree.find_nearest(v.co, 0.03)
        if q is None:
            continue
        # The band's faces look out from the middle, its edges up and down: out is what counts.
        out = Vector((q.x, q.y, 0.0)).normalized()
        over = (v.co - q).dot(out) + 0.008
        if over > 0.0 and abs(v.co.z - q.z) < 0.02:
            v.co -= out * over


def _follow_cloth(obj, rest, pieces, sleeve=()):
    """What's on the garment (`_on_cloth`) moves as the cloth under it does: with its bones, its
    helpers and its sliders. On weights of their own, buttons sank into a coat on a thin build.
    A small piece goes as the cloth at its middle, whole."""
    me = obj.data
    size = {}
    for p in me.polygons:
        k = pieces[p.vertices[0]]
        size[k] = size.get(k, 0.0) + p.area
    main = max(size, key=size.get)
    tris = [t for t in _tris(me) if pieces[t[0]] == main and not any(i in sleeve for i in t)]
    tree = BVHTree.FromPolygons(rest, tris)
    members = {}
    for i, k in enumerate(pieces):
        if k != main:
            members.setdefault(k, []).append(i)
    keys = [k for k in me.shape_keys.key_blocks[1:]] if me.shape_keys else []
    base = me.shape_keys.key_blocks[0] if me.shape_keys else None
    weights = [{g.group: g.weight for g in v.groups} for v in me.vertices]
    todo = []
    for ids in members.values():
        if max(tree.find_nearest(rest[i])[3] for i in ids) > 0.04:
            continue
        extent = max(max(rest[i][k] for i in ids) - min(rest[i][k] for i in ids) for k in range(3))
        mid = sum((rest[i] for i in ids), Vector()) / len(ids)
        for i in ids:
            q, _n, fi, _d = tree.find_nearest(mid if extent < WHOLE else rest[i])
            t = tris[fi]
            todo.append((i, t, _bary(q, *(rest[j] for j in t))))
    for i, t, bary in todo:
        acc = {}
        for j, b in zip(t, bary):
            for g, w in weights[j].items():
                acc[g] = acc.get(g, 0.0) + w * max(0.0, b)
        top = sorted(acc.items(), key=lambda e: -e[1])[:4]
        total = sum(w for _, w in top) or 1.0
        for g in weights[i]:
            obj.vertex_groups[g].remove([i])
        for g, w in top:
            obj.vertex_groups[g].add([i], w / total, "REPLACE")
    for key in keys:
        off = [(i, sum(((key.data[j].co - base.data[j].co) * b for j, b in zip(t, bary)), Vector())) for i, t, bary in todo]
        for i, d in off:
            key.data[i].co = base.data[i].co + d


# Bones a garment on the torso, the waist or the legs never follows: a coat's side beside the
# hand must not swing out with it.
HANDS = ("forearm_", "hand_", "fingers_", "thumb_", "prop_")


def _weights(obj, body, skip, avoid=(), arms=True):
    """Each item vertex takes the biped weights of the body's surface under it (the nearest
    face's, by barycentric place), its two largest, normalized; helpers (`skip`) not. The body's
    faces owned by bones starting with `avoid` aren't candidates, nor (for "upper" `arms`) the
    arms below the shoulder caps."""
    bme = body.data
    names = {g.index: g.name for g in body.vertex_groups}
    keep = [d.value > 0.5 for d in bme.attributes["src_ok"].data]
    if arms == "upper":
        keep = [k and a for k, a in zip(keep, _off_arms(body, arms))]
    if avoid:
        for v in bme.vertices:
            top = max(((g.weight, names[g.group]) for g in v.groups), default=(0.0, ""))[1]
            if top.startswith(avoid):
                keep[v.index] = False
    tris = _tris(bme, keep)
    pos = [v.co.copy() for v in bme.vertices]
    tree = BVHTree.FromPolygons(pos, tris)
    vw = [{names[g.group]: g.weight for g in v.groups if g.weight > 0 and names[g.group] not in skip} for v in bme.vertices]
    groups = {}
    for v in obj.data.vertices:
        q, _n, fi, _d = tree.find_nearest(v.co)
        if q is None:
            continue
        ia, ib, ic = tris[fi]
        u, w1, w2 = _bary(q, pos[ia], pos[ib], pos[ic])
        acc = {}
        for idx, k in ((ia, u), (ib, w1), (ic, w2)):
            for n, x in vw[idx].items():
                acc[n] = acc.get(n, 0.0) + x * max(0.0, k)
        top = sorted(acc.items(), key=lambda t: -t[1])[:2]
        tot = sum(x for _, x in top) or 1.0
        for n, x in top:
            if n not in groups:
                groups[n] = obj.vertex_groups.get(n) or obj.vertex_groups.new(name=n)
            groups[n].add([v.index], x / tot, "REPLACE")


# How far below the body's lowest point an item may reach (m): a sole's thickness.
FLOOR = 0.008

# How far off the skin a held item's vertex rides its bone whole (m); it blends in over HOLD_BLEND.
HOLD_FROM, HOLD_BLEND = 0.04, 0.02


def _hold(obj, body, bone, start):
    """`obj`'s vertices further than `start` from `body`'s surface onto `bone` alone, blending
    from the body's weights over HOLD_BLEND."""
    from . import chains
    bme = body.data
    tree = BVHTree.FromPolygons([v.co.copy() for v in bme.vertices], [tuple(p.vertices) for p in bme.polygons])
    names = {g.index: g.name for g in obj.vertex_groups}
    weights = {}
    for v in obj.data.vertices:
        q, _n, _i, d = tree.find_nearest(v.co)
        if q is None:
            continue
        t = min(max((d - start) / HOLD_BLEND, 0.0), 1.0)
        if t <= 0.0:
            continue
        own = {names[g.group]: g.weight * (1.0 - t) for g in v.groups if g.weight > 0}
        own[bone] = own.get(bone, 0.0) + t
        weights[v.index] = own
    chains.reweigh(obj, weights, keep=4)


# How far from the middle, between the shins, an ankle-long garment still sways (m), and how far
# above the knee it takes to ride on them (m).
SWAYS, SWAY_BLEND, KNEE_BLEND = 0.0, 0.04, 0.18


def _ride_shins(obj, armature, item):
    """An ankle-long garment below the knee: what lies on a shin rides on it, and only the cloth
    between the two sways on its chains. A lifted shin came out through what hung back."""
    from . import chains
    prefix = f"extra_{item.replace('.', '_')}_"
    knee = armature.data.bones["calf_l"].head_local.z
    names = {g.index: g.name for g in obj.vertex_groups}
    weights = {}
    for v in obj.data.vertices:
        down = min(max((knee + KNEE_BLEND - v.co.z) / KNEE_BLEND, 0.0), 1.0)
        beside = min(max((abs(v.co.x) - SWAYS) / SWAY_BLEND, 0.0), 1.0)
        own = {names[g.group]: g.weight for g in v.groups if g.weight > 0}
        still = {n: w for n, w in own.items() if not n.startswith(prefix)}
        if down * beside <= 0.0 or not still or len(still) == len(own):
            continue
        weights[v.index] = {n: w * (1.0 - down * beside) if n.startswith(prefix) else w for n, w in own.items()}
    chains.reweigh(obj, weights, keep=4)


def _materials(obj):
    """The item's faces on the base's material slots (by their materials' names)."""
    from . import mesh
    me = obj.data
    names = [m.name.split(".")[0] if m else "cloth" for m in me.materials]
    slot_of = [mesh.MATERIAL_SLOTS.index(n) if n in mesh.MATERIAL_SLOTS else 1 for n in names]
    polys = [slot_of[p.material_index] if p.material_index < len(slot_of) else 1 for p in me.polygons]
    me.materials.clear()
    for s in mesh.MATERIAL_SLOTS:
        me.materials.append(mesh.material(s))
    for p, s in zip(me.polygons, polys):
        p.material_index = s


def _arms(info):
    """How much of the arms an item is fitted to (bound, pushed out of, weighted to): all of them
    (True: gloves, bracers, a sleeved garment), none (False: what's on the torso, the waist, the
    legs or the back hangs beside them), or "upper" (the shoulders: a cloak's pauldron rides the
    shoulder cap, but its side, beside the elbow and the hand in the reference body's A pose,
    mustn't be carried out with the arm)."""
    if "sleeve" in info["id"] or info.get("sleeves", False):
        return True
    if info["slot"] == "shoulders":
        return "upper"
    return info["slot"] not in ("torso", "back", "waist", "legs")


def _strap_handle(obj, armature, s, m, at, side, back, up, radius):
    """A strapped item (a shield on the forearm) gets its grip: a bar where the closed fist of
    hand `s` is (the prop bone's head, along the knuckles), on two posts that reach its back.
    The item is slid in its own plane till the fist is behind its middle, on the back of the
    hand's side, its back just clear of the knuckles. In the item's own frame (`m`, `at`,
    `side`, `back`, `up` place it, as `_place_grip` does)."""
    import bmesh
    from . import hands as hand_rig
    bones = armature.data.bones
    if bones.get(f"fingers_02_{s}") is None or "Col" not in obj.data.color_attributes:
        return
    fist, knuckles, dorsal = hand_rig.fist_centre(armature, s, radius)
    frame = Matrix((side, back, up)).transposed()
    to_item = lambda p: frame.inverted() @ ((m.inverted() @ (armature.matrix_world @ p)) - at)  # noqa: E731
    turn = lambda d: (frame.inverted() @ (m.to_3x3().inverted() @ (armature.matrix_world.to_3x3() @ d))).normalized()  # noqa: E731
    c, along, out = to_item(fist), turn(knuckles), turn(dorsal)
    # The shield's face: the way its body is thinnest (its plane's normal), from the fist toward
    # it. Its back is found by a ray from behind the fist, and the shield is moved along its
    # normal till its back lies just past the knuckles, whichever way its maker tilted it.
    import numpy
    from mathutils.bvhtree import BVHTree
    pts = numpy.array([tuple(v.co) for v in obj.data.vertices])
    centre = pts.mean(axis=0)
    _, vecs = numpy.linalg.eigh(numpy.cov((pts - centre).T))
    n = Vector(tuple(vecs[:, 0])).normalized()
    # On the back of the hand's side, as the clips carry it; slid in its plane so the fist is
    # behind its middle (the boss), where a centre grip's bar is.
    if out.dot(n) < 0:
        n = -n
    slide = Vector(tuple(centre)) - c
    slide -= n * slide.dot(n)
    for v in obj.data.vertices:
        v.co -= slide

    def back_at(p):
        tree = BVHTree.FromPolygons([v.co.copy() for v in obj.data.vertices], [tuple(f.vertices) for f in obj.data.polygons])
        hit = tree.ray_cast(p - n * 0.5, n)
        return None if hit[0] is None else (hit[0] - p).dot(n)

    d = back_at(c)
    if d is None:
        d = min(((v.co - c).dot(n) for v in obj.data.vertices if ((v.co - c) - n * (v.co - c).dot(n)).length < 0.12), default=0.0)
    # The fist's knuckles, and a gauntlet over them, clear of its back.
    clear = 0.055
    for v in obj.data.vertices:
        v.co += n * (clear - d)
    print(f"strap: shield slid {slide.length:.3f} m and moved {clear - d:+.3f} m off the fist")
    half = 0.06
    ends = [c + along * (half * e * 0.92) for e in (-1, 1)]
    posts = [back_at(e) for e in ends]
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    col = bm.verts.layers.float_color["Col"]
    slot = list(mesh_slots()).index("metal")

    def rod(a, b, r, sides=6):
        d = (b - a).normalized()
        u = d.orthogonal().normalized()
        w = d.cross(u)
        rings = [[bm.verts.new(p + (u * math.cos(2 * math.pi * k / sides) + w * math.sin(2 * math.pi * k / sides)) * r)
                  for k in range(sides)] for p in (a, b)]
        faces = [bm.faces.new((rings[0][k], rings[0][(k + 1) % sides], rings[1][(k + 1) % sides], rings[1][k]))
                 for k in range(sides)]
        faces += [bm.faces.new(list(reversed(rings[0]))), bm.faces.new(rings[1])]
        for f in faces:
            f.material_index = slot
            f.smooth = False
            for v in f.verts:
                v[col] = (0.30, 0.31, 0.34, 1.0)
        return faces

    made = rod(c - along * half, c + along * half, radius)
    # Two posts from the bar's ends to the shield's back, along its normal.
    for e, reach in zip(ends, posts):
        made += rod(e, e + n * ((reach if reach is not None else clear) + 0.006), radius * 0.8, 4)
    bmesh.ops.recalc_face_normals(bm, faces=made)
    bm.to_mesh(obj.data)
    bm.free()


def mesh_slots():
    from . import mesh
    return mesh.MATERIAL_SLOTS


def _place_grip(obj, armature, info):
    """A held item (a weapon, a shield, a lantern: `grip` in its `item.ron`) on its hand bone, not
    fitted to the body. It is modelled in its own frame: the grip at the origin, +Z along it
    (a bow's upper limb, a blade's point), +Y its back (a bow's string side). `grip_up` and
    `grip_back` say where those point in the hand bone's own frame (+Y along the bone, as
    Blender's bones), `grip_at` how far along the bone the grip sits (a fraction of its length).
    The official champion whose moves the weapon class plays sets them, so its clips aim the
    item as they aim theirs (a bow stands upright at the full draw). Rigid, on that bone alone,
    unless it brings bones of its own: `mftr_bones` on the item object, [(name, head, tail,
    parent)] in its grip frame ("grip" the hand), added to the rig, and its vertex groups (a
    "grip" group for what rides the hand). A bow's limbs and string, named as the official
    champion's, so its clips' channels for them play on it. `grip_scale`: see `place`."""
    import json
    bone = armature.data.bones[info["grip"]]
    up = Vector(info.get("grip_up", (0.0, 1.0, 0.0))).normalized()
    back = Vector(info.get("grip_back", (0.0, 0.0, 1.0)))
    back = (back - up * back.dot(up)).normalized()
    side = back.cross(up)
    at = Vector((0.0, bone.length * info.get("grip_at", 0.5), 0.0))
    m = armature.matrix_world @ bone.matrix_local
    held = info["grip"]
    if info.get("grasp_strap"):
        _strap_handle(obj, armature, held[-1], m, at, side, back, up, info["grasp_radius"])
    elif "grasp_radius" in info:
        # Gripped in the fist (see `hands`, and the forge's `grip`): it rides that hand's prop
        # bone, which the forge keys so the hand closes on it; the point `grasp_at` along it sits
        # in the fist's middle (the prop bone's head), turned as `grip_up` and `grip_back` say in
        # the hand's frame.
        prop = armature.data.bones["prop_" + held[-1]]
        prop.use_deform = True
        at = m.inverted() @ (armature.matrix_world @ prop.head_local) - up * info.get("grasp_at", 0.0)
        held = prop.name

    # Worn rather than held (a circlet on the head): modelled round a bone `grip_scale` long, and
    # scaled to this base's (a heavy build's head is a fifth bigger).
    k = bone.length / info["grip_scale"] if info.get("grip_scale") else 1.0

    def place(c):
        c = Vector(c) * k
        return m @ (at + side * c.x + back * c.y + up * c.z)

    for v in obj.data.vertices:
        v.co = place(v.co.copy())
    own = json.loads(obj.get("mftr_bones", "[]"))
    if not own:
        obj.vertex_groups.clear()
        g = obj.vertex_groups.new(name=held)
        g.add([v.index for v in obj.data.vertices], 1.0, "REPLACE")
        return
    if "grip" in obj.vertex_groups:
        obj.vertex_groups["grip"].name = held
    world_back = (m.to_3x3() @ back).normalized()
    inv = armature.matrix_world.inverted()
    prev = bpy.context.view_layer.objects.active
    bpy.context.view_layer.objects.active = armature
    bpy.ops.object.mode_set(mode="EDIT")
    eb = armature.data.edit_bones
    for name, head, tail, parent in own:
        b = eb.new(name)
        b.head, b.tail = inv @ place(head), inv @ place(tail)
        b.use_deform = True
        b.align_roll(inv.to_3x3() @ world_back)
        b.parent = eb[held if parent == "grip" else parent]
    bpy.ops.object.mode_set(mode="OBJECT")
    bpy.context.view_layer.objects.active = prev
    for pb in armature.pose.bones:
        pb.rotation_mode = "QUATERNION"


def fit_items(armature, body, gender, room=1.0, only=None):
    """Every wardrobe item fitted to `body` (a base just built, before its mass is baked) and
    skinned to `armature`, as catalog parts. Returns `made` entries (as `parts.build_parts`'s,
    with `covers`). `room` scales the layers' distances off the skin: the heavy builds' greater
    bulk moves further under the cloth. `only`: just these ids."""
    from . import body_rig, chains, mesh, parts
    found = [i for i in items() if only is None or i[1]["id"] in only]
    if not found or "src_co" not in body.data.attributes:
        return []
    sex = "male" if gender == "masculine" else "female"
    surfaces = {}
    made = []
    for folder, info in found:
        obj = load(folder)
        me = obj.data
        # The body bones whose skin it replaces outright (a helm's head, a stone fist's hand).
        hides = info.get("hides", "").split()
        if info.get("grip"):
            # Held, not worn: on the hand, rigid; it covers nothing.
            _place_grip(obj, armature, info)
            obj.name = f"part.{info['id']}"
            me.name = obj.name
            _materials(obj)
            if "Col" in me.color_attributes:
                me.color_attributes.active_color = me.color_attributes["Col"]
                me.color_attributes.render_color_index = me.color_attributes.active_color_index
            obj.parent = armature
            mod = obj.modifiers.new("Armature", "ARMATURE")
            mod.object = armature
            flags = {"rigid": True}
            if "grasp_radius" in info:
                flags["grasp"] = {
                    "hand": info["grip"][-1], "radius": info["grasp_radius"], "at": info.get("grasp_at", 0.0),
                    "up": tuple(info.get("grip_up", (0.0, 1.0, 0.0))), "back": tuple(info.get("grip_back", (0.0, 0.0, 1.0))),
                    "span": tuple(info.get("grasp_span", (0.0, 0.0))), "edge": bool(info.get("grasp_edge", False)),
                    "on_hand": bool(info.get("grasp_on_hand", False)), "upright": bool(info.get("grasp_upright", False)),
                    "strap": bool(info.get("grasp_strap", False)),
                }
            made.append((info["id"], info["slot"], info["name"], hides, bool(info["accent"]), mesh.triangle_count(obj), 0,
                         flags))
            continue
        arms = _arms(info)
        if arms not in surfaces:
            surfaces[arms] = (_source_surfaces(sex, arms), _base_surface(body, arms))
        to_sex, to_base = surfaces[arms]
        rest = [v.co.copy() for v in me.vertices]
        pieces = _pieces(me)
        for v in me.vertices:
            p = v.co if sex == "male" else to_sex.carry(v.co)
            v.co = to_base.carry(p)
        sleeve = _sleeve_places(obj)
        if sleeve and "sleeves" not in surfaces:
            surfaces["sleeves"] = Arms(sex, body)
        skirt = {i for i in _skirt(info, rest) if i not in sleeve}
        if skirt:
            if False not in surfaces:
                surfaces[False] = (_source_surfaces(sex, False), _base_surface(body, False))
            for i in skirt:
                p = rest[i] if sex == "male" else surfaces[False][0].carry(rest[i])
                me.vertices[i].co = surfaces[False][1].carry(p)
        offset = LAYERS.get(info["layer"], 0.006) * room
        radius = info.get("smooth", SMOOTH.get(info["slot"], 0.0))
        if radius > 0.0:
            spans = info["slot"] in ("torso", "waist", "back", "shoulders")

            def reach(p, radius=radius, spans=spans):
                # (Not a cuff, hanging by the hips but round an arm.)
                t = min(1.0, max(0.0, (HIPS - p.z) / 0.10)) if spans and not (skirt and p.z > 0.84 and abs(p.x) >= 0.25) else 0.0
                return radius + (max(radius, SPAN) - radius) * t
            # A cuff hangs beside the skirt, and mustn't draw it along.
            apart = [-1 - k if (skirt and p.z < 1.0 and i not in skirt) or sleeve.get(i, 0.0) > 0.15 else k for i, (p, k) in enumerate(zip(rest, pieces))]
            moves = _spread(rest, [v.co - r for v, r in zip(me.vertices, rest)], apart, reach)
            for v, r, m in zip(me.vertices, rest, moves):
                v.co = r + m
            # A boot hides the foot whole, toes and all: it need only clear the leg.
            if skirt:
                _clear_smoothly(obj, body, offset, rest, apart, radius, False)
                hung = {i: me.vertices[i].co.copy() for i in skirt}
            _clear_smoothly(obj, body, offset, rest, apart, radius, arms, above=0.16 if info["slot"] == "feet" else None)
            for i, co in (surfaces["sleeves"].carry({i: rest[i] for i in sleeve}) if sleeve else {}).items():
                me.vertices[i].co = me.vertices[i].co.lerp(co, min(1.0, sleeve[i] / 0.2))
            if sleeve:
                _ease_armholes(obj, sleeve)
            # What the averaging still leaves in the skin (a cuff round a thin wrist), each on its own.
            _push_out(obj, body, offset * 0.6, arms=arms)
            _clear_peaks(obj, body, offset * 0.6, rounds=6 if sleeve else 4, arms=arms, above=0.16 if info["slot"] == "feet" else None)
            if info.get("binds"):
                _bind(obj, body, rest, pieces)
            if info["slot"] in ("torso", "shoulders", "back"):
                _clear_neck(obj, body, rest)
            if skirt:
                for i, co in hung.items():
                    me.vertices[i].co = co
            if info.get("on_cloth", False):
                _on_cloth(obj, rest, pieces, sleeve)
        else:
            _push_out(obj, body, offset, arms=arms)
            _clear_peaks(obj, body, offset, arms=arms)
        # Nothing sinks into the floor: a boot's sole pushed out off a heavy build's foot stays
        # within FLOOR of the body's lowest point.
        ground = min(v.co.z for v in body.data.vertices)
        for v in me.vertices:
            if v.co.z < ground - FLOOR:
                v.co.z = ground - FLOOR
        obj.name = f"part.{info['id']}"
        me.name = obj.name
        _materials(obj)
        if "Col" in me.color_attributes:
            me.color_attributes.active_color = me.color_attributes["Col"]
            me.color_attributes.render_color_index = me.color_attributes.active_color_index
        was = _to_arm(obj, sleeve, surfaces["sleeves"]) if sleeve else {}
        # A hem at the ankles hangs from the shins, not from the feet: a toe's turn would throw it.
        feet = ("foot_", "toe_") if info.get("rides_shins") else ()
        _weights(obj, body, set(body_rig.NAMES), feet + (
                 HANDS if arms == "upper" or info["slot"] in ("torso", "back", "waist", "legs") else ()), arms)
        # What it has on the hands closes with the fingers, joint by joint.
        from . import hands as hand_rig
        hand_rig.glove(armature, obj)
        obj.parent = armature
        mod = obj.modifiers.new("Armature", "ARMATURE")
        mod.object = armature
        # The helpers' weights too: the item follows the body sliders and the sculpting.
        body_rig.transfer(body, obj)
        # A sim's mesh is irregular: smooth its helper weights longer, under the step limit.
        _off_arm(obj, was)
        body_rig.limit_steps(obj, max_step=0.28, rounds=240)
        if radius > 0.0 and info["slot"] not in ("torso", "legs"):
            _stiffen(obj, rest, pieces)
        if info.get("hold"):
            # A hard thing standing off the body rides one bone whole (22 §4: a quiver's arrows
            # mustn't follow the arm); what lies on the body keeps the body's weights.
            _hold(obj, body, info["hold"], info.get("hold_from", HOLD_FROM))
        if info.get("chains"):
            # What hangs below the hips swings on spring-bone chains (22 §4.5, BW6).
            chains.hang_cloth(obj, armature, info["id"], int(info["chains"]), info.get("chain_turn", 45.0),
                              info.get("swing", 1.0), info.get("chain_from", "pelvis"), info.get("chain_arc"))
            if info.get("rides_shins"):
                _ride_shins(obj, armature, info["id"])
            # The chains take up to four bones a vertex, so a helper can drop out at one vertex and
            # stay on its neighbour (a long skirt's, below the hip): smoothed again around them.
            body_rig.limit_steps(obj, max_step=0.28, rounds=240)
        body_rig.clamp_steps(obj)
        was = _to_arm(obj, sleeve, surfaces["sleeves"]) if sleeve else {}
        parts.transfer_shape_keys(body, obj)
        _off_arm(obj, was)
        if sleeve:
            me.attributes.remove(me.attributes["sleeve"])
        if info.get("on_cloth", False):
            _follow_cloth(obj, rest, pieces, sleeve)
            body_rig.clamp_steps(obj)
        made.append((info["id"], info["slot"], info["name"], hides, bool(info["accent"]), mesh.triangle_count(obj), 0,
                     {"covers": True, "rigid": bool(info["rigid"]), "layer": info["layer"]}))
    return made


def record_source(obj):
    """Before the fit: each body vertex's place on its source body (`src_co`), and which have
    one (`src_ok`); the head joined on later has none."""
    me = obj.data
    a = me.attributes.new("src_co", "FLOAT_VECTOR", "POINT")
    b = me.attributes.new("src_ok", "FLOAT", "POINT")
    for i, v in enumerate(me.vertices):
        a.data[i].vector = v.co
        b.data[i].value = 1.0


def strip_source(obj):
    """The fitting's attributes, gone before export."""
    me = obj.data
    for n in ("src_co", "src_ok"):
        if n in me.attributes:
            me.attributes.remove(me.attributes[n])
