# SPDX-License-Identifier: AGPL-3.0-or-later
"""The champion creator's clothes and accessories (CR4, 20 §7): catalog parts made for a base.

Each part is its own mesh (`part.<slot>.<id>`) on the base's skeleton, exported with the base, so
the forge (`mftr-forge`) can put any of them on. A part follows the body's sliders: its shape
keys are the body's, carried over from the nearest body vertices (a block-out of the transfer an
artist does with a surface deform). `PARTS` lists them with their slot, a name, the body bones
whose triangles they hide (the undersuit beneath a breastplate), and whether they show the team
accent; `write_catalog` writes that list next to the export (`<base>.parts.ron`).

Parts are block-outs too (D49): lofts, boxes and shells on the base's bones and head, in the
neutral palette the paint step (CR5) recolors.
"""

import math

import bmesh
import bpy
from mathutils import Vector
from mathutils.kdtree import KDTree

from . import mesh, rig

LEATHER = (0.36, 0.22, 0.12)
LEATHER_DARK = (0.20, 0.12, 0.07)
CLOTH = (0.42, 0.40, 0.36)
CLOTH_DARK = (0.22, 0.21, 0.24)
CLOTH_RED = (0.45, 0.10, 0.08)
CLOTH_BLUE = (0.14, 0.18, 0.36)
FUR = (0.48, 0.40, 0.30)
IRON = (0.42, 0.43, 0.47)
GOLD = (0.66, 0.50, 0.20)
GLASS = (0.06, 0.12, 0.13)
WOOD = (0.32, 0.20, 0.10)
HAIR = (0.24, 0.16, 0.11)
ACCENT = (0.18, 0.52, 0.95)
GLOW = (0.55, 0.85, 1.0)

TORSO_BONES = ["pelvis", "spine_01", "spine_02", "chest"]
# Hard things worn on the face: moved to it, not bent to it (`conform`).
RIGID = ("face.goggles", "face.eyepatch")
# Closed over the skull: its lid has to clear the crown.
CLOSED = ("head.great_helm",)
LEG_BONES = ["thigh_l", "thigh_r", "calf_l", "calf_r"]


def P(bone, t, off=(0, 0, 0)):  # noqa: N802
    return (bone, t, off)


def loft(bone, a, b, sides, profile, slot, color):
    return (bone, a, b, sides, profile, slot, color)


def pair(part):
    """`part` and its mirror (left-side lofts)."""
    return [part, mesh._mirror_part(part)]


# --- Head shells ---------------------------------------------------------------------------------

def _head_shell(head, line, push, color, slot, top_lift=0.012, thick=True):
    """A shell over the skull from a `line(angle) -> t` up to the crown, pushed out by `push`."""
    def build(bm, layers, groups, mats):
        deform, col = layers
        g = groups["head"]
        sides = head.sides
        angles = [2 * math.pi * (i + 0.5) / sides for i in range(sides)]

        def out(p, k):
            c = head.base + Vector((0, 0.01, (p - head.base).z))
            return c + (p - c) * k + Vector((0, 0, 0.004))

        steps = [0.0, 0.2, 0.42, 0.62, 0.8, 0.93]
        rings = []
        for s in steps:
            ring = []
            for a in angles:
                t = line(a) + s * (0.985 - line(a))
                ring.append(bm.verts.new(out(head.surface(t, a), push + 0.03 * math.sin(math.pi * s))))
            rings.append(ring)
        top = bm.verts.new(head.surface(1.0, 0) + Vector((0, 0, top_lift)))
        faces = []
        for r0, r1 in zip(rings, rings[1:]):
            for i in range(sides):
                faces.append(bm.faces.new((r0[i], r0[(i + 1) % sides], r1[(i + 1) % sides], r1[i])))
        for i in range(sides):
            faces.append(bm.faces.new((rings[-1][i], rings[-1][(i + 1) % sides], top)))
        verts = [v for r in rings for v in r] + [top]
        if thick:
            inner = [bm.verts.new(out(head.surface(line(a), a), 1.0)) for a in angles]
            for i in range(sides):
                faces.append(bm.faces.new((inner[i], inner[(i + 1) % sides], rings[0][(i + 1) % sides], rings[0][i])))
            verts += inner
        for v in verts:
            v[deform][g] = 1.0
            v[col] = (*color, 1.0)
        for f in faces:
            f.material_index = mats[slot]
            f.smooth = False
    return build


