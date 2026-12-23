# SPDX-License-Identifier: AGPL-3.0-or-later
"""Block-out of the shared `biped` library clips (10 §5, §7.3).

This is a *starting point*, generated once: key poses and timing that already obey the markers
and the timing contract (10 §4). After generation the `.blend` is the source of truth, and
humans polish there. Re-running `blockout` overwrites the clips it creates.

Arms are aimed with (out, fwd, up) directions in character space (`clips.aim`). Everything else
uses (rx, ry, rz) degrees about the armature axes (`clips.key_pose`): thigh rx - = leg forward,
calf rx + = knee bends, foot rx - = toes up, spine/neck/head rx + = bend forward, rz + = turn
left, ry + = lean to the character's left.
"""

import math

from . import clips, kinetics, rig
from .clips import aim_sym, merge, sym

# Arms down from the A-pose, slightly bent: the neutral that most poses build on.
RELAXED = merge(aim_sym("upperarm", 0.28, 0.02, -1), aim_sym("forearm", 0.22, 0.18, -1))


def arms(upper_l, fore_l, upper_r=None, fore_r=None):
    """Aim both arms; (out, fwd, up) per bone, the right side defaults to the left's mirror."""
    return merge(aim_sym("upperarm", *upper_l, right=upper_r), aim_sym("forearm", *fore_l, right=fore_r))


def mirror(pose):
    """Left <-> right mirror of a pose, for the second half of cycles."""
    out = {}
    for name, value in pose.items():
        if name.endswith("_l"):
            name = name[:-2] + "_r"
        elif name.endswith("_r"):
            name = name[:-2] + "_l"
        if isinstance(value, dict):
            x, y, z = value["aim"]
            out[name] = {"aim": (-x, y, z)}
        else:
            rx, ry, rz = value
            out[name] = (rx, -ry, -rz)
    return out


def _mirror_locs(locs):
    return {k: (-x, y, z) for k, (x, y, z) in (locs or {}).items()}


def _clip(arm, name, frames, keys, loop=False, layer="full", bones=None, markers=None, stride_speed=None, jolts=()):
    """keys: [(frame, pose, locs)] or [(frame, pose, locs, ease)], `ease` saying how the key
    leaves for the next (`clips.EASES`, 14 §3.4; default "ease"). Loops get their first key
    repeated on the last frame."""
    act = clips.new_action(arm, name, frames, loop=loop, layer=layer, stride_speed=stride_speed)
    bones = bones or clips.full_body(arm)
    keys = [tuple(k) + ("ease",) * (4 - len(k)) for k in keys]
    if loop and keys[-1][0] != frames:
        keys = keys + [(frames, keys[0][1], keys[0][2], keys[0][3])]
    if kinetics.enabled:
        # Body mechanics between the keys, baked on every frame (24); `jolts` are the blows
        # that ring through the body: [(frame, strength)].
        kinetics.bake(arm, act, frames, keys, loop, jolts=jolts, bones=bones)
        return _finish(arm, act, frames, loop, markers)
    # A bone with a location on any key gets one on every key (zero by default), so an offset
    # authored on one key doesn't hold across the whole clip.
    moved = {b for _, _, locs, _ in keys for b in (locs or {})}
    prev = {}
    for frame, pose, locs, _ in keys:
        clips.key_pose(arm, frame, pose, bones=bones, locs={b: (locs or {}).get(b, (0, 0, 0)) for b in moved}, prev=prev)
    for frame, _, _, ease in keys:
        if ease != "ease":
            clips.set_ease(arm, act, frame, ease)
    return _finish(arm, act, frames, loop, markers)


def _finish(arm, act, frames, loop, markers):
    for m, f in (markers or {}).items():
        clips.set_marker(act, m, f)
    if not loop:
        clips.set_marker(act, "end", frames)
    clips.stash(arm, act)
    clips.reset_pose(arm)
    return act


