# SPDX-License-Identifier: AGPL-3.0-or-later
"""Wren (rebuilt for 14): the generator for his model and clips.

    blender -b --python art/champions/old/wren/build.py -- --out art/champions/old/wren/wren.blend

A feather crest and a short cape of feathers (14 §5): a lethal birdman, small and quick, with a
tall crest of lime-tipped feathers swept back from his head, a capelet of layered feathers on an
`extra_cape` chain, a fan of tail feathers at his belt, a russet tunic and a hand crossbow in his
right hand. His signature is lime (14 §4).

Weight (14 §3): he's light and restless: a springing run, bird-quick head flicks at idle; he
fires the crossbow one-handed and canted, arm straight out, and holds the kick a beat; Ricochet
is braced low and two-handed and its recoil shoves him back; Pounce lands him on all fours and he
stays there a moment before springing up. Feet (and, for Pounce, hands) planted by IK.
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

from mathutils import Matrix, Vector  # noqa: E402

from mftr_blender import champion, clips, head, mesh, rig  # noqa: E402
from mftr_blender.champion import arm, feet, hand  # noqa: E402
from mftr_blender.clips import at, grip, ik, merge, sym  # noqa: E402
from mftr_blender.library import _clip, gait  # noqa: E402
from mftr_blender.mesh import box_part, path_part  # noqa: E402
from mftr_blender import combat  # noqa: E402
from mftr_blender.champion import spin  # noqa: E402
from mftr_blender.combat import body, hips, plant  # noqa: E402

SKIN = (0.80, 0.60, 0.46)
RUSSET = (0.44, 0.17, 0.07)
TAN = (0.54, 0.40, 0.24)
LEATHER = (0.28, 0.17, 0.09)
CREAM = (0.68, 0.62, 0.48)
DARK = (0.14, 0.09, 0.05)
WOOD = (0.32, 0.20, 0.10)
IRON = (0.34, 0.35, 0.38)
HAIR = (0.44, 0.20, 0.10)
LIME = (0.66, 1.0, 0.20)
LIME_CLOTH = (0.30, 0.46, 0.08)
ACCENT = (0.18, 0.52, 0.95)

# Small and springy (14 §2.2): short, a big heroic head, big hands.
SHAPE = {"heights": [(0.0, 0.0), (2.15, 2.15)], "x": 1.0, "y": 1.0, "scale": 0.88, "shoulder": 0.02, "hand": 1.35}
rig.use_shape(SHAPE)
BONES = {b[0]: b for b in rig.bone_table()}
CAPE = [rig.shaped(p) for p in [(0, 0.12, 1.53), (0, 0.18, 1.30), (0, 0.21, 1.08)]]
HAND_LEN = (Vector(BONES["hand_r"][3]) - Vector(BONES["hand_r"][2])).length
GRIP = 0.45 * HAND_LEN


def sp(p):
    return rig.shaped(p)


# --- Mesh -----------------------------------------------------------------------------------

def _feather(bone, base, d, length, width, color, tip=None):
    """A feather: a flat blade from `base` along `d`, its last third in `tip` color."""
    d = Vector(d).normalized()
    b = mesh._resolve(base)
    pts = [tuple(b), tuple(b + d * length * 0.35), tuple(b + d * length * 0.7), tuple(b + d * length)]
    cols = [color, color, tip or color, tip or color]
    return path_part(bone, pts, 4, [(width * 0.5, width * 0.12), (width, width * 0.15), (width * 0.85, width * 0.12), (0, 0)], "cloth", color,
                     ref=(1, 0, 0) if abs(d.x) < 0.9 else (0, 1, 0), colors=cols)


def _center():
    return [
        ("pelvis", sp((0, 0, 0.92)), sp((0, 0, 1.12)), 10, [(0, .13, .10), (.5, .15, .11), (1, .14, .105)], "cloth", TAN),
        ("pelvis", sp((0, 0, 1.04)), sp((0, 0, 1.10)), 10, [(0, .152, .112), (1, .148, .108)], "accent", ACCENT),
        # A russet tunic to mid-thigh, lime-hemmed.
        path_part("pelvis", [sp((0, 0, 1.06)), sp((0, 0.0, 0.88)), sp((0, 0.01, 0.74))], 12, [(.15, .115), (.18, .14), (.20, .16)], "cloth", RUSSET),
        path_part("pelvis", [sp((0, 0.01, 0.76)), sp((0, 0.01, 0.73))], 12, [(.20, .16), (.205, .165)], "cloth", LIME_CLOTH),
        ("spine_01", sp((0, 0, 1.10)), sp((0, 0, 1.28)), 10, [(0, .118, .088), (1, .122, .09)], "cloth", RUSSET),
        ("spine_02", sp((0, 0, 1.26)), sp((0, 0, 1.42)), 10, [(0, .122, .09), (1, .138, .098)], "cloth", RUSSET),
        ("chest", sp((0, 0, 1.40)), sp((0, 0, 1.60)), 10, [(0, .14, .10), (.5, .145, .104), (1, .085, .072)], "cloth", TAN),
        # A leather jerkin with a lime-stitched lace.
        box_part("chest", sp((0, -0.10, 1.40)), (0.18, 0.04, 0.26), "cloth", LEATHER, taper=1.15, bevel=0.3),
        box_part("chest", sp((0, -0.125, 1.40)), (0.02, 0.02, 0.22), "cloth", LIME_CLOTH),
        ("neck", sp((0, 0, 1.55)), sp((0, -0.01, 1.66)), 8, [(0, .045, .045), (1, .042, .042)], "skin", SKIN),
        # Belt pouches, and a quiver of bolts at his right thigh.
        box_part("pelvis", sp((0.15, -0.06, 1.02)), (0.07, 0.06, 0.08), "cloth", LEATHER, rot=(0, 0, 25), bevel=0.3),
        box_part("pelvis", sp((0.04, -0.13, 1.03)), (0.06, 0.05, 0.07), "cloth", LEATHER, bevel=0.3),
        box_part("pelvis", sp((-0.05, -0.13, 1.06)), (0.04, 0.02, 0.04), "metal", IRON, rot=(0, 45, 0), bevel=0.3),
        path_part("pelvis", [sp((-0.17, 0.03, 0.78)), sp((-0.18, 0.06, 1.02))], 8, [(.04, .035), (.045, .04)], "cloth", LEATHER),
        *[path_part("pelvis", [sp((-0.17 + dx, 0.06 + dy, 1.02)), sp((-0.18 + dx, 0.07 + dy, 1.10))], 4, [(.012, .004), (0, 0)], "emissive", LIME)
          for dx, dy in ((0.015, 0.0), (-0.015, 0.01), (0.0, -0.015))],
        # A fan of tail feathers at the back of his belt.
        *[_feather("pelvis", sp((x * 0.3, 0.13, 1.02)), (x, 0.55, -0.6), 0.30 - abs(x) * 0.12, 0.06, RUSSET, LIME) for x in (-0.35, -0.12, 0.12, 0.35)],
        # The capelet: layered feathers over his shoulders and down his back, on the chain.
        *[_feather("chest", sp((x, 0.04, 1.58)), (x * 1.6, 0.25, -0.5), 0.22, 0.07, TAN if k % 2 else RUSSET, LIME) for k, x in enumerate((-0.15, -0.08, 0.0, 0.08, 0.15))],
        *[_feather("extra_cape_1", (CAPE[0][0] + x, CAPE[0][1] + 0.01, CAPE[0][2] - 0.04), (x * 1.5, 0.30, -1), 0.26, 0.075, RUSSET if k % 2 else TAN, LIME)
          for k, x in enumerate((-0.12, -0.04, 0.04, 0.12))],
        *[_feather("extra_cape_2", (CAPE[1][0] + x, CAPE[1][1] + 0.01, CAPE[1][2] - 0.02), (x * 1.5, 0.25, -1), 0.24, 0.07, TAN if k % 2 else RUSSET, LIME)
          for k, x in enumerate((-0.10, -0.03, 0.03, 0.10))],
    ]


def _crest():
    # A tall crest of feathers swept back from his brow, lime at the tips.
    out = []
    for k, (x, ang, L) in enumerate(((0.0, 60, 0.38), (0.04, 52, 0.32), (-0.04, 52, 0.32), (0.075, 40, 0.26), (-0.075, 40, 0.26), (0.0, 72, 0.30),
                                     (0.10, 28, 0.20), (-0.10, 28, 0.20))):
        a = math.radians(ang)
        out.append(_feather("head", sp((x, -0.05, 1.84)), (x * 1.2, math.cos(a) * 0.9, math.sin(a)), L, 0.055, RUSSET if k % 2 else HAIR, LIME))
    return out


def _head(bm, layers, groups, mats):
    head.build(bm, layers, groups, mats, head.Head(
        base=sp((0, -0.008, 1.62)), height=0.25, scale=1.2, jaw=0.5, chin=0.82, eye=1.3,
        skin=SKIN, hair=HAIR, hair_style="short", eye_color=(0.36, 0.5, 0.14), lips=(0.72, 0.40, 0.38)))


def _left():
    ua, fa, th, ca = "upperarm_l", "forearm_l", "thigh_l", "calf_l"
    return [
        (ua, (ua, 0), (ua, 1), 10, [(0, .052, .052), (1, .046, .046)], "cloth", CREAM),
        (fa, (fa, 0), (fa, 1), 10, [(0, .045, .045), (1, .04, .04)], "cloth", CREAM),
        (fa, (fa, .35), (fa, .98), 10, [(0, .054, .054), (1, .048, .048)], "cloth", LEATHER),
        (fa, (fa, .60), (fa, .66), 10, [(0, .057, .057), (1, .056, .056)], "cloth", LIME_CLOTH),
        _feather(fa, (fa, 0.75, (0.04, 0.02, 0.0)), (0.5, 0.6, -0.3), 0.14, 0.04, TAN, LIME),
        _feather(fa, (fa, 0.55, (0.04, 0.03, 0.0)), (0.6, 0.5, -0.4), 0.12, 0.04, RUSSET, LIME),
        *champion.hand_parts("l", LEATHER, "cloth", scale=1.3),
        (th, sp((0.10, 0, 1.02)), (th, 1), 10, [(0, .085, .082), (.5, .072, .072), (1, .056, .056)], "cloth", DARK),
        (ca, (ca, 0), (ca, .4), 10, [(0, .054, .054), (1, .05, .05)], "cloth", DARK),
        # Tall soft boots with feather tufts at the cuffs.
        (ca, (ca, .35), (ca, 1), 10, [(0, .066, .066), (.12, .062, .062), (1, .054, .056)], "cloth", LEATHER),
        (ca, (ca, .32), (ca, .38), 10, [(0, .072, .072), (1, .072, .072)], "cloth", TAN),
        _feather(ca, ("calf_l", 0.33), (0.6, 0.6, 0.5), 0.12, 0.04, RUSSET, LIME),
        box_part("foot_l", ("foot_l", 0.45), (0.08, 0.15, 0.07), "cloth", LEATHER, bevel=0.3),
        box_part(ca, (ca, 0.03, (0, -0.05, 0)), (0.08, 0.04, 0.09), "cloth", TAN, bevel=0.3),
        box_part(th, (th, 0.35, (0.07, -0.02, 0)), (0.06, 0.07, 0.09), "cloth", LEATHER, rot=(0, 0, 10), bevel=0.3),
        box_part("toe_l", ("toe_l", 0.35), (0.075, 0.07, 0.055), "cloth", LEATHER, bevel=0.3),
    ]


def _crossbow():
    """The hand crossbow, skinned to the right hand and laid along it (the fist aims it)."""
    h, t = Vector(BONES["hand_r"][2]), Vector(BONES["hand_r"][3])
    axis = (t - h).normalized()
    side = axis.cross(Vector((0, 1, 0))).normalized()
    up = side.cross(axis).normalized()

    def p(d, off=Vector()):
        return tuple(h + axis * d + off)

    hb = "hand_r"
    prod = h + axis * (GRIP + 0.34) + up * 0.035
    return [
        # The stock, from behind the fist forward, and a lime-tipped bolt on top.
        path_part(hb, [p(GRIP - 0.14, up * 0.02), p(GRIP + 0.02, up * 0.03), p(GRIP + 0.36, up * 0.035)], 6, [(.03, .04), (.028, .036), (.022, .03)], "cloth", WOOD, ref=tuple(side)),
        path_part(hb, [p(GRIP + 0.30, up * 0.035), p(GRIP + 0.38, up * 0.035)], 6, [(.03, .034), (.026, .03)], "metal", IRON, ref=tuple(side)),
        # A brass-and-iron crank on the side.
        path_part(hb, [p(GRIP + 0.10, up * 0.035 + side * 0.03), p(GRIP + 0.10, up * 0.035 + side * 0.08)], 8, [(.02, .02), (.02, .02)], "metal", IRON),
        path_part(hb, [p(GRIP + 0.10, up * 0.035 + side * 0.08), p(GRIP + 0.04, up * 0.08 + side * 0.08)], 5, [(.008, .008), (.008, .008)], "metal", IRON),
        path_part(hb, [p(GRIP + 0.0, up * 0.06), p(GRIP + 0.36, up * 0.06), p(GRIP + 0.40, up * 0.06)], 4, [(.006, .006), (.006, .006), (0, 0)], "emissive", LIME),
        # The prod: limbs swept back from the front, lime at the tips, and the string.
        path_part(hb, [tuple(prod - side * 0.27 - axis * 0.09), tuple(prod - side * 0.13 - axis * 0.01), tuple(prod), tuple(prod + side * 0.13 - axis * 0.01),
                       tuple(prod + side * 0.27 - axis * 0.09)], 6, [(.011, .011), (.018, .018), (.024, .024), (.018, .018), (.011, .011)], "metal", IRON,
                  colors=[LIME, IRON, IRON, IRON, LIME]),
        path_part(hb, [tuple(prod - side * 0.27 - axis * 0.09), tuple(h + axis * (GRIP + 0.08) + up * 0.05), tuple(prod + side * 0.27 - axis * 0.09)], 4,
                  [(.003, .003)] * 3, "cloth", CREAM),
    ]


def parts():
    return _center() + champion.mirrored(_left()) + _crest() + _crossbow() + [_head]


# --- Poses ----------------------------------------------------------------------------------

def cape(back=0.0, sway=0.0):
    return {"extra_cape_1": (back * 0.5, sway * 0.5, 0), "extra_cape_2": (back * 0.35, sway * 0.35, 0)}


def aim_bow(target, pole=(1.0, -0.4, -0.8), support=False):
    """The crossbow aimed along `target` (armature-space direction) from his right shoulder; the
    left hand under its stock when `support`."""
    d = Vector(target).normalized()
    shoulder = Vector(BONES["upperarm_r"][2])
    wrist = shoulder + d * 0.48 + Vector((0.06, 0, -0.04))
    out = {"ik_hand_r": ik(tuple(wrist), aim=tuple(d), pole=pole)}
    if support:
        out["grip_l"] = grip("hand_r", at=GRIP + 0.05, pole=(1.0, -0.2, -0.8))
    return out


def _turn(axis_r, up_r, axis_w, up_w):
    """The rotation taking a rest frame (axis, up) to a wanted one, both armature space."""
    a = Vector(axis_w).normalized()
    u = Vector(up_w)
    u = (u - a * u.dot(a)).normalized()
    rest = Matrix((axis_r, up_r, axis_r.cross(up_r))).transposed()
    want = Matrix((a, u, a.cross(u))).transposed()
    return (want @ rest.transposed()).to_quaternion()


STAND = feet((0.11, 0.06), (0.13, -0.08))
# Weight on one leg, the crossbow propped on his shoulder, a hand on his hip.
IDLE = merge(STAND, {"pelvis": (0, -5, 0), "spine_01": (0, 4, 0)}, arm("r", 0.3, 0.2, -0.8, -0.25, 0.75, 0.6), {"hand_r": clips.aim(-0.1, -0.3, 1, "r")},
             arm("l", 0.5, -0.1, -0.6, -0.4, 0.4, 0.3), {"head": (-4, 0, 0)}, cape(2))
# --- Combat style (24): the magpie. A trick-shooter with hollow bones: he weighs nothing, so the
# crossbow moves him as much as he moves it. He never plants for a shot; he shoots on the way
# somewhere, and every kick is an excuse for a hop, a pirouette or a bow. Between moves he is
# perfectly, suddenly still.
def gun(out, fwd, up, to=(0.0, 1.0, 0.03), cant=(1.0, 0.0, 0.35), elbow=(1.0, -0.2, -0.6)):
    """The crossbow hand at a point, the crossbow aimed along `to` (out, fwd, up from his right),
    its top leaning toward `cant` (armature space; +X is his left)."""
    d = Vector((-to[0], -to[1], to[2])).normalized()

    def turn():
        bones = {b[0]: b for b in rig.bone_table()}
        h, t = Vector(bones["hand_r"][2]), Vector(bones["hand_r"][3])
        axis = (t - h).normalized()
        up_r = axis.cross(Vector((0, 1, 0))).normalized().cross(axis).normalized()
        return _turn(axis, up_r, d, cant)
    return {"ik_hand_r": ik(at(out, fwd, up, "r"), pole=elbow), "hand_r": {"turn": turn}}


def both(pose):
    """The left hand under the stock as well."""
    return merge(pose, {"grip_l": grip("hand_r", at=GRIP + 0.05, pole=(1.0, -0.2, -0.8))})


WING = arm("l", 0.85, -0.45, -0.10, 0.55, -0.70, 0.40)       # flung out behind, a counterweight

TUCKED = arm("l", 0.45, -0.55, -0.70, -0.35, 0.45, 0.45)     # folded at his ribs

UPRIGHT = (0.0, 0.35, 1.0)

READY = merge(plant((0.10, 0.18, 14, 0.4), (0.13, -0.14, 50, 0.6)), body(26, lean=12, side=-3, hips=0.6, tilt=8),
              gun(0.20, 0.26, 1.16, (0.05, 0.55, 0.85), (0.2, 0.9, 0.3)), arm("l", 0.55, -0.35, -0.65, 0.15, 0.55, 0.30), cape(4))
DOWN = hips(0.10, 0.01)


def idle(armature):
    # Bird-quick: still, then a flick of the head, still again.
    keys = [(0, IDLE, None), (14, IDLE, None, "snap"), (16, merge(IDLE, {"head": (-4, 0, 30)}), None), (30, merge(IDLE, {"head": (-4, 0, 30)}), None, "snap"),
            (32, merge(IDLE, {"head": (-12, 0, -18)}), None), (46, merge(IDLE, {"head": (-12, 0, -18)}), None, "snap"), (48, IDLE, None)]
    return _clip(armature, "idle", 64, keys, loop=True)


def idle_fidget_1(armature):
    # Spins the crossbow round his finger and catches it on his shoulder.
    out = merge(IDLE, arm("r", 0.6, 0.6, -0.1, 0.5, 0.8, 0.0))
    keys = [(0, IDLE, None), (8, out, None)]
    for i, f in enumerate((11, 14, 17, 20)):
        keys.append((f, merge(out, {"hand_r": clips.aim(*((0.3, 1, 0) if i % 2 else (0.3, -0.3, -1)), "r")}), None, "snap"))
    keys += [(26, IDLE, None, "snap"), (38, IDLE, None)]
    return _clip(armature, "idle_fidget_1", 38, keys)


def idle_fidget_2(armature):
    # Preens a crest feather back into place, then shakes out his capelet.
    preen = merge(IDLE, arm("l", 0.3, 0.3, 0.6, -0.4, 0.0, 0.9), {"head": (-18, 0, 12)})
    keys = [(0, IDLE, None), (12, preen, None), (22, merge(preen, {"head": (-22, 0, 8)}), None), (28, merge(IDLE, cape(10, 6)), None, "snap"),
            (30, merge(IDLE, cape(10, -6)), None, "snap"), (32, merge(IDLE, cape(6, 4)), None, "snap"), (44, IDLE, None)]
    return _clip(armature, "idle_fidget_2", 44, keys)


def idle_ready(armature):
    # A bird on a wire: two quick springs, dead still, the head snapping over to look again.
    hop = merge(READY, plant((0.10, 0.18, 14, 0.9), (0.13, -0.14, 50, 1.0)), body(24, lean=8, side=0, hips=0.6, tilt=4), cape(10))
    keys = [(0, READY, DOWN, "snap"), (4, hop, hips(0.03, 0.01)), (7, merge(READY, cape(1)), hips(0.125, 0.01), "snap"), (11, hop, hips(0.035, 0.01)),
            (14, merge(READY, body(28, lean=14, side=-3, hips=0.6, tilt=-14, look=6), cape(2)), hips(0.12, 0.01)),
            (30, merge(READY, body(28, lean=14, side=-3, hips=0.6, tilt=-14, look=6), cape(4)), hips(0.115, 0.01), "snap"),
            (33, merge(READY, cape(4)), hips(0.105, 0.01))]
    return _clip(armature, "idle_ready", 44, keys, loop=True)


def _run_upper(swing, trail):
    def upper(p):
        c = math.cos(2 * math.pi * p)
        return merge(arm("r", 0.3, 0.3 + 0.25 * swing * c, -0.75, 0.1, 0.9, -0.2), {"hand_r": clips.aim(0.0, 1, -0.3, "r")},
                     arm("l", 0.3, -0.45 * swing * c, -0.8, 0.2, 0.55 - 0.35 * swing * c, -0.3), cape(trail + 6 * math.sin(4 * math.pi * p)), {"head": (-8, 0, 0)})
    return upper



def walk(armature):
    # A walk (heavy slows, and the moment a run comes to a stop): the run's body type, slower,
    # the weapon carried as in it, never hanging into the ground (14 §3.6).
    keys = gait(32, 0.90, contact=0.6, lift=0.10, bob=0.02, lean=5, twist=6, width=0.11, crouch=0.0, upper=_run_upper(0.4, 10))
    return _clip(armature, "walk", 32, keys, loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=140.0)

def run(armature):
    # Light (14 §3.6): short contact, long airborne strides.
    keys = gait(20, 0.75, contact=0.34, lift=0.26, bob=0.06, lean=12, twist=10, width=0.11, upper=_run_upper(1.0, 30))
    return _clip(armature, "run", 20, keys, loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=330.0)


def run_fast(armature):
    keys = gait(16, 0.82, contact=0.33, lift=0.30, bob=0.065, lean=17, twist=12, width=0.11, upper=_run_upper(1.3, 42))
    return _clip(armature, "run_fast", 16, keys, loop=True, markers={"foot_l": 0, "foot_r": 8}, stride_speed=450.0)


def attack_1(armature):
    # The duel: side on, muzzle up by his cheek, dropped onto the mark from the elbow; the kick
    # folds the arm back up and rocks him onto his back foot.
    cock = merge(plant((0.10, 0.10, 0, 0.9), (0.13, -0.18, 60)), body(48, lean=-4, side=6, hips=0.6, look=0), gun(0.24, 0.12, 1.42, (0.05, -0.25, 1.0), (0.3, 1.0, 0.1), (1.0, 0.2, -0.4)), TUCKED, cape(2))
    aimed = merge(plant((0.12, -0.16, 40), (0.10, 0.34, 0)), body(72, lean=6, side=-3, hips=0.6, look=0, tilt=-8), gun(0.02, 0.62, 1.22), WING, cape(5, 4))
    kick = merge(plant((0.12, -0.18, 40), (0.10, 0.32, 0, 0.0, 0.06)), body(88, lean=-10, side=8, hips=0.6, look=0, tilt=-4), gun(0.12, 0.36, 1.46, (0.10, 0.45, 0.9), (1.0, 0.1, 0.2)), WING, cape(20, 8))
    keys = [(0, READY, DOWN), (3, cock, hips(0.05, -0.04), "strike"), (7, aimed, hips(0.13, 0.06), "snap"), (8, merge(aimed, body(73, lean=5, side=-2, hips=0.6, look=0, tilt=-8)), hips(0.13, 0.055), "snap"),
            (10, kick, hips(0.11, -0.05), "settle"), (14, merge(kick, cape(6, 3)), hips(0.10, -0.05)), (22, READY, DOWN)]
    return _clip(armature, "attack_1", 22, keys, markers={"fire": 8})


def attack_2(armature):
    # The slide: he drops off to one side under the answer and shoots flat from down there.
    load = merge(plant((0.12, 0.12, 0, 0.8), (0.14, -0.10, 40, 0.8)), body(6, lean=4, side=-8, hips=0.6, curl=-6), gun(0.34, 0.02, 1.20, (0.3, 0.3, 0.9), (0.6, 0.6, 0.2), (1.0, -0.6, 0.0)), TUCKED, cape(2))
    aimed = merge(plant((0.16, -0.02, 34, 0.4), (0.52, 0.14, 50)), body(46, lean=22, side=-20, hips=0.55, look=0, tilt=20), gun(0.30, 0.62, 0.92, (0.0, 1, 0.08), (1.0, 0.0, 0.0), (0.6, 0.0, -1.0)), WING, cape(10, -10))
    kick = merge(aimed, body(60, lean=10, side=-12, hips=0.55, look=0, tilt=16), gun(0.40, 0.42, 1.12, (0.25, 0.6, 0.75), (1.0, 0.0, 0.0)), cape(22, -4))
    keys = [(0, READY, DOWN), (3, load, hips(0.02, 0.0, 0.03), "strike"), (7, aimed, hips(0.33, 0.04, -0.22), "snap"), (8, aimed, hips(0.335, 0.04, -0.22), "snap"),
            (10, kick, hips(0.30, -0.02, -0.21), "settle"), (14, merge(kick, cape(6, -2)), hips(0.30, -0.02, -0.20)), (23, READY, DOWN)]
    return _clip(armature, "attack_2", 23, keys, markers={"fire": 8})


def attack_3(armature):
    # The pirouette: once round on the ball of one foot, the shot let go as he comes past.
    up = merge(plant((0.08, 0.06, 0, 1.0), (0.10, -0.06, 20, 1.0)), body(30, lean=2, hips=0.6, curl=-6, look=30), gun(0.14, 0.24, 1.34, (0.0, 0.2, 1.0), (0.3, 0.9, 0.1)), TUCKED, cape(8))
    mid = merge(plant((0.05, 0.04, 0, 1.0), (0.12, 0.10, 0, 0.6, 0.28)), body(30, lean=0, hips=0.6, curl=-8, look=60), gun(0.16, 0.26, 1.34, (0.05, 0.3, 1.0), (0.3, 0.9, 0.1)), TUCKED, cape(34, 10))
    aimed = merge(plant((0.12, -0.14, 40, 0.3), (0.10, 0.34, 0)), body(70, lean=8, side=-4, hips=0.6, look=0), gun(0.02, 0.62, 1.20), WING, cape(30, 14))
    kick = merge(aimed, body(92, lean=-4, side=6, hips=0.6, look=0), gun(0.22, 0.34, 1.44, (0.35, 0.3, 0.9), (1.0, 0.1, 0.2)), cape(22, 14))
    keys = [(0, READY, DOWN), (2, up, hips(0.0), "snap"), (5, spin(mid, 200), hips(-0.05, 0.0), "strike"), (8, spin(aimed, 360), hips(0.13, 0.06), "snap"),
            (10, spin(kick, 360), hips(0.11, -0.02), "settle"), (15, spin(merge(kick, cape(6, 3)), 360), hips(0.11, -0.02)), (24, spin(READY, 360), DOWN)]
    return _clip(armature, "attack_3", 24, keys, markers={"fire": 8})


def attack_4(armature):
    # The kick-off: both hands, leaning right back, one foot off the ground, and the shot sends
    # him the rest of the way.
    load = merge(plant((0.12, 0.16, 8), (0.14, -0.14, 40, 0.6)), body(-20, lean=20, hips=0.6, curl=10), both(gun(0.22, 0.16, 1.00, (0.0, 1, 0.1), UPRIGHT)), cape(0))
    aimed = merge(plant((0.12, 0.40, 4, 0.0, 0.26), (0.14, -0.18, 40)), body(-26, lean=-14, side=-3, hips=0.6, look=0, nod=4), both(gun(0.12, 0.40, 1.20, (0.0, 1, 0.06), UPRIGHT)), cape(4))
    kick = merge(plant((0.12, 0.50, 0, 0.0, 0.52), (0.14, -0.24, 40, 0.9)), body(-34, lean=-30, side=-6, hips=0.6, look=0, nod=6), both(gun(0.16, 0.26, 1.42, (0.0, 0.7, 0.75), UPRIGHT)), cape(26))
    keys = [(0, READY, DOWN), (3, load, hips(0.20, 0.03), "strike"), (7, aimed, hips(0.08, -0.08), "snap"), (8, aimed, hips(0.08, -0.085), "snap"),
            (10, kick, hips(0.05, -0.18), "settle"), (13, merge(kick, cape(10)), hips(0.06, -0.18)), (18, merge(READY, cape(2)), hips(0.17, -0.03)), (24, READY, DOWN)]
    return _clip(armature, "attack_4", 24, keys, markers={"fire": 8})


def q(armature):
    # Ricochet: for once he respects the thing. A wide low brace, the stock hugged in, one eye
    # shut; it throws him backwards off both feet and he lands skidding.
    brace = merge(plant((0.24, 0.32, 10), (0.24, -0.26, 60)), body(-40, lean=20, side=3, hips=0.6, curl=8, look=0, nod=6, tilt=-12),
                  both(gun(0.14, 0.34, 1.00, (0.0, 1, 0.0), UPRIGHT, (1.0, 0.0, -0.4))), cape(2))
    fly = merge(plant((0.18, 0.20, 6, 0.0, 0.16), (0.20, -0.30, 40, 0.6, 0.08)), body(-44, lean=-22, side=-4, hips=0.6, curl=-4, look=0), both(gun(0.16, 0.26, 1.34, (0.0, 0.55, 0.85), UPRIGHT)), cape(34))
    skid = merge(plant((0.26, 0.26, 14), (0.26, -0.40, 50, 0.5)), body(-30, lean=30, side=2, hips=0.6, curl=14, look=0, nod=-6), both(gun(0.24, 0.24, 1.06, (0.2, 0.6, 0.7), UPRIGHT)), cape(24, 6))
    keys = [(0, READY, DOWN), (4, brace, hips(0.27, 0.05)), (8, merge(brace, body(-42, lean=22, side=3, hips=0.6, curl=9, look=0, nod=6, tilt=-14)), hips(0.285, 0.06), "snap"),
            (11, fly, hips(0.0, -0.20)), (15, skid, hips(0.32, -0.12), "settle"), (20, merge(skid, cape(6)), hips(0.31, -0.11)), (30, READY, DOWN)]
    return _clip(armature, "q", 30, keys, markers={"fire": 8}, jolts=[(15, 0.6)])


def w(armature):
    # Shiny (`fire` 3): out of his sleeve and off his thumb before anyone sees it, straight up,
    # and he follows it with his whole head like a bird does.
    palm = merge(plant((0.12, 0.16, 6, 0.3), (0.15, -0.16, 50)), body(20, lean=22, side=5, hips=0.6, curl=10, nod=6), gun(0.24, 0.16, 1.10, (0.1, 0.4, 0.9), (0.3, 0.9, 0.2)), arm("l", 0.35, 0.35, -0.85, -0.10, 0.80, -0.30), cape(4, 4))
    flick = merge(plant((0.12, 0.20, 6, 0.9), (0.14, -0.14, 40, 0.9)), body(-14, lean=-10, side=-3, hips=0.6, curl=-10, nod=-24), gun(0.34, 0.02, 1.10, (0.3, 0.2, 1.0), (0.3, 1.0, 0.0)), arm("l", 0.18, 0.62, 0.75, 0.05, 0.30, 0.95), {"fingers_l": (-35, 0, 0)}, cape(16, -4))
    admire = merge(flick, plant((0.12, 0.18, 6, 0.5), (0.14, -0.14, 44, 0.6)), body(-22, lean=-13, side=-8, hips=0.6, curl=-10, nod=-28, tilt=14), arm("l", 0.70, 0.40, 0.15, 0.40, 0.20, 0.85), cape(5, -2))
    keys = [(0, palm, hips(0.20, 0.02), "strike"), (3, flick, hips(-0.03, 0.02), "settle"), (9, admire, hips(0.02, 0.01)), (15, admire, hips(0.03, 0.01)), (24, READY, DOWN)]
    return _clip(armature, "w", 24, keys, markers={"fire": 3})


FOURS = merge(feet((0.15, 0.10), (0.15, -0.18)), hand("l", at(0.22, 0.48, 0.12, "l"), aim=at(0.1, 0.4, -1, "l")),
              aim_bow((0.2, -1, -0.9)), {"spine_01": (40, 0, 0), "spine_02": (16, 0, 0), "head": (-40, 0, 0)}, cape(10))


def e_start(armature):
    # Skip: a hopscotch off one foot, knee up, the free arm thrown up after it.
    dip = merge(plant((0.12, 0.16, 6), (0.14, -0.12, 40, 0.8)), body(16, lean=26, hips=0.6, curl=14), gun(0.26, 0.10, 0.96, (0.2, 0.8, 0.3), (0.3, 0.9, 0.2)), WING, cape(2))
    off = merge({"thigh_l": (-88, 0, 0), "calf_l": (96, 0, 0), "foot_l": (24, 0, 0), "thigh_r": (24, 0, 0), "calf_r": (16, 0, 0), "foot_r": (46, 0, 0)}, body(-18, lean=6, hips=0.6, curl=-8, nod=-10),
                gun(0.36, 0.00, 1.14, (0.4, 0.3, 0.9), (0.3, 1.0, 0.0)), arm("l", 0.45, 0.55, 0.70, 0.20, 0.45, 0.90), cape(30))
    return _clip(armature, "e_start", 4, [(0, dip, hips(0.26), "snap"), (4, off, hips(-0.14))], markers={"fire": 1})


def e_travel(armature):
    # Hanging at the top of the hop, both knees tucked, the cape a tail; the arms row for balance.
    def air(k):
        return merge({"thigh_l": (-84, 0, 0), "calf_l": (104, 0, 0), "foot_l": (30, 0, 0), "thigh_r": (-34, 0, 0), "calf_r": (92, 0, 0), "foot_r": (36, 0, 0)}, body(8 * k, lean=14, side=5 * k, hips=0.6, curl=8, nod=-8),
                     gun(0.52, 0.02, 1.26 + 0.06 * k, (0.8, 0.4, 0.4), (0.3, 1.0, 0.0)), arm("l", 0.85, -0.10, 0.35 - 0.2 * k, 0.75, 0.10, 0.50 - 0.2 * k), cape(46 + 6 * k, 5 * k))
    return _clip(armature, "e_travel", 8, [(0, air(1.0), hips(-0.24)), (4, air(-1.0), hips(-0.28))], loop=True)


def e_land(armature):
    # On one toe, arms out, perfectly and suddenly still; only then the other foot.
    perch = merge(plant((0.06, 0.06, 8, 0.9), (0.10, -0.10, 30, 0.9, 0.30)), body(14, lean=20, side=4, hips=0.6, curl=10, nod=-4), gun(0.56, 0.08, 1.12, (0.9, 0.4, 0.2), (0.3, 1.0, 0.0)), arm("l", 0.95, 0.0, 0.05, 0.90, 0.15, 0.25), cape(-6))
    keys = [(0, perch, hips(0.20, 0.03), "settle"), (3, merge(perch, body(12, lean=12, side=3, hips=0.6, curl=4, nod=-4), cape(10)), hips(0.06, 0.02)), (8, merge(perch, body(11, lean=12, side=3, hips=0.6, curl=4, nod=-6), cape(4)), hips(0.06, 0.02)), (14, READY, DOWN)]
    return _clip(armature, "e_land", 14, keys)


def r(armature):
    # Magpie's Due (`fire` 12): a full twirl of the crossbow over the back of his hand while he
    # turns once on his heel, everybody watching, and then it's level and it's gone, and he's
    # bowing before it has finished with them.
    wind = merge(plant((0.12, 0.10, 20, 0.4), (0.14, -0.12, 50, 0.8)), body(48, lean=8, side=6, hips=0.6, nod=-6), gun(0.30, 0.10, 1.34, (0.2, 0.1, 1.0), (0.3, 1.0, 0.0)), arm("l", 0.80, -0.30, 0.20, 0.60, -0.40, 0.65), cape(6, 8))
    mid = merge({"thigh_l": (-30, 0, 0), "calf_l": (70, 0, 0), "foot_l": (20, 0, 0)}, plant((0.08, 0.06, 10, 1.0, 0.16), (0.08, -0.02, 20, 1.0)), body(0, lean=2, hips=0.6, nod=-8), gun(0.32, 0.04, 1.70, (0.9, 0.0, 0.5), (0.0, 1.0, 0.3)), arm("l", 0.95, 0.0, 0.20, 0.80, 0.0, 0.60), cape(34, 12))
    level = merge(plant((0.18, 0.46, 8), (0.18, -0.30, 56)), body(-56, lean=16, side=2, hips=0.6, curl=4, nod=4, tilt=-10), gun(0.10, 0.62, 1.34, (0.0, 1.0, 0.0), UPRIGHT, (1.0, 0.0, -0.4)), WING, cape(26, 6))
    kick = merge(level, plant((0.18, 0.40, 8, 0.0, 0.08), (0.19, -0.34, 56, 0.6)), body(-70, lean=-12, side=-3, hips=0.6, nod=0), gun(0.26, 0.24, 1.70, (0.2, 0.4, 1.0), UPRIGHT), cape(34, 4))
    bow_ = merge(plant((0.10, 0.34, 4), (0.20, -0.22, 56)), body(24, lean=54, hips=0.5, curl=20, nod=20), gun(0.52, -0.28, 1.08, (0.5, -0.8, 0.4), (0.3, 0.6, 0.8)), arm("l", 0.55, 0.60, -0.40, -0.70, 0.55, -0.10), cape(-6))
    keys = [(0, READY, DOWN), (3, wind, hips(0.20), "snap"), (5, spin(mid, 120), hips(-0.05), "snap"), (7, spin(mid, 250), hips(-0.05), "snap"), (10, spin(level, 360), hips(0.20, 0.08), "snap"), (12, spin(level, 360), hips(0.21, 0.09), "snap"),
            (14, spin(kick, 360), hips(0.10, -0.12), "settle"), (20, spin(bow_, 360), hips(0.18), "settle"), (30, spin(bow_, 360), hips(0.19)), (40, spin(READY, 360), DOWN)]
    return _clip(armature, "r", 40, keys, markers={"fire": 12}, jolts=[(12, 0.5)])


KNEEL = merge({"ik_foot_l": ik(at(0.14, 0.26, champion.ankle(), "l")), "thigh_r": (8, 0, 0), "calf_r": (110, 0, 0), "foot_r": (40, 0, 0)},
              arm("r", 0.3, 0.4, -0.7, -0.2, 0.8, 0.2), arm("l", 0.3, 0.6, -0.5, -0.3, 0.6, 0.4), {"spine_01": (12, 0, 0), "head": (14, 0, 0)}, cape(-4))


def recall(armature):
    # Crouches and tinkers with his crossbow's string.
    keys = [(0, IDLE, None), (15, KNEEL, {"pelvis": (0, 0.04, -0.42)}), (30, merge(KNEEL, {"head": (18, 0, 8)}), {"pelvis": (0, 0.04, -0.41)}),
            (45, merge(KNEEL, arm("l", 0.3, 0.6, -0.4, -0.3, 0.6, 0.5)), {"pelvis": (0, 0.04, -0.41)}), (60, merge(KNEEL, {"head": (18, 0, -8)}), {"pelvis": (0, 0.04, -0.41)}),
            (75, KNEEL, {"pelvis": (0, 0.04, -0.42)}), (90, IDLE, None)]
    return _clip(armature, "recall", 90, keys, markers={"loop_in": 15, "loop_out": 75})


def death(armature):
    hit = merge(feet((0.11, -0.04), (0.13, -0.22)), arm("l", 0.6, -0.2, 0.0, 0.5, 0.1, 0.2), arm("r", 0.6, -0.2, 0.0, 0.5, 0.1, 0.2), {"spine_01": (-16, 0, 0), "head": (-32, 0, 0)}, cape(-20))
    down = merge({"thigh_l": (-30, 0, 0), "thigh_r": (-14, 0, 0), "calf_l": (70, 0, 0), "calf_r": (40, 0, 0)}, arm("l", 0.9, 0.2, 0.2, 0.8, 0.4, 0.1),
                 arm("r", 0.5, 0.6, 0.4, 0.3, 0.8, 0.3), {"pelvis": (-76, 16, 0), "head": (18, 0, -14)}, cape(-30))
    keys = [(0, IDLE, None), (6, hit, {"pelvis": (0, 0.06, -0.02)}, "settle"), (14, merge(hit, {"spine_01": (10, 0, 0)}), {"pelvis": (0, 0.2, -0.4)}, "snap"),
            (22, down, {"pelvis": (0, 0.42, -0.76)}, "snap"), (32, down, {"pelvis": (0, 0.43, -0.77)})]
    return _clip(armature, "death", 32, keys)


def respawn(armature):
    keys = [(0, FOURS, {"pelvis": (0, -0.04, -0.46)}, "settle"), (8, merge(IDLE, {"head": (-10, 0, 0)}), {"pelvis": (0, 0, 0.04)}), (20, IDLE, None)]
    return _clip(armature, "respawn", 20, keys)


def select(armature):
    # A spin on one heel, the crossbow snapped up to aim at you, and a wink.
    aimed = merge(STAND, aim_bow((0, -1, 0.05), support=True), {"head": (-6, 0, 6)}, cape(6))
    keys = [(0, IDLE, None), (6, merge(IDLE, {"pelvis": (0, 0, 120)}, cape(20, 10)), {"pelvis": (0, 0, 0.03)}),
            (12, merge(IDLE, {"pelvis": (0, 0, 240)}, cape(20, -10)), {"pelvis": (0, 0, 0.03)}), (16, merge(aimed, {"pelvis": (0, 0, 360)}), None, "snap"),
            (34, merge(aimed, {"pelvis": (0, 0, 360), "head": (-6, 0, 14)}), None), (46, merge(IDLE, {"pelvis": (0, 0, 360)}), None)]
    return _clip(armature, "select", 46, keys)


def emote_taunt(armature):
    # Blows a raspberry, thumbs at his ears, fingers wiggling.
    t = merge(IDLE, hand("l", at(0.12, 0.0, 1.80, "l"), aim=at(0.2, 0.2, 1, "l")), {"head": (-6, 0, 0)})
    keys = [(0, IDLE, None), (8, t, None)]
    for i, f in enumerate(range(12, 30, 3)):
        keys.append((f, merge(t, {"fingers_l": (40 if i % 2 else 0, 0, 0)}), None, "snap"))
    keys.append((40, IDLE, None))
    return _clip(armature, "emote_taunt", 40, keys)


def emote_joke(armature):
    # Flaps his capelet like wings and hops.
    flap_up = merge(IDLE, arm("l", 1, 0.0, 0.4, 1, 0.0, 0.3), cape(-20))
    flap_dn = merge(IDLE, arm("l", 1, 0.0, -0.3, 1, 0.0, -0.4), cape(20))
    keys = [(0, IDLE, None)]
    for i, f in enumerate(range(6, 34, 4)):
        keys.append((f, flap_up if i % 2 == 0 else flap_dn, {"pelvis": (0, 0, 0.08 if i % 2 == 0 else 0.0)}, "snap"))
    keys.append((44, IDLE, None))
    return _clip(armature, "emote_joke", 44, keys)


def emote_laugh(armature):
    keys = [(0, IDLE, None)]
    for i in range(1, 9):
        s = 1.0 if i % 2 else 0.4
        keys.append((4 * i, merge(IDLE, arm("l", 0.15, 0.3, -0.9, -0.7, 0.6, 0.2), {"spine_01": (10 * s, 0, 0), "head": (16 * s, 0, 0)}, sym("clavicle", 0, -4 * s, 0)),
                     {"pelvis": (0, 0, -0.02 * s)}))
    keys.append((40, IDLE, None))
    return _clip(armature, "emote_laugh", 40, keys)


def emote_dance(armature):
    # A hopping jig, the crossbow held aloft.
    up = merge(arm("r", 0.3, 0.1, 0.95, 0.2, 0.0, 1), {"hand_r": clips.aim(0, 0, 1, "r")}, arm("l", 0.6, 0.2, 0.0, 0.2, 0.8, 0.3))
    a = merge(up, feet((0.11, 0.06), (0.13, -0.08), lift_r=0.20), {"pelvis": (0, -6, 10)}, cape(6, 8))
    b = merge(up, feet((0.11, 0.06), (0.13, -0.08), lift_l=0.20), {"pelvis": (0, 6, -10)}, cape(6, -8))
    keys = [(0, a, {"pelvis": (0.03, 0, 0.06)}), (6, merge(up, STAND), {"pelvis": (0, 0, -0.04)}, "snap"), (12, b, {"pelvis": (-0.03, 0, 0.06)}),
            (18, merge(up, STAND), {"pelvis": (0, 0, -0.04)}, "snap"), (24, a, {"pelvis": (0.03, 0, 0.06)}), (30, merge(up, STAND), {"pelvis": (0, 0, -0.04)}, "snap"),
            (36, b, {"pelvis": (-0.03, 0, 0.06)}), (42, merge(up, STAND), {"pelvis": (0, 0, -0.04)}, "snap")]
    return _clip(armature, "emote_dance", 48, keys, loop=True)


OWN = [idle, idle_fidget_1, idle_fidget_2, idle_ready, walk, run, run_fast, attack_1, attack_2, attack_3, attack_4, q, w, e_start, e_travel, e_land, r,
       recall, death, respawn, select, emote_taunt, emote_joke, emote_laugh, emote_dance]


def _extras(armature):
    rig.add_chain(armature, "cape", "chest", CAPE)


def build(only=None):
    return champion.build("wren", SHAPE, parts, OWN, 1.7, extras=_extras, only=only, shared=champion.SHARED + ["attack_melee_alt"], cloth={"cape": dict(stiffness=0.36, inertia=0.82)})


if __name__ == "__main__":
    champion.main(build)
