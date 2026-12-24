# SPDX-License-Identifier: AGPL-3.0-or-later
"""Rook (A6, rebuilt for 14): the generator for his model and clips.

    blender -b --python art/champions/old/rook/build.py -- --out art/champions/old/rook/rook.blend

A block on legs (14 §5): a grizzled veteran on the `biped` bones in heroic brute proportions
(short thick legs, a barrel chest, slab pauldrons standing above a head sunk into an iron
gorget, long arms and huge gauntlets) carrying a two-handed maul with a big square stone head
banded in iron and cut with crimson runes. His signature is crimson (14 §4): the tabard, the
runes and every effect he makes.

Weight (14 §3): the maul rests on the ground when he isn't using it, both hands are on it
whenever it works (the left hand is solved onto the haft), blows have a cock, a 1–2 frame
strike and an impact hold with the head left in the ground, and his feet are planted by IK.

Like the other generators this is a starting point: run once, then the .blend is the source of
truth. Pose values follow `mftr_blender.clips` (arms aimed in character space; everything else
in degrees about the armature axes; IK targets in armature space).
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "blender"))

import bpy  # noqa: E402
from mathutils import Quaternion, Vector  # noqa: E402

from mftr_blender import champion, clips, head, mesh, rig  # noqa: E402
from mftr_blender.champion import spin  # noqa: E402
from mftr_blender.clips import at, grip, ik, merge, sym  # noqa: E402
from mftr_blender.library import _clip, gait  # noqa: E402
from mftr_blender.mesh import box_pair, box_part, path_pair, path_part  # noqa: E402
from mftr_blender import combat  # noqa: E402
from mftr_blender.combat import body, hips, plant, via  # noqa: E402

# Palette (concept.md): iron, oxblood and crimson.
# Neutrals are dark: the arena's sun lights the top faces the gameplay camera sees (10 §2).
SKIN = (0.70, 0.48, 0.36)
BEARD = (0.30, 0.24, 0.20)
GAMBESON = (0.36, 0.28, 0.19)
CRIMSON = (0.55, 0.06, 0.06)
CRIMSON_DARK = (0.28, 0.035, 0.04)
DARK = (0.13, 0.11, 0.10)
LEATHER = (0.31, 0.19, 0.10)
IRON = (0.30, 0.31, 0.35)
IRON_DARK = (0.15, 0.16, 0.19)
BRASS = (0.62, 0.45, 0.18)
STONE = (0.40, 0.38, 0.35)
RUNE = (1.0, 0.22, 0.16)
ACCENT = (0.18, 0.52, 0.95)

# Heroic brute proportions (14 §2.2): hips and knees lower, the neck short so the head sits in
# the gorget, broad and deep, the shoulders pushed out, long arms, huge hands.
SHAPE = {
    "heights": [(0.0, 0.0), (0.03, 0.03), (0.09, 0.09), (0.54, 0.46), (1.00, 0.89), (1.12, 1.01),
                (1.26, 1.16), (1.40, 1.31), (1.56, 1.48), (1.64, 1.53), (1.88, 1.78), (2.15, 2.05)],
    "x": 1.26, "y": 1.22, "scale": 1.1, "shoulder": 0.08, "arm": 1.06, "hand": 1.5,
}
rig.use_shape(SHAPE)
BONES = {b[0]: b for b in rig.bone_table()}


def bone(name):
    _, _, h, t, _, _ = BONES[name]
    return Vector(h), Vector(t)


def sp(p):
    """A biped-space point placed for Rook's shape."""
    return rig.shaped(p)


HAND_LEN = (bone("hand_r")[1] - bone("hand_r")[0]).length
GRIP = 0.55 * HAND_LEN          # the fist's center along hand_r, where the haft passes
HEAD_AT = GRIP + 1.30           # the maul head's center along hand_r
HEAD_SIZE = (0.64, 0.36, 0.36)  # across, and the two sides


# --- Mesh -----------------------------------------------------------------------------------

def _torso():
    return [
        # Hips and the belt.
        ("pelvis", sp((0, 0, 0.88)), sp((0, 0, 1.13)), 8, [(0, .19, .15), (.5, .23, .17), (1, .22, .165)], "cloth", DARK),
        ("pelvis", sp((0, 0, 1.03)), sp((0, 0, 1.14)), 8, [(0, .245, .185), (1, .245, .185)], "cloth", LEATHER),
        ("pelvis", sp((0, 0, 1.055)), sp((0, 0, 1.08)), 8, [(0, .25, .19), (1, .25, .19)], "accent", ACCENT),
        box_part("pelvis", sp((0, -0.19, 1.085)), (0.12, 0.05, 0.10), "metal", BRASS, bevel=0.3),
        *[box_part("pelvis", sp((x, -0.17 + 0.1 * abs(x), 1.085)), (0.035, 0.03, 0.035), "metal", BRASS, rot=(0, 45, x * 120)) for x in (-0.20, -0.13, 0.13, 0.20)],
        # An iron emblem on the tabard: a hammer in a ring.
        box_part("pelvis", sp((0, -0.19, 0.80)), (0.12, 0.02, 0.12), "metal", IRON_DARK, rot=(-6, 45, 0), bevel=0.3),
        box_part("pelvis", sp((0, -0.20, 0.80)), (0.03, 0.02, 0.10), "metal", BRASS, rot=(-6, 0, 0)),
        # The tabard: long crimson panels front and back, dark hems, a team-colored band.
        box_part("pelvis", sp((0, -0.17, 0.80)), (0.36, 0.035, 0.52), "cloth", CRIMSON, rot=(-6, 0, 0), taper=1.25),
        box_part("pelvis", sp((0, 0.17, 0.80)), (0.36, 0.035, 0.52), "cloth", CRIMSON, rot=(6, 0, 0), taper=1.25),
        box_part("pelvis", sp((0, -0.20, 0.555)), (0.42, 0.04, 0.05), "cloth", CRIMSON_DARK, rot=(-6, 0, 0)),
        box_part("pelvis", sp((0, 0.20, 0.555)), (0.42, 0.04, 0.05), "cloth", CRIMSON_DARK, rot=(6, 0, 0)),
        # The gambeson belly, then the breastplate: a wide beveled block, broader at the top.
        ("spine_01", sp((0, 0, 1.10)), sp((0, 0, 1.30)), 8, [(0, .22, .17), (1, .24, .18)], "cloth", GAMBESON),
        box_part("spine_02", sp((0, -0.01, 1.40)), (0.54, 0.40, 0.36), "metal", IRON, taper=1.18, bevel=0.32),
        box_part("chest", sp((0, -0.01, 1.53)), (0.62, 0.44, 0.16), "metal", IRON, bevel=0.32),
        box_part("spine_02", sp((0, 0.17, 1.38)), (0.46, 0.08, 0.34), "metal", IRON_DARK, bevel=0.3),
        # Belt pouches and a brass-studded strap down the back.
        box_part("pelvis", sp((0.17, -0.12, 1.02)), (0.10, 0.08, 0.12), "cloth", LEATHER, rot=(0, 0, 25), bevel=0.25),
        box_part("pelvis", sp((-0.19, -0.08, 1.02)), (0.09, 0.08, 0.11), "cloth", LEATHER, rot=(0, 0, -30), bevel=0.25),
        box_part("pelvis", sp((0.0, 0.20, 1.05)), (0.14, 0.06, 0.10), "cloth", LEATHER, bevel=0.25),
        # A leather baldric across the plate and a brass boss.
        box_part("chest", sp((0, -0.235, 1.40)), (0.09, 0.03, 0.62), "cloth", LEATHER, rot=(0, 38, 0)),
        box_part("chest", sp((0, -0.245, 1.47)), (0.09, 0.03, 0.09), "metal", BRASS, rot=(0, 45, 0)),
        # The gorget: a tall iron collar up to the jaw (the head sits in it).
        ("chest", sp((0, 0.0, 1.56)), sp((0, -0.005, 1.70)), 8, [(0, .20, .17), (.6, .16, .145), (1, .145, .135)], "metal", IRON_DARK),
        ("neck", sp((0, 0, 1.58)), sp((0, -0.01, 1.68)), 8, [(0, .09, .09), (1, .085, .085)], "skin", SKIN),
    ]


