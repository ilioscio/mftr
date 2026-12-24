# SPDX-License-Identifier: AGPL-3.0-or-later
"""Quill (rebuilt for 14): the generator for her model and clips.

    blender -b --python art/champions/old/quill/build.py -- --out art/champions/old/quill/quill.blend

A tall pointed hat and a long coat (14 §5): a gangly stargazer-scholar under a wide-brimmed,
pointed astronomer's hat with brass goggles on its band, a long navy coat flecked with stars at
the hem whose tails trail on an `extra_coat` chain, and a tall staff topped by an orrery, brass
rings and little planets around a glowing star. Her signature is starlight indigo (14 §4).

Weight (14 §3): the staff is held by IK; her big casts take it in both hands. Starfall Lance is a
long, planted charge, the staff trembling as it builds, then one frame of release and a recoil
that holds through the hard lock. Feet planted by IK.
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

SKIN = (0.80, 0.60, 0.48)
NAVY = (0.08, 0.10, 0.22)
NAVY_DARK = (0.04, 0.05, 0.12)
INDIGO_CLOTH = (0.18, 0.16, 0.42)
PARCHMENT = (0.66, 0.60, 0.46)
LEATHER = (0.28, 0.18, 0.10)
BRASS = (0.68, 0.50, 0.22)
WOOD = (0.26, 0.17, 0.10)
HAIR = (0.12, 0.09, 0.08)
STAR = (0.62, 0.66, 1.0)
STAR_WHITE = (0.92, 0.94, 1.0)
ACCENT = (0.18, 0.52, 0.95)

# Gangly (14 §2.2): long legs and arms, narrow, big hands.
SHAPE = {"heights": [(0.0, 0.0), (0.54, 0.57), (1.00, 1.04), (2.15, 2.17)], "x": 0.97, "y": 0.96, "scale": 0.98, "shoulder": 0.02, "arm": 1.08, "hand": 1.3}
rig.use_shape(SHAPE)
BONES = {b[0]: b for b in rig.bone_table()}
COAT = [rig.shaped(p) for p in [(0, 0.12, 1.04), (0, 0.16, 0.78), (0, 0.19, 0.50), (0, 0.21, 0.24)]]
HAND_LEN = (Vector(BONES["hand_r"][3]) - Vector(BONES["hand_r"][2])).length
GRIP = 0.5 * HAND_LEN
STAFF_TOP = GRIP + 1.05     # the orrery's star, along hand_r from the wrist
STAFF_FOOT = GRIP - 0.70


def sp(p):
    return rig.shaped(p)


# --- Mesh -----------------------------------------------------------------------------------

def _center():
    stars = [((0.20, -0.14, 0.42), 0.022), ((-0.16, -0.17, 0.50), 0.018), ((0.05, -0.20, 0.36), 0.02), ((-0.22, 0.02, 0.40), 0.02),
             ((0.21, 0.10, 0.46), 0.018), ((-0.05, 0.20, 0.38), 0.022), ((0.12, 0.19, 0.52), 0.016)]
    return [
        ("pelvis", sp((0, 0, 0.92)), sp((0, 0, 1.12)), 10, [(0, .13, .10), (.5, .15, .11), (1, .14, .105)], "cloth", NAVY_DARK),
        ("pelvis", sp((0, 0, 1.04)), sp((0, 0, 1.10)), 10, [(0, .152, .112), (1, .148, .108)], "accent", ACCENT),
        box_part("pelvis", sp((0, -0.115, 1.07)), (0.06, 0.025, 0.05), "metal", BRASS, bevel=0.3),
        # The coat: a long skirt to the shins, flaring, its hem flecked with stars.
        path_part("pelvis", [sp((0, 0.0, 1.06)), sp((0, 0.01, 0.80)), sp((0, 0.02, 0.50)), sp((0, 0.02, 0.36))], 12,
                  [(.16, .125), (.21, .17), (.26, .22), (.28, .24)], "cloth", NAVY),
        path_part("pelvis", [sp((0, 0.02, 0.385)), sp((0, 0.02, 0.35))], 12, [(.275, .235), (.285, .245)], "metal", BRASS),
        *[box_part("pelvis", sp(p), (r, r, r), "emissive", STAR, rot=(0, 45, 45)) for p, r in stars],
        ("spine_01", sp((0, 0, 1.10)), sp((0, 0, 1.28)), 10, [(0, .118, .088), (1, .124, .092)], "cloth", NAVY),
        ("spine_02", sp((0, 0, 1.26)), sp((0, 0, 1.42)), 10, [(0, .126, .092), (1, .146, .102)], "cloth", NAVY),
        ("chest", sp((0, 0, 1.40)), sp((0, 0, 1.60)), 10, [(0, .148, .104), (.5, .154, .108), (1, .088, .074)], "cloth", NAVY),
        # The parchment shirt at the open collar, indigo lapels, two rows of brass buttons.
        box_part("chest", sp((0, -0.10, 1.50)), (0.08, 0.03, 0.16), "cloth", PARCHMENT),
        box_part("chest", sp((0.07, -0.105, 1.45)), (0.05, 0.025, 0.26), "cloth", INDIGO_CLOTH, rot=(0, -14, 0)),
        box_part("chest", sp((-0.07, -0.105, 1.45)), (0.05, 0.025, 0.26), "cloth", INDIGO_CLOTH, rot=(0, 14, 0)),
        *[box_part("spine_02", sp((x, -0.12, z)), (0.022, 0.015, 0.022), "metal", BRASS) for x in (0.05, -0.05) for z in (1.28, 1.36)],
        ("neck", sp((0, 0, 1.55)), sp((0, -0.01, 1.66)), 8, [(0, .048, .048), (1, .044, .044)], "skin", SKIN),
        # A scroll case and a brass spyglass at her hips.
        path_part("pelvis", [sp((0.17, 0.04, 0.82)), sp((0.19, 0.08, 1.12))], 8, [(.035, .035), (.035, .035)], "cloth", LEATHER),
        path_part("pelvis", [sp((-0.17, -0.06, 0.92)), sp((-0.18, -0.02, 1.10))], 8, [(.022, .022), (.03, .03)], "metal", BRASS),
        # Coat tails on the chain.
        ("extra_coat_1", COAT[0], COAT[1], 6, [(0, .15, .024), (1, .17, .024)], "cloth", NAVY),
        ("extra_coat_2", COAT[1], COAT[2], 6, [(0, .17, .024), (1, .18, .024)], "cloth", NAVY),
        ("extra_coat_3", COAT[2], COAT[3], 6, [(0, .18, .024), (.8, .17, .022), (1, .12, .018)], "cloth", INDIGO_CLOTH),
        # Shoulder capes, brass-edged.
        path_part("clavicle_l", [("clavicle_l", 0.5, (0, 0, 0.05)), ("clavicle_l", 1.0, (0.03, 0, 0.08)), ("clavicle_l", 1.0, (0.12, 0, 0.02)),
                                 ("clavicle_l", 1.0, (0.15, 0, -0.07))], 8, [(.12, .04), (.14, .055), (.14, .055), (.12, .03)], "cloth", INDIGO_CLOTH, ref=(0, 1, 0)),
        path_part("clavicle_r", [("clavicle_r", 0.5, (0, 0, 0.05)), ("clavicle_r", 1.0, (-0.03, 0, 0.08)), ("clavicle_r", 1.0, (-0.12, 0, 0.02)),
                                 ("clavicle_r", 1.0, (-0.15, 0, -0.07))], 8, [(.12, .04), (.14, .055), (.14, .055), (.12, .03)], "cloth", INDIGO_CLOTH, ref=(0, 1, 0)),
    ]


def _hat():
    """The astronomer's hat: a wide brim, a tall cone bending back to a point, a brass band with
    goggles, a star at the tip."""
    hb = "head"
    tip = sp((0, 0.22, 2.36))
    return [
        path_part(hb, [sp((0, -0.01, 1.81)), sp((0, -0.008, 1.825))], 16, [(.27, .27), (.26, .26)], "cloth", NAVY_DARK),
        path_part(hb, [sp((0, -0.01, 1.80)), sp((0, -0.01, 1.82))], 16, [(.28, .28), (.275, .275)], "metal", BRASS),
        path_part(hb, [sp((0, -0.005, 1.82)), sp((0, 0.0, 1.92)), sp((0, 0.03, 2.04)), sp((0, 0.09, 2.18)), sp((0, 0.16, 2.29)), tip], 14,
                  [(.125, .13), (.115, .12), (.095, .10), (.068, .072), (.04, .042), (0, 0)], "cloth", NAVY),
        path_part(hb, [sp((0, -0.005, 1.835)), sp((0, -0.004, 1.87))], 14, [(.126, .131), (.122, .127)], "cloth", INDIGO_CLOTH),
        box_part(hb, tip, (0.06, 0.06, 0.06), "emissive", STAR_WHITE, rot=(45, 45, 0)),
        # Brass goggles on the band, lenses glowing.
        path_part(hb, [sp((0.045, -0.12, 1.86)), sp((0.045, -0.145, 1.86))], 8, [(.03, .03), (.03, .03)], "metal", BRASS, ref=(1, 0, 0)),
        path_part(hb, [sp((-0.045, -0.12, 1.86)), sp((-0.045, -0.145, 1.86))], 8, [(.03, .03), (.03, .03)], "metal", BRASS, ref=(1, 0, 0)),
        box_part(hb, sp((0.045, -0.148, 1.86)), (0.035, 0.008, 0.035), "emissive", STAR, rot=(0, 0, 45)),
        box_part(hb, sp((-0.045, -0.148, 1.86)), (0.035, 0.008, 0.035), "emissive", STAR, rot=(0, 0, 45)),
    ]


def _head(bm, layers, groups, mats):
    head.build(bm, layers, groups, mats, head.Head(
        base=sp((0, -0.008, 1.62)), height=0.25, scale=1.06, jaw=0.46, chin=0.86, eye=1.2,
        skin=SKIN, hair=HAIR, hair_style="short", eye_color=(0.36, 0.38, 0.8), lips=(0.66, 0.38, 0.38)))


def _left():
    ua, fa, th, ca = "upperarm_l", "forearm_l", "thigh_l", "calf_l"
    return [
        (ua, (ua, 0), (ua, 1), 10, [(0, .056, .056), (1, .048, .048)], "cloth", NAVY),
        (fa, (fa, 0), (fa, 1), 10, [(0, .05, .05), (.6, .056, .056), (1, .066, .062)], "cloth", NAVY),
        (fa, (fa, .82), (fa, .97), 10, [(0, .068, .065), (1, .07, .066)], "cloth", INDIGO_CLOTH),
        (fa, (fa, .95), (fa, 1.0), 10, [(0, .071, .067), (1, .071, .067)], "metal", BRASS),
        *champion.hand_parts("l", SKIN, "skin", scale=1.25),
        (th, sp((0.10, 0, 1.02)), (th, 1), 10, [(0, .085, .082), (.5, .07, .07), (1, .056, .056)], "cloth", NAVY_DARK),
        (ca, (ca, 0), (ca, .4), 10, [(0, .056, .056), (1, .05, .05)], "cloth", NAVY_DARK),
        # Tall boots with brass buckles.
        (ca, (ca, .3), (ca, 1), 10, [(0, .07, .07), (.12, .066, .066), (1, .056, .058)], "cloth", LEATHER),
        (ca, (ca, .27), (ca, .33), 10, [(0, .078, .078), (1, .078, .078)], "cloth", LEATHER),
        box_part(ca, (ca, 0.55, (0.0, -0.065, 0)), (0.045, 0.02, 0.035), "metal", BRASS),
        box_part(ca, (ca, 0.75, (0.0, -0.062, 0)), (0.045, 0.02, 0.035), "metal", BRASS),
        box_part("foot_l", ("foot_l", 0.45), (0.09, 0.16, 0.08), "cloth", LEATHER, bevel=0.25),
        box_part("toe_l", ("toe_l", 0.35), (0.085, 0.08, 0.06), "cloth", LEATHER, bevel=0.25),
    ]


def _staff():
    """The orrery staff, skinned to the right hand and laid along it."""
    h, t = Vector(BONES["hand_r"][2]), Vector(BONES["hand_r"][3])
    axis = (t - h).normalized()
    side = axis.cross(Vector((0, 1, 0))).normalized()
    fwd = side.cross(axis).normalized()

    def p(d, off=Vector()):
        return tuple(h + axis * d + off)

    hb = "hand_r"
    c = h + axis * STAFF_TOP
    out = [
        path_part(hb, [p(STAFF_FOOT), p(STAFF_TOP - 0.20)], 6, [(.024, .024), (.028, .028)], "cloth", WOOD),
        path_part(hb, [p(STAFF_FOOT - 0.04), p(STAFF_FOOT + 0.03)], 6, [(0, 0), (.032, .032)], "metal", BRASS),
        path_part(hb, [p(GRIP - 0.07), p(GRIP + 0.10)], 6, [(.03, .03), (.03, .03)], "cloth", LEATHER),
        path_part(hb, [p(STAFF_TOP - 0.22), p(STAFF_TOP - 0.16)], 8, [(.04, .04), (.05, .05)], "metal", BRASS),
        # The star.
        path_part(hb, [p(STAFF_TOP - 0.07), p(STAFF_TOP), p(STAFF_TOP + 0.07)], 8, [(.05, .05), (.075, .075), (.05, .05)], "emissive", STAR_WHITE),
    ]
    # Three crossing brass rings around it, and two little planets on them.
    for k, (u, v) in enumerate(((side, fwd), (axis, side), ((fwd + axis).normalized(), (side - axis * 0.3).normalized()))):
        r = 0.17 - 0.015 * k
        pts = [tuple(c + u * math.cos(a) * r + v * math.sin(a) * r) for a in [2 * math.pi * i / 14 for i in range(15)]]
        out.append(path_part(hb, pts, 4, [(.011, .011)] * 15, "metal", BRASS))
    out.append(box_part(hb, tuple(c + side * 0.17), (0.05, 0.05, 0.05), "emissive", STAR, rot=(45, 45, 0)))
    out.append(box_part(hb, tuple(c + axis * 0.155), (0.04, 0.04, 0.04), "cloth", INDIGO_CLOTH, rot=(45, 0, 45)))
    return out


def parts():
    return _center() + champion.mirrored(_left()) + _hat() + _staff() + [_head]


# --- Poses ----------------------------------------------------------------------------------

def coat(back=0.0, sway=0.0):
    return {"extra_coat_1": (back * 0.45, sway * 0.5, 0), "extra_coat_2": (back * 0.3, sway * 0.3, 0),
            "extra_coat_3": (back * 0.25, sway * 0.25, 0)}


def staff(top, foot=None, left=None, pole=(1.0, -0.3, -0.8)):
    """The staff's star at `top`, its foot toward `foot` (default: straight below), the right
    hand on it; `left` puts the left hand on it too, that far from the right hand toward the star
    (negative: toward the foot)."""
    tp = Vector(top)
    ft = Vector(foot) if foot else tp - Vector((0, 0, 1))
    axis = (tp - ft).normalized()
    out = {"ik_hand_r": ik(tuple(tp - axis * STAFF_TOP), aim=tuple(axis), pole=pole)}
    if left is not None:
        out["grip_l"] = grip("hand_r", at=GRIP + left, pole=(1.0, -0.2, -0.6))
    return out


STAND = feet((0.12, 0.05), (0.13, -0.06))
IDLE = merge(STAND, staff(at(0.40, 0.18, 2.12, "r")), arm("l", 0.3, 0.2, -0.9, 0.2, 0.5, -0.6), {"head": (-4, 0, 6)}, coat(1))
# --- Combat style (24): the gunner. To Quill the orrery staff is a field piece and she's its
# whole crew: she lays it (hips square, back foot dug in), checks the elevation, fires, is shoved
# back by it, and looks up to see where it fell. Long limbs, quick exact hands, no wasted flourish.
def held(hand, toward, left=None, pole=(1.0, -0.3, -0.7), left_pole=(1.0, -0.2, -0.6)):
    """The right hand at a point with the staff along `toward` (both out, fwd, up from his or her
    right side); `left` puts the left hand on it too, that far toward the head (negative: the foot)."""
    out = {"ik_hand_r": ik(at(*hand, "r"), aim=tuple(Vector(at(*toward, "r")).normalized()), pole=pole)}
    if left is not None:
        out["grip_l"] = grip("hand_r", at=GRIP + left, pole=left_pole)
    return out


READY = merge(plant((0.16, 0.22, 10), (0.18, -0.20, 48)), body(-34, lean=12, hips=0.55, curl=4), held((0.30, 0.04, 1.02), (-0.10, 0.90, 0.52), left=0.40), coat(3))
DOWN = hips(0.10)


def idle(armature):
    b = merge(IDLE, sym("clavicle", 0, -3, 0), {"head": (-12, 0, 10)}, staff(at(0.40, 0.18, 2.14, "r")))
    return _clip(armature, "idle", 80, [(0, IDLE, {"pelvis": (0, 0, -0.01)}), (40, b, {"pelvis": (0, 0, 0.0)})], loop=True)


def idle_fidget_1(armature):
    # Pulls the goggles down, peers at the sky, pushes them back up.
    peer = merge(IDLE, arm("l", 0.2, 0.6, 0.4, -0.6, 0.2, 0.8), {"head": (-34, 0, 4)})
    keys = [(0, IDLE, None), (10, merge(IDLE, arm("l", 0.2, 0.6, 0.4, -0.6, 0.2, 0.85), {"head": (-6, 0, 0)}), None),
            (16, peer, None, "snap"), (34, merge(peer, {"head": (-36, 0, -14)}), None), (42, merge(IDLE, arm("l", 0.2, 0.6, 0.4, -0.6, 0.2, 0.9)), None, "snap"),
            (54, IDLE, None)]
    return _clip(armature, "idle_fidget_1", 54, keys)


def idle_fidget_2(armature):
    # Spins the orrery with a flick of her finger and watches it turn.
    spin_ = merge(IDLE, hand("l", at(0.30, 0.32, 2.05, "r"), aim=at(0.4, 0.4, 0.6, "r")), {"head": (-24, 0, -10)})
    keys = [(0, IDLE, None), (12, spin_, None), (16, merge(spin_, hand("l", at(0.24, 0.30, 2.08, "r"), aim=at(0.4, 0.4, 0.6, "r"))), None, "snap"),
            (34, merge(IDLE, {"head": (-26, 0, -12)}), None), (50, IDLE, None)]
    return _clip(armature, "idle_fidget_2", 50, keys)


def idle_ready(armature):
    # Laying the gun: a touch left, a touch up, a glance over the top of it.
    keys = [(0, READY, DOWN), (14, merge(READY, body(-40, lean=13, hips=0.55, curl=5, tilt=6), held((0.31, 0.03, 1.01), (0.02, 0.92, 0.46), left=0.40), coat(4, 2)), hips(0.12, 0.0, -0.01)),
            (22, merge(READY, body(-40, lean=13, hips=0.55, curl=5, tilt=6), held((0.31, 0.03, 1.01), (0.02, 0.88, 0.56), left=0.40), coat(3, 1)), hips(0.12, 0.0, -0.01)),
            (36, merge(READY, body(-32, lean=8, hips=0.55, curl=0, nod=-6, tilt=-4), coat(4, -2)), hips(0.09, 0.01, 0.01))]
    return _clip(armature, "idle_ready", 48, keys, loop=True)


def _run_upper(swing, trail):
    def upper(p):
        c = math.cos(2 * math.pi * p)
        return merge(staff(at(0.36, 0.05 + 0.08 * c, 1.95, "r"), at(0.30, 0.55, 0.75, "r")),
                     arm("l", 0.28, -0.10 - 0.62 * swing * c, -0.80, -0.10, 0.75, 0.02 - 0.50 * swing * c),
                     coat(trail + 5 * math.sin(4 * math.pi * p), 4 * math.sin(2 * math.pi * p)), {"head": (-8, 0, 0)})
    return upper



def walk(armature):
    # A walk (heavy slows, and the moment a run comes to a stop): the run's body type, slower,
    # the weapon carried as in it, never hanging into the ground (14 §3.6).
    keys = gait(32, 0.90, contact=0.6, lift=0.10, bob=0.02, lean=4, twist=6, width=0.12, crouch=0.0, upper=_run_upper(0.4, 10))
    return _clip(armature, "walk", 32, keys, loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=140.0)

def run(armature):
    keys = gait(20, 0.95, contact=0.43, lift=0.24, bob=0.05, lean=10, twist=8, width=0.12, upper=_run_upper(1.0, 30))
    return _clip(armature, "run", 20, keys, loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=330.0)


def run_fast(armature):
    keys = gait(16, 0.96, contact=0.40, lift=0.28, bob=0.055, lean=15, twist=10, width=0.12, upper=_run_upper(1.3, 40))
    return _clip(armature, "run_fast", 16, keys, loop=True, markers={"foot_l": 0, "foot_r": 8}, stride_speed=450.0)


def _point(armature, name, lean_side=1):
    # The orrery thrust at the target: drawn back and up, cocked, a one-frame thrust on `fire`
    # (sim: 11), held out.
    st = feet((0.15, 0.22), (0.16, -0.18))
    back = merge(st, staff(at(0.30, -0.35, 2.15, "r"), at(0.35, 0.30, 1.0, "r")), arm("l", 0.6, 0.3, -0.3, 0.4, 0.5, 0.0),
                 {"spine_01": (-4, 0, -16 * lean_side), "head": (-8, 0, 14 * lean_side)}, coat(3))
    cock = merge(back, staff(at(0.28, -0.48, 2.05, "r"), at(0.36, 0.35, 1.05, "r")), {"spine_01": (-6, 0, -20 * lean_side)})
    thrust = merge(feet((0.15, 0.32), (0.16, -0.18)), staff(at(0.10, 1.30, 1.70, "r"), at(0.28, 0.0, 1.15, "r"), pole=(1.0, -0.4, -0.6)),
                   arm("l", 0.6, -0.3, -0.4, 0.4, -0.1, -0.3), {"spine_01": (12, 0, 10 * lean_side), "head": (-10, 0, -6 * lean_side)}, coat(8))
    keys = [(0, READY, DOWN), (7, back, DOWN), (10, cock, DOWN, "snap"), (11, thrust, {"pelvis": (0, -0.04, -0.07)}),
            (16, merge(thrust, {"spine_01": (14, 0, 12 * lean_side)}), {"pelvis": (0, -0.04, -0.08)}, "settle"), (26, READY, DOWN)]
    return _clip(armature, name, 26, keys, markers={"fire": 11})


def attack_1(armature):
    # From the hip: the left hand racks down the staff and back, the hips drop square behind it,
    # and the shot shoves her onto her back heel.
    rack = merge(plant((0.17, 0.26, 10), (0.20, -0.24, 48)), body(-52, lean=8, side=-4, hips=0.55, curl=6, nod=4), held((0.34, -0.12, 1.06), (-0.06, 0.70, 0.72), left=0.24), coat(2, -3))
    lay = merge(plant((0.18, 0.44, 8), (0.20, -0.30, 52)), body(-26, lean=20, hips=0.55, curl=6), held((0.26, 0.20, 1.04), (-0.12, 1.0, 0.10), left=0.46), coat(8))
    kick = merge(plant((0.18, 0.40, 8, 0.0, 0.03), (0.21, -0.36, 52)), body(-46, lean=0, side=-4, hips=0.55), held((0.34, -0.06, 1.12), (-0.05, 0.86, 0.50), left=0.40), coat(-10, -4))
    look = merge(plant((0.18, 0.36, 8), (0.21, -0.36, 52)), body(-40, lean=8, side=-2, hips=0.55, nod=-6), held((0.33, -0.02, 1.08), (-0.05, 0.86, 0.50), left=0.40), coat(4))
    keys = [(0, READY, DOWN), (5, rack, hips(0.13, -0.08, -0.03), "strike"), (9, lay, hips(0.20, 0.12, 0.0), "snap"), (11, merge(lay, coat(4)), hips(0.205, 0.12), "snap"),
            (13, kick, hips(0.17, -0.12, -0.03), "settle"), (19, look, hips(0.15, -0.10, -0.03)), (28, READY, DOWN)]
    return _clip(armature, "attack_1", 28, keys, markers={"fire": 11}, jolts=[(12, 0.5)])


def attack_2(armature):
    # From the shoulder: up onto it like a rocket tube, one eye shut, knees soft.
    swing = merge(plant((0.17, 0.24, 10), (0.20, -0.20, 48)), body(-20, lean=4, side=-6, hips=0.55, curl=-4), held((0.40, 0.10, 1.26), (0.10, 0.10, 1.0), left=0.28, pole=(1.0, -0.2, -0.3)), coat(5))
    lay = merge(plant((0.20, 0.34, 8), (0.22, -0.26, 52)), body(-56, lean=10, side=2, hips=0.55, curl=4, tilt=-12), held((0.20, 0.14, 1.47), (-0.10, 1.0, 0.02), left=0.40, pole=(1.0, -0.4, -0.5), left_pole=(0.8, 0.0, -1.0)), coat(5))
    kick = merge(plant((0.20, 0.32, 8, 0.0, 0.05), (0.22, -0.32, 52)), body(-74, lean=-12, side=-3, hips=0.55, tilt=-8), held((0.26, -0.08, 1.50), (-0.05, 0.86, 0.42), left=0.40, pole=(1.0, -0.4, -0.5), left_pole=(0.8, 0.0, -1.0)), coat(-12, -5))
    keys = [(0, READY, DOWN), (4, swing, hips(0.03, -0.02), "strike"), (9, lay, hips(0.18, 0.03), "snap"), (11, merge(lay, coat(3)), hips(0.19, 0.03), "snap"),
            (13, kick, hips(0.13, -0.12), "settle"), (19, merge(kick, body(-66, lean=-2, side=-2, hips=0.55, nod=-6, tilt=-4), coat(4)), hips(0.13, -0.10)), (28, READY, DOWN)]
    return _clip(armature, "attack_2", 28, keys, markers={"fire": 11}, jolts=[(12, 0.5)])


def q(armature):
    # Forked Star: the piece laid flat along her cheek, an eye down the line, back foot dug in;
    # the shot slides it back through her hands, and she holds the line to see it split.
    lay = merge(plant((0.18, 0.40, 10), (0.22, -0.30, 56)), body(-46, lean=14, side=-3, hips=0.55, curl=6, nod=4, tilt=-8), held((0.28, 0.02, 1.30), (-0.14, 1.0, 0.03), left=0.50, pole=(1.0, -0.6, 0.0)), coat(3))
    kick = merge(plant((0.18, 0.36, 10), (0.23, -0.38, 58)), body(-58, lean=2, side=-6, hips=0.55, curl=2, nod=2, tilt=-6), held((0.36, -0.26, 1.24), (-0.16, 1.0, 0.16), left=0.62, pole=(1.0, -0.6, 0.0)), coat(24))
    see = merge(kick, body(-40, lean=10, side=-2, hips=0.55, nod=-6), held((0.32, -0.10, 1.16), (-0.12, 1.0, 0.10), left=0.54, pole=(1.0, -0.6, 0.0)), coat(6))
    keys = [(0, READY, DOWN), (4, lay, hips(0.17, 0.06), "whip"), (8, merge(lay, body(-48, lean=15, side=-3, hips=0.55, curl=7, nod=5, tilt=-9)), hips(0.18, 0.07), "snap"), (10, kick, hips(0.20, -0.12), "settle"),
            (16, see, hips(0.17, -0.06)), (22, see, hips(0.165, -0.06)), (31, READY, DOWN)]
    return _clip(armature, "q", 31, keys, markers={"fire": 8}, jolts=[(8, 0.5)])


def q2(armature):
    # The word to split: the free hand comes off the staff, two fingers, and is flicked apart.
    pinch = merge(READY, body(-20, lean=10, hips=0.55), arm("l", 0.20, 0.80, 0.10, -0.40, 0.75, 0.55))
    part = merge(READY, body(-6, lean=4, side=3, hips=0.55, nod=-4), arm("l", 0.75, 0.55, 0.25, 0.85, 0.40, 0.35), {"fingers_l": (-30, 0, 0)}, coat(7))
    keys = [(0, pinch, None, "strike"), (3, part, None, "settle"), (9, part, None), (18, READY, None)]
    return _clip(armature, "q2", 18, keys, layer="upper", markers={"fire": 3})


def w(armature):
    # Crescent, the mortar: the staff's foot stamped down, its star at the sky, and she turns her
    # face away with a finger in her ear. It goes out to her left, so that's where she looks.
    ear = hand("l", at(0.13, 0.04, 1.36, "l"), aim=at(-0.6, 0.1, 0.8, "l"), pole=(1.0, 0.4, 0.3))
    lift = merge(plant((0.18, 0.22, 10), (0.20, -0.18, 40)), body(-10, lean=-4, hips=0.55, nod=-10), held((0.28, 0.36, 1.18), (0.02, 0.35, 1.0), left=0.24), coat(3))
    fire_ = merge(plant((0.28, 0.20, 26), (0.24, -0.30, 50, 0.6)), body(26, lean=24, side=12, hips=0.5, curl=14, look=62, nod=14), held((0.12, 0.58, 0.72), (0.0, 0.42, 1.0)), ear, coat(8, 6))
    thump = merge(fire_, body(30, lean=14, side=14, hips=0.5, curl=8, look=50, nod=4), held((0.14, 0.52, 0.62), (0.0, 0.40, 1.0)), coat(20, 8))
    see = merge(fire_, body(10, lean=8, side=4, hips=0.5, curl=0, look=0, nod=-22), held((0.14, 0.54, 0.70), (0.0, 0.42, 1.0)), arm("l", 0.55, 0.45, 0.10, -0.55, 0.30, 0.80), coat(5))
    keys = [(0, READY, DOWN), (3, lift, hips(0.02), "strike"), (7, fire_, hips(0.33, -0.06, 0.05)), (8, fire_, hips(0.33, -0.06, 0.05), "snap"), (10, thump, hips(0.38, -0.12, 0.06), "settle"),
            (17, see, hips(0.24, -0.06, 0.03)), (22, see, hips(0.23, -0.06, 0.03)), (32, READY, DOWN)]
    return _clip(armature, "w", 32, keys, markers={"fire": 8}, jolts=[(9, 0.9)])


FIRE_E = 5      # her blast leaves after 150 ms (4.5 frames)


def e(armature):
    # Recoil (a cone, and she's thrown back over whatever is behind her): the piece is loaded far
    # too full and she knows it. She levels it at the hip, both feet already leaving the ground
    # as it goes off, folds round the shove, and comes down skidding with it across her knees.
    level = merge(plant((0.20, 0.34, 10), (0.22, -0.22, 50)), body(-30, lean=24, hips=0.55, curl=12, nod=8), held((0.30, 0.06, 0.94), (-0.10, 1.0, 0.06), left=0.46), coat(4))
    blown = merge(plant((0.20, 0.46, 6, 0.0, 0.30), (0.22, 0.10, 20, 0.2, 0.34)), body(-20, lean=30, side=-4, hips=0.5, curl=34, nod=-16), held((0.28, 0.40, 1.30), (-0.06, 0.92, 0.40), left=0.44), coat(-46))
    skid = merge(plant((0.24, 0.40, 16), (0.26, -0.34, 56, 0.5)), body(-44, lean=34, side=-6, hips=0.55, curl=18, nod=-8), held((0.38, 0.06, 0.88), (-0.30, 0.95, 0.12), left=0.42), coat(-14, 6))
    keys = [(0, READY, DOWN), (3, level, hips(0.22, 0.06), "whip"), (FIRE_E, merge(level, body(-32, lean=27, hips=0.55, curl=14, nod=10)), hips(0.25, 0.08), "snap"), (FIRE_E + 3, blown, hips(-0.12, -0.16), "settle"),
            (FIRE_E + 7, merge(blown, coat(-58)), hips(-0.10, -0.18)), (FIRE_E + 11, skid, hips(0.38, -0.12), "settle"), (FIRE_E + 17, merge(skid, coat(4)), hips(0.36, -0.11)), (FIRE_E + 27, READY, DOWN)]
    return _clip(armature, "e", FIRE_E + 27, keys, markers={"fire": FIRE_E}, jolts=[(FIRE_E, 0.8), (FIRE_E + 11, 0.7)])


def r(armature):
    # Starfall Lance (the sim: an 0.85 s aim, then 1.5 s of beam). She runs the gun out: points it
    # at its star, swings it down onto the line, digs in while it charges; then it's a hose, and
    # all she can do is lean on it and keep her feet as it pushes her back.
    sky = merge(plant((0.20, 0.22, 12), (0.20, -0.20, 44, 0.5)), body(-16, lean=-14, hips=0.55, curl=-8, nod=-22), held((0.16, 0.30, 1.52), (0.0, 0.18, 1.0), left=0.30, pole=(1.0, 0.0, -0.4)), coat(2))
    st = plant((0.22, 0.46, 12), (0.24, -0.40, 52))

    def lay(j, sink):
        return merge(st, body(-36 + 30 * j, lean=24, hips=0.55, curl=8, nod=2), held((0.26, 0.12 + j, 1.00 + j), (-0.12 + j, 1.0, 0.10 - j), left=0.46), coat(8)), hips(0.24 + sink, 0.10)
    keys = [(0, READY, DOWN), (7, sky, hips(0.0, 0.0)), (12, merge(sky, body(-16, lean=-17, hips=0.55, curl=-9, nod=-24)), hips(-0.01, -0.01), "whip"), (17, *lay(0.0, 0.0), "settle")]
    for i, f in enumerate(range(20, 26)):
        p, l = lay(0.012 if i % 2 else -0.012, 0.008 * i)
        keys.append((f, p, l, "snap"))

    def brace(j, back, blow):
        return (merge(plant((0.23, 0.50 - back, 12), (0.25, -0.40 - back, 54)), body(-30 + 60 * j, lean=34, side=60 * j, hips=0.55, curl=12, nod=2),
                      held((0.26, 0.10 + j, 0.98 - j), (-0.12 - j, 1.0, 0.08 + j), left=0.46), coat(blow)), hips(0.31 + j, 0.08 - back))
    keys.append((26, *brace(0.0, 0.04, -36)))
    for i, f in enumerate(range(29, 72, 3)):
        keys.append((f, *brace(0.014 if i % 2 else -0.014, 0.05 + 0.007 * i, -28 - 7 * (i % 2)), "snap"))
    release = merge(plant((0.22, 0.24, 12), (0.24, -0.46, 54)), body(-52, lean=-10, side=-4, hips=0.55, nod=-4), held((0.34, -0.06, 1.22), (0.0, 0.62, 0.80), left=0.36), coat(-6))
    keys += [(72, release, hips(0.16, -0.16, -0.02), "settle"), (78, merge(release, body(-46, lean=8, hips=0.55, curl=10, nod=8), coat(4)), hips(0.20, -0.14)), (88, READY, DOWN)]
    return _clip(armature, "r", 88, keys, markers={"fire": 26}, jolts=[(26, 0.7)])


KNEEL = merge({"ik_foot_l": ik(at(0.14, 0.28, champion.ankle(), "l")), "thigh_r": (8, 0, 0), "calf_r": (110, 0, 0), "foot_r": (40, 0, 0)},
              staff(at(0.30, 0.35, 1.70, "r"), at(0.30, 0.38, 0.0, "r")), arm("l", 0.3, 0.6, -0.5, 0.0, 0.6, 0.6), {"spine_01": (6, 0, 0), "head": (-20, 0, 0)})


def recall(armature):
    # Kneels and reads the stars through her goggles.
    keys = [(0, IDLE, None), (15, KNEEL, {"pelvis": (0, 0.04, -0.46)}), (45, merge(KNEEL, {"head": (-28, 0, 10)}), {"pelvis": (0, 0.04, -0.45)}),
            (75, KNEEL, {"pelvis": (0, 0.04, -0.46)}), (90, IDLE, None)]
    return _clip(armature, "recall", 90, keys, markers={"loop_in": 15, "loop_out": 75})


def death(armature):
    hit = merge(feet((0.12, -0.04), (0.13, -0.22)), arm("l", 0.6, -0.2, 0.0, 0.5, 0.1, 0.2), {"spine_01": (-14, 0, 0), "head": (-30, 0, 0)}, coat(-20))
    knees = merge({"thigh_l": (-6, 0, 0), "thigh_r": (0, 0, 0), "calf_l": (110, 0, 0), "calf_r": (110, 0, 0)}, arm("l", 0.3, 0.3, -0.9, 0.2, 0.4, -0.8),
                  {"spine_01": (24, 0, 0), "head": (20, 0, 0)}, coat(-6))
    down = merge({"thigh_l": (-20, 0, 0), "thigh_r": (-12, 0, 0), "calf_l": (40, 0, 0), "calf_r": (24, 0, 0)}, arm("l", 0.9, 0.2, 0.2, 0.8, 0.4, 0.1),
                 {"pelvis": (-76, 16, 0), "head": (18, 0, -14)}, coat(-30))
    keys = [(0, IDLE, None), (6, hit, {"pelvis": (0, 0.06, -0.02)}, "settle"), (15, knees, {"pelvis": (0, 0.02, -0.5)}, "snap"),
            (25, down, {"pelvis": (0, 0.45, -0.82)}, "snap"), (34, down, {"pelvis": (0, 0.47, -0.84)})]
    return _clip(armature, "death", 34, keys)


def respawn(armature):
    keys = [(0, KNEEL, {"pelvis": (0, 0.04, -0.46)}, "settle"), (12, merge(IDLE, {"head": (-10, 0, 0)}), {"pelvis": (0, 0, -0.02)}), (24, IDLE, None)]
    return _clip(armature, "respawn", 24, keys)


def select(armature):
    # Plants the staff, the orrery whirling, and points to a star with her free hand.
    plant = merge(STAND, staff(at(0.30, 0.25, 2.05, "r"), at(0.30, 0.28, 0.0, "r")), arm("l", 0.3, 0.6, 0.75, 0.2, 0.5, 0.9), {"head": (-34, 0, -10)}, coat(4))
    keys = [(0, IDLE, None), (12, plant, None), (36, merge(plant, {"head": (-38, 0, -16)}), None), (50, IDLE, None)]
    return _clip(armature, "select", 50, keys)


def emote_taunt(armature):
    # Measures you against the staff, thumb out, and shakes her head.
    meas = merge(IDLE, arm("l", 0.2, 1, 0.3, 0.05, 1, 0.3), {"head": (-6, 0, 10)})
    keys = [(0, IDLE, None), (10, meas, None), (24, meas, None)]
    for i, f in enumerate((28, 32, 36)):
        keys.append((f, merge(meas, {"head": (-6, 0, 14 if i % 2 else -6)}), None))
    keys.append((48, IDLE, None))
    return _clip(armature, "emote_taunt", 48, keys)


def emote_joke(armature):
    # Tips her hat, the brim swept low.
    tip = merge(IDLE, arm("l", 0.3, 0.6, 0.5, -0.4, 0.2, 0.9), {"spine_01": (24, 0, 0), "head": (20, 0, 0)})
    keys = [(0, IDLE, None), (12, merge(IDLE, arm("l", 0.3, 0.6, 0.5, -0.4, 0.2, 0.9)), None), (20, tip, None), (32, tip, None), (44, IDLE, None)]
    return _clip(armature, "emote_joke", 44, keys)


def emote_laugh(armature):
    keys = [(0, IDLE, None)]
    for i in range(1, 8):
        s = 1.0 if i % 2 else 0.4
        keys.append((5 * i, merge(IDLE, arm("l", 0.2, 0.5, -0.2, -0.5, 0.2, 0.85), {"head": (10 * s, 0, 0), "spine_01": (6 * s, 0, 0)}), None))
    keys.append((44, IDLE, None))
    return _clip(armature, "emote_laugh", 44, keys)


def emote_dance(armature):
    # A jaunty step around the planted staff.
    keys = []
    for i, f in enumerate(range(0, 48, 6)):
        a = 2 * math.pi * i / 8
        keys.append((f, merge(feet((0.12 + 0.05 * math.cos(a), 0.06 + 0.06 * math.sin(a)), (0.13, -0.06), lift_l=0.1 * (i % 2)),
                              staff(at(0.40, 0.25, 2.05, "r"), at(0.40, 0.28, 0.0, "r")), arm("l", 0.9, 0.2 * math.sin(a), 0.3, 0.9, 0.3, 0.4),
                              {"pelvis": (0, 0, 14 * math.sin(a)), "head": (-8, 0, -10 * math.sin(a))}, coat(4, 6 * math.sin(a))), {"pelvis": (0, 0, -0.03 * (i % 2))}))
    return _clip(armature, "emote_dance", 48, keys, loop=True)


OWN = [idle, idle_fidget_1, idle_fidget_2, idle_ready, walk, run, run_fast, attack_1, attack_2, q, q2, w, e, r,
       recall, death, respawn, select, emote_taunt, emote_joke, emote_laugh, emote_dance]


def _extras(armature):
    rig.add_chain(armature, "coat", "pelvis", COAT)
    # Bolts and the lance leave from the orrery's star.
    h, t = Vector(BONES["hand_r"][2]), Vector(BONES["hand_r"][3])
    champion.place_socket(armature, "socket_projectile", tuple(h + (t - h).normalized() * STAFF_TOP))


def build(only=None):
    return champion.build("quill", SHAPE, parts, OWN, 2.0, extras=_extras, only=only, shared=champion.SHARED + ["attack_melee_alt"], cloth={"coat": dict(stiffness=0.24, inertia=0.86)})


if __name__ == "__main__":
    champion.main(build)
