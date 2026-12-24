# SPDX-License-Identifier: AGPL-3.0-or-later
"""Small life (15 §8): flower clumps, lily pads and a frog, drawn many times over by the client
(`life.gd`), which places them from each map's own ground and animates the frogs' hops.

    blender -b --python art/props/life/build.py -- --id flowers_1 --out art/props/flowers_1/flowers_1.blend
    blender -b art/props/flowers_1/flowers_1.blend --python tools/blender/run.py -- export --id flowers_1 --kind prop

Ids: flowers_1 (purple and blue), flowers_2 (yellow and white), lily_1 (a raft of pads with a bloom),
frog_1. Small and faceted, in linear vertex colors like the rest of the scenery.
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "blender"))

from mathutils import Vector  # noqa: E402

from mftr_blender import prop  # noqa: E402

STEM = (0.05, 0.12, 0.04)
LEAF = (0.045, 0.11, 0.035)
PURPLE = (0.2, 0.06, 0.32)
BLUE = (0.08, 0.16, 0.45)
YELLOW = (0.6, 0.45, 0.06)
WHITE = (0.62, 0.62, 0.58)
PAD = (0.045, 0.14, 0.05)
PAD_RIM = (0.13, 0.22, 0.07)
WATER_SHADE = (0.012, 0.05, 0.06)
LILY = (0.66, 0.36, 0.48)
LILY_HEART = (0.8, 0.62, 0.66)
FROG = (0.09, 0.2, 0.05)
FROG_BELLY = (0.35, 0.33, 0.12)
EYE = (0.01, 0.01, 0.01)


def bloom(p, c, z, r, petals, color, center):
    """A flat star of petals facing up, a dot of `center` in its middle."""
    for i in range(petals):
        a0 = 2 * math.pi * i / petals
        a1 = a0 + 2 * math.pi / petals * 0.8
        am = (a0 + a1) / 2
        tip = Vector((c[0] + math.cos(am) * r, c[1] + math.sin(am) * r, z + 0.01))
        p.face((Vector((c[0], c[1], z)), Vector((c[0] + math.cos(a0) * r * 0.45, c[1] + math.sin(a0) * r * 0.45, z)), tip,
                Vector((c[0] + math.cos(a1) * r * 0.45, c[1] + math.sin(a1) * r * 0.45, z))), "cloth", color, var=0.12, out=(0, 0, 1), ao=1.0)
    p.prism(c, [(z, 0.0), (z + 0.01, r * 0.25), (z + 0.02, 0.0)], 4, "cloth", center, cap_top=False)


def flowers(p, colors):
    # A clump: leaves at the foot, five or six stems with a bloom each.
    for i in range(5):
        a = i * 1.26
        base = Vector((math.cos(a) * 0.04, math.sin(a) * 0.04, 0))
        tip = Vector((math.cos(a) * 0.14, math.sin(a) * 0.14, 0.1))
        side = Vector((-math.sin(a), math.cos(a), 0)) * 0.03
        p.face((base - side, base + side, tip), "cloth", LEAF, var=0.1, ao=0.7)
        p.face((base + side, base - side, tip), "cloth", LEAF, var=0.1, ao=0.7)
    for i in range(6):
        a = i * 1.05 + p.rng.uniform(-0.3, 0.3)
        r = p.rng.uniform(0.03, 0.13)
        c = (math.cos(a) * r, math.sin(a) * r)
        h = p.rng.uniform(0.16, 0.3)
        p.loft((c[0] * 0.5, c[1] * 0.5, 0), (c[0], c[1], h), 3, [(0, 0.006, 0.006), (1, 0.005, 0.005)], "cloth", STEM)
        bloom(p, c, h, p.rng.uniform(0.035, 0.05), 5, colors[i % len(colors)], YELLOW if colors[i % len(colors)] != YELLOW else WHITE)


def pad(p, c, r, turn, z):
    """A floating leaf: a notched round, veined from its stem, its rim turned up and paler, over
    the dark it casts on the water."""
    n = 14
    c = Vector((c[0], c[1], 0))
    around = [turn + 0.22 + (2 * math.pi - 0.44) * i / n for i in range(n + 1)]
    at = lambda a, k, h: c + Vector((math.cos(a) * r * k, math.sin(a) * r * k, h))  # noqa: E731
    p.shaped([c + Vector((0, 0, 0.002))] + [at(a, 1.14, 0.002) for a in around], [WATER_SHADE] * (n + 2),
             [(0, i + 1, i + 2) for i in range(n)])
    k = p.rng.uniform(0.85, 1.15)
    tone = lambda col, m: tuple(x * m * k for x in col)  # noqa: E731
    pts = [c + Vector((0, 0, z + 0.004))]
    cols = [tone(PAD_RIM, 1.0)]
    for i, a in enumerate(around):
        vein = i % 2 == 0
        pts += [at(a, 0.62, z + (0.012 if vein else 0.0)), at(a, 1.0, z + (0.03 if vein else 0.022))]
        cols += [tone(PAD, 1.25 if vein else 0.8), tone(PAD_RIM, 1.0 if vein else 0.75)]
    faces = []
    for i in range(n):
        m, o = 1 + 2 * i, 2 + 2 * i
        faces += [(0, m, m + 2), (m, o, o + 2, m + 2)]
    p.shaped(pts, cols, faces)


def lily(p):
    # A raft of pads, big and small, and one flower open among them: two rows of cupped petals.
    for c, r, turn, z in (((0, 0), 0.34, 0.4, 0.012), ((0.44, 0.2), 0.24, 2.6, 0.01), ((0.1, -0.47), 0.2, 4.4, 0.008), ((-0.4, 0.3), 0.15, 5.6, 0.01)):
        pad(p, c, r, turn, z)
    c = Vector((0.26, -0.18, 0.02))
    for n, r, h, col in ((8, 0.15, 0.05, LILY), (6, 0.09, 0.1, LILY_HEART)):
        for i in range(n):
            a = 2 * math.pi * i / n + r * 9
            o, s = Vector((math.cos(a), math.sin(a), 0)), Vector((-math.sin(a), math.cos(a), 0))
            pts = [c, c + o * r * 0.6 - s * r * 0.3 + Vector((0, 0, h * 0.5)), c + o * r + Vector((0, 0, h)), c + o * r * 0.6 + s * r * 0.3 + Vector((0, 0, h * 0.5))]
            p.shaped(pts, [tuple(x * 0.6 for x in col), col, tuple(min(1.0, x * 1.25) for x in col), col], [(0, 1, 2, 3)])
    p.prism((c.x, c.y), [(0.03, 0.03), (0.07, 0.034), (0.085, 0.0)], 6, "cloth", YELLOW, cap_top=False)


def frog(p):
    # Sitting: a squat body, folded hind legs, front legs, two bulging eyes.
    p.boulder((0, 0, 0), (0.16, 0.2, 0.1), FROG, None, rough=0.05, cuts=2, subdiv=2, sink=0.0)
    p.boulder((0, -0.02, 0.0), (0.12, 0.14, 0.05), FROG_BELLY, None, rough=0.02, cuts=0, subdiv=1, sink=0.0)
    for s in (1, -1):
        p.boulder((s * 0.08, 0.05, 0), (0.07, 0.11, 0.06), FROG, None, rough=0.05, cuts=1, subdiv=1, sink=0.0)
        p.boulder((s * 0.045, -0.085, 0), (0.035, 0.05, 0.05), FROG, None, rough=0.05, cuts=0, subdiv=1, sink=0.0)
        p.boulder((s * 0.04, -0.06, 0.075), (0.035, 0.035, 0.035), FROG, None, rough=0.0, cuts=0, subdiv=1, sink=0.0)
        p.boulder((s * 0.042, -0.072, 0.085), (0.016, 0.016, 0.016), EYE, None, rough=0.0, cuts=0, subdiv=1, sink=0.0)


BUILDS = {
    "flowers_1": lambda p: flowers(p, [PURPLE, BLUE, PURPLE]),
    "flowers_2": lambda p: flowers(p, [YELLOW, WHITE, YELLOW]),
    "lily_1": lily,
    "frog_1": frog,
}


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    pid = argv[argv.index("--id") + 1]
    out = argv[argv.index("--out") + 1]

    def build():
        p = prop.Prop(pid, ao_height=0.4, seed=sum(map(ord, pid)))
        p.skip_bottoms = True
        BUILDS[pid](p)
        p.finish()

    prop.build_and_save(build, out)
