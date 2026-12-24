# MFTR Design Document

Status: **Draft v0.1** — 2026-10-05

This is a living document. Each file covers one area. Record decisions in [DECISIONS.md](DECISIONS.md) so we don't re-argue them; the unresolved questions are listed at the bottom of that file.

| # | Doc | What it covers |
|---|-----|----------------|
| 00 | [Vision & Pillars](00-vision.md) | Why MFTR exists, design pillars, non-goals |
| 01 | [Core Gameplay](01-gameplay.md) | Match flow, map, minions, economy, objectives, roles, champions, controls |
| 02 | [Combat Math](02-combat-math.md) | Stats, damage pipeline, resistances, penetration, haste, CC |
| 03 | [Netcode](03-netcode.md) | Server authority, prediction, projectile timelines, fog culling, replays |
| 03a | [Netcode: Time, Prediction & Hit Resolution](03a-netcode-time-and-prediction.md) | Timelines math, sub-tick commands, collision proxies (minion block), swept hits, display policy, reaction budget |
| 03b | [Netcode: Wire Protocol](03b-netcode-wire-protocol.md) | Packets, channels, commands, snapshots, events, bandwidth |
| 04 | [Architecture](04-architecture.md) | Rust sim core, Godot client, crates, ability/effect system, tooling |
| 05 | [Art & Assets](05-art-and-assets.md) | Visual style, readability rules, procedural materials, size budgets |
| 06 | [Game Modes & Augments](06-modes-and-augments.md) | Normal, ARAM, Mayhem augments, Arena, rotating modes |
| 07 | [Hosting, Identity & Trust](07-hosting-and-trust.md) | Self-hosting, lobby, identity, anti-cheat stance, federation path |
| 08 | [Roadmap](08-roadmap.md) | Milestones with exit criteria |
| 09 | [Naming & Legal](09-naming-and-legal.md) | Legally distinct names, licensing, IP hygiene |
| 10 | [Characters & Animation](10-characters-and-animation.md) | Visual style (stylized, modern-lit, smooth bends and crisp creases), facing, action timing contract, the full animation set, rig standard, Blender pipeline, pilots |
| 11 | [Content Packs & Mods](11-content-packs-and-mods.md) | Server-pushed packs, threat model, data-only format, validation, signatures, cache |
| 14 | [Champion Art Direction](14-champion-art-direction.md) | Silhouette and heroic proportions, weight (blow timing, holds, grips), signature colors in model and effects, the roster's briefs |
| 15 | [Map Art Direction](15-map-art-direction.md) | The painted ground from each map's data, cliffs, structures and their fall, light, life, seasons |
| 16 | [Jungle Monster Art](16-jungle-monster-art.md) | The six camps' silhouettes, glows, rigs (the `creature` archetype) and clips |
| 17 | [Bots](17-bots.md) | Honest, human-limited bots in four tiers: the team coach, agents, micro, the fight model, pings, cost and measurement |
| 18 | [Items](18-items.md) | The shop: tiers, new stats (crit, penetration, anti-heal, omnivamp, tenacity), passives and actives, the catalog, the support quest, hatchlings, item models and icons, the shop window |
| 19 | [Shopkeepers](19-shopkeepers.md) | A clickable shop in each base: four shopkeeper characters, their stalls, seasons, reactions and placement |
| 20 | [Champion Creator](20-champion-creator.md) | Players (and we) make champions: builds, sculpted face and body sliders, clothes, paint, movesets, a priced balance budget, recipes built at load by `mftr-forge` |
| 21 | [Face Rig](21-face-rig.md) | Bone-driven face sculpting: an authored ~1,100-vertex head on 24 face bones, drag-to-sculpt with region highlighting, faces baked into rest at load; the same for the body next |
| 22 | [Body, Eyes and Wardrobe](22-body-and-wardrobe.md) | The quality upgrade: a CC0 artist-made body on one topology for all four humanoid bases, real eyes that blink and look, brows and lips as features, a wardrobe pipeline that fits every body, and generative tools reconsidered |
| 23 | [Effects](23-effects.md) | Modern VFX (D79): procedural particles and ribbons, light that blooms, fire, lightning and lasers, the effects gallery, and the road to a particle editor |
| 24 | [Combat Styles and Body Mechanics](24-combat-styles-and-body-mechanics.md) | How champions fight (D84): a style each, the kinetic chain baked between key poses, attack chains, transitions without pops, leaning |
| 25 | [Champion Kits](25-champion-kits.md) | The hook each kit is built around (D94), the rules for designing one, the shared engine parts: terrain, flight, strikes, recasts, forms, doubles |
| 26 | [Audio](26-audio.md) | How sounds are synthesized from physical models, measured, mixed and heard: generators, levels, banks, champion identities, events, buses and ducking |
| 27 | [Front End](27-front-end.md) | The menus: home with one Play, the pages and how Esc and the keys move between them, the living backdrop and what it costs |
| 28 | [Champion Catalog](28-champion-catalog.md) | The Champions page: everyone on a lit stage, their abilities at every rank, live demonstrations and how to script one |
| 29 | [Visual Quality](29-visual-quality.md) | An art-direction audit at the game camera, the ranked options, and the first wins: painted materials, baked shade, champions lit off the ground, a color script per season |
| — | [Decisions & Open Questions](DECISIONS.md) | Decision log and unresolved questions |

### Reference analyses

Measurements taken from captures of the reference game. The captures stay in the git-ignored `fb/` folder; only our numbers are committed.

| # | Doc | What it covers |
|---|-----|----------------|
| R01 | [Ezreal: Barrier, Flash, Mystic Shot, minions](reference/R01-video-ezreal-flash-barrier-q.md) | Camera model, movement and minion speed, input latency, skillshot speed and visual width, UI metrics |
| R02 | [Allied champion pathing](reference/R02-video-allied-champion-pathing.md) | *Superseded by R03* (misread an ambiguous pass) |
| R03 | [Allied champion collision](reference/R03-video-allied-champion-collision.md) | Champions block allied champions: stop at contact, path around (D23) |
| R04 | [Facing and attack animation](reference/R04-video-facing-and-attack-animation.md) | Turn speed and latency, attack windup, release, cancellable follow-through, impact feedback |
| R05 | [A heavy melee kit (Wukong)](reference/R05-video-wukong-abilities.md) | Silhouette and proportions, the blow's timing shape, impact holds, two-handed carries, one palette for model and effects |

## Conventions

- **Game units (u):** distances use a MOBA-familiar scale. A typical champion moves at ~330 u/s, and the 3-lane map is ~15,000 u across. The client renders 1 u = 1 cm (0.01 Godot meters).
- **Time:** the simulation runs on fixed ticks (30 Hz, 1 tick ≈ 33.3 ms). Design values are written in seconds and converted to ticks.
- **Tuning numbers** marked *(start)* are first-pass values borrowed from genre convention. They will change in playtesting.
- Reference-game names appear only in "inspired by" notes. Our own placeholder names are in [09](09-naming-and-legal.md).