def _left():
    ua, fa, th, ca = "upperarm_l", "forearm_l", "thigh_l", "calf_l"
    return [
        # Slab pauldrons: curved plates arched over the shoulder, standing above the gorget, the
        # lowest crimson. The top plate rides the clavicle (it shrugs, never swings into his
        # head); the lower ones ride the upper arm.
        path_part("clavicle_l", [("clavicle_l", 0.55, (0, 0, 0.09)), ("clavicle_l", 1.0, (0.04, 0, 0.13)),
                                 ("clavicle_l", 1.0, (0.17, 0, 0.09)), ("clavicle_l", 1.0, (0.25, 0, -0.03)),
                                 ("clavicle_l", 1.0, (0.27, 0, -0.10))],
                  6, [(.20, .07), (.24, .11), (.25, .12), (.23, .09), (.20, .04)], "metal", CRIMSON, ref=(0, 1, 0)),
        path_part(ua, [(ua, 0.10, (0.12, 0, 0.02)), (ua, 0.20, (0.20, 0, -0.04)), (ua, 0.32, (0.22, 0, -0.12))],
                  6, [(.20, .06), (.21, .06), (.18, .035)], "metal", IRON, ref=(0, 1, 0)),
        box_part("clavicle_l", ("clavicle_l", 1.0, (0.08, 0, 0.24)), (0.06, 0.06, 0.06), "metal", BRASS, rot=(0, 0, 45)),
        (ua, (ua, 0), (ua, 1), 10, [(0, .12, .12), (.5, .115, .11), (1, .10, .10)], "cloth", GAMBESON),
        # Forearms: huge iron vambraces flaring to the gauntlets.
        (fa, (fa, 0), (fa, 1), 10, [(0, .095, .095), (1, .085, .085)], "cloth", LEATHER),
        (fa, (fa, .25), (fa, 1.02), 10, [(0, .10, .10), (.7, .125, .12), (1, .13, .125)], "metal", IRON),
        (fa, (fa, .62), (fa, .70), 10, [(0, .132, .127), (1, .132, .127)], "metal", BRASS),
        # Gauntlets: block fists.
        box_part("hand_l", ("hand_l", 0.5), (0.15, 0.13, 0.17), "metal", IRON_DARK, bevel=0.3),
        box_part("fingers_l", ("fingers_l", 0.4), (0.14, 0.12, 0.10), "metal", IRON_DARK, bevel=0.3),
        box_part("thumb_l", ("thumb_l", 0.5), (0.06, 0.06, 0.07), "metal", IRON_DARK),
        # Plated fingers on the gauntlet.
        *[box_part("fingers_l", ("fingers_l", 0.75, (0.0, y, 0.0)), (0.05, 0.035, 0.07), "metal", IRON, bevel=0.3) for y in (-0.04, 0.0, 0.04)],
        # Lower lames under the pauldron.
        path_part(ua, [(ua, 0.30, (0.13, 0, -0.06)), (ua, 0.38, (0.15, 0, -0.12)), (ua, 0.46, (0.15, 0, -0.18))],
                  6, [(.16, .03), (.15, .03), (.13, .025)], "metal", IRON_DARK, ref=(0, 1, 0)),
        box_part(ua, (ua, 0.12, (0.20, -0.10, 0.02)), (0.04, 0.04, 0.04), "metal", BRASS, rot=(0, 45, 0)),
        # Legs: short and thick; armored thighs, big knee cops, heavy boots.
        (th, sp((0.10, 0, 1.00)), (th, 1), 10, [(0, .15, .15), (.5, .14, .14), (1, .115, .115)], "cloth", DARK),
        (th, (th, .2), (th, .85), 6, [(0, .135, .15), (1, .12, .13)], "metal", IRON_DARK),
        box_part(ca, (ca, 0.02, (0, -0.06, 0)), (0.17, 0.10, 0.16), "metal", IRON, bevel=0.3),
        *[(ca, (ca, t), (ca, t + 0.05), 10, [(0, .118, .118), (1, .116, .116)], "metal", IRON_DARK) for t in (0.18, 0.34)],
        (ca, (ca, 0), (ca, .6), 10, [(0, .11, .11), (1, .10, .10)], "cloth", DARK),
        (ca, (ca, .45), (ca, 1), 10, [(0, .13, .13), (.2, .125, .125), (1, .115, .12)], "cloth", LEATHER),
        box_part("foot_l", ("foot_l", 0.45), (0.17, 0.24, 0.12), "cloth", LEATHER, bevel=0.25),
        box_part("toe_l", ("toe_l", 0.4), (0.16, 0.10, 0.08), "metal", IRON_DARK, bevel=0.25),
    ]


def _head(bm, layers, groups, mats):
    # The shared sculpted head, a weathered veteran: square jaw, heavy chin and brow, small hard
    # eyes, shaved, a braided beard, a scar; sized up for the heroic proportions.
    head.build(bm, layers, groups, mats, head.Head(
        base=sp((0, -0.02, 1.66)), height=0.25, scale=1.25, jaw=0.12, chin=1.25, eye=0.8,
        skin=SKIN, hair=BEARD, hair_style="bald", eye_color=(0.12, 0.1, 0.08), lips=(0.56, 0.36, 0.32),
        beard=True, scar=True, metal=IRON_DARK))