def _shaped(u, ease):
    """How far between two keys at `u` (0–1), by how the first leaves (`clips.EASES`)."""
    if ease == "hold":
        return 0.0
    if ease == "snap":
        return u
    if ease == "whip":
        return u * u * u
    if ease == "settle":
        return 1.0 - (1.0 - u) ** 3
    return u * u * (3.0 - 2.0 * u)


def _mix(a, b, k):
    """Two poses (bone -> (rx, ry, rz) degrees) or loc maps blended; a bone missing on one side
    is at rest there."""
    out = {}
    for n in set(a) | set(b):
        va, vb = a.get(n, (0.0, 0.0, 0.0)), b.get(n, (0.0, 0.0, 0.0))
        out[n] = tuple(x + (y - x) * k for x, y in zip(va, vb))
    return out


def dense(keys, frames, overlay=None, step=2):
    """Key poses sampled every `step` frames with their easing (`_shaped`), each sample plus
    `overlay(frame)` -> (pose, locs) added on top: motion that never stops between the keys
    (a serpent's body wave, a spectre's trailing wisps, a machine's hum), which plain keys can't
    carry without losing their easing. Keys are (frame, pose, locs[, ease]) with euler poses;
    returns keys for `_clip` (linear between samples)."""
    keys = [tuple(k) + ("ease",) * (4 - len(k)) for k in keys]
    out = []
    frames_at = sorted(set(list(range(0, frames + 1, step)) + [k[0] for k in keys]))
    for f in frames_at:
        i = max(j for j, k in enumerate(keys) if k[0] <= f)
        f0, p0, l0, e0 = keys[i]
        if i + 1 < len(keys):
            f1, p1, l1, _ = keys[i + 1]
            k = _shaped((f - f0) / max(1, f1 - f0), e0)
        else:
            p1, l1, k = p0, l0, 0.0
        pose = _mix(p0, p1, k)
        locs = _mix(l0 or {}, l1 or {}, k)
        if overlay is not None:
            op, ol = overlay(f)
            pose = {n: tuple(x + y for x, y in zip(pose.get(n, (0.0, 0.0, 0.0)), op.get(n, (0.0, 0.0, 0.0))))
                    for n in set(pose) | set(op)}
            locs = {n: tuple(x + y for x, y in zip(locs.get(n, (0.0, 0.0, 0.0)), (ol or {}).get(n, (0.0, 0.0, 0.0))))
                    for n in set(locs) | set(ol or {})}
        # Linear between samples: the keys' easing (holds included) is already in them.
        out.append((f, pose, locs or None, "snap"))
    return out


