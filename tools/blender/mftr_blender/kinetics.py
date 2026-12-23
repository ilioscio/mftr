# SPDX-License-Identifier: AGPL-3.0-or-later
"""Body mechanics (24): how a champion gets from one key pose to the next.

A clip is authored as a few key poses. Interpolating them joint by joint moves every joint in
lockstep, which is what a puppet does: nothing leads, nothing lags, an arm swings as straight
as its two keys. Here the poses stay exactly as authored **at their keys**, and everything
between them is solved again on every frame, the way a body does it:

- **The kinetic chain.** On a `strike` segment the parts move one after another: the hips
  open, the spine follows, the shoulder, then the elbow, and the hand and what it holds last,
  each starting while the one before it is still going and the last ones accelerating into the
  contact. The arm stays folded until late and extends into the blow; the elbow swings out
  ahead of the hand. Other segments get the same order, gently (`ORDER`).
- **Arcs.** Hands travel round the shoulder in the chest's own frame (a direction and a reach),
  so a turning torso carries the arm and the weapon round with it. A hand holding a point in the
  world (a maul's head resting on the ground, a planted staff) stays on it.
- **Feet.** Planted feet are planted on every frame. A foot whose next plant is elsewhere picks
  itself up and steps. Knees bend over the toes.
- **Joints.** The collarbone rises and comes forward with the arm (the shoulder's rhythm); the
  elbow and the knee never lock straight; the upper arm rolls with the elbow's hinge, and the
  forearm takes the hand's roll.
- **Impacts** (`jolt`): a blow landing drops the hips and rings through the spine, damped.

Everything is baked at build time as a key per frame, so none of it costs the game anything.
"""

import math

import bpy
from mathutils import Euler, Matrix, Quaternion, Vector

from . import clips

# When each part moves within a strike: (start, end) as fractions of the segment, and the
# exponent of its progress (over 1: it accelerates into the end).
STRIKE = {
    "pelvis": (0.00, 0.62, 1.15), "spine_01": (0.06, 0.70, 1.2), "spine_02": (0.12, 0.78, 1.25), "chest": (0.16, 0.84, 1.3),
    "clavicle": (0.20, 0.88, 1.3), "arm": (0.26, 1.00, 1.45), "reach": (0.45, 1.00, 1.7), "hand": (0.34, 1.00, 1.9),
    "neck": (0.0, 0.7, 1.0), "head": (0.0, 0.6, 1.0), "foot": (0.0, 0.66, 1.0), "drop": (0.05, 0.92, 1.4),
}
# How far ahead (+) or behind (-) of the middle each part runs on every other segment.
ORDER = {"pelvis": 0.16, "spine_01": 0.12, "spine_02": 0.08, "chest": 0.04, "clavicle": 0.02, "arm": 0.0, "reach": -0.06,
         "hand": -0.10, "neck": 0.05, "head": 0.08, "foot": 0.12, "drop": 0.10}
MAX_ARM = 0.985     # reach of a "straight" arm: about 20 degrees of bend stay in the elbow
MAX_LEG = 0.994

enabled = False     # `champion.build` and the move library turn it on (`library._clip` asks)


def _part(bone):
    base = bone[:-2] if bone.endswith(("_l", "_r")) else bone
    return {"upperarm": "arm", "forearm": "reach", "hand": "hand", "fingers": "hand", "thumb": "hand", "prop": "hand",
            "thigh": "foot", "calf": "foot", "foot": "foot", "toe": "foot"}.get(base, base if base in STRIKE else "hand")


def _smooth(u):
    return u * u * (3.0 - 2.0 * u)


def progress(u, ease, part, weight=1.0):
    """How far `part` is through a segment at `u` (0-1), by how the segment's first key leaves."""
    if ease == "hold":
        return 0.0 if u < 1.0 else 1.0
    if ease == "strike":
        a, b, p = STRIKE[part]
        w = min(1.0, max(0.0, (u - a) / (b - a)))
        # Parts that finish early slow down as they hand their speed on.
        return (_smooth(w) if b < 0.95 else w) ** p
    if ease == "snap":
        return u
    lead = ORDER.get(part, 0.0) * weight
    if ease == "whip":
        return u ** max(1.2, 2.6 - 7.0 * lead)
    if ease == "settle":
        return 1.0 - (1.0 - u) ** max(1.4, 2.6 + 4.0 * lead)
    return u + lead * 16.0 * u * u * (1.0 - u) * (1.0 - u)