def _line(front, side, back):
    def line(a):
        f = max(0.0, -math.sin(a))
        b = max(0.0, math.sin(a))
        return back * b + front * f + side * (1 - f - b)
    return line


def _band(head, line, width, color, slot, sides=24, gap=0.0):
    """A strap round the head, its middle at `line(angle) -> t`: an open band, which `conform` lays
    on the finished skin (`band` counts its vertices: rows of `sides`, the edges sunk in the skin
    and the face between them proud of it). With a `gap` (an angle), it stops that far short of the
    middle of the face on each side. It must be its part's last item."""
    def build(bm, layers, groups, mats):
        deform, col = layers
        rings = []
        if gap:
            angles = [-math.pi / 2 + gap + (2 * math.pi - 2 * gap) * i / (sides - 1) for i in range(sides)]
        else:
            angles = [2 * math.pi * (i + 0.5) / sides for i in range(sides)]
        for off in (-0.5, -0.4, 0.4, 0.5):
            rings.append([bm.verts.new(head.surface(line(a), a) + Vector((0, 0, off * width))) for a in angles])
        for r0, r1 in zip(rings, rings[1:]):
            for i in range(sides - 1 if gap else sides):
                f = bm.faces.new((r0[i], r0[(i + 1) % sides], r1[(i + 1) % sides], r1[i]))
                f.material_index = mats[slot]
                f.smooth = False
        for v in [v for r in rings for v in r]:
            v[deform][groups["head"]] = 1.0
            v[col] = (*color, 1.0)
    build.band = (4, sides)
    return build


# --- The catalog ---------------------------------------------------------------------------------

