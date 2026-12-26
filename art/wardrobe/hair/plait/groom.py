# SPDX-License-Identifier: AGPL-3.0-or-later
"""A plait (BH1; Kedge's): the hair drawn back to one tie at the nape, a single thick plait falling
from it down the back. Places are in the source head's frame (`mftr_blender.grooming`)."""

from mathutils import Vector

from mftr_blender.grooming import Locks, Style, above

TIE = Vector((0.0, 0.098, -0.012))

STYLE = Style(cap=0.007, band=(0.60, 0.52, 0.37), locks=[
    Locks(where=lambda p: above(p) > 0.012 and (p - TIE).length > 0.035, spacing=0.044, width=0.055, thick=0.012, tie=TIE,
          stiff=0.3, seed=61, lift=0.001, seg=0.04, hug=0.06),
    Locks(roots=[TIE + Vector((0.0, 0.0, 0.030))], length=0.38, width=0.078, thick=0.060,
          flow=lambda p: Vector((0.0, 0.30, -1.0)), stiff=0.7, seed=62, seg=0.028, lift=0.024, taper=0.65, plait=True,
          profile="round", sides=5, hug=0.0, chain="tail"),
])