def _maul():
    """The two-handed maul, skinned to the right hand and laid along it (the fist closes around
    the haft at GRIP), so a pose aims the whole maul by aiming `hand_r` or by an IK target."""
    h, t = bone("hand_r")
    axis = (t - h).normalized()
    g = h + axis * GRIP
    c = h + axis * HEAD_AT
    across = axis.cross(Vector((0, 1, 0))).normalized()
    side = axis.cross(across).normalized()
    w, a, b = HEAD_SIZE[0] / 2, HEAD_SIZE[1] / 2, HEAD_SIZE[2] / 2

    def p(v):
        return tuple(v)

    hb = "hand_r"
    return [
        # Pommel, haft, a leather grip wrap for each hand, an iron collar under the head.
        path_part(hb, [p(g - axis * 0.30), p(g - axis * 0.22)], 8, [(.06, .06), (.05, .05)], "metal", BRASS, ref=across),
        path_part(hb, [p(g - axis * 0.24), p(c - axis * b)], 6, [(.034, .034), (.04, .04)], "cloth", LEATHER, ref=across),
        path_part(hb, [p(g - axis * 0.14), p(g + axis * 0.48)], 6, [(.042, .042), (.042, .042)], "cloth", DARK, ref=across),
        path_part(hb, [p(c - axis * (b + 0.10)), p(c - axis * b)], 8, [(.06, .06), (.075, .075)], "metal", IRON_DARK, ref=across),
        path_part(hb, [p(g + axis * 0.62), p(g + axis * 0.67)], 8, [(.05, .05), (.05, .05)], "metal", BRASS, ref=across),
        path_part(hb, [p(g + axis * 0.86), p(g + axis * 0.91)], 8, [(.05, .05), (.05, .05)], "metal", BRASS, ref=across),
        # The head: a stone block across the haft, iron bands, brass-capped faces, crimson runes.
        path_part(hb, [p(c - across * w), p(c + across * w)], 4, [(a * 1.414, b * 1.414)] * 2, "cloth", STONE, ref=axis),
        path_part(hb, [p(c - across * (w * 0.62)), p(c - across * (w * 0.48))], 4, [(a * 1.5, b * 1.5)] * 2, "metal", IRON_DARK, ref=axis),
        path_part(hb, [p(c + across * (w * 0.48)), p(c + across * (w * 0.62))], 4, [(a * 1.5, b * 1.5)] * 2, "metal", IRON_DARK, ref=axis),
        path_part(hb, [p(c - across * (w + 0.03)), p(c - across * w)], 4, [(a * 1.2, b * 1.2)] * 2, "metal", BRASS, ref=axis),
        path_part(hb, [p(c + across * w), p(c + across * (w + 0.03))], 4, [(a * 1.2, b * 1.2)] * 2, "metal", BRASS, ref=axis),
        # Studs on the brass caps.
        *[path_part(hb, [p(c + across * (sgn * (w + 0.03)) + axis * da + side * db), p(c + across * (sgn * (w + 0.07)) + axis * da + side * db)], 6,
                    [(.03, .03), (0, 0)], "metal", IRON_DARK, ref=axis)
          for sgn in (1, -1) for da, db in ((0.08, 0.08), (-0.08, 0.08), (0.08, -0.08), (-0.08, -0.08))],
        # Runes on the four long faces, so the glow shows from any side and from above.
        path_part(hb, [p(c - across * 0.14 + axis * (a + 0.005)), p(c + across * 0.14 + axis * (a + 0.005))], 4, [(.012, .035)] * 2, "emissive", RUNE, ref=axis),
        path_part(hb, [p(c - across * 0.14 - axis * (a + 0.005)), p(c + across * 0.14 - axis * (a + 0.005))], 4, [(.012, .035)] * 2, "emissive", RUNE, ref=axis),
        path_part(hb, [p(c - across * 0.12 + side * (b + 0.005)), p(c + across * 0.12 + side * (b + 0.005))], 4, [(.035, .012)] * 2, "emissive", RUNE, ref=axis),
        path_part(hb, [p(c - across * 0.12 - side * (b + 0.005)), p(c + across * 0.12 - side * (b + 0.005))], 4, [(.035, .012)] * 2, "emissive", RUNE, ref=axis),
    ]


def parts():
    left = _left()
    tuples = [q for q in left if not callable(q)]
    out = _torso() + left + [mesh._mirror_part(q) for q in tuples]
    for q in left:
        if callable(q) and hasattr(q, "mftr_box"):
            out += box_pair(*q.mftr_box)[1:]
        elif callable(q) and hasattr(q, "mftr_path"):
            out += path_pair(*q.mftr_path)[1:]
    return out + _maul() + [_head]


# --- Pose helpers ---------------------------------------------------------------------------

ANKLE = 0.099


def feet(l=(0.20, 0.06), r=(0.22, -0.10)):
    """Both feet planted at (out, fwd) on the ground."""
    return {"ik_foot_l": ik(at(l[0], l[1], ANKLE, "l")), "ik_foot_r": ik(at(r[0], r[1], ANKLE, "r"))}


def maul(head_pt, toward, left=0.36, pole=(1.0, -0.4, -1.0)):
    """The maul's head center at `head_pt` (armature space), the haft running from it toward
    `toward` (where the hands should be); the right hand on the haft at GRIP and the left hand
    `left` meters further toward the head (negative: toward the pommel; None: off the haft)."""
    hp, tw = Vector(head_pt), Vector(toward)
    axis = (hp - tw).normalized()
    wrist = hp - axis * HEAD_AT
    out = {"ik_hand_r": ik(tuple(wrist), aim=tuple(axis))}
    if left is not None:
        out["grip_l"] = grip("hand_r", at=GRIP + left, pole=pole)
    return out


def arm_l(out, fwd, up, f_out, f_fwd, f_up):
    return {"upperarm_l": clips.aim(out, fwd, up), "forearm_l": clips.aim(f_out, f_fwd, f_up)}


# Ground points (armature space) where the maul's head rests or lands.
REST_HEAD = at(0.32, 0.80, 0.19, "r")
SLAM_HEAD = at(0.04, 1.55, 0.19, "r")

# Leaning on the maul: its head on the ground in front of his right foot, his hands stacked on
# the haft at his belly, the weight forward onto it.
LEAN = merge(feet(), maul(REST_HEAD, at(0.05, 0.30, 1.45, "r"), left=-0.17),
             {"spine_01": (7, 0, -4), "spine_02": (4, 0, -4), "chest": (2, 0, 0), "head": (-6, 0, 6)})
# --- Combat style (24): the bell-ringer. He never lifts the maul with his arms: he drops his
# weight, lets the head fall back and rides round after it. Every blow starts in the legs, the
# head is always the last thing to arrive, and what one swing ends with the next one uses.
# Both hands stay on the haft: the right by the balance, the left at the pommel, pulling.
LEFT = -0.20

REACH = HEAD_AT - GRIP

def swing(head_pt, hands, pole=(1.0, 0.2, -0.7), r_pole=None):
    """Both hands on the maul: the right hand's fist at `hands`, the head on the way to
    `head_pt` (the haft is 1.3 m from there; a head meant to touch the ground does)."""
    h, p = Vector(hands), Vector(head_pt)
    d = (p - h).normalized() * REACH
    if head_pt[2] < 0.25 or h.z + d.z < 0.19:
        # Down on the ground, as far out as the haft reaches.
        d.z = 0.19 - h.z
        flat = Vector((d.x, d.y, 0.0)).normalized() * math.sqrt(max(0.01, REACH * REACH - d.z * d.z))
        d = Vector((flat.x, flat.y, d.z))
    out = maul(tuple(h + d.normalized() * REACH), hands, left=LEFT, pole=pole)
    if r_pole is not None:
        out["ik_hand_r"] = dict(out["ik_hand_r"], pole=r_pole)
    return out


# Two-handed guard: side on, sunk into his hips, the maul's weight on his right shoulder.
GUARD = merge(plant((0.24, 0.26, 6), (0.28, -0.22, 42)), body(-34, lean=11, side=-3, hips=0.6),
              swing(at(0.52, -0.62, 2.02, "r"), at(0.20, 0.34, 1.16, "r"), pole=(1.0, 0.1, -0.9)))
GUARD_DOWN = hips(0.13, 0.0, -0.03)
# On the shoulder (runs): the right hand forward of the shoulder, the head behind; FK aims so
# it rides the body's bob and twist.
CARRY = {"upperarm_r": clips.aim(0.3, 0.35, -0.88, "r"), "forearm_r": clips.aim(-0.3, 0.8, 0.45, "r"),
         "hand_r": clips.aim(-0.15, -0.9, 0.38, "r")}
LEFT_EASY = arm_l(0.32, 0.08, -1, 0.25, 0.3, -1)


