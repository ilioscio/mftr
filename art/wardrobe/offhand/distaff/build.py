# SPDX-License-Identifier: AGPL-3.0-or-later
"""A distaff (Troth's): a dark walnut shaft carried upright in the left hand, forking a head above
her into two tines that bend out and in again, and between them, bound with a pale cord, a fat
bundle of jet black thread wound at a slant, chalk-white at its two ends. From above it's a fork
with a dark ring in it.

Modelled in its grip frame with `mftr_blender.armory` (22 §4.7, BW7). Short under the hand: it is
carried, not leaned on, and its foot must stay off the ground when she kneels.

    blender -b --python art/wardrobe/offhand/distaff/build.py
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.normpath(os.path.join(HERE, "..", "..", "..", "..", "tools", "blender")))

from mftr_blender import armory  # noqa: E402

WALNUT = (0.115, 0.062, 0.036)
WALNUT_PALE = (0.19, 0.105, 0.060)
JET = (0.012, 0.011, 0.014)
JET_WORN = (0.045, 0.042, 0.050)
CHALK = (0.86, 0.83, 0.75)
LINEN = (0.52, 0.45, 0.34)

FORK, MID, TIP = 0.70, 0.98, 1.28     # where the shaft parts, the bundle's middle, the tines' ends
SPREAD = 0.155

k = armory.Kit()
# The shaft: turned, a little thicker at the fork, a bone foot, a linen wrap at the grip.
k.lathe([(-0.52, 0.0), (-0.50, 0.018), (-0.44, 0.022), (-0.42, 0.018)], CHALK, sides=6)
k.lathe([(-0.42, 0.017), (-0.10, 0.018), (0.10, 0.018), (0.50, 0.021), (FORK, 0.030)], WALNUT, sides=6)
k.lathe([(-0.09, 0.021), (0.09, 0.021)], LINEN, sides=6)
for z in (0.30, 0.52):
    k.lathe([(z - 0.018, 0.020), (z, 0.031), (z + 0.018, 0.022)], WALNUT_PALE, sides=6)
# The two tines: out, up past the bundle, in again, and flicked out to a point.
for s in (1, -1):
    k.branch([((s * 0.006, 0, FORK - 0.03), 0.026), ((s * 0.075, 0, FORK + 0.05), 0.024),
              ((s * SPREAD, 0, FORK + 0.17), 0.021), ((s * (SPREAD + 0.012), 0, MID + 0.04), 0.019),
              ((s * (SPREAD - 0.025), 0, MID + 0.17), 0.017), ((s * (SPREAD - 0.012), 0, TIP - 0.05), 0.013),
              ((s * (SPREAD + 0.035), 0, TIP + 0.03), 0.0)], WALNUT, sides=6)
    # Bone caps where the bundle's cords go round them.
    k.lathe([(-0.016, 0.027), (0.016, 0.027)], CHALK, sides=6, at=(s * (SPREAD + 0.008), 0, MID))
# The bundle: a fat bobbin between the tines, its thread in bands that alternate as they're wound.
band = [(-0.185, 0.030), (-0.165, 0.072), (-0.115, 0.110), (-0.055, 0.126), (0.005, 0.130), (0.065, 0.124),
        (0.125, 0.104), (0.170, 0.066), (0.190, 0.026)]
for i, ((z0, r0), (z1, r1)) in enumerate(zip(band, band[1:])):
    end = i in (0, len(band) - 2)
    k.lathe([(MID + z0, r0), (MID + z1, r1)], CHALK if end else (JET if i % 2 else JET_WORN), sides=10,
            twist=0.31 * i, cap=end)
# Turns of thread standing proud of it, on a slant, one of them chalk.
for z, tilt, r in ((-0.075, 0.24, 0.128), (0.030, -0.20, 0.136), (0.100, 0.22, 0.121)):
    k.ring((0, 0, MID + z), r, 0.011, CHALK if z == 0.030 else JET, "cloth", axis=(tilt, 0.12, 1.0), sides=12, tube_sides=4)
# The cord that ties it to the tines, and its loose end down the front of the shaft.
for s in (1, -1):
    k.branch([((s * 0.10, -0.02, MID + 0.01), 0.009), ((s * (SPREAD + 0.006), -0.030, MID), 0.009)], LINEN, sides=4)
k.branch([((0.03, -0.115, MID - 0.09), 0.008), ((0.035, -0.060, MID - 0.22), 0.008), ((0.022, -0.036, FORK - 0.10), 0.007),
          ((0.030, -0.034, FORK - 0.24), 0.006), ((0.024, -0.036, FORK - 0.33), 0.0)], JET_WORN, sides=4)
k.save(os.path.join(HERE, "item.blend"))
