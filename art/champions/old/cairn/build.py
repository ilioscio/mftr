# SPDX-License-Identifier: AGPL-3.0-or-later
"""Cairn (rebuilt for 14): the generator for his model and clips.

    blender -b --python art/champions/old/cairn/build.py -- --out art/champions/old/cairn/cairn.blend

Antlers and a mossy stone mantle (14 §5): a weathered earth-warden, broad and heavy, great
branching antlers rising from his brow, a mantle of mossy stone slabs over his shoulders, bark
plates on his arms and shins, a moss-green cloak on an `extra_cloak` chain, and a gnarled staff
crowned with a glowing emerald, held in both hands. His signature is emerald (14 §4).

Weight (14 §3): a heavy gait; his staff blows are two-handed, with a cock and a held impact; his
big spells drive the staff into the ground and leave it there. Feet planted by IK.
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

from mathutils import Vector  # noqa: E402

from mftr_blender import champion, clips, head, rig  # noqa: E402
from mftr_blender.champion import arm, feet, hand  # noqa: E402
from mftr_blender.clips import at, grip, ik, merge, sym  # noqa: E402
from mftr_blender.library import _clip, gait  # noqa: E402
from mftr_blender.mesh import box_part, path_part  # noqa: E402
from mftr_blender import combat  # noqa: E402
from mftr_blender.champion import spin  # noqa: E402
from mftr_blender.combat import body, hips, plant, via  # noqa: E402

SKIN = (0.62, 0.44, 0.32)
BARK = (0.26, 0.18, 0.12)
BARK_DARK = (0.15, 0.10, 0.07)
GRANITE = (0.30, 0.30, 0.28)
GRANITE_DARK = (0.18, 0.18, 0.17)
MOSS = (0.16, 0.30, 0.10)
MOSS_DARK = (0.09, 0.18, 0.06)
ANTLER = (0.62, 0.56, 0.44)
LEATHER = (0.30, 0.20, 0.12)
HAIR = (0.30, 0.26, 0.22)
EMERALD = (0.30, 1.0, 0.55)
EMERALD_DEEP = (0.06, 0.62, 0.30)
ACCENT = (0.18, 0.52, 0.95)

SHAPE = {"heights": [(0.0, 0.0), (0.54, 0.51), (1.00, 0.96), (2.15, 2.12)], "x": 1.15, "y": 1.1, "scale": 1.03, "shoulder": 0.05, "arm": 1.05, "hand": 1.4}
rig.use_shape(SHAPE)
BONES = {b[0]: b for b in rig.bone_table()}
CLOAK = [rig.shaped(p) for p in [(0, 0.15, 1.52), (0, 0.20, 1.18), (0, 0.24, 0.84), (0, 0.26, 0.48)]]
HAND_LEN = (Vector(BONES["hand_r"][3]) - Vector(BONES["hand_r"][2])).length
GRIP = 0.5 * HAND_LEN
STAFF_TOP = GRIP + 1.0
STAFF_FOOT = GRIP - 0.75


def sp(p):
    return rig.shaped(p)


# --- Mesh -----------------------------------------------------------------------------------

def _center():
    return [
        ("pelvis", sp((0, 0, 0.90)), sp((0, 0, 1.12)), 10, [(0, .16, .13), (.5, .18, .14), (1, .17, .135)], "cloth", LEATHER),
        ("pelvis", sp((0, 0, 1.04)), sp((0, 0, 1.11)), 10, [(0, .19, .15), (1, .185, .145)], "accent", ACCENT),
        # A kilt of hanging bark slats and moss.
        *[box_part("pelvis", sp((x, -0.15 + 0.1 * abs(x) ** 1.5, 0.80)), (0.10, 0.03, 0.34), "cloth", BARK if k % 2 else BARK_DARK, rot=(-8, 0, x * 50), taper=0.85, bevel=0.2)
          for k, x in enumerate((-0.17, -0.06, 0.06, 0.17))],
        *[box_part("pelvis", sp((x, 0.15, 0.80)), (0.12, 0.03, 0.34), "cloth", MOSS_DARK, rot=(8, 0, -x * 40), taper=0.85, bevel=0.2) for x in (-0.12, 0.0, 0.12)],
        ("spine_01", sp((0, 0, 1.10)), sp((0, 0, 1.28)), 10, [(0, .15, .115), (1, .16, .12)], "cloth", LEATHER),
        ("spine_02", sp((0, 0, 1.26)), sp((0, 0, 1.42)), 10, [(0, .165, .125), (1, .185, .135)], "cloth", BARK),
        ("chest", sp((0, 0, 1.40)), sp((0, 0, 1.60)), 10, [(0, .19, .135), (.5, .195, .14), (1, .11, .09)], "cloth", BARK),
        # Bark plates over his chest.
        box_part("chest", sp((0.08, -0.13, 1.44)), (0.12, 0.05, 0.18), "cloth", BARK_DARK, rot=(0, -10, 0), bevel=0.3),
        box_part("chest", sp((-0.08, -0.13, 1.44)), (0.12, 0.05, 0.18), "cloth", BARK_DARK, rot=(0, 10, 0), bevel=0.3),
        box_part("chest", sp((0, -0.15, 1.32)), (0.06, 0.03, 0.06), "emissive", EMERALD, rot=(0, 45, 0)),
        ("neck", sp((0, 0, 1.55)), sp((0, -0.01, 1.66)), 8, [(0, .07, .07), (1, .062, .062)], "skin", SKIN),
        # The stone mantle: slabs over his shoulders and around his neck, mossed on top.
        path_part("chest", [sp((0.0, 0.0, 1.56)), sp((0.0, 0.0, 1.66))], 10, [(.22, .18), (.15, .13)], "cloth", GRANITE),
        box_part("chest", sp((0, 0.10, 1.62)), (0.36, 0.18, 0.10), "cloth", GRANITE_DARK, rot=(-12, 0, 0), bevel=0.35),
        box_part("chest", sp((0, 0.11, 1.685)), (0.30, 0.14, 0.04), "cloth", MOSS, rot=(-12, 0, 0), bevel=0.4),
        # The cloak.
        ("extra_cloak_1", CLOAK[0], CLOAK[1], 8, [(0, .20, .024), (1, .23, .024)], "cloth", MOSS),
        ("extra_cloak_2", CLOAK[1], CLOAK[2], 8, [(0, .23, .024), (1, .25, .024)], "cloth", MOSS),
        ("extra_cloak_3", CLOAK[2], CLOAK[3], 8, [(0, .25, .024), (.75, .24, .022), (1, .18, .02)], "cloth", MOSS_DARK),
    ]


def _antlers():
    # Great branching antlers from his brow: a main beam sweeping up and back with three tines.
    out = []
    for s in (1, -1):
        def q(x, y, z):
            return sp((x * s, y, z))
        beam = [q(0.07, -0.06, 1.82), q(0.16, -0.04, 1.92), q(0.27, 0.02, 2.04), q(0.34, 0.10, 2.18), q(0.36, 0.18, 2.32), q(0.33, 0.24, 2.42)]
        out.append(path_part("head", beam, 6, [(.035, .035), (.032, .032), (.028, .028), (.024, .024), (.018, .018), (0, 0)], "cloth", ANTLER))
        for base, tip in ((q(0.21, -0.02, 1.98), q(0.22, -0.12, 2.12)), (q(0.30, 0.05, 2.10), q(0.42, -0.02, 2.26)), (q(0.35, 0.14, 2.25), q(0.46, 0.14, 2.38))):
            mid = tuple((Vector(base) + Vector(tip)) / 2 + Vector((0, 0, 0.03)))
            out.append(path_part("head", [base, mid, tip], 5, [(.022, .022), (.016, .016), (0, 0)], "cloth", ANTLER))
        # A band of emerald beads at the antler's root.
        out.append(box_part("head", q(0.09, -0.07, 1.83), (0.035, 0.035, 0.035), "emissive", EMERALD, rot=(45, 0, 45)))
    return out


def _face():
    return head.Head(
        base=sp((0, -0.01, 1.63)), height=0.25, scale=1.16, jaw=0.2, chin=1.15, eye=0.85,
        skin=SKIN, hair=HAIR, hair_style="short", eye_color=(0.2, 0.5, 0.25), lips=(0.5, 0.32, 0.28), beard=True)


def _head(bm, layers, groups, mats):
    head.build(bm, layers, groups, mats, _face())


def _paint():
    # War paint, laid on the face's own surface (not floating like a visor): a stripe down each
    # side from the brow past the outer corner of the eye to the cheekbone, and a diamond on the
    # brow. Vertical marks read as paint; a band across the eyes read as sunglasses.
    f = _face()
    k = f.scale
    brow = f.front(0.75, 0)
    out = [box_part("head", tuple(brow + Vector((0, -0.002, 0))), (0.026, 0.008, 0.026), "emissive", EMERALD_DEEP, rot=(0, 45, 0))]
    for s in (1, -1):
        top, low = f.front(0.72, 0.064 * k * s), f.front(0.46, 0.058 * k * s)
        mid = (top + low) / 2 + Vector((0, -0.002, 0))
        out.append(box_part("head", tuple(mid), (0.014, 0.008, (top - low).length), "emissive", EMERALD_DEEP, rot=(0, 0, 0)))
    return out


def _left():
    ua, fa, th, ca = "upperarm_l", "forearm_l", "thigh_l", "calf_l"
    return [
        # A stone pauldron with moss on top.
        path_part("clavicle_l", [("clavicle_l", 0.5, (0, 0, 0.07)), ("clavicle_l", 1.0, (0.04, 0, 0.12)), ("clavicle_l", 1.0, (0.16, 0, 0.08)),
                                 ("clavicle_l", 1.0, (0.22, 0, -0.04)), ("clavicle_l", 1.0, (0.23, 0, -0.12))],
                  6, [(.16, .06), (.20, .09), (.21, .10), (.19, .07), (.15, .03)], "cloth", GRANITE, ref=(0, 1, 0)),
        box_part("clavicle_l", ("clavicle_l", 1.0, (0.08, 0.0, 0.21)), (0.24, 0.26, 0.04), "cloth", MOSS, rot=(0, -20, 0), bevel=0.4),
        (ua, (ua, 0), (ua, 1), 10, [(0, .085, .085), (1, .075, .075)], "skin", SKIN),
        (ua, (ua, .30), (ua, .55), 10, [(0, .09, .09), (1, .088, .088)], "cloth", LEATHER),
        (fa, (fa, 0), (fa, 1), 10, [(0, .07, .07), (1, .062, .062)], "skin", SKIN),
        # Bark bracers.
        (fa, (fa, .35), (fa, .98), 6, [(0, .08, .078), (1, .072, .07)], "cloth", BARK),
        box_part(fa, (fa, 0.6, (0.06, 0.0, 0.0)), (0.04, 0.08, 0.18), "cloth", BARK_DARK, rot=(0, 30, 0), bevel=0.3),
        *champion.hand_parts("l", SKIN, "skin", scale=1.4),
        (th, sp((0.10, 0, 1.02)), (th, 1), 10, [(0, .12, .115), (.5, .105, .10), (1, .08, .08)], "cloth", LEATHER),
        (ca, (ca, 0), (ca, 1), 10, [(0, .08, .08), (.5, .072, .072), (1, .062, .062)], "cloth", LEATHER),
        # Bark greaves and wrapped feet.
        (ca, (ca, .15), (ca, .85), 6, [(0, .09, .088), (1, .078, .076)], "cloth", BARK),
        box_part(ca, (ca, 0.02, (0, -0.06, 0)), (0.11, 0.06, 0.12), "cloth", GRANITE, bevel=0.3),
        box_part("foot_l", ("foot_l", 0.45), (0.12, 0.20, 0.10), "cloth", LEATHER, bevel=0.3),
        box_part("toe_l", ("toe_l", 0.35), (0.11, 0.09, 0.07), "cloth", LEATHER, bevel=0.3),
    ]


def _staff():
    """The gnarled staff, skinned to the right hand and laid along it, crowned by an emerald held
    in twisted roots."""
    h, t = Vector(BONES["hand_r"][2]), Vector(BONES["hand_r"][3])
    axis = (t - h).normalized()
    side = axis.cross(Vector((0, 1, 0))).normalized()
    fwd = side.cross(axis).normalized()

    def p(d, off=Vector()):
        return tuple(h + axis * d + off)

    hb = "hand_r"
    # A wandering shaft.
    shaft = [p(STAFF_FOOT), p(STAFF_FOOT + 0.4, side * 0.02), p(GRIP, fwd * 0.01), p(GRIP + 0.4, -side * 0.025), p(STAFF_TOP - 0.25, fwd * 0.02)]
    c = h + axis * STAFF_TOP
    out = [path_part(hb, shaft, 6, [(.03, .03), (.034, .034), (.036, .036), (.034, .034), (.04, .04)], "cloth", BARK)]
    for k in range(4):
        a = 2 * math.pi * k / 4
        root = side * math.cos(a) + fwd * math.sin(a)
        out.append(path_part(hb, [p(STAFF_TOP - 0.26, root * 0.03), p(STAFF_TOP - 0.08, root * 0.11), p(STAFF_TOP + 0.10, root * 0.08), p(STAFF_TOP + 0.18, root * 0.02)], 5,
                             [(.022, .022), (.02, .02), (.015, .015), (0, 0)], "cloth", BARK_DARK))
    out.append(path_part(hb, [p(STAFF_TOP - 0.11), p(STAFF_TOP), p(STAFF_TOP + 0.13)], 6, [(.0, .0), (.075, .075), (0, 0)], "emissive", EMERALD))
    out.append(box_part(hb, tuple(c), (0.05, 0.05, 0.05), "emissive", EMERALD_DEEP, rot=(45, 45, 0)))
    out.append(box_part(hb, p(GRIP + 0.55, side * 0.04), (0.08, 0.06, 0.06), "cloth", MOSS, bevel=0.35))
    return out


def parts():
    return _center() + champion.mirrored(_left()) + _antlers() + _paint() + _staff() + [_head]


# --- Poses ----------------------------------------------------------------------------------

def cloak(back=0.0, sway=0.0):
    return {"extra_cloak_1": (back * 0.45, sway * 0.5, 0), "extra_cloak_2": (back * 0.3, sway * 0.3, 0),
            "extra_cloak_3": (back * 0.25, sway * 0.25, 0)}


def staff(top, foot=None, left=None, pole=(1.0, -0.3, -0.8), left_pole=(1.0, -0.2, -0.6)):
    tp = Vector(top)
    ft = Vector(foot) if foot else tp - Vector((0, 0, 1))
    axis = (tp - ft).normalized()
    out = {"ik_hand_r": ik(tuple(tp - axis * STAFF_TOP), aim=tuple(axis), pole=pole)}
    if left is not None:
        out["grip_l"] = grip("hand_r", at=GRIP + left, pole=left_pole)
    return out


STAND = feet((0.18, 0.06), (0.18, -0.08))
IDLE = merge(STAND, staff(at(0.42, 0.22, 2.05, "r"), at(0.42, 0.28, 0.0, "r")), arm("l", 0.35, 0.25, -0.9, 0.25, 0.55, -0.6),
             {"spine_01": (6, 0, 0), "head": (-6, 0, 4)}, cloak(1))
# --- Combat style (24): the mountain. Cairn is never in a hurry and never off balance. The foot
# comes down first, the hips settle on it, and only then does the staff arrive, with the ground
# behind it. Wide knees, a straight heavy back, long stillness after.
def held(hand, toward, left=None, pole=(1.0, -0.3, -0.7), left_pole=(1.0, -0.2, -0.6)):
    """The right hand at a point with the staff along `toward` (both out, fwd, up from his or her
    right side); `left` puts the left hand on it too, that far toward the head (negative: the foot)."""
    out = {"ik_hand_r": ik(at(*hand, "r"), aim=tuple(Vector(at(*toward, "r")).normalized()), pole=pole)}
    if left is not None:
        out["grip_l"] = grip("hand_r", at=GRIP + left, pole=left_pole)
    return out


GUARD = merge(plant((0.30, 0.20, 26), (0.30, -0.18, 44)), body(-22, lean=12, hips=0.5, curl=4), held((0.30, 0.22, 0.98), (-0.45, 0.55, 0.62), left=0.38), cloak(4))
DOWN = hips(0.14)


def idle(armature):
    b = merge(IDLE, sym("clavicle", 0, -4, 0), {"chest": (-3, 0, 0), "head": (-9, 0, 4)}, cloak(2, 2))
    return _clip(armature, "idle", 84, [(0, IDLE, {"pelvis": (0, 0, -0.02)}), (42, b, {"pelvis": (0, 0, -0.01)})], loop=True)


def idle_fidget_1(armature):
    # Scratches his beard, slowly, considering.
    s = merge(IDLE, hand("l", at(0.04, 0.16, 1.62, "l"), aim=at(-0.6, 0.4, 0.4, "l")), {"head": (6, 0, 10)})
    keys = [(0, IDLE, None), (12, s, None)]
    for i, f in enumerate(range(16, 36, 4)):
        keys.append((f, merge(s, hand("l", at(0.04 + (0.02 if i % 2 else -0.02), 0.16, 1.60, "l"), aim=at(-0.6, 0.4, 0.4, "l"))), None))
    keys.append((50, IDLE, None))
    return _clip(armature, "idle_fidget_1", 50, keys)


def idle_fidget_2(armature):
    # Taps the staff's foot on the ground twice: each tap lands and holds.
    lift = merge(IDLE, staff(at(0.42, 0.22, 2.20, "r"), at(0.42, 0.28, 0.15, "r")))
    keys = [(0, IDLE, None), (8, lift, None, "whip"), (11, IDLE, {"pelvis": (0, 0, -0.03)}), (18, IDLE, None), (24, lift, None, "whip"),
            (27, IDLE, {"pelvis": (0, 0, -0.03)}), (40, IDLE, None)]
    return _clip(armature, "idle_fidget_2", 40, keys)


def idle_ready(armature):
    # He sinks as he breathes out, and the staff's end drifts with the breath.
    keys = [(0, GUARD, DOWN), (24, merge(GUARD, body(-24, lean=14, hips=0.5, curl=6), held((0.30, 0.22, 0.95), (-0.42, 0.60, 0.56), left=0.38), cloak(6, 2)), hips(0.175)),
            (40, merge(GUARD, sym("clavicle", 0, -4, 0), cloak(4, -1)), hips(0.135))]
    return _clip(armature, "idle_ready", 56, keys, loop=True)


def _run_upper(swing, trail):
    def upper(p):
        c = math.cos(2 * math.pi * p)
        return merge(staff(at(0.38, 0.10 + 0.06 * c, 1.85, "r"), at(0.30, 0.65, 0.65, "r")),
                     arm("l", 0.36, -0.10 - 0.55 * swing * c, -0.80, -0.10, 0.75, 0.02 - 0.50 * swing * c),
                     cloak(trail + 5 * math.sin(4 * math.pi * p), 4 * math.sin(2 * math.pi * p)), {"head": (-10, 0, 0)})
    return upper



def walk(armature):
    # A walk (heavy slows, and the moment a run comes to a stop): the run's body type, slower,
    # the weapon carried as in it, never hanging into the ground (14 §3.6).
    keys = gait(32, 0.90, contact=0.6, lift=0.10, bob=0.02, lean=5, twist=6, width=0.17, crouch=0.02, upper=_run_upper(0.4, 10))
    return _clip(armature, "walk", 32, keys, loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=140.0)

def run(armature):
    keys = gait(20, 0.94, contact=0.44, lift=0.20, bob=0.06, lean=12, twist=9, width=0.17, crouch=0.03, upper=_run_upper(1.0, 28))
    return _clip(armature, "run", 20, keys, loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=330.0)


def run_fast(armature):
    keys = gait(16, 0.96, contact=0.40, lift=0.24, bob=0.065, lean=16, twist=11, width=0.17, crouch=0.04, upper=_run_upper(1.3, 38))
    return _clip(armature, "run_fast", 16, keys, loop=True, markers={"foot_l": 0, "foot_r": 8}, stride_speed=450.0)


def attack_1(armature):
    # The knee comes up with the staff; the foot comes down; the staff comes down on top of it.
    rear = merge(plant((0.26, 0.24, 20, 0.0, 0.34), (0.30, -0.18, 48)), body(-40, lean=-8, side=-9, hips=0.5, curl=-6), held((0.26, 0.10, 1.62), (0.10, -0.55, 0.85), left=-0.34, pole=(1.0, 0.1, -0.1), left_pole=(1.0, 0.1, -0.2)), cloak(2))
    stamp = merge(plant((0.32, 0.52, 22), (0.30, -0.24, 48)), body(-34, lean=6, side=-3, hips=0.5, curl=-4), held((0.26, 0.10, 1.60), (0.10, -0.62, 0.78), left=-0.34, pole=(1.0, 0.1, -0.1), left_pole=(1.0, 0.1, -0.2)), cloak(10))
    hit = merge(plant((0.32, 0.52, 22), (0.29, -0.26, 36, 0.7)), body(18, lean=40, side=3, hips=0.5, curl=10, nod=2), held((0.06, 0.66, 0.76), (0.0, 0.94, -0.36), left=-0.34), cloak(14))
    keys = [(0, GUARD, DOWN), (7, rear, hips(0.04, -0.10, -0.06)), (10, merge(stamp, via("r", 0.0, 0.35, 1.0)), hips(0.22, 0.08, 0.0), "strike"), (14, hit, hips(0.36, 0.20, 0.01), "settle"),
            (22, merge(hit, body(18, lean=38, side=3, hips=0.5, curl=8, nod=-2), cloak(5)), hips(0.35, 0.19, 0.01)), (36, GUARD, DOWN)]
    return _clip(armature, "attack_1", 36, keys, markers={"fire": 14}, jolts=[(10, 0.5), (14, 0.9)])


def attack_2(armature):
    # The gate: the staff swung flat from the right on the turn of his hips, his feet not moving
    # at all; it ends across him like a bar dropped into its brackets.
    load = merge(plant((0.34, 0.22, 20), (0.34, -0.18, 50)), body(-78, lean=12, side=-8, hips=0.5, curl=4, look=-8), held((0.52, -0.12, 1.02), (0.70, -0.70, 0.05), left=-0.34), cloak(3, -6))
    hit = merge(plant((0.36, 0.26, 30), (0.34, -0.20, 26, 0.6)), body(38, lean=22, side=5, hips=0.55, curl=6), held((0.08, 0.60, 1.00), (-0.25, 0.97, -0.05), left=-0.34), cloak(12, 8))
    bar = merge(hit, body(64, lean=20, side=7, hips=0.55, curl=6, look=4), held((-0.20, 0.48, 1.02), (-0.92, 0.38, 0.0), left=-0.34), cloak(9, 12))
    keys = [(0, GUARD, DOWN), (7, load, hips(0.24, -0.06, -0.08)), (10, merge(load, body(-84, lean=13, side=-9, hips=0.5, curl=5, look=-8), via("r", 1.0, 0.4, 0.0)), hips(0.27, -0.06, -0.09), "strike"),
            (14, hit, hips(0.29, 0.08, 0.03), "snap"), (17, bar, hips(0.30, 0.08, 0.08), "settle"), (23, merge(bar, cloak(4, 3)), hips(0.29, 0.08, 0.08)), (36, GUARD, DOWN)]
    return _clip(armature, "attack_2", 36, keys, markers={"fire": 14}, jolts=[(14, 0.5)])


def q(armature):
    # Stone Lash: a lunge like a door being rammed, the staff driven end-on from the back foot.
    load = merge(plant((0.28, 0.24, 14, 0.0, 0.10), (0.32, -0.24, 56)), body(-66, lean=14, side=-8, hips=0.5, curl=6), held((0.44, -0.28, 1.02), (-0.18, 1.0, 0.05), left=0.34), cloak(2, -4))
    ram = merge(plant((0.28, 0.60, 12), (0.30, -0.34, 34, 0.8)), body(26, lean=30, side=4, hips=0.5, curl=4), held((0.12, 0.62, 1.10), (-0.04, 1.0, 0.02), left=-0.28), cloak(18, 4))
    keys = [(0, GUARD, DOWN), (4, load, hips(0.26, -0.14, -0.07), "strike"), (8, ram, hips(0.34, 0.24, 0.0), "settle"), (16, merge(ram, cloak(6)), hips(0.34, 0.23, 0.0)), (28, GUARD, DOWN)]
    return _clip(armature, "q", 28, keys, markers={"fire": 8}, jolts=[(8, 0.7)])


def w(armature):
    # Shelter (upper body, a pulse): the staff raised high and the free palm held out on `fire`
    # 4, a ward of stone and moss raised; held.
    ward = merge(staff(at(0.30, 0.30, 2.45, "r")), arm("l", 0.1, 1, 0.2, 0.0, 1, 0.3), {"head": (-8, 0, 0)}, cloak(2))
    keys = [(0, IDLE, None), (3, merge(ward, arm("l", 0.2, 0.6, 0.2, -0.4, 0.4, 0.6)), None, "snap"), (4, ward, None),
            (12, merge(ward, {"spine_02": (-6, 0, 0)}), None, "settle"), (22, IDLE, None)]
    return _clip(armature, "w", 22, keys, layer="upper", markers={"fire": 4})


def e(armature):
    # Rockfall: a sumo's stamp. The leg goes out and up, the open hand with it; both come down
    # and the hillside does as it's told.
    up = merge(plant((0.52, 0.10, 40, 0.0, 0.46), (0.26, -0.04, 40)), body(-10, lean=2, side=-22, hips=0.5, nod=-6), held((0.40, 0.14, 1.02), (0.25, 0.10, 1.0)), arm("l", 0.70, 0.35, 0.60, 0.35, 0.35, 0.90), cloak(2, -6))
    down = merge(plant((0.46, 0.20, 42), (0.34, -0.14, 46)), body(8, lean=26, side=4, hips=0.5, curl=6), held((0.42, 0.24, 0.84), (0.05, 0.05, 1.0)), arm("l", 0.28, 0.92, -0.30, 0.15, 0.95, -0.35), cloak(16, 4))
    keys = [(0, GUARD, DOWN), (5, up, hips(0.05, 0.0, -0.16), "strike"), (8, down, hips(0.42, 0.04, 0.03), "settle"), (16, merge(down, cloak(6)), hips(0.42, 0.04, 0.03)), (28, GUARD, DOWN)]
    return _clip(armature, "e", 28, keys, markers={"fire": 8}, jolts=[(8, 1.0)])


def r(armature):
    # Monolith: he lifts it as far as he goes, drops his whole weight down the staff into the
    # ground, and then stands up slowly with the stone, dragging it out of the earth.
    high = merge(plant((0.30, 0.18, 24, 0.7), (0.30, -0.16, 40, 0.8)), body(0, lean=-14, hips=0.5, curl=-12, nod=-16), held((0.14, 0.22, 1.86), (0.0, 0.05, 1.0), left=-0.30, pole=(1.0, 0.1, -0.2), left_pole=(1.0, 0.1, -0.2)), cloak(3))
    drive = merge(plant((0.40, 0.18, 40), (0.40, -0.16, 48)), body(0, lean=38, hips=0.45, curl=16, nod=6), held((0.08, 0.50, 0.74), (0.0, 0.02, 1.0), left=0.26), cloak(20))
    drag = merge(drive, body(-14, lean=10, side=-5, hips=0.45, curl=-6, nod=-14), held((0.10, 0.42, 0.96), (0.0, 0.10, 1.0), left=0.26), cloak(6))
    keys = [(0, GUARD, DOWN), (4, merge(high, via("r", 0.0, 0.05, 1.0)), hips(-0.05), "strike"), (8, drive, hips(0.50, 0.04), "settle"), (15, merge(drive, body(0, lean=41, hips=0.45, curl=18, nod=8), cloak(6)), hips(0.52, 0.04)),
            (25, drag, hips(0.22, -0.04)), (29, drag, hips(0.21, -0.04)), (40, GUARD, DOWN)]
    return _clip(armature, "r", 40, keys, markers={"fire": 8}, jolts=[(8, 1.0)])


KNEEL = merge({"ik_foot_l": ik(at(0.18, 0.30, champion.ankle(), "l")), "thigh_r": (8, 0, 0), "calf_r": (110, 0, 0), "foot_r": (40, 0, 0)},
              staff(at(0.28, 0.35, 1.70, "r"), at(0.28, 0.38, 0.0, "r"), left=-0.12), {"spine_01": (10, 0, 0), "head": (20, 0, 0)}, cloak(-4))


def recall(armature):
    keys = [(0, IDLE, None), (15, KNEEL, {"pelvis": (0, 0.04, -0.46)}), (45, merge(KNEEL, {"head": (24, 0, 0)}), {"pelvis": (0, 0.04, -0.45)}),
            (75, KNEEL, {"pelvis": (0, 0.04, -0.46)}), (90, IDLE, None)]
    return _clip(armature, "recall", 90, keys, markers={"loop_in": 15, "loop_out": 75})


def death(armature):
    knees = merge({"thigh_l": (-6, 0, 0), "thigh_r": (0, 0, 0), "calf_l": (110, 0, 0), "calf_r": (110, 0, 0)},
                  staff(at(0.30, 0.40, 1.50, "r"), at(0.30, 0.45, 0.0, "r")), arm("l", 0.3, 0.3, -0.9, 0.2, 0.4, -0.8), {"spine_01": (24, 0, 0), "head": (24, 0, 0)}, cloak(-6))
    down = merge({"thigh_l": (-14, 0, 0), "thigh_r": (-10, 0, 0), "calf_l": (30, 0, 0), "calf_r": (20, 0, 0)}, arm("l", 0.8, 0.5, 0.0, 0.7, 0.6, 0.0),
                 arm("r", 0.6, 0.7, 0.1, 0.5, 0.8, 0.0), {"pelvis": (84, 0, 0), "head": (-20, 0, 12)}, cloak(20))
    keys = [(0, IDLE, None), (8, merge(IDLE, {"spine_01": (-10, 0, 0), "head": (-26, 0, 0)}), {"pelvis": (0, 0.05, 0)}, "settle"),
            (16, knees, {"pelvis": (0, 0, -0.5)}, "snap"), (26, down, {"pelvis": (0, -0.64, -0.84)}, "snap"), (34, down, {"pelvis": (0, -0.65, -0.85)})]
    return _clip(armature, "death", 34, keys)


def respawn(armature):
    keys = [(0, KNEEL, {"pelvis": (0, 0.04, -0.46)}, "settle"), (14, merge(IDLE, {"head": (-10, 0, 0)}), {"pelvis": (0, 0, -0.03)}), (26, IDLE, None)]
    return _clip(armature, "respawn", 26, keys)


def select(armature):
    # Lifts the staff high, the emerald blazing, and brings it down with a thump that stays.
    up = merge(STAND, staff(at(0.30, 0.20, 2.75, "r"), at(0.30, 0.25, 1.0, "r")), arm("l", 0.9, 0.3, 0.3, 0.9, 0.3, 0.4), {"head": (-22, 0, 0)}, cloak(4))
    keys = [(0, IDLE, None), (14, up, {"pelvis": (0, 0, 0.02)}), (28, merge(up, {"head": (-26, 0, 0)}), {"pelvis": (0, 0, 0.02)}, "whip"),
            (32, IDLE, {"pelvis": (0, 0, -0.05)}), (42, IDLE, {"pelvis": (0, 0, -0.04)}), (52, IDLE, None)]
    return _clip(armature, "select", 52, keys)


def emote_taunt(armature):
    # Beckons slowly with two fingers.
    out = merge(IDLE, arm("l", 0.2, 1, 0.0, 0.1, 1, 0.1))
    curl = merge(IDLE, arm("l", 0.2, 1, 0.0, 0.1, 0.4, 0.9))
    keys = [(0, IDLE, None), (10, out, None), (16, curl, None), (22, out, None), (28, curl, None), (40, IDLE, None)]
    return _clip(armature, "emote_taunt", 40, keys)


def emote_joke(armature):
    # Hangs his cloak on his antler tine and looks innocent.
    reach = merge(IDLE, arm("l", 0.4, 0.2, 0.7, 0.2, -0.2, 1), {"head": (-6, 0, 20)}, cloak(-10, 10))
    keys = [(0, IDLE, None), (12, reach, None), (30, merge(reach, {"head": (-14, 0, -10)}), None), (44, IDLE, None)]
    return _clip(armature, "emote_joke", 44, keys)


def emote_laugh(armature):
    keys = [(0, IDLE, None)]
    for i in range(1, 9):
        s = 1.0 if i % 2 else 0.5
        keys.append((4 * i, merge(IDLE, {"spine_01": (-6 * s, 0, 0), "head": (-20 * s, 0, 0)}, sym("clavicle", 0, -5 * s, 0)), {"pelvis": (0, 0, -0.01 * s)}))
    keys.append((44, IDLE, None))
    return _clip(armature, "emote_laugh", 44, keys)


def emote_dance(armature):
    # A slow stomping circle around his planted staff.
    keys = []
    for i, f in enumerate(range(0, 48, 6)):
        a = 2 * math.pi * i / 8
        keys.append((f, merge(feet((0.18, 0.06), (0.18, -0.08), lift_l=0.18 * (i % 2 == 0), lift_r=0.18 * (i % 2 == 1)),
                              staff(at(0.42, 0.22, 2.05, "r"), at(0.42, 0.28, 0.0, "r")), arm("l", 0.8, 0.2 * math.sin(a), 0.2, 0.8, 0.3, 0.3),
                              {"pelvis": (0, 0, 12 * math.sin(a)), "head": (-8, 0, -8 * math.sin(a))}, cloak(3, 5 * math.sin(a))), {"pelvis": (0, 0, -0.04 * (i % 2))}))
    return _clip(armature, "emote_dance", 48, keys, loop=True)


OWN = [idle, idle_fidget_1, idle_fidget_2, idle_ready, walk, run, run_fast, attack_1, attack_2, q, w, e, r,
       recall, death, respawn, select, emote_taunt, emote_joke, emote_laugh, emote_dance]


def _extras(armature):
    rig.add_chain(armature, "cloak", "chest", CLOAK)
    # Stone Lash leaves from the staff's emerald.
    h, t = Vector(BONES["hand_r"][2]), Vector(BONES["hand_r"][3])
    champion.place_socket(armature, "socket_projectile", tuple(h + (t - h).normalized() * STAFF_TOP))


def build(only=None):
    return champion.build("cairn", SHAPE, parts, OWN, 2.1, extras=_extras, only=only, cloth={"cloak": dict(stiffness=0.32, inertia=0.84)})


if __name__ == "__main__":
    champion.main(build)