def _slopes(ts, vs, loop):
    """Monotone cubic (Fritsch-Carlson) slopes: smooth through a key on the way, still at a
    turning point, never past either."""
    n = len(ts)
    d = [(vs[i + 1] - vs[i]) / (ts[i + 1] - ts[i]) for i in range(n - 1)]
    m = [0.0] * n
    for i in range(1, n - 1):
        if d[i - 1] * d[i] > 0:
            m[i] = 2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i])
    if loop and n > 2 and d[0] * d[-1] > 0:
        m[0] = m[-1] = 2.0 * d[0] * d[-1] / (d[0] + d[-1])
    return m


class Curve:
    """Scalars through the keys: monotone cubics on `ease` segments, straight (shaped by
    `progress`) on the others."""

    def __init__(self, ts, rows, eases, loop):
        self.ts, self.rows, self.eases = ts, rows, eases
        self.m = [_slopes(ts, [r[k] for r in rows], loop) for k in range(len(rows[0]))]

    def at(self, i, u, part):
        a, b = self.rows[i], self.rows[i + 1]
        e = self.eases[i]
        x = progress(u, e, part)
        if e != "ease":
            return [p + (q - p) * x for p, q in zip(a, b)]
        h = self.ts[i + 1] - self.ts[i]
        x2, x3 = x * x, x * x * x
        return [p * (2 * x3 - 3 * x2 + 1) + m[i] * h * (x3 - 2 * x2 + x) + q * (3 * x2 - 2 * x3) + m[i + 1] * h * (x3 - x2)
                for p, q, m in zip(a, b, self.m)]


def _slerp_dir(a, b, x):
    q = a.rotation_difference(b)
    return Quaternion().slerp(q, x) @ a


def _basis(x, y):
    """A rotation whose X is `x` and whose Y is nearest `y`."""
    x = x.normalized()
    y = y - x * y.dot(x)
    y = y.normalized() if y.length > 1e-6 else x.orthogonal().normalized()
    z = x.cross(y)
    return Matrix((x, y, z)).transposed().to_quaternion()


class Body:
    """The rest skeleton, and forward kinematics on it without touching Blender's."""

    def __init__(self, armature):
        self.arm = armature
        bones = armature.data.bones
        self.names = [b.name for b in bones]
        self.parent = {b.name: b.parent.name if b.parent else None for b in bones}
        self.head = {b.name: b.head_local.copy() for b in bones}
        self.tail = {b.name: b.tail_local.copy() for b in bones}
        self.rest = {b.name: b.matrix_local.to_quaternion() for b in bones}
        self.dir = {b.name: (b.tail_local - b.head_local).normalized() for b in bones}
        self.len = {b.name: b.length for b in bones}

    def read(self):
        """The posed armature: each bone's turn from rest (armature axes) and head position."""
        pb = self.arm.pose.bones
        turn = {n: (pb[n].matrix.to_quaternion() @ self.rest[n].inverted()) for n in self.names}
        return turn, {n: pb[n].head.copy() for n in self.names}

    def joint(self, name, turn, pos):
        """Where `name`'s head is, its parent posed."""
        p = self.parent[name]
        return self.head[name].copy() if p is None else pos[p] + turn[p] @ (self.head[name] - self.head[p])


def _arm_pole_rest(body, s):
    """Which way the elbow points at rest: behind the arm."""
    d = body.dir[f"upperarm_{s}"]
    back = Vector((0.0, 1.0, 0.0))
    return (back - d * back.dot(d)).normalized()


def _limb(a, to, l1, l2, pole, limit):
    """Two bones from `a` reaching for `to`: (mid joint, end), the middle toward `pole`."""
    v = to - a
    d = max(min(v.length, (l1 + l2) * limit), abs(l1 - l2) * 1.02 + 1e-4)
    dirn = v.normalized() if v.length > 1e-6 else Vector((0, 0, -1))
    p = pole - dirn * pole.dot(dirn)
    p = p.normalized() if p.length > 1e-5 else dirn.orthogonal().normalized()
    x = (l1 * l1 - l2 * l2 + d * d) / (2 * d)
    return a + dirn * x + p * math.sqrt(max(l1 * l1 - x * x, 0.0)), a + dirn * d


def _twist(q, axis):
    """The angle `q` turns about `axis`."""
    v = Vector((q.x, q.y, q.z)).dot(axis)
    return 2.0 * math.atan2(v, q.w)


