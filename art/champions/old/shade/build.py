# SPDX-License-Identifier: AGPL-3.0-or-later
"""Shade (rebuilt for 14): the generator for his model and clips.

    blender -b --python art/champions/old/shade/build.py -- --out art/champions/old/shade/shade.blend

A blade (14 §5): a lean assassin, always hunched forward, under a tall pointed hood with violet
eyes burning out of a mask, a long scarf streaming behind him on an `extra_scarf` chain, and two
long curved knives held reversed along his forearms. His signature is violet (14 §4).

Weight (14 §3): a sneaking run, low and leaning, blades trailing; slashes coil, cock and cut in
a frame, the cut held; each of his three dashes ends in a strike or a skid that holds. Feet
planted by IK.
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

from mathutils import Vector  # noqa: E402

from mftr_blender import champion, clips, rig  # noqa: E402
from mftr_blender.champion import arm, feet, spin  # noqa: E402
from mftr_blender.clips import at, merge, sym  # noqa: E402
from mftr_blender.library import _clip, gait  # noqa: E402
from mftr_blender.mesh import box_part, path_part  # noqa: E402
from mftr_blender import combat  # noqa: E402
from mftr_blender.combat import body, hips, plant  # noqa: E402

BLACK = (0.06, 0.055, 0.09)
INDIGO = (0.12, 0.09, 0.20)
VIOLET_CLOTH = (0.26, 0.10, 0.38)
WRAP = (0.24, 0.21, 0.28)
STEEL = (0.42, 0.44, 0.50)
STEEL_DARK = (0.20, 0.21, 0.25)
LEATHER = (0.18, 0.12, 0.10)
VIOLET = (0.78, 0.36, 1.0)
ACCENT = (0.18, 0.52, 0.95)

# Lean (14 §2.2): narrow, long arms, big hands; slightly shorter than standard.
SHAPE = {"heights": [(0.0, 0.0), (2.15, 2.15)], "x": 0.98, "y": 0.95, "scale": 0.95, "shoulder": 0.03, "arm": 1.08, "hand": 1.35}
rig.use_shape(SHAPE)
SCARF = [rig.shaped(p) for p in [(0, 0.10, 1.56), (0, 0.20, 1.32), (0, 0.27, 1.06), (0, 0.32, 0.78)]]


def sp(p):
    return rig.shaped(p)


# --- Mesh -----------------------------------------------------------------------------------

def _center():
    return [
        ("pelvis", sp((0, 0, 0.92)), sp((0, 0, 1.12)), 12, [(0, .13, .10), (.5, .155, .11), (1, .145, .105)], "cloth", BLACK),
        ("pelvis", sp((0, 0, 1.04)), sp((0, 0, 1.10)), 8, [(0, .155, .112), (1, .15, .108)], "accent", ACCENT),
        # Long cloth flaps front and back, violet, split at the hips.
        box_part("pelvis", sp((0, -0.11, 0.80)), (0.20, 0.025, 0.42), "cloth", VIOLET_CLOTH, rot=(-8, 0, 0), taper=1.3),
        box_part("pelvis", sp((0, 0.11, 0.78)), (0.22, 0.025, 0.46), "cloth", INDIGO, rot=(10, 0, 0), taper=1.3),
        ("spine_01", sp((0, 0, 1.10)), sp((0, 0, 1.28)), 12, [(0, .12, .09), (1, .125, .092)], "cloth", WRAP),
        ("spine_02", sp((0, 0, 1.26)), sp((0, 0, 1.42)), 12, [(0, .13, .095), (1, .15, .105)], "cloth", INDIGO),
        ("chest", sp((0, 0, 1.40)), sp((0, 0, 1.60)), 12, [(0, .155, .108), (.6, .16, .11), (1, .09, .075)], "cloth", INDIGO),
        box_part("pelvis", sp((0.13, -0.08, 1.01)), (0.07, 0.06, 0.09), "cloth", LEATHER, rot=(0, 0, 25), bevel=0.25),
        box_part("pelvis", sp((-0.14, -0.06, 1.01)), (0.07, 0.06, 0.09), "cloth", LEATHER, rot=(0, 0, -25), bevel=0.25),
        box_part("pelvis", sp((0.0, 0.13, 1.03)), (0.10, 0.05, 0.08), "cloth", LEATHER, bevel=0.25),
        # Two spare blades sheathed crossed on his back, hilts over the shoulders.
        box_part("spine_02", sp((0, 0.14, 1.36)), (0.05, 0.03, 0.50), "cloth", LEATHER, rot=(0, 30, 0), bevel=0.3),
        box_part("spine_02", sp((0, 0.15, 1.36)), (0.05, 0.03, 0.50), "cloth", LEATHER, rot=(0, -30, 0), bevel=0.3),
        path_part("spine_02", [sp((0.13, 0.15, 1.58)), sp((0.17, 0.16, 1.68))], 6, [(.02, .02), (.02, .02)], "metal", STEEL_DARK),
        path_part("spine_02", [sp((-0.13, 0.16, 1.58)), sp((-0.17, 0.17, 1.68))], 6, [(.02, .02), (.02, .02)], "metal", STEEL_DARK),
        # Crossed straps with throwing knives.
        box_part("chest", sp((0, -0.115, 1.38)), (0.05, 0.025, 0.42), "cloth", LEATHER, rot=(0, 34, 0)),
        box_part("chest", sp((0, -0.118, 1.38)), (0.05, 0.025, 0.42), "cloth", LEATHER, rot=(0, -34, 0)),
        box_part("chest", sp((0.07, -0.13, 1.45)), (0.022, 0.012, 0.10), "metal", STEEL, rot=(0, 34, 0)),
        box_part("chest", sp((-0.07, -0.13, 1.45)), (0.022, 0.012, 0.10), "metal", STEEL, rot=(0, -34, 0)),
        ("neck", sp((0, 0, 1.55)), sp((0, -0.01, 1.66)), 8, [(0, .055, .055), (1, .05, .05)], "cloth", BLACK),
        # The scarf: wound round his neck, its tail on the chain.
        ("chest", sp((0, 0.0, 1.53)), sp((0, -0.005, 1.62)), 8, [(0, .12, .11), (1, .10, .095)], "cloth", VIOLET_CLOTH),
        ("extra_scarf_1", SCARF[0], SCARF[1], 8, [(0, .075, .016), (1, .08, .016)], "cloth", VIOLET_CLOTH),
        ("extra_scarf_2", SCARF[1], SCARF[2], 8, [(0, .08, .016), (1, .08, .015)], "cloth", VIOLET_CLOTH),
        ("extra_scarf_3", SCARF[2], SCARF[3], 8, [(0, .08, .015), (.8, .075, .014), (1, .03, .012)], "cloth", VIOLET_CLOTH),
        ("extra_scarf_3", (SCARF[3][0], SCARF[3][1] + 0.004, SCARF[3][2] + 0.05), (SCARF[3][0], SCARF[3][1] + 0.005, SCARF[3][2] - 0.02), 4,
         [(0, .065, .02), (1, .02, .018)], "emissive", VIOLET),
        # A slung belt of throwing knives across his hips.
        path_part("pelvis", [sp((0.17, -0.02, 1.04)), sp((0.10, -0.13, 0.98)), sp((0.0, -0.15, 0.95)), sp((-0.10, -0.13, 0.94)),
                             sp((-0.17, -0.02, 0.96)), sp((-0.12, 0.12, 0.99)), sp((0.0, 0.14, 1.01)), sp((0.12, 0.12, 1.03)),
                             sp((0.17, -0.02, 1.04))], 6, [(.02, .012)] * 9, "cloth", LEATHER),
        *[box_part("pelvis", sp((x, -0.155, 0.92 + 0.05 * abs(x))), (0.018, 0.012, 0.12), "metal", STEEL, rot=(0, x * 80, 0)) for x in (-0.09, -0.05, 0.04, 0.08)],
        # Leather plates over his chest, tattered strips at his back.
        box_part("chest", sp((0.07, -0.10, 1.47)), (0.11, 0.04, 0.12), "cloth", LEATHER, rot=(0, -8, 0), bevel=0.3),
        box_part("chest", sp((-0.07, -0.10, 1.47)), (0.11, 0.04, 0.12), "cloth", LEATHER, rot=(0, 8, 0), bevel=0.3),
        box_part("spine_01", sp((0, -0.10, 1.20)), (0.16, 0.04, 0.08), "cloth", LEATHER, bevel=0.3),
        *[box_part("pelvis", sp((x, 0.12, 0.70 - abs(x))), (0.06, 0.02, 0.36 - abs(x)), "cloth", VIOLET_CLOTH, rot=(12, 0, x * 60), taper=0.6)
          for x in (-0.10, -0.03, 0.05, 0.12)],
        # A wrapped cloth pauldron on his left shoulder.
        path_part("clavicle_l", [("clavicle_l", 0.5, (0, 0, 0.05)), ("clavicle_l", 1.0, (0.03, 0, 0.08)),
                                 ("clavicle_l", 1.0, (0.11, 0, 0.03)), ("clavicle_l", 1.0, (0.13, 0, -0.05))],
                  8, [(.09, .035), (.11, .05), (.11, .05), (.09, .03)], "cloth", WRAP, ref=(0, 1, 0)),
        # A spiked steel guard on his right shoulder only.
        path_part("clavicle_r", [("clavicle_r", 0.5, (0, 0, 0.06)), ("clavicle_r", 1.0, (-0.03, 0, 0.09)),
                                 ("clavicle_r", 1.0, (-0.12, 0, 0.04)), ("clavicle_r", 1.0, (-0.14, 0, -0.05))],
                  6, [(.10, .035), (.12, .05), (.12, .05), (.10, .03)], "metal", STEEL_DARK, ref=(0, 1, 0)),
        path_part("clavicle_r", [("clavicle_r", 1.0, (-0.06, 0, 0.12)), ("clavicle_r", 1.0, (-0.10, 0.04, 0.26)), ("clavicle_r", 1.0, (-0.11, 0.05, 0.31))],
                  4, [(.04, .03), (.02, .015), (0, 0)], "metal", STEEL),
    ]


def _head():
    hb = "head"
    hood_tip = sp((0, 0.24, 2.02))
    return [
        # A small masked head inside a tall pointed hood that sweeps back into a point.
        box_part(hb, sp((0, -0.02, 1.72)), (0.17, 0.19, 0.21), "cloth", BLACK, taper=0.85, bevel=0.3),
        box_part(hb, sp((-0.04, -0.115, 1.745)), (0.05, 0.02, 0.018), "emissive", VIOLET, rot=(0, 0, -8)),
        box_part(hb, sp((0.04, -0.115, 1.745)), (0.05, 0.02, 0.018), "emissive", VIOLET, rot=(0, 0, 8)),
        path_part(hb, [sp((0, 0.0, 1.60)), sp((0, 0.0, 1.66)), sp((0, 0.0, 1.72)), sp((0, 0.02, 1.79)), sp((0, 0.05, 1.86)),
                       sp((0, 0.10, 1.92)), sp((0, 0.16, 1.97)), hood_tip], 14,
                  [(.13, .14), (.145, .155), (.15, .16), (.145, .155), (.12, .13), (.085, .095), (.045, .05), (0, 0)], "cloth", INDIGO, ref=(1, 0, 0)),
        # The hood's rim, framing the mask, and an inner shadow layer.
        path_part(hb, [sp((0.10, -0.08, 1.64)), sp((0.11, -0.12, 1.76)), sp((0.06, -0.14, 1.86)), sp((0.0, -0.15, 1.89)),
                       sp((-0.06, -0.14, 1.86)), sp((-0.11, -0.12, 1.76)), sp((-0.10, -0.08, 1.64))], 6,
                  [(.02, .015)] * 7, "cloth", VIOLET_CLOTH),
        # The hood's face opening, a dark rim.
        box_part(hb, sp((0, -0.13, 1.77)), (0.24, 0.04, 0.05), "cloth", BLACK, rot=(-20, 0, 0)),
    ]


def _left():
    ua, fa, th, ca = "upperarm_l", "forearm_l", "thigh_l", "calf_l"
    return [
        (ua, (ua, 0), (ua, 1), 12, [(0, .06, .06), (1, .05, .05)], "cloth", INDIGO),
        (fa, (fa, 0), (fa, 1), 12, [(0, .05, .05), (1, .045, .045)], "cloth", WRAP),
        (fa, (fa, .35), (fa, .95), 12, [(0, .058, .058), (1, .052, .052)], "cloth", LEATHER),
        *champion.hand_parts("l", BLACK, "cloth", scale=1.35),
        (th, sp((0.10, 0, 1.02)), (th, 1), 12, [(0, .092, .09), (.5, .08, .08), (1, .06, .06)], "cloth", BLACK),
        (ca, (ca, 0), (ca, 1), 12, [(0, .062, .062), (.5, .056, .056), (1, .05, .05)], "cloth", WRAP),
        (ca, (ca, .55), (ca, .95), 12, [(0, .066, .066), (1, .058, .058)], "cloth", INDIGO),
        *[(ca, (ca, t), (ca, t + 0.05), 12, [(0, .068, .068), (1, .066, .066)], "cloth", WRAP) for t in (0.6, 0.72, 0.84)],
        *[(fa, (fa, t), (fa, t + 0.05), 12, [(0, .06, .06), (1, .058, .058)], "cloth", WRAP) for t in (0.08, 0.2)],
        *[(th, (th, t), (th, t + 0.05), 12, [(0, .088, .088), (1, .084, .084)], "cloth", WRAP) for t in (0.15, 0.8)],
        (ca, (ca, .93), (ca, 1.0), 12, [(0, .062, .062), (1, .062, .062)], "cloth", LEATHER),
        box_part("foot_l", ("foot_l", 0.45), (0.09, 0.16, 0.08), "cloth", BLACK, bevel=0.25),
        box_part(ca, (ca, 0.03, (0, -0.06, 0)), (0.09, 0.05, 0.10), "metal", STEEL_DARK, bevel=0.3),
        box_part(ca, (ca, 0.5, (0, -0.05, 0)), (0.07, 0.03, 0.22), "metal", STEEL_DARK, bevel=0.3),
        box_part(fa, (fa, 0.6, (0.03, -0.03, 0.02)), (0.05, 0.08, 0.20), "metal", STEEL_DARK, rot=(0, 30, 0), bevel=0.3),
        box_part(th, (th, 0.35, (0.06, -0.06, 0)), (0.07, 0.07, 0.10), "cloth", LEATHER, bevel=0.3),
        (th, (th, .52), (th, .60), 12, [(0, .088, .088), (1, .086, .086)], "cloth", LEATHER),
        box_part(th, (th, 0.56, (0.07, -0.05, 0.0)), (0.02, 0.015, 0.11), "metal", STEEL, rot=(0, 0, 0)),
        box_part(th, (th, 0.56, (0.085, -0.01, 0.0)), (0.02, 0.015, 0.11), "metal", STEEL, rot=(0, 0, 0)),
        box_part(th, (th, 0.56, (0.08, 0.03, 0.0)), (0.02, 0.015, 0.11), "metal", STEEL, rot=(0, 0, 0)),
        (fa, (fa, .90), (fa, 1.0), 12, [(0, .056, .056), (1, .056, .056)], "cloth", WRAP),
        (ua, (ua, .1), (ua, .2), 12, [(0, .066, .066), (1, .064, .064)], "cloth", WRAP),
        path_part("toe_l", [("toe_l", 0.0), ("toe_l", 0.8), ("toe_l", 1.4, (0, 0, 0.03))], 4, [(.045, .03), (.03, .02), (0, 0)], "cloth", BLACK),
    ]


def _knife(side):
    """A long curved hand blade held forward, punch-dagger style: it leaves the front of the fist
    past the knuckles and sweeps out to the thumb side, its edge glowing violet. (Held reversed
    along the forearm it read as a bracer.)"""
    hb = f"hand_{side}"
    h = Vector(next(b[2] for b in rig.bone_table() if b[0] == hb))
    t = Vector(next(b[3] for b in rig.bone_table() if b[0] == hb))
    axis = (t - h).normalized()
    out = Vector((1 if side == "l" else -1, 0, 0))
    out = (out - axis * out.dot(axis)).normalized()
    g = h + axis * 0.05

    def p(v):
        return tuple(v)

    # The grip runs across the fist; the guard sits over the knuckles; the blade goes on ahead.
    k = g + axis * 0.10
    spine = [k + axis * 0.02, k + axis * 0.16 + out * 0.03, k + axis * 0.34 + out * 0.08, k + axis * 0.48 + out * 0.12,
             k + axis * 0.56 + out * 0.10]
    return [
        path_part(hb, [p(g - axis * 0.02), p(g + axis * 0.04)], 6, [(.03, .03), (.03, .03)], "cloth", LEATHER),
        path_part(hb, [p(g - axis * 0.06), p(g - axis * 0.02)], 6, [(.012, .012), (.024, .024)], "emissive", VIOLET),
        path_part(hb, [p(k - axis * 0.02), p(k + axis * 0.02)], 6, [(.07, .022), (.07, .022)], "metal", STEEL_DARK, ref=tuple(out)),
        path_part(hb, [p(v) for v in spine], 8, [(.014, .05), (.012, .055), (.01, .045), (.008, .03), (0, 0)], "metal", STEEL, ref=tuple(out)),
        path_part(hb, [p(v + out * 0.045) for v in spine[1:]], 4, [(.006, .012), (.006, .012), (.005, .01), (0, 0)], "emissive", VIOLET, ref=tuple(out)),
    ]


def parts():
    return _center() + champion.mirrored(_left()) + _head() + _knife("l") + _knife("r")


# --- Poses ----------------------------------------------------------------------------------

def scarf(back=0.0, sway=0.0):
    return {"extra_scarf_1": (back * 0.5, sway * 0.5, 0), "extra_scarf_2": (back * 0.35, sway * 0.35, 0),
            "extra_scarf_3": (back * 0.3, sway * 0.3, 0)}


HUNCH = {"spine_01": (16, 0, 0), "spine_02": (8, 0, 0), "chest": (4, 0, 0), "head": (-20, 0, 0)}
STAND = feet((0.15, 0.10), (0.15, -0.10))
BLADES_LOW = merge(arm("l", 0.35, 0.25, -0.9, 0.15, 0.7, -0.6), arm("r", 0.35, 0.25, -0.9, 0.15, 0.7, -0.6))
IDLE = merge(STAND, HUNCH, BLADES_LOW, scarf(4))
# --- Combat style (24): the harvest. A silat knife-fighter's low, side-on game: he is never in
# front of his mark, he passes it. Every cut is an elbow first, a forearm after it and an edge a
# moment later; one hand always guards the throat while the other
# works; the hips sit down into each cut and the next one unwinds out of it.
def edge(side, el, tip, hand=None):
    """A folded cutting arm: the upper arm along `el`, the forearm along `tip`."""
    return arm(side, *el, *tip) if hand is None else merge(arm(side, *el, *tip), {f"hand_{side}": clips.aim(*hand, side=side)})


THROAT = {"l": edge("l", (0.25, 0.55, -0.6), (-0.55, 0.45, 0.75)), "r": edge("r", (0.25, 0.55, -0.6), (-0.55, 0.45, 0.75))}

CHAMBER = {"l": edge("l", (0.65, -0.55, -0.35), (-0.2, 0.75, -0.2)), "r": edge("r", (0.65, -0.55, -0.35), (-0.2, 0.75, -0.2))}

READY = merge(plant((0.15, 0.34, 4), (0.20, -0.28, 60, 0.35)), body(-32, lean=26, side=-3, hips=0.6, curl=10),
              edge("l", (0.30, 0.75, -0.45), (-0.25, 0.55, 0.75)), edge("r", (0.55, -0.15, -0.65), (-0.25, 0.80, 0.25)), scarf(8))
DOWN = hips(0.25, 0.0, -0.01)


def idle(armature):
    b = merge(IDLE, sym("clavicle", 0, -3, 0), {"head": (-24, 0, 8)}, scarf(6, 3))
    return _clip(armature, "idle", 64, [(0, IDLE, {"pelvis": (0, 0, -0.05)}), (32, b, {"pelvis": (0, 0, -0.04)})], loop=True)


def idle_fidget_1(armature):
    # Flips the right knife: a toss, a spin, a catch.
    up = merge(IDLE, arm("r", 0.4, 0.6, -0.2, 0.0, 0.5, 0.85), {"head": (-28, 0, -10)})
    keys = [(0, IDLE, None), (8, merge(up, arm("r", 0.4, 0.6, -0.4, 0.2, 0.7, 0.3)), None), (11, up, None, "snap"), (20, up, None),
            (23, merge(up, arm("r", 0.4, 0.6, -0.4, 0.2, 0.7, 0.3)), None, "snap"), (34, IDLE, None)]
    return _clip(armature, "idle_fidget_1", 34, keys)


def idle_fidget_2(armature):
    # Looks over his shoulder, still, then the other.
    keys = [(0, IDLE, None), (8, merge(IDLE, {"head": (-16, 0, 60), "spine_02": (8, 0, 12)}, scarf(4, -4)), None, "snap"),
            (24, merge(IDLE, {"head": (-16, 0, 62), "spine_02": (8, 0, 12)}), None), (30, merge(IDLE, {"head": (-16, 0, -60), "spine_02": (8, 0, -12)}, scarf(4, 4)), None, "snap"),
            (44, merge(IDLE, {"head": (-16, 0, -60)}), None), (54, IDLE, None)]
    return _clip(armature, "idle_fidget_2", 54, keys)


def idle_ready(armature):
    # A slow weave under a still head, the lead knife drawing small circles.
    keys = [(0, READY, DOWN),
            (14, merge(READY, body(-38, lean=29, side=3, hips=0.6, curl=12), edge("l", (0.38, 0.72, -0.35), (-0.15, 0.7, 0.62)), scarf(11, 4)), hips(0.285, 0.02, 0.03)),
            (30, merge(READY, body(-28, lean=25, side=-6, hips=0.6, curl=9), edge("l", (0.22, 0.75, -0.55), (-0.35, 0.45, 0.8)), scarf(9, -4)), hips(0.265, -0.02, -0.04))]
    return _clip(armature, "idle_ready", 46, keys, loop=True)


def _run_upper(trail):
    # The sneak (14 §3.6): arms swept back and low behind the hips (not up behind the back,
    # which read childish), blades trailing, the scarf streaming.
    def upper(p):
        c = math.cos(2 * math.pi * p)
        return merge(arm("l", 0.30, -0.55 - 0.1 * c, -0.78, 0.26, -0.70, -0.30), arm("r", 0.30, -0.55 + 0.1 * c, -0.78, 0.26, -0.70, -0.30),
                     {"head": (-34, 0, 0), "neck": (-8, 0, 0)}, scarf(trail + 8 * math.sin(4 * math.pi * p), 4 * math.sin(2 * math.pi * p)))
    return upper



def walk(armature):
    # A walk (heavy slows, and the moment a run comes to a stop): the run's body type, slower,
    # the weapon carried as in it, never hanging into the ground (14 §3.6).
    keys = gait(32, 0.90, contact=0.6, lift=0.10, bob=0.02, lean=16, twist=6, width=0.15, crouch=0.18, upper=_run_upper(25))
    return _clip(armature, "walk", 32, keys, loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=140.0)

def run(armature):
    keys = gait(20, 1.0, contact=0.42, lift=0.20, bob=0.035, lean=30, twist=7, width=0.17, crouch=0.26, upper=_run_upper(45))
    return _clip(armature, "run", 20, keys, loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=345.0)


def run_fast(armature):
    keys = gait(16, 0.98, contact=0.38, lift=0.24, bob=0.04, lean=36, twist=8, width=0.17, crouch=0.28, upper=_run_upper(55))
    return _clip(armature, "run_fast", 16, keys, loop=True, markers={"foot_l": 0, "foot_r": 8}, stride_speed=460.0)


def _slash(armature, name, side):
    """A reverse-grip slash (14 §3.1): coil the cutting arm across the body, cock, cut through in
    one frame on `fire` (sim: 10), the cut held out, then back to ready."""
    other = "r" if side == "l" else "l"
    turn = 1 if side == "r" else -1
    st = feet((0.20, 0.24), (0.20, -0.18))
    coil = merge(st, HUNCH, {"spine_01": (20, 0, 26 * turn), "spine_02": (8, 0, 14 * turn), "head": (-22, 0, -16 * turn)},
                 arm(side, -0.1, 0.6, 0.1, -0.6, 0.2, 0.5), arm(other, 0.4, 0.2, -0.7, 0.2, 0.6, -0.3), scarf(6, 4 * turn))
    cock = merge(coil, {"spine_01": (20, 0, 34 * turn)}, arm(side, -0.2, 0.4, 0.2, -0.7, 0.0, 0.5))
    cut = merge(feet((0.20, 0.36), (0.20, -0.20)), HUNCH, {"spine_01": (24, 0, -26 * turn), "spine_02": (10, 0, -16 * turn), "head": (-22, 0, 10 * turn)},
                arm(side, 0.8, 0.55, -0.1, 0.85, 0.2, -0.1), arm(other, 0.3, -0.4, -0.6, 0.2, -0.2, -0.5), scarf(12, -6 * turn))
    keys = [(0, READY, DOWN), (6, coil, {"pelvis": (0, 0.03, -0.15)}), (9, cock, {"pelvis": (0, 0.04, -0.16)}, "snap"),
            (10, cut, {"pelvis": (0, -0.08, -0.20)}), (15, merge(cut, {"spine_01": (26, 0, -30 * turn)}), {"pelvis": (0, -0.08, -0.21)}, "settle"),
            (24, READY, DOWN)]
    return _clip(armature, name, 24, keys, markers={"fire": 10})


def attack_1(armature):
    # The reaping elbow: he slips in on the front foot, the right elbow comes over like a hook
    # and the blade opens after it, right to left, finishing behind his own knee.
    wind = merge(plant((0.16, 0.30, 0, 0.3), (0.22, -0.26, 60)), body(-68, lean=22, side=-8, hips=0.6, curl=8, look=4), THROAT["l"],
                 edge("r", (0.75, -0.62, 0.15), (-0.35, 0.10, 0.90)), scarf(4, 6))
    hit = merge(plant((0.18, 0.58, 18), (0.18, -0.34, 30, 0.9)), body(30, lean=38, side=8, hips=0.65, curl=10, look=4),
                edge("r", (0.10, 0.95, -0.12), (0.12, 0.95, -0.25)), CHAMBER["l"], scarf(22, -10))
    through = merge(plant((0.18, 0.58, 24), (0.17, -0.32, 20, 1.0)), body(66, lean=44, side=14, hips=0.55, curl=14, look=16),
                    edge("r", (-0.55, 0.70, -0.45), (-0.80, 0.10, -0.60)), CHAMBER["l"], scarf(16, -14))
    keys = [(0, READY, DOWN), (5, wind, hips(0.22, -0.09, -0.06), "strike"), (10, hit, hips(0.40, 0.18, 0.05), "snap"), (12, through, hips(0.43, 0.20, 0.07), "settle"),
            (17, merge(through, body(70, lean=45, side=14, hips=0.55, curl=15, look=20), scarf(6, -4)), hips(0.42, 0.19, 0.07)), (26, READY, DOWN)]
    return _clip(armature, "attack_1", 26, keys, markers={"fire": 10})


def attack_2(armature):
    # The return: from the bottom of the first cut the left rises backhanded, elbow, forearm,
    # edge, and stands him up through the mark.
    wind = merge(plant((0.18, 0.44, 24), (0.20, -0.26, 30, 0.7)), body(58, lean=42, side=12, hips=0.55, curl=14, look=6), THROAT["r"],
                 edge("l", (0.05, 0.10, -0.95), (-0.70, -0.15, -0.60)), scarf(6, -6))
    hit = merge(plant((0.18, 0.40, 10, 0.4), (0.20, -0.04, 40)), body(-30, lean=14, side=-6, hips=0.65, curl=0, look=2),
                edge("l", (0.42, 0.90, 0.12), (0.45, 0.85, 0.30)), CHAMBER["r"], scarf(20, 12))
    through = merge(plant((0.18, 0.40, 0, 0.9), (0.20, -0.04, 50)), body(-68, lean=2, side=-10, hips=0.6, curl=-6, look=-8),
                    edge("l", (0.85, 0.30, 0.45), (0.70, -0.30, 0.65)), CHAMBER["r"], scarf(14, 16))
    keys = [(0, READY, DOWN), (5, wind, hips(0.42, 0.06, 0.07), "strike"), (10, hit, hips(0.17, 0.10, -0.03), "snap"), (12, through, hips(0.09, 0.08, -0.06), "settle"),
            (16, merge(through, scarf(6, 6)), hips(0.12, 0.06, -0.06)), (25, READY, DOWN)]
    return _clip(armature, "attack_2", 25, keys, markers={"fire": 10})


def attack_3(armature):
    # The scissor: both elbows flare like a mantis, both blades cross through one point.
    wind = merge(plant((0.17, 0.26, 0, 0.5), (0.20, -0.24, 40)), body(-10, lean=4, hips=0.6, curl=-14),
                 edge("l", (0.95, -0.35, 0.30), (-0.05, 0.30, 0.95)), edge("r", (0.95, -0.35, 0.30), (-0.05, 0.30, 0.95)), scarf(0))
    hit = merge(plant((0.18, 0.60, 6), (0.18, -0.34, 25, 1.0)), body(4, lean=44, hips=0.6, curl=16),
                edge("l", (0.02, 0.95, -0.28), (-0.62, 0.75, -0.30)), edge("r", (0.02, 0.95, -0.20), (-0.62, 0.75, -0.16)), scarf(26))
    rip = merge(plant((0.20, 0.56, 14), (0.20, -0.32, 35, 0.8)), body(2, lean=32, hips=0.6, curl=4),
                edge("l", (0.80, 0.10, -0.55), (0.55, -0.30, -0.65)), edge("r", (0.80, 0.10, -0.55), (0.55, -0.30, -0.65)), scarf(14, 4))
    keys = [(0, READY, DOWN), (5, wind, hips(0.13, -0.07), "strike"), (10, hit, hips(0.40, 0.20)), (12, merge(hit, scarf(18)), hips(0.41, 0.20), "snap"),
            (15, rip, hips(0.37, 0.17), "settle"), (18, merge(rip, scarf(8)), hips(0.36, 0.15)), (27, READY, DOWN)]
    return _clip(armature, "attack_3", 27, keys, markers={"fire": 10}, jolts=[(10, 0.3)])


def attack_4(armature):
    # The full harvest: he turns his back on them, low, and the blades come round one after the other.
    a = merge(plant((0.17, 0.20, 0), (0.20, -0.18, 40)), body(-36, lean=30, hips=0.6, curl=14, look=-20), THROAT["l"], THROAT["r"], scarf(10))
    b = merge(plant((0.18, 0.18, 10), (0.18, -0.14, 20, 0.6)), body(-30, lean=34, hips=0.6, curl=16, look=20), THROAT["l"],
              edge("r", (0.80, -0.50, -0.20), (0.05, -0.20, -0.75)), scarf(30, 12))
    hit = merge(plant((0.24, 0.42, 26), (0.20, -0.36, 26, 0.9)), body(24, lean=36, side=8, hips=0.6, curl=8),
                edge("r", (0.25, 0.92, -0.20), (0.35, 0.90, -0.20)), edge("l", (0.75, -0.45, -0.25), (0.55, -0.65, 0.05)), scarf(34, -14))
    out = merge(plant((0.24, 0.42, 34), (0.20, -0.34, 14, 1.0)), body(74, lean=34, side=10, hips=0.6, curl=8, look=20),
                edge("r", (-0.35, 0.80, -0.35), (-0.65, 0.50, -0.45)), edge("l", (0.85, -0.45, 0.05), (0.75, -0.55, 0.20)), scarf(20, -18))
    keys = [(0, READY, DOWN), (2, a, hips(0.32), "snap"), (5, spin(b, 175), hips(0.38), "snap"), (7, spin(b, 290), hips(0.40, 0.04), "strike"),
            (10, spin(hit, 360), hips(0.40, 0.12, 0.04), "snap"), (12, spin(out, 360), hips(0.42, 0.13, 0.06), "settle"),
            (18, spin(merge(out, scarf(6, -4)), 360), hips(0.40, 0.12, 0.06)), (29, spin(READY, 360), DOWN)]
    return _clip(armature, "attack_4", 29, keys, markers={"fire": 10})


# Fan of Blades: dropped onto his heels, the arms thrown out by the turn.
FAN = merge(plant((0.26, 0.10, 20), (0.26, -0.12, 20, 0.6)), body(0, lean=26, hips=0.5, curl=8),
            edge("l", (0.95, -0.15, -0.10), (0.92, 0.10, 0.02)), edge("r", (0.95, -0.15, -0.10), (0.92, 0.10, 0.02)), scarf(34, 10))


def w(armature):
    # Wound up small with both blades at his throat, then the hips snap and the arms are flung
    # out behind the turn (nova on `fire` 4); he stops dead, one hand on the ground of his balance.
    tuck = merge(plant((0.22, 0.10, 0, 0.5), (0.22, -0.10, 40)), body(-60, lean=40, hips=0.6, curl=22, look=-40), THROAT["l"], THROAT["r"], scarf(4))
    stop = merge(plant((0.34, 0.12, 40), (0.30, -0.16, 45)), body(26, lean=30, side=-6, hips=0.5, curl=6),
                 edge("l", (0.92, -0.30, 0.10), (0.85, -0.30, 0.35)), edge("r", (0.80, 0.45, -0.35), (0.65, 0.70, -0.25)), scarf(20, -16))
    keys = [(0, READY, DOWN), (2, tuck, hips(0.44), "snap"), (4, spin(FAN, 95), hips(0.40), "snap"), (6, spin(FAN, 205), hips(0.40), "snap"),
            (9, spin(FAN, 325), hips(0.42), "settle"), (12, spin(stop, 360), hips(0.46)), (16, spin(merge(stop, scarf(8, -4)), 360), hips(0.44)), (24, spin(READY, 360), DOWN)]
    return _clip(armature, "w", 24, keys, markers={"fire": 4})


STREAK = merge(edge("l", (0.30, -0.80, -0.45), (0.10, -0.75, 0.10)), edge("r", (0.20, 0.85, -0.10), (-0.85, 0.35, 0.10)),
               {"thigh_l": (-62, 0, 0), "calf_l": (76, 0, 0), "foot_l": (8, 0, 0), "thigh_r": (30, 0, 0), "calf_r": (24, 0, 0), "foot_r": (34, 0, 0)},
               body(-24, lean=52, side=-4, hips=0.5, curl=8), scarf(70))
COIL = merge(plant((0.16, 0.28, 0, 0.7), (0.18, -0.30, 30, 0.5)), body(-50, lean=44, hips=0.6, curl=18), THROAT["l"],
             edge("r", (0.45, -0.80, -0.30), (0.05, 0.10, -0.95)), scarf(14))


def _trio(armature, slot, land_keys, travel=STREAK, land_frames=12):
    start = _clip(armature, f"{slot}_start", 5, [(0, COIL, {"pelvis": (0, 0.04, -0.30)}, "snap"), (2, merge(travel, scarf(40)), {"pelvis": (0, -0.1, -0.36)}),
                                                 (5, travel, {"pelvis": (0, -0.1, -0.36)})], markers={"fire": 2})
    loop = _clip(armature, f"{slot}_travel", 10, [(0, travel, {"pelvis": (0, -0.1, -0.36)}),
                                                  (5, merge(travel, scarf(80, 6)), {"pelvis": (0, -0.1, -0.33)})], loop=True)
    land = _clip(armature, f"{slot}_land", land_frames, land_keys)
    return start, loop, land


def q_start(armature):
    # Shadow Step: a streak past the mark, and the cut happens as he brakes: a low draw across
    # with the right, the left reversed at his throat, back foot dragging.
    brake = merge(plant((0.24, 0.46, 30), (0.22, -0.40, 40, 0.8)), body(58, lean=36, side=12, hips=0.6, curl=12, look=20),
                  edge("r", (0.25, 0.90, -0.35), (-0.10, 0.90, -0.40)), CHAMBER["l"], scarf(40, -10))
    drawn = merge(brake, plant((0.26, 0.46, 34), (0.22, -0.40, 30, 1.0)), body(-34, lean=30, side=-8, hips=0.6, curl=4, look=0),
                  edge("r", (0.90, 0.30, -0.10), (0.85, -0.05, 0.20)), THROAT["l"], scarf(24, 12))
    out = _trio(armature, "q", [(0, merge(STREAK, brake, scarf(60)), hips(0.38, 0.05, 0.05), "strike"), (3, drawn, hips(0.45, 0.10, -0.03), "settle"),
                                (8, merge(drawn, body(-40, lean=29, side=-9, hips=0.6, curl=4, look=0), scarf(8, 6)), hips(0.44, 0.09, -0.04)), (15, READY, DOWN)], land_frames=15)
    return out[0]


def e_start(armature):
    # Veil Step: a low skating glide, one shoulder leading, and a long three-point skid.
    glide = merge(edge("l", (0.55, 0.55, -0.45), (-0.60, 0.55, 0.45)), edge("r", (0.75, -0.60, 0.05), (0.60, -0.70, 0.15)),
                  {"thigh_l": (-74, -8, 0), "calf_l": (92, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (18, 10, 0), "calf_r": (34, 0, 0), "foot_r": (36, 0, 0)},
                  body(-46, lean=40, side=-8, hips=0.6, curl=10), scarf(60, 8))
    skid = merge(plant((0.40, 0.30, 50), (0.24, -0.26, 40, 1.0)), body(-30, lean=46, side=-14, hips=0.5, curl=14, nod=-6),
                 merge(edge("r", (0.45, 0.55, -0.75), (0.25, 0.35, -0.90))), edge("l", (0.90, -0.35, 0.30), (0.70, -0.55, 0.50)), scarf(36, 10))
    out = _trio(armature, "e", [(0, skid, hips(0.56, -0.02, -0.06), "settle"), (6, merge(skid, body(-26, lean=44, side=-12, hips=0.5, curl=12, nod=-6), scarf(14, 6)), hips(0.54, 0.0, -0.05)),
                                (14, READY, DOWN)], travel=glide, land_frames=14)
    return out[0]


def r_start(armature):
    # Execution: he unfolds in the air like a hawk, both knives behind his head, and comes down
    # through them. He stays there, folded over the hilts, dead still; then tears both out wide.
    high = merge(edge("l", (0.70, -0.15, 0.80), (-0.30, -0.65, 0.35)), edge("r", (0.70, -0.15, 0.80), (-0.30, -0.65, 0.35)),
                 {"thigh_l": (-78, -6, 0), "calf_l": (104, 0, 0), "foot_l": (14, 0, 0), "thigh_r": (-16, 6, 0), "calf_r": (92, 0, 0), "foot_r": (30, 0, 0)},
                 body(0, lean=-4, hips=0.5, curl=-20, nod=14), scarf(70))
    plunge = merge(plant((0.26, 0.34, 20), (0.22, -0.30, 24, 1.0)), body(0, lean=62, hips=0.5, curl=24, nod=10),
                   edge("l", (0.12, 0.70, -0.70), (-0.22, 0.30, -0.92)), edge("r", (0.12, 0.70, -0.70), (-0.22, 0.30, -0.92)), scarf(26))
    gather = merge(plunge, body(0, lean=68, hips=0.5, curl=30, nod=4), edge("l", (0.40, 0.45, -0.80), (-0.35, 0.40, -0.80)), edge("r", (0.40, 0.45, -0.80), (-0.35, 0.40, -0.80)))
    rip = merge(plant((0.28, 0.28, 24), (0.28, -0.26, 34, 0.3)), body(0, lean=8, hips=0.5, curl=-16, nod=-4),
                edge("l", (0.92, -0.30, 0.05), (0.85, -0.35, 0.30)), edge("r", (0.92, -0.30, 0.05), (0.85, -0.35, 0.30)), scarf(-10, 8))
    out = _trio(armature, "r", [(0, merge(high, body(0, lean=16, hips=0.5, curl=-10)), hips(0.10, 0.0), "strike"), (3, plunge, hips(0.56, 0.08)),
                                (10, merge(plunge, body(0, lean=65, hips=0.5, curl=27, nod=12), scarf(8)), hips(0.58, 0.08)), (17, gather, hips(0.60, 0.06), "strike"),
                                (21, rip, hips(0.26, 0.02), "settle"), (28, merge(rip, body(0, lean=10, hips=0.5, curl=-12, nod=0), scarf(4)), hips(0.27, 0.0)), (38, READY, DOWN)],
                travel=high, land_frames=38)
    return out[0]


KNEEL = merge({"ik_foot_l": clips.ik(at(0.16, 0.26, champion.ankle(), "l")), "thigh_r": (8, 0, 0), "calf_r": (110, 0, 0), "foot_r": (40, 0, 0)},
              BLADES_LOW, {"spine_01": (24, 0, 0), "head": (10, 0, 0)}, scarf(-6))


def recall(armature):
    keys = [(0, IDLE, None), (15, KNEEL, {"pelvis": (0, 0.04, -0.46)}), (45, merge(KNEEL, {"head": (14, 0, 0)}), {"pelvis": (0, 0.04, -0.45)}),
            (75, KNEEL, {"pelvis": (0, 0.04, -0.46)}), (90, IDLE, None)]
    return _clip(armature, "recall", 90, keys, markers={"loop_in": 15, "loop_out": 75})


def death(armature):
    hit = merge(feet((0.15, -0.02), (0.15, -0.22)), arm("l", 0.6, -0.2, -0.3, 0.5, 0.1, -0.5), arm("r", 0.6, -0.2, -0.3, 0.5, 0.1, -0.5),
                {"spine_01": (-16, 0, 0), "head": (-30, 0, 0)}, scarf(-30))
    knees = merge({"thigh_l": (-6, 0, 0), "thigh_r": (0, 0, 0), "calf_l": (110, 0, 0), "calf_r": (110, 0, 0)}, BLADES_LOW,
                  {"spine_01": (30, 0, 0), "head": (16, 0, 0)}, scarf(-10))
    down = merge({"thigh_l": (-14, 0, 0), "thigh_r": (-10, 0, 0), "calf_l": (30, 0, 0), "calf_r": (20, 0, 0)},
                 arm("l", 0.8, 0.5, 0.0, 0.7, 0.6, 0.0), arm("r", 0.6, 0.7, 0.1, 0.5, 0.8, 0.0), {"pelvis": (84, 0, 0), "head": (-20, 0, 12)}, scarf(20))
    keys = [(0, IDLE, None), (6, hit, {"pelvis": (0, 0.06, -0.02)}, "settle"), (14, knees, {"pelvis": (0, 0, -0.5)}, "snap"),
            (24, down, {"pelvis": (0, -0.62, -0.84)}, "snap"), (34, down, {"pelvis": (0, -0.63, -0.85)})]
    return _clip(armature, "death", 34, keys)


def respawn(armature):
    keys = [(0, KNEEL, {"pelvis": (0, 0.04, -0.46)}, "settle"), (12, merge(IDLE, {"head": (-28, 0, 0)}), {"pelvis": (0, 0, -0.06)}), (24, IDLE, None)]
    return _clip(armature, "respawn", 24, keys)


def select(armature):
    # Crosses the knives in front of his mask, eyes burning over them, then flicks them apart.
    cross = merge(feet((0.18, 0.12), (0.18, -0.16)), HUNCH, arm("l", 0.1, 0.8, 0.2, -0.6, 0.4, 0.7), arm("r", 0.1, 0.8, 0.2, -0.6, 0.4, 0.7), scarf(8))
    apart = merge(feet((0.18, 0.12), (0.18, -0.16)), HUNCH, arm("l", 1, 0.3, -0.2, 0.9, 0.4, -0.2), arm("r", 1, 0.3, -0.2, 0.9, 0.4, -0.2), scarf(14))
    keys = [(0, IDLE, None), (12, cross, {"pelvis": (0, 0, -0.08)}), (28, merge(cross, {"head": (-14, 0, 0)}), {"pelvis": (0, 0, -0.08)}),
            (30, apart, {"pelvis": (0, 0, -0.12)}, "snap"), (40, merge(apart, scarf(8, 4)), {"pelvis": (0, 0, -0.12)}), (52, IDLE, None)]
    return _clip(armature, "select", 52, keys)


def emote_taunt(armature):
    # Draws a thumb across his throat.
    t = merge(IDLE, arm("r", 0.1, 0.7, 0.2, -0.9, 0.2, 0.3), {"head": (-12, 0, 0)})
    t2 = merge(IDLE, arm("r", 0.5, 0.6, 0.2, 0.6, 0.6, 0.3), {"head": (-12, 0, 0)})
    keys = [(0, IDLE, None), (10, t, None), (14, t2, None, "snap"), (26, t2, None), (36, IDLE, None)]
    return _clip(armature, "emote_taunt", 36, keys)


def emote_joke(armature):
    # Pretends to vanish: crouches behind his raised scarf, peeks out.
    hide = merge(feet((0.18, 0.06), (0.18, -0.06)), {"spine_01": (40, 0, 0), "head": (20, 0, 0)}, arm("l", 0.2, 0.7, 0.3, -0.5, 0.3, 0.8),
                 arm("r", 0.2, 0.7, 0.3, -0.5, 0.3, 0.8), scarf(-20))
    keys = [(0, IDLE, None), (10, hide, {"pelvis": (0, 0, -0.4)}, "snap"), (26, hide, {"pelvis": (0, 0, -0.4)}),
            (32, merge(hide, {"head": (-10, 0, 30)}), {"pelvis": (0, 0, -0.38)}, "snap"), (44, IDLE, None)]
    return _clip(armature, "emote_joke", 44, keys)


def emote_laugh(armature):
    keys = [(0, IDLE, None)]
    for i in range(1, 7):
        s = 1.0 if i % 2 else 0.4
        keys.append((4 * i, merge(IDLE, {"head": (-26 - 6 * s, 0, 0)}, sym("clavicle", 0, -5 * s, 0)), None))
    keys.append((34, IDLE, None))
    return _clip(armature, "emote_laugh", 34, keys)


def emote_dance(armature):
    # A low, sliding shuffle, knives flicked out on the beat.
    a = merge(feet((0.22, 0.08), (0.14, -0.08)), HUNCH, {"pelvis": (0, -6, 12)}, arm("l", 1, 0.2, -0.2, 0.9, 0.3, -0.1), BLADES_LOW, scarf(10, 8))
    b = merge(feet((0.14, 0.08), (0.22, -0.08)), HUNCH, {"pelvis": (0, 6, -12)}, arm("r", 1, 0.2, -0.2, 0.9, 0.3, -0.1), scarf(10, -8),
              arm("l", 0.35, 0.25, -0.9, 0.15, 0.7, -0.6))
    keys = [(0, a, {"pelvis": (0.05, 0, -0.12)}, "snap"), (12, a, {"pelvis": (0.05, 0, -0.10)}), (24, b, {"pelvis": (-0.05, 0, -0.12)}, "snap"),
            (36, b, {"pelvis": (-0.05, 0, -0.10)})]
    return _clip(armature, "emote_dance", 48, keys, loop=True)


OWN = [idle, idle_fidget_1, idle_fidget_2, idle_ready, walk, run, run_fast, attack_1, attack_2, attack_3, attack_4, w, q_start, e_start, r_start,
       recall, death, respawn, select, emote_taunt, emote_joke, emote_laugh, emote_dance]


def _extras(armature):
    rig.add_chain(armature, "scarf", "chest", SCARF)


def build(only=None):
    return champion.build("shade", SHAPE, parts, OWN, 1.8, extras=_extras, only=only, cloth={"scarf": dict(stiffness=0.16, inertia=0.9)})


if __name__ == "__main__":
    champion.main(build)