def catalog(head):
    """(id, slot, name, hides, accent, parts) for every part, on `head` (the base's Head)."""
    hc = head.base + Vector((0, 0.01, head.height * 0.55))
    k = head.scale
    out = []

    def add(pid, slot, name, items, hides=(), accent=False):
        out.append((pid, slot, name, list(hides), accent, items))

    # Hair is grown by physics on each base (`grooming`, 22 §7 item 5), not made here.
    # Head.
    add("head.hood", "head", "Hood", [
        _head_shell(head, _line(0.80, 0.30, 0.10), 1.22, CLOTH_DARK, "cloth"),
        loft("neck", P("neck", 0.0, (0, 0.02, -0.02)), P("neck", 1.0, (0, 0.03, 0.0)), 10,
             [(0, 0.13, 0.12), (1, 0.12, 0.11)], "cloth", CLOTH_DARK)])
    add("head.helmet", "head", "Helmet", [
        _head_shell(head, _line(0.72, 0.42, 0.30), 1.18, IRON, "metal"),
        mesh.box_part("head", tuple(head.front(0.62, 0) + Vector((0, -0.03, 0))), (0.022, 0.03, 0.09 * k), "metal", IRON)])
    add("head.wide_hat", "head", "Wide hat", [
        loft("head", tuple(hc + Vector((0, 0, 0.07 * k))), tuple(hc + Vector((0, 0, 0.085 * k))), 16,
             [(0, 0.27 * k, 0.27 * k), (1, 0.27 * k, 0.27 * k)], "cloth", CLOTH_BLUE),
        loft("head", tuple(hc + Vector((0, 0, 0.068 * k))), tuple(hc + Vector((0, 0.03, 0.30 * k))), 12,
             [(0, 0.12 * k, 0.12 * k), (0.6, 0.09 * k, 0.09 * k), (1, 0, 0)], "cloth", CLOTH_BLUE)])
    add("head.circlet", "head", "Circlet", [
        mesh.box_part("head", tuple(head.front(0.77, 0) + Vector((0, -0.006, 0))), (0.026, 0.012, 0.026), "emissive", GLOW,
                      rot=(0, 45, 0)),
        _band(head, _line(0.77, 0.79, 0.72), 0.022, GOLD, "metal")])
    add("head.horns", "head", "Horns", [
        mesh.path_part("head", [tuple(hc + Vector((s * 0.07 * k, 0, 0.08 * k))), tuple(hc + Vector((s * 0.14 * k, 0.02, 0.16 * k))),
                                tuple(hc + Vector((s * 0.15 * k, 0.07, 0.24 * k)))], 6, [(0.03, 0.03), (0.022, 0.022), (0.0, 0.0)],
                       "cloth", (0.62, 0.56, 0.44)) for s in (1, -1)])
    # Face.
    add("face.mask", "face", "Mask", [_head_shell(head, lambda a: 0.12, 1.07, CLOTH_DARK, "cloth", thick=False)])
    # Round brass cups with dark glass, on a strap that passes over the ears.
    cups = []
    for s in (1, -1):
        at = head.front(0.585, s * 0.034 * k)
        out_ = Vector((s * 0.22, -1.0, 0.0)).normalized()
        back, rim = at - out_ * 0.012, at + out_ * 0.016
        cups += [loft("head", tuple(back), tuple(rim), 8, [(0, 0.024 * k, 0.024 * k), (0.6, 0.027 * k, 0.027 * k),
                                                           (1, 0.025 * k, 0.025 * k)], "metal", GOLD),
                 loft("head", tuple(rim - out_ * 0.002), tuple(rim + out_ * 0.003), 8,
                      [(0, 0.020 * k, 0.020 * k), (1, 0.015 * k, 0.015 * k)], "metal", GLASS)]
    add("face.goggles", "face", "Goggles", cups + [
        mesh.box_part("head", tuple(head.front(0.60, 0) + Vector((0, 0.004, 0))), (0.026 * k, 0.008, 0.010), "metal", GOLD),
        _band(head, _line(0.585, 0.73, 0.62), 0.020, LEATHER_DARK, "cloth", sides=18, gap=0.62)])
    # Beards are grown by physics on each base (`grooming`, 22 §7 item 5), not made here.
    # Torso.
    sash = loft("pelvis", P("pelvis", 0.45), P("pelvis", 0.85), 16, [(0, 0.205, 0.155), (1, 0.205, 0.155)], "accent", ACCENT)
    add("torso.tunic", "torso", "Tunic", [
        loft("chest", P("spine_01", 0.0), P("chest", 1.0), 16,
             [(0, 0.19, 0.14), (0.4, 0.215, 0.15), (0.8, 0.23, 0.155), (1, 0.15, 0.11)], "cloth", CLOTH),
        loft("pelvis", P("pelvis", 0.9), P("pelvis", 0.0, (0, 0, -0.32)), 16,
             [(0, 0.205, 0.15), (1, 0.25, 0.19)], "cloth", CLOTH),
        sash], hides=TORSO_BONES, accent=True)
    add("torso.robe", "torso", "Robe", [
        loft("chest", P("spine_01", 0.0), P("chest", 1.0), 16,
             [(0, 0.19, 0.14), (0.4, 0.21, 0.15), (0.8, 0.22, 0.15), (1, 0.15, 0.11)], "cloth", CLOTH_BLUE),
        loft("pelvis", P("pelvis", 0.9), P("pelvis", 0.0, (0, 0, -0.86)), 16,
             [(0, 0.205, 0.15), (0.5, 0.26, 0.21), (1, 0.32, 0.27)], "cloth", CLOTH_BLUE),
        sash], hides=TORSO_BONES + LEG_BONES, accent=True)
    add("torso.breastplate", "torso", "Breastplate", [
        loft("chest", P("spine_02", 0.0), P("chest", 0.95), 16,
             [(0, 0.20, 0.15), (0.5, 0.235, 0.17), (1, 0.21, 0.15)], "metal", IRON),
        loft("spine_01", P("spine_01", 0.1), P("spine_01", 0.9), 16, [(0, 0.19, 0.14), (1, 0.2, 0.145)], "metal", IRON)],
        hides=["spine_01", "spine_02", "chest"])
    add("torso.coat", "torso", "Long coat", [
        loft("chest", P("spine_01", 0.0), P("chest", 1.0), 16,
             [(0, 0.2, 0.145), (0.5, 0.225, 0.155), (0.85, 0.235, 0.16), (1, 0.16, 0.12)], "cloth", CLOTH_DARK),
        mesh.box_part("pelvis", P("pelvis", 0.0, (0, 0.10, -0.30)), (0.40, 0.04, 0.70), "cloth", CLOTH_DARK, rot=(-8, 0, 0)),
        *mesh.box_pair("pelvis", P("pelvis", 0.0, (0.17, 0.0, -0.30)), (0.05, 0.22, 0.70), "cloth", CLOTH_DARK, rot=(0, -6, 0)),
        sash], hides=TORSO_BONES, accent=True)
    # Shoulders.
    add("shoulders.pauldrons", "shoulders", "Pauldrons", pair(
        loft("upperarm_l", P("clavicle_l", 0.8, (0, 0, -0.04)), P("clavicle_l", 1.0, (0.10, 0, 0.10)), 10,
             [(0, 0.13, 0.13), (0.4, 0.15, 0.15), (0.8, 0.12, 0.12), (1, 0, 0)], "metal", IRON)))
    add("shoulders.mantle", "shoulders", "Mantle", [
        loft("chest", P("chest", 1.0, (0, 0, 0.04)), P("chest", 0.3), 16,
             [(0, 0.12, 0.10), (0.5, 0.30, 0.20), (1, 0.34, 0.22)], "cloth", CLOTH_RED)])
    add("shoulders.fur", "shoulders", "Fur collar", [
        loft("chest", P("chest", 0.8), P("chest", 1.0, (0, 0, 0.04)), 12,
             [(0, 0.24, 0.17), (0.5, 0.21, 0.16), (1, 0.12, 0.10)], "cloth", FUR)])
    # Arms.
    add("arms.bracers", "arms", "Bracers", pair(
        loft("forearm_l", P("forearm_l", 0.35), P("forearm_l", 0.95), 8, [(0, 0.075, 0.075), (1, 0.068, 0.068)], "cloth", LEATHER))
        + pair(loft("forearm_l", P("forearm_l", 0.55), P("forearm_l", 0.65), 8, [(0, 0.08, 0.08), (1, 0.08, 0.08)], "accent", ACCENT)),
        accent=True)
    # The gauntlets are built on each base's own hands (`gauntlet.game_part`), as the cursor is.
    # Waist.
    add("waist.belt", "waist", "Belt and pouch", [
        loft("pelvis", P("pelvis", 0.55), P("pelvis", 0.85), 16, [(0, 0.2, 0.15), (1, 0.2, 0.15)], "cloth", LEATHER_DARK),
        mesh.box_part("pelvis", P("pelvis", 0.6, (0.17, -0.06, -0.03)), (0.08, 0.06, 0.09), "cloth", LEATHER),
        mesh.box_part("pelvis", P("pelvis", 0.7, (0, -0.15, 0)), (0.05, 0.02, 0.04), "metal", GOLD)])
    add("waist.skirt", "waist", "Strip skirt", [
        mesh.box_part("pelvis", P("pelvis", 0.0, (math.sin(a) * 0.19, -math.cos(a) * 0.15, -0.16)), (0.08, 0.02, 0.32), "cloth",
                      LEATHER if i % 2 else CLOTH_RED, rot=(-12 * math.cos(a), 12 * math.sin(a), -math.degrees(a)))
        for i, a in enumerate([2 * math.pi * j / 10 for j in range(10)])])
    # Legs and feet.
    add("legs.greaves", "legs", "Greaves", pair(
        loft("calf_l", P("calf_l", 0.1, (0, -0.02, 0)), P("calf_l", 0.75, (0, -0.02, 0)), 6,
             [(0, 0.08, 0.06), (1, 0.07, 0.055)], "metal", IRON)))
    add("feet.boots", "feet", "Tall boots", pair(
        loft("calf_l", P("calf_l", 0.35), P("calf_l", 1.0), 10, [(0, 0.085, 0.085), (1, 0.075, 0.08)], "cloth", LEATHER))
        + pair(loft("foot_l", P("foot_l", 0.0, (0, 0, -0.01)), P("toe_l", 1.0, (0, 0, -0.01)), 6,
                    [(0, 0.07, 0.06), (0.6, 0.065, 0.045), (1, 0.05, 0.03)], "cloth", LEATHER)),
        hides=["foot_l", "foot_r", "toe_l", "toe_r"])
    # Back.
    add("back.cape", "back", "Cape", [
        mesh.box_part("chest", P("chest", 0.8, (0, 0.17, -0.45)), (0.46, 0.03, 0.95), "cloth", CLOTH_RED, rot=(-6, 0, 0), taper=0.8)])
    add("back.quiver", "back", "Quiver", [
        mesh.box_part("chest", P("chest", 0.3, (0.05, 0.17, 0.0)), (0.10, 0.10, 0.50), "cloth", LEATHER, rot=(0, -25, 0)),
        mesh.box_part("chest", P("chest", 0.3, (0.13, 0.17, 0.26)), (0.09, 0.08, 0.10), "emissive", GLOW, rot=(0, -25, 0))])
    # Weapons (20 §7.3: a class each; moves name the classes they take, CR6).
    # Weapons are held items of the wardrobe now (`art/wardrobe/weapon`, `offhand`; 22 §4.7, BW7).
    # The bow's block-out stays for recipes that name it.
    add("offhand.bow", "offhand", "Bow", [
        mesh.path_part("hand_l", [P("prop_l", 0.0, (0, 0, 0.75)), P("prop_l", 0.0, (0, -0.12, 0.35)), P("prop_l", 0.0, (0, 0, 0)),
                                  P("prop_l", 0.0, (0, -0.12, -0.35)), P("prop_l", 0.0, (0, 0, -0.75))], 6,
                       [(0.015, 0.015), (0.025, 0.025), (0.03, 0.03), (0.025, 0.025), (0.015, 0.015)], "cloth", WOOD)])

    # Heavy gear (CR8, 20 §12: Rook's, Bastion's and Cairn's looks). Every base gets these too.
    face_y = hc.y - 0.145 * k
    add("head.great_helm", "head", "Great helm", [
        # A block that stands up out of the gorget: the slit at the eyes, a crest on top.
        # (the slit glows in the champion's signature hue, like Bastion's visor)
        mesh.box_part("head", tuple(hc + Vector((0, -0.015, 0.0))), (0.25 * k, 0.27 * k, 0.32 * k), "metal", IRON, bevel=0.3,
                      taper=0.92),
        mesh.box_part("head", (0, face_y - 0.026, head.front(0.62, 0).z - 0.02), (0.20 * k, 0.02, 0.036), "emissive", GLOW),
        mesh.box_part("head", tuple(hc + Vector((0, -0.015, 0.17 * k))), (0.04, 0.30 * k, 0.05), "accent", ACCENT)],
        hides=["head"], accent=True)
    add("shoulders.slabs", "shoulders", "Slab pauldrons", [
        *mesh.box_pair("upperarm_l", P("clavicle_l", 1.0, (0.05, 0, 0.06)), (0.24, 0.27, 0.11), "metal", IRON, rot=(0, -22, 0),
                       bevel=0.3),
        *mesh.box_pair("upperarm_l", P("clavicle_l", 1.0, (0.09, 0, -0.02)), (0.20, 0.24, 0.08), "metal", IRON, rot=(0, -40, 0),
                       bevel=0.3)])
    stone, moss = (0.46, 0.44, 0.41), (0.34, 0.44, 0.22)
    shoulder_rock = mesh.rock_part("upperarm_l", P("clavicle_l", 1.0, (0.04, 0, 0.07)), (0.26, 0.24, 0.19), stone, moss=moss, seed=3)
    add("shoulders.boulders", "shoulders", "Stone shoulders", [shoulder_rock, mesh.mirror(shoulder_rock)])
    fist = mesh.rock_part("hand_l", P("hand_l", 0.3), (0.22, 0.2, 0.22), stone, seed=5, cuts=5)
    add("arms.stone_fists", "arms", "Stone fists", [fist, mesh.mirror(fist)],
        hides=["hand_l", "hand_r", "fingers_l", "fingers_r", "thumb_l", "thumb_r"])
    add("waist.tassets", "waist", "Plate tassets", [
        mesh.box_part("pelvis", P("pelvis", 0.0, (math.sin(a) * 0.2, -math.cos(a) * 0.16, -0.12)), (0.17, 0.03, 0.26), "metal",
                      IRON, rot=(-10 * math.cos(a), 10 * math.sin(a), -math.degrees(a)))
        for a in (-1.2, -0.45, 0.45, 1.2)] + [
        loft("pelvis", P("pelvis", 0.55), P("pelvis", 0.85), 16, [(0, 0.205, 0.155), (1, 0.205, 0.155)], "accent", ACCENT)],
        accent=True)

    # More to make a figure from (20 §7.1): headwear and faces with character, light
    # armor, gear on the back, a spear and a hammer, a lantern, wrapped feet.
    add("head.crown", "head", "Crown", [
        loft("head", tuple(hc + Vector((0, 0, 0.05 * k))), tuple(hc + Vector((0, 0, 0.10 * k))), 16,
             [(0, 0.102 * k, 0.114 * k), (1, 0.106 * k, 0.118 * k)], "metal", GOLD)] + [
        mesh.path_part("head", [tuple(hc + Vector((math.cos(a_) * 0.104 * k, math.sin(a_) * 0.115 * k, 0.095 * k))),
                                tuple(hc + Vector((math.cos(a_) * 0.108 * k, math.sin(a_) * 0.119 * k, 0.16 * k)))], 4, [(0.022, 0.022), (0, 0)],
                       "metal", GOLD) for a_ in [2 * math.pi * j / 8 for j in range(8)]] + [
        mesh.box_part("head", tuple(head.front(0.86, 0) + Vector((0, -0.02, 0))), (0.035, 0.015, 0.035), "emissive", GLOW, rot=(0, 45, 0))])
    add("face.eyepatch", "face", "Eyepatch", [
        loft("head", tuple(head.front(0.585, 0.034 * k) + Vector((0, 0.010, 0))),
             tuple(head.front(0.585, 0.034 * k) + Vector((0.004, -0.016, 0))), 10,
             [(0, 0.029 * k, 0.026 * k), (0.7, 0.027 * k, 0.024 * k), (1, 0.018 * k, 0.016 * k)], "cloth", LEATHER_DARK),
        _band(head, _line(0.60, 0.73, 0.62), 0.012, LEATHER_DARK, "cloth")])
    add("face.scarf", "face", "Bandit scarf", [
        loft("neck", P("neck", 0.0), tuple(Vector((0, hc.y - 0.005, head.front(0.32, 0).z))), 12,
             [(0, 0.12, 0.11), (0.6, 0.125 * k, 0.12 * k), (1, 0.12 * k, 0.118 * k)], "cloth", CLOTH_RED),
        mesh.box_part("neck", P("neck", 0.3, (0, -0.1, -0.08)), (0.10, 0.03, 0.14), "cloth", CLOTH_RED, rot=(-20, 0, 0), taper=0.5)])
    add("torso.jerkin", "torso", "Leather jerkin", [
        loft("chest", P("spine_01", 0.0), P("chest", 0.95), 16,
             [(0, 0.195, 0.145), (0.5, 0.225, 0.158), (0.85, 0.235, 0.162), (1, 0.2, 0.14)], "cloth", LEATHER),
        mesh.box_part("chest", P("chest", 0.45, (0, -0.165, 0)), (0.05, 0.02, 0.5), "cloth", LEATHER_DARK, rot=(0, 30, 0)),
        mesh.box_part("chest", P("chest", 0.45, (0, 0.165, 0)), (0.05, 0.02, 0.5), "cloth", LEATHER_DARK, rot=(0, -30, 0)),
        mesh.box_part("chest", P("chest", 0.4, (0.06, -0.18, 0.04)), (0.03, 0.02, 0.03), "metal", GOLD)],
        hides=["spine_01", "spine_02", "chest"])
    add("back.backpack", "back", "Traveler's pack", [
        mesh.box_part("chest", P("chest", 0.35, (0, 0.2, 0)), (0.32, 0.16, 0.38), "cloth", LEATHER, bevel=0.3),
        loft("chest", P("chest", 0.95, (-0.2, 0.2, 0.06)), P("chest", 0.95, (0.2, 0.2, 0.06)), 10, [(0, 0.07, 0.07), (1, 0.07, 0.07)], "cloth",
             CLOTH_RED),
        mesh.box_part("chest", P("chest", 0.2, (0.17, 0.2, 0)), (0.06, 0.1, 0.14), "cloth", LEATHER_DARK)])
    add("feet.wraps", "feet", "Foot wraps", pair(
        loft("calf_l", P("calf_l", 0.55), P("calf_l", 1.0), 8, [(0, 0.075, 0.075), (1, 0.068, 0.07)], "cloth", CLOTH))
        + pair(loft("foot_l", P("foot_l", 0.0, (0, 0, -0.005)), P("toe_l", 0.8, (0, 0, -0.005)), 6,
                    [(0, 0.062, 0.05), (0.6, 0.06, 0.04), (1, 0.048, 0.028)], "cloth", CLOTH)),
        hides=["foot_l", "foot_r", "toe_l", "toe_r"])
    return out