def _wrap(a):
    return (a + math.pi) % (2.0 * math.pi) - math.pi


def rhythm(body, pose, turn):
    """The collarbones' share of raised and reaching arms, added to an authored pose: about a
    third of the way up past 30 degrees below level, and forward with a reach across the body."""
    out = dict(pose)
    inv = turn["chest"].inverted()
    for s, k in (("l", 1.0), ("r", -1.0)):
        d = inv @ (turn[f"upperarm_{s}"] @ body.dir[f"upperarm_{s}"])
        up = max(0.0, math.degrees(math.asin(max(-1.0, min(1.0, d.z)))) + 30.0)
        fwd = -d.y
        across = max(0.0, 0.35 - d.x * k)
        lift = min(26.0, 0.24 * up)
        pro = max(-10.0, min(18.0, 9.0 * fwd + 9.0 * across * max(0.0, fwd)))
        was = pose.get(f"clavicle_{s}", (0, 0, 0))
        if isinstance(was, dict):
            continue
        out[f"clavicle_{s}"] = (was[0], was[1] - k * lift, was[2] - k * pro)
    return out


def _solve_key(body, pose, locs):
    """The authored pose at a key, solved by `clips` (its aims, IK targets and grips)."""
    for pb in body.arm.pose.bones:
        pb.rotation_quaternion = Quaternion()
        pb.location = Vector()
    bones = clips.full_body(body.arm)
    clips.pose_only(body.arm, pose, bones, locs)
    return body.read()


def _spec(pose, key):
    v = pose.get(key)
    return v if isinstance(v, dict) else None


