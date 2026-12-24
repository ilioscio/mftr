# Ember — concept

Status: **rebuilt for [14](../../../docs/design/14-champion-art-direction.md)** (awaiting the owner's approval). Designed without an owner brief while the owner tested Rook; everything here is open to change.

## Identity

- **Role / kit** (`mftr-sim`): burst mage. A ranged fire bolt (525 range, 0.65 attacks/s, 20% windup).
  Kit: [25 §3.10](../../../docs/design/25-champion-kits.md). Three casts stoke him; the next is **white-hot**.
  - **Q Jab:** a short, quick burst of flame. White-hot: a fist of fire through the whole line that stuns.
  - **W Flashover:** a small burst where he points. White-hot: twice the ground, and it burns on for 4 s.
  - **E Afterglow:** a short blink. White-hot: what he left behind explodes.
  - **R Stolen Fire:** takes a copy of an enemy's ultimate, to cast once as his own.
- **Personality in three words:** quick, cocky, volatile.
- **Shape (14 §2):** *a flame*. Slim, top-heavy proportions on the `biped` bones (`SHAPE` in `build.py`: ×0.97, shoulders out 4 cm, arms ×1.04, hands ×1.3), about 1.8 m, 2.2 m to the tips of his hair. Burning hair sweeping up and back from his crown; a tall flared collar of soot-black petals lined with ember red behind his head; a charcoal coat with lapels over an ember-red lining, its tails on an `extra_coat` chain (3 bones); bell sleeves flaring wide at the wrists; fire burning in both palms; slim legs in pointed boots.
- **Weapon:** his hands.
- **Gait (14 §3.6):** light: a short contact, a long airborne phase, the coat tails streaming.

## Palette (14 §4)

Signature: **flame orange** (25°).

| Slot | Colors |
|---|---|
| skin | warm (0.76, 0.54, 0.40) |
| cloth | charcoal coat (0.11, 0.10, 0.10), soot black (0.05, 0.045, 0.045), ember red lining, petals, cuffs and the coat's hem (0.55, 0.10, 0.04) |
| metal | gold buttons, brooch, hem and knee plates (0.60, 0.40, 0.12) |
| emissive | flame (1.0, 0.50, 0.10) to hot yellow at the roots (1.0, 0.82, 0.30): his hair and the fire in his palms |
| accent | a band at his belt |

## Weight (14 §3)

Every cast coils (the palm drawn back by his ear, or both palms to his hip for the white-hot fist), cocks, thrusts in one frame on `fire`, and holds; the fist's recoil rocks him back a step. Feet planted by IK.

## Clip checklist (10 §5)

| Clip | Notes |
|---|---|
| idle, idle_fidget_1 (bounces a flame on his palm), idle_fidget_2 (snaps and blows on his fingers), idle_ready | Hands relaxed, coat tails settling |
| run, run_fast | The shared run poses, with coat tails streaming back |
| walk, cast_utility, attack_melee_alt, cc_* | Shared |
| attack_1, attack_2 | `fire` 9 (sim 9.2): an overhand throw; an underhand flick |
| q | Jab: the lead hand snaps out and back; `fire` 6 |
| q4 | White-hot: both hands draw back and thrust; `fire` 8 |
| w | Flashover: a shovel hook that pulls the flame up; `fire` 8 |
| w4 | White-hot: a fist slammed into the ground; `fire` 8 |
| e | Afterglow: a blink, so it plays as a pulse from `fire` 3: he reappears crouched and rises |
| r | Stolen Fire: he reaches, rips it home and holds it up; instant, from `fire` 4 |
| r4 | A borrowed ultimate, whosever it is: a circle traced, then a thrust; `fire` 9 |
| recall | Kneels with palms together, a flame between them |
| death, respawn, select | Falls back and to the side; rises; arms flung wide as both hands catch fire |
| emote_taunt, emote_joke, emote_laugh, emote_dance | Beckons; blows out his fingertip like a candle; laughs; a quick spinning dance |

## Effects and sounds

- **VFX** (`export/ember.vfx.ron`): flame (white, orange, ember red) while he's cold and nearly white when he's hot, so the big version of each reads at a glance. `client/scripts/kit_fire.gd` draws his burning hands, the flame torn from whoever he robs, and the token of the ultimate he holds. A stolen ultimate wears its owner's effects.
- **SFX** (`sounds.ron`), 14 sounds, still the first synthesizer's: the bolt's crackle, whoosh and pop also for the Jab; the old lance's roar and crack for the white-hot fist; the bloom's build and burst for Flashover and Afterglow's explosion; the sigil's chime when his hands catch, its whirr and bind for the theft; a fizzle emote.

## Definition of done

See [10 §10](../../../docs/design/10-characters-and-animation.md#10-pilots-vesper-and-rook-d50).
