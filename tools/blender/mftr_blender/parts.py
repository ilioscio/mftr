# SPDX-License-Identifier: AGPL-3.0-or-later
"""The champion creator's clothes and accessories (CR4, 20 §7): catalog parts made for a base.

Each part is its own mesh (`part.<slot>.<id>`) on the base's skeleton, exported with the base, so
the forge (`mftr-forge`) can put any of them on. A part follows the body's sliders: its shape
keys are the body's, carried over from the nearest body vertices (a block-out of the transfer an
artist does with a surface deform). `PARTS` lists them with their slot, a name, the body bones
whose triangles they hide (the undersuit beneath a breastplate), and whether they show the team
accent; `write_catalog` writes that list next to the export (`<base>.parts.ron`).

What's made here sits on each base's own head: a few hats, a crown and what's strapped over the
eyes. Everything else is a wardrobe item (`art/wardrobe`, `wardrobe.fit_items`).
"""

import math

import bmesh
import bpy
from mathutils import Vector
from mathutils.kdtree import KDTree

from . import mesh, rig

LEATHER_DARK = (0.20, 0.12, 0.07)
CLOTH_BLUE = (0.14, 0.18, 0.36)
GOLD = (0.66, 0.50, 0.20)
GLASS = (0.06, 0.12, 0.13)
GLOW = (0.55, 0.85, 1.0)

# Hard things worn on the face: moved to it, not bent to it (`conform`).
RIGID = ("face.goggles", "face.eyepatch")


def loft(bone, a, b, sides, profile, slot, color):
    return (bone, a, b, sides, profile, slot, color)


# --- Straps round the head --------------------------------------------------------------------------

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

    # Only what's shaped on each base's own head. Hair and beards are grown there by physics
    # (`grooming`, 22 §7 item 5), the gauntlets built on its hands (`gauntlet.game_part`), and all
    # the clothes and weapons are the wardrobe's (`art/wardrobe`, 22 §4).
    add("head.wide_hat", "head", "Wide hat", [
        loft("head", tuple(hc + Vector((0, 0, 0.07 * k))), tuple(hc + Vector((0, 0, 0.085 * k))), 16,
             [(0, 0.27 * k, 0.27 * k), (1, 0.27 * k, 0.27 * k)], "cloth", CLOTH_BLUE),
        loft("head", tuple(hc + Vector((0, 0, 0.068 * k))), tuple(hc + Vector((0, 0.03, 0.30 * k))), 12,
             [(0, 0.12 * k, 0.12 * k), (0.6, 0.09 * k, 0.09 * k), (1, 0, 0)], "cloth", CLOTH_BLUE)])
    add("head.circlet", "head", "Circlet", [
        mesh.box_part("head", tuple(head.front(0.77, 0) + Vector((0, -0.006, 0))), (0.026, 0.012, 0.026), "emissive", GLOW,
                      rot=(0, 45, 0)),
        _band(head, _line(0.77, 0.79, 0.72), 0.022, GOLD, "metal")])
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
            conform(obj, band=next((i.band for i in items if hasattr(i, "band")), None), rigid=pid in RIGID)
        n = transfer_shape_keys(body, obj)
        made.append((pid, slot, name, hides, accent, mesh.triangle_count(obj), n))
    return made


def write_catalog(path, base, made, only=False):
    """`<base>.parts.ron`: what the forge and the creator know of each part. `only`: `made` is some
    of them, and the file keeps its other lines."""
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
        # A new part goes after its slot's others.
        for pid, x in new.items():
            slot = f'        (id: "{pid.split(".")[0]}.'
            lines.insert(max(i for i, y in enumerate(lines) if y.startswith(slot)) + 1, x)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines))