def bake(arm, act, frames, keys, loop, jolts=(), rhythmic=True, bones=None):
    """Bake `keys` [(frame, pose, locs, ease)] into `act`, one key per frame, as in the module."""
    body = Body(arm)
    only = set(bones or body.names)
    biped = "upperarm_l" in body.head and "thigh_l" in body.head and "chest" in body.head
    sides = ("l", "r") if biped else ()
    ts = [k[0] for k in keys]
    eases = [k[3] for k in keys]
    solved = []
    for _, pose, locs, _ in keys:
        turn, pos = _solve_key(body, pose, locs)
        if biped and rhythmic and only >= {"clavicle_l", "clavicle_r"}:
            pose = rhythm(body, pose, turn)
            turn, pos = _solve_key(body, pose, locs)
        solved.append((pose, locs or {}, turn, pos))

    # Every bone's turn relative to its parent at each key; Euler degrees where every key has
    # them (a spin's 720 stays two turns), else quaternions.
    rel, euler = {}, {}
    for n in body.names:
        p = body.parent[n]
        rows = []
        for pose, _, turn, _ in solved:
            q = (turn[p].inverted() if p else Quaternion()) @ turn[n]
            if rows and rows[-1].dot(q) < 0:
                q.negate()
            rows.append(q)
        rel[n] = rows
        vals = [pose.get(n, (0.0, 0.0, 0.0)) for pose, *_ in solved]
        # (A grip curls its own fingers, which only the solved pose knows.)
        gripped = n[:-2] in ("fingers", "thumb") and any(_spec(pose, f"grip_{n[-1]}") is not None for pose, *_ in solved)
        if not gripped and all(not isinstance(v, dict) for v in vals):
            euler[n] = Curve(ts, vals, eases, loop)
    moved = sorted({b for _, l, _, _ in solved for b in l})
    loc = {b: Curve(ts, [tuple(l.get(b, (0, 0, 0))) for _, l, _, _ in solved], eases, loop) for b in moved}

    arms, legs = {}, {}
    pole_rest = {s: _arm_pole_rest(body, s) for s in sides}
    for s in sides:
        ua, fa, ha = f"upperarm_{s}", f"forearm_{s}", f"hand_{s}"
        k = 1.0 if s == "l" else -1.0
        rows = []
        for pose, _, turn, pos in solved:
            c = turn["chest"].inverted()
            v = pos[ha] - pos[ua]
            off = pos[fa] - pos[ua]
            d = v.normalized()
            bend = off - d * off.dot(d)
            # A nearly straight arm says little about its elbow: down, back and a little out.
            easy = turn["chest"] @ Vector((0.35 * k, 0.55, -0.75))
            easy = easy - d * easy.dot(d)
            w = min(1.0, bend.length / 0.05)
            pole = bend.normalized() * w + easy.normalized() * (1.0 - w) if bend.length > 1e-5 else easy.normalized()
            q = c @ turn[ha]
            if rows and rows[-1]["hand"].dot(q) < 0:
                q.negate()
            wq = turn[ha].copy()
            if rows and rows[-1]["world_hand"].dot(wq) < 0:
                wq.negate()
            rows.append({"dir": c @ d, "reach": v.length, "pole": (c @ pole).normalized(), "hand": q, "at": pos[ha].copy(),
                         "world_hand": wq, "fixed": _spec(pose, f"ik_hand_{s}") is not None, "grip": _spec(pose, f"grip_{s}"),
                         "via": pose.get(f"via_{s}"), "chest": turn["chest"].copy()})
        arms[s] = rows
        rows = []
        for pose, _, turn, pos in solved:
            th, ca, fo = f"thigh_{s}", f"calf_{s}", f"foot_{s}"
            v = pos[fo] - pos[th]
            d = v.normalized()
            toes = turn[fo] @ Vector((0.0, -1.0, 0.0))
            toes = Vector((toes.x, toes.y, 0.12))
            rows.append({"at": pos[fo].copy(), "foot": turn[fo].copy(), "toes": toes.normalized() if toes.length > 1e-5 else Vector((0, -1, 0)),
                         "planted": _spec(pose, f"ik_foot_{s}") is not None})
            if len(rows) > 1 and rows[-2]["foot"].dot(rows[-1]["foot"]) < 0:
                rows[-1]["foot"].negate()
        legs[s] = rows
    foot_curve = {s: Curve(ts, [tuple(r["at"]) for r in legs[s]], eases, loop) for s in sides}
    reach_curve = {s: Curve(ts, [(r["reach"],) for r in arms[s]], eases, loop) for s in sides}
    hand_curve = {s: Curve(ts, [tuple(r["at"]) for r in arms[s]], eases, loop) for s in sides}
    ground = body.head["foot_l"].z if biped else 0.0

    last = {}
    report = []
    keyed = [n for n in body.names if n in only and (arm.data.bones[n].use_deform or any(n in p for p, *_ in solved))]
    for f in range(0, frames + 1):
        i = max(0, max((j for j, t in enumerate(ts) if t <= f), default=0))
        if i >= len(ts) - 1:
            i = max(0, len(ts) - 2)
        single = len(ts) == 1
        u = 1.0 if single else min(1.0, max(0.0, (f - ts[i]) / (ts[i + 1] - ts[i])))
        e = eases[i]
        j = i if single else i + 1

        def x(part):
            return _smooth(progress(u, e, part)) if e == "ease" else progress(u, e, part)

        # Shake and settle after a blow.
        ring = 0.0
        for at, amount in jolts:
            if f >= at:
                t = (f - at) / 30.0
                ring += amount * math.exp(-9.0 * t) * math.cos(26.0 * t) if f > at else 0.0
        turn, pos, local, offset = {}, {}, {}, {}
        for n in body.names:
            p = body.parent[n]
            up = turn[p] if p else Quaternion()
            part = _part(n)
            if n in euler:
                v = euler[n].at(i, u, part) if not single else keys[0][1].get(n, (0, 0, 0))
                r = [v[0], v[1], v[2]]
                if ring and n in ("spine_01", "spine_02"):
                    r[0] += 5.0 * ring
                if ring and n == "head":
                    r[0] -= 6.0 * ring
                q = Euler([math.radians(a) for a in r], "XYZ").to_quaternion()
            else:
                q = rel[n][i].slerp(rel[n][j], x(part))
            pos[n] = body.joint(n, turn, pos)
            if n in loc and not single:
                l = Vector(loc[n].at(i, u, part))
                if n == "pelvis":
                    # The drop and the drive are two moves: the hips turn first, the weight falls into it.
                    l.z = loc[n].at(i, u, "drop")[2] - 0.035 * ring
                offset[n] = l
            elif n in loc:
                offset[n] = Vector(loc[n].rows[0])
            pos[n] += up @ offset.get(n, Vector())
            turn[n] = up @ q
            local[n] = q
            for s in sides:
                if n == f"hand_{s}" and f"hand_{s}" in only:
                    _bend_arm(body, s, arms[s], reach_curve[s], hand_curve[s], pole_rest[s], turn, pos, i, j, u, e, x, single)
                elif n == f"foot_{s}" and f"foot_{s}" in only and legs[s][i]["planted"] and legs[s][j]["planted"]:
                    _bend_leg(body, s, legs[s], foot_curve[s], turn, pos, i, j, u, x, ground, loop, single)
        # The second hand closes on the haft where it now is.
        for s in sides:
            g0, g1 = arms[s][i]["grip"], arms[s][j]["grip"]
            if g0 or g1:
                w = x("arm") if bool(g0) != bool(g1) else 1.0
                w = (1.0 - w) if (g0 and not g1) else w
                _regrip(body, s, g0 or g1, g1 or g0, x("arm"), w, pole_rest[s], turn, pos, arms[s], i, j, local, offset)
        _key(arm, body, keyed, turn, pos, f, last, moved)
        report.append((turn, pos))
    _linear(arm, act)
    return report