def gait(frames, stride, contact=0.45, lift=0.22, bob=0.04, lean=8.0, twist=8.0, width=None, step=2,
         upper=None, crouch=0.0, toe_off=20.0, sway=None, roll=4.0):
    """Keys for an in-place locomotion loop with planted feet (14 §3.6): each foot is an IK
    target that slides back `stride` meters while in contact (the first `contact` fraction of
    its cycle, the left foot's starting at 0 and the right's at 0.5), then swings forward,
    `lift` meters high at its peak.
    The body bobs `bob` meters (lowest just after each foot takes the weight), leans `lean`
    degrees, and the hips turn `twist` degrees with the stepping leg while the shoulders turn
    against them. The foot lands heel first, rolls flat and leaves from the toes (`toe_off`);
    the weight moves `sway` meters over the standing leg (by default from the feet's width) and
    the free hip drops `roll` degrees (24).
    `crouch` lowers the hips (heavy, sneaky gaits).
    `upper(p)` returns the pose of everything else (arms, head) at phase p in [0, 1).
    Ground speed = stride / (contact * frames / 30)."""
    bones = {b[0]: b for b in rig.bone_table()}
    ankle = {s: bones[f"foot_{s}"][2] for s in ("l", "r")}
    out = abs(ankle["l"][0]) if width is None else width
    sway = 0.22 * out if sway is None else sway
    keys = []
    for f in range(0, frames, step):
        p = f / frames
        pose = {}
        for side, off in (("l", 0.0), ("r", 0.5)):
            q = (p - off) % 1.0
            x = ankle[side][0] if width is None else (width if side == "l" else -width)
            z = ankle[side][2]
            if q < contact:
                k = q / contact
                fwd = stride * (0.5 - k)
                # Heel first, flat by a fifth of the stance, the heel peeling up at its end.
                heel = max(0.0, (k - 0.62) / 0.38) ** 1.5
                pitch = math.radians(toe_off * 1.1 * heel - 13.0 * max(0.0, 1.0 - k / 0.2))
                lift_z = 0.075 * heel + 0.012 * max(0.0, 1.0 - k / 0.2)
            else:
                s = (q - contact) / (1.0 - contact)
                # Pulled through: slow off the ground, quick past the standing leg, reaching.
                fwd = stride * (-0.5 + s * s * (3.0 - 2.0 * s) * 0.55 + s * 0.45)
                lift_z = lift * math.sin(math.pi * s ** 0.85) ** 0.9 + 0.075 * (1.0 - s) ** 3 + 0.012 * s ** 6
                # Toes trail at push-off, then come up for the heel to land.
                pitch = math.radians(toe_off * (1.1 * (1.0 - s) ** 3 + 1.3 * math.sin(math.pi * min(1.0, s * 1.6)) * (1.0 - s)) - 13.0 * s ** 2)
            aim = (0.0, -math.cos(pitch), -0.42 - math.sin(pitch))
            pose[f"ik_foot_{side}"] = clips.ik(clips.at(abs(x), fwd, z + lift_z, side), aim=aim)
        mid_l = contact / 2.0
        # Lowest as the weight arrives, highest as it's thrown off.
        down = 0.5 + 0.5 * math.cos(4.0 * math.pi * (p - mid_l * 0.72))
        over = math.cos(2.0 * math.pi * (p - mid_l))
        turn = twist * math.sin(2.0 * math.pi * (p - mid_l))
        # The hips drop toward the leg in the air, the spine keeps the shoulders level.
        pose["pelvis"] = (lean * 0.25, -roll * over, turn)
        pose["spine_01"] = (lean * 0.75, roll * 0.7 * over, -turn * 0.85)
        pose["spine_02"] = (lean * 0.2 + 2.0 * (down - 0.5), roll * 0.6 * over, -turn * 0.75)
        pose["chest"] = (lean * 0.1, 0.0, -turn * 0.4)
        if upper:
            pose = merge(pose, upper(p))
        keys.append((f, pose, {"pelvis": (sway * over, 0.0, -crouch - bob * down)}))
    return keys


def walk_half():
    """Left contact, loading, passing, high point; the second half mirrors the first."""
    return [
        (0, merge(arms((0.25, -0.35, -1), (0.2, -0.15, -1), (0.25, 0.4, -1), (0.2, 0.8, -1)), {
            "thigh_l": (-24, 0, 0), "calf_l": (4, 0, 0), "foot_l": (-8, 0, 0),
            "thigh_r": (16, 0, 0), "calf_r": (18, 0, 0), "foot_r": (10, 0, 0),
            "pelvis": (0, 0, -5), "spine_01": (3, 0, 2), "spine_02": (2, 0, 4), "head": (-3, 0, 0)}), {"pelvis": (0, 0, -0.02)}),
        (4, merge(arms((0.25, -0.28, -1), (0.2, -0.05, -1), (0.25, 0.3, -1), (0.2, 0.65, -1)), {
            "thigh_l": (-18, 0, 0), "calf_l": (14, 0, 0), "foot_l": (2, 0, 0),
            "thigh_r": (12, 0, 0), "calf_r": (30, 0, 0), "foot_r": (16, 0, 0),
            "pelvis": (0, 0, -4), "spine_01": (3, 0, 2), "spine_02": (2, 0, 3), "head": (-3, 0, 0)}), {"pelvis": (0, 0, -0.03)}),
        (8, merge(RELAXED, {
            "thigh_l": (0, 0, 0), "calf_l": (4, 0, 0), "foot_l": (-4, 0, 0),
            "thigh_r": (-12, 0, 0), "calf_r": (40, 0, 0), "foot_r": (-6, 0, 0),
            "pelvis": (0, 2, 0), "spine_01": (3, 0, 0), "spine_02": (2, 0, 0), "head": (-3, 0, 0)}), {"pelvis": (0, 0, 0.01)}),
        (12, merge(arms((0.25, 0.25, -1), (0.2, 0.55, -1), (0.25, -0.25, -1), (0.2, -0.05, -1)), {
            "thigh_l": (10, 0, 0), "calf_l": (6, 0, 0), "foot_l": (-2, 0, 0),
            "thigh_r": (-22, 0, 0), "calf_r": (22, 0, 0), "foot_r": (-10, 0, 0),
            "pelvis": (0, 0, 3), "spine_01": (3, 0, -1), "spine_02": (2, 0, -3), "head": (-3, 0, 0)}), {"pelvis": (0, 0, 0.0)}),
    ]


