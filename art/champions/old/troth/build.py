# SPDX-License-Identifier: AGPL-3.0-or-later
"""Troth's moves: the generator for her clips, on a plain body (her model is forged from
`art/champions/troth/troth.champion.ron`, which takes its moves from this pack).

    blender -b --python art/champions/old/troth/build.py -- --out art/champions/old/troth/troth.blend

Combat style (24): the maypole. The distaff stands where she sets it and she turns about it. She
is old, tall and straight-backed, and never hurries her feet; all her speed is in the spindle, which
she lets out, whirls round herself and throws like a rope dart: the hip, the shoulder, a loop of
cord off the elbow, and the point is gone while her other hand hasn't moved. What she throws she
then *pulls on*: every blow ends with the cord drawn tight across her body.
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

from mftr_blender import champion, mesh  # noqa: E402
from mftr_blender.clips import at, ik, merge  # noqa: E402
from mftr_blender.combat import arm, body, fist, hips, plant, via  # noqa: E402
from mftr_blender.library import _clip, gait  # noqa: E402

# --- Poses ----------------------------------------------------------------------------------

def distaff(out=0.38, fwd=0.20, up=0.96, aim=(0.1, 1.0, 0.0), pole=(1.0, -0.6, -0.5)):
    """Her left hand on the distaff, which hangs upright from it."""
    return fist("l", (out, fwd, up), aim=aim, pole=pole)


def spindle(out, fwd, up, aim=(0.0, 0.3, -1.0), pole=(1.0, -0.6, -0.4)):
    """Her right hand, with the spindle, its point along `aim`."""
    return fist("r", (out, fwd, up), aim=aim, pole=pole)


GRIP_L = {"fingers_l": (70, 0, 0), "thumb_l": (35, 0, 0)}
GRIP_R = {"fingers_r": (62, 0, 0), "thumb_r": (32, 0, 0)}
OPEN_R = {"fingers_r": (-10, 0, 0), "thumb_r": (-10, 0, 0)}
HANDS = merge(GRIP_L, GRIP_R)

STAND = plant((0.11, 0.03, 12), (0.12, -0.05, 14))
IDLE = merge(STAND, body(-6, lean=2, nod=4), distaff(), spindle(0.30, 0.10, 0.86), HANDS)
# Side on behind the distaff, the spindle hand low and back.
READY = merge(plant((0.15, 0.20, 4), (0.17, -0.18, 38, 0.2)), body(-28, lean=7, hips=0.5, nod=2), distaff(0.30, 0.34, 1.00),
              spindle(0.34, -0.04, 0.92, (0.2, 0.5, -0.8)), HANDS)
DOWN = hips(0.07)


def _whirl(base, r, up, phase, fwd=0.12, out=0.36):
    """The spindle hand going round, its point thrown outward: one step of a whirl."""
    a = 2 * math.pi * phase
    return merge(base, spindle(out, fwd + r * math.cos(a), up + r * math.sin(a), (0.25, math.cos(a), math.sin(a) - 0.2)))


def idle(armature):
    # She spins: the hand dips, twirls the spindle, and rises drawing out the thread, slowly.
    low = merge(IDLE, spindle(0.28, 0.16, 0.84), body(-6, lean=5, nod=12))
    draw = merge(IDLE, spindle(0.22, 0.22, 1.18), body(-8, lean=1, nod=-2, tilt=3))
    keys = [(0, IDLE, hips(0.015)), (16, low, hips(0.02)), (19, merge(low, {"fingers_r": (20, 0, 0)}), hips(0.02), "snap"), (22, low, hips(0.02)),
            (56, draw, hips(0.005)), (66, draw, hips(0.008)), (90, IDLE, hips(0.015))]
    return _clip(armature, "idle", 90, keys, loop=True)


def idle_fidget_1(armature):
    # Bites the thread through and looks over what she has spun.
    bite = merge(IDLE, spindle(0.04, 0.24, 1.56, (-0.3, 0.2, 1.0)), body(-4, lean=5, nod=8, tilt=-10))
    look = merge(IDLE, spindle(0.10, 0.42, 1.36, (-0.4, 0.3, 1.0)), body(-6, lean=3, nod=12, tilt=6))
    keys = [(0, IDLE, None), (12, bite, None), (15, merge(bite, body(-4, lean=2, nod=-6, tilt=8)), None, "snap"), (24, look, None), (38, look, None), (52, IDLE, None)]
    return _clip(armature, "idle_fidget_1", 52, keys)


def idle_fidget_2(armature):
    # Looks from one side to the other along the thread, as if measuring two people.
    keys = [(0, IDLE, None), (14, merge(IDLE, body(-10, lean=2, look=44, nod=4)), None), (28, merge(IDLE, body(-10, lean=2, look=44, nod=4)), None),
            (40, merge(IDLE, body(4, lean=2, look=-42, nod=4)), None), (54, merge(IDLE, body(4, lean=2, look=-42, nod=-2)), None), (66, IDLE, None)]
    return _clip(armature, "idle_fidget_2", 66, keys)


def idle_ready(armature):
    # Nothing moves but the spindle, turning small slow circles at her hip.
    keys = [(4 * i, _whirl(READY, 0.045, 0.92, -0.25 - i / 12, fwd=0.0, out=0.36), hips(0.07 + 0.008 * math.sin(math.pi * i / 6))) for i in range(12)]
    return _clip(armature, "idle_ready", 48, keys, loop=True)


def _run_upper(lean, swing):
    # The distaff is carried across her like a crook; the spindle hand trails and swings.
    def upper(p):
        c = math.cos(2 * math.pi * p)
        return merge(distaff(0.30, 0.30 - 0.05 * swing * c, 1.08 + 0.02 * math.sin(4 * math.pi * p)),
                     spindle(0.32, 0.04 + 0.20 * swing * c, 0.94 + 0.05 * swing * abs(c), (0.15, 0.2 + 0.5 * c, -1.0)), HANDS, {"head": (-lean * 0.5, 0, 0)})
    return upper


def walk(armature):
    keys = gait(32, 0.92, contact=0.6, lift=0.09, bob=0.018, lean=4, twist=7, width=0.09, upper=_run_upper(4, 0.5))
    return _clip(armature, "walk", 32, keys, loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=144.0)


def run(armature):
    # Long level strides under the apron: the head stays at one height.
    keys = gait(20, 1.0, contact=0.45, lift=0.17, bob=0.026, lean=11, twist=10, width=0.08, crouch=0.03, upper=_run_upper(11, 1.0))
    return _clip(armature, "run", 20, keys, loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=330.0)


def run_fast(armature):
    keys = gait(16, 1.0, contact=0.40, lift=0.22, bob=0.032, lean=17, twist=12, width=0.08, crouch=0.04, upper=_run_upper(17, 1.2))
    return _clip(armature, "run_fast", 16, keys, loop=True, markers={"foot_l": 0, "foot_r": 8}, stride_speed=460.0)


# --- Blows ----------------------------------------------------------------------------------

BACK = plant((0.15, 0.20, 4), (0.18, -0.22, 44))
FORE = plant((0.15, 0.34, 2), (0.16, -0.24, 30, 0.9))


def _drawn(turn=-34, tilt=0):
    """The cord drawn tight across her: the hand home by her hip, the shoulder back, chin up."""
    return merge(BACK, body(turn, lean=0, side=-3, hips=0.5, nod=-4, tilt=tilt), distaff(0.30, 0.36, 1.02), spindle(0.40, -0.16, 1.02, (-0.3, 1.0, 0.0)), HANDS)


def attack_1(armature):
    # A whirl at her side and out underhand.
    lift = merge(BACK, body(-38, lean=2, hips=0.5), distaff(0.30, 0.34, 1.02), spindle(0.42, -0.06, 1.24, (0.3, -0.2, 1.0)), HANDS)
    back = merge(BACK, body(-52, lean=5, side=-4, hips=0.5), distaff(0.30, 0.32, 1.00), spindle(0.38, -0.34, 0.88, (0.2, -1.0, -0.3)), HANDS)
    out = merge(FORE, body(22, lean=12, hips=0.55), distaff(0.34, 0.30, 1.00), spindle(0.10, 0.62, 1.20, (0.0, 1.0, 0.1)), GRIP_L, OPEN_R)
    keys = [(0, READY, DOWN), (3, lift, hips(0.05)), (7, back, hips(0.10, -0.06), "strike"), (10, out, hips(0.11, 0.12), "settle"), (13, out, hips(0.11, 0.12), "snap"),
            (17, _drawn(), hips(0.07, -0.05)), (20, _drawn(), hips(0.07, -0.05)), (28, READY, DOWN)]
    return _clip(armature, "attack_1", 28, keys, markers={"fire": 10})


def attack_2(armature):
    # The answer: round behind her neck and off the elbow, flat across.
    wrap = merge(BACK, body(26, lean=4, hips=0.5, side=4), distaff(0.32, 0.30, 1.02), spindle(-0.10, 0.20, 1.46, (-1.0, -0.4, 0.2), pole=(0.8, 0.6, 0.0)), HANDS)
    elbow = merge(BACK, body(34, lean=6, hips=0.5, side=5), distaff(0.32, 0.30, 1.00), spindle(-0.16, 0.16, 1.32, (-1.0, 0.1, -0.2), pole=(0.8, 0.8, 0.1)), HANDS)
    out = merge(FORE, body(-30, lean=10, hips=0.55, side=-3), distaff(0.30, 0.32, 1.00), spindle(0.42, 0.50, 1.30, (0.25, 1.0, 0.0)), GRIP_L, OPEN_R)
    keys = [(0, READY, DOWN), (4, wrap, hips(0.05)), (7, elbow, hips(0.09, -0.04), "strike"), (10, out, hips(0.10, 0.10), "settle"), (13, out, hips(0.10, 0.10), "snap"),
            (17, _drawn(-40, 5), hips(0.07, -0.05)), (20, _drawn(-40, 5), hips(0.07, -0.05)), (28, READY, DOWN)]
    return _clip(armature, "attack_2", 28, keys, markers={"fire": 10})


def q(armature):
    # Spindle: the whole cord. She plants the distaff, turns her back on them round it, and comes
    # out of the turn with the throw at full reach; then feels for the bite on the line.
    coil = merge(plant((0.16, 0.22, -6), (0.20, -0.22, 60, 0.4)), body(-74, lean=4, side=-6, hips=0.55), distaff(0.24, 0.40, 1.02), spindle(0.40, -0.44, 1.10, (0.3, -1.0, 0.1)), HANDS)
    cast = merge(plant((0.14, 0.36, 0), (0.15, -0.26, 24, 1.0)), body(40, lean=22, side=2, hips=0.55, nod=-2), distaff(0.40, 0.16, 0.96), spindle(0.02, 0.72, 1.30, (0.0, 1.0, 0.0)), GRIP_L, OPEN_R)
    feel = merge(cast, body(30, lean=14, hips=0.55, tilt=-8), spindle(0.10, 0.56, 1.26, (0.0, 1.0, 0.1)), GRIP_R)
    keys = [(0, READY, DOWN), (4, coil, hips(0.11, -0.08), "ease"), (5, coil, hips(0.12, -0.09), "strike"), (8, cast, hips(0.14, 0.17), "settle"), (13, cast, hips(0.14, 0.17), "snap"),
            (16, feel, hips(0.14, 0.12)), (21, feel, hips(0.14, 0.12)), (31, READY, DOWN)]
    return _clip(armature, "q", 31, keys, markers={"fire": 8}, jolts=[(8, 0.3)])


def q2(armature):
    # The other end: back over the shoulder, the wrong way round, and off she lets it.
    over = merge(plant((0.17, 0.16, 20), (0.18, -0.14, 20, 0.5)), body(38, lean=-4, side=5, hips=0.5, nod=-4), distaff(0.36, 0.24, 1.02), spindle(-0.06, 0.02, 1.78, (-0.5, -1.0, 0.3), pole=(1.0, 0.4, 0.4)), HANDS)
    cast = merge(plant((0.15, 0.36, 0), (0.18, -0.26, 36, 0.9)), body(-44, lean=20, side=-4, hips=0.55), distaff(0.24, 0.38, 0.98), spindle(0.44, 0.56, 1.22, (0.2, 1.0, -0.1)), GRIP_L, OPEN_R)
    tie = merge(_drawn(-20, -6), spindle(0.16, 0.20, 1.24, (-1.0, 0.3, 0.2)))
    keys = [(0, READY, DOWN), (4, over, hips(0.02, -0.03)), (5, over, hips(0.02, -0.04), "strike"), (8, cast, hips(0.15, 0.15), "settle"), (12, cast, hips(0.15, 0.15), "snap"),
            (16, tie, hips(0.07)), (21, tie, hips(0.07)), (30, READY, DOWN)]
    return _clip(armature, "q2", 30, keys, markers={"fire": 8}, jolts=[(8, 0.3)])


def w(armature):
    # Handfast (upper body, an instant): the hand is held out palm up, and then laid on her heart.
    give = merge(body(14, lean=8, hips=0.0, nod=4), distaff(), fist("r", (0.16, 0.60, 1.34), aim=(0.1, 1.0, 0.3), pole=(1.0, -0.2, -0.8)), GRIP_L, OPEN_R)
    heart = merge(body(-8, lean=6, hips=0.0, nod=16), distaff(), fist("r", (-0.03, 0.20, 1.40), aim=(-1.0, 0.1, 0.35), pole=(1.0, 0.1, -0.6)), HANDS)
    keys = [(0, give, None, "strike"), (2, give, None), (7, give, None), (12, heart, None, "settle"), (18, heart, None), (27, IDLE, None)]
    return _clip(armature, "w", 27, keys, layer="upper", markers={"fire": 2})


def w2(armature):
    # Given away: from her heart out to the side, to somebody else.
    heart = merge(body(-8, lean=6, hips=0.0, nod=12), distaff(), fist("r", (-0.03, 0.22, 1.38), aim=(-1.0, 0.1, 0.35), pole=(1.0, 0.1, -0.6)), HANDS)
    away = merge(body(-26, lean=4, hips=0.0, look=-30), distaff(), fist("r", (0.62, 0.36, 1.36), aim=(1.0, 0.5, 0.2), pole=(0.6, -0.4, -1.0)), GRIP_L, OPEN_R)
    keys = [(0, heart, None, "strike"), (3, away, None, "settle"), (13, away, None), (23, IDLE, None)]
    return _clip(armature, "w2", 23, keys, layer="upper", markers={"fire": 2})


def e(armature):
    # Haul: every cord is taken round the distaff, and she sits back on it with all her weight.
    gather = merge(plant((0.17, 0.30, 0), (0.20, -0.20, 40)), body(30, lean=18, hips=0.5), distaff(0.22, 0.42, 1.04), fist("r", (0.02, 0.62, 1.16), aim=(-0.2, 1.0, 0.0)), GRIP_L, OPEN_R)
    wrap = merge(gather, body(16, lean=14, hips=0.5, nod=4), fist("r", (-0.14, 0.54, 1.22), aim=(-1.0, 0.4, 0.0), pole=(1.0, 0.2, -0.3)), GRIP_R)
    taut = merge(plant((0.18, 0.34, 0), (0.21, -0.24, 44)), body(4, lean=4, hips=0.5, curl=6), distaff(0.20, 0.46, 1.06), fist("r", (0.12, 0.40, 1.14), aim=(-0.4, 1.0, 0.0)), HANDS)
    haul = merge(plant((0.16, 0.36, 0, 0.0), (0.17, -0.28, 40)), body(-62, lean=-16, side=-6, hips=0.5, curl=8, nod=6), distaff(0.18, 0.30, 1.12), fist("r", (0.44, -0.36, 1.00), aim=(0.1, 1.0, 0.2), pole=(0.8, -1.0, 0.0)), HANDS)
    keys = [(0, READY, DOWN), (4, gather, hips(0.12, 0.08), "snap"), (8, wrap, hips(0.13, 0.08)), (12, taut, hips(0.15, -0.02), "strike"), (15, haul, hips(0.22, -0.18), "settle"),
            (21, haul, hips(0.22, -0.18)), (32, READY, DOWN)]
    return _clip(armature, "e", 32, keys, markers={"fire": 15}, jolts=[(15, 0.8)])


def r(armature):
    # The Banns: the distaff is lifted off the ground for the only time, the spindle whirls once
    # over her head, and is cast down the length of the field; then the staff comes down.
    high = merge(plant((0.12, 0.10, 10, 0.6), (0.13, -0.08, 20, 0.8)), body(-30, lean=-8, hips=0.5, nod=-12), distaff(0.42, 0.18, 1.42), spindle(0.26, -0.10, 1.96, (0.3, -1.0, 0.4), pole=(1.0, -0.3, 0.3)), HANDS)
    whirl = merge(high, body(-52, lean=-6, hips=0.5, nod=-8), spindle(0.44, -0.24, 1.84, (1.0, -0.6, 0.2), pole=(1.0, -0.3, 0.2)), via("r", 0.6, 0.2, 1.0))
    cast = merge(plant((0.15, 0.38, 0), (0.16, -0.26, 26, 1.0)), body(44, lean=30, hips=0.55, nod=-4), distaff(0.46, 0.04, 1.20), spindle(0.04, 0.72, 1.24, (0.0, 1.0, -0.1)), GRIP_L, OPEN_R)
    stand = merge(plant((0.16, 0.30, 0), (0.18, -0.20, 30)), body(-4, lean=4, hips=0.5, nod=-8), distaff(0.28, 0.42, 0.98), fist("r", (0.56, 0.22, 1.46), aim=(0.6, 0.4, 0.8), pole=(0.6, -0.4, -1.0)), GRIP_L, OPEN_R)
    keys = [(0, READY, DOWN), (4, high, hips(-0.02), "ease"), (6, whirl, hips(-0.02, -0.04), "strike"), (9, cast, hips(0.16, 0.18), "settle"), (15, cast, hips(0.16, 0.18), "snap"),
            (19, stand, hips(0.08, 0.04)), (27, stand, hips(0.07, 0.04)), (38, READY, DOWN)]
    return _clip(armature, "r", 38, keys, markers={"fire": 9}, jolts=[(9, 0.4), (19, 0.8)])


# --- The rest ------------------------------------------------------------------------------

KNEEL = merge({"ik_foot_l": ik(at(0.14, 0.26, champion.ankle(), "l")), "thigh_r": (8, 0, 0), "calf_r": (110, 0, 0), "foot_r": (40, 0, 0)},
              body(0, lean=16, nod=14), distaff(0.36, 0.34, 0.70), HANDS)


def recall(armature):
    # Kneels and winds the cord back on the spindle, over and over.
    def wind(p):
        a = 2 * math.pi * p
        return merge(KNEEL, fist("r", (0.02 + 0.07 * math.cos(a), 0.40 + 0.04 * math.sin(a), 0.84 + 0.08 * math.sin(a)), aim=(-0.8, 0.6, 0.0)))
    low = {"pelvis": (0, 0.04, -0.46)}
    keys = [(0, IDLE, None), (15, wind(0), low)] + [(15 + 5 * i, wind(i / 4), low) for i in range(1, 13)] + [(90, IDLE, None)]
    return _clip(armature, "recall", 90, keys, markers={"loop_in": 15, "loop_out": 75})


def death(armature):
    # Holds on to the distaff to the last, and slides down it.
    cling = merge(STAND, body(10, lean=14, side=8, nod=16), distaff(0.24, 0.34, 1.20), fist("r", (-0.16, 0.34, 1.06), aim=(-1.0, 0.4, 0.0)), HANDS)
    knees = merge({"thigh_l": (-6, 0, 0), "thigh_r": (0, 0, 0), "calf_l": (110, 0, 0), "calf_r": (110, 0, 0)}, body(8, lean=22, side=8, nod=20), distaff(0.24, 0.40, 0.86),
                  fist("r", (-0.14, 0.38, 0.74), aim=(-1.0, 0.4, 0.0)), HANDS)
    down = merge({"thigh_l": (-30, 0, 0), "thigh_r": (-14, 0, 0), "calf_l": (70, 0, 0), "calf_r": (40, 0, 0)}, arm("l", 0.8, 0.5, 0.0, 0.7, 0.6, 0.0),
                 arm("r", 0.6, 0.7, 0.1, 0.5, 0.8, 0.0), {"pelvis": (-70, -18, 0), "head": (20, 0, 16)})
    keys = [(0, IDLE, None), (7, cling, hips(0.06)), (12, cling, hips(0.10)), (20, knees, {"pelvis": (0, 0, -0.5)}), (25, knees, {"pelvis": (0, 0, -0.5)}, "snap"),
            (34, down, {"pelvis": (0, 0.44, -0.84)}), (40, down, {"pelvis": (0, 0.45, -0.85)})]
    return _clip(armature, "death", 40, keys)


def respawn(armature):
    keys = [(0, merge(KNEEL, fist("r", (0.10, 0.40, 0.80), aim=(-0.6, 0.8, 0.0))), {"pelvis": (0, 0.04, -0.46)}, "settle"), (16, merge(IDLE, body(-6, lean=-2, nod=-6)), hips(0.0)), (28, IDLE, None)]
    return _clip(armature, "respawn", 28, keys)


def select(armature):
    # Draws the thread out between her hands, and snaps it tight.
    near = merge(STAND, body(-10, lean=6, nod=14), distaff(0.18, 0.34, 1.20), fist("r", (0.02, 0.38, 1.24), aim=(-0.6, 0.8, 0.2)), HANDS)
    wide = merge(STAND, body(-14, lean=-2, nod=-8), distaff(0.30, 0.34, 1.22), fist("r", (0.56, 0.36, 1.50), aim=(0.4, 0.6, 0.9), pole=(0.6, -0.4, -1.0)), HANDS)
    keys = [(0, IDLE, None), (12, near, hips(0.03)), (18, near, hips(0.03), "strike"), (22, wide, hips(0.0), "settle"), (38, wide, hips(0.0)), (52, IDLE, None)]
    return _clip(armature, "select", 52, keys, jolts=[(22, 0.3)])


def emote_taunt(armature):
    # Measures them with the thread, arm's length, and shakes her head.
    size = merge(IDLE, body(-16, lean=2, nod=2), spindle(0.10, 0.62, 1.42, (0.0, 0.2, -1.0)))
    keys = [(0, IDLE, None), (12, size, None), (22, size, None), (27, merge(size, body(-16, lean=0, look=16, nod=8)), None), (32, merge(size, body(-16, lean=0, look=-16, nod=8)), None),
            (37, merge(size, body(-16, lean=0, look=14, nod=8)), None), (50, IDLE, None)]
    return _clip(armature, "emote_taunt", 50, keys)


def emote_joke(armature):
    # The spindle goes down and up on its cord like a toy, higher each time; then it stays down, she
    # bends right over it, looks up, and throws her hand out: well, that was that.
    up = merge(IDLE, body(-14, lean=-4, nod=-6), spindle(0.26, 0.40, 1.42))
    top = merge(IDLE, body(-18, lean=-10, nod=-16), spindle(0.28, 0.42, 1.62))
    low = merge(IDLE, body(-8, lean=12, nod=24), spindle(0.24, 0.40, 0.88))
    bent = merge(IDLE, body(-12, lean=40, nod=34, tilt=18), spindle(0.24, 0.48, 0.74))
    told = merge(IDLE, body(14, lean=-8, nod=-10, tilt=-16), spindle(0.62, 0.22, 1.24, (0.6, 0.6, 0.4)))
    keys = [(0, IDLE, None), (6, up, None), (11, low, hips(0.03), "snap"), (16, up, None), (21, low, hips(0.04), "snap"),
            (26, top, hips(-0.01)), (32, low, hips(0.05), "snap"), (40, bent, hips(0.10)), (52, bent, hips(0.10)),
            (60, told, hips(0.0)), (72, told, hips(0.01)), (82, IDLE, None)]
    return _clip(armature, "emote_joke", 82, keys)


def emote_laugh(armature):
    # Head back and shaking, a hand to her middle; then it doubles her up over the distaff.
    keys = [(0, IDLE, None)]
    held = spindle(0.16, 0.26, 1.08, (0.9, 0.2, -0.3))
    for i in range(6):
        s = 1.0 if i % 2 == 0 else 0.0
        keys.append((6 + 4 * i, merge(IDLE, body(-8, lean=-10 - 8 * s, nod=-16 - 14 * s, side=4 * s), held), hips(0.015 + 0.03 * s)))
    for i in range(5):
        s = 1.0 if i % 2 == 0 else 0.0
        keys.append((32 + 4 * i, merge(IDLE, body(-4, lean=20 + 9 * s, nod=16 + 10 * s, side=-3 * s), held), hips(0.05 + 0.03 * s)))
    keys.append((60, IDLE, None))
    return _clip(armature, "emote_laugh", 60, keys)


def emote_dance(armature):
    # Round the maypole: the distaff stays, she steps about it, the spindle whirling overhead.
    keys = []
    for i in range(16):
        p = i / 16
        a, s = 2 * math.pi * p, math.sin(4 * math.pi * p)
        keys.append((3 * i, merge(plant((0.12, 0.10 * s, 10, max(0, s), 0.09 * max(0, s)), (0.13, -0.10 * s, 10, max(0, -s), 0.09 * max(0, -s))),
                                  body(22 * math.sin(a), lean=-2, side=6 * s, look=0, tilt=8 * s), distaff(0.36, 0.26, 1.10 + 0.03 * abs(s)),
                                  spindle(0.26 + 0.12 * math.cos(2 * a), 0.12 + 0.12 * math.sin(2 * a), 1.80, (math.cos(2 * a), math.sin(2 * a), 0.4)), HANDS), hips(0.03 - 0.02 * abs(s), 0, 0.03 * s)))
    return _clip(armature, "emote_dance", 48, keys, loop=True)


OWN = [idle, idle_fidget_1, idle_fidget_2, idle_ready, walk, run, run_fast, attack_1, attack_2, q, q2, w, w2, e, r,
       recall, death, respawn, select, emote_taunt, emote_joke, emote_laugh, emote_dance]


def build(only=None):
    return champion.build("troth", None, mesh.parts, OWN, 1.85, only=only, detail=1, shared=champion.SHARED + ["attack_melee_alt"])


if __name__ == "__main__":
    champion.main(build)
