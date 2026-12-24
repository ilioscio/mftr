# SPDX-License-Identifier: AGPL-3.0-or-later
"""Scenery props: pines, rocks, grass and bushes, drawn many times over (the client batches
them and varies each instance's turn, size and tint).

    blender -b --python art/props/scenery/build.py -- --id pine_1 --out art/props/pine_1/pine_1.blend
    blender -b art/props/pine_1/pine_1.blend --python tools/blender/run.py -- export --id pine_1 --kind prop

Ids: pine_1, pine_2 (broad, slim), tree_1 (a broadleaf), rock_1, rock_2, rock_3, rock_4 (a boulder group,
flat slabs, standing stones, one large leaning boulder), stones_1 (small stones), grass_1 (a
tuft), bush_1.

Autumn's variants (15 §9): tree_1_autumn, bush_1_autumn. Winter's ( `seasons.gd` swaps them in): pine_1_snow, pine_2_snow (the pines with
snow along their boughs), tree_bare_1 (a leafless broadleaf),
grass_winter (a dry straw tuft) and bush_winter (bare red stems in a drift).
"""

import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "blender"))

from mathutils import Vector  # noqa: E402

from mftr_blender import prop  # noqa: E402

# Linear vertex colors (what the shader multiplies): sRGB ≈ these ** (1 / 2.2). Darker and richer
# than the first scenery, so it sits under the champions (05 §1 value hierarchy, R06 §1).
BARK = (0.12, 0.07, 0.04)
# Leaves run from the first color, in the shade at the stem, to the second, at the sunlit tips.
PINE_DARK = (0.018, 0.055, 0.035)
PINE_LIGHT = (0.075, 0.165, 0.065)
LEAF_SUMMER = ((0.014, 0.052, 0.03), (0.082, 0.19, 0.05))
LEAF_BUSH = ((0.018, 0.06, 0.028), (0.09, 0.19, 0.052))
# Autumn's burn from wine through orange (each tree leans to a color of its own, `seasons.gd`).
LEAF_AUTUMN = ((0.085, 0.02, 0.012), (0.36, 0.125, 0.03))
LEAF_BUSH_AUTUMN = ((0.075, 0.022, 0.014), (0.29, 0.095, 0.03))
# The paving's and the cliffs' stone (15 §5): blue-grey, so rocks, cliffs and structures are one
# material.
ROCK = [(0.15, 0.165, 0.18), (0.13, 0.14, 0.16), (0.17, 0.18, 0.19)]
GRASS_ROOT = (0.03, 0.075, 0.03)
GRASS_TIPS = [(0.115, 0.215, 0.06), (0.095, 0.19, 0.055), (0.14, 0.235, 0.065)]
# Winter: needles darker and bluer under the snow, the snow a little cooler than the ground's
# (the prop shader's snow on upward facets matches it), straw for the dry grass, red stems.
PINE_DARK_WINTER = (0.012, 0.04, 0.036)
PINE_LIGHT_WINTER = (0.04, 0.10, 0.075)
SNOW = (0.68, 0.74, 0.84)
STRAW = [(0.33, 0.25, 0.13), (0.38, 0.29, 0.16), (0.27, 0.2, 0.11)]
STEMS = [(0.22, 0.045, 0.03), (0.26, 0.06, 0.035), (0.18, 0.05, 0.035)]
TWIGS = (0.09, 0.065, 0.05)