SLOTS = ["hair", "beard", "head", "face", "torso", "shoulders", "arms", "waist", "legs", "feet", "back", "weapon", "offhand"]


def transfer_shape_keys(body, part):
    """Give `part` the body's shape keys: each part vertex moves as the nearest body vertices do
    (inverse-distance weights of the three nearest). Only keys that move the part visibly (a
    millimeter somewhere) are made."""
    keys = body.data.shape_keys.key_blocks
    basis = [v.co.copy() for v in keys["Basis"].data]
    tree = KDTree(len(basis))
    for i, co in enumerate(basis):
        tree.insert(co, i)
    tree.balance()
    near = []
    for v in part.data.vertices:
        hits = tree.find_n(v.co, 3)
        ws = [(i, 1.0 / max(d, 1e-4)) for _, i, d in hits]
        total = sum(w for _, w in ws)
        near.append([(i, w / total) for i, w in ws])
    moved = {}
    for kb in keys:
        if kb.name == "Basis":
            continue
        deltas = []
        any_move = False
        for nv in near:
            d = Vector()
            for i, w in nv:
                d += (kb.data[i].co - basis[i]) * w
            any_move |= d.length > 1e-3
            deltas.append(d)
        if any_move:
            moved[kb.name] = deltas
    if not moved:
        return 0
    # Keep slider pairs whole: a part that moves with `x+` also gets `x-` (a signed `x~` is
    # one key).
    names = set()
    for n in moved:
        names |= {n} if n.endswith("~") else {n[:-1] + "+", n[:-1] + "-"}
    part.shape_key_add(name="Basis", from_mix=False)
    for name in sorted(names):
        k = part.shape_key_add(name=name, from_mix=False)
        for v, d in zip(part.data.vertices, moved.get(name, [Vector()] * len(part.data.vertices))):
            k.data[v.index].co = v.co + d
    return len({n[:-1] for n in names})


