# 01 — Core Gameplay

Placeholder names are used throughout; see [09](09-naming-and-legal.md) for the mapping.

## 1. Win condition

Two teams of five start in opposite corners of a closed map. The first team to destroy the enemy **Base** wins. The Base can only be attacked once that team has lost at least one Gatehouse and both of its base turrets. Teams can surrender by vote (4/5, or 5/5 before a minimum time).

## 2. Match rhythm

| Phase | Approx. time | Feel | Primary decisions |
|---|---|---|---|
| **Laning** | 0–14 min | Tactical, isolated 1v1 / 2v2. Cooldown and positioning trades, last-hitting, tracking the enemy jungler. | Farm vs. trade, wave management, recall timing, ward placement |
| **Mid game** | 14–25 min | Volatile. Outer turrets fall, the map opens, and 3v3 / 4v4 skirmishes break out over vision and objectives. | Rotations, objective trades, using gold leads, vision control |
| **Late game** | 25 min+ | High-stakes 5v5 teamfights. Death timers reach 40 s+, so one mistake can end the game. | Engage/disengage, Colossus/Elder Wyrm calls, split-push vs. group |

This rhythm is a **design target**, not a scripted event. It comes from economy scaling, turret durability, objective spawn times and death timers. Playtest telemetry should confirm the phases appear naturally.

## 3. The main map (codename "Crossroads")

Inspired by the classic 3-lane layout:

- **Three lanes:** Top, Mid and Bottom, joining each team's base along the diagonals and edges.
- **Jungle:** four quadrants between the lanes, split by a **river** running corner to corner.
- **Brush:** patches of tall grass that block vision from outside. Units inside are hidden unless an enemy is also inside or has a ward there.
- **Walls:** impassable terrain that blocks vision. Some are thin enough for dashes and blinks to cross.
- *(start, M4 slice 1)* A 14,500 u square, blue's base in the bottom-left corner and red's in the top-right. It is symmetric across both diagonals, so neither team nor either side lane is favored by the layout.

### Structures (per team)

| Structure | Count | Notes |
|---|---|---|
| Outer turret | 1 per lane | Has **plating** (start: 5 plates, each grants gold when broken) until 14:00 |
| Inner turret | 1 per lane | |
| Gatehouse turret | 1 per lane | Guards the Gatehouse |
| **Gatehouse** | 1 per lane | When destroyed: allied **Elite minions** spawn in that lane; respawns after 5:00 |
| Base turret | 2 | Guard the Base |
| **Base** | 1 | Spawns minion waves; destroying it wins the game |
| Fountain | 1 | Spawn point. Fast regen (not in ARAM: no fountain healing after you leave base), shop access, and a lethal defensive laser |

Turrets must be destroyed in order down each lane. **Turret AI** priority:
1. An enemy champion that damages an allied champion within turret range.
2. The closest enemy minion, with siege minions before casters and melees.
3. The closest enemy champion.

Consecutive shots on a champion ramp up in damage: *(start, D53)* 185 per shot, growing about 9 a minute to 293, and +50% per consecutive champion hit up to +150%, cooling 5 s after the last one. Turrets take reduced damage when no enemy minions are nearby (backdoor protection).

*As built on Crossroads (M4 slice 2):*
- **Plating:** each outer turret carries 5 plates until 14:00. Each 20% of health lost breaks one, and the last falls with the turret. Each plate pays 125 gold, split among the enemy champions within 1,400 u. At 14:00 the plates fall off and the turret's health stays where it is. Its health bar shows the plates.
- **Backdoor protection:** a structure with none of the attacker's minions within 1,000 u takes a third of champions' damage. The Bridge (ARAM) has neither.

## 4. Minions

- The first wave spawns at **~1:00**, then one wave every **30 s** per lane.
- A wave is 3 melee + 3 caster. A **siege** minion joins every 3rd wave (every 2nd later in the game).
- Minions walk their lane, fight what they meet (target priority mirrors turrets), and **aggro onto enemy champions that attack allied champions** nearby. That aggro rule is what makes trading in lane a decision.
- Minion stats scale with game time.
- **Super minions** (the elite minions; after a Gatehouse falls) are tanky and hit hard. While a team has an enemy Gatehouse down, each of its waves brings one in front until that Gatehouse respawns. *(start, A5)* 1,500 health, 100 armor, 190 damage, 170 range, 0.85 attacks/s; turret shots take 7% of their health; 60 gold. The planned aura that buffs nearby allied minions comes later.