def pine(p, height, width, whorls, seed_rot=0.0, dark=PINE_DARK, light=PINE_LIGHT, snow=None):
    """A conifer: a stem, and whorls of drooping boughs that shorten toward the top. `snow` lies
    along their backs."""
    p.prism((0, 0), [(0.0, width * 0.075), (height * 0.3, width * 0.05)], 6, "cloth", BARK, var=0.1, cap_top=False)
    foot = height * 0.17
    span = height - foot
    for k in range(whorls):
        t = k / whorls
        r = width * 0.5 * (1.0 - t) ** 0.85 * (1.0 if k else 0.92) + 0.06 * width * t
        h = span * (0.36 - t * 0.1)
        z = foot + span * t * 0.9
        tone = p.rng.uniform(0.9, 1.1) * (0.86 + 0.28 * t)
        p.boughs(z, r, h, max(6, round(12 - 6 * t)), tuple(x * tone for x in dark), tuple(x * tone for x in light),
                 rot=seed_rot + k * 0.55, droop=0.24 - 0.1 * t, snow=snow)


def leaf_tree(p, dark, light, height=4.6):
    """A broadleaf: a leaning trunk, two limbs, and a crown of leaf clumps, one over the rest."""
    top = Vector((0.12, -0.06, height * 0.5))
    p.loft((0, 0, 0), top, 6, [(0, 0.2, 0.2), (0.25, 0.13, 0.13), (1, 0.09, 0.09)], "cloth", BARK)
    for a in (0.6, 2.9):
        o = Vector((math.cos(a), math.sin(a), 0))
        p.loft(top * 0.7, top * 0.7 + o * 0.7 + Vector((0, 0, 0.7)), 4, [(0, 0.07, 0.07), (1, 0.03, 0.03)], "cloth", BARK)
    clumps = [((0.05, 0.0, height * 0.76), 1.0, 0.85)]
    for i in range(5):
        a = i * 2 * math.pi / 5 + p.rng.uniform(-0.25, 0.25)
        d = p.rng.uniform(0.78, 0.98)
        clumps.append(((math.cos(a) * d, math.sin(a) * d, height * p.rng.uniform(0.5, 0.62)), p.rng.uniform(0.66, 0.82), p.rng.uniform(0.55, 0.68)))
    p.leaf_clumps(clumps, dark, light, 0.34, 15.0)


def bare_tree(p, height, spread, seed_rot=0.0):
    """A leafless broadleaf: a trunk forking into limbs, each forking again into twigs, thinning
    as it goes (the shader lays snow along their tops)."""
    def limb(a, b, r0, r1, depth):
        p.loft(a, b, 5 if r0 > 0.05 else 4, [(0, r0, r0), (1, r1, r1)], "cloth", BARK if depth < 2 else TWIGS)
        if depth == 3:
            return
        d = b - a
        n = 3 if depth == 0 else 2
        for i in range(n):
            ang = seed_rot + depth * 1.7 + i * (2 * math.pi / n) + p.rng.uniform(-0.4, 0.4)
            out = Vector((math.cos(ang), math.sin(ang), 0))
            up = 0.9 if depth == 0 else 0.6
            nd = (d.normalized() * up + out * (1.0 - up * 0.5)).normalized()
            length = d.length * (0.62 if depth == 0 else 0.58) * p.rng.uniform(0.85, 1.15)
            start = b if depth == 0 else a.lerp(b, p.rng.uniform(0.55, 1.0))
            limb(start, start + nd * length, r1, r1 * 0.55, depth + 1)

    for i in range(4):
        a = seed_rot + i * math.pi / 2 + 0.5
        o = Vector((math.cos(a), math.sin(a), 0))
        p.loft(o * 0.1 + Vector((0, 0, 0.3)), o * spread * 0.16, 4, [(0, 0.08, 0.08), (1, 0.03, 0.03)], "cloth", BARK)
    top = Vector((p.rng.uniform(-0.2, 0.2), p.rng.uniform(-0.2, 0.2), height * 0.42))
    limb(Vector((0, 0, 0)), top, 0.2, 0.12, 0)