def build_parts(armature, body, head, conform=None):
    """Every catalog part as its own mesh under `armature`, following `body`'s sliders.
    `conform(obj)` fits a part to the body's head first (the authored head, 21 §1.1)."""
    made = []
    for pid, slot, name, hides, accent, items in catalog(head):
        obj = mesh.build_mannequin(armature, name=f"part.{pid}", part_list=items)
        if conform is not None:
            conform(obj, band=next((i.band for i in items if hasattr(i, "band")), None), rigid=pid in RIGID,
                    closed=pid in CLOSED)
        n = transfer_shape_keys(body, obj)
        made.append((pid, slot, name, hides, accent, mesh.triangle_count(obj), n))
    return made


def write_catalog(path, base, made, only=False):
    """`<base>.parts.ron`: what the forge and the creator know of each part. `only`: `made` is some
    of them, and the file keeps its other lines (one it hasn't yet is added)."""
    lines = ["// Generated by tools/blender/mftr_blender (parts). The creator's parts for this base (20 §7).",
             "(", f'    base: "{base}",', "    parts: ["]
    for pid, slot, name, hides, accent, tris, _, *more in made:
        hide = ", ".join(f'"{h}"' for h in hides)
        extra = more[0] if more else {}
        flags = "".join(f", {k}: true" for k in ("covers", "rigid") if extra.get(k))
        if extra.get("layer"):
            flags += f', layer: "{extra["layer"]}"'
        g = extra.get("grasp")
        if g:
            vec = lambda v: "(" + ", ".join(f"{x:.4f}" for x in v) + ")"  # noqa: E731
            flags += (f', grasp: (hand: "{g["hand"]}", radius: {g["radius"]:.4f}, at: {g["at"]:.4f}, up: {vec(g["up"])}, '
                      f'back: {vec(g["back"])}, span: {vec(g["span"])}, edge: {"true" if g["edge"] else "false"}, on_hand: {"true" if g["on_hand"] else "false"}, upright: {"true" if g["upright"] else "false"}, strap: {"true" if g["strap"] else "false"})')
        lines.append(f'        (id: "{pid}", slot: "{slot}", name: "{name}", hides: [{hide}], accent: {"true" if accent else "false"}, triangles: {tris}{flags}),')
    lines += ["    ],", ")", ""]
    if only:
        new = {x.split('"')[1]: x for x in lines if x.startswith('        (id: "')}
        with open(path, encoding="utf-8") as f:
            lines = [new.pop(x.split('"')[1], x) if x.startswith('        (id: "') else x for x in f.read().split("\n")]
        # New ones go last.
        end = lines.index("    ],")
        lines[end:end] = new.values()
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines))
