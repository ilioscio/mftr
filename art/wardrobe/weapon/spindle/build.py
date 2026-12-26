# SPDX-License-Identifier: AGPL-3.0-or-later
"""A drop spindle (Troth's), thrown like a rope dart: a dark walnut shaft with an iron point, a round
bone whorl, a cop of jet black thread wound on it, and three loose turns of the thread hanging from
the fist.

Modelled in its grip frame with `mftr_blender.armory` (22 §4.7, BW7): held as a dagger is.

    blender -b --python art/wardrobe/weapon/spindle/build.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

from mftr_blender import armory  # noqa: E402

WALNUT = (0.115, 0.062, 0.036)
JET = (0.012, 0.011, 0.014)
JET_WORN = (0.045, 0.042, 0.050)
CHALK = (0.86, 0.83, 0.75)
BONE = (0.62, 0.56, 0.44)
IRON = (0.20, 0.20, 0.22)

k = armory.Kit()
# The shaft through the fist, its butt a small knob.
k.lathe([(-0.17, 0.0), (-0.155, 0.017), (-0.135, 0.013), (0.02, 0.014), (0.30, 0.013)], WALNUT, sides=6)
# The whorl, over the fist: a flat bone wheel, chalked at the rim.
k.lathe([(0.030, 0.030), (0.040, 0.074), (0.052, 0.074), (0.064, 0.030)], BONE, sides=12)
k.lathe([(0.041, 0.079), (0.051, 0.079)], CHALK, sides=12)
# The cop of thread: wound thick over the whorl, thinning up the shaft.
cop = [(0.064, 0.046), (0.100, 0.054), (0.140, 0.047), (0.185, 0.034), (0.225, 0.018)]
for i, ((z0, r0), (z1, r1)) in enumerate(zip(cop, cop[1:])):
    k.lathe([(z0, r0), (z1, r1)], JET if i % 2 == 0 else JET_WORN, sides=8, twist=0.35 * i, cap=i in (0, 3))
k.ring((0, 0, 0.12), 0.053, 0.007, CHALK, "cloth", axis=(0.22, 0.1, 1.0), sides=10, tube_sides=3)
# The dart's iron point.
k.lathe([(0.295, 0.0165), (0.315, 0.020), (0.355, 0.012), (0.43, 0.0)], IRON, "metal", sides=6)
# Three loose turns of thread from the fist.
for i, (r, x, tilt) in enumerate(((0.085, 0.012, 0.25), (0.105, -0.010, -0.15), (0.070, 0.0, 0.05))):
    k.ring((x, 0.055 + 0.012 * i, -0.055 - r * 0.75), r, 0.006, CHALK if i == 1 else JET, "cloth", axis=(1.0, tilt, 0.2),
           sides=12, tube_sides=4)
k.save(os.path.join(HERE, "item.blend"))