def rock_group(p, kind):
    """Boulders (15 §4), weathered; every foot sunk into the ground. Their moss, or snow, is the
    shader's."""
    c = lambda: p.rng.choice(ROCK)  # noqa: E731
    if kind == 1:
        # A big boulder with two smaller at its foot.
        p.boulder((0, 0, 0), (1.5, 1.25, 1.15), c(), None, cuts=8)
        p.boulder((0.9, 0.35, 0), (0.62, 0.55, 0.5), c(), None, cuts=6, subdiv=2)
        p.boulder((-0.7, -0.55, 0), (0.48, 0.42, 0.34), c(), None, cuts=6, subdiv=2)
    elif kind == 2:
        # Flat slabs, tilted and stacked.
        for i, (x, y, w, h, tx) in enumerate(((0, 0, 1.4, 0.4, 0.06), (0.5, 0.25, 0.9, 0.32, -0.2), (-0.45, 0.4, 0.7, 0.28, 0.25))):
            p.boulder((x, y, 0.05 * i), (w, w * 0.75, h), c(), None, rough=0.08, cuts=7, subdiv=2, tilt=(tx, 0.1 * i))
    elif kind == 3:
        # Standing stones: a tall one and two leaning against it.
        p.boulder((0, 0, 0), (0.55, 0.5, 1.9), c(), None, rough=0.12, cuts=7)
        p.boulder((0.5, 0.2, 0), (0.42, 0.38, 1.15), c(), None, rough=0.12, cuts=6, subdiv=2, tilt=(0.0, 0.25))
        p.boulder((-0.42, 0.32, 0), (0.36, 0.34, 0.85), c(), None, rough=0.12, cuts=6, subdiv=2, tilt=(0.2, -0.2))
    elif kind == 4:
        # One large boulder that leans on a cliff's face.
        p.boulder((0, 0, 0), (1.7, 1.4, 1.5), c(), None, rough=0.18, cuts=9, tilt=(0.12, 0.0))
    else:
        # A scatter of small stones.
        for i in range(6):
            a = i * 1.1 + 0.3
            r = 0.15 + 0.45 * (i % 3) / 2
            s = 0.18 + 0.12 * ((i * 7) % 3) / 2
            p.boulder((math.cos(a) * r, math.sin(a) * r, 0), (s * 1.3, s, s * 0.7), c(), None, cuts=5, subdiv=1)


def blade(p, base, lean, h, wide, turn, root, tip):
    """One blade of grass, seen from both sides: it bows as it rises, dark at the root."""
    side = Vector((math.cos(turn), math.sin(turn), 0)) * wide
    mid = base + lean * 0.35 + Vector((0, 0, h * 0.62))
    pts = [base - side, base + side, mid + side * 0.8, base + lean + Vector((0, 0, h)), mid - side * 0.8]
    half = tuple((a + b) / 2 for a, b in zip(root, tip))
    cols = [root, root, half, tip, half]
    p.shaped(pts, cols, [(0, 1, 2, 3, 4)], ao=0.9)
    p.shaped(pts, [tuple(x * 0.9 for x in c) for c in cols], [(4, 3, 2, 1, 0)], ao=0.9)


def grass(p):
    for i in range(8):
        a = i * 2.4 + p.rng.uniform(-0.3, 0.3)
        r = 0.05 + 0.28 * math.sqrt(i / 8)
        out = Vector((math.cos(a), math.sin(a), 0))
        tip = p.rng.choice(GRASS_TIPS)
        blade(p, out * r, out * p.rng.uniform(0.1, 0.34), p.rng.uniform(0.36, 0.7) * (1.1 - r), 0.034,
              a + p.rng.uniform(0.6, 2.4), GRASS_ROOT, tip)


def winter_grass(p):
    """A dry tuft: fewer, shorter blades in straw, some bent over."""
    for i in range(9):
        a = i * 2.4 + p.rng.uniform(-0.3, 0.3)
        r = p.rng.uniform(0.0, 0.28)
        out = Vector((math.cos(a), math.sin(a), 0))
        bent = p.rng.random() < 0.35
        blade(p, out * r, out * (0.42 if bent else p.rng.uniform(0.05, 0.25)), p.rng.uniform(0.25, 0.55) * (0.55 if bent else 1.0), 0.035,
              a + p.rng.uniform(0.6, 2.4), tuple(x * 0.45 for x in STRAW[2]), p.rng.choice(STRAW))


