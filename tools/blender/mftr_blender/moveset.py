# SPDX-License-Identifier: AGPL-3.0-or-later
"""The creator's own moves' clips (20 §8.2, `art/library/biped/moves.ron`), on the shared biped
library: `move_<name>` (a dash: `move_<name>_start`, `_travel`, `_land`), and what a recast or a
white-hot version plays, `move_<name>2`, `3` and `4`, which each start where the one before left
the body.

Weight first (14 §3): every move loads before it acts (a crouch, a coil, a step back), the hips
and chest lead the arms and the arms lead the hands, the blow lands on a held frame, and the
body settles out of it. Timing follows the sim (10 §4.3): a cast with a windup maps the windup
to `[0, fire]`; an instant cast (shields, buffs, blinks, lunges, dashes) plays from `fire` on, so
those put their action after `fire`.

    blender -b art/library/biped/biped_library.blend --python tools/blender/run.py -- moves

adds (or replaces) them in the library file, which is the source of truth for the rest.
"""

import math

from . import kinetics, library
from .clips import aim, merge, sym
from .library import arms

# A ready stance: knees soft, feet apart, the weight low.
STANCE = merge(sym("thigh", -10, 0, 0), sym("calf", 18, 0, 0), sym("foot", -8, 0, 0), {"spine_01": (6, 0, 0)})
READY = merge(STANCE, arms((0.3, 0.12, -1), (0.2, 0.45, -0.8)))
# Arms raised in front: the way through for a swing from the hips to over the head (an arm
# swung 180° in one key would go the short way, out to the side).
FRONT = arms((0.2, 1, 0.1), (0.1, 1, 0.3))
# (On a thigh the second angle is a twist and the third swings the leg out.)
WIDE = merge({"thigh_l": (-8, 0, 12), "thigh_r": (-8, 0, -12), "calf_l": (24, 0, 0), "calf_r": (24, 0, 0), "foot_l": (-14, -10, 0),
              "foot_r": (-14, 10, 0)})


def _clip(arm, name, frames, keys, loop=False, markers=None):
    """`library._clip`, the key whose whip lands on `fire` leaving as a `strike` (24): the
    blow goes up the body from the hips instead of every joint at once."""
    fire = (markers or {}).get("fire")
    keys = [tuple(k) for k in keys]
    for i, k in enumerate(keys[:-1]):
        if len(k) > 3 and k[3] == "whip" and keys[i + 1][0] == fire:
            keys[i] = (*k[:3], "strike")
    return library._clip(arm, name, frames, keys, loop=loop, markers=markers)