def overhead(hands_up=2.06, back=0.05, head_back=-0.9, head_up=2.55):
    """Both hands above his head, the maul pointing up and back."""
    return maul(at(0.12, head_back, head_up, "r"), at(0.10, back, hands_up, "r"), left=0.34, pole=(1.0, 0.2, 0.3))


def slam(head_pt=SLAM_HEAD, hands=at(0.05, 0.42, 0.95, "r")):
    """The head on the ground in front, the hands low over it."""
    return maul(head_pt, hands, left=0.34, pole=(1.0, -0.2, -0.4))


# --- Clips ----------------------------------------------------------------------------------

def idle(arm):
    a = merge(LEAN)
    b = merge(LEAN, sym("clavicle", 0, -5, 0), {"chest": (-4, 0, 0), "head": (-9, 0, 6)})
    return _clip(arm, "idle", 90, [(0, a, {"pelvis": (0, 0, -0.02)}), (45, b, {"pelvis": (0, 0, -0.005)})], loop=True)


def idle_fidget_1(arm):
    # Rolls his neck, one way then the other, still leaning on the maul.
    keys = [(0, LEAN, None), (12, merge(LEAN, {"head": (8, 24, 0), "neck": (4, 10, 0)}), None),
            (24, merge(LEAN, {"head": (-12, 0, 0), "neck": (-6, 0, 0)}), None),
            (36, merge(LEAN, {"head": (8, -24, 0), "neck": (4, -10, 0)}), None),
            (46, merge(LEAN, sym("clavicle", 0, -10, 0), {"chest": (-6, 0, 0)}), {"pelvis": (0, 0, 0.02)}), (60, LEAN, None)]
    return _clip(arm, "idle_fidget_1", 60, keys)


def idle_fidget_2(arm):
    # Hauls the maul up onto his shoulder, stretches his back, then drops it head first back
    # onto the ground: a thud, and it stays there (14 §3.2).
    shoulder = merge(feet(), CARRY, LEFT_EASY, {"spine_02": (-4, 0, 0)})
    stretch = merge(feet(), CARRY, arm_l(0.5, -0.1, 0.85, 0.3, -0.2, 1), {"spine_02": (-14, 0, 8), "head": (-16, 0, 10)})
    drop = merge(LEAN, {"spine_01": (12, 0, -4)})
    keys = [(0, LEAN, None), (10, merge(feet(), maul(at(0.3, 0.6, 0.7, "r"), at(0.1, 0.25, 1.15, "r"), left=0.2)), {"pelvis": (0, 0, -0.06)}),
            (18, shoulder, None), (30, stretch, {"pelvis": (0, 0, 0.02)}), (40, stretch, {"pelvis": (0, 0, 0.02)}),
            (48, merge(feet(), maul(at(0.30, 0.55, 1.35, "r"), at(0.1, 0.25, 1.25, "r"), left=0.25)), None, "whip"),
            (51, drop, {"pelvis": (0, 0, -0.06)}), (58, drop, {"pelvis": (0, 0, -0.05)}), (72, LEAN, None)]
    return _clip(arm, "idle_fidget_2", 72, keys)


def idle_ready(arm):
    # Breathing in the legs: he sinks and sways under the maul's weight, never still.
    keys = [(0, GUARD, GUARD_DOWN), (14, merge(GUARD, body(-37, lean=13, side=-5, hips=0.6)), hips(0.155, -0.01, -0.045)),
            (30, merge(GUARD, body(-32, lean=10, side=-1, hips=0.6), sym("clavicle", 0, -4, 0)), hips(0.12, 0.015, -0.01))]
    return _clip(arm, "idle_ready", 44, keys, loop=True)


def _run_upper(swing):
    def upper(p):
        c = math.cos(2 * math.pi * p)
        return merge(CARRY, arm_l(0.30, -0.10 - 0.62 * swing * c, -0.80, -0.10, 0.75, 0.02 - 0.50 * swing * c),
                     {"head": (-12, 0, 0), "neck": (-4, 0, 0)})
    return upper



def walk(arm):
    # A walk (heavy slows, and the moment a run comes to a stop): the run's body type, slower,
    # the weapon carried as in it, never hanging into the ground (14 §3.6).
    keys = gait(32, 0.90, contact=0.6, lift=0.10, bob=0.02, lean=6, twist=6, width=0.21, crouch=0.03, upper=_run_upper(0.4))
    return _clip(arm, "walk", 32, keys, loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=140.0)

def run(arm):
    # A heavy run (14 §3.6): long contact, a deep bob, wide feet, the maul braced on the shoulder.
    keys = gait(20, 0.95, contact=0.42, lift=0.20, bob=0.065, lean=13, twist=10, width=0.21, crouch=0.04,
                upper=_run_upper(1.0))
    return _clip(arm, "run", 20, keys, loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=340.0)


def run_fast(arm):
    keys = gait(16, 0.91, contact=0.38, lift=0.24, bob=0.07, lean=17, twist=12, width=0.21, crouch=0.05,
                upper=_run_upper(1.3))
    return _clip(arm, "run_fast", 16, keys, loop=True, markers={"foot_l": 0, "foot_r": 8}, stride_speed=450.0)


def attack_1(arm):
    # The bell: he sits back and lets the head fall behind him, drives off the back foot so it
    # swings up and over by itself, and drops his whole weight under it as it comes down.
    fall = merge(plant((0.24, 0.24, 6, 0.3), (0.29, -0.24, 45)), body(-52, lean=6, side=-10, hips=0.6),
                 swing(at(0.62, -0.95, 0.80, "r"), at(0.34, 0.08, 1.12, "r")))
    over = merge(plant((0.22, 0.46, 4), (0.28, -0.24, 40, 0.35)), body(-14, lean=-9, side=-3, hips=0.8, curl=-8),
                 swing(at(0.20, -1.00, 2.05, "r"), at(0.12, 0.02, 1.86, "r"), pole=(0.8, 0.9, 0.1), r_pole=(0.9, 0.7, 0.2)), via("r", -0.05, 0.3, 1.0))
    hit = merge(plant((0.25, 0.48, 4), (0.27, -0.26, 34, 0.85)), body(14, lean=40, hips=0.55, curl=8, nod=-6),
                swing(at(0.02, 1.58, 0.19, "r"), at(0.02, 0.56, 0.70, "r"), pole=(1.0, 0.0, -0.3)))
    sunk = merge(hit, body(17, lean=44, hips=0.55, curl=12, nod=-2))
    haul = merge(plant((0.25, 0.42, 6), (0.28, -0.24, 40, 0.2)), body(-20, lean=26, side=-6, hips=0.6),
                 swing(at(0.75, 1.30, 0.62, "r"), at(0.26, 0.42, 0.92, "r")))
    keys = [(0, GUARD, GUARD_DOWN), (4, fall, hips(0.21, -0.10, -0.08)), (8, over, hips(0.05, 0.08, 0.0), "strike"),
            (12, hit, hips(0.33, 0.20, 0.03)), (16, sunk, hips(0.35, 0.21, 0.03)), (19, sunk, hips(0.345, 0.21, 0.03)),
            (26, haul, hips(0.20, 0.03, -0.05)), (34, GUARD, GUARD_DOWN)]
    return _clip(arm, "attack_1", 34, keys, markers={"fire": 12}, jolts=[(12, 1.0)])