def winter_bush(p):
    """A bare shrub in a drift: red stems fanning up out of a low mound of snow."""
    p.rock((0, 0, 0), (0.95, 0.85, 0.28), "cloth", SNOW, var=0.04, rough=0.2)
    for i in range(9):
        a = i * 2.4 + p.rng.uniform(-0.3, 0.3)
        o = Vector((math.cos(a), math.sin(a), 0))
        foot = o * p.rng.uniform(0.0, 0.22) + Vector((0, 0, 0.05))
        tip = foot + o * p.rng.uniform(0.25, 0.55) + Vector((0, 0, p.rng.uniform(0.7, 1.15)))
        col = p.rng.choice(STEMS)
        p.loft(foot, tip, 4, [(0, 0.03, 0.03), (1, 0.01, 0.01)], "cloth", col)
        # A side shoot from partway up.
        mid = foot.lerp(tip, p.rng.uniform(0.4, 0.65))
        side = Vector((-o.y, o.x, 0)) * p.rng.choice((-1, 1))
        p.loft(mid, mid + side * 0.25 + o * 0.1 + Vector((0, 0, 0.3)), 4, [(0, 0.018, 0.018), (1, 0.008, 0.008)], "cloth", col)


def bush(p, dark, light):
    """A round shrub: a main clump and three lower ones about its foot."""
    clumps = [((0, 0, 0.3), 0.46, 0.36)]
    for i in range(3):
        a = i * 2.1 + 0.4
        d = p.rng.uniform(0.36, 0.44)
        clumps.append(((math.cos(a) * d, math.sin(a) * d, 0.17), p.rng.uniform(0.3, 0.36), p.rng.uniform(0.24, 0.3)))
    p.leaf_clumps(clumps, dark, light, 0.17, 58.0)


BUILDS = {
    "pine_1": lambda p: pine(p, 6.0, 2.6, 6),
    "pine_2": lambda p: pine(p, 5.2, 1.9, 6, 0.6),
    "tree_1": lambda p: leaf_tree(p, *LEAF_SUMMER),
    "tree_1_autumn": lambda p: leaf_tree(p, *LEAF_AUTUMN),
    "rock_1": lambda p: rock_group(p, 1),
    "rock_2": lambda p: rock_group(p, 2),
    "rock_3": lambda p: rock_group(p, 3),
    "rock_4": lambda p: rock_group(p, 4),
    "stones_1": lambda p: rock_group(p, 5),
    "grass_1": grass,
    "bush_1": lambda p: bush(p, *LEAF_BUSH),
    "bush_1_autumn": lambda p: bush(p, *LEAF_BUSH_AUTUMN),
    "pine_1_snow": lambda p: pine(p, 6.0, 2.6, 6, 0.0, PINE_DARK_WINTER, PINE_LIGHT_WINTER, SNOW),
    "pine_2_snow": lambda p: pine(p, 5.2, 1.9, 6, 0.6, PINE_DARK_WINTER, PINE_LIGHT_WINTER, SNOW),
    "tree_bare_1": lambda p: bare_tree(p, 5.6, 3.0, 0.4),
    "grass_winter": winter_grass,
    "bush_winter": winter_bush,
}


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    pid = argv[argv.index("--id") + 1]
    out = argv[argv.index("--out") + 1]

    # A season's variant is the same plant in other colors.
    seed = sum(map(ord, pid.removesuffix("_snow").removesuffix("_autumn")))

    def build():
        p = prop.Prop(pid, ao_height=4.0 if pid.startswith(("pine", "tree")) else 1.2, seed=seed)
        p.skip_bottoms = True
        BUILDS[pid](p)
        p.finish()

    prop.build_and_save(build, out)