def _place_arm(body, s, turn, pos, wrist, pole, hand, pole_rest, limit=MAX_ARM):
    """Both arm bones onto `wrist`, rolled by the elbow's hinge; the forearm takes the hand's roll."""
    ua, fa, ha = f"upperarm_{s}", f"forearm_{s}", f"hand_{s}"
    a = pos[ua]
    mid, end = _limb(a, wrist, body.len[ua], body.len[fa], pole, limit)
    axis = (end - a).normalized()
    bend = pole - axis * pole.dot(axis)
    turn[ua] = _basis(mid - a, bend) @ _basis(body.dir[ua], pole_rest).inverted()
    fd = (end - mid).normalized()
    fr = pole_rest - body.dir[fa] * pole_rest.dot(body.dir[fa])
    turn[fa] = _basis(fd, bend) @ _basis(body.dir[fa], fr).inverted()
    # Pronation: what the hand is rolled by, the forearm is (up to what a forearm can).
    roll = _wrap(_twist(turn[fa].inverted() @ hand, body.dir[fa]))
    roll = max(-1.5, min(1.5, roll))
    turn[fa] = turn[fa] @ Quaternion(body.dir[fa], roll)
    turn[ha] = hand
    pos[fa], pos[ha] = mid, end


def _bend_arm(body, s, rows, reach, at, pole_rest, turn, pos, i, j, u, e, x, single):
    a, b = rows[i], rows[j]
    chest = turn["chest"]
    shoulder = pos[f"upperarm_{s}"]
    xa, xh = x("arm"), x("hand")
    d = _slerp_dir(a["dir"], b["dir"], xa)
    length = b["reach"] if single else reach.at(i, u, "reach")[0]
    pole = a["pole"].lerp(b["pole"], xa)
    if e == "strike" and not single:
        # Folded until late, and the elbow out ahead of the hand along the swing.
        k = math.sin(math.pi * min(1.0, max(0.0, u)))
        full = body.len[f"upperarm_{s}"] + body.len[f"forearm_{s}"]
        length = max(0.45 * full, length * (1.0 - 0.16 * k))
        ahead = b["dir"] - a["dir"]
        ahead = ahead - d * ahead.dot(d)
        if ahead.length > 1e-4:
            pole = pole + ahead.normalized() * (0.9 * k * min(1.0, a["dir"].angle(b["dir"]) / 0.8))
    wrist = shoulder + chest @ (d * length)
    hand = chest @ _through(body, s, a, b, xh)
    if a["fixed"] and b["fixed"] and not single:
        # Holding a place in the world: the less it moves between the keys, the more it's held.
        far = (b["at"] - a["at"]).length
        w = 1.0 - _smooth(min(1.0, max(0.0, (far - 0.05) / 0.25)))
        if w > 0.0:
            wrist = wrist.lerp(Vector(at.at(i, u, "arm")), w)
            ang = a["world_hand"].rotation_difference(b["world_hand"]).angle
            wq = 1.0 - _smooth(min(1.0, max(0.0, (min(ang, 2 * math.pi - ang) - 0.1) / 0.6)))
            world = a["world_hand"].slerp(b["world_hand"], xh)
            if world.dot(hand) < 0:
                world.negate()
            hand = hand.slerp(world, wq * w)
    _place_arm(body, s, turn, pos, wrist, chest @ pole, hand, pole_rest)


