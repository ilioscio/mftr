# SPDX-License-Identifier: AGPL-3.0-or-later
"""Ember (rebuilt for 14): the generator for his model and clips.

    blender -b --python art/champions/old/ember/build.py -- --out art/champions/old/ember/ember.blend

A flame (14 §5): a cocky pyromancer, top-heavy and slim. Burning hair sweeps up and back from his
head, framed by a tall flared collar of soot-black petals lined with ember red; bell sleeves
flare wide at the wrists; fire burns in both palms; a long charcoal coat trails on an
`extra_coat` chain. His signature is flame orange (14 §4).

Weight (14 §3): a light, springing run; every cast has a coil, a cock and a one-frame thrust on
`fire` with a recoil that holds (the lance pushes him back). Feet planted by IK.
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

from mftr_blender import champion, clips, head, rig  # noqa: E402
from mftr_blender.champion import arm, feet, hand  # noqa: E402
from mftr_blender.clips import at, merge, sym  # noqa: E402
from mftr_blender.library import _clip, gait  # noqa: E402
from mftr_blender.mesh import box_part, path_part  # noqa: E402
from mftr_blender import combat  # noqa: E402
from mftr_blender.champion import spin  # noqa: E402
from mftr_blender.combat import body, hips, plant  # noqa: E402

SKIN = (0.76, 0.54, 0.40)
CHARCOAL = (0.11, 0.10, 0.10)
SOOT = (0.05, 0.045, 0.045)
EMBER_RED = (0.55, 0.10, 0.04)
GOLD = (0.60, 0.40, 0.12)
FLAME = (1.0, 0.50, 0.10)
FLAME_HOT = (1.0, 0.82, 0.30)
ACCENT = (0.18, 0.52, 0.95)

SHAPE = {"heights": [(0.0, 0.0), (2.15, 2.15)], "x": 1.0, "y": 0.96, "scale": 0.97, "shoulder": 0.04, "arm": 1.04, "hand": 1.3}
rig.use_shape(SHAPE)
COAT = [rig.shaped(p) for p in [(0, 0.12, 1.06), (0, 0.16, 0.80), (0, 0.19, 0.52), (0, 0.21, 0.26)]]


def sp(p):
    return rig.shaped(p)


# --- Mesh -----------------------------------------------------------------------------------

def _center():
    return [
        ("pelvis", sp((0, 0, 0.92)), sp((0, 0, 1.12)), 10, [(0, .125, .095), (.5, .14, .10), (1, .135, .098)], "cloth", SOOT),
        ("pelvis", sp((0, 0, 1.04)), sp((0, 0, 1.10)), 10, [(0, .145, .105), (1, .14, .10)], "accent", ACCENT),
        box_part("pelvis", sp((0, -0.115, 1.07)), (0.07, 0.03, 0.06), "metal", GOLD, bevel=0.3),
        # A slim waist under a broad chest: the coat's body, gold-buttoned, an ember-red lining.
        ("spine_01", sp((0, 0, 1.10)), sp((0, 0, 1.28)), 10, [(0, .118, .088), (1, .13, .094)], "cloth", CHARCOAL),
        ("spine_02", sp((0, 0, 1.26)), sp((0, 0, 1.42)), 10, [(0, .135, .098), (1, .17, .115)], "cloth", CHARCOAL),
        ("chest", sp((0, 0, 1.40)), sp((0, 0, 1.60)), 10, [(0, .175, .118), (.5, .185, .122), (1, .10, .085)], "cloth", CHARCOAL),
        box_part("chest", sp((0, -0.12, 1.40)), (0.05, 0.03, 0.30), "cloth", EMBER_RED),
        # Lapels opening over the ember-red lining.
        box_part("chest", sp((0.07, -0.12, 1.48)), (0.06, 0.025, 0.20), "cloth", SOOT, rot=(0, -20, 0), bevel=0.3),
        box_part("chest", sp((-0.07, -0.12, 1.48)), (0.06, 0.025, 0.20), "cloth", SOOT, rot=(0, 20, 0), bevel=0.3),
        box_part("chest", sp((0, -0.135, 1.48)), (0.03, 0.02, 0.03), "metal", GOLD),
        box_part("chest", sp((0, -0.135, 1.38)), (0.03, 0.02, 0.03), "metal", GOLD),
        box_part("chest", sp((0, -0.10, 1.585)), (0.07, 0.03, 0.06), "metal", GOLD, rot=(0, 45, 0), bevel=0.3),
        ("neck", sp((0, 0, 1.55)), sp((0, -0.01, 1.66)), 8, [(0, .05, .05), (1, .046, .046)], "skin", SKIN),
        # The flared collar: soot-black petals rising behind his head, lined ember red.
        path_part("chest", [sp((0.0, 0.08, 1.56)), sp((0.0, 0.16, 1.80)), sp((0.0, 0.22, 2.02))], 4, [(.16, .03), (.20, .03), (0, 0)], "cloth", SOOT, ref=(1, 0, 0)),
        path_part("chest", [sp((0.0, 0.07, 1.57)), sp((0.0, 0.145, 1.79)), sp((0.0, 0.20, 1.98))], 4, [(.13, .02), (.16, .02), (0, 0)], "cloth", EMBER_RED, ref=(1, 0, 0)),
        path_part("chest", [sp((0.10, 0.04, 1.56)), sp((0.22, 0.10, 1.76)), sp((0.30, 0.15, 1.92))], 4, [(.10, .025), (.12, .025), (0, 0)], "cloth", SOOT, ref=(0, 1, 0)),
        path_part("chest", [sp((-0.10, 0.04, 1.56)), sp((-0.22, 0.10, 1.76)), sp((-0.30, 0.15, 1.92))], 4, [(.10, .025), (.12, .025), (0, 0)], "cloth", SOOT, ref=(0, 1, 0)),
        path_part("chest", [sp((0.09, 0.035, 1.565)), sp((0.20, 0.09, 1.75)), sp((0.27, 0.135, 1.88))], 4, [(.08, .018), (.095, .018), (0, 0)], "cloth", EMBER_RED, ref=(0, 1, 0)),
        path_part("chest", [sp((-0.09, 0.035, 1.565)), sp((-0.20, 0.09, 1.75)), sp((-0.27, 0.135, 1.88))], 4, [(.08, .018), (.095, .018), (0, 0)], "cloth", EMBER_RED, ref=(0, 1, 0)),
        # Shoulder caps with gold trim.
        path_part("clavicle_l", [("clavicle_l", 0.55, (0, 0, 0.05)), ("clavicle_l", 1.0, (0.03, 0, 0.08)), ("clavicle_l", 1.0, (0.12, 0, 0.03)),
                                 ("clavicle_l", 1.0, (0.14, 0, -0.05))], 6, [(.10, .04), (.12, .055), (.12, .055), (.10, .03)], "cloth", CHARCOAL, ref=(0, 1, 0)),
        path_part("clavicle_l", [("clavicle_l", 1.0, (0.13, 0, -0.03)), ("clavicle_l", 1.0, (0.145, 0, -0.065))], 8, [(.105, .035), (.10, .03)], "metal", GOLD, ref=(0, 1, 0)),
        path_part("clavicle_r", [("clavicle_r", 1.0, (-0.13, 0, -0.03)), ("clavicle_r", 1.0, (-0.145, 0, -0.065))], 8, [(.105, .035), (.10, .03)], "metal", GOLD, ref=(0, 1, 0)),
        path_part("clavicle_r", [("clavicle_r", 0.55, (0, 0, 0.05)), ("clavicle_r", 1.0, (-0.03, 0, 0.08)), ("clavicle_r", 1.0, (-0.12, 0, 0.03)),
                                 ("clavicle_r", 1.0, (-0.14, 0, -0.05))], 6, [(.10, .04), (.12, .055), (.12, .055), (.10, .03)], "cloth", CHARCOAL, ref=(0, 1, 0)),
        # The coat's front skirts, split over his legs, ember-lined edges.
        box_part("pelvis", sp((0.09, -0.11, 0.82)), (0.13, 0.03, 0.40), "cloth", CHARCOAL, rot=(-8, 0, -6), taper=1.25, bevel=0.2),
        box_part("pelvis", sp((-0.09, -0.11, 0.82)), (0.13, 0.03, 0.40), "cloth", CHARCOAL, rot=(-8, 0, 6), taper=1.25, bevel=0.2),
        box_part("pelvis", sp((0.03, -0.125, 0.82)), (0.02, 0.03, 0.40), "cloth", EMBER_RED, rot=(-8, 0, -6)),
        box_part("pelvis", sp((-0.03, -0.125, 0.82)), (0.02, 0.03, 0.40), "cloth", EMBER_RED, rot=(-8, 0, 6)),
        box_part("pelvis", sp((0.15, -0.06, 1.0)), (0.07, 0.06, 0.09), "cloth", SOOT, rot=(0, 0, 25), bevel=0.25),
        box_part("pelvis", sp((0.15, -0.095, 1.0)), (0.035, 0.02, 0.035), "metal", GOLD),
        # Coat tails on the chain, ember-red lined, a gold hem.
        ("extra_coat_1", COAT[0], COAT[1], 6, [(0, .16, .026), (1, .19, .026)], "cloth", CHARCOAL),
        ("extra_coat_2", COAT[1], COAT[2], 6, [(0, .19, .026), (1, .21, .026)], "cloth", CHARCOAL),
        ("extra_coat_3", COAT[2], COAT[3], 6, [(0, .21, .026), (.8, .20, .024), (1, .14, .02)], "cloth", EMBER_RED),
        ("extra_coat_3", (COAT[3][0], COAT[3][1] + 0.005, COAT[3][2] + 0.04), (COAT[3][0], COAT[3][1] + 0.006, COAT[3][2] - 0.005), 6,
         [(0, .17, .03), (1, .14, .028)], "metal", GOLD),
    ]


def _head(bm, layers, groups, mats):
    head.build(bm, layers, groups, mats, head.Head(
        base=sp((0, -0.008, 1.63)), height=0.25, scale=1.1, jaw=0.4, chin=1.05, eye=1.1,
        skin=SKIN, hair=EMBER_RED, hair_style="short", eye_color=(0.9, 0.5, 0.1), lips=(0.60, 0.34, 0.30)))


def _hair():
    # Burning hair: flames sweeping up and back from his crown, hottest at the roots.
    hb = "head"
    flames = [((0.0, -0.06, 1.84), (0.0, 0.06, 2.10), (0.0, 0.16, 2.24), .07),
              ((0.07, -0.02, 1.83), (0.12, 0.10, 2.04), (0.15, 0.20, 2.14), .055),
              ((-0.07, -0.02, 1.83), (-0.12, 0.10, 2.04), (-0.15, 0.20, 2.14), .055),
              ((0.04, 0.06, 1.82), (0.06, 0.18, 1.98), (0.07, 0.30, 2.04), .05),
              ((-0.04, 0.06, 1.82), (-0.06, 0.18, 1.98), (-0.07, 0.30, 2.04), .05),
              ((0.10, 0.02, 1.80), (0.17, 0.12, 1.92), (0.21, 0.24, 1.96), .04),
              ((-0.10, 0.02, 1.80), (-0.17, 0.12, 1.92), (-0.21, 0.24, 1.96), .04),
              ((0.0, 0.08, 1.80), (0.0, 0.22, 1.90), (0.0, 0.36, 1.92), .05),
              ((0.05, -0.08, 1.80), (0.09, -0.12, 1.94), (0.11, -0.12, 2.02), .035),
              ((-0.05, -0.08, 1.80), (-0.09, -0.12, 1.94), (-0.11, -0.12, 2.02), .035),
              ((0.12, 0.08, 1.74), (0.20, 0.20, 1.80), (0.24, 0.30, 1.80), .035),
              ((-0.12, 0.08, 1.74), (-0.20, 0.20, 1.80), (-0.24, 0.30, 1.80), .035)]
    out = []
    for a, b, c, r in flames:
        out.append(path_part(hb, [sp(a), sp(b), sp(c)], 5, [(r, r), (r * 0.6, r * 0.6), (0, 0)], "emissive", FLAME,
                             colors=[FLAME_HOT, FLAME, FLAME]))
    return out


def _left():
    ua, fa, th, ca = "upperarm_l", "forearm_l", "thigh_l", "calf_l"
    return [
        (ua, (ua, 0), (ua, 1), 10, [(0, .06, .06), (1, .052, .052)], "cloth", CHARCOAL),
        # Bell sleeves, flaring wide at the wrist, lined ember red, gold-hemmed.
        (fa, (fa, 0), (fa, 1.0), 10, [(0, .058, .058), (.5, .08, .076), (1, .12, .105)], "cloth", CHARCOAL),
        (fa, (fa, 0.96), (fa, 1.02), 10, [(0, .124, .109), (1, .124, .109)], "cloth", EMBER_RED),
        (fa, (fa, 0.84), (fa, 0.87), 12, [(0, .105, .095), (1, .108, .097)], "metal", GOLD),
        (ua, (ua, 0.80), (ua, 0.86), 12, [(0, .054, .054), (1, .053, .053)], "metal", GOLD),
        (fa, (fa, 0.75), (fa, 1.0), 10, [(0, .066, .064), (1, .10, .09)], "cloth", EMBER_RED),
        *champion.hand_parts("l", SKIN, "skin", scale=1.3),
        # Fire in the palm.
        path_part("hand_l", [("hand_l", 0.6, (0, -0.06, 0)), ("hand_l", 0.6, (0, -0.10, 0.08)), ("hand_l", 0.6, (0, -0.12, 0.18))], 5,
                  [(.055, .055), (.035, .035), (0, 0)], "emissive", FLAME, colors=[FLAME_HOT, FLAME, FLAME]),
        (th, sp((0.10, 0, 1.02)), (th, 1), 10, [(0, .088, .085), (.5, .074, .074), (1, .058, .058)], "cloth", SOOT),
        (ca, (ca, 0), (ca, .5), 10, [(0, .058, .058), (1, .052, .052)], "cloth", SOOT),
        (ca, (ca, .42), (ca, 1), 10, [(0, .07, .07), (.15, .066, .066), (1, .056, .058)], "cloth", CHARCOAL),
        box_part("foot_l", ("foot_l", 0.45), (0.09, 0.16, 0.08), "cloth", CHARCOAL, bevel=0.25),
        (ca, (ca, .40), (ca, .48), 10, [(0, .078, .078), (1, .078, .078)], "cloth", EMBER_RED),
        box_part(ca, (ca, 0.02, (0, -0.05, 0)), (0.08, 0.04, 0.09), "metal", GOLD, bevel=0.3),
        path_part("toe_l", [("toe_l", 0.0), ("toe_l", 0.9), ("toe_l", 1.5, (0, 0, 0.04))], 4, [(.045, .03), (.03, .02), (0, 0)], "cloth", CHARCOAL),
    ]


def parts():
    return _center() + champion.mirrored(_left()) + _hair() + [_head]


# --- Poses ----------------------------------------------------------------------------------

def coat(back=0.0, sway=0.0):
    return {"extra_coat_1": (back * 0.45, sway * 0.5, 0), "extra_coat_2": (back * 0.3, sway * 0.3, 0),
            "extra_coat_3": (back * 0.25, sway * 0.25, 0)}


STAND = feet((0.11, 0.06), (0.15, -0.08))
# Cocky: weight on his right leg, the left hand on his hip, the right palm up with its flame.
IDLE = merge(STAND, {"pelvis": (0, -4, 0), "spine_01": (0, 3, 0), "head": (-4, 0, -6)}, arm("l", 0.5, -0.1, -0.6, -0.4, 0.4, 0.3),
             arm("r", 0.35, 0.3, -0.85, 0.1, 0.9, 0.25), {"hand_r": clips.aim(0.0, 0.6, 0.1, "r")}, coat(2))
# --- Combat style (24): the furnace. Ember boxes. Fire is only the last hand's breadth of a
# punch: the heel turns, the hip goes, the shoulder rolls up to his chin and the flame leaves the
# palm at full reach, corkscrewing. The other hand is always back at his jaw; he bounces between
# blows because he can't stand still.
JAW = {"l": arm("l", 0.28, 0.55, -0.75, -0.28, 0.62, 0.78), "r": arm("r", 0.32, 0.35, -0.80, -0.30, 0.70, 0.70)}

HIP = {"l": arm("l", 0.42, -0.80, -0.45, 0.05, 0.75, -0.10), "r": arm("r", 0.42, -0.80, -0.45, 0.05, 0.75, -0.10)}

READY = merge(plant((0.15, 0.22, 10), (0.18, -0.20, 48, 0.45)), body(-34, lean=10, hips=0.6, curl=6), JAW["l"], JAW["r"], coat(4))
DOWN = hips(0.11, 0.0)


def idle(armature):
    # Restless and cocky: he weighs the flame in his palm, rolls it over his knuckles toward his
    # face to admire it, clenches it brighter, lets it go back down; his weight shifts, the coat
    # swings, the head cocks.
    up = merge(IDLE, hand("r", at(0.22, 0.26, 1.42, "r"), aim=at(-0.3, 0.6, 0.6, "r")), {"head": (-10, 0, 14), "spine_02": (-3, 0, -6)},
               {"fingers_r": (10, 0, 0)}, coat(4, -3))
    clench = merge(up, {"fingers_r": (75, 0, 0), "thumb_r": (40, 0, 0)}, sym("clavicle", 0, -6, 0), {"head": (-14, 0, 10)})
    shift = merge(IDLE, {"pelvis": (0, 5, 0), "spine_01": (0, -4, 0), "head": (-4, 0, -10)}, coat(2, 4))
    keys = [(0, IDLE, {"pelvis": (0.01, 0, -0.01)}), (22, up, {"pelvis": (0.0, 0, 0.0)}), (34, up, {"pelvis": (0.0, 0, 0.0)}, "snap"),
            (37, clench, {"pelvis": (0.0, 0, -0.02)}), (50, clench, {"pelvis": (0.0, 0, -0.02)}, "settle"), (66, shift, {"pelvis": (-0.01, 0, -0.01)}),
            (82, IDLE, {"pelvis": (0.01, 0, -0.01)})]
    return _clip(armature, "idle", 96, keys, loop=True)


def idle_fidget_1(armature):
    # Tosses his palm's flame up and catches it.
    up = merge(IDLE, arm("r", 0.35, 0.5, -0.2, 0.1, 0.5, 0.85), {"head": (-18, 0, -4)})
    keys = [(0, IDLE, None), (8, merge(IDLE, arm("r", 0.35, 0.3, -0.9, 0.1, 0.8, 0.0)), None), (11, up, None, "snap"), (22, merge(up, {"head": (-24, 0, -4)}), None),
            (26, merge(IDLE, arm("r", 0.35, 0.3, -0.9, 0.1, 0.8, 0.0)), None, "snap"), (36, IDLE, None)]
    return _clip(armature, "idle_fidget_1", 36, keys)


def idle_fidget_2(armature):
    # Pats out a spark on his sleeve, irritated, then smooths his coat.
    pat = merge(IDLE, arm("r", 0.3, 0.6, -0.3, -0.7, 0.4, 0.2), arm("l", 0.5, 0.4, -0.4, 0.3, 0.6, 0.1), {"head": (10, 0, 14)})
    keys = [(0, IDLE, None), (10, pat, None), (13, merge(pat, arm("r", 0.3, 0.6, -0.2, -0.7, 0.4, 0.35)), None, "snap"), (16, pat, None, "snap"),
            (19, merge(pat, arm("r", 0.3, 0.6, -0.2, -0.7, 0.4, 0.35)), None, "snap"), (30, merge(IDLE, {"spine_02": (-4, 0, 0)}), None), (44, IDLE, None)]
    return _clip(armature, "idle_fidget_2", 44, keys)


def idle_ready(armature):
    # On his toes: down, up, a little to each side, the hands making small angry circles.
    keys = [(0, READY, DOWN), (6, merge(READY, plant((0.15, 0.22, 10, 0.3), (0.18, -0.20, 48, 0.7)), body(-31, lean=8, side=3, hips=0.6, curl=4), coat(8)), hips(0.06, 0.01, 0.02)),
            (12, merge(READY, body(-36, lean=12, hips=0.6, curl=7), coat(2)), hips(0.13, 0.0, 0.01)),
            (18, merge(READY, plant((0.15, 0.22, 10, 0.3), (0.18, -0.20, 48, 0.7)), body(-37, lean=8, side=-3, hips=0.6, curl=4), arm("l", 0.34, 0.62, -0.62, -0.20, 0.70, 0.70), coat(8, 2)),
             hips(0.06, -0.01, -0.02))]
    return _clip(armature, "idle_ready", 24, keys, loop=True)


def _run_upper(swing, trail):
    def upper(p):
        c = math.cos(2 * math.pi * p)
        return merge(arm("l", 0.35, -0.45 * swing * c, -0.75, 0.2, 0.55 - 0.3 * swing * c, -0.25),
                     arm("r", 0.35, 0.45 * swing * c, -0.75, 0.2, 0.55 + 0.3 * swing * c, -0.25),
                     coat(trail + 6 * math.sin(4 * math.pi * p), 4 * math.sin(2 * math.pi * p)), {"head": (-8, 0, 0)})
    return upper



def walk(armature):
    # A walk (heavy slows, and the moment a run comes to a stop): the run's body type, slower,
    # the weapon carried as in it, never hanging into the ground (14 §3.6).
    keys = gait(32, 0.90, contact=0.6, lift=0.10, bob=0.02, lean=4, twist=6, width=0.11, crouch=0.0, upper=_run_upper(0.4, 10))
    return _clip(armature, "walk", 32, keys, loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=140.0)

def run(armature):
    keys = gait(20, 0.79, contact=0.36, lift=0.26, bob=0.05, lean=10, twist=10, width=0.11, upper=_run_upper(1.0, 32))
    return _clip(armature, "run", 20, keys, loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=330.0)


def run_fast(armature):
    keys = gait(16, 0.84, contact=0.35, lift=0.3, bob=0.055, lean=15, twist=12, width=0.11, upper=_run_upper(1.3, 44))
    return _clip(armature, "run_fast", 16, keys, loop=True, markers={"foot_l": 0, "foot_r": 8}, stride_speed=450.0)


def _bolt(armature, name, side, fire=9, frames=24):
    """A fire bolt flung from one palm: coil it back by the ear, cock, a one-frame thrust on
    `fire`, the arm held out, then back to ready."""
    other = "l" if side == "r" else "r"
    turn = 1 if side == "r" else -1
    st = feet((0.16, 0.20), (0.16, -0.18))
    coil = merge(st, {"spine_01": (2, 0, -20 * turn), "spine_02": (-2, 0, -12 * turn), "head": (-6, 0, 18 * turn)},
                 hand(side, at(0.25, -0.12, 1.62, side), aim=at(0.0, 0.5, 0.6, side)), arm(other, 0.4, 0.6, -0.3, 0.2, 0.9, 0.1), coat(4))
    cock = merge(coil, {"spine_01": (0, 0, -26 * turn)}, hand(side, at(0.28, -0.22, 1.60, side), aim=at(0.1, 0.3, 0.8, side)))
    thrust = merge(feet((0.16, 0.30), (0.16, -0.18)), {"spine_01": (10, 0, 16 * turn), "spine_02": (4, 0, 10 * turn), "head": (-8, 0, -12 * turn)},
                   arm(side, 0.12, 1, 0.08, 0.05, 1, 0.12), arm(other, 0.5, -0.4, -0.5, 0.3, -0.2, -0.4), coat(8, -3 * turn))
    keys = [(0, READY, DOWN), (fire - 4, coil, DOWN), (fire - 1, cock, DOWN, "snap"), (fire, thrust, {"pelvis": (0, -0.04, -0.06)}),
            (fire + 5, merge(thrust, {"spine_01": (12, 0, 18 * turn)}), {"pelvis": (0, -0.04, -0.07)}, "settle"), (frames, READY, DOWN)]
    return _clip(armature, name, frames, keys, markers={"fire": fire})


def attack_1(armature):
    # The right cross.
    load = merge(plant((0.15, 0.24, 4), (0.18, -0.22, 55)), body(-62, lean=8, side=-7, hips=0.6, curl=4, look=2), arm("l", 0.10, 0.92, -0.25, -0.05, 1, 0.12),
                 arm("r", 0.62, -0.62, -0.42, -0.25, 0.65, 0.62), coat(3, -5))
    hit = merge(plant((0.16, 0.42, 14), (0.17, -0.20, 6, 1.0)), body(44, lean=22, side=5, hips=0.62, curl=4, nod=4), arm("r", 0.02, 1, 0.02, -0.04, 1, 0.06), JAW["l"], coat(16, 8))
    past = merge(hit, body(54, lean=25, side=7, hips=0.62, curl=5, nod=4), arm("r", -0.08, 1, -0.06, -0.14, 1, -0.02), coat(11, 10))
    keys = [(0, READY, DOWN), (4, load, hips(0.15, -0.08, -0.04), "strike"), (9, hit, hips(0.17, 0.15, 0.02), "snap"), (11, past, hips(0.18, 0.17, 0.03), "settle"),
            (14, merge(past, coat(5, 3)), hips(0.17, 0.16, 0.03), "settle"), (23, READY, DOWN)]
    return _clip(armature, "attack_1", 23, keys, markers={"fire": 9})


def attack_2(armature):
    # The backfist: the left folds in across his chest as the hips load the other way, and whips.
    load = merge(plant((0.16, 0.34, 26), (0.17, -0.18, 14, 0.8)), body(50, lean=18, side=6, hips=0.6, curl=10, look=4), arm("l", -0.35, 0.85, -0.10, -0.80, -0.10, 0.45),
                 JAW["r"], coat(5, 6))
    hit = merge(plant((0.17, 0.40, -4), (0.19, -0.24, 60)), body(-46, lean=10, side=-3, hips=0.6), arm("l", 0.12, 1, 0.10, 0.06, 1, 0.16), HIP["r"], coat(15, -8))
    past = merge(hit, body(-62, lean=6, side=-5, hips=0.6), arm("l", 0.40, 0.90, 0.08, 0.62, 0.72, 0.18), coat(10, -10))
    keys = [(0, READY, DOWN), (4, load, hips(0.17, 0.06, 0.05), "strike"), (9, hit, hips(0.12, 0.10, -0.02), "snap"), (11, past, hips(0.12, 0.08, -0.04), "settle"),
            (14, merge(past, coat(4, -3)), hips(0.12, 0.07, -0.04), "settle"), (22, READY, DOWN)]
    return _clip(armature, "attack_2", 22, keys, markers={"fire": 9})


def attack_3(armature):
    # The uppercut: he ducks under something that isn't there and stands up through it.
    load = merge(plant((0.18, 0.28, 10), (0.20, -0.16, 40, 0.3)), body(-54, lean=34, side=-10, hips=0.55, curl=18, look=0), JAW["l"],
                 arm("r", 0.35, -0.45, -0.85, 0.05, 0.75, -0.65), coat(2, -5))
    hit = merge(plant((0.17, 0.30, 16, 0.3), (0.17, -0.06, 4, 1.0)), body(36, lean=-6, side=4, hips=0.65, curl=-8, nod=-4), arm("r", 0.05, 0.95, 0.10, -0.05, 0.75, 0.70),
                HIP["l"], coat(24, 6))
    past = merge(plant((0.17, 0.30, 16, 0.6), (0.17, -0.06, 0, 1.0)), body(50, lean=-12, side=6, hips=0.65, curl=-10, nod=-10), arm("r", 0.02, 0.62, 0.80, -0.15, 0.20, 1), HIP["l"], coat(18, 8))
    keys = [(0, READY, DOWN), (4, load, hips(0.32, 0.0, -0.05), "strike"), (9, hit, hips(0.05, 0.14, 0.02), "snap"), (11, past, hips(0.0, 0.15, 0.03), "settle"),
            (14, merge(past, coat(6, 3)), hips(0.02, 0.13, 0.03), "settle"), (24, READY, DOWN)]
    return _clip(armature, "attack_3", 24, keys, markers={"fire": 9})


def attack_4(armature):
    # The spinning backfist: a full turn off the front foot, the arm a rope with a coal on it.
    a = merge(plant((0.15, 0.22, -20), (0.17, -0.16, 30, 0.6)), body(-40, lean=16, hips=0.6, curl=12, look=-20), JAW["l"], JAW["r"], coat(6))
    b = merge(plant((0.16, 0.18, -10, 0.5), (0.18, -0.14, 20, 0.5)), body(-30, lean=14, hips=0.6, curl=12, look=-55), JAW["l"], arm("r", -0.20, 0.75, -0.45, -0.85, 0.25, 0.15), coat(26, -10))
    hit = merge(plant((0.18, -0.18, 40, 0.6), (0.18, 0.40, -6)), body(56, lean=10, side=-3, hips=0.6, look=0), arm("r", 0.62, 0.80, 0.10, 0.15, 1.0, 0.12), HIP["l"], coat(30, -12))
    past = merge(hit, body(20, lean=8, side=-6, hips=0.6, look=0), arm("r", 0.75, 0.60, 0.08, 0.85, 0.45, 0.15), coat(18, -14))
    keys = [(0, READY, DOWN), (2, a, hips(0.18, 0.04), "snap"), (5, spin(b, -170), hips(0.15, 0.04), "strike"), (9, spin(hit, -360), hips(0.14, 0.12), "snap"),
            (11, spin(past, -360), hips(0.14, 0.12, -0.03), "settle"), (15, spin(merge(past, coat(6, -4)), -360), hips(0.14, 0.10, -0.03), "settle"), (26, spin(READY, -360), DOWN)]
    return _clip(armature, "attack_4", 26, keys, markers={"fire": 9})


def q(armature):
    # Jab, cold: the lead hand, straight from the jaw and straight back. The shoulder covers his
    # chin, the rear hand never leaves it, and he's already bouncing again.
    load = merge(plant((0.15, 0.24, 8), (0.18, -0.20, 50, 0.5)), body(-24, lean=6, side=-3, hips=0.6, curl=8), arm("l", 0.46, -0.05, -0.80, -0.20, 0.80, 0.55), JAW["r"], coat(2))
    hit = merge(plant((0.15, 0.46, 6), (0.17, -0.20, 44, 0.9)), body(-52, lean=17, side=2, hips=0.6, curl=4, look=2), arm("l", -0.02, 1, 0.06, -0.06, 1, 0.08), JAW["r"], coat(18, -4))
    back = merge(plant((0.15, 0.36, 8), (0.18, -0.20, 48, 0.5)), body(-40, lean=12, hips=0.6, curl=6), arm("l", 0.20, 0.72, -0.40, -0.20, 0.80, 0.52), JAW["r"], coat(7, -2))
    keys = [(0, READY, DOWN), (3, load, hips(0.15, -0.05, -0.02), "strike"), (6, hit, hips(0.15, 0.16, 0.02), "snap"), (9, merge(hit, coat(10, -4)), hips(0.155, 0.17, 0.02), "settle"),
            (13, back, hips(0.12, 0.08)), (20, READY, DOWN)]
    return _clip(armature, "q", 20, keys, markers={"fire": 6})


def q4(armature):
    # Jab, white-hot: everything he has, packed between two palms at his back hip and driven out
    # from the heel; it shoves him back down his own footprints and he has to hold it.
    load = merge(plant((0.20, 0.26, 4), (0.24, -0.26, 60)), body(-80, lean=16, side=-8, hips=0.6, curl=8, look=0),
                 hand("r", at(0.34, -0.22, 0.98, "r"), aim=at(-0.1, 0.5, 0.5, "r"), pole=(1.0, -0.8, 0.0)),
                 hand("l", at(-0.12, -0.02, 1.02, "l"), aim=at(-0.8, -0.4, 0.2, "l"), pole=(0.7, 0.7, -0.4)), coat(3, -8))
    hit = merge(plant((0.20, 0.52, 10), (0.20, -0.32, 20, 1.0)), body(8, lean=28, hips=0.6, curl=4, nod=4),
                arm("l", 0.05, 1, -0.02, -0.08, 1, 0.04), arm("r", 0.05, 1, 0.06, -0.08, 1, 0.10), coat(24))
    recoil = merge(plant((0.20, 0.36, 10), (0.22, -0.42, 25, 0.8)), body(2, lean=8, hips=0.6, curl=10, nod=4),
                   arm("l", 0.22, 0.90, -0.10, -0.12, 0.92, 0.25), arm("r", 0.22, 0.90, -0.02, -0.12, 0.92, 0.32), coat(-6))
    keys = [(0, READY, DOWN), (4, load, hips(0.27, -0.12, -0.05), "strike"), (8, hit, hips(0.24, 0.18), "snap"), (11, recoil, hips(0.22, -0.10)),
            (17, merge(recoil, body(4, lean=11, hips=0.6, curl=9, nod=4), coat(3)), hips(0.235, -0.08)), (22, merge(recoil, coat(2)), hips(0.22, -0.09)), (32, READY, DOWN)]
    return _clip(armature, "q4", 32, keys, markers={"fire": 8}, jolts=[(9, 0.7)])


def w(armature):
    # Flashover, cold: a shovel hook. He dips, scoops the rear hand up from the knee, palm to the
    # sky, and the ground out there does what the hand does.
    load = merge(plant((0.19, 0.24, 12), (0.21, -0.20, 44, 0.4)), body(-50, lean=30, side=-9, hips=0.55, curl=14, look=2), JAW["l"], arm("r", 0.48, -0.30, -0.85, 0.15, 0.25, -0.95), coat(2, -5))
    hit = merge(plant((0.18, 0.32, 14), (0.18, -0.12, 10, 1.0)), body(30, lean=4, side=4, hips=0.62, curl=-4, nod=-4), arm("r", 0.12, 0.82, -0.12, -0.02, 0.55, 0.85), HIP["l"], coat(20, 6))
    past = merge(hit, body(38, lean=0, side=5, hips=0.62, curl=-6, nod=-6), arm("r", 0.10, 0.75, 0.20, -0.04, 0.30, 0.95), coat(11, 6))
    keys = [(0, READY, DOWN), (4, load, hips(0.28, -0.02, -0.04), "strike"), (8, hit, hips(0.10, 0.12, 0.02), "snap"), (11, past, hips(0.07, 0.13, 0.02), "settle"),
            (16, merge(past, coat(4, 3)), hips(0.08, 0.12, 0.02)), (26, READY, DOWN)]
    return _clip(armature, "w", 26, keys, markers={"fire": 8})


def w4(armature):
    # Flashover, white-hot: he climbs onto his toes and hammers a burning fist down; the ground answers
    # somewhere else. He stays down there, grinning at it.
    high = merge(plant((0.18, 0.18, 6, 0.8), (0.19, -0.20, 40, 0.9)), body(-46, lean=-12, side=-6, hips=0.6, curl=-10, nod=-6), arm("l", 0.15, 0.95, 0.25, 0.0, 1, 0.40),
                 arm("r", 0.55, -0.45, 0.75, 0.05, -0.35, 0.95), coat(0))
    hit = merge(plant((0.26, 0.40, 22), (0.22, -0.28, 26, 1.0)), body(34, lean=48, side=2, hips=0.5, curl=20, nod=-8), arm("r", 0.05, 0.72, -0.72, 0.0, 0.22, -0.98),
                arm("l", 0.80, -0.45, 0.10, 0.60, -0.60, 0.50), coat(30, 6))
    keys = [(0, READY, DOWN), (4, high, hips(-0.02, -0.04, -0.03), "strike"), (8, hit, hips(0.44, 0.16, 0.02)), (15, merge(hit, body(36, lean=50, side=2, hips=0.5, curl=22, nod=-6), coat(8, 2)), hips(0.45, 0.16, 0.02)),
            (22, merge(hit, body(32, lean=46, side=2, hips=0.5, curl=16, nod=-16), coat(6)), hips(0.43, 0.15, 0.02)), (32, READY, DOWN)]
    return _clip(armature, "w4", 32, keys, markers={"fire": 8}, jolts=[(8, 1.0)])


def e(armature):
    # Afterglow: he folds up like a struck match and comes back open.
    cross = merge(plant((0.13, 0.08, 0, 0.6), (0.14, -0.08, 20, 0.6)), body(-30, lean=30, hips=0.6, curl=26, nod=10), arm("l", 0.0, 0.75, -0.25, -0.70, 0.15, 0.70),
                  arm("r", 0.0, 0.75, -0.20, -0.70, 0.15, 0.70), coat(-6))
    open_ = merge(plant((0.26, 0.16, 24), (0.26, -0.18, 40, 0.3)), body(10, lean=-6, hips=0.6, curl=-18, nod=-4), arm("l", 0.95, -0.15, 0.10, 0.92, 0.15, 0.35),
                  arm("r", 0.95, -0.15, -0.20, 0.92, 0.10, 0.05), coat(26))
    keys = [(0, READY, DOWN), (3, cross, hips(0.30), "strike"), (6, open_, hips(0.12), "settle"), (9, merge(open_, coat(10)), hips(0.13)), (16, READY, DOWN)]
    return _clip(armature, "e", 16, keys, markers={"fire": 3})


def r(armature):
    # Stolen Fire: it happens at once, so it starts at the catch. The open hand is out at you, it
    # closes, and he rips it home across his body; then he holds the thing up by his face and
    # looks at what he's got.
    reach = merge(plant((0.18, 0.46, 10), (0.18, -0.26, 20, 1.0)), body(46, lean=22, side=4, hips=0.6, curl=4, nod=2), arm("r", 0.0, 1, 0.10, -0.02, 1, 0.16), JAW["l"], coat(14, 6))
    rip = merge(plant((0.18, 0.26, 8), (0.21, -0.30, 58)), body(-64, lean=2, side=-8, hips=0.6, curl=2, look=4), arm("r", 0.72, -0.62, -0.10, -0.35, 0.60, 0.72), arm("l", 0.40, 0.72, -0.10, 0.10, 0.95, 0.25), coat(-8, -14))
    held = merge(plant((0.17, 0.20, 12), (0.18, -0.20, 46)), body(-22, lean=-2, side=-4, hips=0.6, curl=-4, look=-24, nod=6), arm("r", 0.62, 0.45, -0.45, 0.10, 0.45, 0.90), HIP["l"], coat(5, -3))
    keys = [(0, READY, DOWN), (3, reach, hips(0.18, 0.16, 0.02), "strike"), (5, merge(reach, arm("r", 0.02, 1, 0.08, -0.04, 1, 0.12)), hips(0.18, 0.17, 0.02), "strike"), (9, rip, hips(0.16, -0.12, -0.03), "snap"),
            (12, merge(rip, coat(12, -8)), hips(0.17, -0.13, -0.03), "settle"), (19, held, hips(0.06, -0.02)), (31, merge(held, coat(3)), hips(0.05, -0.02)), (42, READY, DOWN)]
    return _clip(armature, "r", 42, keys, markers={"fire": 4})


def r4(armature):
    # Somebody else's ultimate, in his hands: two arms draw one circle, big, from the hips, up one side and down the
    # other; they meet at his heart, and the clasped fists throw it.
    a = merge(plant((0.20, 0.22, 16), (0.22, -0.20, 45)), body(-50, lean=14, side=-10, hips=0.6, curl=6), arm("r", 0.75, -0.10, -0.65, 0.60, 0.35, -0.72), arm("l", 0.30, 0.65, 0.70, -0.10, 0.45, 0.90), coat(6, -6))
    b = merge(plant((0.20, 0.22, 6), (0.22, -0.20, 45, 0.5)), body(10, lean=-6, side=6, hips=0.6, curl=-10), arm("r", 0.55, 0.20, 0.80, 0.05, 0.25, 0.97), arm("l", 0.80, 0.15, -0.55, 0.55, 0.55, -0.62), coat(10, 6))
    pull = merge(plant((0.20, 0.24, 6), (0.22, -0.24, 55)), body(-54, lean=6, side=-4, hips=0.6, curl=4), arm("r", 0.65, -0.60, -0.25, -0.65, 0.55, 0.30), arm("l", 0.35, 0.45, -0.60, -0.75, -0.20, 0.45), coat(3, -5))
    hit = merge(plant((0.20, 0.50, 10), (0.20, -0.30, 20, 1.0)), body(14, lean=26, hips=0.6, curl=4), arm("r", -0.04, 1, 0.05, -0.12, 1, 0.08), arm("l", -0.04, 1, 0.0, -0.12, 1, 0.04), coat(24))
    keys = [(0, READY, DOWN), (2, a, hips(0.20, 0.0, -0.05)), (4, b, hips(0.06, 0.0, 0.04)), (6, pull, hips(0.17, -0.10, -0.03), "strike"), (9, hit, hips(0.20, 0.18), "settle"),
            (16, merge(hit, body(18, lean=27, hips=0.6, curl=5), coat(6)), hips(0.20, 0.17)), (27, READY, DOWN)]
    return _clip(armature, "r4", 27, keys, markers={"fire": 9}, jolts=[(9, 0.4)])


SIT = merge({"ik_foot_l": clips.ik(at(0.16, 0.30, champion.ankle(), "l")), "thigh_r": (8, 0, 0), "calf_r": (110, 0, 0), "foot_r": (40, 0, 0)},
            hand("l", at(0.04, 0.32, 1.02, "l"), aim=at(-0.6, 0.4, 0.6, "l")), hand("r", at(0.04, 0.32, 1.02, "r"), aim=at(-0.6, 0.4, 0.6, "r")),
            {"spine_01": (8, 0, 0), "head": (14, 0, 0)}, coat(-10))


def recall(armature):
    keys = [(0, IDLE, None), (15, SIT, {"pelvis": (0, 0.04, -0.46)}), (45, merge(SIT, {"head": (18, 0, 0)}), {"pelvis": (0, 0.04, -0.45)}),
            (75, SIT, {"pelvis": (0, 0.04, -0.46)}), (90, IDLE, None)]
    return _clip(armature, "recall", 90, keys, markers={"loop_in": 15, "loop_out": 75})


def death(armature):
    hit = merge(feet((0.12, -0.04), (0.14, -0.22)), arm("l", 0.6, -0.2, 0.0, 0.5, 0.1, 0.2), arm("r", 0.6, -0.2, 0.0, 0.5, 0.1, 0.2),
                {"spine_01": (-14, 0, 0), "head": (-30, 0, 0)}, coat(-20))
    knees = merge({"thigh_l": (-6, 0, 0), "thigh_r": (0, 0, 0), "calf_l": (110, 0, 0), "calf_r": (110, 0, 0)}, arm("l", 0.3, 0.3, -0.9, 0.2, 0.4, -0.8),
                  arm("r", 0.3, 0.3, -0.9, 0.2, 0.4, -0.8), {"spine_01": (24, 0, 0), "head": (20, 0, 0)}, coat(-6))
    down = merge({"thigh_l": (-20, 0, 0), "thigh_r": (-12, 0, 0), "calf_l": (40, 0, 0), "calf_r": (24, 0, 0)}, arm("l", 0.9, 0.2, 0.2, 0.8, 0.4, 0.1),
                 arm("r", 0.5, 0.6, 0.4, 0.3, 0.8, 0.3), {"pelvis": (-76, 16, 0), "head": (18, 0, -14)}, coat(-30))
    keys = [(0, IDLE, None), (6, hit, {"pelvis": (0, 0.06, -0.02)}, "settle"), (15, knees, {"pelvis": (0, 0.02, -0.5)}, "snap"),
            (25, down, {"pelvis": (0, 0.45, -0.82)}, "snap"), (34, down, {"pelvis": (0, 0.47, -0.84)})]
    return _clip(armature, "death", 34, keys)


def respawn(armature):
    keys = [(0, SIT, {"pelvis": (0, 0.04, -0.46)}, "settle"), (12, merge(IDLE, {"head": (-10, 0, 0)}), {"pelvis": (0, 0, -0.02)}), (24, IDLE, None)]
    return _clip(armature, "respawn", 24, keys)


def select(armature):
    # Snaps his fingers by his face: both palms flare; he spreads his arms, grinning.
    snap = merge(STAND, arm("r", 0.3, 0.6, 0.2, -0.5, 0.4, 0.75), arm("l", 0.5, -0.1, -0.6, -0.4, 0.4, 0.3), {"head": (-8, 0, -12)}, coat(2))
    wide = merge(STAND, arm("l", 1, 0.3, 0.3, 1, 0.4, 0.4), arm("r", 1, 0.3, 0.3, 1, 0.4, 0.4), {"spine_02": (-8, 0, 0), "head": (-18, 0, 0)}, coat(10))
    keys = [(0, IDLE, None), (10, snap, None), (13, merge(snap, arm("r", 0.3, 0.6, 0.25, -0.4, 0.5, 0.75)), None, "snap"), (24, wide, {"pelvis": (0, 0, 0.02)}),
            (40, merge(wide, {"head": (-22, 0, 6)}), {"pelvis": (0, 0, 0.02)}), (52, IDLE, None)]
    return _clip(armature, "select", 52, keys)


def emote_taunt(armature):
    # Flicks a spark off his fingertip at you, then blows on the finger.
    aim_ = merge(IDLE, arm("r", 0.15, 1, 0.2, 0.05, 1, 0.2))
    blow = merge(IDLE, arm("r", 0.2, 0.6, 0.0, -0.4, 0.4, 0.8), {"head": (6, 0, 0)})
    keys = [(0, IDLE, None), (8, aim_, None), (10, merge(aim_, arm("r", 0.15, 1, 0.3, 0.05, 1, 0.4)), None, "snap"), (22, blow, None), (32, blow, None), (42, IDLE, None)]
    return _clip(armature, "emote_taunt", 42, keys)


def emote_joke(armature):
    # Warms his hands at his own palm-fire, rubbing them.
    rub = merge(STAND, hand("l", at(0.06, 0.32, 1.25, "l"), aim=at(-0.6, 0.6, 0.3, "l")), hand("r", at(0.06, 0.32, 1.25, "r"), aim=at(-0.6, 0.6, 0.3, "r")),
                {"spine_01": (8, 0, 0), "head": (6, 0, 0)}, coat(2))
    keys = [(0, IDLE, None), (10, rub, None)]
    for i, f in enumerate(range(14, 38, 4)):
        keys.append((f, merge(rub, hand("l", at(0.06, 0.32 + (0.04 if i % 2 else -0.04), 1.25, "l"), aim=at(-0.6, 0.6, 0.3, "l"))), None))
    keys.append((48, IDLE, None))
    return _clip(armature, "emote_joke", 48, keys)


def emote_laugh(armature):
    keys = [(0, IDLE, None)]
    for i in range(1, 9):
        s = 1.0 if i % 2 else 0.5
        keys.append((4 * i, merge(IDLE, {"spine_01": (-8 * s, 0, 0), "spine_02": (-6 * s, 0, 0), "head": (-22 * s, 0, 0)}, sym("clavicle", 0, -5 * s, 0)), None))
    keys.append((40, IDLE, None))
    return _clip(armature, "emote_laugh", 40, keys)


def emote_dance(armature):
    # A swaggering hip-sway, palms burning held high.
    up = merge(arm("l", 0.5, 0.2, 0.75, 0.3, 0.2, 0.9), arm("r", 0.5, 0.2, 0.75, 0.3, 0.2, 0.9))
    a = merge(up, feet((0.13, 0.06), (0.15, -0.06)), {"pelvis": (0, -10, 14), "spine_01": (0, 8, 0)}, coat(4, 8))
    b = merge(up, feet((0.15, 0.06), (0.13, -0.06)), {"pelvis": (0, 10, -14), "spine_01": (0, -8, 0)}, coat(4, -8))
    keys = [(0, a, {"pelvis": (0.04, 0, -0.03)}), (12, merge(up, STAND), {"pelvis": (0, 0, 0.0)}), (24, b, {"pelvis": (-0.04, 0, -0.03)}),
            (36, merge(up, STAND), {"pelvis": (0, 0, 0.0)})]
    return _clip(armature, "emote_dance", 48, keys, loop=True)


OWN = [idle, idle_fidget_1, idle_fidget_2, idle_ready, walk, run, run_fast, attack_1, attack_2, attack_3, attack_4, q, q4, w, w4, e, r, r4,
       recall, death, respawn, select, emote_taunt, emote_joke, emote_laugh, emote_dance]


def _extras(armature):
    rig.add_chain(armature, "coat", "pelvis", COAT)


def build(only=None):
    return champion.build("ember", SHAPE, parts, OWN, 1.85, extras=_extras, only=only, shared=champion.SHARED + ["attack_melee_alt"], cloth={"coat": dict(stiffness=0.24, inertia=0.86)})


if __name__ == "__main__":
    champion.main(build)