def attack_2(arm):
    # The scythe: hips first, the maul trailing flat a quarter turn behind them, through the mark
    # at waist height and on round to his left; the arms only steer.
    wind = merge(plant((0.26, 0.24, 0, 0.5), (0.30, -0.22, 55)), body(-78, lean=14, side=-6, hips=0.55, look=6),
                 swing(at(0.80, -1.05, 1.02, "r"), at(0.42, 0.00, 1.14, "r")), via("r", 1.0, 0.25, -0.05))
    hit = merge(plant((0.30, 0.34, 24), (0.28, -0.22, 20, 0.8)), body(26, lean=20, side=5, hips=0.7, look=4),
                swing(at(0.10, 1.70, 0.88, "l"), at(0.02, 0.58, 1.04, "r"), pole=(1.0, -0.1, -0.5)))
    through = merge(plant((0.30, 0.34, 30), (0.26, -0.20, 5, 1.0)), body(72, lean=22, side=10, hips=0.6, look=20),
                    swing(at(1.25, 0.30, 0.80, "l"), at(0.32, 0.42, 1.02, "l"), pole=(1.0, -0.6, -0.4), r_pole=(0.2, 0.6, -1.0)))
    keys = [(0, GUARD, GUARD_DOWN), (7, wind, hips(0.22, -0.09, -0.10), "strike"), (12, hit, hips(0.25, 0.11, 0.05), "snap"),
            (15, through, hips(0.24, 0.12, 0.09), "settle"), (21, merge(through, body(80, lean=20, side=8, hips=0.6, look=24)), hips(0.21, 0.10, 0.10)),
            (28, merge(plant((0.26, 0.28, 10), (0.28, -0.22, 38)), body(4, lean=14, hips=0.6),
                       swing(at(0.10, 0.70, 1.95, "r"), at(0.10, 0.40, 1.06, "r"))), hips(0.13, 0.03, 0.02)),
            (35, GUARD, GUARD_DOWN)]
    return _clip(arm, "attack_2", 35, keys, markers={"fire": 12}, jolts=[(12, 0.35)])


def attack_3(arm):
    # The return: the head drops off his left shoulder, scoops past his knee and comes up under
    # the mark's chin, legs driving him tall.
    wind = merge(plant((0.29, 0.10, 45), (0.26, 0.10, 6, 0.4)), body(66, lean=30, side=10, hips=0.6, look=0),
                 swing(at(0.80, -0.62, 0.42, "l"), at(0.26, 0.18, 0.86, "l"), pole=(1.0, 0.5, -0.4), r_pole=(0.1, 0.4, -1.0)), via("r", -0.3, 0.5, -1.0))
    hit = merge(plant((0.28, -0.06, 30, 0.7), (0.27, 0.34, 8)), body(-16, lean=2, side=-4, hips=0.7, nod=-6),
                swing(at(0.10, 1.45, 1.55, "r"), at(0.08, 0.60, 1.18, "r"), pole=(1.0, 0.0, -0.5)))
    high = merge(plant((0.27, -0.06, 20, 1.0), (0.27, 0.34, 18)), body(-44, lean=-10, side=-8, hips=0.6, nod=-10),
                 swing(at(0.55, 0.20, 2.62, "r"), at(0.24, 0.32, 1.66, "r"), pole=(0.9, 0.7, 0.0)))
    keys = [(0, GUARD, GUARD_DOWN), (7, wind, hips(0.31, -0.02, 0.09), "strike"), (12, hit, hips(0.09, 0.12, -0.04), "snap"),
            (15, high, hips(0.0, 0.11, -0.08), "settle"), (20, merge(high, body(-50, lean=-12, side=-8, hips=0.6, nod=-10)), hips(0.02, 0.09, -0.09)),
            (32, GUARD, GUARD_DOWN)]
    return _clip(arm, "attack_3", 32, keys, markers={"fire": 12}, jolts=[(12, 0.35)])


def attack_4(arm):
    # The full peal: he lets the head take him all the way round and brings it down.
    a = merge(plant((0.26, 0.20, 10), (0.28, -0.16, 40)), body(-40, lean=18, hips=0.6, look=-10),
              swing(at(0.90, -0.60, 0.85, "r"), at(0.34, 0.16, 1.05, "r")))
    b = merge(plant((0.24, 0.10, 0), (0.26, -0.08, 20, 0.6)), body(-46, lean=10, hips=0.5, look=-30),
              swing(at(1.15, -0.85, 1.35, "r"), at(0.36, 0.05, 1.20, "r")))
    over = merge(plant((0.24, 0.36, 4), (0.26, -0.20, 34, 0.7)), body(-20, lean=-6, side=-4, hips=0.8, curl=-6),
                 swing(at(0.30, -0.90, 2.30, "r"), at(0.14, 0.06, 1.90, "r"), pole=(0.8, 0.9, 0.1), r_pole=(0.9, 0.7, 0.2)), via("r", 0.0, 0.3, 1.0))
    hit = merge(plant((0.28, 0.50, 8), (0.27, -0.30, 30, 0.9)), body(18, lean=43, hips=0.55, curl=12, nod=-6),
                swing(at(0.0, 1.62, 0.19, "r"), at(0.02, 0.60, 0.66, "r"), pole=(1.0, 0.0, -0.3)))
    keys = [(0, GUARD, GUARD_DOWN), (2, a, hips(0.22, -0.03, -0.05), "snap"), (5, spin(b, 150), hips(0.17, 0.0, 0.0), "snap"),
            (8, spin(over, 330), hips(0.02, 0.06, 0.0), "strike"), (12, spin(hit, 360), hips(0.42, 0.22, 0.02)),
            (17, spin(merge(hit, body(21, lean=47, hips=0.55, curl=15)), 360), hips(0.43, 0.22, 0.02)),
            (22, spin(merge(hit, body(20, lean=44, hips=0.55, curl=10, nod=-8)), 360), hips(0.41, 0.21, 0.02)),
            (30, spin(merge(plant((0.25, 0.40, 6), (0.28, -0.24, 40, 0.2)), body(-20, lean=26, side=-6, hips=0.6),
                            swing(at(0.75, 1.30, 0.62, "r"), at(0.26, 0.42, 0.92, "r"))), 360), hips(0.22, 0.03, -0.05)),
            (38, spin(GUARD, 360), GUARD_DOWN)]
    return _clip(arm, "attack_4", 38, keys, markers={"fire": 12}, jolts=[(12, 1.3)])


# Three Tolls (25 §3.7): one long peal in three blows, each let go from where the last one ended.
SWEPT = merge(plant((0.30, 0.30, 30), (0.28, -0.22, 6, 1.0)), body(74, lean=26, side=10, hips=0.6, curl=4, look=16),
              swing(at(1.30, 0.20, 0.62, "l"), at(0.34, 0.42, 0.98, "l"), pole=(1.0, -0.6, -0.4), r_pole=(0.2, 0.6, -1.0)))


