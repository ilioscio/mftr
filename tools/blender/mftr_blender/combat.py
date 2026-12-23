# SPDX-License-Identifier: AGPL-3.0-or-later
"""The words fighting clips are written in (24): stances, a wound or opened torso, the weight.

A blow is posed from the ground up. `plant` says where the feet are and which heel is up,
`body` how far the trunk is turned, leaned and curled (shared out over the hips and the spine,
with the eyes kept on the mark), `hips` where the weight is. `kinetics` does what happens
between the poses.
"""

import math

from . import champion, clips
from .clips import at, ik, merge

HEEL = 0.085    # how far a fully raised heel lifts the ankle (m)


def _foot(spec, side):
    """(out, fwd[, toes out in degrees[, heel up 0-1[, off the ground, m]]])"""
    out, fwd, toe, heel, up = tuple(spec) + (8.0, 0.0, 0.0)[len(spec) - 2:]
    a = math.radians(toe)
    c = 1.0 - 0.45 * heel
    aim = (math.sin(a) * c * (1 if side == "l" else -1), -math.cos(a) * c, -0.42 - 0.75 * heel)
    return ik(at(out, fwd, champion.ankle() + HEEL * heel + up, side), aim=aim)


def plant(l, r):
    """Both feet: `(out, fwd, toes out, heel up, off the ground)`, the last three optional."""
    return {"ik_foot_l": _foot(l, "l"), "ik_foot_r": _foot(r, "r")}


def body(turn=0.0, lean=8.0, side=0.0, hips=0.45, curl=0.0, look=0.0, nod=0.0, tilt=0.0):
    """The trunk: turned `turn` degrees in all (+ = to his left), `hips` of it at the pelvis;
    leaned `lean` forward and `side` to his left; `curl` rounds the back on top of that. The
    head keeps looking `look` degrees off straight ahead, level but for `nod` (down) and `tilt`."""
    p = turn * hips
    s = turn - p
    face = max(-78.0, min(78.0, look - turn))
    level = -0.72 * (lean + curl)
    return {
        "pelvis": (lean * 0.22, side * 0.25, p),
        "spine_01": (lean * 0.34 + curl * 0.3, side * 0.3, s * 0.38),
        "spine_02": (lean * 0.27 + curl * 0.4, side * 0.25, s * 0.36),
        "chest": (lean * 0.17 + curl * 0.3, side * 0.2, s * 0.26),
        "neck": (level * 0.35 + nod * 0.3, -side * 0.3 + tilt * 0.35, face * 0.36),
        "head": (level * 0.65 + nod * 0.7, -side * 0.4 + tilt * 0.65, face * 0.64),
    }


def hips(drop=0.1, fwd=0.0, side=0.0):
    """Where the weight is: the hips `drop` meters down, `fwd` ahead, `side` to his left."""
    return {"pelvis": (side, -fwd, -drop)}


def arm(side, out, fwd, up, f_out, f_fwd, f_up, hand=None):
    """The upper arm and the forearm aimed in character space (and the hand, if given)."""
    p = {f"upperarm_{side}": clips.aim(out, fwd, up, side), f"forearm_{side}": clips.aim(f_out, f_fwd, f_up, side)}
    if hand is not None:
        p[f"hand_{side}"] = clips.aim(*hand, side=side)
    return p


def fist(side, to, aim=None, pole=None):
    """The hand at a point, `to` = (out, fwd, up) from the midline on its own side, pointing
    along `aim` (same terms), the elbow toward `pole`."""
    a = None if aim is None else clips.aim(*aim, side=side)["aim"]
    return {f"ik_hand_{side}": ik(at(*to, side), aim=a, pole=pole)}


def via(side, out, fwd, up):
    """On the key a blow leaves from: the weapon passes through this direction on its way (a
    rotation has two ways round; an overhead blow goes over, not through his legs)."""
    return {f"via_{side}": clips.aim(out, fwd, up, side)["aim"]}


__all__ = ["arm", "at", "body", "fist", "hips", "ik", "merge", "plant", "via"]
