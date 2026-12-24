# Lumen — concept

Status: **rebuilt for [14](../../../docs/design/14-champion-art-direction.md)** (awaiting the owner's approval). Designed without an owner brief, from the placeholder's "slender, with a glowing halo".

## Identity

- **Role / kit** (`mftr-sim`): enchanter. A ranged mote of light (550 range, 0.65 attacks/s, 20% windup).
  - **Hook ([25 §3.9](../../../docs/design/25-champion-kits.md)):** people become light.
  - **Motes:** lights appear near her; a friend who takes one is healed, and she grows stronger.
  - **Q Tide:** a slow wave that heals friends and hurts and slows enemies.
  - **W Lanternheart:** she becomes light inside a friend, and steps out again.
  - **E High Water:** a delayed ring around her, or around the friend she's in.
  - **R Homecoming:** a friend turns to light and flies to her; again throws them on.
- **Personality in three words:** serene, warm, unshakable.
- **Shape (14 §2):** *a wind-blown dress* (the first version, a bell robe to the ground, read as "a floating traffic cone with a stick"). Serene proportions on the `biped` bones (`SHAPE` in `build.py`: ×0.96, hands ×1.3), about 1.8 m. A fitted bodice laced in a gold V, a sky collar and sun stone, an underskirt cut to mid-shin so her legs and gold sandals show, and three long tails of the dress (down her back, at each hip) on cloth chains (`extra_skirt`, `extra_panel_l`, `extra_panel_r`) that always lift in a wind only she feels. Bare arms with gold armlets and open bell sleeves; a small halo; golden hair in a ponytail.
- **Weapon:** the lantern-staff, skinned to her right hand (`staff()` in `build.py`, `left` puts her left hand on it too): both hands on it at rest and for her strikes; the free hand sweeps wide for the support spells. Her projectiles leave from the lantern (`socket_projectile` placed there).
- **Gait (14 §3.6):** floating: she hovers 10 cm up and glides, no footfalls, a slow bob, the staff trailing in her right hand and the left arm swept back like a wing; the dress streams.

## Palette (14 §4)

Signature: **pale sun gold** (50°). The whites are darker than they look: the arena's sun lifts them.

| Slot | Colors |
|---|---|
| skin | fair (0.80, 0.62, 0.52) |
| cloth | white bodice, underskirt and tails (0.58, 0.56, 0.52), ivory (0.50, 0.46, 0.38), sky collar, sash and sleeve hems (0.20, 0.32, 0.50), pale sky tail ends (0.34, 0.48, 0.64), staff wood (0.36, 0.26, 0.16), golden hair |
| metal | gold hems, cage, circlet and clasps (0.70, 0.54, 0.22) |
| emissive | sun gold (1.0, 0.86, 0.42) and sun white (1.0, 0.96, 0.78): the halo, the lantern, the brooch |
| accent | a band at her waist |

## Weight (14 §3)

Her weight is in the staff and her arms: both hands on it at rest, upright at her right side; the Tide is a whole turn that ends with the lantern flung out in both hands; High Water lifts her under it like a bow and brings its whole height down. Gestures are slow in, quick out, and held a beat; the dress tails follow through every move (14 §3.5) and drift in an authored wind at rest, so even her idle breathes.

## Clip checklist (10 §5)

| Clip | Notes |
|---|---|
| idle, idle_fidget_1 (cups a mote of light, lets it rise), idle_fidget_2 (twirls the staff, catches it, bows her head), idle_ready | Both hands on the staff; a slow breath on the wind |
| run, run_fast | Light, upright |
| walk, cast_utility, attack_melee_alt, cc_* | Shared |
| attack_1, attack_2 | `fire` 9 (sim 9.2): the lantern thrust in both hands; a mote pushed from her left palm |
| q | Tide: one whole turn, the lantern flung out at its end on `fire` 8 |
| w, w2 | Lanternheart: curled round the lantern and gone; out of the light, everything unfolding at once |
| e | High Water: she rises for half a second under the lantern, and brings it down on `fire` 15 |
| r, r2 | Homecoming: the lantern up like a lamp in a window, the open hand drawing them in; a throw from the hips, down behind her and over |
| recall, death, respawn, select | Kneels in prayer; sinks to her knees and folds aside; rises; opens her arms to the light |
| emote_taunt, emote_joke, emote_laugh, emote_dance | Wags a finger; props up her "heavy" halo; laughs behind her hand; a slow twirl |

## Effects and sounds

- **VFX** (`export/lumen.vfx.ron`), sun gold (white → gold → deep gold), with sky blue only where light turns to water: golden orbs from the lantern; the Tide rolls as a `wave`; High Water draws in under `stars` and goes out in a `shock` and `ring`; Homecoming lights a `pillar`, and its landing is a `sigil`. The client draws people as light itself (`client/scripts/kit_light.gd`): a small sun with a tail that circles its host, the host shining at the edges, and the arc of whoever is thrown.
- **SFX** (`sounds.ron`), bell-like and soft. Events: `attack.release`, `attack.impact`, `passive.start`, `passive.impact`, `q.release`, `q.impact`, `w.start`, `w2.land`, `e.detonate`, `r.fire`, `r.start`, `r2.fire`, `r2.detonate`, `unit.emote`.