def q(arm):
    # The sweep (`fire` 7): hips first, the head flat behind them in a half circle at the knee,
    # as wide as his arms will go; it ends hanging off his left side, ready to come back.
    wind = merge(plant((0.28, 0.20, 0, 0.5), (0.31, -0.20, 55)), body(-86, lean=22, side=-8, hips=0.55, look=-4),
                 swing(at(0.95, -0.95, 0.66, "r"), at(0.44, 0.00, 1.04, "r")), via("r", 1.0, 0.25, -0.1))
    hit = merge(plant((0.32, 0.36, 24), (0.29, -0.22, 20, 0.8)), body(24, lean=26, side=5, hips=0.7, look=4),
                swing(at(0.12, 1.70, 0.60, "l"), at(0.02, 0.60, 0.98, "r"), pole=(1.0, -0.1, -0.5)))
    keys = [(0, GUARD, GUARD_DOWN), (3, wind, hips(0.27, -0.09, -0.10), "strike"), (7, hit, hips(0.31, 0.12, 0.05), "snap"),
            (10, SWEPT, hips(0.30, 0.12, 0.09), "settle"), (18, merge(SWEPT, body(80, lean=24, side=9, hips=0.6, look=20)), hips(0.27, 0.10, 0.10)), (32, GUARD, GUARD_DOWN)]
    return _clip(arm, "q", 32, keys, markers={"fire": 7}, jolts=[(7, 0.4)])


def q2(arm):
    # The reach (`fire` 8): the head swings in off his left hip and is rammed straight out along
    # the haft like a battering ram, a long step under it, both arms at full length.
    load = merge(plant((0.28, 0.12, 0), (0.29, -0.26, 45, 0.3)), body(38, lean=24, side=4, hips=0.6, look=2),
                 swing(at(0.30, 0.95, 0.88, "l"), at(0.20, -0.18, 0.92, "r"), pole=(1.0, -0.5, -0.2), r_pole=(0.8, -0.8, -0.1)))
    ram = merge(plant((0.26, 0.74, 6), (0.27, -0.38, 24, 1.0)), body(-34, lean=36, side=0, hips=0.6, curl=4, nod=-4),
                swing(at(0.02, 2.10, 0.92, "r"), at(0.02, 0.82, 1.00, "r"), pole=(0.9, 0.0, -0.6)))
    keys = [(0, SWEPT, hips(0.28, 0.10, 0.09)), (4, load, hips(0.27, -0.10, 0.02), "strike"), (8, ram, hips(0.40, 0.30)), (12, merge(ram, body(-37, lean=38, hips=0.6, curl=6, nod=-4)), hips(0.41, 0.30)),
            (18, merge(ram, body(-30, lean=32, hips=0.6, nod=-4)), hips(0.36, 0.26)), (32, GUARD, GUARD_DOWN)]
    return _clip(arm, "q2", 32, keys, markers={"fire": 8}, jolts=[(8, 0.7)])


def q3(arm):
    # The overhead (`fire` 18): the head falls back past his heels, he climbs under it onto his
    # toes and hangs there a breath, and it comes down with all of him.
    fall = merge(plant((0.26, 0.24, 10, 0.4), (0.30, -0.22, 45)), body(-54, lean=16, side=-10, hips=0.6),
                 swing(at(0.70, -0.92, 0.55, "r"), at(0.36, 0.08, 1.00, "r")))
    high = merge(plant((0.25, 0.30, 8, 0.9), (0.28, -0.16, 30, 0.8)), body(-14, lean=-13, hips=0.7, curl=-12, nod=-12),
                 swing(at(0.12, -0.60, 2.85, "r"), at(0.08, 0.06, 2.02, "r"), pole=(0.8, 0.9, 0.2), r_pole=(0.8, 0.8, 0.2)))
    cock = merge(high, body(-18, lean=-17, hips=0.7, curl=-16, nod=-8),
                 swing(at(0.14, -1.05, 2.10, "r"), at(0.08, 0.00, 1.98, "r"), pole=(0.8, 0.9, 0.1), r_pole=(0.8, 0.8, 0.2)), via("r", 0.0, 0.3, 1.0))
    hit = merge(plant((0.31, 0.56, 12), (0.30, -0.32, 30, 0.9)), body(12, lean=45, hips=0.5, curl=13, nod=-4),
                swing(at(0.0, 1.70, 0.19, "r"), at(0.0, 0.68, 0.64, "r"), pole=(1.0, 0.0, -0.2)))
    keys = [(0, GUARD, GUARD_DOWN), (6, fall, hips(0.30, -0.10, -0.08)), (11, high, hips(-0.05, 0.04)), (14, cock, hips(-0.03, 0.06), "strike"),
            (18, hit, hips(0.45, 0.24)), (24, merge(hit, body(14, lean=49, hips=0.5, curl=17)), hips(0.47, 0.24)), (29, hit, hips(0.44, 0.22)),
            (35, merge(plant((0.26, 0.34, 10), (0.29, -0.22, 38, 0.2)), body(-20, lean=28, side=-6, hips=0.6), swing(at(0.75, 1.30, 0.62, "r"), at(0.26, 0.42, 0.92, "r"))), hips(0.22, 0.04, -0.04)),
            (43, GUARD, GUARD_DOWN)]
    return _clip(arm, "q3", 43, keys, markers={"fire": 18}, jolts=[(18, 1.4)])


# Counter-Toll: the maul upright before him, head up, both arms braced behind the haft.
HELD = merge(maul(at(0.10, 0.52, 2.30, "r"), at(0.10, 0.50, 0.85, "r"), left=0.42, pole=(1.0, 0.2, -0.5)), body(-10, lean=10, hips=0.4, curl=6, nod=6))


def w(arm):
    # Up it comes and there it stays, hanging still like a bell nobody has struck yet: held for
    # as long as the guard is (27 frames), over the legs, so he can walk behind it.
    lift = merge(maul(at(0.22, 0.60, 1.60, "r"), at(0.14, 0.34, 0.75, "r"), left=0.2, pole=(1.0, 0.1, -0.6)), body(-20, lean=14, hips=0.4))
    swayed = merge(HELD, body(-7, lean=8, side=2, hips=0.4, curl=5, nod=6), sym("clavicle", 0, -4, 0))
    keys = [(0, lift, None), (1, lift, None, "snap"), (4, HELD, None, "settle"), (15, swayed, None), (28, HELD, None), (36, GUARD, None)]
    return _clip(arm, "w", 36, keys, layer="upper", markers={"fire": 1})


def w2(arm):
    # The answer: he lets the haft slide through his hands and the pommel strikes the ground; the
    # whole maul rings and shakes him.
    up = merge(plant((0.30, 0.14, 25), (0.30, -0.12, 25)), HELD)
    down = merge(plant((0.32, 0.16, 28), (0.32, -0.14, 28)), body(0, lean=20, hips=0.4, curl=12, nod=-4),
                 maul(at(0.06, 0.60, 1.72, "r"), at(0.06, 0.58, 0.30, "r"), left=0.40, pole=(1.0, 0.1, -0.3)))
    keys = [(0, up, hips(0.06), "strike"), (3, down, hips(0.34)), (7, merge(down, body(0, lean=23, hips=0.4, curl=15, nod=-4)), hips(0.36)), (14, down, hips(0.31)), (26, GUARD, GUARD_DOWN)]
    return _clip(arm, "w2", 26, keys, markers={"fire": 3}, jolts=[(3, 1.4)])


def e_start(arm):
    # Lunge: sits deep over his back leg with the maul dragged behind, then the legs fire.
    coil = merge(plant((0.26, 0.26, 4, 0.5), (0.28, -0.24, 30)), body(-46, lean=34, side=-6, hips=0.6),
                 swing(at(0.75, -0.85, 0.34, "r"), at(0.34, 0.10, 0.86, "r")))
    launch = merge(swing(at(0.35, -0.95, 1.55, "r"), at(0.18, 0.08, 1.72, "r"), pole=(0.8, 0.8, 0.1), r_pole=(1.0, 0.5, 0.0)), body(-24, lean=20, hips=0.5),
                   {"thigh_l": (-46, 0, 0), "thigh_r": (26, 0, 0), "calf_l": (60, 0, 0), "calf_r": (14, 0, 0), "foot_l": (10, 0, 0), "foot_r": (34, 0, 0)})
    return _clip(arm, "e_start", 6, [(0, coil, hips(0.36, -0.08, -0.05), "snap"), (6, launch, hips(-0.08, 0.10))], markers={"fire": 3})


