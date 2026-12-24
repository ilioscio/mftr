# 08 — Roadmap

No dates yet: milestones finish when their **exit criteria** pass. The order is chosen to prove the hardest, most differentiating thing first (netcode feel), then grow scope from the smallest complete game (ARAM) to the full one.

## Where it stands (2026-11-04, release 0.18.2)

Everything through M3 is built, along with the tracks beside it, but no milestone after M0 has passed its exit: every exit left needs playtesters or the owner's review. M4 is half built. M5 and M6 haven't started.

| Milestone | Built | Left for the exit |
|---|---|---|
| M0 Foundations | ✅ | — |
| M1 Duel Sandbox | ✅ slices 1–5 | The blind playtest: dodging rated fair in ≥ 80% of rounds at 80 ms |
| M2 ARAM | ✅ slices 1–6 | Ten humans finish a match on a community-hosted server (the release workflow has now run on every tag through v0.18.2) |
| M3 Mayhem | ✅ slices 1–6, stress exit met | Playtesters rate Mayhem fun |
| A Characters & animation | ✅ all ten, rebuilt by C | The owner's approval of the concepts; the blind side-by-side |
| M4 Crossroads | Slices 1–4 ✅; 7 and most of 8 built by other tracks (D64, D62) | Slice 5 (epic objectives, waits on E5), slice 6 (Draft with bans and roles), roster 10 → 16–20 (made in the creator, waits on CR, D72) |
| E Map editor | Slices 1–4 and 6 ✅ | Slice 5: the owner's Classic map |
| S, I, Horde, updates (U) | ✅ | — |
| K Shopkeepers | Built (slices 1–5) | The owner's review in game |
| V Colorblind mode | Not started | Everything |
| CR Champion creator | Designed ([20](20-champion-creator.md), D68–D73); slices 1–10 ✅ (champions as data; forged models; the creator and Test; clothes; paint; moves, passives and resources; the budget; six builds; free sculpting) | art passes on the new builds; refit prices; the owner's call on the official models |
| C, P, J, B | ✅ built | The owner's review; D53, D54 and D59–D65 are still Proposed |
| M5 Community, M6 Federation | Not started | Everything |