def whirlwind(arm):
    # Area round the caster, 300 ms windup (fire 9): coils right with the weapon arm wrapped
    # across the body, then unwinds into two full turns, arms flung out, and decelerates.
    coil = merge(WIDE, arms((0.1, 0.6, -0.4), (-0.6, 0.6, -0.2), (0.9, 0.0, -0.3), (0.6, 0.6, 0.0)),
                 {"spine_01": (10, 0, -24), "spine_02": (6, 0, -18), "chest": (4, 0, -12), "head": (-6, 0, 30)})
    # In the spin the weapon arm reaches out and leads, the off arm stays bent in close for
    # balance, the body leans into the turn and the knees sink; the head looks ahead of it.
    spin = merge(WIDE, {"calf_l": (34, 0, 0), "calf_r": (34, 0, 0), "thigh_l": (-16, 0, 12), "thigh_r": (-16, 0, -12)},
                 arms((0.5, -0.2, -0.8), (0.1, 0.7, -0.2), (1, 0.45, -0.3), (0.9, 0.7, -0.15)),
                 {"spine_01": (12, -6, 10), "spine_02": (6, -4, 8), "chest": (2, 0, 4), "head": (-6, 0, 20)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"),
            (9, merge(coil, {"pelvis": (0, 0, -60)}), {"pelvis": (0, 0.02, -0.1)}, "whip")]
    for i, f in enumerate(range(11, 27, 2)):
        keys.append((f, merge(spin, {"pelvis": (0, 0, -60 + 97.5 * (i + 1))}), {"pelvis": (0, 0, -0.08)}, "snap"))
    keys += [(29, merge(spin, {"pelvis": (0, 0, 720), "spine_01": (14, 0, 16)}), {"pelvis": (0, 0, -0.1)}, "settle"),
             (36, merge(READY, {"pelvis": (0, 0, 720)}), {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_whirlwind", 36, keys, markers={"fire": 9})


def shoulder_charge(arm):
    # Lunge (instant, fire 3): drops the right shoulder and drives through the target, arms
    # tucked, legs pumping, a held frame on contact, then shoves off it upright.
    drive_a = merge(arms((0.15, 0.4, -0.6), (-0.4, 0.6, 0.3), (0.5, -0.1, -0.8), (0.2, 0.7, 0.2)),
                    {"thigh_l": (-60, 0, 0), "calf_l": (60, 0, 0), "thigh_r": (20, 0, 0), "calf_r": (30, 0, 0), "foot_r": (20, 0, 0),
                     "spine_01": (26, 0, -18), "spine_02": (14, 0, -12), "chest": (6, 0, -8), "neck": (-14, 0, 10), "head": (-10, 0, 8)})
    drive_b = merge(drive_a, {"thigh_l": (20, 0, 0), "calf_l": (30, 0, 0), "foot_l": (20, 0, 0), "thigh_r": (-60, 0, 0), "calf_r": (60, 0, 0),
                              "foot_r": (0, 0, 0)})
    hit = merge(drive_a, {"spine_01": (20, 0, -24), "spine_02": (10, 0, -16), "head": (-14, 0, 14)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.04)}, "ease"), (3, merge(READY, {"spine_01": (20, 0, -12)}), {"pelvis": (0, 0, -0.1)}, "snap"),
            (6, drive_a, {"pelvis": (0, -0.08, -0.08)}, "snap"), (9, drive_b, {"pelvis": (0, -0.12, -0.06)}, "snap"),
            (12, hit, {"pelvis": (0, -0.14, -0.08)}, "hold"), (16, hit, {"pelvis": (0, -0.12, -0.07)}, "settle"),
            (30, READY, {"pelvis": (0, 0, -0.04)})]
    return _clip(arm, "move_shoulder_charge", 30, keys, markers={"fire": 3})


def hook_throw(arm):
    # Line, 400 ms windup (fire 12): whirls the chain overhead (the forearm circling, the body
    # coiling right), hurls it sidearm with a step, then hauls back on it with the whole body.
    def whirl(a):
        c, s = math.cos(a), math.sin(a)
        return merge(STANCE, arms((0.3, 0.1, -1), (0.2, 0.5, -0.6), (0.4, 0.0, 0.9), (0.6 * c, 0.6 * s, 0.5)),
                     {"spine_01": (-2, 0, -14), "spine_02": (-2, 0, -10), "head": (-6, 0, 14)})
    hurl = merge(arms((0.3, 0.3, -0.9), (0.1, 0.8, -0.3), (-0.2, 1, 0.1), (-0.3, 1, 0.0)),
                 {"thigh_l": (-30, 0, 0), "calf_l": (24, 0, 0), "thigh_r": (14, 0, 0), "calf_r": (20, 0, 0), "foot_r": (-24, 0, 0),
                  "spine_01": (12, 0, 20), "spine_02": (8, 0, 16), "chest": (4, 0, 10), "head": (-6, 0, -16)})
    haul = merge(arms((0.3, 0.5, -0.6), (0.0, 0.9, 0.2), (0.4, 0.3, -0.7), (0.1, 0.8, 0.2)),
                 {"thigh_l": (-14, 0, 0), "calf_l": (20, 0, 0), "thigh_r": (-4, 0, 0), "calf_r": (30, 0, 0),
                  "spine_01": (-14, 0, -4), "spine_02": (-8, 0, -4), "head": (6, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease")]
    for i, f in enumerate((3, 5, 7, 9)):
        keys.append((f, whirl(math.pi / 2 * (i + 1)), {"pelvis": (0, 0.01, -0.04)}, "snap"))
    keys += [(11, whirl(math.pi * 2.6), {"pelvis": (0, 0.03, -0.05)}, "whip"), (12, hurl, {"pelvis": (0, -0.08, -0.08)}, "hold"),
             (16, hurl, {"pelvis": (0, -0.08, -0.08)}, "ease"), (22, haul, {"pelvis": (0, 0.06, -0.08)}, "hold"),
             (26, haul, {"pelvis": (0, 0.07, -0.08)}, "settle"), (40, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_hook_throw", 40, keys, markers={"fire": 12})


def battle_cry(arm):
    # Support (instant, fire 2): plants wide, throws the chest out and roars up at the sky, both
    # fists clenched down and back; shakes with it; settles.
    roar = merge(WIDE, arms((0.6, -0.3, -0.7), (0.5, 0.2, 0.5)), sym("clavicle", 0, -8, 0),
                 {"spine_01": (-10, 0, 0), "spine_02": (-10, 0, 0), "chest": (-6, 0, 0), "neck": (-10, 0, 0), "head": (-22, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (2, merge(READY, {"spine_01": (14, 0, 0)}), {"pelvis": (0, 0, -0.1)}, "snap"),
            (7, roar, {"pelvis": (0, 0, -0.07)}, "hold")]
    for f in range(9, 23, 2):
        s = 1 if (f // 2) % 2 else -1
        keys.append((f, merge(roar, {"chest": (-6, 0, 2.5 * s), "head": (-22, 0, -3 * s)}), {"pelvis": (0, 0, -0.07)}, "snap"))
    keys += [(23, roar, {"pelvis": (0, 0, -0.07)}, "ease"), (36, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_battle_cry", 36, keys, markers={"fire": 2})


def vanish(arm):
    # Blink (instant, fire 2; the follow-through plays where they arrive): steps out of the dark
    # low, an arm still across the face as if behind a cloak, sweeps it away and rises.
    low = merge(sym("thigh", -50, 0, 0), sym("calf", 80, 0, 0), sym("foot", -30, 0, 0),
                arms((0.2, 0.6, -0.3), (-0.8, 0.3, 0.5), (0.4, 0.2, -0.9), (0.3, 0.6, -0.3)),
                {"spine_01": (24, 0, 0), "spine_02": (14, 0, 0), "head": (14, 0, -10)})
    sweep = merge(STANCE, arms((0.9, 0.3, -0.1), (1, 0.2, 0.1), (0.3, 0.1, -1), (0.2, 0.4, -0.8)), {"spine_01": (6, 0, 10), "head": (-4, 0, 6)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (2, low, {"pelvis": (0, 0, -0.36)}, "hold"), (8, low, {"pelvis": (0, 0, -0.34)}, "whip"),
            (14, sweep, {"pelvis": (0, 0, -0.08)}, "settle"), (30, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_vanish", 30, keys, markers={"fire": 2})


def leap(arm):
    # Dash: the start (instant, fire 4) springs up out of a crouch; the travel is the airborne
    # tuck, weapon arm cocked high; the land comes down weapon first into a deep crouch.
    crouch = merge(sym("thigh", -56, 0, 0), sym("calf", 90, 0, 0), sym("foot", -34, 0, 0), arms((0.4, -0.5, -0.7), (0.2, 0.3, -0.8)),
                   {"spine_01": (30, 0, 0), "spine_02": (10, 0, 0), "head": (-14, 0, 0)})
    spring = merge(sym("thigh", 10, 0, 0), sym("calf", 6, 0, 0), sym("foot", 30, 0, 0), arms((0.2, 0.4, 1), (0.1, 0.4, 1)),
                   {"spine_01": (-8, 0, 0), "head": (-10, 0, 0)})
    tuck = merge({"thigh_l": (-70, 0, 0), "calf_l": (100, 0, 0), "thigh_r": (-40, 0, 0), "calf_r": (90, 0, 0), "foot_l": (20, 0, 0),
                  "foot_r": (20, 0, 0)}, arms((0.6, 0.4, 0.2), (0.4, 0.8, 0.0), (0.3, -0.3, 1), (0.2, 0.6, 0.6)),
                 {"spine_01": (14, 0, 0), "head": (-12, 0, 0)})
    smash = merge(sym("thigh", -60, 0, 0), sym("calf", 96, 0, 0), sym("foot", -36, 0, 0),
                  arms((0.5, 0.4, -0.5), (0.2, 0.9, -0.3), (0.1, 1, -0.6), (0.0, 1, -0.7)),
                  {"spine_01": (34, 0, 0), "spine_02": (14, 0, 0), "head": (-18, 0, 0)})
    a = _clip(arm, "move_leap_start", 8, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (4, crouch, {"pelvis": (0, 0, -0.3)}, "snap"),
                                         (8, spring, {"pelvis": (0, 0, 0.06)})], markers={"fire": 4})
    b = _clip(arm, "move_leap_travel", 12, [(0, tuck, {"pelvis": (0, 0, 0.1)}), (6, merge(tuck, {"spine_01": (20, 0, 0)}), {"pelvis": (0, 0, 0.12)})],
              loop=True)
    c = _clip(arm, "move_leap_land", 18, [(0, smash, {"pelvis": (0, 0, -0.32)}, "hold"), (5, smash, {"pelvis": (0, 0, -0.33)}, "settle"),
                                         (18, READY, {"pelvis": (0, 0, -0.03)})])
    return [a, b, c]


def meteor_call(arm):
    # Area at range, 600 ms windup (fire 18): rises onto the toes with both arms reaching for
    # the sky, the head thrown back, then hauls them down and drops into a deep crouch as the
    # star is called; holds it while it falls.
    reach = merge(sym("thigh", -2, 0, 0), sym("calf", 2, 0, 0), sym("foot", 30, 0, 0), arms((0.25, 0.1, 1), (0.15, 0.05, 1)),
                  {"spine_01": (-8, 0, 0), "spine_02": (-8, 0, 0), "chest": (-6, 0, 0), "head": (-30, 0, 0)})
    haul = merge(sym("thigh", -48, 0, 0), sym("calf", 80, 0, 0), sym("foot", -30, 0, 0), arms((0.3, 0.8, -0.4), (0.15, 1, -0.6)),
                 {"spine_01": (30, 0, 0), "spine_02": (16, 0, 0), "chest": (6, 0, 0), "head": (-16, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (6, merge(READY, {"spine_01": (12, 0, 0)}), {"pelvis": (0, 0, -0.08)}, "ease"),
            (10, merge(READY, FRONT), {"pelvis": (0, 0, -0.02)}, "ease"), (14, reach, {"pelvis": (0, 0, 0.05)}, "hold"), (16, reach, {"pelvis": (0, 0, 0.06)}, "whip"),
            (18, haul, {"pelvis": (0, 0, -0.26)}, "hold"), (28, haul, {"pelvis": (0, 0, -0.25)}, "settle"), (44, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_meteor_call", 44, keys, markers={"fire": 18})


def channel(arm):
    # Beam, 850 ms windup (fire 26): steps back into a braced stance and draws both hands to
    # the right hip, gathering; thrusts both palms out and holds the beam, the arms shuddering
    # against its recoil and the back foot sliding; lets go and recovers.
    gather = merge({"thigh_l": (-24, 0, 0), "calf_l": (30, 0, 0), "foot_l": (-8, 0, 0), "thigh_r": (14, 0, 0), "calf_r": (34, 0, 0),
                    "foot_r": (-20, 0, 0)}, arms((0.0, 0.5, -0.6), (-0.6, 0.5, 0.2), (0.4, 0.2, -0.8), (0.0, 0.6, -0.2)),
                   {"spine_01": (4, 0, -26), "spine_02": (2, 0, -18), "chest": (0, 0, -10), "head": (0, 0, 40)})
    thrust = merge({"thigh_l": (-30, 0, 0), "calf_l": (34, 0, 0), "foot_l": (-4, 0, 0), "thigh_r": (20, 0, 0), "calf_r": (24, 0, 0),
                    "foot_r": (-26, 0, 0)}, arms((0.05, 1, 0.0), (0.02, 1, 0.05)),
                   {"spine_01": (8, 0, 0), "spine_02": (4, 0, 0), "chest": (2, 0, 0), "head": (-4, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (14, gather, {"pelvis": (0, 0.06, -0.08)}, "ease"),
            (24, merge(gather, {"spine_01": (2, 0, -32)}), {"pelvis": (0, 0.07, -0.09)}, "whip"),
            (26, thrust, {"pelvis": (0, -0.02, -0.1)}, "hold")]
    for f in range(28, 68, 2):
        s = 1 if (f // 2) % 2 else -1
        keys.append((f, merge(thrust, {"upperarm_l": aim(0.05, 1, 0.03 * s, "l"), "upperarm_r": aim(0.05, 1, -0.03 * s, "r"),
                                       "chest": (2 - 1.5 * s, 0, 0)}), {"pelvis": (0, 0.04 * (f - 26) / 42, -0.1)}, "snap"))
    keys += [(70, thrust, {"pelvis": (0, 0.04, -0.1)}, "settle"), (80, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_channel", 80, keys, markers={"fire": 26})


def arcane_bolt(arm):
    # Line, 300 ms windup (fire 9): turns side-on and draws the right hand in to the chest, the
    # left reaching forward to aim; drives the palm out with the hips, and the hand recoils.
    draw = merge({"thigh_l": (-16, 0, 0), "calf_l": (20, 0, 0), "thigh_r": (6, 0, 0), "calf_r": (22, 0, 0), "foot_r": (-10, 0, 0)},
                 arms((0.2, 0.9, -0.2), (0.0, 1, 0.1), (0.5, -0.4, -0.6), (-0.7, 0.4, 0.3)),
                 {"spine_01": (2, 0, -22), "spine_02": (0, 0, -16), "chest": (0, 0, -8), "head": (0, 0, 30)})
    drive = merge({"thigh_l": (-24, 0, 0), "calf_l": (24, 0, 0), "thigh_r": (14, 0, 0), "calf_r": (16, 0, 0), "foot_r": (-24, 0, 0)},
                  arms((0.4, 0.1, -0.9), (0.2, 0.5, -0.7), (-0.05, 1, 0.05), (-0.05, 1, 0.08)),
                  {"hand_r": (-30, 0, 0), "spine_01": (8, 0, 14), "spine_02": (4, 0, 12), "chest": (2, 0, 6), "head": (-4, 0, -12)})
    recoil = merge(drive, arms((0.4, 0.1, -0.9), (0.2, 0.5, -0.7), (0.1, 0.9, 0.3), (0.1, 0.6, 0.6)), {"spine_01": (2, 0, 10)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (8, draw, {"pelvis": (0, 0.03, -0.05)}, "whip"), (9, drive, {"pelvis": (0, -0.05, -0.07)}, "hold"),
            (12, recoil, {"pelvis": (0, -0.03, -0.06)}, "settle"), (26, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_arcane_bolt", 26, keys, markers={"fire": 9})


def frost_nova(arm):
    # Area round the caster, 250 ms windup (fire 8): both fists come up over the head on a
    # rising breath, then are driven down into the ground as one knee drops; held there.
    up = merge(sym("thigh", -4, 0, 0), sym("calf", 6, 0, 0), sym("foot", 10, 0, 0), arms((0.2, 0.3, 1), (0.05, 0.4, 0.9)),
               {"spine_01": (-8, 0, 0), "spine_02": (-6, 0, 0), "head": (-14, 0, 0)})
    kneel = merge({"thigh_l": (-70, 0, 0), "calf_l": (80, 0, 0), "foot_l": (-10, 0, 0), "thigh_r": (10, 0, 0), "calf_r": (110, 0, 0), "foot_r": (40, 0, 0)},
                  arms((0.15, 0.5, -0.85), (0.05, 0.3, -1)), {"spine_01": (34, 0, 0), "spine_02": (16, 0, 0), "head": (-20, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (3, merge(READY, FRONT), {"pelvis": (0, 0, 0.0)}, "ease"),
            (6, up, {"pelvis": (0, 0, 0.04)}, "whip"), (8, kneel, {"pelvis": (0, 0, -0.42)}, "hold"),
            (16, kneel, {"pelvis": (0, 0, -0.41)}, "settle"), (34, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_frost_nova", 34, keys, markers={"fire": 8})


def benediction(arm):
    # Support (instant, fire 2): lifts the right hand open to the sky, the left over the heart,
    # the head bowed; the hand lowers slowly as if letting the light go.
    bless = merge(STANCE, arms((0.2, 0.1, -1), (-0.6, 0.5, 0.4), (0.3, 0.2, 1), (0.1, 0.2, 1)),
                  {"hand_r": (40, 0, 0), "spine_01": (-4, 0, 0), "chest": (-4, 0, 0), "head": (24, 0, 0)})
    lower = merge(bless, arms((0.2, 0.1, -1), (-0.6, 0.5, 0.4), (0.6, 0.4, 0.4), (0.4, 0.6, 0.3)), {"head": (16, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (2, merge(READY, {"head": (10, 0, 0)}), {"pelvis": (0, 0, -0.04)}, "settle"),
            (8, bless, {"pelvis": (0, 0, 0.0)}, "hold"), (18, bless, {"pelvis": (0, 0, 0.0)}, "ease"), (26, lower, {"pelvis": (0, 0, -0.02)}, "ease"),
            (36, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_benediction", 36, keys, markers={"fire": 2})


def smoke_roll(arm):
    # Dash with a veil: the start (instant, fire 3) dashes a bomb down at the feet; the travel is
    # a forward roll, tucked; the land comes up out of it in a crouch, ready.
    throw = merge(STANCE, arms((0.3, 0.1, -1), (0.2, 0.4, -0.8), (0.1, 0.6, -0.8), (0.0, 0.5, -0.9)), {"spine_01": (24, 0, 0), "head": (-10, 0, 0)})
    tuck = merge(sym("thigh", -100, 0, 0), sym("calf", 130, 0, 0), sym("foot", 20, 0, 0), arms((0.3, 0.6, -0.5), (-0.3, 0.6, 0.3)),
                 {"spine_01": (40, 0, 0), "spine_02": (26, 0, 0), "chest": (10, 0, 0), "neck": (20, 0, 0), "head": (20, 0, 0)})
    crouch = merge(sym("thigh", -50, 0, 0), sym("calf", 80, 0, 0), sym("foot", -30, 0, 0), arms((0.4, 0.4, -0.7), (0.2, 0.7, -0.3)),
                   {"spine_01": (24, 0, 0), "head": (-14, 0, 0)})
    a = _clip(arm, "move_smoke_roll_start", 8, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (3, throw, {"pelvis": (0, 0, -0.1)}, "snap"),
                                               (8, merge(tuck, {"pelvis": (40, 0, 0)}), {"pelvis": (0, 0, -0.45)})], markers={"fire": 3})
    keys = [(f, merge(tuck, {"pelvis": (40 + 360.0 * f / 12, 0, 0)}), {"pelvis": (0, 0, -0.45 + 0.08 * math.sin(math.pi * f / 12))}, "snap")
            for f in range(0, 13, 3)]
    b = _clip(arm, "move_smoke_roll_travel", 12, keys, loop=True)
    c = _clip(arm, "move_smoke_roll_land", 16, [(0, merge(tuck, {"pelvis": (400, 0, 0)}), {"pelvis": (0, 0, -0.45)}, "settle"),
                                               (5, crouch, {"pelvis": (0, 0, -0.32)}, "hold"), (8, crouch, {"pelvis": (0, 0, -0.3)}, "ease"),
                                               (16, READY, {"pelvis": (0, 0, -0.03)})])
    return [a, b, c]


def riposte(arm):
    # Shield (instant, fire 2): snaps into a high guard, the weapon arm up across the face, the
    # weight back; two small parries (the guard ticks against blows), then lowers.
    guard = merge({"thigh_l": (-20, 0, 0), "calf_l": (26, 0, 0), "thigh_r": (10, 0, 0), "calf_r": (30, 0, 0), "foot_r": (-16, 0, 0)},
                  arms((0.5, 0.2, -0.8), (0.0, 0.8, 0.4), (0.2, 0.5, 0.6), (-0.6, 0.4, 0.6)),
                  {"spine_01": (-4, 0, -12), "spine_02": (-2, 0, -8), "head": (6, 0, 10)})
    parry = merge(guard, arms((0.5, 0.2, -0.8), (0.0, 0.8, 0.4), (0.4, 0.5, 0.6), (-0.4, 0.5, 0.7)), {"spine_01": (-6, 0, -16)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (2, guard, {"pelvis": (0, 0.05, -0.08)}, "hold"), (8, guard, {"pelvis": (0, 0.05, -0.08)}, "snap"),
            (10, parry, {"pelvis": (0, 0.07, -0.08)}, "settle"), (16, guard, {"pelvis": (0, 0.05, -0.08)}, "snap"),
            (18, parry, {"pelvis": (0, 0.07, -0.08)}, "settle"), (24, guard, {"pelvis": (0, 0.05, -0.08)}, "ease"), (36, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_riposte", 36, keys, markers={"fire": 2})


def knife_fan(arm):
    # Line, 350 ms windup (fire 11): crosses both hands to the left hip, coiling, then sweeps
    # them out low and wide in a fan as the body unwinds, a step forward on the throw.
    cross = merge(STANCE, arms((-0.1, 0.5, -0.8), (-0.8, 0.3, -0.3), (0.5, 0.4, -0.7), (0.9, 0.3, -0.1)),
                  {"spine_01": (12, 0, 24), "spine_02": (6, 0, 16), "head": (-4, 0, -24)})
    fan = merge({"thigh_l": (-34, 0, 0), "calf_l": (30, 0, 0), "thigh_r": (14, 0, 0), "calf_r": (20, 0, 0), "foot_r": (-24, 0, 0)},
                arms((0.8, 0.6, -0.2), (0.7, 0.7, 0.0), (0.8, 0.6, -0.2), (0.7, 0.7, 0.0)),
                {"spine_01": (16, 0, -6), "spine_02": (6, 0, -4), "head": (-12, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (10, cross, {"pelvis": (0, 0.03, -0.08)}, "whip"), (11, fan, {"pelvis": (0, -0.08, -0.1)}, "hold"),
            (15, fan, {"pelvis": (0, -0.08, -0.1)}, "settle"), (28, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_knife_fan", 28, keys, markers={"fire": 11})


def earthsplitter(arm):
    # Line ultimate, 550 ms windup (fire 16): heaves the weapon up and back in both hands, the
    # body arching, rising onto the toes; brings it down to the ground in front with everything,
    # a deep lunge, and holds as the split runs out.
    heave = merge(sym("thigh", -6, 0, 0), sym("calf", 10, 0, 0), sym("foot", 14, 0, 0), arms((0.25, -0.3, 1), (0.1, -0.6, 0.8)),
                  {"spine_01": (-16, 0, 0), "spine_02": (-12, 0, 0), "chest": (-8, 0, 0), "head": (-14, 0, 0)})
    split = merge({"thigh_l": (-70, 0, 0), "calf_l": (70, 0, 0), "foot_l": (-4, 0, 0), "thigh_r": (24, 0, 0), "calf_r": (30, 0, 0), "foot_r": (-30, 0, 0)},
                  arms((0.15, 0.9, -0.4), (0.05, 1, -0.5)), {"spine_01": (40, 0, 0), "spine_02": (18, 0, 0), "chest": (8, 0, 0), "head": (-26, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (6, merge(READY, {"spine_01": (14, 0, 0)}), {"pelvis": (0, 0, -0.1)}, "ease"),
            (10, merge(READY, FRONT), {"pelvis": (0, 0, -0.04)}, "ease"), (14, heave, {"pelvis": (0, 0.04, 0.04)}, "hold"), (15, heave, {"pelvis": (0, 0.04, 0.05)}, "whip"),
            (16, split, {"pelvis": (0, -0.12, -0.32)}, "hold"), (26, split, {"pelvis": (0, -0.12, -0.31)}, "settle"), (44, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_earthsplitter", 44, keys, markers={"fire": 16})


def heave(arm):
    # Line, 400 ms windup (fire 12): sinks and swings both hands back past the right hip under a
    # great weight, then steps in and bowls it underhand from the legs; the arms follow it out and
    # the body rocks back upright once it's gone.
    back = merge({"thigh_l": (-30, 0, 0), "calf_l": (44, 0, 0), "foot_l": (-14, 0, 0), "thigh_r": (-34, 0, 0), "calf_r": (62, 0, 0), "foot_r": (-28, 0, 0)},
                 arms((-0.2, 0.1, -1), (-0.6, -0.3, -0.8), (0.4, -0.6, -0.8), (0.2, -0.6, -0.8)),
                 {"spine_01": (28, 0, -26), "spine_02": (10, 0, -20), "chest": (4, 0, -12), "head": (-18, 0, 40)})
    bowl = merge({"thigh_l": (-62, 0, 0), "calf_l": (64, 0, 0), "foot_l": (-4, 0, 0), "thigh_r": (24, 0, 0), "calf_r": (34, 0, 0), "foot_r": (-34, 0, 0)},
                 arms((0.1, 0.8, -0.7), (0.0, 1, -0.4), (0.1, 0.8, -0.7), (0.0, 1, -0.4)),
                 {"spine_01": (36, 0, 8), "spine_02": (12, 0, 6), "chest": (4, 0, 4), "head": (-26, 0, -8)})
    after = merge(bowl, arms((0.2, 1, 0.2), (0.1, 1, 0.5), (0.2, 1, 0.2), (0.1, 1, 0.5)), {"spine_01": (22, 0, 10), "head": (-16, 0, -8)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (8, back, {"pelvis": (0, 0.06, -0.2)}, "ease"),
            (10, merge(back, {"spine_01": (30, 0, -32)}), {"pelvis": (0, 0.07, -0.22)}, "whip"), (12, bowl, {"pelvis": (0, -0.14, -0.26)}, "snap"),
            (15, after, {"pelvis": (0, -0.15, -0.2)}, "hold"), (20, after, {"pelvis": (0, -0.14, -0.19)}, "settle"), (36, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_heave", 36, keys, markers={"fire": 12})


def uproot(arm):
    # Raised ground, 250 ms windup (fire 8): drops into a wide squat, both hands clawed into the
    # earth, and then lifts it: slowly at first, arms and back straining, up over the head as the
    # stone comes out of the ground (about 400 ms after the fire); a shudder, and it stands.
    grip = merge(sym("thigh", -78, 14, 0), sym("calf", 104, 0, 0), sym("foot", -30, -8, 0), arms((0.4, 0.5, -0.9), (0.1, 0.4, -1)),
                 {"spine_01": (34, 0, 0), "spine_02": (14, 0, 0), "head": (-26, 0, 0)})
    strain = merge(WIDE, sym("thigh", -44, 12, 0), sym("calf", 62, 0, 0), sym("foot", -20, -8, 0), arms((0.5, 0.7, -0.4), (0.2, 0.8, 0.1)),
                   {"spine_01": (14, 0, 0), "spine_02": (4, 0, 0), "head": (-12, 0, 0)})
    lift = merge(WIDE, arms((0.5, 0.4, 0.8), (0.2, 0.4, 1)), {"spine_01": (-8, 0, 0), "spine_02": (-6, 0, 0), "chest": (-4, 0, 0), "head": (-8, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (7, merge(grip, {"spine_01": (28, 0, 0)}), {"pelvis": (0, 0, -0.38)}, "snap"),
            (8, grip, {"pelvis": (0, 0, -0.42)}, "ease"), (15, strain, {"pelvis": (0, 0.02, -0.22)}, "whip"), (20, lift, {"pelvis": (0, 0.02, -0.04)}, "hold"),
            (22, merge(lift, {"chest": (-6, 0, 2)}), {"pelvis": (0, 0.02, -0.05)}, "snap"), (24, lift, {"pelvis": (0, 0.02, -0.04)}, "settle"),
            (40, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_uproot", 40, keys, markers={"fire": 8})


def shove(arm):
    # Strike, 470 ms windup (fire 9, slowed to fit): rocks back onto the rear foot with both palms drawn in to
    # the chest, then drives off it through the hips, both palms out at chest height, and leans
    # on the held frame as if the weight were still there.
    load = merge({"thigh_l": (-34, 0, 0), "calf_l": (30, 0, 0), "foot_l": (4, 0, 0), "thigh_r": (-10, 0, 0), "calf_r": (54, 0, 0), "foot_r": (-34, 0, 0)},
                 arms((0.6, -0.4, -0.6), (-0.1, 0.7, 0.5)), sym("hand", -40, 0, 0),
                 {"spine_01": (-10, 0, 0), "spine_02": (-6, 0, 0), "chest": (-4, 0, 0), "head": (10, 0, 0)})
    push = merge({"thigh_l": (-58, 0, 0), "calf_l": (56, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (28, 0, 0), "calf_r": (14, 0, 0), "foot_r": (-34, 0, 0)},
                 arms((0.15, 1, 0.0), (0.02, 1, 0.12)), sym("hand", -60, 0, 0), sym("clavicle", 0, 0, 0),
                 {"spine_01": (24, 0, 0), "spine_02": (10, 0, 0), "chest": (4, 0, 0), "head": (-22, 0, 0)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (6, load, {"pelvis": (0, 0.09, -0.1)}, "ease"), (8, load, {"pelvis": (0, 0.11, -0.12)}, "whip"),
            (9, push, {"pelvis": (0, -0.16, -0.16)}, "hold"), (15, push, {"pelvis": (0, -0.17, -0.16)}, "settle"), (30, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_shove", 30, keys, markers={"fire": 9})


def side_throw(arm):
    # Line, 300 ms windup (fire 9): winds the right arm back round the body at waist height, the
    # left shoulder pointing where it goes, then unwinds from the hips and lets it go flat and
    # spinning; the arm carries on across the body.
    wind = merge({"thigh_l": (-22, 0, 0), "calf_l": (28, 0, 0), "thigh_r": (4, 0, 0), "calf_r": (36, 0, 0), "foot_r": (-22, 0, 0)},
                 arms((0.1, 0.9, -0.3), (-0.4, 0.8, 0.0), (0.9, -0.7, -0.25), (0.6, -0.8, 0.1)),
                 {"spine_01": (10, 0, -30), "spine_02": (4, 0, -22), "chest": (0, 0, -14), "head": (-4, 0, 48)})
    let_go = merge({"thigh_l": (-36, 0, 0), "calf_l": (36, 0, 0), "thigh_r": (20, 0, 0), "calf_r": (22, 0, 0), "foot_r": (-32, 0, 0)},
                   arms((0.6, -0.3, -0.7), (0.4, 0.3, -0.6), (0.5, 0.9, -0.1), (0.2, 1, 0.0)),
                   {"spine_01": (12, 0, 20), "spine_02": (6, 0, 16), "chest": (2, 0, 10), "head": (-6, 0, -24)})
    across = merge(let_go, arms((0.6, -0.4, -0.7), (0.4, 0.2, -0.6), (-0.6, 0.8, 0.0), (-0.9, 0.5, 0.1)), {"spine_01": (14, 0, 30), "spine_02": (6, 0, 22)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (7, wind, {"pelvis": (0, 0.05, -0.1)}, "ease"), (8, wind, {"pelvis": (0, 0.06, -0.11)}, "whip"),
            (9, let_go, {"pelvis": (0, -0.07, -0.12)}, "snap"), (12, across, {"pelvis": (0, -0.08, -0.12)}, "hold"), (15, across, {"pelvis": (0, -0.08, -0.12)}, "settle"),
            (30, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_side_throw", 30, keys, markers={"fire": 9})


def javelin(arm):
    # Line over walls, 350 ms windup (fire 11): the left arm sights along the throw, the right
    # draws back high past the ear, the body bent like a bow over the rear leg; the front foot
    # stamps, the hips go first and the arm whips over the top and down.
    draw = merge({"thigh_l": (-34, 0, 0), "calf_l": (16, 0, 0), "foot_l": (14, 0, 0), "thigh_r": (6, 0, 0), "calf_r": (46, 0, 0), "foot_r": (-30, 0, 0)},
                 arms((0.1, 1, 0.45), (0.0, 1, 0.5), (0.7, -0.7, 0.35), (0.1, -0.3, 1)),
                 {"spine_01": (-14, 0, -20), "spine_02": (-10, 0, -16), "chest": (-6, 0, -10), "head": (-2, 0, 34)})
    over = merge({"thigh_l": (-46, 0, 0), "calf_l": (34, 0, 0), "foot_l": (4, 0, 0), "thigh_r": (26, 0, 0), "calf_r": (20, 0, 0), "foot_r": (-34, 0, 0)},
                 arms((0.6, -0.2, -0.6), (0.3, 0.4, -0.4), (0.2, 0.8, 0.7), (0.05, 1, 0.5)),
                 {"spine_01": (14, 0, 14), "spine_02": (8, 0, 12), "chest": (4, 0, 8), "head": (-16, 0, -14)})
    down = merge(over, arms((0.6, -0.4, -0.6), (0.4, 0.1, -0.6), (-0.3, 0.8, -0.6), (-0.5, 0.6, -0.8)), {"spine_01": (28, 0, 20), "head": (-24, 0, -14)})
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (8, draw, {"pelvis": (0, 0.08, -0.06)}, "ease"),
            (10, merge(draw, {"spine_01": (-18, 0, -24)}), {"pelvis": (0, 0.05, -0.07)}, "whip"), (11, over, {"pelvis": (0, -0.09, -0.08)}, "snap"),
            (14, down, {"pelvis": (0, -0.12, -0.12)}, "hold"), (18, down, {"pelvis": (0, -0.12, -0.12)}, "settle"), (34, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_javelin", 34, keys, markers={"fire": 11})


def vault(arm):
    # Dash, a hop off whoever is there: the start (instant, fire 3) dips and springs off one leg,
    # the arms thrown up; the travel is a sideways vault, a hand reaching down to push off, the
    # legs together over it; the land is light, on the balls of the feet, ready to go again.
    dip = merge(sym("thigh", -44, 0, 0), sym("calf", 74, 0, 0), sym("foot", -30, 0, 0), arms((0.4, -0.6, -0.6), (0.2, 0.1, -0.9)),
                {"spine_01": (24, 0, 0), "head": (-14, 0, 0)})
    spring = merge({"thigh_l": (-70, 0, 0), "calf_l": (80, 0, 0), "thigh_r": (14, 0, 0), "calf_r": (4, 0, 0), "foot_r": (34, 0, 0)},
                   arms((0.5, 0.6, 0.7), (0.2, 0.7, 0.8)), {"spine_01": (-4, 0, 0), "head": (-4, 0, 0)})
    over = merge({"thigh_l": (-74, 14, 0), "calf_l": (70, 0, 0), "thigh_r": (-66, 26, 0), "calf_r": (56, 0, 0), "foot_l": (24, 0, 0), "foot_r": (24, 0, 0)},
                 arms((0.4, 0.3, -1), (0.1, 0.2, -1), (0.9, -0.1, 0.5), (0.6, 0.2, 0.7)),
                 {"pelvis": (0, 24, 0), "spine_01": (16, 10, 0), "head": (-10, -20, 0)})
    light = merge(sym("thigh", -34, 0, 0), sym("calf", 58, 0, 0), sym("foot", -8, 0, 0), arms((0.6, 0.1, -0.7), (0.4, 0.6, -0.3)),
                  {"spine_01": (16, 0, 0), "head": (-10, 0, 0)})
    a = _clip(arm, "move_vault_start", 7, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (3, dip, {"pelvis": (0, 0, -0.22)}, "snap"),
                                          (7, spring, {"pelvis": (0, 0, 0.08)})], markers={"fire": 3})
    b = _clip(arm, "move_vault_travel", 10, [(0, over, {"pelvis": (0, 0, 0.16)}), (5, merge(over, {"spine_01": (20, 12, 0)}), {"pelvis": (0, 0, 0.2)})], loop=True)
    c = _clip(arm, "move_vault_land", 14, [(0, light, {"pelvis": (0, 0, -0.16)}, "hold"), (3, light, {"pelvis": (0, 0, -0.17)}, "settle"),
                                          (14, READY, {"pelvis": (0, 0, -0.03)})])
    return [a, b, c]


def turn_aside(arm):
    # Guard (instant, fire 2; held about a second): snaps side-on behind the weapon arm, elbow up,
    # the off hand braced behind the wrist, the weight on the back leg; it breathes against the
    # wait and sinks a little lower. The answer (`2`, instant): the whole body uncoils from the
    # back foot, both hands thrown open at chest height, and holds there.
    guard = merge({"thigh_l": (-26, 0, 8), "calf_l": (30, 0, 0), "foot_l": (-4, 0, 0), "thigh_r": (16, 0, -8), "calf_r": (36, 0, 0), "foot_r": (-22, 0, 0)},
                  arms((-0.2, 0.8, 0.0), (-0.7, 0.5, 0.5), (0.1, 0.8, 0.25), (-0.5, 0.5, 0.75)),
                  {"spine_01": (6, 0, -20), "spine_02": (2, 0, -14), "chest": (0, 0, -10), "neck": (0, 0, 16), "head": (6, 0, 24)})
    sunk = merge(guard, {"calf_l": (38, 0, 0), "calf_r": (46, 0, 0), "thigh_l": (-32, 0, 8), "spine_01": (10, 0, -24)})
    a = _clip(arm, "move_turn_aside", 38, [(0, READY, {"pelvis": (0, 0, -0.03)}, "snap"), (2, merge(guard, {"spine_01": (12, 0, -26)}), {"pelvis": (0, 0.06, -0.13)}, "settle"),
                                          (6, guard, {"pelvis": (0, 0.06, -0.09)}, "ease"), (17, sunk, {"pelvis": (0, 0.07, -0.13)}, "ease"),
                                          (28, guard, {"pelvis": (0, 0.06, -0.1)}, "ease"), (38, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})
    open_ = merge({"thigh_l": (-38, 0, 6), "calf_l": (34, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (24, 0, -6), "calf_r": (12, 0, 0), "foot_r": (-30, 0, 0)},
                  arms((0.75, 0.65, 0.05), (0.7, 0.75, 0.1), (0.75, 0.65, 0.05), (0.7, 0.75, 0.1)), sym("hand", -34, 0, 0),
                  {"spine_01": (12, 0, 12), "spine_02": (6, 0, 8), "chest": (-4, 0, 4), "head": (-10, 0, -10)})
    b = _clip(arm, "move_turn_aside2", 28, [(0, sunk, {"pelvis": (0, 0.08, -0.14)}, "whip"), (2, open_, {"pelvis": (0, -0.08, -0.1)}, "hold"),
                                           (7, open_, {"pelvis": (0, -0.09, -0.1)}, "settle"), (28, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})
    return [a, b]


def shot_step(arm):
    # Line, 250 ms windup (fire 8): the throwing hand drops behind the hip as the front foot
    # comes off the ground, then flicks out flat; the weight goes through and stays on the front
    # foot, already going. The step after it (`2`, a dash): off that foot, low, one arm trailing.
    load = merge({"thigh_l": (-44, 0, 0), "calf_l": (50, 0, 0), "foot_l": (6, 0, 0), "thigh_r": (4, 0, 0), "calf_r": (26, 0, 0), "foot_r": (-16, 0, 0)},
                 arms((0.1, 0.95, 0.0), (-0.1, 1, 0.1), (0.55, -0.7, -0.5), (0.4, -0.9, 0.1)),
                 {"spine_01": (-4, 0, -26), "spine_02": (-2, 0, -20), "chest": (0, 0, -12), "head": (2, 0, 44)})
    flick = merge({"thigh_l": (-34, 0, 0), "calf_l": (32, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (26, 0, 0), "calf_r": (18, 0, 0), "foot_r": (-34, 0, 0)},
                  arms((0.6, -0.3, -0.7), (0.4, 0.2, -0.8), (-0.05, 1, 0.0), (-0.25, 1, 0.05)),
                  {"hand_r": (-24, 0, 0), "spine_01": (14, 0, 22), "spine_02": (6, 0, 18), "chest": (2, 0, 10), "head": (-10, 0, -36)})
    through = merge(flick, arms((0.6, -0.4, -0.7), (0.4, 0.1, -0.8), (-0.5, 0.8, -0.2), (-0.9, 0.4, 0.0)), {"spine_01": (18, 0, 30)})
    a = _clip(arm, "move_shot_step", 26, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (6, load, {"pelvis": (0, 0.07, -0.03)}, "whip"),
                                         (8, flick, {"pelvis": (0, -0.07, -0.09)}, "settle"), (12, through, {"pelvis": (0, -0.09, -0.1)}, "settle"),
                                         (26, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 8})
    push = merge({"thigh_l": (-60, 0, 0), "calf_l": (64, 0, 0), "foot_l": (-4, 0, 0), "thigh_r": (30, 0, 0), "calf_r": (20, 0, 0), "foot_r": (30, 0, 0)},
                 arms((0.4, 0.7, -0.5), (0.0, 0.9, 0.2), (0.6, -0.8, -0.3), (0.5, -0.9, 0.0)),
                 {"spine_01": (28, 0, -10), "spine_02": (10, 0, -8), "neck": (-10, 0, 4), "head": (-16, 0, 10)})
    glide = merge(push, {"thigh_l": (-70, 0, 0), "calf_l": (84, 0, 0), "thigh_r": (36, 0, 0), "calf_r": (34, 0, 0), "spine_01": (32, 0, -14)})
    stop = merge({"thigh_l": (-52, 0, 10), "calf_l": (60, 0, 0), "foot_l": (-8, -8, 0), "thigh_r": (8, 0, -14), "calf_r": (46, 0, 0), "foot_r": (-26, 8, 0)},
                 arms((0.6, 0.3, -0.6), (0.2, 0.8, -0.2), (0.7, 0.1, -0.5), (0.4, 0.7, 0.0)), {"spine_01": (10, 0, 14), "head": (-6, 0, -12)})
    b = _clip(arm, "move_shot_step2_start", 6, [(0, READY, {"pelvis": (0, 0, -0.08)}, "ease"), (2, merge(push, {"spine_01": (18, 0, 0)}), {"pelvis": (0, 0, -0.2)}, "snap"),
                                               (6, push, {"pelvis": (0, 0, -0.14)})], markers={"fire": 2})
    c = _clip(arm, "move_shot_step2_travel", 10, [(0, glide, {"pelvis": (0, 0, -0.15)}), (5, merge(glide, {"spine_01": (28, 0, -10)}), {"pelvis": (0, 0, -0.12)})], loop=True)
    d = _clip(arm, "move_shot_step2_land", 16, [(0, stop, {"pelvis": (0, 0.06, -0.2)}, "settle"), (5, stop, {"pelvis": (0, 0.04, -0.16)}, "ease"),
                                               (16, READY, {"pelvis": (0, 0, -0.03)})])
    return [a, b, c, d]


def drumbeat(arm):
    # Three strikes on a beat. One (230 ms, fire 7): a flat sweep from the right hip across.
    # Two (230 ms, fire 7): the backhand comes home on a step, long and straight. Three (500 ms,
    # fire 15): up on the toes, both arms over the head, and down round themselves on one knee.
    cock = merge(STANCE, arms((0.3, 0.5, -0.6), (-0.2, 0.8, 0.1), (0.8, -0.5, -0.2), (0.5, -0.8, 0.2)),
                 {"spine_01": (6, 0, -34), "spine_02": (4, 0, -24), "chest": (0, 0, -14), "head": (-2, 0, 58)})
    sweep = merge({"thigh_l": (-30, 0, 6), "calf_l": (32, 0, 0), "thigh_r": (18, 0, -6), "calf_r": (22, 0, 0), "foot_r": (-26, 0, 0)},
                  arms((0.8, -0.3, -0.4), (0.7, 0.2, -0.5), (-0.3, 0.95, -0.1), (-0.8, 0.6, 0.0)),
                  {"spine_01": (12, 0, 26), "spine_02": (6, 0, 22), "chest": (2, 0, 14), "head": (-8, 0, -46)})
    a = _clip(arm, "move_drumbeat", 28, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (6, cock, {"pelvis": (0, 0.05, -0.08)}, "whip"),
                                        (7, sweep, {"pelvis": (0, -0.05, -0.1)}, "hold"), (11, merge(sweep, {"spine_01": (14, 0, 32)}), {"pelvis": (0, -0.05, -0.1)}, "settle"),
                                        (28, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 7})
    wind = merge(sweep, {"spine_01": (8, 0, 34), "spine_02": (4, 0, 26), "head": (-6, 0, -56)})
    back = merge({"thigh_l": (18, 0, 0), "calf_l": (22, 0, 0), "foot_l": (-28, 0, 0), "thigh_r": (-42, 0, 0), "calf_r": (38, 0, 0), "foot_r": (0, 0, 0)},
                 arms((0.7, -0.5, -0.4), (0.6, -0.2, -0.7), (0.1, 1, 0.05), (0.1, 1, 0.1)),
                 {"spine_01": (16, 0, -18), "spine_02": (6, 0, -14), "chest": (2, 0, -8), "head": (-12, 0, 32)})
    b = _clip(arm, "move_drumbeat2", 28, [(0, sweep, {"pelvis": (0, 0, -0.08)}, "ease"), (6, wind, {"pelvis": (0, 0.05, -0.09)}, "whip"),
                                         (7, back, {"pelvis": (0, -0.1, -0.12)}, "hold"), (12, back, {"pelvis": (0, -0.11, -0.12)}, "settle"),
                                         (28, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 7})
    up = merge(sym("thigh", -4, 0, 0), sym("calf", 6, 0, 0), sym("foot", 24, 0, 0), arms((0.35, -0.1, 1), (0.05, -0.4, 0.9)),
               {"spine_01": (-14, 0, 0), "spine_02": (-10, 0, 0), "chest": (-8, 0, 0), "head": (-8, 0, 0)})
    down = merge({"thigh_l": (-84, 0, 10), "calf_l": (88, 0, 0), "foot_l": (-6, 0, 0), "thigh_r": (4, 0, -10), "calf_r": (112, 0, 0), "foot_r": (40, 0, 0)},
                 arms((0.45, 0.6, -0.65), (0.25, 0.6, -0.75)), {"spine_01": (36, 0, 0), "spine_02": (16, 0, 0), "head": (-30, 0, 0)})
    c = _clip(arm, "move_drumbeat3", 44, [(0, back, {"pelvis": (0, 0, -0.1)}, "ease"), (5, merge(READY, FRONT, {"spine_01": (10, 0, 0)}), {"pelvis": (0, 0, -0.08)}, "ease"),
                                         (11, up, {"pelvis": (0, 0.03, 0.05)}, "hold"), (13, up, {"pelvis": (0, 0.03, 0.06)}, "whip"),
                                         (15, down, {"pelvis": (0, -0.04, -0.44)}, "hold"), (24, down, {"pelvis": (0, -0.04, -0.43)}, "settle"),
                                         (44, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 15})
    return [a, b, c]


def decoy(arm):
    # Effigy (instant, fire 2): a shoulder drops as if to go one way and the body slips out the
    # other, low, a hand left hanging in the air where the likeness stands.
    feint = merge({"thigh_l": (-40, 0, 14), "calf_l": (56, 0, 0), "foot_l": (-16, -10, 0), "thigh_r": (2, 0, -20), "calf_r": (20, 0, 0), "foot_r": (-10, 14, 0)},
                  arms((0.6, 0.2, -0.7), (0.2, 0.7, -0.5), (0.7, 0.3, 0.1), (0.6, 0.6, 0.4)),
                  {"spine_01": (16, 16, 24), "spine_02": (6, 8, 14), "head": (-6, -14, -20)})
    slip = merge({"thigh_l": (0, 0, 20), "calf_l": (26, 0, 0), "foot_l": (-14, -14, 0), "thigh_r": (-52, 0, -14), "calf_r": (66, 0, 0), "foot_r": (-14, 10, 0)},
                 arms((0.9, 0.2, 0.3), (0.8, 0.2, 0.7), (0.5, -0.3, -0.8), (0.2, 0.4, -0.7)),
                 {"spine_01": (22, -18, -26), "spine_02": (8, -10, -16), "head": (-10, 12, 34)})
    return _clip(arm, "move_decoy", 26, [(0, READY, {"pelvis": (0, 0, -0.03)}, "snap"), (2, feint, {"pelvis": (0.05, 0, -0.16)}, "whip"),
                                        (8, slip, {"pelvis": (-0.09, 0.02, -0.2)}, "hold"), (12, slip, {"pelvis": (-0.1, 0.02, -0.2)}, "settle"),
                                        (26, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})


def melt(arm):
    # Stealth (instant, fire 2): both forearms close across the face like a drawn hood, the body
    # folds in behind them and turns side-on, then goes on low, one hand feeling ahead.
    fold = merge(sym("thigh", -34, 0, 0), sym("calf", 58, 0, 0), sym("foot", -24, 0, 0),
                 arms((-0.1, 0.8, 0.1), (-0.6, 0.3, 0.8)), {"spine_01": (24, 0, 18), "spine_02": (14, 0, 12), "chest": (6, 0, 8), "neck": (10, 0, 0), "head": (16, 0, -10)})
    creep = merge({"thigh_l": (-52, 0, 0), "calf_l": (66, 0, 0), "foot_l": (-14, 0, 0), "thigh_r": (-6, 0, 0), "calf_r": (56, 0, 0), "foot_r": (-18, 0, 0)},
                  arms((0.2, 0.9, -0.3), (0.0, 1, 0.0), (0.5, -0.2, -0.8), (-0.2, 0.6, -0.5)),
                  {"spine_01": (28, 0, -10), "spine_02": (10, 0, -6), "head": (-24, 0, 8)})
    return _clip(arm, "move_melt", 28, [(0, READY, {"pelvis": (0, 0, -0.03)}, "snap"), (2, merge(fold, {"spine_01": (14, 0, 8)}), {"pelvis": (0, 0, -0.12)}, "settle"),
                                       (8, fold, {"pelvis": (0, 0.02, -0.2)}, "ease"), (17, creep, {"pelvis": (0, -0.03, -0.2)}, "ease"),
                                       (28, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})


def war_shape(arm):
    # Form (instant, fire 2): doubles over as if struck, fists on the thighs, two heaves of the
    # back; then the spine straightens from the hips up, the shoulders go wide and the head
    # comes last. It stands there a beat, larger, before the hands close.
    over = merge(WIDE, sym("calf", 40, 0, 0), sym("thigh", -34, 0, 10), arms((0.5, 0.3, -0.9), (-0.2, 0.7, -0.6)),
                 {"spine_01": (40, 0, 0), "spine_02": (24, 0, 0), "chest": (12, 0, 0), "neck": (14, 0, 0), "head": (20, 0, 0)})
    heave = merge(over, {"spine_02": (12, 0, 0), "chest": (2, 0, 0), "spine_01": (36, 0, 0)}, sym("clavicle", 0, -10, 0))
    rise = merge(WIDE, arms((0.8, -0.25, -0.5), (0.7, 0.2, -0.6)), sym("clavicle", 0, -12, 0),
                 {"spine_01": (0, 0, 0), "spine_02": (-6, 0, 0), "chest": (-8, 0, 0), "neck": (4, 0, 0), "head": (16, 0, 0)})
    stand = merge(rise, arms((0.9, -0.1, -0.35), (0.65, 0.35, 0.3)), {"neck": (0, 0, 0), "head": (-2, 0, 0)})
    return _clip(arm, "move_war_shape", 46, [(0, READY, {"pelvis": (0, 0, -0.03)}, "snap"), (2, over, {"pelvis": (0, 0.02, -0.2)}, "settle"),
                                            (7, heave, {"pelvis": (0, 0.02, -0.17)}, "ease"), (11, over, {"pelvis": (0, 0.02, -0.21)}, "whip"),
                                            (17, rise, {"pelvis": (0, 0, -0.05)}, "ease"), (23, stand, {"pelvis": (0, 0, -0.02)}, "hold"),
                                            (32, stand, {"pelvis": (0, 0, -0.02)}, "settle"), (46, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})


def kindle(arm):
    # Area at range, 250 ms windup (fire 8): scoops low with the right hand as if from a hearth
    # and lobs it on, palm up, the arm following it out. White-hot (`4`, 350 ms, fire 11): both
    # hands cup it at the breast, the body closing round it, and cast it down with a stamp.
    scoop = merge({"thigh_l": (-46, 0, 0), "calf_l": (56, 0, 0), "foot_l": (-10, 0, 0), "thigh_r": (2, 0, 0), "calf_r": (54, 0, 0), "foot_r": (-30, 0, 0)},
                  arms((0.6, 0.2, -0.6), (0.3, 0.7, -0.2), (0.4, -0.35, -0.9), (0.2, -0.1, -1)),
                  {"spine_01": (28, 0, -24), "spine_02": (10, 0, -16), "head": (-22, 0, 34)})
    lob = merge({"thigh_l": (-28, 0, 0), "calf_l": (26, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (20, 0, 0), "calf_r": (14, 0, 0), "foot_r": (-30, 0, 0)},
                arms((0.7, -0.2, -0.6), (0.5, 0.2, -0.7), (0.05, 0.95, 0.35), (0.0, 0.85, 0.6)),
                {"hand_r": (36, 0, 0), "spine_01": (-2, 0, 14), "spine_02": (-4, 0, 12), "chest": (-4, 0, 6), "head": (-6, 0, -24)})
    a = _clip(arm, "move_kindle", 28, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (6, scoop, {"pelvis": (0, 0.04, -0.24)}, "whip"),
                                      (8, lob, {"pelvis": (0, -0.05, -0.05)}, "settle"), (14, lob, {"pelvis": (0, -0.05, -0.05)}, "settle"),
                                      (28, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 8})
    cup = merge({"thigh_l": (-20, 0, 0), "calf_l": (40, 0, 0), "foot_l": (-20, 0, 0), "thigh_r": (-20, 0, 0), "calf_r": (40, 0, 0), "foot_r": (-20, 0, 0)},
                arms((0.3, 0.5, -0.7), (-0.6, 0.6, 0.4)), {"spine_01": (20, 0, 0), "spine_02": (16, 0, 0), "chest": (8, 0, 0), "head": (14, 0, 0)})
    lift = merge({"thigh_l": (-74, 0, 0), "calf_l": (84, 0, 0), "foot_l": (8, 0, 0), "thigh_r": (2, 0, 0), "calf_r": (10, 0, 0), "foot_r": (16, 0, 0)},
                 arms((0.25, 0.4, 0.9), (0.0, 0.2, 1)), {"spine_01": (-12, 0, 0), "spine_02": (-8, 0, 0), "head": (-10, 0, 0)})
    cast = merge({"thigh_l": (-50, 0, 0), "calf_l": (46, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (26, 0, 0), "calf_r": (26, 0, 0), "foot_r": (-34, 0, 0)},
                 arms((0.35, 0.95, -0.2), (0.3, 1, -0.3)), sym("hand", -30, 0, 0),
                 {"spine_01": (30, 0, 0), "spine_02": (12, 0, 0), "chest": (4, 0, 0), "head": (-26, 0, 0)})
    b = _clip(arm, "move_kindle4", 38, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (4, cup, {"pelvis": (0, 0.02, -0.12)}, "ease"),
                                       (9, lift, {"pelvis": (0, 0.05, 0.02)}, "whip"), (11, cast, {"pelvis": (0, -0.1, -0.17)}, "hold"),
                                       (19, cast, {"pelvis": (0, -0.1, -0.16)}, "settle"), (38, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 11})
    return [a, b]


def straw_man(arm):
    # Effigy thrown ahead (instant, fire 2): slung underarm from behind the hip like a sack, and
    # both hands let go of it. Trading places (`2`, instant): lands in its place turned half
    # away, knees bent, arms still out from the pull, and looks round.
    sling = merge({"thigh_l": (-40, 0, 0), "calf_l": (36, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (22, 0, 0), "calf_r": (22, 0, 0), "foot_r": (-32, 0, 0)},
                  arms((0.0, 0.95, 0.1), (-0.1, 1, 0.3), (0.0, 0.95, 0.1), (-0.1, 1, 0.3)),
                  {"spine_01": (4, 0, 16), "spine_02": (0, 0, 12), "chest": (-4, 0, 6), "head": (-6, 0, -22)})
    heft = merge({"thigh_l": (-20, 0, 0), "calf_l": (40, 0, 0), "thigh_r": (-6, 0, 0), "calf_r": (50, 0, 0), "foot_r": (-24, 0, 0)},
                 arms((-0.5, 0.2, -0.8), (-0.5, -0.4, -0.8), (0.6, -0.5, -0.6), (0.4, -0.6, -0.7)),
                 {"spine_01": (24, 0, -30), "spine_02": (10, 0, -20), "head": (-16, 0, 40)})
    a = _clip(arm, "move_straw_man", 28, [(0, READY, {"pelvis": (0, 0, -0.03)}, "snap"), (2, heft, {"pelvis": (0, 0.06, -0.18)}, "whip"),
                                         (6, sling, {"pelvis": (0, -0.09, -0.08)}, "hold"), (12, sling, {"pelvis": (0, -0.09, -0.08)}, "settle"),
                                         (28, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})
    arrive = merge(sym("thigh", -48, 0, 10), sym("calf", 74, 0, 0), sym("foot", -26, -8, 0), arms((0.8, 0.4, 0.0), (0.6, 0.6, 0.4)),
                   {"spine_01": (20, 0, 40), "spine_02": (8, 0, 24), "chest": (2, 0, 10), "head": (-4, 0, 10)})
    look = merge(STANCE, arms((0.5, 0.3, -0.7), (0.2, 0.7, -0.3)), {"spine_01": (10, 0, -10), "spine_02": (4, 0, -6), "head": (-6, 0, 14)})
    b = _clip(arm, "move_straw_man2", 24, [(0, arrive, {"pelvis": (0, 0, -0.3)}, "hold"), (2, arrive, {"pelvis": (0, 0, -0.31)}, "settle"),
                                          (11, look, {"pelvis": (0, 0, -0.08)}, "ease"), (24, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})
    return [a, b]


def second_breath(arm):
    # Support on themself (instant, fire 2): hands to the knees, spent; one long breath fills the
    # back and lifts them by the shoulders; a fist knocks twice on the breastbone.
    spent = merge(sym("thigh", -34, 0, 4), sym("calf", 40, 0, 0), sym("foot", -8, 0, 0), arms((0.25, 0.45, -0.9), (0.05, 0.35, -0.95)),
                  {"spine_01": (38, 0, 0), "spine_02": (18, 0, 0), "chest": (8, 0, 0), "head": (10, 0, 0)})
    full = merge(STANCE, arms((0.5, -0.3, -0.8), (0.4, 0.0, -0.9)), sym("clavicle", 0, -10, 0),
                 {"spine_01": (-6, 0, 0), "spine_02": (-8, 0, 0), "chest": (-10, 0, 0), "head": (-16, 0, 0)})
    fist = merge(STANCE, arms((0.4, 0.0, -0.9), (0.2, 0.3, -0.9), (0.5, 0.5, -0.5), (-0.8, 0.5, 0.35)), {"spine_01": (2, 0, 0), "head": (2, 0, 0)})
    off = merge(fist, arms((0.4, 0.0, -0.9), (0.2, 0.3, -0.9), (0.5, 0.6, -0.4), (-0.5, 0.8, 0.35)))
    return _clip(arm, "move_second_breath", 44, [(0, READY, {"pelvis": (0, 0, -0.03)}, "snap"), (2, spent, {"pelvis": (0, 0.05, -0.14)}, "ease"),
                                                (8, merge(spent, {"spine_02": (12, 0, 0)}), {"pelvis": (0, 0.05, -0.12)}, "ease"),
                                                (17, full, {"pelvis": (0, 0, 0.01)}, "ease"), (22, off, {"pelvis": (0, 0, -0.02)}, "whip"),
                                                (24, fist, {"pelvis": (0, 0, -0.03)}, "settle"), (27, off, {"pelvis": (0, 0, -0.02)}, "whip"),
                                                (29, fist, {"pelvis": (0, 0, -0.03)}, "settle"), (44, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 2})


def cast_net(arm):
    # Line, 300 ms windup (fire 9): gathers the net in both hands behind the right shoulder, turns
    # through a half circle with it and opens both arms on the release, so it spreads.
    gather = merge({"thigh_l": (-30, 0, 0), "calf_l": (36, 0, 0), "thigh_r": (6, 0, 0), "calf_r": (34, 0, 0), "foot_r": (-24, 0, 0)},
                   arms((-0.6, 0.6, 0.3), (-0.8, -0.1, 0.5), (0.8, -0.3, 0.3), (0.4, -0.5, 0.7)),
                   {"spine_01": (-2, 0, -36), "spine_02": (-2, 0, -26), "chest": (0, 0, -14), "head": (0, 0, 60)})
    spread = merge({"thigh_l": (-36, 0, 0), "calf_l": (32, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (22, 0, 0), "calf_r": (18, 0, 0), "foot_r": (-30, 0, 0)},
                   arms((0.45, 0.85, 0.1), (0.5, 0.85, 0.15), (0.2, 1, 0.1), (0.15, 1, 0.1)),
                   {"spine_01": (16, 0, 16), "spine_02": (6, 0, 12), "chest": (2, 0, 6), "head": (-14, 0, -26)})
    return _clip(arm, "move_cast_net", 32, [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (7, gather, {"pelvis": (0, 0.05, -0.07)}, "whip"),
                                           (9, spread, {"pelvis": (0, -0.08, -0.1)}, "hold"), (15, spread, {"pelvis": (0, -0.08, -0.1)}, "settle"),
                                           (32, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 9})


def last_cut(arm):
    # Lunge ultimate (instant, fire 3): folds down over the weapon, both hands at the left hip,
    # goes in behind the shoulder, and draws up through the target in one rising cut; stands with
    # the arm high and the back to it, then lowers it.
    low = merge({"thigh_l": (-70, 0, 0), "calf_l": (74, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (30, 0, 0), "calf_r": (30, 0, 0), "foot_r": (24, 0, 0)},
                arms((0.5, -0.4, -0.7), (-0.2, 0.2, -0.9), (-0.5, 0.4, -0.7), (-0.9, -0.3, -0.3)),
                {"spine_01": (40, 0, 32), "spine_02": (14, 0, 20), "neck": (-14, 0, -10), "head": (-20, 0, -30)})
    cut = merge({"thigh_l": (22, 0, 0), "calf_l": (16, 0, 0), "foot_l": (-30, 0, 0), "thigh_r": (-34, 0, 0), "calf_r": (30, 0, 0), "foot_r": (0, 0, 0)},
                arms((0.6, -0.5, -0.6), (0.4, -0.2, -0.9), (0.55, 0.35, 0.8), (0.5, 0.0, 1)),
                {"spine_01": (-6, 0, -28), "spine_02": (-8, 0, -20), "chest": (-6, 0, -10), "head": (4, 0, 26)})
    return _clip(arm, "move_last_cut", 40, [(0, READY, {"pelvis": (0, 0, -0.03)}, "snap"), (3, low, {"pelvis": (0, 0.03, -0.28)}, "ease"),
                                           (9, merge(low, {"spine_01": (44, 0, 36)}), {"pelvis": (0, -0.1, -0.28)}, "whip"),
                                           (11, cut, {"pelvis": (0, -0.12, 0.0)}, "hold"), (23, cut, {"pelvis": (0, -0.11, -0.01)}, "settle"),
                                           (40, READY, {"pelvis": (0, 0, -0.03)})], markers={"fire": 3})


def steel_rain(arm):
    # Area ultimate that falls for a while, 400 ms windup (fire 12): one arm goes up, the whole
    # side of the body stretching after it, and holds; it drops to point, and the hand beats time
    # as it comes down.
    reach = merge({"thigh_l": (-4, 0, 0), "calf_l": (6, 0, 0), "foot_l": (12, 0, 0), "thigh_r": (4, 0, 0), "calf_r": (4, 0, 0), "foot_r": (18, 0, 0)},
                  arms((0.5, 0.1, -0.8), (0.3, 0.6, -0.6), (0.15, 0.1, 1), (0.05, 0.05, 1)),
                  {"spine_01": (-8, 8, -10), "spine_02": (-6, 6, -8), "chest": (-4, 4, -4), "head": (-24, 0, 10)})
    point = merge({"thigh_l": (-36, 0, 0), "calf_l": (34, 0, 0), "foot_l": (0, 0, 0), "thigh_r": (20, 0, 0), "calf_r": (20, 0, 0), "foot_r": (-30, 0, 0)},
                  arms((0.7, -0.2, -0.6), (0.6, 0.1, -0.7), (0.0, 1, 0.05), (0.0, 1, 0.0)),
                  {"spine_01": (12, 0, 14), "spine_02": (4, 0, 10), "head": (-8, 0, -22)})
    beat = merge(point, arms((0.7, -0.2, -0.6), (0.6, 0.1, -0.7), (0.0, 0.9, 0.35), (0.0, 0.9, 0.5)))
    keys = [(0, READY, {"pelvis": (0, 0, -0.03)}, "ease"), (4, merge(READY, {"spine_01": (12, 0, 0)}), {"pelvis": (0, 0, -0.08)}, "ease"),
            (9, reach, {"pelvis": (0, 0.02, 0.04)}, "hold"), (10, reach, {"pelvis": (0, 0.02, 0.04)}, "whip"), (12, point, {"pelvis": (0, -0.07, -0.1)}, "hold")]
    for f in (17, 25, 33):
        keys += [(f, point, {"pelvis": (0, -0.07, -0.1)}, "ease"), (f + 4, beat, {"pelvis": (0, -0.05, -0.08)}, "whip")]
    keys += [(41, point, {"pelvis": (0, -0.07, -0.1)}, "settle"), (54, READY, {"pelvis": (0, 0, -0.03)})]
    return _clip(arm, "move_steel_rain", 54, keys, markers={"fire": 12})


ALL = [whirlwind, shoulder_charge, hook_throw, battle_cry, vanish, leap, meteor_call, channel,
       arcane_bolt, frost_nova, benediction, smoke_roll, riposte, knife_fan, earthsplitter,
       heave, uproot, shove, side_throw, javelin, vault,
       turn_aside, shot_step, drumbeat, decoy, melt, war_shape, kindle, straw_man,
       second_breath, cast_net, last_cut, steel_rain]


def add(arm):
    """Create (or replace: `clips.new_action`) every move clip on the library's armature. Returns
    their names."""
    out = []
    kinetics.enabled = True
    try:
        for f in ALL:
            made = f(arm)
            out += [a.name for a in (made if isinstance(made, list) else [made])]
    finally:
        kinetics.enabled = False
    return out