### Unit collision (decided: like the reference game)

Every unit has **two radii**:

| Radius | Used for | *(start)* champion | *(start)* melee / caster / siege / super minion |
|---|---|---|---|
| **Gameplay radius** | Hitboxes for abilities, attack range, targeting | 65 u | 48 / 48 / 65 / 80 u |
| **Collision radius** | Unit-vs-unit movement blocking | 35 u | 25 / 25 / 35 / 45 u |

- Collision radii are **small**: a single minion is easy to walk around, and units slide past each other when there's a gap.
- But they are **solid**. When minions clump (fighting in a wave, or bunched in a narrow spot), the gaps close and they **block** champions. Minion-block and body-blocking are intended skill expression.
- **No shoving.** A moving unit never pushes another unit. It slides along the blocker, waits, or re-paths around it.
- **Every unit blocks every unit:** allied and enemy champions, and minions of either team (D23, measured in [R03](reference/R03-video-allied-champion-collision.md)). A champion walking into a standing ally stops at contact and paths around it.
- **Ignoring collision:** dashes, blinks, ghosted units (Ghost spell, some abilities) and dead units ignore unit collision. Terrain and structures **always** block.
- Minions look for free attack positions around their target. That is what naturally forms the clumps.
- Netcode consequences (predicting your champion when minions block it) are covered in [03a §5](03a-netcode-time-and-prediction.md#5-predicting-unit-collision-minion-block).

## 5. Economy

Gold is the only currency. It is spent at the shop while in the fountain or beside the shop's stand (D101; or anywhere during ARAM death timers).

| Source | *(start)* values |
|---|---|
| Starting gold | 500 |
| Passive income | ~2 g/s from first wave spawn |
| Melee / caster / siege / super minion (last hit) | 21 / 14 / 60→90 (scales with time) / 60 |
| Champion kill | 300 base. **Bounty** rises with kill streaks and falls with death streaks |
| Assist | Kill gold split among assisters (50% of the kill value, shared) |
| Turret plating | 125 per plate to the local damager(s) |
| Turret destroyed | Local gold to damagers + team-wide gold |
| Jungle camps | Varies by camp |
| Support item quest | Support-specific income from poking and executing minions, capped |

**Last-hitting is the core micro-skill of the economy.** Minion deaths without a last hit grant no gold. A minion's health bar shows a last-hit threshold tick (accessibility option, on by default). Last-hitting has to stay a timing skill, not a reaction-speed lottery: see the netcode notes on remote-unit interpolation.

## 6. Experience & levels

- Champions within **1400 u** of a dying enemy unit share its XP, with a bonus when there are fewer sharers. This makes solo lanes level faster than duo lanes.
- Levels **1–18**. Each level-up grants one ability point. The ultimate can be ranked at 6 / 11 / 16; basic abilities go to rank 5. Points can be spent while dead, as can everything that changes the build rather than the world (shopping, augment and anvil picks, the F spell, the trinket, moving items).
- Kills on higher-level champions grant bonus XP (comeback mechanic).

## 7. Jungle & epic monsters

### Camps
Neutral camps in each quadrant respawn on timers. Two **buff camps** per side give the killer a temporary buff (start: one grants mana/energy regen + ability haste, the other grants on-hit slow + damage over time). Smaller camps give gold and XP.

*As built on Crossroads (M4 slice 3):*
- **Camps:** three per quadrant, twelve in all, each in a clearing cut into a jungle block.
  - Blue's top side has the **Azure Warden** (buff), the **Bog Toad** (alone, by the river) and the **Thicket Hounds** (an alpha and two pups).
  - The bottom side has the **Ember Brute** (buff), the **Stone Crawlers** (an elder and a young one) and the **Ravenhawks** (a matriarch and three).
  - Red's sides mirror blue's.
- **Timing:** camps spawn at 1:30. A buff camp returns 5:00 after its last monster dies, the others after 2:15.
- **Behavior:** monsters belong to a neutral team that both sides can hit; lane minions and turrets ignore them.
  - Hitting one turns its whole camp on the attacker.
  - A camp gives up once it or its target is 800 u from home, walks back and heals 25% a second.
- **Rewards:** the champion with the killing blow takes the monster's gold and experience (a buff camp pays 90 gold).
  - The **Warden** grants **Insight**: +20 ability haste for 2:00.
  - The **Brute** grants **Cinder** for 2:00: basic attacks burn for 6 + 2 per level true damage and slow 15% for 1 s.
  - Killing a champion who holds a buff takes it with the time it had left.
- *(start)* Tuning: a level-1 champion clears a buff camp alone in about 40 s for about half its health.

### Epic objectives (placeholder names)

| Objective | Inspired by | Spawns | Reward |
|---|---|---|---|
| **Elemental Wyrms** | Elemental Dragons | ~5:00, respawn ~5:00 | Permanent, stacking team-wide stat buff by element. The map's terrain shifts to match the element after the 2nd wyrm |
| **Wyrm Soul** | Dragon Soul | When a team takes 4 wyrms | Powerful permanent team effect matching the soul's element |
| **Elder Wyrm** | Elder Dragon | After a Soul is claimed | Temporary buff: execute low-health enemies, damage over time |
| **Mites** | Voidgrubs | ~6:00, two waves | Stacking structure-damage buff; at 3+ stacks, attacks on structures spawn small mites that also hit |
| **Siege Beast** | Rift Herald | ~14:00 | Summonable battering ram that charges a turret for heavy damage |
| **The Colossus** | Baron Nashor | ~20:00 | Temporary team buff: large AD/AP, faster recall, and **empowered nearby minions** for sieging |

Epic monsters are secured with the jungler's **Claim** utility spell (Smite-equivalent): true damage to monsters, usable as a finisher.

## 8. Vision

- Each unit has a vision radius. **Walls and brush block line of sight.**
- **Wards** are placeable vision sources: trinket wards (limited charges), control wards (reveal and disable enemy wards, one at a time), and support-item wards.
- **Sweeper** trinket reveals and disables wards in an area.

*As built on Crossroads (M4 slice 4):*
- **Wards are units.** Each gives its team 900 u of vision, brush rules included. Basic attacks take them down one point at a time; abilities, minions and turrets leave them alone.
- **Stealth ward:** 3 hits, lasts 90 s + 3 s a level, and pays 15 gold to whoever destroys it. Enemies see it only where they reveal it.
- **Control ward:** 4 hits, pays 30 gold. It's a shop item (75 gold, 2 to a slot, used at the cursor) that stays until destroyed and can be seen. It reveals enemy stealth wards in its sight and disables them, so they give their team no vision.
- **Limits:** a champion keeps at most 3 stealth wards and 1 control ward out; placing another removes the oldest. Wards are placed up to 600 u away.
- **Trinkets (T):** every champion carries one, swapped in the shop while in the fountain (30 s before the new one is ready).
  - **Warding Totem:** 2 charges, one back every 2:00, and it starts with 1.
  - **Sweeping Lens:** reveals and disables enemy stealth wards within 450 u of its champion for 6 s, on a 90 s cooldown.
- The Bridge (ARAM) has no wards and no trinkets.
- **Veils** (Shade's Veil Step, D65): the dash leaves a cloud of smoke 300 u across where it
  lands, for 5 s.
  - **Inside it:** Shade is hidden from the enemy. Attack orders on it end, and nothing can
    newly target it; skillshots and areas still hit what they touch.
  - **Showing itself:** attacking, casting, using an item or dealing damage from inside
    shows it for 0.75 s.
  - **Seeing in:** turrets see into the cloud within their range, and so does a control
    ward's reveal.
  - **The cloud:** everyone sees it. Shade's own team sees Shade faded inside it.
- Vision is computed **on the server** and only visible entities are sent to each team. Map hacks are impossible by construction (see [03](03-netcode.md#10-fog-of-war-culling)).

## 9. Champions

### Classes
| Class | Identity | Typical role |
|---|---|---|
| Tank | Durability, crowd control, engage | Top, Support, Jungle |
| Bruiser / Fighter | Sustained damage + survivability | Top, Jungle |
| Mage | Ranged AoE magic damage, skillshots | Mid, Support |
| Assassin | Mobility, single-target burst | Mid, Jungle |
| Marksman | Sustained ranged physical DPS via basic attacks; fragile; gold-hungry | Bottom |
| Enchanter | Heals, shields, buffs | Support |
| Engage support | Hooks, knock-ups, peel | Support |

Standard layout: **Top / Jungle / Mid / Bottom (Marksman) / Support** (1-1-1-2).

### Kit structure
Every champion has:
- **Passive** (innate)
- **Q / W / E** basic abilities (rank 1–5)
- **R** ultimate (rank 1–3)
- A **resource:** Mana, Energy, Fury/Rage, Health cost, or none
- **Basic attack:** melee or ranged, with an attack windup (see [02](02-combat-math.md))

All abilities are built from the data-driven effect system ([04](04-architecture.md#4-ability--effect-system)). Kits should use **skillshots for high-value effects**: hard CC and big burst should usually be dodgeable.

### Crowd control
Stun, Root, Slow, Silence, Disarm, Ground (no dashes), Blind (attacks miss), Knock-up / Knock-back (airborne), Fear/Flee, Taunt, Charm, Sleep, Polymorph, Suppression. See [02](02-combat-math.md#9-crowd-control--tenacity) for tenacity and cleanse rules.

## 10. Utility spells (Summoner-spell equivalents)

Two per champion, chosen before the match. *(start)* list:

| Name | Inspired by | Effect |
|---|---|---|
| Blink | Flash | Short-range instant teleport, ~400 u, long cooldown |
| Claim | Smite | True damage to monsters/minions. Upgrades as you clear camps. Required for junglers. *As built (M4 slice 3):* F's alternative to Barrier, chosen in the shop while in the fountain. It strikes the monster or enemy minion nearest the cursor within 500 u for 600 true damage, 900 once you've taken 5 big monsters, and heals you 100 on a monster. 15 s cooldown; a swap puts F on at least that cooldown |
| Ignite | Ignite | True damage over time + healing reduction |
| Mend | Heal | Heal self + ally, brief haste |
| Barrier | Barrier | Short self shield |
| Purge | Cleanse | Removes most CC and debuffs |
| Exhaust | Exhaust | Slows and reduces the damage dealt by a target |
| Ghost | Ghost | Large movement speed boost, ghosted |
| Teleport | Teleport | Channel to an allied structure (later: wards/minions) |
| Mark | Snowball (ARAM) | Throw a mark; recast to dash to the marked enemy |

## 11. Items

- **Components → Epic → Legendary** build paths. Six inventory slots plus a trinket slot.
- Starter items, boots tier, consumables (potions, elixirs, control wards).
- Legendary items have **unique passives** that can't stack with themselves.
- Supports have a **support item quest** that upgrades as they earn income, and it grants wards.
- The shop has recommended builds: the bots' own, by play style (18 §9.1). Undo is allowed until you leave the fountain and the shop.
- **The shop window and its quick-buy strip** are described in [18 §8.1](18-items.md#81-the-shop-window).
- **As built:** the items by tier with their icons and prices (click to look, right-click or
  double-click to buy); the chosen item's build path as a tree of its components, the ones you
  own marked and the rest of their branch dimmed, what it builds into, and Buy at your price.
- **Consumables, as built:** a Health Potion (50 gold) heals 120 over 15 s, up to 5 stacked in a
  slot; the Refillable Flask (150, one per champion) heals 100 over 12 s, twice, and refills
  wherever its holder can shop. Items' actives go on 1–6.
- **The full shop, as built** ([18](18-items.md), D64): ~75 items in tiers (starters,
  components, epics, legendaries, boots, consumables), the support quest (the Pilgrim's Ledger
  growing into a lantern) and the jungle's hatchlings; crit, penetration, anti-heal,
  omnivamp and tenacity; ten actives on 1–6, quick-cast at the cursor.

## 12. Death, respawn & recall

- **Respawn timer:** grows with level (start: ~6 s at L1 to ~50 s at L18) and a late-game multiplier.
  ARAM, as built (D55): 11 → 40 s by level (13 s at level 2, 40 s at 16, then +2 s a level).
- **Death recap, as built:** while dead, exactly what killed you, from the server's own damage
  events (every hit on you is sent, from unseen sources too): the total and how long it took,
  physical/magic/true, shields, seconds stunned, rooted and slowed, and each source by basic
  attacks, ability (with its key) and item or augment effect, with hit counts. Nothing estimated.
- **Recall:** an 8 s channel to the fountain, cancelled by moving, taking damage or casting. *As built (M4 slice 2):* moving, attacking, casting, using an item, Stop, crowd control or any damage cancels it. It can't start while casting, dashing or held. Anyone who can see the champion sees a column of light and hears its recall sound. The recaller gets a channel bar over the HUD.
- Gray-screen spectating while dead. The shop works while dead in the fountain.

## 13. Controls

Genre-standard by default, fully rebindable (Esc → Settings → Keys; *as built*: every action
below except pings, saved per player). The camera is free by default and scrolls at the screen
edges, at a speed the player sets; Esc closes settings, then the shop, then opens the menu:

| Action | Default |
|---|---|
| Move | Right-click ground (hold to keep moving toward the cursor) |
| Attack | Right-click enemy |
| Attack-move | A + left click, or Shift + right click (its own binding) |
| Abilities | Q W E R |
| Utility spells | D F |
| Items / trinket | 1–6 / T (as built: 1–6 use an item's active, a potion or a control ward at the cursor; T uses the trinket at the cursor; drag an item on the bar to another slot to rearrange them, any time) |
| Match breakdown | Tab (hold): laid out like the reference game's, teams side by side and mirrored, kills and turrets on top; every champion's augments, spells, level, respawn timer, minions killed, K/D/A and items, all with tooltips |
| Spectators: next champion | N |
| Stop | S |
| Recall | B |
| Level-up ability | Alt + Q/W/E/R or Ctrl + Q/W/E/R (Alt+R is also the NVIDIA and AMD overlays' hotkey), or click the ability's + |
| Shop | G |
| Quick-buy the next part of your build | H |
| Camera lock toggle / center (hold) | Y / Space |
| Scroll the camera | Bump the screen edges, arrow keys, or drag with the middle mouse button |
| Ping | Alt + left click (smart: an enemy, attack it; an ally, assist; the ground, look here); Alt + drag for the wheel of eight; Alt + click the minimap |

**Inspecting a unit** (*as built*, as in the reference game, with more): left-click any unit
in sight (the cursor turns teal over an ally to invite it) and a movable window opens with its
portrait (rendered from its own model: champions, minions, monsters and structures alike), its
level and score, live health and shield, its stats with what its armor, magic resist and haste
are worth, its items, augments and Stat Anvils with their tooltips, everything on it right now
(crowd control, shields, potions, recalls, jungle buffs, a structure's protection, plates and
backdoor protection) with the time left, and for anything but a champion, what it is and does.
It follows the unit's health live; out of sight it keeps the last answer, dimmed. Esc or ✕
closes it.

**Ability tooltips:** hovering an ability on the bar shows what it does, its numbers at the current rank with their AD/AP scaling (colored by damage type; status effects with icons), every rank's values and what the next rank changes. They're generated from the sim's ability data, so they can't drift from the game. It opens short: one sentence, the numbers, cooldown and range. Holding Shift shows every detail.

**Cast modes** (Settings → Keys, one for all keys, *as built*): **On the press** (the default: at the
cursor, at once); **Show, then click** (the key shows what the ability would do, a click or the
key again casts it); **Show while held** (cast on letting go). A right click or Esc calls it off
and does nothing else; dying, opening the shop or a menu, or leaving the window puts it away. An
ability that isn't aimed is always cast on the press. What's shown is the true shape, by carrying
the cast out on a copy ([25 §8](25-champion-kits.md#8-aim-previews)). Not built: a mode per key.

## 14. Communication

Context pings (danger, on my way, missing, assist, objective timers, item/spell cooldowns via alt-click). Team chat on by default; all-chat off by default. Pings are rate-limited.

**Pings, as built** (protocol 26, [17 §8](17-bots.md#8-pings)): eight kinds: look here, danger,
on my way, assist me, enemy missing, attack, defend and group. A ping is a point, optionally on
a unit. Alt + click pings smart (an enemy: attack it; an ally: assist; the ground: look here);
Alt + drag opens a wheel, and the drag's direction picks the kind (group at the top, then
clockwise on my way, assist, attack, danger, missing, defend, look here); Alt + click on the
minimap pings "look here" there. Only the pinger's team (and spectators) see it: a pulsing ring
and its call on the ground for 3.5 s, a ring on the minimap, a line in the feed ("Ember: On
my way") and a sound per kind. At most one ping every 0.5 s and five in 5 s per player. Bots
ping too, and answer humans' pings.