**Next to build:** the champion creator (CR, from CR1: champions as data), ahead of the roster, which is now made in it (D72). Beside it: E5 (once the owner's map is exported), then M4 slices 5 and 6. **Next to run:** the M1 blind playtest and an M2/M3 community match, now that testers update themselves (U).

## M0 — Foundations
**Goal:** the skeleton every later milestone builds on.
- Cargo workspace and Godot project. CI on Linux, Windows and macOS. License files.
- `mftr-sim` fixed-tick loop, entity storage, seeded RNG, state hashing.
- `mftr-net` prototype on the chosen transport, link conditioner, clock sync.
- `mftr-server` headless binary; `mftr-gdext` with a `MatchClient` node; a capsule "champion" moving on a flat plane via right-click with prediction.
- Golden tests for [02](02-combat-math.md) formulas.
- Transport decision (renet/netcode vs. quinn) and ECS decision, recorded in DECISIONS.

**Exit:** two clients on different machines move champions with the link conditioner at 120 ms / 20 ms jitter / 2% loss, own-champion correction < 15 u, and the cross-platform hash check passes.

### M0 status (2026-10-05)

| Item | Status |
|---|---|
| Cargo workspace, Godot project, CI (Linux / Windows / macOS-arm64), AGPL license | ✅ |
| `mftr-sim`: fixed 30 Hz tick, sub-tick commands, constant-speed movement, seeded PCG32, FNV state hash, combat math with golden tests, analytic projectiles with exact swept hits | ✅ |
| `mftr-net`: bit-packing, packet header/acks, messages, link conditioner, min-RTT clock sync | ✅ |
| `mftr-client`: input-timeline stamping, bit-exact reconciliation, smoothed corrections, margin loop with time dilation, fast re-send of young commands, remote interpolation | ✅ |
| `mftr-server`: authoritative core + 270 KB UDP binary, late-command handling and arrival-lead reports | ✅ |
| Netcode Lab (headless, deterministic) and UDP bot | ✅ |
| `mftr-gdext` (godot-rust 0.5.5, Godot 4.7) + client: camera per D13, noise-shader ground, right-click move, click indicator, net graph | ✅ |
| Cross-platform hash check | ⏳ runs on first CI push (golden hash recorded on Windows x86_64; debug and release builds agree) |
| Two clients on **different machines** | ⏳ verified on one machine over real UDP (server + Godot client + bots); needs a second machine |
| Secure transport and the transport decision | ✅ D40: Noise XX handshake and ChaCha20-Poly1305 on every packet, pinned server keys (protocol 13). Lobby-signed connect tokens come with the lobby |

**Netcode Lab results** (10 clients, 5 min after 10 s warm-up, scripted clicking at ~2.5 commands/s):

| Profile (RTT / jitter / loss) | Late commands | Corrections > 15 u per player-minute | Mean visible correction | Down / up per client |
|---|---|---|---|---|
| good (30 ms / 2 / 0%) | 0.00% | 0 | 0.00 u | 5.0 / 0.6 KB/s |
| typical (60 ms / 5 / 0.5%) | 0.05% | 0.16 | 0.00 u | 5.0 / 0.7 KB/s |
| **rough (120 ms / 20 / 2%)** | **0.20%** | **0.48** | **0.01 u** | 4.9 / 0.9 KB/s |
| awful (200 ms / 40 / 5%) | 0.42% | 0.72 | 0.01 u | 4.8 / 1.0 KB/s |

With no unit collision yet, the only source of corrections is a command that arrives late. The server applies it at the next tick, so the turn happens later than predicted (03a §9). Those corrections average ~60 u at 120 ms and are blended over ~50 ms. M1 adds collision, which brings in the proxy work of 03a §5.

## M1 — Duel Sandbox ("does it feel right?")
**Goal:** prove Pillar 1.
- Small arena with walls and brush, navmesh, and vision with fog culling.
- 2 placeholder champions (a skillshot mage and a marksman) with basic attacks, windups, attack-move, and 4 abilities each: linear skillshot, delayed AoE, dash/blink, and a hard-CC skillshot.
- Projectile timeline rendering, spawn streak, telegraph grammar, hitbox-honest VFX.
- Sub-tick commands, margin and interpolation control loops, analytic projectiles with swept hit tests ([03a](03a-netcode-time-and-prediction.md)).
- Unit collision with **minion-dummy clumps** in the arena to exercise collision proxies and the minion bubble.
- A/B experiments from [03a §12](03a-netcode-time-and-prediction.md#12-open-questions-for-m1-experiments).
- Utility spells: Blink, Barrier.
- Netcode Lab: dodge rig, net graph, blind playtest protocol.
- First pass of the noise-shader art style on the arena and the two champions.

**Exit:** ghost-hit and correction targets from [03 §1](03-netcode.md#1-measurable-targets) met; blind playtest testers rate dodge feel at 80 ms as "fair" ≥ 80% of the time; server < 1 ms per tick for 3v3.

### M1 slices (in order of netcode risk)

| # | Slice | Contents | Done when |
|---|---|---|---|
| 1 | **Collision & minion block** | D11 unit collision in `mftr-sim` (order-independent, no shoving, local detours around clumps); server-driven minion dummies (static clumps and patrolling waves); client collision proxies on T_input and the minion bubble (03a §5); Netcode Lab A/B of proxies on/off | Lab: collision-caused corrections > 20 u below 1 per player-minute at 80 ms |
| 2 | **Skillshots & the dodge rig** | Reliable events channel; cast windups; analytic linear skillshots with swept hits; display policy (enemy projectiles on T_input, own on Option B, predicted self-hits, spawn streak); dodge rig measuring ghost hits | Ghost-hit targets of 03 §1 met in the lab |
| 3 | **Arena, pathing & vision** | Vector arena (walls, brush), navmesh + funnel pathing, server-side vision grid and fog culling, projectile re-basing on vision entry | No hidden unit ever reaches a client (lab assertion) |
| 4 | **Champions & combat** | Two placeholder kits, basic attacks with windup, attack-move, delayed AoE, dash, hard-CC skillshot, Blink and Barrier, health and damage pipeline | Duel playable end to end |
| 5 | **Feel & look** | Telegraph grammar and D14 VFX, noise-shader art pass, blind-test harness (randomized hidden latency profiles, A/B toggles) | Blind playtest run |

### Slice 1 status (2026-10-05): ✅ done

- `mftr-sim`: order-independent unit collision against start-of-tick positions (D18), sliding, no shoving, stuck → detour around clumps, clicking into a clump stops at its edge. Minions (melee/caster/siege radii) with patrol brains.
- `mftr-client`: collision proxies on the input timeline, re-prediction on every snapshot near units, and the minion bubble render.
- Server scenario `minions` (the binary's default): 4 static clumps and 2 crossing patrol waves. The Godot client draws minions with their collision rings; **F2** toggles proxies for side-by-side feel.
- Unit test: with exact proxies, prediction is bit-exact through collisions.

**Netcode Lab, 1 player, 80 ms / 10 ms / 1%, 30 min:**

| | Corrections > 15 u per min | Mean visible correction | Visible jumps/min |
|---|---|---|---|
| empty arena (late-command baseline) | 0.60 | 0.01 u | 0 |
| minions, proxies off (naive) | 1.90 | 0.43 u | 0.80 |
| **minions, proxies on** | **0.87** (≈0.27 caused by minions) | **0.05 u** | **0** |

### Slice 2 status (2026-10-05): ✅ done

- `mftr-sim`: an exact integer timeline (`SimTime`, 1/1920 s, D21). Line skillshots have rooted windups at exact sub-tick instants and cooldowns. Analytic missiles use exact swept hits against units' motion, so the first enemy unit in the path takes it: minions body-block skillshots. Hard CC stun interrupts casts. Dodge-rig turrets aim directly or with lead. Their shots stun nobody (a hit shows the impact flash and counts in the playtest stats), since chained stuns made the next shots undodgeable during the first playtest.
- Protocol v4: a reliable, ordered events channel (cumulative ack, resend until acked); lossless cast, stun and cooldown own state; remote casting and stunned flags.
- `mftr-client`: own casts predicted (windup plus missile at once, Option B display). Enemy missiles are on `T_input` with predicted self-hits, enemy windups on `T_input`. Predicted interceptions by allies or minions are shown **unconfirmed** (dimmed, never hidden). The ghost/phantom measurement freezes what was shown and compares it with the server.
- Server scenario `dodge`: 4 turrets firing at the players. The Godot client draws missiles per D14 (slim core plus full-width sheath), windup aim lines and stun rings; **Q** casts.
- Validation: under fault injection (input margin forced negative), the detector does report ghost hits (2% at 200 ms), so the zeros below are real.

**Dodge rig, 6 scripted dodgers reacting to what their own client shows (0.25 s human reaction), 10 min:**

| Profile | Enemy missiles | Near-misses | Ghost hits (target) | Phantom hits |
|---|---|---|---|---|
| typical (60 ms / 5 / 0.5%) | 12,024 | 1,778 | **0 (0.00%)** (< 0.5%) | 8 |
| rough (120 ms / 20 / 2%) | 11,952 | 1,731 | **1 (0.06%)** (< 2%) | 9 |

Alone (no allies to intercept), 1 player, 1 hour: 0.05% ghost hits at 60 ms, 0.10% at 120 ms.

### Slice 3 status (2026-10-06): ✅ done

- `mftr-sim/map`: walls and brush as vector polygons, with the **arena** map (rock, long wall, L-wall, block, four brush patches, bounded edges) and the unbounded **open** plane. Deterministic grid A* (25 u cells, integer costs, fixed tie-breaks) plus string pulling gives any-angle waypoint paths with 35 u wall clearance, and goals inside walls snap to the nearest reachable point (D24).
- Movement: circle-vs-segment sweeps with sliding and rounded corners, in the same order-independent pass as unit collision. Units carry their path (lossless own state) and re-plan after detours or truncated paths. Unit tests: paths around walls never enter them, and prediction with the shared map stays bit-exact through walls, paths and collisions. A second golden hash covers the arena.
- `mftr-sim/vision` + server: per-team vision every tick (champions 1,200 u, minions 900 u; walls block; brush hides unless you share it; structures always visible, D25). Snapshots contain only visible units. Casts are sent only if the caster is visible. Enemy missiles are revealed when they enter vision, **re-based** to that point so the caster isn't leaked, and their end events go only to clients that saw them.
- Protocol v5: the welcome carries the map id; own state carries the path. The Godot client draws walls and brush from the same polygons.

**Fog audit** (Netcode Lab decodes every snapshot and checks it against the server's vision at that tick): minion arena, 10 players, 5 min at 80 ms: **530,920 unit-snapshots withheld, 0 leaked.** Also a server unit test for hiding behind a wall, in brush and out of range.

**Prediction unaffected by walls:** one player in the minion arena at 80 ms has 0.83 corrections > 15 u per minute (0.87 before walls). With 10 players it rises to ~6.9/min: champions bumping each other in the funnels the walls create, and enemies hidden in brush that can't be proxied (Q12).

**Open issues found:**
1. **Champion-vs-champion bumps** dominate corrections when many champions crowd together: ~4 per player-minute with 10 click-spamming bots in a 3,000 u arena. Their proxies can't anticipate the other player's next click. Options are recorded as Q12 in DECISIONS.
2. **Bandwidth** rose to ~23–27 KB/s per player with ~70 units, because every unit's full state is sent every tick. Path-coasting and baseline deltas (03b §6) come next, before the unit count grows.

### Slice 4 status (2026-10-06): ✅ done

- `mftr-sim/champion`: two original placeholder kits (D26). **Ember** (skillshot mage): Ember Lance (line, burst), Cinder Bloom (delayed AoE), Flicker (blink), Binding Sigil (hard-CC stun skillshot). **Vesper** (marksman): Longshot (line, poke), Shrapnel Charge (delayed AoE), Tumble (dash), Snare Net (hard-CC root skillshot). Utility spells: **Blink** (D) and **Barrier** (F). A unit test checks every dodge-intended ability against the D10 reaction budget at its class distance.
- `mftr-sim/world`: health, the 02 §5 damage pipeline (armor/MR mitigation, shields, death), respawns, stuns and roots. Ranged basic attacks: chase into range, rooted windup, a homing bolt, the attack timer; a new order during the windup cancels it with no damage (orb-walking, 02 §7). Attack-move picks the nearest visible enemy in range (D27). Delayed areas detonate at an exact instant against the units' motion. Dashes ignore units and slide on walls; blinks cross thin walls and never land inside one.
- Prediction (D28): own casts, attack windups and timers, dashes, blinks and Barrier are predicted bit-exactly (unit test with the whole kit against proxies). Damage, CC and deaths come from the server. Enemy telegraphs are drawn on `T_input`, so the detonation you see is the one the server judges.
- Protocol v6: Cast (6 slots), Attack and AttackMove commands; area, bolt, damage, death, respawn, blink, dash and shield events, filtered by fog (D29); vitals and status flags for other units; the welcome carries the champion and its home. A snapshot drops events to the next packet rather than exceed 1,200 bytes.
- Godot client: health and shield bars, the ability bar with cooldowns, area telegraphs that fill toward detonation, bolts, Barrier bubble, stun/root indicators, a hard-CC accent ring on stunning/rooting missiles, floating damage numbers, kill feed, death screen. Right-click an enemy to attack, A + left-click to attack-move, Q W E R D F to cast at the cursor, `--champion ember|vesper`.
- Server scenario `duel` (now the binary's default) and `mftr-tools bot --duel`: a scripted sparring partner over real UDP.

**Duel in the Netcode Lab** (DuelBots fighting with their whole kits and dodging what their own client shows, 10 min):

| | Kills (each side) | Visible correction (mean) | Corrections > 15 u per min | Ghost hits | Phantom hits | Server tick |
|---|---|---|---|---|---|---|
| 1v1, 80 ms / 10 ms / 1% | 22 / 17 | 0.33 u | 4.9 | **0 of 127** near-misses | 0 | 0.016 ms |
| 1v1, 120 ms / 20 ms / 2% | 22 / 15 | 0.46 u | 8.1 | **0 of 124** | 0 | 0.016 ms |
| 3v3, 80 ms | 17–32 per player | 0.50 u | 7.8 | **0 of 420** | 5 (1.2%) | **0.038 ms** (M1 target < 1 ms) |

Fog audit: 0 leaks. Downstream ~12–14 KB/s per player. The larger corrections have inherent causes: being stunned or rooted mid-move, dying, and chasing or bumping a champion whose next click can't be predicted (Q12). Missiles that resolve after the server already killed us (the missile passes a corpse) are counted as "died first", not as phantom hits.

**Exit check:** the duel is playable end to end in the lab (test `duel_is_playable_end_to_end`: both sides kill, die and respawn, corrections and ghost hits within the 03 §1 targets) and in the Godot client against a second client or `mftr-tools bot --duel`.

### Slice 5 status (2026-10-06): harness built, playtest pending

- **Blind-test harness** (03 §14, D30): `godot --path client -- --blind` runs a session of rounds (default 10 × 60 s) under hidden conditions: extra latency, jitter and loss added on top of the real link (none, 30, 60, 80 or 120 ms profiles), crossed with the A/B switches of 03a §12: own missiles **Option A vs. B** (D12) and the **minion bubble** on/off. Every profile appears with both missile options, in a seeded random order. The net graph is hidden; after each round the tester answers "did dodging feel fair?" and "how responsive (1–5)?". Each answer is appended to `blind_results.tsv` (in Godot's user data folder) with the condition and the client's own measurements for that round (RTT estimate, near-misses, ghost and phantom hits, corrections). `mftr-tools blind-report FILE...` summarizes any number of sessions per profile and per switch, and gives the M1 exit verdict (fair in ≥ 80% of rounds at 80 ms).
- **Telegraph grammar and D14 VFX** as shaders (all Compatibility-safe): linear skillshots have a rounded leading edge at the true hitbox front, a constant-width body with an always-visible edge sheath, a slim noisy core and a trail that fades *behind* the hitbox only. Hard-CC missiles carry moving chevrons in the shared accent color. Area telegraphs show a crisp outline from cast and a fill that reaches the edge exactly at detonation, then flash. Enemy missiles get a spawn streak from the caster's drawn hand (03a §7). Blink leaves a golden mark at its origin for 1.5 s and a burst where it lands (R01 §5).
- **Noise-shader art pass**: rock walls (world-space noise, strata, mossy tops), swaying brush, and champions with toon-banded light, rim light, object-space noise detail, a per-champion identity color and a team-accent band at the feet (05 §1, §4). Still no textures.

**Exit (blind playtest run):** needs human testers. The [playtest guide](../playtest.md) has the steps for testers and organizers: run it with `-- --blind`, collect the `blind_results.tsv` files and summarize them with `mftr-tools blind-report`. The transport decision left from M0 is D40, now implemented. The harness itself is verified end to end with `--blind-auto` (automatic answers) against a real server.

## M2 — ARAM ("a real game")
**Goal:** the smallest complete MOBA match.
- The Bridge map: minions, turrets, Gatehouse, Base, health relics.
- Gold, XP, levels 1–18, shop, ~25 items, death and respawn.
- **6 champions** covering archetypes: Mage, Marksman, Tank/Engage, Bruiser, Enchanter, Assassin (all original kits).
- Bots (basic), lobby, custom games, spectating, replays, reconnect.
- Self-host packaging: Docker compose, binaries, config docs.
- Size report and budgets enforced in CI.

**Exit:** 10 humans finish full matches on a community-hosted server with no desyncs or crashes; total download ≤ 60 MB; a 4-core VPS hosts 10 concurrent bot matches within budget.

### M2 slices (in order of dependency)

| # | Slice | Contents | Done when |
|---|---|---|---|
| 1 | **The Bridge & the match loop** | Single-lane map with per-map size; turrets, Gatehouse and Base with a destruction order; minion waves with lane AI, aggro and call-for-help; turret targeting priorities and ramping shots; melee attacks; fountain; health relics; win condition and match reset | A scripted push destroys every structure in order and ends the match (sim test); bot ARAM matches run in the Netcode Lab |
| 2 | **Economy & progression** | Gold (passive, last hits, kills/bounties, assists), XP sharing, levels 1–18 with stat growth, ability ranks and level-up commands, respawn timers by level | Lab bots level to 18 and the economy curve is reported |
| 3 | **Items & shop** | Ordered stat-modifier stack (02 §10), ~25 items with a few unique passives, shop while dead or in base, undo | Items change combat numbers exactly as 02 predicts (golden tests) |
| 4 | **Four more champions** | Tank/Engage, Bruiser, Enchanter, Assassin; new shapes: knock-ups and displacement, ally heals and shields, slows, targeted dashes, melee kits | All six kits pass the D10 linter; prediction parity through the new shapes |
| 5 | **Match flow** | Basic bots, lobby and custom games, ARAM all-random with rerolls and bench, reconnect, spectating, replays | 10-player bot matches finish; a replay re-simulates to the same hashes |
| 6 | **Packaging** | Docker compose, release binaries, config docs, size report and budgets in CI | A clean VPS runs a match from the docs alone |

### M2 slice 1 status (2026-10-06): ✅ done

- **The Bridge** (`mftr-sim/map`): 12,000 × 3,000 u, one straight lane from blue (west) to red (east) with cliffs, brush alcoves, two rocks and four health relics. It's point-symmetric, and the lane runs across the screen, so neither the layout nor the camera favors a side. Maps now carry their own size and a **layout**: lanes, wave and champion spawns, fountains, structures.
- **Structures and their order** (`mftr-sim/lane`, D31): per team an outer, inner and gatehouse turret, a Gatehouse (respawns after 5 min), two base turrets and the Base. A structure can only be hurt when every lower tier of its team is down; the client shows protected structures under a dome. Destroying a Base ends the match, and the server starts a new one 10 s later.
- **Waves and minion AI:** a wave of 3 melee and 3 casters every 30 s (a siege minion every third wave) walks its lane. Minions answer an enemy champion attacking an allied champion first, else keep a valid target, else take the closest minion, then structure, then champion. Melee attacks land at the end of the windup.
- **Turret AI** (01 §3): a champion attacking an allied champion in range first, then the current target, then siege > caster > melee minions, then champions. Consecutive shots on the same champion ramp +35% each; shots at minions take a share of max health.
- **Fountain and relics:** the fountain heals its team (predicted too, since it's map data) and burns enemies; relics heal 25% and return after 40 s. Skillshots and areas pass through structures (D32).
- Protocol v7: 7 unit kinds, protected flags, gameplay radius on the wire, heal and match-end events. The Godot client draws turrets, Gatehouses, Bases, relics, fountains and protected domes, plus structure health bars and a victory/defeat banner. Server: `--scenario aram`.

**Tests:** a pushing champion takes every red structure strictly in tier order and the match ends; turrets answer an attack on an allied champion and ramp up; relics and the fountain heal; waves meet and fight for 2.5 minutes with every structure standing. A third golden hash covers the lane match loop.

**Netcode Lab, ARAM 3v3 at 80 ms, 10 min:** 0 hard resets, 0 fog leaks, 0 ghost hits of 388 near-misses, mean visible correction 0.22 u, server tick 0.15 ms. Downstream was 27 KB/s per player, which would have put 5v5 over the 32 KB/s budget. Snapshot deltas (below) brought it to 8.7 KB/s. Bot matches don't end yet: the bots walk into turrets, and they have no levels or items until slices 2–3 and smarter bots until slice 5.

### Snapshot deltas (Q13, between M2 slices 1 and 2): ✅ done

Other units are now sent as deltas against the newest snapshot the client reconstructed, with **path coasting**: a unit walking its replicated path costs nothing until it turns, stops or changes (D33, protocol v8). Prediction quality is unchanged; this is pure bandwidth.

| Netcode Lab, 80 ms, 5 min | Before (KB/s down per player) | After |
|---|---|---|
| Duel 1v1 | ~11.6 | **4.7** |
| 10 players in the minion arena (~70 units) | ~25 | **6.4** |
| Dodge rig, 6 players | — | **6.5** |
| ARAM 3v3 on The Bridge | 24.6 | **8.7** |

A lossy-link lab test (120 ms, 2% loss) checks every reconstructed snapshot against what the server recorded for that client: bit-exact. The fog audit now checks everything each client can reconstruct, not just what one packet carries: still 0 leaks.

### M2 slice 2 status (2026-10-06): ✅ done

- **Levels 1–18** (D34): experience to the next level is 180 + 100 × level. Champion stats grow on the 02 §1 curve from per-champion growth values, and current health rises with max health on level-up. Respawn takes 6 s + 1.5 s per level.
- **Ability ranks:** a point per level, spent with **Ctrl + Q/W/E/R** (`LevelUp` command, predicted). Basic abilities go up to rank ⌈level / 2⌉ (max 5); the ultimate unlocks at 6 / 11 / 16. Each rank adds base damage and shortens the cooldown (per-ability data). Unlearned abilities can't be cast.
- **Gold:**
  - Passive income.
  - Last hits: 21 / 14 / 60 for melee / caster / siege minions.
  - Champion kills: 300 gold, up to +500 on a kill streak, down to 140 on a death streak. Champions who hurt the victim in the last 10 s split half of the kill value as assists. If a turret or minion finishes the kill, credit goes to the last champion who hurt the victim.
  - 150 gold to every champion on the team that destroys a turret.
- **Experience** is shared by enemy champions within 1,400 u of a death, +15% per extra sharer. Rewards go only to the client who earned them.
- **Match rules** come in the welcome (`Rules`: start level, start gold, passive gold, ranked), so prediction applies passive gold and rank gates too. Sandboxes keep every ability at rank 1 with no economy, so all M1 numbers and tests are unchanged. ARAM starts at level 3 with 1,400 gold and earns 4 g/s.
- Protocol v9. HUD: level, XP bar, gold, rank pips, a "+" on abilities that can be ranked, gold popups, and enemy champion levels next to their health bars. Bots spend their points (ultimate first).

**Netcode Lab, ARAM 3v3, 15 min:** bots reach levels 9–15 and 10–15k gold, with 0 ghost hits, 0 fog leaks and 0 hard resets. Gold piles up until the shop exists (slice 3).

### M2 slice 3 status (2026-10-06): ✅ done

- **26 items** (D35, `mftr-sim/items.rs`), all original:
  - Components: Long Knife, Spark Shard, Vital Crystal, Padded Vest, Warding Cloak, Quick Dagger, Boots, Focus Charm, Heavy Pick, Charged Wand.
  - Upgrades: Titan Belt, Leech Fang, Arc Bow, Chain Coat.
  - Boots upgrades: Swift, Battle and Sage Boots.
  - Legendaries: Inferno Diadem, Grand Grimoire (+35% AP), Crimson Fang, Heartstone, Bramble Plate, Wardstone Mantle, Arc Tempest (on-hit magic), Gale Saber, Lifeline Talisman (a shield when low).
- **Stat stack** (02 §10): level stats, then flat item bonuses, then percent bonuses, then caps. New stats: ability haste (Q W E R cooldowns × 100 / (100 + haste)), life steal on basic attacks, bonus attack speed (into the attack period, capped at 2.5/s), flat and percent move speed (soft-capped).
- **Shop:** six inventory slots in the progression state, so items survive death and prediction handles them like any other state. `Buy`, `Sell` and `Undo` commands are predicted. The shop works only in ranked matches, while dead or inside your fountain. Recipes use owned components and cost the difference. Selling refunds 70%, and the last 4 trades can be undone until you leave.
- Protocol v10 (4-bit command kinds). Godot client: a shop panel on **P** (grouped by tier, price after owned components, a stats line, click an inventory slot to sell, Undo) and an inventory strip next to the ability bar. Bots follow a build path per champion whenever they respawn.

**Tests:**
- 02 §10 golden case: flat AP before Grand Grimoire's +35%.
- Attack speed cap; boots don't stack.
- Recipe discounts.
- Fountain/death shop rule, refunds and undo.
- Exact damage per hit with AD items and Arc Tempest's on-hit magic.
- Life steal amounts; the attack period follows bonus attack speed; haste on cooldowns; Lifeline fires once.
- The Bridge golden hash now includes random purchases and undos.

**Netcode Lab, ARAM 3v3, 5 min:** bots hold 2–4 items each, with 0 ghost hits, 0 fog leaks and 0 hard resets on every profile. Corrections are in line with the previous build.

### M2 slice 4 status (2026-10-06): ✅ done

Four more placeholder champions (original kits, D36), so all six M2 archetypes exist:

| Champion | Role | Q | W | E | R |
|---|---|---|---|---|---|
| **Bastion** | Tank / engage (melee) | Grapple: pulling skillshot | Bulwark: self shield | Tremor: slowing nova | Upheaval: delayed knock-up area |
| **Rook** | Bruiser (melee) | Cleave: nova | Second Wind: missing-health heal | Lunge: slowing targeted dash | Shockwave: slowing skillshot |
| **Lumen** | Enchanter | Mending Light: ally heal | Aegis: ally shield | Lull: slowing skillshot | Binding Halo: delayed root area |
| **Shade** | Assassin (melee) | Shadow Step: lunge | Fan of Blades: slowing nova | Veil Step: dash that leaves a veil (hidden in its cloud, 01 §8) | Execution: lunge |

- **New shapes:** slows, knock-ups, pulls (forced movement), self-centered novas, area CC, ally heals and shields, and lunges (targeted dashes that strike on arrival). Melee champions reuse the minions' melee hits, now with on-hit items and life steal.
- **Rules:** point-and-click effects never carry hard CC (test-enforced), so every stun, root, knock-up and pull can be dodged. All hard-CC skillshots and areas pass the D10 reaction budget.
- Protocol v11: every CC kind on the wire, area CC, lunge strikes in the own state, slows in the own state and as a flag on others, and others' speed sent after slows (so coasting stays exact).
- Godot client: distinct silhouettes for all six, a cold-blue slow ring, gold rims on hard-CC areas. ARAM hands out the six in turn; bots use heals, shields, novas and lunges and have a build path each.

**Tests:**
- One test per new shape: pull distance and stun, knock-up area, slow speed and expiry, ally and self support targeting, lunge strike and no-target refusal, melee hits and novas.
- The D10 linter and the hard-CC classification check cover all six kits.
- Prediction stays bit-exact through every kit, including heals and shields on an ally.
- Every spec and CC kind round-trips the wire.
- The Bridge golden hash now runs a 3v3 with all six.

**Netcode Lab, ARAM 3v3 with all six, 5 min:** 0 ghost hits, 0 fog leaks and 0 hard resets on every profile. Being pulled, or lunging at a target known only from interpolated positions, adds corrections: largest correction 23 u with no added latency (it was 3.5 u). The lab's jump meter now ignores dashes, which it used to count as pops.

### M2 slice 5 status (2026-10-06): ✅ done

**Bots and replays** (D37), the slice's exit criteria:
- **Server bots** (`--bots N`): they follow their wave and siege structures when it's safe (minions tank the turret, or they outnumber the defenders by two). They fight enemy champions with their whole kit, heal and shield allies, fall back to relics or turret cover when low, shop their build path and spend points. They issue ordinary commands, so the replay records them like anyone else.
- **Replays** (`--replay FILE`, `mftr-tools replay FILE`): one match driver is shared by the server and the replayer. It records joins, leaves, commands and a hash every 10 s.
- **10-bot ARAM matches finish:** 9 seeds out of 9 within an hour (14–46 min), simulated in about 2 s each. Every replay re-simulates to the recorded hashes, a tampered command is detected, and a networked Netcode Lab session's recording re-simulates to the server's final hash.

**Match flow** (D38, protocol v12):
- **Champion select** (`--lobby`): ARAM all-random with 2 rerolls each and a team bench to swap with. Ready up or wait out the 60 s countdown; bots fill free slots, and a joining human replaces a bot.
- **Custom games:** server flags set the scenario, bots, player limit, champion select and replay recording.
- **Reconnect:** a session token in the Welcome. A dropped champion waits 60 s; the Godot client saves its token and takes the champion back after a restart.
- **Spectating** (`--spectate` on the client): full vision, no unit, Tab cycles through the champions to follow.
- Godot: a champion-select panel (teams, rerolls, ready, bench) and a spectator camera.

**Tests:** champion select rerolls, readies and starts with ten players; a real client session goes from champion select to playing over a lossy link, with a spectator alongside that sees both teams; reconnecting by token, from a new address, until the grace period ends; spectators see every unit and can't issue commands.

### M2 slice 6 status (2026-10-06): ✅ done (one check left)

- **[Hosting guide](../hosting.md):** Docker, Compose, the binary with a systemd unit, every option, replays, measured costs, troubleshooting.
- **Server image** (`Dockerfile`): distroless, non-root, 40 MB. **Compose** (`deploy/compose.yaml`): an ARAM server with champion select, bots and replay recording, plus a duel server. Tested here: the container serves a lab client, and its recorded replay re-simulates exactly.
- **Release workflow** (`.github/workflows/release.yml`, on `v*` tags): server and tools for Linux, Windows and macOS, the Godot client exported for all three (`scripts/package-client.sh`), a GitHub release, and the image on ghcr.io.
- **Size budgets in CI** (`mftr-tools size-report`, D39):

| Item | Size | Budget |
|---|---:|---:|
| Server binary | 0.79 MiB | 5 MiB |
| Tools binary | 1.13 MiB | 5 MiB (8 since 2026-12-24) |
| Godot extension | 3.46 MiB | 15 MiB |
| Client project (scripts, shaders) | 0.07 MiB | 20 MiB |
| Linux client download (export, compressed) | 26.6 MiB | 60 MiB |

- **Capacity:** one 10-player ARAM costs 0.18 ms per 33 ms tick (about 0.5% of one core) and about 105 KB/s upload. Ten concurrent matches fit on one core of a 4-core VPS many times over.

**Left for the M2 exit:** ~~the release workflow runs on GitHub for the first time with the first tag~~ (it has run on every tag since, through v0.18.2), and ten humans still need to finish a match on a community-hosted server.

### ARAM polish (2026-10-08): bots, turrets, the map and the controls
- **Bots** no longer sit out at low health: they take a safe relic, or keep fighting from behind
  their wave (the longest stretch out of the fight in a 10-minute bot match: 223 s → 15 s).
- **Turrets and fountain** (D53, proposed): ARAM's reference values (185 damage growing to 293,
  +50% per consecutive champion hit up to +150%); The Bridge's fountain doesn't heal.
- **Match end:** the client returns to champion select after long matches (16-bit sequences had
  wrapped), and a fanfare plays for victory and defeat.
- **The Bridge canted** (D54, proposed): the lane runs diagonally from blue at the bottom left to
  red at the top right, on a square map like the reference ARAM's; the minimap is square.
- **The Bridge dressed** (05 §3): castle-tower turrets with team roofs, a Gatehouse, a crystal
  shrine Base, a fountain platform, relic pads, rubble; forest on raised cliffs and past the map,
  rocks, tall grass in the brush, a cobbled road. Map props are a new pack kind (`prop`).
- **Controls and interface:** Esc → Settings (camera, minimap, rebindable keys; level-ups on
  Alt or Ctrl + Q/W/E/R or a click on the ability's +, the shop on G, Esc closes the shop); a
  free camera with edge scrolling, a lock and centering; the minimap; the fog of war drawn over
  the world; ability tooltips with scaling and the next rank's changes, generated from the sim.
- **0.9.x:** the reference ARAM's pacing (D55); a scoreboard and the Tab breakdown; an exact
  death recap; potions and the flask on 1–6; per-choice and golden augment rerolls; Stat Anvils
  (Mayhem); movable windows; item and augment tooltips; the gauntlet cursor; volume settings;
  portraits rendered from the models, champion select and a loading screen; item icons and
  build paths in the shop.
- **Visual polish** (05 §5–6): a framed HUD with generated ability icons and cooldown sweeps;
  one UI theme for every menu, a backdrop and logo, champion select as cards; sun shadows, a
  filmic grade, bloom, haze and drifting cloud shadows (Settings → Graphics); damage numbers
  that concern the player, names and CC icons over champions.

## M3 — ARAM: Mayhem
- Augment draft system with ~60 augments across tiers and archetypes (rule breakers, size, ability transformers, quests, spell replacements).
- Delivery transformers, batched projectile spawns, size scaling with honest hitboxes.
- Roster to ~10 champions.

**Exit:** Hyper + Multishot stress scenario stays within bandwidth and tick budgets; playtesters rate Mayhem "fun" (the most important metric we'll ever track).

### M3 slices (in order of dependency)
1. Augment framework and live draft (D43).
2. Delivery transformers (Multishot, Echo, wider shots) and batched missile spawns.
3. Size changes with honest hitboxes (Titan, Pebble, Unstable Experiment).
4. Augments to ~60: rule breakers, conditionals, quests, utility spell replacements.
5. Roster to ~10 champions.
6. Mayhem end to end: augment indicators, Hyper rules, the Hyper + Multishot stress scenario.

### M3 slice 1 status (2026-10-07): ✅ done
- `--scenario mayhem`: ARAM with augment drafts at levels 1, 7, 11 and 15 (three cards, one reroll each; Silver first, one Prismatic guaranteed). 23 augments so far: stat packages, AD↔AP conversions and percent bonuses through the stat stack.
- Picks and rerolls are predicted commands (offers are seeded per champion); bots and the lab's duel bots draft too. Lab: 4 clients over the MID link draft with no hard resets, and the recording re-simulates exactly (replays now end with a final state hash, so a check covers every simulated tick).
- Client: draft cards above the ability bar while play goes on; held augments listed above the inventory.

### M3 slice 2 status (2026-10-07): ✅ done
- Delivery transformers (D44): **Multishot** (three projectiles 15° apart, each enemy hit once per volley), **Echo** (repeat after 0.75 s at 40% power), **Broadside** (wider lines, larger areas). Abilities declare which they accept.
- Batched spawns: a volley is one event record on the wire (about 9 bytes per extra missile).
- Lab: a Multishot + Echo + Broadside champion casting over the MID link has every missile predicted at once, confirmed by the server, and no corrections. 26 augments.

### M3 slice 3 status (2026-10-07): ✅ done
- **Titan**, **Pebble** and **Unstable Experiment** (D45): the hitbox and the model change together; collision stays champion-sized. Tests: a skillshot 110 u beside a champion misses a normal hitbox and hits a Titan's; 80 u beside hits a normal one and misses a Pebble's; Pebble deals exactly 20% more to larger targets; Unstable re-rolls on every respawn (both forms come up).
- The client checks missile outcomes against its predicted hitbox; the lab Titan's hitbox grows on both ends with no corrections. 29 augments.

### M3 slice 4 status (2026-10-07): ✅ done
- **60 augments** (D46): 23 Silver, 20 Gold, 17 Prismatic. Conditionals (Executioner, First Strike, Last Stand, Spellcrit, Fundamentals), after-hit effects (Spellhunger, Spell Vamp, Thorns), rule breakers (Close Quarters, Sharpshooter, Spellblade, Reset), a quest (Champion of Chaos) and F replacements (Vault, Stormcall, Mend).
- Tests check each mechanic's numbers against an unaugmented baseline. The client shows Spellhunger stacks and quest progress next to the held augment.

### M3 slice 5 status (2026-10-07): ✅ done
Four more placeholder champions (original kits, D36), built from the existing shapes:

| Champion | Role | Q | W | E | R |
|---|---|---|---|---|---|
| **Quill** | Artillery mage | Arc Shot: long-range area | Static Field: slowing area | Recoil: dash | Starfall Lance: 2500 u skillshot |
| **Cairn** | Warden (melee) | Stone Lash: slowing skillshot | Shelter: ally shield | Rockfall: delayed root area | Monolith: delayed knock-up around itself |
| **Marrow** | Battlemage | Siphon: nova | Grasping Bones: rooting skillshot | Grave Pact: self heal | Ossuary: large slowing area |
| **Wren** | Skirmisher | Ricochet: quick poke | Caltrops: slowing area | Pounce: lunge | Hail of Arrows: slowing area |

- All four pass the D10 reaction budget and the hard-CC classification; prediction stays bit-exact through every kit. Bots play them with build paths of their own.
- The wire's champion field grows to 5 bits (room for 31). Godot client: a silhouette and identity color each; the menu and ARAM pick from all ten.

### M3 slice 6 status (2026-10-07): ✅ done
- **Hyper** (D47): `--scenario hyper` is Mayhem with +300 ability haste on Q, W and E and +50% attack speed.
- **Augment indicators:** every champion's augments show as tier-colored diamonds above its health bar; the client also shows Spellhunger stacks and quest progress.
- **Volley rule on the client:** the display predicts one hit on us per enemy volley, as the server rules. Before, Multishot made every missile of a volley look like a hit.

**Stress exit (Netcode Lab, release build, MID link, 10 clients under Hyper, every champion with Multishot + Echo + Broadside, 60 s):**

| Metric | Result | Budget |
|---|---|---|
| Download per client | 11.0 KB/s | 32 KB/s |
| Upload per client | 1.1 KB/s | — |
| Server tick (mean / max) | 0.18 ms / 1.6 ms | 3 ms |
| Enemy missiles judged | 1,635 | — |
| Ghost hits | 0 on seeds 1–3 | < 2% of near-misses |
| Phantom hits | 2–5% of near-misses (2% without Multishot) | — |
| Hard resets, fog leaks | 0, 0 | 0 |

The same check runs in CI as a 60 s lab test (40 s before The Bridge was canted, D54: the
diagonal lane changes how soon the fights start). **Left for the M3 exit:** playtesters rating Mayhem fun.

## A — Characters & Animation (parallel track)
Runs alongside M3/M4 and replaces the placeholder shapes with real champions ([10](10-characters-and-animation.md), [11](11-content-packs-and-mods.md)).

**Exit:** all ten champions ship their complete animation set as validated first-party packs. In a blind side-by-side at the gameplay camera, playtesters rate facing, attack crispness and readability no worse than the reference game.

### A slices (in order of dependency)
1. **Pipeline:** `art/` layout, the `mftr_blender` add-on (rig generator for `biped` v1, export, marker sidecar, review renders) and the shared library block-out (CC, `walk`, `cast_utility`, `attack_melee_alt`). Pack format v0 and the `mftr-pack` validator in CI.
2. **Sim contract (D52):** `facing` state and its wire field, action phases (`follow_through`, `hard_lock`, `windup_cancel`, `mobile`), the input buffer and the attack-variant counter. Unit tests plus a Netcode Lab check that cancelling and buffering survive prediction and reconciliation.
3. **Client runtime:** pack loading through gdext (no `ResourceLoader`), the AnimationTree layout, piecewise retiming from sim time, facing display, socket-spawned projectiles, impact flash, hover outline.
4. **Pilot: Vesper** (ranged), complete set, VFX and SFX, in game. Split in three: **A4a** the model and every clip, in game; **A4b** the VFX kit (05 §5) and her VFX; **A4c** the SFX pipeline (05 §7) and her sounds.
5. **Pilot: Rook** (melee, `biped_large`), complete set, VFX and SFX, in game.
6. **The other eight champions**, one slice each, against the definition of done in 10 §10.

### A slice 1 status (2026-10-07): ✅ done
- **Blender tools** (`tools/blender/mftr_blender`, a Blender 5.2 extension that also runs headless via `tools/blender/run.py`): the `biped` v1 rig generator (34 bones: 26 deforming, root, 2 props, 5 sockets; ≤ 64), the faceted template mesh, clip and marker helpers with an *aim* pose API (point a limb in character space, mirror-safe), deterministic export and the `.anims.ron` sidecar, and review renders. Everything in this slice was generated by Claude through the Blender Lab MCP server, driving the owner's running Blender.
- **Template mesh:** 3,248 triangles from lofted segments, each weighted rigidly to one bone (1 influence); vertex colors with height occlusion in alpha; all five material slots.
- **Export:** sampled at 30 fps, then keys within 0.1° / 0.5 mm of the interpolation dropped (2,750 → 1,574 keys for the library), channels that never leave rest dropped (889 of ~1,000), and identical accessors shared. No normals or UVs: shading is faceted from screen-space derivatives (D48). Library: 174 KB; rig: 104 KB. Two exports of the same `.blend` are byte-identical.
- **Shared library** (`art/library/biped`): block-outs of `walk` (140 u/s stride), `cast_utility` (upper body, `fire` 7), `attack_melee_alt` (`fire` 9), and the seven `cc_*` clips (`cc_airborne` with a `loop_in`/`loop_out` region; `cc_rooted` and `cc_forced_move` additive). Arm placements verified numerically (e.g. the cast's hand is 55 cm in front of the shoulder on `fire`). These are starting points for human polish (D49).
- **Review renders:** per clip, a contact sheet and a GIF from the R01 gameplay camera at its true 1080p pixel size, next to a ¾ close-up; the marker strip under each tile shows `fire`, loops, foot contacts and the playhead. All ten clips render headless in under a minute.
- **`mftr-pack`** (new crate): a strict JSON reader, the glTF subset reader (no images, textures, cameras, extensions or URIs; bounds-checked accessors; TRS nodes; cycle detection) and the validator: triangle, bone, influence, material and size caps; bone names and sockets; facing (+Z) and sides; ground contact; required clips (champion packs derive their ability clips from the kit in `mftr-sim`); markers (names, order, ranges, required per clip); `fire` against the sim's windup (±1 frame); no root motion; seamless loops; sidecar/model agreement. `mftr-tools pack validate FILE|DIR` runs it, CI runs it on `art/`, and 12 tests break real exports on purpose (each error is caught).

**Left for later:** re-exporting in CI to prove `export/` matches its `.blend` (needs Blender in CI); the fire-time check against champion data gets its first real use with the Vesper pilot (slice 4).

### A slice 2 status (2026-10-07): ✅ done (D52, protocol 16)
- **Facing** is sim state: a unit vector that snaps to the walking direction, the attack target (tracked through the windup) and the aim of casts, dashes and blinks. Exact for the own champion; a 10-bit angle (half-step error ≤ 0.18°) with the motion group for others.
- **Follow-through** (`Recovery`): after a line or area ability fires (200 ms; ultimates 350 ms, the first 150 ms a hard lock) and after a dash lands (80 ms). The caster stays put; a move, attack-move, stop or cast ends the soft part at once, an attack order waits for it, and a caster walking on skips it. Timings are `Ability::timing` defaults by effect kind *(start)*.
- **Input buffer:** a cast ordered during a windup, a dash or a hard lock starts the instant that ends (one slot; a newer order replaces it; hard CC clears it). Previously such casts were dropped.
- **Attack counter** (wrapping, 2 bits on the wire) picks the attack animation identically on every client; the follow-through state is a status flag. All of it is exposed to GDScript for slice 3.
- **Tests:** 9 sim tests (facing, holding and cutting the follow-through, walking on, the attack order waiting versus the move-cancel tech, buffering behind windups and dashes, the latest order winning, hard locks, stuns, the counter), a 10-bit facing round trip, and a Netcode Lab check: a scripted Vesper buffering, cancelling and hard-locking over the `mid` link for 45 s predicts with **0 corrections** in 1,331 reconciliations, and the server confirms every buffered cast.
- **Proxies:** a follow-through made a long-standing gap common: the server sent a heading for units that couldn't walk (an attack order waiting out a follow-through, but also stunned, rooted or winding-up units), so clients extrapolated them walking. It now sends none for them. In the Hyper + Multishot stress (seed 1) phantom hits went from 3–4 to **0**, at 690 enemy missiles, 10.4 KB/s down and 0.069 ms per tick.
- The golden state hashes changed (new state), recorded on Windows; CI checks Linux and macOS.

**Left for later:** recast `stages` (with the first champion that needs them); per-ability timing overrides (with the pilots).

### A slice 3 status (2026-10-07): ✅ done
- **Pose runtime in Rust** (`mftr-pack`: `pose`, `animator`): rig and clips from a validated pack, sampling (slerp), masked and additive blending, and the 10 §6 layer stack driven by sim state. Actions are retimed piecewise (windup progress → `[0, fire]`, follow-through → `[fire, end]`), so the release lands on the fire time at any attack speed. 8 tests on the committed library.
- **Packs load through gdext only:** `MftrModel.load` validates (`mftr_pack::load_file`), then builds the `Skeleton3D`, the skinned `ArrayMesh` (Godot winding, joints remapped parents-first, smooth normals for the outline hull) and the skin; `ResourceLoader` never sees pack bytes. `MftrAnimator` poses the skeleton each frame from `own_status()` / `remote_units()` (`anim_*` keys; the own champion's are exact predicted sim times).
- **Client:** champions wear the template (identity tint on cloth, team accent) until they ship their own models; **F3** toggles the placeholder shapes. Facing turns at 4,500 °/s, confirmed damage flashes the target white for ~3 frames, the enemy under the cursor gets a red outline, and projectile streaks leave from `socket_projectile`. The model shader is faceted (screen-space derivatives) with a three-band ramp. Our own champion's death now plays instead of the body vanishing.
- **Library** gains fallback `idle`, `run` (330 u/s stride) and `death` block-outs.
- **Checked in Godot 4.7.2** against a duel server: walking and running facing the path, casting, the hover outline and the enemy's red accent. `--zoom <factor>` brings the camera closer for such review captures.

**Left for later:** remote champions' death (dead units leave the snapshot); remote attack timing (the wire has none, so those clips play at their own rate); shipping packs inside exported builds (the client reads them from `art/` next to the project for now).

### A slice 4a status (2026-10-07): ✅ done (concept awaiting approval)
- **Heads** (`head.py`, shared by every model): a sculpted parametric skull (a V-shaped jaw, chin, cheekbones, a fuller back of the skull) with eyes (whites and pupils), brows, a nose, a mouth and ears, and hair that follows the skull from a hairline higher at the front than the nape; `short` (the template, which lost its headband) or `ponytail`. After the owner's review: the egg-shaped heads read as "an egg with two dots".
- **Vesper's model** (`art/champions/vesper`): a slim archer on `biped` v1 plus an `extra_cape` chain (3 bones) for her cloak; 3,280 triangles; a feminine hourglass build, auburn hair with bangs and a ponytail, her hood down (a cowl and a back drape), dusk-teal cloak, leather, accent bracers and fletching. Her 1.5 m recurve is part of the skinned mesh on her left hand, built in the rest frame the full draw turns into *vertical*, so it stands upright whenever she shoots.
- **Every clip** (10 §5): 22 of her own (idle, two fidgets, idle_ready, run, run_fast, two attacks, Q, W, the Tumble start/travel/land trio, R, recall, death, respawn, select and four emotes) plus the 10 shared ones copied in from the library. `mftr-tools pack validate` checks them all against her kit, each `fire` within a frame of her sim windup. Block-outs from `build.py` (a starting point, like the library).
- **Runtime:** the client loads a champion's own pack when it ships one (else the template). The animator gains the dash trio (`<slot>_start` → looping `_travel` → `_land`), `run_fast` above the midpoint of the two strides, `idle_ready` for 3 s after an action and idle fidgets after 8 s still; 3 new tests on her pack.
- **Checked in Godot** against a duel server: she faces her target and draws with the bow vertical.

**Left for later:** the owner's approval of her concept; polish (the block-outs' draw hand and run arms); emotes, recall and select have no in-game trigger yet.

### A slice 4b status (2026-10-07): ✅ done
- **The VFX kit** (05 §5.1):
  - nine kits: `flare`, `burst`, `ring`, `dust` and `trail`, plus the projectile styles `arrow`, `net`, `orb` and `lob`;
  - pixel-style particles in one MultiMesh, snapped to screen pixels by `pixel_vfx.gdshader`, stepped at 20 Hz through stepped colour ramps;
  - projectile styles fitted inside the gameplay body;
  - detonation rings sized from the area's radius.
- **Format:**
  - `<id>.vfx.ron` next to the model (11 §3.1), parsed and checked by `mftr-pack` (kits per phase, ramps, bounded knobs, caps);
  - loaded with the pack, and exposed to the client as `MftrModel.vfx()`.
- **Events:** the render state now carries each area's, missile's and bolt's owner, champion and action. The action is resolved by matching radius against the owner's kit, including augment widening; dashes use `MatchClient.dash_action()`. A champion's effects fall back to the library's `biped_library.vfx.ron`.
- **Vesper:**
  - gold arrows (flare, shaft and trail, spark burst);
  - a teal-white Longshot;
  - a lobbed Shrapnel Charge that sizzles, then detonates in shrapnel, a ring and smoke;
  - Tumble dust;
  - a spinning gold Snare Net.
- **Checked in Godot:** W, Q, E and R were checked against a duel server; the flare core and the smoke were toned down after the first captures.

**Left for later (A4b):**
- crit sparks and the impact flash's spark burst at `socket_chest` (10 §6), which need crit and target info in the render state;
- the allied-VFX opacity setting (05 §1.6);
- footstep dust from `foot_l`/`foot_r` markers;
- the basic-attack path was not captured on screen (no enemy came into range in the scripted duel).

### A slice 4c status (2026-10-07): ✅ done
- **SFX pipeline** (05 §7.1):
  - `mftr-tools sfx build` renders hand-written `sounds.ron` recipes with a layered synthesizer into deterministic Ogg Vorbis files and a generated `<id>.sfx.ron`.
  - The encoder is `vorbis_rs`, a tools-only dependency.
  - A test fails when a recipe changed without a rebuild.
- **Format** (11 §3.2):
  - `mftr-pack` checks bindings and caps, rejects stray files, and decodes every file with lewton (memory-safe; caps checked before allocation; trimmed to the stream's true end).
  - Packs load with their PCM, which `MftrModel.sounds()` hands to Godot as `AudioStreamWAV`.
- **Events:**
  - The animator reports footsteps (crossing `foot_l`/`foot_r`, not while dashing) and windup starts; `MftrAnimator.drive()` returns them.
  - Death and respawn come from the unit's `dead` edge.
  - Every VFX event also plays its sound, and a hard-CC hit or detonation adds the shared `cc.hard` accent.
- **Client:** `sfx.gd` has 24 positional voices with stealing, variants that don't repeat, and a listener above the camera's look point.
- **Sounds:**
  - The library has 14 in 83 KB: a generic cast, release, hits, explosion, dash and land, three footsteps, death, respawn, recall and the hard-CC accent.
  - Vesper has 17 in 84 KB (of her 550 KB budget):
    - a bow-draw creak, twangs and thunks;
    - Longshot's draw, release and crack;
    - a fuse, a toss and a rattling blast for Shrapnel Charge;
    - Tumble's whoosh and landing;
    - Snare Net's swing, throw and two-note "caught" jangle;
    - a whistle emote.
- **Checked in Godot** against a duel server, from the client log:
  - every sound fired on its event;
  - the bot fell back to the library;
  - footstep variants alternated;
  - the net's hit played with the hard-CC accent.

**Left for later:**
- the owner's listening review (an audition page goes with the PR);
- a volume setting and an SFX bus;
- crit sounds (no crit info in the render state yet);
- triggers for recall and emotes;
- sounds for a unit drawn without its model (F3): they come from the animator, so none play.

### A slice 5 status (2026-10-07): lane minions ✅ done
Minions as tiny hooded figures, distinct from champions at a glance (the owner's brief: faceless like a black mage, four kinds, team-colored).
- **Sim:** super minions (01 §4).
  - While a team has an enemy Gatehouse down, each of its waves brings one in front, until that Gatehouse respawns. This was stated before but not built.
  - Their numbers are in 01 §4.
- **Wire:** protocol 17. Remote units carry the minion kind in their static group: 2 bits, on minions only.
- **Art** (`art/minions/build.py`):
  - One block-out generator for four packs on the `biped` bones in a new chibi "minion" shape (`rig.use_shape`), 1,186–1,558 triangles each.
  - Each has a pointed hood and robe in the team color (`accent`), and a dark void for a face with two eyes glowing in the team color (`accent_glow`, a new slot).
  - **Melee:** sword and buckler.
  - **Caster:** a staff with a glowing orb; it throws spells from its free hand.
  - **Siege:** a gunner pushing a two-wheeled bronze cannon (extra bones for the carriage, a recoiling barrel and wheels that roll on the run).
  - **Super:** ×1.6 and armored, with a horned crown and a great maul.
  - Clips: idle, run, attack_1 (`fire` on the sim's windup, checked), death and an additive flinch.
- **Format:**
  - A `minion` pack kind with its own catalogue, triangle target (600–2,600), and fire check against `lane::minion_attack`.
  - `Loaded.kind` records which kind of pack it is.
- **Runtime:**
  - The animator plays `flinch` on a hit (minions flinch, champions don't, 10 §5.4) and, for minion packs, lets a swing play out after its windup instead of cutting it.
  - The client draws each minion with its kind's model in its team's color, and animates it like a champion.
  - A minion last seen at 0 health plays its death where it fell, then sinks away.
  - Release packages ship `art/minions/*/export`.
- **Checked in Godot** on an ARAM server: blue and red waves meet and fight, with the casters' bolts, the hit flash, and the siege cart in the third wave.

**Left for later:**
- the super minion's buff aura (01 §4);
- minion sounds and VFX (they use none yet);
- a super minion seen in a live match (it needs a Gatehouse down; covered by a sim test and the renders);
- instancing, if many waves get costly (every minion has its own skeleton today).

### A slice 6 status (2026-10-07): pilot Rook ✅ done (concept awaiting approval)
- **The owner's brief:** a grizzled veteran in iron and oxblood, with a stone-headed maul.
- **Rook's model** (`art/champions/rook/build.py`):
  - The `biped` bones in the new `large` shape (`biped_large`, 10 §7.1: ~2.05 m, broad and deep); 3,194 triangles.
  - Battered iron plate (breastplate, gorget, layered pauldrons, gauntlets, knee cops) over a quilted gambeson and an oxblood tabard. The team accent is on the sash, the tabard hems and the pauldron rims.
  - The shared head grows a `bald` style, a beard (full, with a braid, an iron bead and a moustache) and a scar.
  - The 1.4 m maul lies along the right hand bone, so every pose aims it exactly: on the shoulder, high in the windups, into the ground on the slams.
- **Every clip** (31): 22 of his own and 9 shared. Each `fire` was checked against his kit, and the pack validates clean.
- **Events** (10 §6):
  - The animator reports `fire` when an action passes its `fire` marker, even when a walking caster skips the follow-through. Melee blows, novas and heals (no projectile) get effects and sounds from it as `<action>.fire`, placed from the kit (`MatchClient.action_info`).
  - Instant casts (supports, shields) now emit `CastStarted` with `fire_at == at`, and the client pulses the animator so their clip and effects play. This covers Second Wind and any future support.
- **VFX and SFX:**
  - VFX: stone chips and dust where the maul lands, Cleave's ring on its true radius, gold motes for Second Wind, Lunge dust, a dusty Shockwave.
  - 13 sounds, 77 KB: swings, maul impacts, Cleave, chest thumps and a breath, the Lunge, and Shockwave's rise, boom, roll and crack.
- **Checked in Godot** against a duel server: the carry, Cleave's spin and slam, and Shockwave's slam on screen. The client log showed every effect and sound firing, including Second Wind's pulse.

**Left for later:**
- the owner's approval of his concept;
- polish of the block-out swings;
- the maul's head twisting about its haft between keys (the aim fixes the haft, not the roll).

### A slice 7 status (2026-10-07): Ember ✅ done (concept awaiting approval)
The first of the other eight champions (6 in the A list). Designed without an owner brief; `concept.md` is a draft.
- **Look:** a lean pyromancer on `biped` v1, 2,920 triangles.
  - A charcoal long coat with gold-trimmed edges, and coat tails on an `extra_coat` chain (2 bones).
  - A tall ember-orange collar flaring behind his head.
  - Glowing ember cuffs and a chest rune (`emissive`); the team accent on a sash and forearm bands.
  - Short dark hair and amber eyes.
- **Clips:** all 30, every `fire` checked against his kit. Flicker (a blink) plays as a pulse.
- **Effects and sounds:**
  - VFX: fireballs, a white-hot lance, Cinder Bloom's embers and ring, the Flicker flash, a spinning gold Binding Sigil.
  - 14 sounds, 75 KB.
- **Runtime:** blinks now announce themselves as instant casts too, so Flicker and the Blink utility spell animate and get their `fire` effects.
- **Checked in Godot** in an Ember mirror duel: his whole kit fired its effects and sounds (fireball, Bloom, Lance, both blinks, Sigil), with the Sigil's spinning frame on screen.

**Left for later:** the owner's approval of his concept; polish.

### A slice 8 status (2026-10-07): Bastion ✅ done (concept awaiting approval)
- **Look:** a stone guardian of rounded masonry, the widest silhouette on the roster (the `large` shape, ×1.08 and ×1.12 wider again); 2,596 triangles.
  - Boulder shoulders with moss, iron bands.
  - A slab shield on the left arm, and a chain grapple wound round the right fist down to a hook.
  - No face: a glowing rune visor in a rock head, and pale rune lines on the chest and forearms.
  - The team accent on a hanging banner, the shield emblem and the shoulder paint.
- **Clips:** all 29, every `fire` checked; Bulwark (instant) plays as an upper-body pulse.
- **Effects and sounds:**
  - VFX: stone chips, the chain, Bulwark's shimmer, Tremor's ring, Upheaval's eruption.
  - 13 sounds, 73 KB.
- **Checked in Godot:** the whole kit fired its effects and sounds, with Upheaval's eruption (and the hard-CC clang) on screen.

**Left for later:** the owner's approval of his concept; polish.

### A slice 9 status (2026-10-07): Lumen ✅ done (concept awaiting approval)
- **Look:** a serene light-priestess on `biped` v1, 2,566 triangles.
  - A floor-length ivory robe in two tiers with a gold hem, a capelet and bell sleeves.
  - A halo of twelve glowing gold segments floating behind her head.
  - The team-colored stole down her front.
  - Pale gold hair in a ponytail.
- **Clips:** all 30. Her heal and shield are instant, so they play as upper-body pulses.
- **Effects and sounds:**
  - VFX: gold motes, the heal and shield glows, Lull's lilac orb, Binding Halo's golden ring.
  - 9 bell-like sounds, 48 KB.
- **Checked in Godot:** the whole kit fired its effects and sounds, with Binding Halo's ring (and the hard-CC clang) on screen.

**Left for later:** the owner's approval of her concept; polish.

### A slice 10 status (2026-10-07): Shade ✅ done (concept awaiting approval)
- **Look:** a lithe shadow assassin on `biped` v1, 2,682 triangles.
  - Violet-black leathers.
  - A dark mask over his lower face.
  - A curved dagger in each hand, aimed per pose.
  - A team-colored scarf streaming behind him on an `extra_scarf` chain.
- **Clips:** all 35, including three dash sets (Shadow Step, Veil Step, Execution).
- **Runtime, several dashes:**
  - The animator keeps a start / travel / land set per dash slot.
  - Dashes and lunges now emit an instant `CastStarted`, so the client knows each unit's dash slot. Our own dash notes its slot at the key press.
  - Dash start and land effects use that slot's events.
- **Effects and sounds:**
  - VFX: slash glints, Veil Step smoke, Fan of Blades' ring of steel, strike bursts.
  - 10 sounds, 48 KB.
- **Checked in Godot:**
  - Fan of Blades, the Blink pulse, Veil Step (its own landing) and Shadow Step (its own start and strike) fired their effects and sounds.
  - Execution wasn't seen live: the bot kept out of its range.

**Left for later:** the owner's approval of his concept; polish.

### A slice 11 status (2026-10-07): Quill ✅ done (concept awaiting approval)
- **Look:** a stargazer scholar on `biped` v1, 3,266 triangles.
  - A long teal coat with brass buttons, team lapels and coat tails (`extra_coat`).
  - Brass goggles pushed up on her forehead.
  - A tall staff topped with a brass armillary sphere around a glowing star, aimed per pose.
- **Clips:** all 32, every `fire` checked (Starfall Lance's at 18).
- **Effects and sounds:**
  - VFX: starlight bolts, Arc Shot's lobbed star, Static Field's ring, Recoil dust, Starfall Lance.
  - 10 sounds, 55 KB.
- **Checked in Godot:** the whole kit fired its effects and sounds.

**Left for later:** the owner's approval of her concept; polish.

### A slice 12 status (2026-10-07): Cairn ✅ done (concept awaiting approval)
- **Look:** an antlered earth-warden on `biped` v1, 2,922 triangles.
  - Antlers rising from his brow; grey hair tied back; green paint down his cheeks.
  - A moss-green cloak (`extra_cloak`) over bark-brown leathers.
  - A staff topped with a small cairn of stacked stones and team ribbons, aimed per pose.
- **Clips:** all 29, every `fire` checked.
- **Effects and sounds:**
  - VFX: stone chips, Stone Lash's shards, Shelter's ward, Rockfall's stones and ring, Monolith's eruption.
  - 11 sounds, 55 KB.
- **Checked in Godot:** Shelter (instant), Stone Lash, Rockfall (its call, landing and root) and Monolith's strike fired their effects and sounds.

**Left for later:** the owner's approval of his concept; polish.

### A slice 13 status (2026-10-07): Marrow ✅ done (concept awaiting approval)
- **Look:** a bone-witch on `biped` v1, 2,644 triangles.
  - A crown of bone spikes; skull-capped pauldrons; a corset of bone ribs.
  - Ash-plum robes with a ragged skirt; a tattered shawl (`extra_cloak`).
  - Grave-green light at her wrists. She casts from bare hands.
- **Clips:** all 30, every `fire` checked.
- **Client fix:** areas are named by radius and delay. Before, Ossuary (300 u, delayed) played Siphon's (a 300 u nova) detonation.
- **Effects and sounds:**
  - VFX: grave-green bolts, Siphon's ring, Grasping Bones' shards, Grave Pact's rush, Ossuary's pit of bone.
  - 9 sounds, 48 KB.
- **Checked in Godot:** the whole kit fired its effects and sounds, Ossuary's detonation included.

**Left for later:** the owner's approval of her concept; polish.

### A slice 14 status (2026-10-07): Wren ✅ done (concept awaiting approval)
- **Look:** a feathered scout on `biped` v1, 3,076 triangles.
  - A peaked russet cap with a long team-colored feather.
  - A tan jerkin, an olive capelet (`extra_cape`), tall boots, and a quiver at her hip.
  - A hand crossbow, aimed per pose.
- **Clips:** all 32, including Pounce's start / travel / land set.
- **Effects and sounds:**
  - VFX: crossbow bolts, Ricochet, Caltrops' lob and scatter, Pounce's dust, Hail of Arrows' volley.
  - 11 sounds, 53 KB.
- **Checked in Godot:** the whole kit fired its effects and sounds, Pounce's start and landing included.

**Left for later:** the owner's approval of her concept; polish.

With A14 every champion in the roster has a model, clips, effects and sounds.

## M4 — Crossroads (full 5v5)
- 3-lane map, jungle camps, river, wyrms and Wyrm Soul, Elder, Mites, Siege Beast, Colossus.
- Claim (smite), wards and vision items, support item quest, turret plating.
- Blind and Draft pick with bans, roles.
- Roster to ~16–20 champions; item list to ~80.
- Bots that can play roles adequately.

**Exit:** full-length matches show the intended rhythm (laning → skirmish → teamfight) in telemetry from community playtests; late-game teamfight stays within performance targets on minimum spec.

### M4 slices (in order of dependency)
1. Crossroads and Classic rules: the 3-lane map, lane-by-lane structures, per-map wave pacing, `--scenario classic`, roads and river in the client, bots spread over the lanes.
2. Recall, turret plating (until 14:00), backdoor protection.
3. Jungle camps, Claim (smite), buff camps.
4. Vision: wards, the trinket sweeper, control wards.
5. Epic objectives: wyrms and Wyrm Soul, Elder, Mites, Siege Beast, Colossus.
6. Blind and Draft pick with bans and roles.
7. Items to ~80, the support item quest.
8. Role bots: laning, jungling, rotations.

### M4 slice 1 status (2026-10-09): ✅ done
- Maps can have several lanes: each lane has its own path per team, wave spawns and structures. Tiers 1–4 fall in order down their own lane; base turrets can be hurt once any Gatehouse is down, the Base once both base turrets are down too. A Gatehouse down empowers only its own lane's waves.
- **Crossroads** (`MapId::Crossroads`): 14,500 u square, blue's base bottom left, red's top right. Top, mid and bottom lanes, a river corner to corner, four jungle quadrants of diagonal blocks with paths between them, and brush. It is authored once (blue's top-side jungle) and laid out four ways, so it is symmetric across both diagonals. `mftr-tools map svg crossroads` draws the layout for review.
- **Classic rules** (`--scenario classic`, protocol 19): level 1, 500 gold, 2.04 gold/s, fountains that heal. Waves are paced per map: Crossroads' first wave comes at 1:05, then one every 30 s, with a siege minion every third wave (every second from 15:00, every wave from 25:00) and upgrades every 90 s. The Bridge keeps ARAM's pacing.
- Bots split over the lanes by rank (top, mid, bottom, bottom, mid). A 10-bot Classic match plays to a natural end (24:05 in the first run) and its replay re-simulates exactly.
- Client: roads down every lane and a shallow river that fords the roads, drawn by the ground shader from the map's polylines (The Bridge's road is unchanged). Jungle edges facing the camera get low props only, so trees never hide the paths. `--dump-terrain FILE` saves the minimap's render from above.
- For now, Classic's champion select is ARAM's all-random pick (Draft comes in slice 6).

### M4 slice 2 status (2026-10-09): ✅ done
- **Recall** (B, protocol 19): an 8 s channel to the fountain, predicted like any command.
  - Moving, attacking, casting, using an item, Stop, crowd control or any damage cancels it.
  - Others see a column of light in the team's color and hear the champion's `unit.recall` sound; the recaller gets a channel bar over the HUD.
  - Bots recall when low and no enemy champion is within 1,500 u; otherwise they walk home first.
- **Turret plating:** Crossroads' outer turrets carry 5 plates until 14:00. One breaks with each 20% of health lost, paying 125 gold split among the enemy champions near the turret. Plates show as segments and pips on the turret's health bar.
- **Backdoor protection:** on Crossroads, a structure takes a third of champions' damage while none of their minions are within 1,000 u.
- Both are map settings (`Layout::plating`, `Layout::backdoor`), so The Bridge plays as before; state hashes are unchanged for anything without plates or a recall.
- Bot matches on Crossroads end in 17–44 minutes, with replays exact.

### M4 slice 3 status (2026-10-09): ✅ done
- **The jungle** (`jungle.rs`):
  - Twelve camps on Crossroads, in clearings cut into the jungle blocks: the Azure Warden and Ember Brute buff camps, Thicket Hounds, Bog Toad, Ravenhawks and Stone Crawlers.
  - Camps spawn at 1:30 and respawn on timers (buffs 5:00, others 2:15).
  - Monsters are on a new **neutral team** (protocol 19: team takes 2 bits). A hit turns the whole camp on the attacker; it leashes 800 u from home and heals on the way back. Lane minions and turrets ignore monsters.
  - The killing blow takes the gold and experience. The Warden gives **Insight** (+20 ability haste) and the Brute **Cinder** (true-damage burn and a slow on basic attacks), each for 2:00; killing a buff holder takes the buff.
- **Claim:** an F spell chosen in the shop while in the fountain.
  - 600 true damage to the monster or enemy minion nearest the cursor, 900 after 5 big monsters, and a 100 heal on monsters.
  - The Tab breakdown shows each champion's F spell.
- **Bots:** each team's fifth bot jungles. It takes Claim, waits at a camp due within 25 s on its side, clears it (Claim finishes big monsters), and plays mid while its camps are down. In 3 seeds, each team's jungler killed 46–116 monsters a match.
- **Client:**
  - Placeholder monsters: a faceted body in the camp's colors with horns on the guardians, a gold ring and a gold health bar, shown as gold dots on the minimap.
  - A Claim glyph and tooltip, the F-spell switch in the shop, and Insight and Cinder timers above the health bar.
  - `--shot-goto X,Y` walks the champion for captures.
- **Performance:** wall edges are now indexed in 500 u buckets, so sight, clearance and walkability checks look only at nearby walls (results identical, golden hashes unchanged).
  - Crossroads builds in 49 ms instead of 145 ms.
  - The client's fog of war on Crossroads went from 12 to 104 fps once waves were out.
- **Not yet:** monster models, camp respawn timers on the minimap, monsters that scale with match time, and bots that gank or invade.

### M4 slice 4 status (2026-10-09): ✅ done
- **Wards** (`wards.rs`, Crossroads only):
  - **Stealth wards** come from the Warding Totem trinket (T): 2 charges, one back every 2:00. They last 90 s + 3 s a level, and enemies can't see them unless revealed.
  - **Control wards** are a 75-gold item placed at the cursor; they stay until destroyed and reveal and disable enemy stealth wards in their sight.
  - The **Sweeping Lens** (the other trinket) reveals and disables them around its champion for 6 s.
  - Wards give 900 u of vision; basic attacks destroy them in 3 or 4 hits, for 15 or 30 gold. Skillshots, minions and turrets ignore them.
  - A champion keeps 3 stealth and 1 control ward out at most.
- **Vision** (server): ward sources, reveal areas, and enemy stealth wards seen only where revealed. A disabled ward stops giving vision.
- **Wire** (still protocol 19): the unit kind takes 4 bits, units carry their ward kind, and the trinket state is in the own state. New extended commands: `UseTrinket`, `UseItemAt` and `ChooseTrinket`.
- **Bots** ward brush near them that no allied ward watches (about 100 wards a match).
- **Client:**
  - Ward bodies: a stake with an eye in the team's color, a pink crystal on control wards. Ward icons on the minimap.
  - A trinket slot on the HUD with charges and cooldown, the trinket switch in the shop, and a control-ward item icon.
  - The `--shot-ward` capture flag.
- **Not yet:** sweep and reveal visuals and ward timers on the minimap. The support item's wards came with the item overhaul (slice 7).
- Red won 4 of 5 seeds, on The Bridge as well as Crossroads: the bots' fixed champion split (blue gets the even-numbered champions) was the likely cause, not the map. Over 1,600 ARAM games on 2026-10-18, blue won 46–52%; the lean came from those seeds.

### M4 slice 5 status (2026-11-04): not started
Waits on E slice 5: the epic objectives stand in the official map's objective pits. No wyrms, Wyrm Soul, Elder, Mites, Siege Beast or Colossus in the sim yet.

### M4 slice 6 status (2026-11-04): not started
Classic's champion select is a free pick since S slice 3 (any champion no human teammate has, no rerolls), which is close to Blind pick. No Draft pick, bans or roles yet.

### M4 slice 7 status (2026-10-18): ✅ done by the item overhaul (D64)
- **75 items** ([18](18-items.md)): 5 starters, 12 components, 13 epics, 28 legendaries by class, 7 boots, 3 consumables; new stats (crit, penetration, omnivamp, tenacity and more), unique passives and ten actives on 1–6, none with hard CC (D36).
- **The support quest:** the Pilgrim's Ledger becomes the Astrolabe (stealth wards) at 400 quest gold and a lantern at 1,000. **Jungle hatchlings** (with Claim) grow up after 32 monsters and change Claim.
- **Art:** a model per item built from code (`art/items/build.py`), and icons rendered from them.
- **Balance** (18 §12): `mftr-tools items` and `botmatch --items`; against the old set, champion win rates narrowed from 22–92% to 27–80% and stalemates at 30 minutes dropped from 40% to 12%.
- The target was ~80; 75 is where the catalog landed.

### M4 slice 8 status (2026-10-18): mostly done by Bots v2 (D62)
Bots v2 (below) plays roles: a coach assigns lanes and the jungler, bots gank, rotate to sieges and defenses, ward by persona, and buy by role. **Not yet:** vision denial, and a check that the rhythm (laning → skirmish → teamfight) shows in telemetry, which is the M4 exit.

### Roster (2026-11-04): 10 of 16–20
Vesper, Rook, Ember, Bastion, Lumen, Shade, Quill, Cairn, Marrow, Wren. No champion added since A slice 14. Front-line kits are the next champion work (17 §15). **2026-11-07:** new champions wait for the champion creator (CR, D72); the ten are rebuilt in it as recipes (D68).

## E — Map editor (before M4 slice 5)
The map editor of [12](12-map-editor.md) (D56): the official 5v5 map is drawn with it, and
servers can host community maps. It comes before the epic objectives, which need the map's
objective pits.

### E slices (in order of dependency)
1. Map specs: the text format, building walls from lines (traced, smoothed, turned), validation, a spec for today's Crossroads, `mftr-tools map svg FILE`.
2. The editor: the canvas, every tool, validation shown live, files, the dev overlay.
3. Actual view: the built map with its scenery, in the editor.
4. Hosting maps: `--map FILE`, the spec sent to players as they join.
5. The official Classic map: the owner's exported map, built in.

### E slice 1 status (2026-10-10): ✅ done
- `mapspec.rs`: the text format, the builder and validation.
  - The builder turns lines into wavy-edged capsules on a 25 u grid and turns them onto red's half; ground cut off from the base becomes wall. Walls are traced per tile into simple polygons, then smoothed and simplified.
  - Validation checks lanes, connectivity, jungle size, camps, objective pairs and that nothing stands in a wall.
- Crossroads is now built from `maps/crossroads.mftrmap`, a starter layout after the reference 5v5 map's structure. `mftr-tools map svg FILE` renders any map file and prints its problems.
- Speed:
  - Collision sweeps and detours look only at nearby wall edges, walls keep bounding boxes, and A* reuses its bookkeeping (identical results).
  - A 30-minute Classic bot match simulates in 6.5 s.
  - Dev builds compile the sim optimized.

### E slice 2 status (2026-10-10): ✅ done
- **The editor** (main menu → Map editor, or `--map-editor`):
  - A canvas of blue's half with red's turned and shaded. Zoom, pan and fit.
  - Tools: lane, river, jungle path, tall grass, clearing, camp (each kind) and great objective (with its twin).
  - Select and move: line points, camps, clearings, objectives, and turrets along their lane. Width and radius sliders; Delete and Ctrl+Z.
  - Every change is rebuilt and checked by the game's own code (`MftrMaps`), so the canvas shows the walls the game will build, and the problems panel lists what still breaks the rules.
  - Files: new, open, save, save as, export (only without problems), and the built-in Crossroads as a starting point.
- **Reference image:** load any image to trace over, with opacity and corner handles to align it. `--dev-overlay FILE` opens the editor on it. The reference 5v5 render starts pre-aligned to the map square.
- `client/tests/map_editor_test.gd` runs the editor headless: drawing, placing, dragging, deleting, undo and the saved text.

### E slice 3 status (2026-10-10): ✅ done
- **Half-turn maps:** red's half is blue's turned half a turn about the center, not mirrored across the river. As in the reference 5v5 map, blue's top-side camps are red's bottom side.
  - Lanes pair down the river line: top with bottom, a middle lane with itself. Each runs on into its partner's turned half; the editor snaps paired ends together and a middle lane's end to the center, and validation checks they meet.
  - Each objective's pit now has its twin objective in the matching pit, instead of an empty mirror.
- **Actual view** (and `--editor-actual`, `--editor-angle` for captures): the editor shows the map as the game draws it, from straight above or from the game's camera angle, following the canvas's zoom and pan.
  - `map_view.gd` builds a map's world (ground, roads, river, cliffs, brush, scenery, fountains) for both a match and the editor, so they can't drift apart; prop loading moved there too.
  - Structures and camps stand on it.
- **Scenery** indexes its walls (bounding boxes, edges facing open ground in buckets, seams inside rock ignored): Crossroads' dressing builds in 180 ms instead of 2.3 s.

### E slice 4 status (2026-10-11): ✅ done
- **Hosting maps:** `mftr-server --scenario classic --map FILE` plays a map file from the editor. The server checks it at start and refuses one that breaks a rule, listing the problems. NixOS: `services.mftr.servers.<name>.map`.
- **Downloading** (protocol 20; message kinds are 3 bits now):
  - The welcome names a custom map by hash and length. The client asks for it piece by piece (`MapRequest` from byte N; the server answers each with a `MapChunk` of up to 900 bytes, about 30 requests a second).
  - It checks the hash and builds the map with the server's own code before joining. Snapshots wait meanwhile; nothing on the server tracks a download.
- **Replays** carry their custom map, so they still re-simulate.
- A netlab test hosts a custom map for 4 clients over the MID link: every client builds the server's walls, nobody hard-resets, and the replay re-simulates exactly. A real client joined a hosted map file.

### E slice 6 status (2026-10-13): ✅ done (ARAM maps)
- **Map kinds:** a spec is Classic or ARAM (`kind aram`). ARAM maps have one lane whose start is
  the base (fountain, Base, base turrets and wave spawn at The Bridge's distances along it, in
  a round court), no camps or great objectives, health relics (`relic`), a fountain that doesn't
  heal, ARAM pacing, no plating or wards; their own sizes (9,000, 10,607, 12,000).
  **Rocks** (`rock`, any kind) are small walls added as exact octagons.
- **The Bridge is a spec** (`maps/bridge.mftrmap`), drawn in its old lane coordinates: every
  test that places units by them still passes; its walls are traced now, so ARAM's golden hash
  changed (deliberately). ARAM bot matches still finish (14–27 minutes, replays exact).
- **No platform trigonometry** in map building: rocks and camp facing use constant tables (03 §17).
  A clippy rule now rejects the platform's transcendental functions in the sim, and a test pins
  Crossroads' and The Bridge's built geometry bit for bit on every CI platform.
- **Editor:** Kind beside Size, Rock and Health relic tools, The Bridge to open; ARAM bases,
  relics, rocks and fountain sizes drawn; the Actual view shows relics. `--editor-map` opens a
  map for captures. The headless test covers it (21 checks).
- **Hosting:** an ARAM map file adds ARAM, Mayhem and Hyper (as offered) on it; a real client
  joined a hosted bent ARAM map and played.

### E slice 5 status (2026-11-04): waiting on the owner's map
`maps/crossroads.mftrmap` is still the starter layout of E slice 1 (last changed 2026-10-10). The slice is to export the owner's map from the editor and build it in; M4 slice 5 waits on it.

## C — Champion art v2 (between S and M4 slice 5)

The owner's call: the first block-outs' models, animations and effects were the next worst gap.
Measured against the reference's Wukong (R05), the rules are [14](14-champion-art-direction.md)
(D59, Proposed).

### Status (2026-10-14): ✅ all ten rebuilt (awaiting the owner's review)
- **Tooling:** heroic proportions per champion (`rig.use_shape`: `shoulder`, `arm`, `hand`);
  curved and block parts (`mesh.path_part`, `box_part`); IK hands and feet, two-handed `grip`s,
  per-key easing and quaternion continuity (`clips`); IK-planted locomotion (`library.gait`);
  the shared champion generator (`mftr_blender.champion`: the detail pass, sculpted hands,
  24-sided heads).
- **Budget:** doubled to 5,000–8,000 triangles (cap 12,000); the ten land at 5,022–5,454.
- **Effects:** the kit gains `slash`, `flash`, `crack`, `pillar` and `shock`; every champion's
  effects are in its signature hue.
- **The roster:** Rook (a block on legs, crimson), Bastion (a crystal-crowned boulder, ice),
  Vesper (recurve and cloak, teal), Shade (a hunched blade, violet), Ember (a flame), Lumen (a
  wind-blown dress and a halo, sun gold), Quill (hat and orrery, indigo), Cairn (antlers and stone,
  emerald), Marrow (a hooded crone with a skull staff, magenta), Wren (crest and feathers, lime).
- **Checked:** a lineup in color and black silhouettes (every outline nameable), review sheets,
  and every champion in game at the gameplay camera; `pack validate` clean.
- **Cloth:** capes, scarves, coat tails and shawls follow through on their own: a rope
  simulation over each chain, baked into every clip (14 §3.5).
- **Next:** the owner's notes per champion; polish passes in Blender.

### The owner's first notes (2026-10-14): ✅ addressed (awaiting review)
- **Style in character** (14 §4.4): projectile shapes (`wave`, `shard`, `beam`, `bones`,
  `flame`, `bolt`, `grab`) and ground-indicator motifs (`telegraph`: cracks, rocks, frost,
  flames, bones, stars, arrows, sigil, shadow) in each champion's colors, team color kept on
  the edges; shockwaves moved onto the damage (`detonate`, `impact`); dashes leave a path
  (`travel`); new kits `rocks` and `rain`.
- **Fixes:** every champion's own `walk` (the staff no longer smacks the ground when a run
  stops); staffs fire from their heads (`champion.place_socket`).
- **Per champion:** Vesper's bow the right way round, held across her hips at rest, and drawn
  (the limbs bend, the string comes back); Ember's Q and W holds longer and a new idle;
  Bastion's grapple an open hand on a chain; Rook's Rupture a crimson wave; Lumen redesigned (a
  wind-blown dress, the staff two-handed, Lull a beam from the lantern); Shade's blades held
  forward, a lower sneak, a heavier Execution and longer Q and attack effects; Quill's Static
  Field strikes from its circle, Recoil a starlight glide, Starfall Lance a beam; Cairn's war
  paint, rockfall and cracks; Marrow redesigned (a hood that frames her face, a skull staff);
  Wren (a he) fires one-handed and canted, a braced Ricochet, a hail of arrows that keeps
  falling.
- **The sim follows (protocol 24):** Quill's Starfall Lance is a channel: an 0.85 s aim
  everyone sees at its full length and width, then 1.5 s of beam from the orrery striking the
  first enemy on it seven times (280 + 110% AP over the channel, +140 a rank), cut short by
  stuns, knock-ups, pulls or death. Wren's Hail of Arrows lands for 80 + 60% AD and a slow, then
  keeps falling for 2.5 s: five more strikes at a quarter of that each, re-slowing whoever
  stays. Bots cast the beam and step out of enemy areas (telegraphed or still raining) and off
  beam lines.
- **Still waiting:** Shade's R rebalance with the game-AI pass; Marrow's kit, on the owner's
  direction.

## P — Map, structure and minion art (after C)

The owner's call: the map, its structures and the minions next, measured against the reference
map's visual update (R06), with editor maps first-class and seasons planned for. The rules are
[15](15-map-art-direction.md) (D60, Proposed).

### Status (2026-10-14): ✅ built (awaiting the owner's review)
- **Budget:** ×1.5: minions 900–3,900 triangles (they land at 1,710–2,214), map props up to
  12,000 (cap 18,000; structures 2,450–3,624, rocks 228–450).
- **Ground:** one shader over grass, dirt, paving and water, from a ground control map baked in
  Rust from each map's walls, strokes and placements (19 ms for Crossroads in release), in the
  match and the editor's Actual view alike: plinths of paving under every structure, worn
  lanes, ragged river banks with foam, occlusion at every cliff's foot.
- **Cliffs and rocks:** stepped, mossy faces with ledges; tops of the ground's grass with a lip
  and the forest's gloom; boulders at the cliffs' feet leaning on the face, nothing over a drop;
  rocks rebuilt (several shapes, cut facets, moss caps).
- **Structures:** rebuilt in the paving's stone, team color in accents; each falls in stages
  (crystal shatter, parts tipping and dropping with gravity, dust and chips on impact) into its
  rubble; braziers burn and light the ground; the crystal lights its plinth.
- **Minions:** squatter (shorter legs and hood, wider body).
- **Light:** one wrapped-diffuse lighting model with a little bounce for ground, cliffs and
  props, a vignette, flickering ground lamps.
- **Life:** flowers, butterflies, lily pads, hopping frogs and jungle spores, from the control
  map, sparse.
- **Seasons:** summer, autumn and winter, as data; a map's season in its file and the editor; a
  player setting to override it; winter snow on props.
- **Checked:** captures at the gameplay camera on Crossroads and The Bridge, each season, a
  structure falling frame by frame, the editor's Actual view of an autumn map; `pack validate`
  clean; a season round-trip test.
- **Since:** winter's prop variants (snow-laden pines, a bare broadleaf, dry straw grass, bare
  shrubs in drifts); butterflies that scatter from units; darker cliff faces; Horde maps (one
  fountain) get the lane maps' ground, scenery and structure facing.
- **Later:** reeds; autumn variants.

## J — Jungle monsters (after P)

The owner's call: the camps were still placeholder spheres after the champions and the map got
real art. The rules are [16](16-jungle-monster-art.md) (D61, Proposed).

### Status (2026-10-15): ✅ all six camps built (awaiting the owner's review)
- **Packs:** `monster` packs for all nine monsters, validated against their sim kind (`fire` on
  the windup); the Warden and Brute on the biped bones, the beasts on the new `creature`
  archetype.
- **The camps:** the Azure Warden (a mossy monolith, an azure crystal heart and spires,
  orbiting runestones), the Ember Brute (charred, knuckle-walking, magma cracks), Thicket Hounds
  (bark-backed wolves; the alpha's bramble antlers), the Bog Toad (lily pad, glowing warts, a
  tongue and a spit), Ravenhawks (crested; wings that spread and beat; quills), Stone Crawlers
  (boulder shells, amber crystals, snapping claws). Each glows in its camp's color.
- **Horde mode:** its bosses (the Warden at wave 10, the Brute at 20) use the same models, scaled
  to their hitboxes, in their team's ring.
- **Checked:** lineups in color and black silhouettes beside Rook and a minion; the Warden, the
  toad, the ravenhawks and the hounds fought in matches at the gameplay camera; `pack validate`
  clean; a test that every sim monster has a pack that validates.

## S — One server, many matches (between E and M4 slice 5)
The server plays whatever its players ask for ([13](13-server-instances.md), D57): one process
on one port runs match instances of every full-match queue, created and stopped with their
players.

### S slices (in order of dependency)
1. Instances and queues: the hub routes connections to instances, players pick a queue
   (mode, map, Versus or Co-op), placement fills instances and creates new ones, empty ones
   stop; `--modes`, several `--map`s, `--max-matches`, `--replay DIR`. The client's queue
   picker.
2. Drops: a bot takes over a dropped player's champion and hands it back on reconnect.
3. Joining mid-match: a short champion select (Classic picks, ARAM deals), then taking over a
   bot with its experience and its gold plus a refund of its items. Classic's champion select
   becomes a pick.
4. Scale: instances step on worker threads; a load test of many matches with headless
   clients; NixOS hosts one server; measurements in 13 §8.
5. Pathfinding for scale: jump-point search instead of A* over every cell (D58), so a server
   can host many Classic matches.

### S slice 1 status (2026-10-10): ✅ done
- **The hub** (`mftr-server/src/hub.rs`): one process, one port. A hello without a queue gets
  the server's queues (protocol 21); a hello with one is placed in the queue's match with the
  most humans that has a seat in champion select, or in a new match (or told the server is
  busy at `--max-matches`). Returning players go back to the match holding their seat.
  Matches with no humans stop. Each match is a `ServerCore`, unchanged apart from Co-op seating
  (champion select puts every human on blue) and Versus seating (the team with fewer humans).
- **Hosting:** `mftr-server` with no options offers ARAM, Mayhem, Hyper and Classic, each
  Versus and Co-op; `--modes` narrows it, each `--map FILE` adds Classic on that map,
  `--replay DIR` records every match in its own file. `--scenario NAME` still runs one scenario
  (the sandboxes are development-only now). NixOS: one `services.mftr` service
  (`services.mftr.servers` is gone, with a message saying what replaces it); Docker and compose
  run one server.
- **Client:** a queue list after connecting (mode and map, Versus or Co-op, how many play
  each, the last pick highlighted), refreshed every 3 s; why the server turned you away (busy,
  nothing to watch, another version) on the connecting screen; `--queue N` picks one for
  scripted runs. `mftr-tools bot --queue classic-coop` for headless clients.
- **Checked:** hub tests (placement, filling, co-op, busy, stopping), a real server with six
  headless clients on two queues (each queue in its own match, both stopped when they left,
  both replays re-simulate exactly), and the real client picking a queue into champion select.

### S slice 2 status (2026-10-10): ✅ done
- **Drops:** in a match, a bot takes over a player whose connection goes silent (10 s), with
  their champion, items and gold. Their seat is held for the rest of the match: their client
  reconnects with its session token (from any address, up to 2 hours later) and the bot hands
  the champion back as it is. A match whose humans have all dropped stops 60 s after the last
  one did.
- **Leaving** (Esc → leave) hands the champion to a bot too, without holding the seat.
- The sandboxes keep their old rule: a dropped champion waits 60 s, then goes.

### S slice 3 status (2026-10-11): ✅ done
- **Joining a match in progress:** a match with a bot's seat free (not held for a dropped
  player, not being taken by another joiner) takes newcomers; the hub prefers the match with
  the most humans, so players end up together. The joiner gets a champion select of their own
  (`midgame`, 20 s): ARAM modes deal a champion the team doesn't have, with one reroll;
  Classic picks. Ready (or out of time), they take over the bot on the team with fewer humans
  (in Co-op, blue): the bot's champion leaves, theirs appears in the fountain (dead on the same
  timer if the bot was) at the bot's level and experience with every point unspent, its score
  and augments, and its gold plus the full price of its items.
- The takeover is a replay entry (`T tick player champion`) and re-simulates exactly.
- **Classic's champion select is a pick:** any champion no human teammate has (a bot teammate
  holding it trades); no rerolls. Champion select now says its mode and map (it said ARAM on
  The Bridge everywhere).
- Checked: core tests (an ARAM joiner rerolls, readies and takes over with the right level,
  gold and spot, and the replay matches; a Classic joiner picks), a hub test (a newcomer joins
  the match in progress instead of opening one), and the real client: Classic's picker, the
  mid-match champion select, and playing after the takeover (level 3, 3 points to spend,
  1,897 gold, respawning on the bot's timer).

### S slice 4 status (2026-10-11): ✅ done
- **Worker threads:** matches tick on one shared grid (so they're due together) and step on
  a pool of threads that live as long as the server (`--workers N`, default one per core). A
  hub test checks four matches stepped on threads end exactly as stepped in turn. Threads
  spawned per tick were barely faster: each new thread rebuilt pathfinding's scratch grid
  (megabytes) before its first search.
- **`mftr-tools loadtest`** runs many full matches in one hub with simulated players; 13 §8
  has the numbers. 32 ARAM matches (320 players) take 8.6 ms of each 33 ms tick on one thread,
  3.7 ms on eight; a match costs 0.8% of a core (ARAM) or 3.2% (Classic), about twice that
  with sockets and encryption on a real server, and 8.5 KB/s per player.
- **Found:** pathfinding is what a match costs, and Classic's (1.7 ms a path on Crossroads)
  makes the start of a test match hitch when ten clicks land in one tick. Next for scale.
- The server log reports tick time against the 33 ms budget instead of a share of a core.
- NixOS hosts one server (slice 1).

### S follow-up (2026-10-11): NixOS sandboxes and sides
- `--modes` entries can name one side: `aram-coop`, `classic-versus` (a mode alone offers both).
- NixOS: `services.mftr.sandboxes.<name>` runs the Duel Sandbox, the dodge rig and the other
  test grounds as hardened services of their own. Every server keeps its state in
  `/var/lib/mftr/<name>` (the main one in `server`), the layout the old per-mode services had,
  so a sandbox named like an old server keeps its key; `adoptKeyFrom` gives the main server an
  old server's key on its first start. The VM test plants an old-layout key and checks the
  main server adopts it, plus a duel sandbox with its own key.

### S slice 5 status (2026-10-11): ✅ done
- **Jump-point search** (D58) on the same 25 u grid: the same octile costs, no corner cutting
  and deterministic tie-breaks, so paths are as short as before (a different one among equally
  short ones). Sight and clearance tests visit only the edge buckets along a segment (and each
  edge is filed only in the buckets it crosses), and every blocked cell's nearest walkable cell
  is found when the map is built. Neither changes a result.
- **A path to a random point** (2,000 of them, `path_bench`): Crossroads 1.2 → 0.20 ms on
  average, worst 10 → 1.2 ms; The Bridge 0.27 → 0.07 ms, worst 3.0 → 0.4 ms. The search itself
  is 8× cheaper; paths are 0.03% shorter in all with fewer waypoints (truncated paths, over 12
  waypoints, 22 → 12 in 2,000).
- **Load test** (13 §8): a Classic match costs 0.7% of a core instead of 3.3%, and the tick
  where ten first clicks land together takes 12 ms instead of 80 ms; 32 Classic matches on
  eight workers take 2.9 ms of each 33 ms tick. ARAM: 0.3% instead of 0.8%.
- Checked: golden hashes for the arena and The Bridge regenerated on purpose (paths changed;
  the bucket changes alone left every hash as it was); a new test walks 150 random paths on
  Crossroads and checks every leg keeps its clearance; old and new paths drawn over
  Crossroads' walls match or are straighter; Classic bot matches still finish and replay
  exactly; the client plays a Classic match. A netlab check (every one of six players reaches
  level 5 in four minutes of ARAM) failed on one seed: before this change it failed on 3 seeds
  of 8 too, and the levels in all were the same, so it now asks for level 4 each and 5 on
  average.

## I — Inspecting units (after P and J)

The owner's call: hovering an ally lights the cursor up; that's an invitation, so clicking a
unit should show everything about it, the reference game's selected-unit panel with any
critical information it lacks.

### Status (2026-10-15): ✅ built
- **Protocol 25:** `Inspect { unit }` and its answer: whole stats, items, augments, Stat Anvils,
  and up to 16 effects with their time left, only for a unit the asker's team sees
  (`mftr-server/src/inspect.rs`), at most ten a second per connection.
- **The window** (01 §13): left-click any unit; portraits rendered from every unit's own model
  (minions, monsters and structures too, in their team's or camp's colors); stats with armor,
  magic resist and haste as percentages; items and augments with their tooltips; effects with
  live timers; a line on what non-champions do. Movable, remembered, Esc closes it.
- **Checked:** round-trip and visibility tests; captures of the window on ourselves, an enemy,
  a minion, a turret and a camp in a Classic match.

## B — Bots v2 (after I)

The owner's call: PvE is what the game launches on, so bots should play better than the
reference game's: more nuanced, more strategic, honest about what they know, and cheap enough
to keep many matches on a server ([17](17-bots.md), D62).

### Status (2026-10-16): ✅ built (awaiting the owner's review)
- **`mftr-bots`:** a team coach (tasks, roles, engage calls, sieges, defenses, ganks), an agent
  per bot (behaviors held by their task) and micro (timed last hits, trades, kiting, combos from
  a hit-probability model, dodging after a reaction delay, peel). Bots see only their team's
  vision and remember what they saw. The M2 bot stays as the `legacy` tier.
- **Four honest tiers** (Recruit, Veteran, Elite, Nightmare): the same gold and stats; they
  differ in reaction, aim, think rate, order budget and decisions. Co-op champion select votes
  the tier (the most votes wins, a tie the easier); `--bot-tier` (NixOS `botTier`) sets the
  default and the tier for Versus fill-ins and dropped players.
- **Pings** (protocol 26): eight kinds, Alt + click (smart) or Alt + drag (the wheel), on the
  ground and the minimap with sounds. Bots answer human calls and announce their own plans,
  rate-limited.
- **`mftr-tools botmatch`:** tier against tier on paired seeds, with CS, worth, damage, pings,
  time per mode and bot cost; `--trace` and `--trace-falls` for one bot's decisions.
- **Defense** (all tiers): every structure that can be hurt is a candidate, the most urgent
  first, one defense per bot; inner structures draw defenders from anywhere.
- **Nightmare's edges:** base defense with every bot, objective trades for outer turrets it
  can't hold, all-ins on targets whose escapes are down, counter-jungling when the enemy
  jungler is seen far away, lone ganks.
- **Measured** (40 games a pairing):

  | Matchup | ARAM | Classic |
  |---|---|---|
  | Veteran vs old bot | 33–4 | 37–3 |
  | Veteran vs Recruit | 27–4 | 37–3 |
  | Elite vs Veteran | 25–11 | 30–10 |
  | Nightmare vs Elite | 19–15 | 23–17 (50–30 over 80) |

  - Every tier clears the Horde campaign; the old bot fell at wave 19 on one of two seeds.
  - Bots cost about a tenth of the simulation in Classic (6–14 µs a tick against about 100 µs),
    worst tick under 0.5 ms.
  - Dodging by tier, Recruit to Nightmare: lines 0–94%, areas 17–100% (17 §12).
- **Not yet:** vision denial; ARAM edges for Nightmare (17 §12).
- **Personas and play like people's** (17 §13, after one recorded ARAM match, R07):
  - each bot rolls a persona (daredevil, carry, guardian, cautious, trickster, steady) that
    moves its risk, selfishness, warding and brush play;
  - ARAM bots hold the middle, back off a step rather than to the turret, take towers after won
    fights and shop when they die;
  - The Bridge's turrets stand farther apart, a relic sits each side of each outer turret, and
    it has brush (traced patches no longer vanish).
  - **Measured:** kills a minute 3.8–4.1 → 5.7–6.1 (the reference match: 6.6); time behind the
    own outer turret 37–40% → 29–33% (25%).
- **Builds by persona** (17 §14, 2026-10-18): each persona takes its class's legendaries in its
  own order, steady keeps the balanced path; item actives follow the persona too. A 1,600-game
  check: persona win rates within 4 points of the balanced builds, sides even (blue 46–52%).
  Vesper (87% → 71–77%), Stonewall Aegis and Kinship Locket retuned.
- **The front line** (17 §15, 2026-10-18): front-liners lose ARAM whatever bots do. Six ideas,
  each over 400 Elite mirrors, didn't move them; only champion numbers have. Kept: divers go for
  back-line carries, and Shade veils when focused or low. **Next:** front-line kits, a champion
  pass rather than a bot one.

## H — Horde (co-op survival, 2026-10-14)

[Mayhem: Horde](../horde.md): five champions against 20 waves on The Bridge, defending the blue
Base, with the Azure Warden at wave 10 and the Ember Brute at 20, then endless survival. Bots fill
empty seats. ✅ Built; every Bots v2 tier clears the campaign.

## U — Updates for testers (D66, 0.17.0–0.18.0)

Testers shouldn't have to watch GitHub, so the playtests the exits need can run on current builds.

### Status (2026-10-30): ✅ done
- **Release notices** (0.17.0): each release carries a `latest.json` signed with the release
  key; the client checks it at start and says *"MFTR x is out"*. A server on another protocol
  answers with a `RELEASE` packet, so the client can say which version it needs. CI moves a
  `release` branch to each published tag, and servers follow it.
- **Linux** (0.18.0): the notice links the release page and says to update through the package
  manager or the flake.
- **Windows updates itself** (0.18.0): **Update** downloads the archive, checks its SHA-256
  against the signed manifest, swaps the files in place (undoing every step if one fails) and
  restarts, rejoining the server that turned it away. macOS keeps a **Download** button.
- **Hosting:** the guide's Updating section; servers pick a fresh seed every start unless
  `--seed` is given (0.18.2).

## Playtest fixes and polish (0.16.0 on)
- **Shade's veil** (D65, 0.16.0): Veil Step leaves a cloud that hides Shade, 5 s since 0.18.2.
- **0.18.2:** ranking up while dead, the Gatehouse's collapse, bot Cairn's ult range, a stealth
  tint at the screen's edges while hidden, red edges when hurt (Graphics → "Damage at the
  edges"), Stormcall no longer holding its caster, and a fresh match seed every server start.
- **On main, after 0.18.2:** the start menu rolls a new meaning for MFTR at every start
  (`client/splashes.txt`).

## K — Shopkeepers (after U)

A shop you can see and click in each base ([19](19-shopkeepers.md), D67): a shopkeeper at a
stall beside the fountain, four of them to start, a random pair each match. New players find the
shop by looking, not by knowing the G key.

**Exit:** the four keepers and their stalls are in game in every season, clicking your own opens
the shop, and the owner approves them at the gameplay camera.

### K slices (in order of dependency)
1. **Concepts:** the four briefs, the lineup and the base view, for the owner's approval.
2. **Keepers:** models on the `biped` bones in their own shapes, the idle, three fidgets and the
   reactions, as `shopkeeper` packs.
3. **Stalls:** prop packs on paving plinths, each with its summer, autumn and winter dressing.
4. **In game:** placement from the map's data, the match's pair, click to open the shop, the
   reactions, the head turn; editor maps and Horde.
5. **Seasons by the calendar:** a "By the calendar" Season setting (the default), from the local
   date with a north/south choice; switching the season mid-match rebuilds the map's look.

### Status (2026-11-04): all five slices built, awaiting the owner's review in game
- **Slice 1, concepts (approved):** the briefs (`art/shopkeepers/<key>/concept.md`) for Goldwick
  (the rich merchant), Madame Rosette (the perfumer), Slink (the black marketeer) and Old Folio
  (the archivist); block-outs and review sheets (`concepts.py`); animated previews of the idle and
  fidgets on a quick rig (`previews.py`, `--reactions` for the five reactions, `--season`).
- **Slice 2, keepers:** `art/shopkeepers/build.py` puts each approved block-out, rounded off, on
  the `biped` bones placed at its joints, plus extras for what moves on its own, and keys the nine
  clips every frame from `motion.py` (the same motion the previews showed: IK arms, planted feet,
  springs). 3,640–4,184 triangles, 39–46 bones, 265–490 KB; kind `shopkeeper`, which the validator
  now knows (the ids, the clips, the 3,000–4,500 budget).
- **Slice 3, stalls:** `art/shopkeepers/stalls.py` builds `stall_<key>` (the stall on its plinth,
  1,900–5,400 triangles) and `stall_<key>_<summer|autumn|winter>` (its dressing) into
  `art/props`. A test checks every keeper and stall pack.
- **Slice 4, in game:** `client/scripts/shopkeepers.gd`. The stall stands where the reference
  game's shop does: on the platform's rim above the fountain and a little left, set into an
  alcove bent into the cliff, its keeper facing the platform; the pair comes from the
  scoreboard's champions (no wire change);
  left-clicking your own opens the shop (a coin-bag cursor over it), the enemy's has banter;
  greet, purchase, farewell, victory and defeat; fidgets every 8–15 s; your keeper turns its
  head to your champion; clips crossfade (`MftrAnimator.pose_mix`). Checked on Classic and ARAM.
  `--shopkeepers A[,B]` picks your base's keeper (and the enemy's); `--shopkeeper-tour` plays
  every clip in turn.
- **Winter accessories:** Goldwick's fur collar turned up, Rosette's earmuffs and muff, Slink's
  chunky knitted scarf, Folio's knitted cap and bobble, on `extra_winter` bones the client hides
  outside winter (keepers now 3,900–4,450 triangles).
- **Slice 5, seasons by the calendar:** Settings → Graphics → Season is "By the calendar" by
  default (old saves' "the map's own" default becomes it), with Hemisphere (north or south, its
  default from the locale); `Seasons.resolve` and `client/tests/seasons_test.gd`. Changing the
  season, or the calendar turning, redresses the map at once, mid-match: light, motes, ground,
  scenery, life, the structures' snow, the shops' dressing, the minimap. `--shot-season NAME`
  switches mid-capture.
- **Found on the way:** an awning over the keeper hides them from the gameplay camera, so keepers
  stand at the plinth's front and awnings cover only the goods (19 §2); the camera is the same
  for both teams, so "above and to the left" is one direction on screen for both bases, which
  keeps every keeper facing the camera; the cage on Slink's cart is behind him, so his third
  fidget peeks into his sack instead.

## V — Colorblind mode (after K)

Team colors are the ally/enemy rule (teal and red) on champions, minions, structures, shops,
health bars, the minimap and effects. A colorblind mode recolors all of them from one palette,
with presets for protanopia, deuteranopia and tritanopia, and checks that every place a team is
told by color also has a shape or a mark that says it.

## CR — Champion creator (next, ahead of the roster)

Players make their own champions, and the official roster is made the same way
([20](20-champion-creator.md), D68–D72): a build, a gender, a face and a body from sculpted
sliders and free sculpting, clothes from a catalog, painted by hand, a kit from a move library,
numbers within a priced budget, a name, and a **Test** button into a practice room. A champion
becomes a **recipe** (a few KB of choices) that a new crate, `mftr-forge`, builds into a model
and a kit at load. The first version supports the slim and heavy humanoid builds (both on
`biped`).

**Exit:** the ten official champions are recipes and the owner prefers them to the hand-made
ones; a new player makes a recognizable famous figure in under 20 minutes (playtest); a match of
ten customs loads and runs within 05 §8–9's budgets.

### CR slices (in order of dependency)
1. **Data-driven champions** (D73), in four steps:
   - **1a** champion files and the registry: the ten kits are `crates/mftr-sim/champions/<id>.ron`,
     read by the sim's own strict reader; `ChampionId` is a handle into a registry that any
     definition can join. Exit: every champion plays from data with the golden hashes unchanged.
   - **1b** recipes v0 in `mftr-pack`: a champion pack that is only a kit, validated, registered
     and playable from the command line (`--champion-file`).
   - **1c** per-champion code to data: the bots' archetype and shop logic, item build paths and
     the client's effect names come from the kit (a class and tags), not from a `match` on the
     ten. Until then a non-official champion borrows the closest official one's (`stand_in`).
   - **1d** customs on the wire: the match's roster travels in the Welcome (champion files and
     their hashes), the server pushes them, the host setting `champions = official | customs |
     both`, replays record the roster. Exit: a match with a custom champion, predicted exactly,
     replays to the same hashes.
2. **`mftr-forge`:** mesh, skeleton, colors and animation from a recipe; slim humanoid base
   meshes (both genders) and the first 20 sliders; base mesh, morph, part and move exports in the
   Blender add-on; the client draws forged champions.
3. **The creator shell:** the step flow, preview stage, save, load and presets; the build,
   gender, face and body editors; Test into the practice room (20 §10).
4. **Clothes:** the first ~60 parts, fitting, body masks, conflicts, cloth chains, budget meters.
5. **Paint:** palette-indexed paint images (D70), fill, brush, decals, the signature color.
6. **Moveset:** the humanoid move library from the ten kits (~50 moves), passives, resources,
   the VFX and SFX catalogs, tuning in the preview, runtime IK fix-ups.
7. **Balance:** the price table priced by hit probability, the random league, Auto-fit and caps
   (D71); the ten official recipes fit the budget.
8. **Heavy humanoid:** base meshes, sliders, parts and moves; Rook, Bastion and Cairn rebuilt.
9. **Free sculpting:** brushes, envelopes, sculpt bindings for parts.
10. **More builds**, one slice each: beast, serpentoid, spectre, machine.

### CR status (2026-11-07): designed
The design is [20](20-champion-creator.md). A parametric face pass on the ten champions (a
`Face` with jaw, cheekbone, brow, nose, eye and mouth knobs in `head.py`) was tried first and
dropped: procedural faces still looked programmer-made, and the creator's sculpted sliders
replace the shared head anyway.

### CR slice 1a status (2026-11-07): ✅ done
- **Champion files:** the ten kits are `crates/mftr-sim/champions/<id>.ron` (inside the crate, so
  the Nix build, which only sees `crates/`, embeds them), generated once from the old Rust
  constants and checked by a write → read round trip. Durations are whole milliseconds, numbers
  read with Rust's own parser, so every value is bit-identical.
- **The reader** (`mftr-sim/src/data.rs`): a strict, dependency-free (D15) reader and writer for
  the RON subset champion files use: unknown, duplicate and missing fields fail with their path
  (`abilities[2].effect.radius`), numbers must be finite and ≥ 0, durations ≤ 10 min, names 1–32
  bytes; input (64 KB), nesting and list lengths are capped first. Claim can't be a champion
  ability.
- **The registry:** `ChampionId` is a `u16` handle; the official ten keep ids 0–9 (named
  constants, so `ChampionId::Rook` still reads and matches), any other definition joins with
  `ChampionId::register` (the same definition gets the same id; 4,096 at most), and `Debug`
  prints names as before. Only official champions have a wire number until 1d.
- **Stand-ins:** the bots' archetypes and item build paths `match` on the ten; a non-official
  champion borrows the official one whose kit is closest in kind (`ChampionId::stand_in`) until
  1c makes them data.
- **Checks:** golden hashes unchanged; registry tests (a registered champion spawns and plays);
  reader strictness tests.

### CR slice 1b status (2026-11-07): ✅ done
- **Champion files** (`<id>.champion.ron`, `mftr_pack::champion`): read by the strict reader,
  then checked against `mftr_sim::limits` (20 §9.4): D10's reaction budget, D36 (hard CC only on
  dodgeable shapes, and hard-CC skillshots classed `HardCc`), D44 (transformers only on lines and
  areas), unique ability names, and *(start)* bounds on every number (stats and growth, attack,
  cooldowns and rank steps, windups, speeds, sizes, damage and ratios, CC, heals, shields,
  veils, pulses, beams). The official ten pass; the old per-kit tests became this check.
- **Tools:** `mftr-tools pack validate` takes champion files (and finds them in folders);
  `mftr-tools botmatch --champion-file FILE,... --team NAME,...` registers them first.
- **Example:** `art/champions/examples/grumble.champion.ron` (a troll brute: slam, roar, boulder,
  trample). In a 12-minute ARAM bot match he went 13/10/21 on a bruiser build borrowed from Rook,
  and the replay re-simulated with all 72 hashes matching.

### CR slice 1c status (2026-11-07): ✅ done
- **Classes:** every champion file names its `class` (01 §9's ten: Mage, Marksman, Tank,
  Bruiser, Enchanter, Assassin, Artillery, Warden, Battlemage, Skirmisher). The bots' archetype
  is the class, and item build paths are per class (the artillery mage shops like the mage, the
  warden like the tank). Those were the only places that branched on the ten; everything else
  (the bots' fight model, the client's effect names) already read the kit. `stand_in` is gone.
  Bot matches and golden hashes are unchanged.

### CR slice 1d status (2026-11-07): ✅ done (protocol 31)
- **Wire numbers** (`mftr_net::champions`): the official ten are 0–9 everywhere; a server's custom
  champions 10–30 in its roster's order. Each side maps them to its own registry ids (a
  process-wide table: a server sets it at start, a client once it has loaded the roster).
- **The roster handshake:** a server started with `--champion-file FILE...` answers any Hello
  whose `roster` hash isn't its own with `Roster` (each file's hash and length); the client fetches
  the files with `MapRequest` (now any file the server offers), checks them with the same reader
  and limits as `mftr-pack`, registers them and says hello again. Files fetched once are cached
  for the process. Drivers needed no change: while fetching, `hello_packet` sends the next
  request. Pre-join replies now carry their own packet sequence (the client dropped repeated
  sequence 0 as duplicates).
- **Host setting:** `--champions official|customs|both` (default `official`, `both` once files
  are given); champion select draws from the pool, and Classic's picks must come from it.
- **Replays** carry their champion files (`champion-begin` … `champion-end`, before the joins
  that name them) and read names with spaces.
- **Check:** `custom_champion_end_to_end` (netlab): over a lossy link a real client session
  fetches Grumble, goes through champion select, plays him predicted, and the server's replay
  re-simulates with every hash matching.

### CR slice 2 status (2026-11-07): ✅ done (block-out sliders)
- **The catalog:** `art/creator/humanoid_slim/` builds a base per gender
  (`mftr_blender.creator`): the template's lofted body as an undersuit (no armor, the team
  accent kept, limbs ×1.3 and torso ×1.1 for 14 §2.2's heroic proportions), sculpted hands, the
  shared head, and **23 sliders** as shape keys, each a `+` and a `-` extreme: head width, face
  length, jaw width, chin length and reach, cheekbones, hollow cheeks, brow ridge, nose length,
  reach, width and hook, mouth width, eye size, ear size and point; body bulk, belly, chest,
  hips, shoulders, muscle, neck. The extremes are **block-outs** (scripted grab-brush strokes and
  region scales, D49) for an artist to re-sculpt; the ids are the contract. Exported as packs of
  kind `base` (5,482 triangles, ~1 MB each with dense morph targets).
- **`mftr-pack`:** reads morph targets (positions only, ≤ 128, names from `targetNames`) and
  allows them only in `base` packs, whose targets must come in `<id>+`/`<id>-` pairs; bases get
  their own 2 MB budget. The exporter keeps morph targets for bases.
- **`mftr-forge`** (new crate): reads a champion file's `looks` (build, gender, `shape` slider
  values, `proportions`, `skin` tone; strict, through the sim's reader, whose value API is now
  public), blends the base's morph targets, scales the skeleton (limbs and spine stretch toward
  their child, head and hands scale whole, height scales all; the pelvis lifts so longer legs
  stand on the ground; the mesh rides its bones), recolors skin from 16 tones, and attaches the
  shared clip library (translation tracks scaled with the body). The result is an ordinary
  `Loaded` pack. Deterministic; 7 tests.
- **The client:** `--champion-file FILE` registers a champion file locally (the creator will
  too); champion files from a server's roster are remembered by name; a champion without its
  own pack is forged from its file's looks (`MftrModel.forge`), else the template. Grumble now
  has looks (troll green, a heavy brow and jaw, pointed ears, a belly, long arms, big hands) and
  stands beside Rook in `--lineup`.
- **Next for the bases:** an artist pass on the sliders; the heavy humanoid build (CR8).

### CR slice 3 status (2026-11-07): ✅ done (the shell)
- **The screen** (`client/scripts/creator.gd`, from the start menu's *Champion creator* or
  `--creator`): the nine steps down the left (those not built yet dimmed and saying which slice
  brings them), a live 3D preview in the middle (drag or Q/E turns it, the wheel zooms; face steps
  frame the head from its own bone, others the whole body), the step's controls on the right.
  Build and gender; the face's and body's sliders; the six proportions; 16 skin tones; the kit
  (an official champion's, borrowed whole until the moveset step, CR6); the name. Randomize (gentle,
  sometimes bold), Reset shape, New, Load, Save (Ctrl+S), and what still stops a save.
- **`MftrCreator`** (Rust, `mftr-gdext`): the champion being made, a `mftr_forge::recipe::Recipe`
  (name, kit, looks), written to and read from a champion file with the kit's numbers and its
  `looks`; saving registers it, so it can be played at once. Previews are forged on change
  (60 ms after the last slider move).
- **Test** (20 §10): saves, then starts a **practice server in the client's own process**
  (`mftr_server::local::LocalServer`: a free port on 127.0.0.1, a fresh key pinned in the address)
  running the Duel Sandbox with one bot and the champion file, and joins it as that champion. Esc
  leaves, stops the server and reopens the creator on the same file. The damage meter and dummies
  of 20 §10 come later.
- **Files:** champions save to `user://champions/<name>.champion.ron`; `--creator-load FILE` and
  `--creator-step NAME` open the screen on them (for screenshots).

### CR slice 4 status (2026-11-07): ✅ done (33 block-out parts)
- **The parts** (`mftr_blender.parts`): 33 to start, in 12 slots: hair (short, ponytail,
  topknot, crest), head (hood, helmet, wide hat, circlet, horns), face (mask, goggles), torso
  (tunic, robe, breastplate, long coat), shoulders (pauldrons, mantle, fur collar), arms
  (bracers, gauntlets), waist (belt and pouch, strip skirt), legs (greaves), feet (tall boots),
  back (cape, quiver), weapon (sword, staff, maul, dagger), offhand (shield, bow, orb). Each is
  its own skinned mesh (`part.<slot>.<id>`) in its base's export, built on the base's bones and
  head (hair and head shells come from the head's own surface), and **carries the body's sliders**
  (shape keys transferred from the three nearest body vertices), so a helmet widens with the
  head. Block-outs (D49) in neutral colors. `<base>.parts.ron` lists each part's slot, name, the
  body bones it hides and whether it shows the team accent.
- **The validator:** a base's parts are a catalog, not worn at once, so its triangle target is
  the body's; it may have several skinned meshes on its one skin.
- **The forge:** a recipe's `looks.outfit` names the parts worn, one per slot. The forge keeps
  the body and those parts, drops the rest of the catalog, hides the body's triangles under the
  parts that cover them (a breastplate's undersuit), refuses an outfit that covers the team accent
  without showing it (20 §7.2) or that passes the 12,000-triangle cap.
- **The creator:** the Clothes step (a picker per slot, each part's triangles) and a triangle
  meter under the preview. Grumble wears a fur collar, a strip skirt, bracers, boots and a maul.
- **Left for later:** cloth chains on capes and coats (14 §3.5), and weapons held in a grip
  (they hang at the rest pose until the moveset's clips hold them, CR6).

### CR slice 5a status (2026-11-07): ✅ done (fill painting; brush and decals are 5b)
- **Regions:** the body and every part are made of a few flat colors (a tunic's cloth, its
  sash); each distinct color outside skin, the team accent and what glows is a paint region,
  numbered in the order it first appears (`mftr_forge::paint`).
- **Fills:** `looks.paint` lists `(target, region, color)`: `"body"` or a worn part's id, the
  region, an index in the shared **64-color palette** (D70: eight families of eight, dark enough
  for the arena's sun, metals included). The forge fills the region keeping each vertex's
  occlusion; fills on parts taken off go with them.
- **The signature hue** (`looks.signature`, 0–359°, 14 §4): what glows takes it, keeping its
  brightness; effects take it in CR6.
- **The creator:** the Paint step: pick the body or a worn part, its region swatches, the palette,
  the signature hue, Clear paint.
- **CR5b, left:** brush strokes and decals need paint images (D70): UVs on bases and parts through
  the exporter, the reader and the forge, a paint image per part in the recipe, and the shader
  sampling it.

### CR slice 6 status (2026-11-07): ✅ done (the move library from the ten kits)
- **The move library** (`mftr_forge::moves`): the ten champions' attacks and abilities, **50
  moves** (`rook.attack`, `ember.q` …). A move brings its animation clips, its effects and sounds
  (from its champion's pack, loaded with the catalog), the shape and numbers of its ability, and
  the weapon class it is animated with (bow, heavy, blades, staff, crossbow, unarmed).
- **Rules:** attacks go on the attack; abilities on any of Q W E R, but ultimates only on R and R
  only takes ultimates (their numbers are an ultimate's).
- **The recipe:** `looks.moves` (`attack`, `q` … `r`); the forge takes each slot's clips renamed
  for it (`ember.w` on Q plays as `q`; a dash's `_start`/`_travel`/`_land` set follows), the
  **stance** (idle, run, walk, death, recall, emotes, fidgets) from the attack's champion, the
  library's CC poses and utility casts for the rest. Effects are renamed the same way and
  **recolored in the signature hue** (colored ramp entries take its hue; whites and greys stay);
  sounds follow their moves.
- **The creator:** the Moveset step: a picker per slot (the moves that fit it) and "take a whole
  kit". Picking a move copies its numbers into the kit (the attack's spec and class, or the
  ability), for the balance step to tune; picking an attack equips the weapon its clips hold.
- **Weapons in a grip:** the catalog's sword, staff, maul and dagger are now laid along the hand
  like the official weapons, so a move's clips aim them as they aim the original's. Grumble leans
  on his maul at rest and swings it like Rook.
- **Next:** more moves made for the creator (not only the ten kits'), and per-move tuning of the
  speed curve in the preview (20 §8.4).

### CR slice 7 status (2026-11-07): ✅ built (the price model is a first fit)
- **The price** (`mftr_sim::balance`, D71): a kit is priced by what it's expected to do at a
  mid-game reference (level 9, basic abilities rank 3, ultimates rank 2, typical item stats):
  durability (effective health), the basic attack's damage per second, move speed, and each
  ability's damage, crowd control, mobility and protection **per second of cooldown, times the
  chance it lands** (a deterministic version of the bots' model, D62: a skillshot at 70% of its
  range against an average champion reacting in 0.25 s; point-and-click always lands; novas need
  the target close). The weights are a least-squares fit pulling the official ten toward 100,
  regularized toward hand-set ones: they land at 96–108 (Quill 80).
- **The budget:** 100 points, refused over 110 (10%), wherever a champion file is checked
  (`mftr-pack`, the server's custom champions, the client's roster). Auto-fit scales power down,
  cooldowns up and the body a little until it fits.
- **The creator:** the Balance step: the price and its parts, a power and a cooldown knob per
  slot (against the move's own numbers), health, armor, magic resist and move speed (against the
  stance champion's), Auto-fit. A patchwork kit usually starts over budget; picking an attack now
  brings its champion's body stats too.
- **The random league** (`mftr-tools league --champions N --matches M --minutes T`): random legal
  champions (random moves, random tuning, fitted to the budget) in ARAM bot matches with random
  lineups; each one's price and win rate (decided matches only), and how each part of the price
  correlates with winning (positive: priced too cheap). The first runs are too small to refit
  the weights from; the refit is the next step.
- **The first league** (20 random champions, 40 ARAM matches of up to 40 min, all decided):
  win rates spread 23–82% on 13–25 games each, which is mostly noise at that size (±11%), and 6
  of 20 inside 45–55%. Two signs held across both runs: mobility priced too dear (r −0.31,
  −0.40) and protection too cheap (+0.34, +0.24), so mobility went from 0.062 to 0.052 points
  and protection from 0.34 to 0.38 (the official ten still price 80–107). Speed and control
  flipped between runs and were left. **Next:** a league of a few hundred matches (an overnight
  run) before any further refit; bots that use dashes better may move mobility back.
- **The long league** (2026-11-08: 24 champions with passives and resources, 160 ARAM matches,
  148 decided, about 62 games each, ±6%): win rates 24–69%, 5 of 24 inside 45–55%. The basic
  attack was priced too cheap again (r +0.31, as in the first run), so its weight went from 0.19
  to 0.21 (the ten now price 81–110); speed (+0.43) and protection (−0.12) flipped sign between
  runs and were left. **The 45–55% target isn't met.** The spread is wider than the noise, so
  what decides these matches isn't all in the price: likely the bots (they play every kit with
  one fight model, D62, and don't use costs or passives on purpose), and combinations the price
  adds up but play multiplies (heals with shields, CC chains). Next: per-move bot hints, and a
  league per build and per resource to find which parts the price misses.
- **Fair leagues and a regression refit** (2026-11-08): league champions are now fitted *to* the
  budget from either side (`balance::fit_to`; before, Auto-fit only came down, and cheap ones
  of 74–83 points won 61–69%), bots ask `Unit::can_cast` (costs included; they had kept
  planning casts they couldn't pay), and `mftr-tools league --log` + `tools/league_fit.py` fit a
  logistic regression of the winner on the two teams' price parts. Three logged leagues of 200
  matches (about 80 games a champion: ±5.6 points of noise each):

  | League | Weights | RMS from 50% | Inside 45–55% |
  |---|---|---|---|
  | 1 | before | 16.9 | 7 of 24 |
  | 2 | refit 1 (damage up, durability and attack down) | 12.7 | 8 of 24 |
  | 3 | refit 2 (a half step back on damage, protection) | 13.8 | 8 of 24 |

  The spread came down from 17 to about 13 points and stopped there. **The 45–55% target is
  still not met** (noise alone would leave about two thirds inside it). The regression's
  verdicts flip between leagues (the attack: too dear, too dear, then too cheap), so the seven
  summed parts can't say what decides these matches: single moves and how they combine (the
  league's best, 87%, paired two blinks with Shade's veil, which bots can't see through), and
  how one bot fight model (D62) plays them. **Next:** a per-move adjustment fitted from many
  logged leagues (each move's indicator on each team, a few hundred matches per round), and
  bots that use veils, blinks and costs as a player would. Weights now: durability 0.0185,
  attack 0.161, speed 0.358, damage 0.292, control 122, mobility 0.0595, protection 0.406; the
  official ten price 79–110, mean 100.
- **Why no price meets the target in bot leagues** (2026-11-08, four more experiments):
  1. **Per-move pricing doesn't generalize:** a per-move model fitted on two leagues predicts
     the third *worse* than a coin flip (held-out log-loss 0.80 against 0.693) at every
     strength of regularization but the one that zeroes it (`tools/league_moves.py` now runs
     this check first and refuses to suggest a table that fails it).
  2. **Yet champions' strength is real:** the same 24 champions replayed in fresh matches
     (`--match-seed`) repeat their win rates, r = 0.85; 12.5 points of the spread repeat.
  3. **A bug found and fixed:** some kits can't reach the budget inside the limits, and
     `fit_to` left them off it (one at 114.6 points won 87%); the league now draws such kits
     again, so every champion prices 98–100.
  4. **Calibration by simulation (`--calibrate N`) doesn't converge:** tuning each champion's
     power to its measured win rate (up to −25%/+30% a round, three rounds) left the spread at
     12–13 points (6 of 24 inside 45–55%): champions scaled *up* to 116–122 points still lost
     (24%, 30%), ones scaled *down* to 64–77 still won (61–69%).

  So in bot leagues a champion's strength lives in **how the bots play its combination of
  moves**, not in its numbers: neither a price nor its power moves it much. **The CR7 exit
  (45–55%) can't be met from the creator's side**; it needs the bots (D62's one fight model) to
  play every combination well (veils, blinks, heals on allies, ultimates' timing), measured
  again with these tools: `mftr-tools league --log P --calibrate N --match-seed S`,
  `tools/league_fit.py`, `tools/league_moves.py`. That is bot work for the M4 track.
- **A first pass at that bot work** (2026-11-08): the league now prints how much of its cooldown
  each move is used. Bots used long-range moves at 40–80% of what their cooldowns allow but
  close-range and mobility ones barely (Flicker 6%, Tumble 7%, Cleave and Siphon 14%, Lunge and
  Pounce 19%). Bots now dash or blink into reach and step into a ready nova's radius in fights,
  and ask `Unit::can_cast` everywhere: Flicker rose to 19%, Tumble out of the bottom, novas
  barely (14% → 17%). **The spread didn't move** (13.1 points, 7 of 24 inside 45–55%, against
  12.2 for the same roster before). Which kits win under the bots is deeper than which moves
  they press: how a kit's parts serve one fight model (where it stands, whom it picks, when it
  commits). The exit as written (every generated champion 45–55% in bot leagues) is a target
  for the bots as much as for the price; the owner may want to restate it (a spread to stay
  under, or a playtest with people) rather than chase it through bot AI.
- **The class follows the kit** (2026-11-08): bots read a champion's class to know where to
  stand and when to commit, and a creator kit took it from its attack's champion (a tank's kit
  on a marksman's attack played from the back). `balance::infer_class` reads it from the whole
  kit instead (the attack's reach, where its points go, heals for allies), matching all ten
  official classes; recipes and the league use it. **The spread didn't narrow** (14.6 points,
  6 of 24 inside, against 13.1 and 7 of 24 for the same roster and matches): not the cause
  either.

### CR slice 8 status (2026-11-07): ✅ built (Rook, Bastion and Cairn as recipes, awaiting the owner)
- **The heavy humanoid** (`art/creator/humanoid_heavy/`, both genders): the brute's skeleton
  (Rook's heights: low hips, short legs, the neck sunk between the shoulders, long arms, huge
  hands) and a **girth** per build (`mftr_blender.creator.BUILDS`, `mesh.GIRTH`): torso, limbs and
  neck thicker by 16–40%, and every catalog part on them thickened and pushed out to match, so
  one part list fits both builds. Same 23 sliders, same 40 parts; the creator offers both builds
  by name (Slim humanoid, Heavy humanoid).
- **Heavy gear** in the catalog (every base has it): a great helm (a block with a visor slit
  glowing in the signature hue), slab pauldrons, stone shoulders, stone fists, plate tassets, a
  tower shield, a great axe.
- **Rook, Bastion and Cairn as recipes:** `art/champions/<id>/<id>.champion.ron`, the official
  kit (a test checks it matches `crates/mftr-sim/champions/<id>.ron` exactly) with looks on the
  heavy build, its own moves, paint and signature. They forge, animate and pass the pack
  validator; the hand-made models stay what the game shows until the owner prefers these
  (20 §14's track exit). Looks are a first pass: Cairn's antlers are the catalog's horns, and
  Bastion's ice crystals and chain have no parts yet.
- **Retargeting by rest** (found here): moves copied local rotations raw, but Bastion's rig hangs
  his neck down from the chest where the bases' stand up (180° apart), so his moves bent any other
  body's head into its chest. Clips now move between rigs corrected by each bone's rest
  (`key → C(parent)⁻¹ · key · C(bone)`), which also fixes the 5–7° rest differences of the other
  rigs. A test holds Bastion's idle on a base to his own pose.
- **Next:** the owner's look at the three (art pass on the heavy parts: antlers, ice, a chain);
  then CR5b (brush and decals) and CR9 (free sculpting).

### The official ten as recipes (2026-11-08): ✅ all ten, awaiting the owner
- Ember, Vesper, Lumen, Shade, Quill, Marrow and Wren join Rook, Bastion and Cairn as
  `art/champions/<id>/<id>.champion.ron`: their official kits (a test checks each matches the
  sim's exactly and forges with every clip it needs), looks on the slim humanoid build after
  their hand-made designs (gender, outfit, paint, signature hue, moves). They are first passes
  from the catalog's parts: Ember's burning hair is a crest, Lumen's halo a circlet, Wren's
  crossbow missing (the catalog has none yet).
- **The track exit** (20 §14) asks that the owner prefer them to the hand-made models before the
  game shows them; until then the hand-made ones stay.
- **Side by side** (2026-11-08, the owner's request): `art/champions/neo/` holds the ten as
  `Rook-neo`, `Ember-neo` … (generated from the recipes with the name changed; a test keeps them
  in step), so they play next to the hand-made ones on any server that loads them:
  `mftr-server --champion-dir art/champions/neo --champions both` (the new `--champion-dir`
  loads every champion file in a folder). The client's `--champion NAME` now waits for a
  server's custom champions to arrive before resolving the name (`--champion rook-neo`).

### CR slice 10b status (2026-11-08): ✅ the serpentoid, the floating spectre, the rolling machine
- **Three builds** on `creature` skeletons of their own (`art/creator/<build>/build.py`, sharing
  `mftr_blender.builds`: a build is its bone table, body, sliders, parts and clips; the helper
  makes the base, the shape keys, the parts, the UVs and the export, and sets the skeleton so
  the body stands on the ground):
  - **Serpentoid** (`serpent`): a spine chain rearing up from a coil, a hood that flares; it
    slithers. Sliders: head, hood, jaw, bulk, tail, neck. Parts: horns, a crown, a collar,
    dorsal spines, belly plates.
  - **Floating spectre** (`spectre`): a hooded wraith over a trailing wisp, long clawed arms; it
    hovers and glides. Sliders: head, hood, bulk, shoulders, arms, tail. Parts: a crown, a bone
    mask, chains, a soul lantern, bracers.
  - **Rolling machine** (`machine`): a boiler on one drive wheel that turns a full turn a stride,
    jointed arms with clamps, a sensor head. Sliders: head, bulk, chest, wheel, arms. Parts: an
    antenna, shoulder plates, a smokestack, a boiler plate, a drill arm.
- Each carries the move library's clips (howl, slam, pounce, the dash set) and its stance, so any
  kit plays on it; a test forges every build with a mixed kit and every slider at full.
- **The exit** (a champion of each plays a match): Venomcoil (serpentoid, mana), Hollow Warden
  (spectre, mana) and Gearback (machine, energy) in `art/champions/examples/`, each through the
  practice match: moving, fighting, casting.
- **The art pass** (2026-11-08): the path lofts of these builds get **detail**
  (`mesh.PATH_DETAIL`: each segment split through a Catmull-Rom curve of its points and radii,
  half again as many sides, so silhouettes round out; hand-made champions build as before), and
  each build got real detail: the beast a mane, flank tufts and claws; the serpent rows of
  dorsal scales and flank keels; the spectre robe folds, a tattered hem and ribs; the machine
  treads, rivets, pipes, tanks and pistons. All four bodies are now inside the 5–8k target
  (beast 7.3k, serpent 7.5k, spectre 6.7k, machine 5.6k) with no validator warnings.
- **Left:** the serpent's hood is still a flat flap; the creator's camera frames every build as
  it frames a humanoid; a polish pass by hand in Blender (D49) will always beat a generator.

### CR slice 10a status (2026-11-08): ✅ the four-legged beast
- **The build** (`art/creator/beast/`, no genders yet): a champion-sized beast on the jungle
  hounds' `creature` skeleton (16 §3), with the sockets champions' effects need at the mouth;
  9 sliders of its own (head size, snout, brow, jaw, ears; bulk, chest, legs, tail), 5 parts
  (horns, a spiked collar, barding, a saddle, a cape), UVs for paint, the team accent as a band
  round the chest and eyes in the signature hue.
- **Its own move library:** a base may carry clips (kind `base`, archetype `creature`, which the
  validator now allows for bases): idle, a fidget, walk, run, two attacks, recall, death,
  flinch, a stun loop, and the clips abilities take **by their shape**
  (`moves::own_clip_for`): projectiles, beams and buffs a howl, areas a slam, lunges a pounce,
  dashes the dash set. So any kit's moves animate on a beast: the numbers from the move, the
  motion from the build. Effects and sounds come from the moves as for anyone.
- **The forge:** a base with its own clips skips the biped library and retargeting; proportions
  know a beast's legs (hind legs are legs, forelegs arms). Sculpting, paint and parts work as
  on the humanoids.
- **The exit** (20 §14, a champion of it plays a full match): Thornmaw
  (`art/champions/examples/thornmaw.champion.ron`, rage, a sunder passive, Wren's ricochet and
  pounce, Rook's heal, Bastion's upheaval) plays the practice match: moves, fights and casts.
- **Left:** a feminine/masculine variant; the creator's camera framing for a long body; bots
  play it as any kit. (Its triangle count was brought into the target by CR10b's art pass.)

### CR slice 9 status (2026-11-07): ✅ done (free sculpting)
- **The sculpt** (`mftr_forge::sculpt`, 20 §5.3): sparse offsets on the base's **welds** (one
  place on the surface: a vertex's copies split by colors and UVs move together), in whole
  millimetres, applied after the sliders and before the proportions. In the champion file:
  `sculpt: [(weld, x, y, z), ...]`, at most 1,000 welds (the parser's lists went to 1,024 items).
  Bounded: no weld moves more than 12 cm from where the sliders put it.
- **Brushes:** push, pull, grab (along the mouse's drag), inflate (each weld along its own normal),
  smooth (toward its neighbours) and flatten (toward the plane where it was touched), with a
  smooth falloff over the radius, **mirrored by default** (each weld's mirror across X is found
  when the base is loaded; welds on the middle line stay on it). The brushes touch the body only,
  as the forged preview shows it.
- **Parts follow:** each part vertex moves as its three nearest welds at rest do (fully within
  10 cm of the body, fading to nothing at 25 cm: a hat's brim follows less, a sword's tip not at
  all). A new catalog part, a beard, to show it.
- **The creator:** Face and Body steps carry the brush row (Sliders, Push, Pull, Grab, Inflate,
  Smooth, Flat), size, strength, symmetry and "Undo all sculpting"; the model holds its rest
  pose while sculpting. `--creator-sculpt BRUSH:X,Y` strokes for screenshots.
- **The exit** (20 §14: a nose and a jaw past the sliders' range, with a hat and a beard
  following): a test pulls the nose 3 cm past the nose-reach slider's +1, swells the skull with
  the hat's cone moving with it, and swells the jaw with the beard following.
- **Left:** weld ids are tied to a base's export (re-exporting a base with other geometry would
  move old sculpts: a base's version will have to be part of the recipe once bases change after
  release); sculpting under clothes (their triangles are hidden) and on the in-match pose.

### CR slice 5b status (2026-11-07): ✅ done (brush, decals, eraser)
- **UVs through the pipeline:** the creator bases and their parts are unwrapped in Blender
  (`creator.unwrap`: smart projection; the body's head gets a corner of its own, about three
  times the density, since faces are what's painted most) and exported as TEXCOORD_0, for kind
  `base` only (`mftr-pack` refuses UVs anywhere else: the game stays textureless, D70). The base
  budget went from 2 to 3.5 MB: seams split vertices and their morph deltas (the bases are
  2.8–2.9 MB); bases never cross the network.
- **Paint images** (`mftr_forge::image`, D70): one per target, 128×128 for the body and 64×64
  for a part, each pixel unpainted or one of up to 15 palette colors. In the champion file:
  `images: [("target", [palette indices], ["hex row", ...])]`, rows trimmed of trailing zeros
  (the parser's lists went from 64 to 128 items for the rows). The forge puts each on its
  target's primitives; the champion shader draws it over the vertex colors (nearest, not on the
  team accent or what glows); the game draws customs' paint as the creator does.
- **Strokes are painted on the model:** a stroke covers every texel whose place on the surface
  lies within its radius of where the ray hit (the texels rasterized from the UVs at the forged
  shape), so strokes cross seams and never bleed into another island. Tools: brush, eraser, and
  six decals (ring, diamond, cross, chevron, star, stripes) stamped in the surface's frame.
- **The creator:** the Paint step's Fill, Brush, Decal and Erase tools, a size slider and the
  decal picker; while brushing, the model holds its rest pose, left-click paints and right-drag
  turns it. `--creator-brush decal:X,Y:COLOR` strokes once for screenshots. Grumble wears war
  paint (a chevron on the chest, stripes across the eyes).
- **Left:** the texel density is PS1-coarse on parts (about 2 cm a texel on a tunic); an artist's
  UV layout would spend it better. Painting on the in-match model's pose, and symmetry, later.

### Face rig (FR) and creator fixes (2026-11-09): planned

The owner tested the creator (2026-11-09) and found it glitchy, with expected features broken or missing. Eleven reports are listed in [21 §8](21-face-rig.md#8-reported-defects-in-the-creator-2026-11-09):

- a missing `machine_masculine` base;
- skin tone and paint not working on creature builds;
- no way back from Test, and Test not showing the creator's model;
- head sizes that ignore the build;
- a feminine slim chest at the neck;
- boots and greaves that don't follow leg sizes;
- coloring and painting that break;
- a save that won't load;
- an amateur look overall.

They come first, as their own slice, checked in the running game with captures.

The face moves to bones ([21](21-face-rig.md), D76), with an authored head and drag-to-sculpt features with highlighting. Free sculpting stays. Its slices are FR1–FR6 (21 §7); the body follows the same way (21 §9).

### CR6 follow-up (2026-11-07): passives ✅; resources not yet
- **Passives** (D74): a champion file's `passive:` is one of nine of the items' unique passives
  with its own numbers (`mftr_sim::data`, bounded in `limits`, priced in `balance`: 2–5 points at
  the catalog's numbers). The sim counts it with the inventory's (`gear::of`), as source
  `items::INNATE` (the death recap says "Passive"; the item damage logs leave it out). The
  creator's Moveset step picks one from `mftr_forge::passives` (Arcane strikes, Third blow,
  Spellblade, Cleave, Fleet, Sunder, Thorns, Last stand, Second wind) or none; the random league
  gives its champions one. Grumble, the example, regenerates out of harm. The official ten have
  none yet.
- **Resources** ✅ (2026-11-08, D75): `resource: Mana(max, regen, costs: [Q, W, E, R])`, `Energy`,
  `Rage` (regen per hit that lands), `Health(costs)` or none, in the sim (a cast that can't pay
  doesn't start; regeneration, rage drain, the fountain refills mana and energy), on the wire
  (protocol 32: one bit when nothing's spent), in the HUD (a bar under the health), in the price
  (a thirsty kit is cheaper, down to 70% of its abilities' worth; health costs come out of
  durability), in the creator's Moveset step (four presets) and the random league. Unit state
  keeps mana *spent* (0 is full), so costless kits keep their exact state and hashes: the
  official ten stay costless until the owner says otherwise. Grumble runs on rage. Bots don't
  plan around costs yet: a cast they can't pay is simply refused.

### CR-P — Players' own champions (D83, [20 §13.1](20-champion-creator.md#131-players-own-champions-d83))
Players bring the champions they made into champion select, on servers that allow it. Safe by
the recipe format (data only, our own readers); these slices close what changes when the source
is any player rather than the host.

| Slice | What | Exit |
|---|---|---|
| **P1** Hardening ✅ | BLAKE2s-256 content ids for champion files and maps (protocol 33); `catch_unwind` around reading and forging; no file path from a champion's name; a 1 GB quota on kept models; a mutation fuzz test over the reader, looks and forge in `cargo test` | No panic and no forge over its cap in the fuzz test; a 0.22 client is told to update |
| **P2** Bring your own ✅ | Upload in champion select; the server's checks and refusals; a per-match roster with wire numbers per match; bounded tables instead of a reclaimed registry (20 §13.1); `--player-champions`, `--champion-budget` (`--ranked-player-champions` waits for ranked queues, M5); the lobby shows who brought each | Two players bring champions, one the same as the other's, and play a match that replays to the same hashes (`players_bring_their_own_champions_end_to_end`) |
| **P3** Player controls | Show default looks, mute a player's look, the host refusing a recipe by content id | Each control checked in a match |
| **P4** *(later)* Sharing beyond a lobby | Makers' Ed25519 signatures and the project blocklist (11 §5); waits on the likeness policy (20 §15) | — |

## VX — Modern effects ([23](23-effects.md), D79)

### VX slice 1 status (2026-11-20): ✅ built
- **The style, reworded** (D79): the look is the genre's own modern one at a small size, no
  longer "faceted PS1" ([10 §2](10-characters-and-animation.md#2-character-visual-style)); the
  budgets stay as budgets, the retro touches as optional settings.
- **Particles** in eight procedural shapes (glow, spark, flame, smoke, shard, star, ground ring,
  ground disc), two layers with premultiplied blending, ramps blended in linear light, light
  over 1 that blooms, soft against the scene, moving at the frame rate; bounce, splat, dust
  puffs and twinkle. Simulated in Rust (`MftrParticles`): about 1 ms a frame for the whole kit at
  1,100 live particles in a debug build, against 2.3–3.5 ms in GDScript.
- **Ribbons:** lightning, lasers, swing smears, ground cracks, columns of light.
- **New kits** `fire` and `lightning`; `beam`s carry a laser, `flame`s shed licks of fire, every
  projectile a glow at its head; projectile bodies' cores bloom. Ember's Cinder Bloom erupts in
  fire; the creator gains Storm Call (`lib.storm_call`), three bolts of lightning.
- **The effects gallery** (`--vfx-gallery`) for reviews and cost checks.
- **Left:** look knobs in `vfx.ron`, then the particle editor in the creator; telegraph interiors;
  better fire; mesh debris; quality settings ([23 §8](23-effects.md#8-next)).

### VX slice 2 status (2026-11-21): ✅ built — the look pass (D80)
- **Champions, minions, monsters, shopkeepers and props** shade smooth across bends and crisp at
  creases: normals computed as the client builds each mesh, split past 60°. The outline hull
  grows along the welded smooth normal, so it doesn't crack at the creases.
- **Light:** a soft ramp with a stylized shoulder in place of three hard bands; metal gets a
  highlight under the sun and a sky sheen at grazing angles.
- **No pixel squares:** the ground's and walls' grain is soft noise, the grass blades soft
  streaks, the flowers round specks; the seasonal motes are soft dots; creator paint strokes are
  filtered with smooth edges. The cliffs stay cut.
- **Docs:** 10 §2, 05, 15, 21, 22 and the README follow; the retro settings, never built, are
  dropped.
- **Light:** the fill comes from a sky (its blue from above, the haze at the horizon, the
  ground's color bounced up from below) instead of one flat color, so a face turned up reads
  cooler than one turned down; shadows are a little fuller. Units on the ground darken a soft
  disc under themselves (contact shadows in the ground shader, the 32 nearest the camera:
  decals on the Mobile renderer stop at 8 per mesh). A sun with an angular size (soft
  contact-hardening shadows) was tried and dropped: it put out the metal's highlight.
- **Cloud shadows that read:** they were there but too broad and faint to notice (24 m noise
  cells, soft over meters, 42% of the sun at most, 0.6 m/s). Now puffy patches about 15 m
  across with soft edges, gaps of sun between, 55% of the sun under the thickest, drifting at
  1.7 m/s and changing shape as they go (the finer octaves drift slower). Simplex noise with an
  integer hash: value noise's square lattice drew straight sides and diamond corners, Perlin's
  pinched edges into points, and a `fract(sin())` hash loses precision as the wind's offset
  grows over a long match. How much of the map they
  cover is a global, `cloud_cover`, set per season (summer 0.35, autumn 0.5, winter 0.55), so
  an overcast or stormy map can push it up later.
- **Slink's "bats":** the shopkeepers' bake rotated each bone's scale as if it were a direction,
  so a uniform scale on a bone turned 45° came out (1, 0, 1.41); Slink's left hand collapsed and
  its fingers, thumb and dagger were flung metres for single frames. The scale is now taken as
  a matrix (`art/shopkeepers/build.py`) and Slink is rebuilt.
- **Cairn's parts** (bark cuirass, kilt, bracers, greaves, stone mantle) no longer read as a
  patchwork: their tones sit close and a smooth grain in the occlusion alpha (`plates.grain`)
  streaks the bark and blotches the stone, so the creator still sees three bark regions to
  repaint. Bark, leather and moss were darkened: vertex colors are linear, and the old values
  showed as pale tan and lime.

### VX slice 3 status (2026-11-21): ✅ built — graphics that scale (D81)
- **Quality presets** in Settings → Graphics: Ultra, High (the design), Medium and Low set
  render scale, World detail, anti-aliasing, shadows, bloom and the atmosphere together;
  changing one makes it Custom. The first run guesses from the graphics card and the screen.
- **New controls:** World detail (High, Medium, Low), shadow quality (Ultra to Off, replacing
  the checkbox; old settings carry over), a frame rate limit and VSync.
- **The world's noise from a texture:** the ground and cliffs sample a 2048² noise texture
  generated at load from their own hash instead of hashing per pixel, and skip what can't show
  (the dirt where there's none, the land under deep water, the rock under the cliffs' tops).
  On a Radeon 840M at 2256×1504, High went from 15 to 38–45 fps; Medium runs at 57, Low at 89
  (05 §9.1). High looks as before; the slabs and cracks are laid out anew (one hash a cell).
- **`--perf-report SECONDS`** (with `--graphics`, `--world-detail`, `--shadow-quality`) measures
  frame and GPU times for tuning and regressions (05 §9.1); the rules for shaders that cover
  the screen are 05 §9.2.
- **Left:** particle quality ([23 §8](23-effects.md#8-next)); dynamic resolution (render scale
  steered to hold a frame rate); FSR or a sharpening pass for the Mobile renderer's bilinear
  upscale; a frame limit in the menus by default.

### VX slice 4 status (2026-11-21): ✅ built as a player option — weather (D82)
- **Rain:** an overcast day (the sun dimmed behind even cloud, a nearer grey haze); the ground,
  cliffs and props soaked darker (`wetness`); puddles in the ground's dips that mirror the sky
  (`sky_mirror`), ring with drops (`rain`) and catch the braziers' light; streaks and splash
  rings around the camera; a rain loop made at load.
- **Night:** moonlight from another side, a dark blue fill; the lamps' ground pools brighter
  and real lights at the six nearest braziers and crystals, so champions and props near them
  are lit; a warm light around your own champion; fireflies and pollen glowing.
- **Storm:** night and rain with lightning (a strike's light from a random side, a stroke, a
  return stroke and a flicker, lifting the fill) and thunder after it, later and softer the
  farther the strike; three thunderclaps made at load.
- **Readability:** the minimap renders in daylight in any weather; clear weather is unchanged.
- **Cost:** on an RTX 5070, a storm adds 0.27 ms of GPU time to High (1.60 → 1.87 ms).
- **World detail** lightens it: Medium 1200 streaks and four lamp lights, Low 700 streaks, no
  splashes and two lamp lights (High 1800 and six).
- **Open:** whether a match picks its weather (the server, a lobby option, or at random), and
  how often; the weather turning mid-match.
- `--weather clear|rain|night|storm` and `--strikes S` for captures.

## M5 — Community
- Matchmaking + OpenSkill rating per instance, Ranked queues.
- Public server list, moderation tools, blocklist sharing.
- Mod and content pipeline (community champions as creator recipes, community catalog packs, skins within readability rules, custom modes): server-pushed packs with signatures, the trust prompt, cache and blocklist ([11](11-content-packs-and-mods.md), D51, [20 §13](20-champion-creator.md#13-hosting-trust-and-moderation)).
- Localization framework.

## M6 — Federation
- Instance trust, cross-instance queues, federated ladders ([07 §7](07-hosting-and-trust.md#7-federation-post-m5-sketch)).

## Later / ideas
Arena mode, rotating modes, tutorial and practice tool, observer and caster tools, tournament bracket integration, "Classic-ish" retro map variant.