def cycle(half, frames):
    """A full locomotion cycle: the half-cycle keys, then their mirror."""
    return half + [(f + frames // 2, mirror(p), _mirror_locs(l)) for f, p, l in half]


def walk(arm):
    return _clip(arm, "walk", 32, cycle(walk_half(), 32), loop=True, markers={"foot_l": 0, "foot_r": 16}, stride_speed=140.0)


def cast_utility(arm):
    # Upper body only (it plays over locomotion): a quick palm thrust, fire on the push.
    keys = [
        (0, RELAXED, None),
        (4, merge(arms((0.3, 0.15, -1), (0.22, 0.3, -1), (0.6, -0.35, 0.1), (-0.45, 0.55, 0.6)), {
            "spine_02": (-4, 0, -14), "chest": (-2, 0, -10), "neck": (0, 0, 8), "head": (0, 0, 10)}), None),
        (7, merge(arms((0.3, -0.4, -1), (0.2, -0.2, -1), (0.12, 1, 0.12), (0.04, 1, 0.14)), {
            "hand_r": (-25, 0, 0), "spine_01": (5, 0, 4), "spine_02": (4, 0, 12), "chest": (3, 0, 8),
            "neck": (0, 0, -8), "head": (-4, 0, -8)}), None),
        (10, merge(arms((0.3, -0.35, -1), (0.2, -0.15, -1), (0.1, 1, 0.08), (0.03, 1, 0.1)), {
            "hand_r": (-20, 0, 0), "spine_01": (5, 0, 5), "spine_02": (4, 0, 13), "chest": (3, 0, 9),
            "neck": (0, 0, -8), "head": (-4, 0, -9)}), None),
        (18, RELAXED, None),
    ]
    return _clip(arm, "cast_utility", 18, keys, layer="upper", bones=rig.UPPER_BODY, markers={"fire": 7})


def attack_melee_alt(arm):
    # Ranged champions forced into melee (Close Quarters): an overhead bash with the right hand.
    stance = {"thigh_l": (-22, 0, 0), "calf_l": (24, 0, 0), "foot_l": (-2, 0, 0),
              "thigh_r": (8, 0, 0), "calf_r": (20, 0, 0), "foot_r": (-28, 0, 0)}
    ready = merge(arms((0.3, 0.1, -1), (0.22, 0.4, -1), (0.3, 0.3, -1), (0.08, 1, -0.4)), stance, {"spine_01": (4, 0, 0)})
    keys = [
        (0, ready, {"pelvis": (0, 0, -0.04)}),
        (6, merge(arms((0.3, 0.8, -0.3), (0.0, 1, 0.0), (0.3, -0.3, 1), (0.1, -0.8, -0.5)), stance, {
            "spine_01": (-8, 0, -8), "spine_02": (-6, 0, -10), "chest": (-4, 0, -6), "head": (10, 0, 12)}), {"pelvis": (0, 0.02, -0.05)}),
        (9, merge(arms((0.3, -0.5, -1), (0.2, -0.3, -1), (0.08, 1, -0.2), (0.0, 1, -0.6)), stance, {
            "spine_01": (14, 0, 6), "spine_02": (10, 0, 10), "chest": (6, 0, 6), "head": (-14, 0, -10)}), {"pelvis": (0, -0.04, -0.08)}),
        (13, merge(arms((0.3, -0.4, -1), (0.2, -0.2, -1), (0.1, 0.6, -1), (0.0, 0.8, -1)), stance, {
            "spine_01": (16, 0, 7), "spine_02": (11, 0, 11), "chest": (6, 0, 6), "head": (-16, 0, -11)}), {"pelvis": (0, -0.04, -0.09)}),
        (22, ready, {"pelvis": (0, 0, -0.04)}),
    ]
    return _clip(arm, "attack_melee_alt", 22, keys, markers={"fire": 9})


def cc_stunned(arm):
    limp = merge(arms((0.22, 0.1, -1), (0.15, 0.25, -1)), sym("thigh", -10, 0, 0), sym("calf", 18, 0, 0),
                 sym("foot", -8, 0, 0), {"spine_01": (10, 0, 0), "spine_02": (6, 0, 0)})
    sway = [((15, 12, 0), (0, -4, 0), (0.015, 0, -0.04)), ((6, 0, 10), (0, 0, -3), (0, 0, -0.035)),
            ((15, -12, 0), (0, 4, 0), (-0.015, 0, -0.04)), ((22, 0, -10), (0, 0, 3), (0, 0, -0.045))]
    keys = [(i * 10, merge(limp, {"head": h, "chest": c}), {"pelvis": p}) for i, (h, c, p) in enumerate(sway)]
    return _clip(arm, "cc_stunned", 40, keys, loop=True)


def cc_rooted(arm):
    # Additive, lower body: a struggle that layers over idle, attacks and casts.
    tug_l = {"thigh_l": (-16, 0, 0), "calf_l": (26, 0, 0), "foot_l": (-8, 0, 0), "pelvis": (0, -4, 0)}
    keys = [(0, {}, None), (6, tug_l, None), (12, {}, None), (18, mirror(tug_l), None)]
    return _clip(arm, "cc_rooted", 24, keys, loop=True, layer="additive", bones=rig.LOWER_BODY)


def cc_airborne(arm):
    # Launch, a flailing loop between loop_in and loop_out, then the landing. The sim supplies
    # the height; the clip stays in place.
    launch = merge(arms((0.7, 0.2, 0.7), (0.6, 0.2, 1)), sym("thigh", -20, 0, 0), sym("calf", 40, 0, 0),
                   {"spine_01": (-15, 0, 0), "head": (-20, 0, 0)})
    tuck_a = merge(arms((1, 0, 0.5), (0.6, 0.3, 1)),
                   {"thigh_l": (-45, 0, 0), "calf_l": (70, 0, 0), "thigh_r": (-30, 0, 0), "calf_r": (55, 0, 0),
                    "spine_01": (-10, 0, 0), "head": (-15, 0, 0)})
    tuck_b = merge(arms((0.8, -0.3, 0.8), (0.4, 0.5, 1), (1, 0.4, 0.1), (0.8, 0.6, -0.3)),
                   {"thigh_l": (-25, 0, 0), "calf_l": (45, 0, 0), "thigh_r": (-55, 0, 0), "calf_r": (75, 0, 0),
                    "spine_01": (-20, 4, 0), "head": (-25, 0, 0)})
    land_prep = merge(arms((0.9, 0.3, 0), (0.9, 0.4, 0.2)), sym("thigh", -30, 0, 0), sym("calf", 35, 0, 0), sym("foot", -5, 0, 0))
    land = merge(arms((0.4, 0.8, -0.6), (0.2, 1, -0.3)), sym("thigh", -40, 0, 0), sym("calf", 70, 0, 0),
                 sym("foot", -30, 0, 0), {"spine_01": (20, 0, 0), "spine_02": (8, 0, 0), "head": (-15, 0, 0)})
    keys = [(0, launch, None), (6, tuck_a, None), (16, tuck_b, None), (26, tuck_a, None), (30, land_prep, None),
            (34, land, {"pelvis": (0, 0, -0.18)})]
    return _clip(arm, "cc_airborne", 34, keys, markers={"loop_in": 6, "loop_out": 26})


def cc_knockback(arm):
    # Held while the sim slides the body: leaning back, reaching forward.
    base = merge(arms((0.35, 1, -0.2), (0.25, 1, 0.1)), sym("thigh", -20, 0, 0), sym("calf", 10, 0, 0),
                 sym("foot", -10, 0, 0), {"spine_01": (-15, 0, 0), "spine_02": (-10, 0, 0), "head": (15, 0, 0)})
    wobble = merge(base, arms((0.45, 1, 0.1), (0.3, 1, 0.35)), {"spine_01": (-18, 0, 0), "head": (18, 0, 0)})
    return _clip(arm, "cc_knockback", 20, [(0, base, {"pelvis": (0, 0.03, -0.03)}), (10, wobble, {"pelvis": (0, 0.04, -0.04)})], loop=True)


def cc_suppressed(arm):
    hunch = merge(arms((0.12, -0.05, -1), (-0.3, 0.6, -0.5)), sym("thigh", -15, 0, 0), sym("calf", 30, 0, 0),
                  sym("foot", -15, 0, 0), {"spine_01": (20, 0, 0), "chest": (10, 0, 0)})
    keys = []
    for i in range(10):
        s = 1 if i % 2 else -1
        keys.append((i * 3, merge(hunch, {"spine_02": (0, 0, 3 * s), "head": (10, 0, 4 * s)}), {"pelvis": (0, 0, -0.08)}))
    return _clip(arm, "cc_suppressed", 30, keys, loop=True)


def cc_sleep(arm):
    slump = merge(arms((0.12, 0.05, -1), (0.08, 0.2, -1)), sym("thigh", -6, 0, 0), sym("calf", 12, 0, 0),
                  sym("foot", -6, 0, 0), {"spine_01": (15, 0, 0), "chest": (8, 0, 0), "neck": (15, 0, 0), "head": (25, 8, 0)})
    breathe = merge(slump, {"spine_01": (12, 0, 0), "chest": (4, 0, 0)}, sym("clavicle", 0, -4, 0))
    return _clip(arm, "cc_sleep", 60, [(0, slump, {"pelvis": (0, 0, -0.02)}), (30, breathe, {"pelvis": (0, 0, -0.01)})], loop=True)


def cc_forced_move(arm):
    # Additive over `walk` (fear, charm, taunt): cower, arms up, glance back over the shoulders.
    cower = merge(arms((0.35, 0.7, 0.4), (-0.5, 0.2, 1)),
                  {"spine_01": (12, 0, 0), "spine_02": (10, 0, 0), "chest": (6, 0, 0), "head": (12, 0, 0)})
    keys = [(0, cower, None), (8, merge(cower, {"neck": (0, 0, 25)}), None), (16, cower, None),
            (24, merge(cower, {"neck": (0, 0, -25)}), None)]
    return _clip(arm, "cc_forced_move", 32, keys, loop=True, layer="additive", bones=rig.UPPER_BODY)


# Fallbacks (A3): what a champion without its own idle, run or death plays, so a pack missing
# them (or the template) still animates.
def idle(arm):
    stand = merge(arms((0.27, 0.04, -1), (0.2, 0.22, -1)), sym("thigh", -3, 0, 0), sym("calf", 6, 0, 0),
                  sym("foot", -3, 0, 0), {"spine_01": (2, 0, 0), "head": (-2, 0, 0)})
    inhale = merge(stand, arms((0.29, 0.03, -1), (0.22, 0.2, -1)), sym("clavicle", 0, -3, 0),
                   {"spine_01": (0, 0, 0), "chest": (-2, 0, 0), "head": (-3, 0, 2)})
    return _clip(arm, "idle", 60, [(0, stand, {"pelvis": (0, 0, -0.01)}), (30, inhale, {"pelvis": (0, 0, 0.0)})], loop=True)


def run_half():
    """Champion speed (330 u/s): two 1.1 m strides in 20 frames, leaning in, arms pumping."""
    return [
        (0, merge(arms((0.18, -0.55, -1), (0.1, 0.4, -0.3), (0.18, 0.7, -0.6), (0.0, 1, 0.5)), {
            "thigh_l": (-38, 0, 0), "calf_l": (14, 0, 0), "foot_l": (-10, 0, 0),
            "thigh_r": (24, 0, 0), "calf_r": (40, 0, 0), "foot_r": (22, 0, 0),
            "pelvis": (0, 0, -7), "spine_01": (10, 0, 4), "spine_02": (4, 0, 6), "head": (-10, 0, -4)}), {"pelvis": (0, 0, -0.03)}),
        (3, merge(arms((0.18, -0.4, -1), (0.1, 0.5, -0.2), (0.18, 0.55, -0.7), (0.0, 1, 0.35)), {
            "thigh_l": (-24, 0, 0), "calf_l": (34, 0, 0), "foot_l": (4, 0, 0),
            "thigh_r": (18, 0, 0), "calf_r": (70, 0, 0), "foot_r": (20, 0, 0),
            "pelvis": (0, 0, -5), "spine_01": (11, 0, 3), "spine_02": (4, 0, 4), "head": (-11, 0, -3)}), {"pelvis": (0, 0, -0.06)}),
        (6, merge(arms((0.18, 0.0, -1), (0.1, 0.7, -0.3)), {
            "thigh_l": (-2, 0, 0), "calf_l": (12, 0, 0), "foot_l": (-2, 0, 0),
            "thigh_r": (-30, 0, 0), "calf_r": (95, 0, 0), "foot_r": (10, 0, 0),
            "pelvis": (0, 0, 0), "spine_01": (10, 0, 0), "spine_02": (4, 0, 0), "head": (-10, 0, 0)}), {"pelvis": (0, 0, 0.02)}),
    ]


def run(arm):
    return _clip(arm, "run", 20, cycle(run_half(), 20), loop=True, markers={"foot_l": 0, "foot_r": 10}, stride_speed=330.0)


def death(arm):
    # Staggers, buckles and falls backward; the last frame holds (the body lies where it fell).
    keys = [
        (0, RELAXED, None),
        (5, merge(arms((0.7, -0.2, 0.2), (0.6, 0.3, 0.5)), {"spine_01": (-14, 0, 0), "spine_02": (-8, 0, 0), "head": (-22, 0, 0)}),
         {"pelvis": (0, 0.05, 0)}),
        (13, merge(arms((0.6, 0.3, -0.4), (0.4, 0.6, -0.4)), sym("thigh", -45, 0, 0), sym("calf", 85, 0, 0), sym("foot", -30, 0, 0),
                   {"spine_01": (12, 0, 0), "spine_02": (6, 0, 0), "head": (10, 0, 0)}), {"pelvis": (0, 0.08, -0.38)}),
        (21, merge(arms((0.8, -0.4, 0.2), (0.7, -0.2, 0.4)), sym("thigh", -55, 0, 0), sym("calf", 60, 0, 0),
                   {"pelvis": (-60, 0, 0), "spine_01": (-6, 0, 0), "head": (-10, 0, 0)}), {"pelvis": (0, 0.4, -0.72)}),
        (30, merge(arms((0.9, -0.5, 0.1), (0.9, -0.3, 0.0)), sym("thigh", -12, 0, 0), sym("calf", 14, 0, 0), sym("foot", 10, 0, 0),
                   {"pelvis": (-86, 0, 0), "spine_01": (-4, 0, 0), "head": (-8, 0, 12)}), {"pelvis": (0, 0.55, -0.86)}),
    ]
    return _clip(arm, "death", 30, keys)


ALL = [walk, cast_utility, attack_melee_alt, cc_stunned, cc_rooted, cc_airborne, cc_knockback, cc_suppressed,
       cc_sleep, cc_forced_move, idle, run, death]


def blockout(arm):
    """Create every shared clip on `arm` (the reference rig). Returns the action names."""
    return [f(arm).name for f in ALL]