def _through(body, s, a, b, x):
    """The hand's turn (chest frame) from key `a` to key `b`, by way of `a`'s `via`."""
    if a["via"] is None:
        return a["hand"].slerp(b["hand"], x)
    tip = body.dir[f"hand_{s}"]
    to = a["chest"].slerp(b["chest"], 0.5).inverted() @ Vector(a["via"]).normalized()
    mid = (a["hand"] @ tip).rotation_difference(to) @ a["hand"]
    # Half of the roll the blow still has to make.
    end = (b["hand"] @ tip).rotation_difference(to) @ b["hand"]
    if mid.dot(end) < 0:
        end.negate()
    mid = mid.slerp(end, 0.5)
    p, q = (a["hand"] @ tip).angle(to), to.angle(b["hand"] @ tip)
    k = p / max(1e-6, p + q)
    if x < k:
        return a["hand"].slerp(_near(mid, a["hand"]), x / k)
    return _near(mid, b["hand"]).slerp(b["hand"], (x - k) / max(1e-6, 1.0 - k))


def _near(q, to):
    return -q if q.dot(to) < 0 else q


def _bend_leg(body, s, rows, at, turn, pos, i, j, u, x, ground, loop, single):
    th, ca, fo = f"thigh_{s}", f"calf_{s}", f"foot_{s}"
    a, b = rows[i], rows[j]
    p = b["at"].copy() if single else Vector(at.at(i, u, "foot"))
    k = x("foot")
    step = (b["at"].xy - a["at"].xy).length
    if not loop and step > 0.03 and a["at"].z < ground + 0.05 and b["at"].z < ground + 0.05:
        p.z += min(0.13, 0.05 + 0.25 * step) * math.sin(math.pi * k)
    toes = a["toes"].lerp(b["toes"], k)
    a0 = pos[th]
    mid, end = _limb(a0, p, body.len[th], body.len[ca], toes, MAX_LEG)
    fwd = Vector((0.0, -1.0, 0.0))
    axis = (end - a0).normalized()
    bend = toes - axis * toes.dot(axis)
    for n, d in ((th, mid - a0), (ca, end - mid)):
        turn[n] = _basis(d, bend) @ _basis(body.dir[n], fwd).inverted()
    turn[fo] = a["foot"].slerp(b["foot"], k)
    pos[ca], pos[fo] = mid, end


def _regrip(body, s, g0, g1, k, w, pole_rest, turn, pos, rows, i, j, local, offset):
    on = g1["on"]
    spot = g0["at"] + (g1["at"] - g0["at"]) * k
    axis = (turn[on] @ body.dir[on]).normalized()
    target = pos[on] + axis * spot
    shoulder = pos[f"upperarm_{s}"]
    across = shoulder - target
    across = across - axis * across.dot(axis)
    across = across.normalized() if across.length > 1e-6 else Vector((0, 0, 1))
    wrist = target + across * g1["reach"]
    pole = turn["chest"] @ rows[i]["pole"].lerp(rows[j]["pole"], k)
    # As `clips._solve_grip` leaves it: the hand along the line from the wrist to the haft.
    want = target - wrist
    had = turn[f"hand_{s}"]
    aim = (had @ body.dir[f"hand_{s}"]).rotation_difference(want.normalized()) @ had
    if w < 1.0:
        wrist = pos[f"hand_{s}"].lerp(wrist, w)
        aim = had.slerp(aim, w)
    _place_arm(body, s, turn, pos, wrist, pole, aim, pole_rest)
    _follow(body, f"hand_{s}", local, offset, turn, pos)


def _follow(body, root, local, offset, turn, pos):
    """Everything below `root`, carried to where it now is."""
    below = {root}
    for n in body.names:
        if body.parent[n] in below:
            below.add(n)
            p = body.parent[n]
            pos[n] = body.joint(n, turn, pos) + turn[p] @ offset.get(n, Vector())
            turn[n] = turn[p] @ local[n]


def _key(arm, body, keyed, turn, pos, f, last, moved):
    for n in keyed:
        p = body.parent[n]
        up = turn[p] if p else Quaternion()
        q = body.rest[n].inverted() @ (up.inverted() @ turn[n]) @ body.rest[n]
        if n in last and last[n].dot(q) < 0:
            q.negate()
        last[n] = q
        pb = arm.pose.bones[n]
        pb.rotation_quaternion = q
        pb.keyframe_insert("rotation_quaternion", frame=f, group=n)
        if n in moved:
            pb.location = body.rest[n].inverted() @ (up.inverted() @ (pos[n] - body.joint(n, turn, pos)))
            pb.keyframe_insert("location", frame=f, group=n)


def _linear(arm, act):
    from bpy_extras import anim_utils
    bag = anim_utils.action_get_channelbag_for_slot(act, arm.animation_data.action_slot)
    for fc in bag.fcurves if bag else []:
        for kp in fc.keyframe_points:
            kp.interpolation = "LINEAR"