def e_travel(arm):
    # Airborne, back arched like a drawn bow, the maul hanging behind him.
    air = merge(swing(at(0.22, -1.00, 1.72, "r"), at(0.12, -0.02, 1.90, "r"), pole=(0.8, 0.9, 0.1), r_pole=(0.9, 0.7, 0.2)),
                body(-18, lean=-6, hips=0.5, curl=-12),
                {"thigh_l": (-64, -6, 0), "thigh_r": (-8, 6, 0), "calf_l": (82, 0, 0), "calf_r": (78, 0, 0), "foot_l": (12, 0, 0), "foot_r": (26, 0, 0)})
    keys = [(0, air, hips(-0.10)), (6, merge(air, body(-20, lean=-8, hips=0.5, curl=-16)), hips(-0.14))]
    return _clip(arm, "e_travel", 12, keys, loop=True)


def e_land(arm):
    # Maul first: the head hits with his whole weight behind it, he folds over it, then rises.
    land = merge(plant((0.29, 0.48, 10), (0.29, -0.26, 32, 0.9)), body(14, lean=42, hips=0.55, curl=10, nod=-6),
                 swing(at(0.02, 1.58, 0.19, "r"), at(0.02, 0.58, 0.66, "r"), pole=(1.0, 0.0, -0.3)))
    keys = [(0, land, hips(0.38, 0.18, 0.02), "settle"), (4, merge(land, body(17, lean=46, hips=0.55, curl=14)), hips(0.42, 0.19, 0.02)),
            (14, GUARD, GUARD_DOWN)]
    return _clip(arm, "e_land", 14, keys, jolts=[(0, 1.2)])


def r(arm):
    # The Great Bell: he heaves it up over his head on straight legs, both hands, and it grows
    # there; the weight of it bends him, he takes it, and it comes down onto his shoulder.
    lift = merge(plant((0.28, 0.16, 14), (0.30, -0.14, 30)), body(-24, lean=28, hips=0.5, curl=8),
                 swing(at(0.30, 0.95, 0.40, "r"), at(0.14, 0.40, 0.88, "r")))
    high = merge(plant((0.30, 0.14, 20), (0.30, -0.12, 24)), body(0, lean=-10, hips=0.5, curl=-14, nod=-18),
                 maul(at(0.06, 0.10, 3.15, "r"), at(0.06, 0.14, 1.70, "r"), left=0.34, pole=(1.0, 0.4, 0.2)))
    heavy = merge(high, plant((0.34, 0.16, 26), (0.34, -0.14, 28)), body(0, lean=-4, hips=0.5, curl=-8, nod=-10))
    keys = [(0, GUARD, GUARD_DOWN), (3, lift, hips(0.30), "strike"), (8, high, hips(-0.02), "settle"), (13, heavy, hips(0.17)), (22, merge(high, body(0, lean=-7, hips=0.5, curl=-11, nod=-14)), hips(0.06)),
            (36, GUARD, GUARD_DOWN)]
    return _clip(arm, "r", 36, keys, markers={"fire": 8}, jolts=[(13, 0.8)])


def r2(arm):
    # Knell (`fire` 15): the great bell. The maul is let fall behind, swung up on the legs until he hangs
    # from it on his toes, a breath of nothing, then everything he weighs goes down with it. He
    # stays folded over the haft, heaving, before he can pull it out.
    st = plant((0.28, 0.20, 12), (0.30, -0.20, 36))
    fall = merge(plant((0.28, 0.20, 10, 0.4), (0.30, -0.20, 45)), body(-56, lean=16, side=-10, hips=0.6),
                 swing(at(0.70, -0.90, 0.50, "r"), at(0.36, 0.08, 0.98, "r")))
    high = merge(plant((0.26, 0.22, 8, 0.9), (0.28, -0.16, 30, 0.9)), body(-10, lean=-14, hips=0.7, curl=-12, nod=-16),
                 swing(at(0.10, -0.42, 2.95, "r"), at(0.08, 0.10, 2.02, "r"), pole=(0.8, 0.9, 0.2), r_pole=(0.8, 0.8, 0.2)))
    cock = merge(high, body(-14, lean=-18, hips=0.7, curl=-18, nod=-10),
                 swing(at(0.12, -1.05, 2.05, "r"), at(0.08, 0.00, 1.98, "r"), pole=(0.8, 0.9, 0.1), r_pole=(0.8, 0.8, 0.2)), via("r", 0.0, 0.3, 1.0))
    hit = merge(plant((0.31, 0.46, 14), (0.31, -0.32, 30, 0.9)), body(8, lean=46, hips=0.5, curl=14, nod=-4),
                swing(at(0.0, 1.66, 0.19, "r"), at(0.0, 0.64, 0.62, "r"), pole=(1.0, 0.0, -0.2)))
    heave = merge(hit, body(6, lean=40, hips=0.5, curl=4, nod=-14), sym("clavicle", 0, -8, 0))
    keys = [(0, GUARD, GUARD_DOWN), (4, fall, hips(0.30, -0.10, -0.08)), (9, high, hips(-0.05, 0.02)), (11, cock, hips(-0.03, 0.05), "strike"),
            (15, hit, hips(0.46, 0.22)), (20, merge(hit, body(8, lean=50, hips=0.5, curl=18)), hips(0.48, 0.22)),
            (27, heave, hips(0.42, 0.20)), (33, merge(hit, body(6, lean=45, hips=0.5, curl=11)), hips(0.44, 0.20)),
            (39, merge(st, body(-20, lean=30, side=-6, hips=0.6), swing(at(0.75, 1.30, 0.62, "r"), at(0.26, 0.42, 0.92, "r"))), hips(0.22, 0.03, -0.04)),
            (48, GUARD, GUARD_DOWN)]
    return _clip(arm, "r2", 48, keys, markers={"fire": 15}, jolts=[(15, 1.6)])


# Recall: kneeling, the maul upright and head down in front of him, both hands on the pommel.
KNEEL = merge({"ik_foot_l": ik(at(0.20, 0.32, ANKLE, "l")), "thigh_r": (8, 0, 0), "calf_r": (100, 0, 0), "foot_r": (40, 0, 0)},
              maul(at(0.05, 0.62, 0.19, "r"), at(0.05, 0.62, 1.2, "r"), left=-0.16, pole=(1.0, -0.3, -0.5)),
              {"spine_01": (10, 0, 0), "head": (16, 0, 0)})


def recall(arm):
    breathe = merge(KNEEL, sym("clavicle", 0, -5, 0), {"spine_01": (6, 0, 0), "head": (12, 0, 0)})
    keys = [(0, LEAN, None), (15, KNEEL, {"pelvis": (0, 0.06, -0.50)}), (45, breathe, {"pelvis": (0, 0.06, -0.49)}),
            (75, KNEEL, {"pelvis": (0, 0.06, -0.50)}), (90, LEAN, None)]
    return _clip(arm, "recall", 90, keys, markers={"loop_in": 15, "loop_out": 75})


