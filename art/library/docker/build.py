# SPDX-License-Identifier: AGPL-3.0-or-later
"""The docker (docs/design/new-champion-kedge.md, 24 §3): how Kedge stands, walks, runs and strikes,
with her anchor in hand and, as `<clip>_bare`, without it. A stance of its own rather than a
champion's pack, for she isn't one of the roster yet: a recipe takes it as the attack `lib.docker`.

    blender -b --python art/library/docker/build.py -- --out art/library/docker/docker.blend [--only idle,run]
    blender -b art/library/docker/docker.blend --python tools/blender/run.py -- export --id docker --kind stance

Every movement is a lift: feet wide, hips under the load, the back straight. The anchor lies across her
shoulders and she turns under it, so its ends come round last and carry on after her. She never lets
it get away from her, and she's never quick with it. Without it she's another person: up on her toes,
fists on her hips, short clubbing forearms.

Built on the skeleton of the body she wears (the heavy feminine base), so the yoke lies where her
shoulders are. The right hand holds the anchor by the bone `prop_r`: +Y runs down the shank to the
crown, X along its arms. Wrists are the forge's work (`grip.rs`, 22 §4.7).
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "blender"))

import bpy  # noqa: E402
from mathutils import Matrix, Vector  # noqa: E402

from mftr_blender import clips, creator, kinetics, mesh, rig  # noqa: E402
from mftr_blender.clips import at, ik, merge, sym  # noqa: E402
from mftr_blender.combat import body, hips, plant  # noqa: E402
from mftr_blender.library import _clip, gait  # noqa: E402

GRIP = 1.36         # from the fist to the anchor's crown, along the shank


# --- The anchor -------------------------------------------------------------------------------

def anchor(fist, way, arms, left=None, r_hand=(0.1, 0.35, 0.9), l_hand=(0.1, 0.35, 0.9), r_pole=(0.6, 0.3, -1.0),
           l_pole=(0.6, 0.3, -1.0), chest=False):
    """The anchor held: the right fist at `fist` on its shank, the crown toward `way`, its arms along
    `arms` (armature space: x left, -y ahead), the left fist `left` meters nearer the crown. `r_hand`
    and `l_hand` are which way the hands point (out, fwd, up), the poles where the elbows go.
    `chest`: all of it said for an upright chest at rest and carried along by it."""
    return {"_anchor": dict(fist=Vector(fist), way=Vector(way).normalized(), arms=Vector(arms), left=left, r=r_hand, l=l_hand,
                            rp=r_pole, lp=l_pole, chest=chest)}


def yoke(yaw=22.0, tilt=0.0, roll=8.0, up=0.0, slide=0.0, back=0.0):
    """Across the shoulders behind the neck: turned `yaw` degrees (the crown's end back), its crown
    `tilt` degrees down, its arms rolled `roll` (the front one down)."""
    y, t, r = (math.radians(a) for a in (yaw, tilt, roll))
    way = Vector((math.cos(y) * math.cos(t), math.sin(y) * math.cos(t), -math.sin(t)))
    flat = Vector((math.sin(y), -math.cos(y), 0.0))
    over = way.cross(flat).normalized()
    arms = flat * math.cos(r) + over * math.sin(r) * (1 if over.z < 0 else -1)
    mid = Vector((0.0, 0.150 + back, 1.635 + up))
    return anchor(mid - way * (0.50 - slide), way, arms, left=0.98, r_hand=(0.15, -0.55, 0.8), l_hand=(0.15, -0.6, 0.8),
                  r_pole=(0.45, 0.35, -1.0), l_pole=(0.45, 0.15, -1.0), chest=True)


def _turn(armature, bone, way, arms):
    """The whole turn from rest that lays `bone`'s Y along `way` and its X along `arms`."""
    y = way.normalized()
    x = (arms - y * arms.dot(y)).normalized()
    m = Matrix((x, y, x.cross(y))).transposed()
    return m.to_quaternion() @ armature.data.bones[bone].matrix_local.to_quaternion().inverted()


def held(armature, pose, locs):
    """`pose` with its `_anchor` turned into the arms that hold it."""
    a = pose.get("_anchor")
    if a is None:
        return pose
    pose = {k: v for k, v in pose.items() if k != "_anchor"}
    bones = clips.full_body(armature)
    pb = armature.pose.bones

    def read():
        for b in pb:
            b.location = Vector()
        clips.pose_only(armature, pose, bones, locs)

    fist, way, arms = a["fist"], a["way"], a["arms"]
    read()
    if a["chest"]:
        rest = armature.data.bones["chest"]
        q = pb["chest"].matrix.to_quaternion() @ rest.matrix_local.to_quaternion().inverted()
        fist = pb["chest"].head + q @ (fist - rest.head_local)
        way, arms = q @ way, q @ arms
    else:
        q = None
    spots = {"r": fist}
    if a["left"] is not None:
        spots["l"] = fist + way * a["left"]
    pose["prop_r"] = {"turn": _turn(armature, "prop_r", way, arms)}
    to = {}
    for s, spot in spots.items():
        aim = clips.aim(*a[s], side=s)["aim"]
        aim = tuple(q @ Vector(aim)) if q is not None else aim
        to[s] = spot - Vector(aim).normalized() * 0.12
        for _ in range(3):
            pose[f"ik_hand_{s}"] = ik(tuple(to[s]), aim=aim, pole=a[s + "p"])
            read()
            to[s] = to[s] + (spot - pb[f"prop_{s}"].head)
        pose[f"ik_hand_{s}"] = ik(tuple(to[s]), aim=aim, pole=a[s + "p"])
        pose[f"fingers_{s}"], pose[f"thumb_{s}"] = (80, 0, 0), (40, 0, 0)
    return pose


def clip(armature, name, frames, keys, **more):
    keys = [tuple(k) + ("ease",) * (4 - len(k)) for k in keys]
    return _clip(armature, name, frames, [(f, held(armature, p, l), l, e) for f, p, l, e in keys], **more)


# --- With the anchor --------------------------------------------------------------------------

# At ease under the load: feet wide, knees soft, the back straight, the chin up.
STAND = merge(plant((0.23, 0.07, 16), (0.25, -0.09, 24)), body(8, lean=9, hips=0.4, look=0, nod=-5), yoke())
STAND_DOWN = hips(0.075)
# About to use it: lower, wider, wound a little to the right.
SET = merge(plant((0.26, 0.20, 10), (0.30, -0.20, 40)), body(-22, lean=14, side=-2, hips=0.6, nod=-2), yoke(12, tilt=-4, roll=8))
SET_DOWN = hips(0.17, -0.01, -0.02)


def idle(arm):
    # She breathes with the whole of her: the anchor sinks into the knees and is lifted again, and
    # the weight goes from one leg to the other. Its ends come after.
    left = merge(plant((0.23, 0.07, 16), (0.25, -0.09, 24)), body(10, lean=10, side=2.5, hips=0.4, nod=-3), yoke(22, tilt=2.5, up=-0.004))
    high = merge(plant((0.23, 0.07, 16), (0.25, -0.09, 24)), body(7, lean=6, side=0, hips=0.4, nod=-8), yoke(22, tilt=0, up=0.012))
    right = merge(plant((0.23, 0.07, 16), (0.25, -0.09, 24)), body(5, lean=10, side=-2.5, hips=0.4, nod=-3), yoke(22, tilt=-2.5, up=-0.004))
    keys = [(0, left, hips(0.095, 0, 0.032)), (26, high, hips(0.050, 0, 0.012)), (52, right, hips(0.095, 0, -0.030)), (78, high, hips(0.050, 0, -0.008))]
    return clip(arm, "idle", 104, keys, loop=True)


def idle_ready(arm):
    a = SET
    b = merge(SET, body(-25, lean=16, side=-4, hips=0.6, nod=-2), yoke(12, tilt=-7, roll=8))
    c = merge(SET, body(-19, lean=12, side=0, hips=0.6, nod=-3), yoke(12, tilt=-2, roll=8, up=0.008))
    return clip(arm, "idle_ready", 48, [(0, a, SET_DOWN), (15, b, hips(0.195, -0.015, -0.045)), (33, c, hips(0.155, 0.0, 0.0))], loop=True)


def idle_fidget_1(arm):
    # The load has slipped: she sits under it, throws it up off her shoulders and catches it
    # higher, blows out her cheeks, and rolls her neck against the iron.
    sit = merge(STAND, plant((0.25, 0.07, 18), (0.27, -0.09, 26)), body(8, lean=17, hips=0.4, nod=2), yoke(22, up=-0.02, back=0.01))
    toss = merge(plant((0.23, 0.07, 16, 0.5), (0.25, -0.09, 24, 0.5)), body(8, lean=1, hips=0.4, nod=-10), sym("clavicle", 0, -14, 0), yoke(22, up=0.10, slide=0.03))
    catch = merge(STAND, plant((0.25, 0.07, 18), (0.27, -0.09, 26)), body(8, lean=15, hips=0.4, nod=4), yoke(22, up=-0.01, slide=0.03))
    ease = merge(STAND, body(8, lean=9, hips=0.4, look=26, nod=-2, tilt=10), yoke(22))
    other = merge(STAND, body(8, lean=9, hips=0.4, look=-22, nod=2, tilt=-10), yoke(22))
    keys = [(0, STAND, STAND_DOWN), (12, sit, hips(0.20), "whip"), (19, toss, hips(-0.005), "snap"), (24, catch, hips(0.17), "settle"),
            (36, STAND, hips(0.08)), (50, ease, hips(0.075, 0, 0.02)), (66, other, hips(0.075, 0, -0.02)), (82, STAND, STAND_DOWN)]
    return clip(arm, "idle_fidget_1", 82, keys, jolts=[(24, 0.5)])


def _under(tilt, bounce, yaw=22.0):
    """The yoke while she goes: each footfall comes through her a moment later, the ends dip after
    it, and it leans to the leg that carries it."""
    def upper(p):
        s = math.sin(2 * math.pi * (p - 0.14))
        d = math.cos(4 * math.pi * (p - 0.24))
        return merge(yoke(yaw + 2.5 * math.sin(2 * math.pi * (p - 0.30)), tilt=tilt * s, roll=8 - 3 * d, up=-bounce * d),
                     {"head": (-9 - 1.5 * d, 0, 0), "neck": (-4, 0, 0)})
    return upper


def _go(arm, name, frames, stride, speed, upper, **how):
    keys = gait(frames, stride, upper=upper, **how)
    return clip(arm, name, frames, keys, loop=True, markers={"foot_l": 0, "foot_r": frames // 2}, stride_speed=speed)


def walk(arm):
    return _go(arm, "walk", 32, 0.925, 140.0, _under(3.5, 0.010), contact=0.62, lift=0.09, bob=0.03, lean=9, twist=5, width=0.18, crouch=0.06, roll=5.0)


def run(arm):
    # A docker's trot: short steps under a load, never both feet far from the ground.
    return _go(arm, "run", 20, 1.055, 330.0, _under(4.5, 0.018), contact=0.48, lift=0.13, bob=0.055, lean=15, twist=5, width=0.18, crouch=0.085, roll=5.5)


def run_fast(arm):
    return _go(arm, "run_fast", 17, 1.12, 450.0, _under(5.0, 0.022), contact=0.44, lift=0.17, bob=0.06, lean=19, twist=6, width=0.18, crouch=0.09, roll=6.0)


def attack_1(arm):
    # The crossbeam. She doesn't lift it: she winds her whole trunk to the right under it, steps
    # through with the right foot and turns, and the wooden end comes round from behind, last.
    wind = merge(plant((0.25, 0.24, -6, 0.25), (0.31, -0.24, 58)), body(-64, lean=16, side=-6, hips=0.6, look=4), yoke(6, tilt=-10))
    hit = merge(plant((0.27, 0.06, 48), (0.20, 0.42, 4)), body(90, lean=16, side=-6, hips=0.68, look=12), yoke(4, tilt=-20, roll=10))
    past = merge(plant((0.27, 0.06, 55), (0.20, 0.42, -8)), body(108, lean=20, side=-6, hips=0.68, look=30), yoke(4, tilt=-24, roll=10))
    back = merge(plant((0.25, 0.08, 26, 0.0), (0.24, 0.10, 14)), body(40, lean=14, side=0, hips=0.6, look=8), yoke(12, tilt=-6))
    keys = [(0, STAND, STAND_DOWN), (8, wind, hips(0.21, -0.07, -0.07), "strike"), (16, hit, hips(0.19, 0.14, 0.02), "snap"),
            (19, past, hips(0.23, 0.15, 0.03), "settle"), (26, merge(past, body(111, lean=21, side=-6, hips=0.68, look=34)), hips(0.22, 0.14, 0.03)),
            (38, back, hips(0.15, 0.05, 0.0)), (52, STAND, STAND_DOWN)]
    return clip(arm, "attack_1", 52, keys, markers={"fire": 16}, jolts=[(16, 0.8)])


def attack_2(arm):
    # The flukes. The other way round, further: the iron end is the heavy one, it starts late and
    # drags her on past the mark, and she has to sit down under it to stop it.
    wind = merge(plant((0.30, -0.10, 60), (0.24, 0.20, 0, 0.25)), body(66, lean=16, side=6, hips=0.6, look=-2), yoke(8, tilt=-8))
    hit = merge(plant((0.21, 0.42, 2), (0.27, 0.00, 50)), body(-76, lean=17, side=8, hips=0.68, look=-8), yoke(4, tilt=20, roll=-14))
    past = merge(plant((0.21, 0.42, -10), (0.28, 0.00, 62)), body(-106, lean=22, side=9, hips=0.68, look=-32), yoke(4, tilt=25, roll=-14))
    back = merge(plant((0.24, 0.16, 8), (0.26, -0.06, 30)), body(-40, lean=15, side=2, hips=0.6, look=-6), yoke(12, tilt=8))
    keys = [(0, STAND, STAND_DOWN), (8, wind, hips(0.20, -0.05, 0.07), "strike"), (16, hit, hips(0.20, 0.13, -0.02), "snap"),
            (20, past, hips(0.27, 0.15, -0.04), "settle"), (28, merge(past, body(-110, lean=23, side=8, hips=0.68, look=-36)), hips(0.26, 0.14, -0.04)),
            (40, back, hips(0.16, 0.05, 0.0)), (54, STAND, STAND_DOWN)]
    return clip(arm, "attack_2", 54, keys, markers={"fire": 16}, jolts=[(16, 1.0)])


def attack_3(arm):
    # Off the shoulder. Her knees throw it up; her hands only say where, and it falls flukes first
    # with her weight behind it. Getting it back up is a lift: squat, stand, and under it.
    dip = merge(plant((0.26, 0.10, 14), (0.28, -0.12, 30)), body(4, lean=20, hips=0.5, nod=-6), yoke(22, up=-0.02))
    high = merge(plant((0.25, 0.14, 10, 0.4), (0.27, -0.14, 26, 0.7)), body(-10, lean=-7, hips=0.5, curl=-8, nod=-6), sym("clavicle", 0, -10, 0),
                 anchor((-0.22, 0.0, 1.96), (0.28, 0.36, 0.66), (1, -0.2, 0), left=0.40, r_hand=(0.05, 0.1, 1.0), l_hand=(-0.2, 0.1, 1.0), r_pole=(0.9, 0.6, 0.2), l_pole=(0.9, 0.6, 0.2)))
    fall = merge(plant((0.24, 0.32, 8), (0.28, -0.20, 26, 0.7)), body(2, lean=14, hips=0.5, curl=2, nod=-4),
                 anchor((-0.14, -0.50, 1.72), (0.06, -0.72, 0.60), (1, 0, 0), left=0.50, r_hand=(0.0, 0.9, 0.5), l_hand=(-0.1, 0.9, 0.5), r_pole=(1.0, 0.1, -0.4), l_pole=(1.0, 0.1, -0.4)))
    hit = merge(plant((0.25, 0.46, 8), (0.28, -0.26, 26, 0.9)), body(6, lean=40, hips=0.55, curl=6, nod=-10),
                anchor((-0.12, -0.52, 0.90), (0.04, -0.84, -0.50), (1, 0, 0), left=0.46, r_hand=(0.0, 0.8, -0.6), l_hand=(-0.1, 0.8, -0.6), r_pole=(1.0, -0.1, -0.2), l_pole=(1.0, -0.1, -0.2)))
    sunk = merge(hit, body(7, lean=44, hips=0.55, curl=9, nod=-8))
    squat = merge(plant((0.27, 0.30, 18), (0.29, -0.06, 30, 0.2)), body(0, lean=30, hips=0.5, curl=2, nod=-14),
                  anchor((-0.20, -0.40, 0.84), (0.42, -0.72, -0.18), (0.8, 0.5, 0.2), left=0.60, r_hand=(0.1, 0.5, -0.8), l_hand=(0.0, 0.5, -0.8), r_pole=(1.0, -0.3, -0.4), l_pole=(1.0, -0.3, -0.4)))
    press = merge(plant((0.25, 0.16, 16, 0.2), (0.27, -0.06, 26, 0.3)), body(6, lean=0, hips=0.5, nod=-10), sym("clavicle", 0, -12, 0),
                  anchor((-0.40, -0.14, 1.95), (1.0, -0.05, 0.02), (0.05, -1.0, 0.2), left=0.74, r_hand=(0.1, -0.05, 1.0), l_hand=(0.1, -0.05, 1.0), r_pole=(0.8, 0.5, -0.4), l_pole=(0.8, 0.5, -0.4)))
    keys = [(0, STAND, STAND_DOWN), (5, dip, hips(0.21)), (10, high, hips(-0.02, 0.02), "whip"), (13, fall, hips(0.10, 0.12), "snap"),
            (16, hit, hips(0.33, 0.20)), (21, sunk, hips(0.36, 0.21)), (26, sunk, hips(0.35, 0.20)), (35, squat, hips(0.36, 0.06)),
            (45, press, hips(0.02)), (51, merge(STAND, yoke(22, up=-0.01)), hips(0.13)), (58, STAND, STAND_DOWN)]
    return clip(arm, "attack_3", 58, keys, markers={"fire": 16}, jolts=[(16, 1.4), (51, 0.4)])


def attack_4(arm):
    # A shove. It comes down off her shoulders to her hip as she turns away, and she walks through
    # the mark behind it, crown first, as one shifts a boat.
    load = merge(plant((0.24, 0.20, 0), (0.31, -0.28, 55)), body(-52, lean=18, side=-5, hips=0.6, look=2),
                 anchor((-0.46, 0.16, 1.10), (0.24, -0.94, 0.10), (1, 0.25, 0), left=0.62, r_hand=(0.2, 0.6, -0.8), l_hand=(-0.3, 0.7, -0.6), r_pole=(0.7, -1.0, 0.1), l_pole=(1.0, 0.1, -0.7)))
    ram = merge(plant((0.24, 0.02, 32, 0.6), (0.24, 0.58, 6)), body(18, lean=27, side=0, hips=0.6, curl=3, nod=-8),
                anchor((-0.20, -0.44, 1.14), (0.05, -0.99, 0.06), (1, 0.05, 0), left=0.44, r_hand=(0.0, 0.9, -0.4), l_hand=(-0.1, 0.9, -0.4), r_pole=(1.0, 0.0, -0.7), l_pole=(1.0, 0.0, -0.7)))
    lean = merge(ram, body(22, lean=31, hips=0.6, curl=5, nod=-8))
    draw = merge(plant((0.25, 0.12, 16), (0.26, 0.20, 16)), body(-4, lean=16, hips=0.5, nod=-6),
                 anchor((-0.32, -0.26, 1.06), (0.62, -0.76, 0.0), (0.76, 0.62, 0), left=0.70, r_hand=(0.1, 0.6, -0.7), l_hand=(0.0, 0.6, -0.7), r_pole=(1.0, -0.4, -0.3), l_pole=(1.0, -0.4, -0.3)))
    press = merge(plant((0.24, 0.10, 16, 0.2), (0.26, -0.04, 24, 0.3)), body(6, lean=0, hips=0.5, nod=-10), sym("clavicle", 0, -12, 0),
                  anchor((-0.40, -0.14, 1.95), (1.0, -0.05, 0.02), (0.05, -1.0, 0.2), left=0.74, r_hand=(0.1, -0.05, 1.0), l_hand=(0.1, -0.05, 1.0), r_pole=(0.8, 0.5, -0.4), l_pole=(0.8, 0.5, -0.4)))
    over = merge(plant((0.24, 0.14, 8), (0.28, -0.14, 36)), body(-16, lean=6, hips=0.5, nod=-4),
                 anchor((-0.50, -0.10, 1.80), (0.86, -0.42, 0.0), (0.42, 0.86, 0.1), left=0.86, r_hand=(0.1, -0.05, 1.0), l_hand=(0.1, 0.05, 1.0), r_pole=(0.8, 0.5, -0.5), l_pole=(0.8, 0.5, -0.5)))
    keys = [(0, STAND, STAND_DOWN), (4, over, hips(0.10, -0.03, -0.03)), (10, load, hips(0.25, -0.13, -0.07), "strike"), (16, ram, hips(0.24, 0.32), "snap"),
            (19, lean, hips(0.26, 0.35), "settle"), (25, lean, hips(0.25, 0.34)), (35, draw, hips(0.22, 0.12)), (44, press, hips(0.02)),
            (50, merge(STAND, yoke(22, up=-0.01)), hips(0.13)), (57, STAND, STAND_DOWN)]
    return clip(arm, "attack_4", 57, keys, markers={"fire": 16}, jolts=[(16, 1.0), (50, 0.4)])


# --- Bare hands ------------------------------------------------------------------------------

FISTS = merge(sym("fingers", 85, 0, 0), sym("thumb", 45, 0, 0))


def hands(r, l, r_aim, l_aim, r_pole=(1.0, -0.3, -0.9), l_pole=(1.0, -0.3, -0.9)):
    """Both hands at (out, fwd, up), pointing along (out, fwd, up)."""
    return {f"ik_hand_{s}": ik(at(*p, s), aim=clips.aim(*a, side=s)["aim"], pole=o)
            for s, p, a, o in (("r", r, r_aim, r_pole), ("l", l, l_aim, l_pole))}


HIPS_ON = hands((0.29, -0.02, 1.06), (0.29, -0.02, 1.06), (-0.5, 0.55, -0.5), (-0.5, 0.55, -0.5), (1.0, -0.75, 0.0), (1.0, -0.75, 0.0))
EASY = merge(plant((0.17, 0.05, 14), (0.19, -0.05, 22)), body(-4, lean=0, hips=0.5, nod=-3), HIPS_ON, FISTS)
FORE = hands((0.17, 0.33, 1.30), (0.15, 0.43, 1.27), (-0.25, 0.5, 0.8), (-0.2, 0.55, 0.75), (0.7, -0.1, -1.0), (0.7, -0.1, -1.0))
GUARD = merge(plant((0.20, 0.18, 4, 0.25), (0.22, -0.17, 36, 0.35)), body(-20, lean=9, hips=0.6), FORE, FISTS)
GUARD_DOWN = hips(0.085)


def idle_bare(arm):
    # Rid of it: she stands tall, fists on her hips, and has all day.
    in_ = merge(EASY, body(-4, lean=-3, side=1, hips=0.5, nod=-5), sym("clavicle", 0, -6, 0))
    over = merge(EASY, body(-1, lean=0, side=-2, hips=0.5, nod=-3, look=5))
    return clip(arm, "idle_bare", 92, [(0, EASY, hips(0.012, 0, 0.030)), (23, in_, hips(0.004, 0, 0.022)), (46, over, hips(0.012, 0, -0.022)), (69, merge(over, sym("clavicle", 0, -6, 0)), hips(0.004, 0, -0.014))], loop=True)


def idle_ready_bare(arm):
    # On her toes, rocking from foot to foot.
    a = merge(GUARD, plant((0.20, 0.18, 4, 0.15), (0.22, -0.17, 36, 0.6)), body(-22, lean=10, side=2, hips=0.6))
    b = merge(GUARD, plant((0.20, 0.18, 4, 0.5), (0.22, -0.17, 36, 0.3)), body(-17, lean=8, side=-2, hips=0.6))
    return clip(arm, "idle_ready_bare", 26, [(0, a, hips(0.10, 0.02, 0.035)), (7, GUARD, hips(0.055)), (13, b, hips(0.10, -0.02, -0.03)), (20, GUARD, hips(0.055))], loop=True)


def _pump(swing, up=0.0):
    """Elbows bent and out, forearms swinging across a broad chest."""
    def upper(p):
        out = {}
        for s, off in (("l", 0.0), ("r", 0.5)):
            c = math.cos(2 * math.pi * (p - off))
            out.update({f"upperarm_{s}": clips.aim(0.42, -0.12 - 0.62 * swing * c, -0.80, s),
                                                    f"forearm_{s}": clips.aim(-0.32 - 0.12 * (1 - c) * 0.5, 0.78, 0.22 + up - 0.42 * swing * c, s)})
        return merge(out, FISTS, {"head": (-8, 0, 0), "neck": (-3, 0, 0)})
    return upper


def walk_bare(arm):
    return _go(arm, "walk_bare", 28, 0.76, 140.0, _pump(0.45, -0.45), contact=0.58, lift=0.09, bob=0.02, lean=3, twist=8, width=0.14, crouch=0.01, roll=5.0)


def run_bare(arm):
    # Forty kilos lighter: long, springy steps.
    return _go(arm, "run_bare", 20, 0.86, 340.0, _pump(1.0), contact=0.38, lift=0.24, bob=0.045, lean=12, twist=10, width=0.13, crouch=0.02, roll=5.0)


def run_fast_bare(arm):
    return _go(arm, "run_fast_bare", 16, 0.84, 450.0, _pump(1.2), contact=0.35, lift=0.28, bob=0.05, lean=17, twist=12, width=0.13, crouch=0.03, roll=5.0)


def attack_1_bare(arm):
    # The right forearm, clubbed down and across.
    wind = merge(plant((0.21, 0.22, 0, 0.1), (0.24, -0.18, 50, 0.3)), body(-50, lean=4, side=-4, hips=0.55, look=2), FISTS,
                 hands((0.42, -0.08, 1.66), (0.12, 0.40, 1.32), (0.1, -0.1, 1.0), (-0.3, 0.4, 0.85), (1.0, -0.2, 0.1)))
    hit = merge(plant((0.22, 0.26, 20), (0.23, -0.10, 16, 0.8)), body(30, lean=20, side=4, hips=0.6, look=4), FISTS,
                hands((0.02, 0.56, 1.24), (0.24, 0.16, 1.24), (-0.65, 0.6, -0.1), (-0.3, 0.6, 0.7), (1.0, 0.1, 0.25)))
    past = merge(hit, body(48, lean=26, side=7, hips=0.6, look=14), hands((-0.22, 0.40, 1.02), (0.28, 0.08, 1.24), (-0.8, 0.2, -0.5), (-0.3, 0.6, 0.7), (1.0, 0.2, 0.0)))
    keys = [(0, GUARD, GUARD_DOWN), (5, wind, hips(0.08, -0.05, -0.04), "strike"), (10, hit, hips(0.14, 0.12, 0.03), "snap"), (13, past, hips(0.18, 0.13, 0.05), "settle"),
            (17, past, hips(0.17, 0.12, 0.05)), (28, GUARD, GUARD_DOWN)]
    return clip(arm, "attack_1_bare", 28, keys, markers={"fire": 10}, jolts=[(10, 0.5)])


def attack_2_bare(arm):
    # Back again with the left, from the hip up.
    wind = merge(plant((0.24, 0.06, 44, 0.2), (0.21, 0.10, 4, 0.2)), body(46, lean=20, side=6, hips=0.55, look=0), FISTS,
                 hands((0.14, 0.40, 1.30), (0.46, -0.10, 1.00), (-0.3, 0.5, 0.8), (0.3, 0.2, -0.9), l_pole=(1.0, -0.7, 0.0)))
    hit = merge(plant((0.22, 0.02, 20, 0.8), (0.23, 0.26, 18)), body(-30, lean=6, side=-3, hips=0.6, look=-2), FISTS,
                hands((0.26, 0.14, 1.24), (0.02, 0.58, 1.44), (-0.3, 0.6, 0.7), (-0.5, 0.6, 0.55), l_pole=(1.0, 0.1, -0.2)))
    past = merge(hit, body(-50, lean=0, side=-6, hips=0.6, look=-12), hands((0.30, 0.06, 1.24), (-0.16, 0.42, 1.74), (-0.3, 0.6, 0.7), (-0.5, 0.1, 0.85), l_pole=(1.0, 0.3, 0.1)))
    keys = [(0, GUARD, GUARD_DOWN), (5, wind, hips(0.17, -0.03, 0.05), "strike"), (10, hit, hips(0.04, 0.12, -0.02), "snap"), (13, past, hips(0.01, 0.12, -0.04), "settle"),
            (17, past, hips(0.015, 0.11, -0.04)), (28, GUARD, GUARD_DOWN)]
    return clip(arm, "attack_2_bare", 28, keys, markers={"fire": 10}, jolts=[(10, 0.4)])


def attack_3_bare(arm):
    # The open hand, swung from right behind her: she enjoys this one.
    flat = merge(FISTS, {"fingers_r": (4, 0, 0), "thumb_r": (-8, 0, 0)})
    wind = merge(plant((0.20, 0.24, -4, 0.1), (0.25, -0.20, 60, 0.3)), body(-74, lean=6, side=-6, hips=0.55, look=4), flat,
                 hands((0.70, -0.40, 1.36), (0.10, 0.42, 1.30), (0.6, -0.7, 0.1), (-0.3, 0.45, 0.8), (0.6, -0.5, -0.8)))
    hit = merge(plant((0.22, 0.26, 26), (0.24, -0.08, 14, 0.9)), body(36, lean=14, side=3, hips=0.62, look=6), flat,
                hands((0.04, 0.68, 1.50), (0.34, -0.02, 1.16), (-0.35, 0.9, 0.05), (0.0, 0.7, 0.5), (1.0, 0.0, -0.5)))
    past = merge(hit, body(72, lean=16, side=6, hips=0.62, look=26), hands((-0.36, 0.46, 1.46), (0.36, -0.10, 1.12), (-0.9, 0.2, 0.1), (0.0, 0.7, 0.4), (0.8, 0.5, -0.5)))
    keys = [(0, GUARD, GUARD_DOWN), (6, wind, hips(0.13, -0.06, -0.06), "strike"), (10, hit, hips(0.10, 0.13, 0.03), "snap"), (13, past, hips(0.11, 0.14, 0.05), "settle"),
            (18, past, hips(0.10, 0.13, 0.05)), (30, GUARD, GUARD_DOWN)]
    return clip(arm, "attack_3_bare", 30, keys, markers={"fire": 10}, jolts=[(10, 0.3)])


def attack_4_bare(arm):
    # Both forearms at once: she walks into somebody as into a stuck door.
    wind = merge(plant((0.21, 0.10, 8, 0.2), (0.24, -0.24, 40, 0.2)), body(-14, lean=2, hips=0.6), FISTS,
                 hands((0.22, 0.20, 1.26), (0.22, 0.22, 1.26), (-0.5, 0.15, 0.8), (-0.5, 0.15, 0.8), (1.0, -0.7, -0.4), (1.0, -0.7, -0.4)))
    hit = merge(plant((0.21, 0.44, 4), (0.23, -0.16, 24, 0.9)), body(2, lean=27, hips=0.6, curl=4, nod=-6), FISTS,
                hands((0.13, 0.60, 1.36), (0.13, 0.62, 1.36), (-0.6, 0.35, 0.7), (-0.6, 0.35, 0.7), (1.0, 0.1, -0.2), (1.0, 0.1, -0.2)))
    past = merge(hit, body(3, lean=31, hips=0.6, curl=6, nod=-6))
    keys = [(0, GUARD, GUARD_DOWN), (5, wind, hips(0.17, -0.10, -0.02), "strike"), (10, hit, hips(0.15, 0.26), "snap"), (13, past, hips(0.17, 0.29), "settle"),
            (18, past, hips(0.16, 0.28)), (30, GUARD, GUARD_DOWN)]
    return clip(arm, "attack_4_bare", 30, keys, markers={"fire": 10}, jolts=[(10, 0.7)])


OWN = [idle, idle_ready, idle_fidget_1, walk, run, run_fast, attack_1, attack_2, attack_3, attack_4, idle_bare, idle_ready_bare,
       walk_bare, run_bare, run_fast_bare, attack_1_bare, attack_2_bare, attack_3_bare, attack_4_bare]


def main():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    only = argv[argv.index("--only") + 1].split(",") if "--only" in argv else None
    bpy.ops.wm.read_homefile(use_empty=True)
    bpy.context.scene.render.fps = 30
    creator.use_build("feminine", "humanoid_heavy")
    armature = rig.build_armature(name="docker")
    armature.data.bones["prop_r"].use_deform = True     # keyed like any other: it is the anchor
    kinetics.enabled = True
    made = [f(armature).name for f in OWN if only is None or f.__name__ in only]
    man = mesh.build_mannequin(armature, name="docker")
    print(f"docker: {mesh.triangle_count(man)} triangles, clips {made}")
    if "--out" in argv:
        out = os.path.abspath(argv[argv.index("--out") + 1])
        bpy.ops.wm.save_as_mainfile(filepath=out, compress=True)


if __name__ == "__main__":
    main()