def death(arm):
    # A blow staggers him back, he drops to his knees with the maul's head hitting the ground
    # beside him, then pitches forward onto his face.
    stagger = merge(feet((0.22, -0.05), (0.22, -0.30)), maul(at(0.55, 0.3, 1.6, "r"), at(0.2, 0.1, 1.15, "r"), left=None),
                    arm_l(0.5, 0.2, 0.0, 0.5, 0.4, 0.2), {"spine_01": (-14, 0, 0), "head": (-26, 0, 0)})
    knees = merge({"thigh_l": (0, 0, 0), "thigh_r": (0, 0, 0), "calf_l": (100, 0, 0), "calf_r": (100, 0, 0), "foot_l": (40, 0, 0), "foot_r": (40, 0, 0)},
                  maul(at(0.7, 0.5, 0.19, "r"), at(0.3, 0.2, 0.75, "r"), left=None), arm_l(0.25, 0.4, -0.9, 0.2, 0.5, -0.8),
                  {"spine_01": (20, 0, 0), "head": (22, 0, 0)})
    fall = merge({"thigh_l": (-12, 0, 0), "thigh_r": (-8, 0, 0), "calf_l": (24, 0, 0), "calf_r": (18, 0, 0)},
                 {"upperarm_r": clips.aim(0.7, 0.6, 0.1, "r"), "forearm_r": clips.aim(0.8, 0.5, 0.0, "r"), "hand_r": clips.aim(0.9, 0.3, 0.0, "r")},
                 arm_l(0.6, 0.8, 0.1, 0.5, 0.9, 0.0), {"pelvis": (84, 0, 0), "head": (-30, 0, 10)})
    keys = [(0, LEAN, None), (6, stagger, {"pelvis": (0, 0.08, 0)}, "settle"), (15, knees, {"pelvis": (0, 0, -0.52)}, "snap"),
            (19, merge(knees, {"spine_01": (28, 0, 0)}), {"pelvis": (0, 0, -0.53)}), (27, fall, {"pelvis": (0, -0.62, -0.82)}, "snap"),
            (30, merge(fall, {"head": (-22, 0, 10)}), {"pelvis": (0, -0.62, -0.84)}), (36, fall, {"pelvis": (0, -0.62, -0.84)})]
    return _clip(arm, "death", 36, keys)


def respawn(arm):
    low = merge(feet((0.24, 0.12), (0.24, -0.16)), slam(REST_HEAD, at(0.08, 0.32, 0.8, "r")), {"spine_01": (26, 0, 0), "head": (-10, 0, 0)})
    keys = [(0, low, {"pelvis": (0, 0, -0.34)}, "settle"), (12, merge(LEAN, sym("clavicle", 0, -6, 0)), {"pelvis": (0, 0, -0.04)}),
            (26, LEAN, None)]
    return _clip(arm, "respawn", 26, keys)


def select(arm):
    # Hoists the maul overhead in both hands and roars, then brings it down head first: it
    # lands with a thud and stays.
    up = merge(feet((0.24, 0.1), (0.24, -0.12)), overhead(hands_up=2.2, back=0.05, head_back=0.2, head_up=3.0),
               {"spine_02": (-10, 0, 0), "head": (-26, 0, 0)})
    keys = [(0, LEAN, None), (12, up, {"pelvis": (0, 0, 0.03)}), (26, merge(up, {"head": (-34, 0, 0)}), {"pelvis": (0, 0, 0.03)}, "whip"),
            (31, merge(LEAN, {"spine_01": (14, 0, -4)}), {"pelvis": (0, 0, -0.08)}), (40, merge(LEAN, {"spine_01": (12, 0, -4)}), {"pelvis": (0, 0, -0.07)}),
            (52, merge(LEAN, {"head": (-8, 0, -10)}), None)]
    return _clip(arm, "select", 52, keys)


ONE_HAND = merge(feet(), maul(REST_HEAD, at(0.05, 0.30, 1.45, "r"), left=None), {"spine_01": (7, 0, -4), "head": (-8, 0, 6)})


def emote_taunt(arm):
    # Leaning on the maul, he beckons with his free hand.
    out = merge(ONE_HAND, arm_l(0.2, 1, 0.0, 0.1, 1, 0.1))
    curl = merge(ONE_HAND, arm_l(0.2, 1, 0.0, 0.1, 0.4, 0.9))
    keys = [(0, LEAN, None), (8, out, None), (13, curl, None, "snap"), (18, out, None), (23, curl, None, "snap"), (28, out, None), (40, LEAN, None)]
    return _clip(arm, "emote_taunt", 40, keys)


def emote_joke(arm):
    # Flexes his free arm, twice, and admires it.
    flex = merge(ONE_HAND, arm_l(1, 0.1, 0.05, 0.05, 0.1, 1), {"head": (4, 0, 25)})
    keys = [(0, LEAN, None), (10, flex, None), (15, merge(flex, sym("clavicle", 0, -8, 0)), None, "snap"), (20, flex, None),
            (25, merge(flex, sym("clavicle", 0, -8, 0)), None, "snap"), (38, merge(flex, {"head": (10, 0, 35)}), None), (50, LEAN, None)]
    return _clip(arm, "emote_joke", 50, keys)


def emote_laugh(arm):
    belly = arm_l(0.15, 0.3, -0.9, -0.7, 0.6, 0.2)
    keys = [(0, LEAN, None)]
    for i in range(1, 9):
        s = 1.0 if i % 2 else 0.5
        keys.append((4 * i, merge(ONE_HAND, belly, {"spine_01": (-8 * s, 0, 0), "head": (-22 * s, 0, 0)}, sym("clavicle", 0, -4 * s, 0)),
                     {"pelvis": (0, 0, -0.01 * s)}))
    keys.append((44, LEAN, None))
    return _clip(arm, "emote_laugh", 44, keys)


def emote_dance(arm):
    # A heavy stomping two-step with the maul held high: each stomp lands hard.
    up = overhead(hands_up=2.15, back=0.05, head_back=0.0, head_up=2.9)
    a = merge(up, {"ik_foot_l": ik(at(0.24, 0.1, 0.35, "l")), "ik_foot_r": ik(at(0.24, -0.05, ANKLE, "r")), "spine_01": (0, -6, 0)})
    land = merge(up, feet((0.26, 0.08), (0.24, -0.05)), {"spine_01": (6, 0, 0)})
    b = merge(up, {"ik_foot_l": ik(at(0.26, 0.08, ANKLE, "l")), "ik_foot_r": ik(at(0.24, -0.05, 0.35, "r")), "spine_01": (0, 6, 0)})
    keys = [(0, a, {"pelvis": (0.04, 0, 0.02)}, "whip"), (10, land, {"pelvis": (0, 0, -0.08)}), (24, b, {"pelvis": (-0.04, 0, 0.02)}, "whip"),
            (34, land, {"pelvis": (0, 0, -0.08)})]
    return _clip(arm, "emote_dance", 48, keys, loop=True)


OWN = [idle, idle_fidget_1, idle_fidget_2, idle_ready, walk, run, run_fast, attack_1, attack_2, attack_3, attack_4, q, q2, q3, w, w2, e_start, e_travel,
       e_land, r, r2, recall, death, respawn, select, emote_taunt, emote_joke, emote_laugh, emote_dance]


def build(only=None):
    return champion.build("rook", SHAPE, parts, OWN, 2.0, only=only)


if __name__ == "__main__":
    champion.main(build)
