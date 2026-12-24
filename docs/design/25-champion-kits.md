# 25 — Champion Kits

What every champion's kit is built around, the rules a kit is designed by, and the engine parts
they share (D94–D99). It replaces the kits of the first ten champions, which used nine ability
shapes between them: a stun you aim, a circle that goes off late, a dash, a heal. Names, looks,
themes and fighting styles ([24](24-combat-styles-and-body-mechanics.md)) stay; everything in the
kits may change.

Numbers are *(start)* values at rank 1. The champion files (`crates/mftr-sim/champions/<id>.ron`)
have the current ones.

## 1. The rules

1. **One hook.** A kit has one idea, sayable in a sentence, that no other champion has. The
   passive and all four buttons serve it. If a button would fit any champion, it isn't done.
2. **Every button does a different job.** No kit has two abilities that are used the same way. A
   kit with an aimed bolt doesn't also have a second, bigger aimed bolt.
3. **A decision, a skill test and counterplay in every kit.** The decision: when *not* to press
   it. The skill test: something a good player does visibly better. The counterplay: what the
   other side does about it, with their feet or their own buttons, and can learn by watching.
4. **An ultimate changes the game.** For some seconds the fight has another rule: a new wall
   across it, one champion missing from it, somebody flying. It's not a larger basic ability.
5. **The kit talks to the world.** Walls, minions, allies and enemies' own abilities are parts of
   it. The same button should be worth different things in different places.
6. **A power curve.** Each kit says when it's strong and what it lacks. Nobody has everything:
   reach, escape, crowd control and damage are paid for with one another (20 §9).
7. **The old rules hold.** Hard crowd control can be dodged (D36), a centered target has time to
   react (D10), hitboxes are honest ([05 §1](05-art-and-assets.md)), and nobody is told what
   they can't see (03 §10).

Ideas come from the whole genre; names, looks and the way they fit together are ours
([09](09-naming-and-legal.md)).

## 2. The ten hooks

| Champion | Class | The hook | Hard? |
|---|---|---|---|
| **Cairn** | Warden | He makes the terrain: boulders, standing stones, tunnels, and one very long wall | 2 |
| **Bastion** | Tank | He throws people at walls, and one of them through | 2 |
| **Quill** | Artillery | Nothing she fires goes straight, and her biggest gun throws her backwards over walls | 3 |
| **Wren** | Skirmisher | Everything bounces: his bolts off walls, enemies and a tossed trinket, and he off anyone's head | 3 |
| **Vesper** | Marksman | Walls are hers: she shoots over them, hides along them, skims them, and flies | 2 |
| **Shade** | Assassin | Her effigy: a perfect double that fights, lies and trades places with her | 3 |
| **Rook** | Bruiser | The bell's rhythm: blows struck on the beat toll | 3 |
| **Marrow** | Battlemage | Puppets: what dies near her gets up again | 2 |
| **Lumen** | Enchanter | People become light: she rides in allies and calls them home | 2 |
| **Ember** | Mage | Stolen fire: every third cast is white-hot, and her ultimate is somebody else's | 2 |

## 3. The kits

### 3.1 Cairn: the land does what he tells it

*Strong when he had time to choose the ground; weak in the open with everything on cooldown.*

- **Bedrock** (passive). Within 300 u of any wall, his own stones included, he takes 12% less
  damage.
- **Q Rolling Stone.** A boulder rolls out along the aim, slowly at first and gathering speed,
  until it hits an enemy or a wall and bursts: magic damage and a 40% slow to all around. Against
  a **wall** the burst throws them up for 0.75 s instead.
- **W Standing Stone.** A slab 420 u long rises half a second later across the aim, for 4 s.
  Nobody walks or sees through it, and it stops enemies' skillshots. Whoever stands where it
  rises is moved aside.
- **E Hollow Way.** Opens a tunnel from where he stands to 900 u along the aim, through anything,
  for 6 s. **Anyone** who steps into its mouth is carried through; it runs one way. Allies come
  out with a shield.
- **R The Long Wall.** A wall 1,400 u long races out along the aim with him riding its crest, and
  stands for 5 s. Whoever is in its way is hurt and thrown up. Any move order hops him off.

*Decision:* the stone that shelters your carry also cuts off your own team. *Skill:* Standing
Stone **behind** somebody, then Rolling Stone into it. *Counterplay:* the boulder starts slowly
and any minion stops it; his tunnel is yours too; walk around the end of a stone.

### 3.2 Bastion: what's in the way becomes the weapon

*Strong wherever there are walls, and right after his ultimate; weak at range and in the open.*

- **Shatter** (passive). An enemy champion he drives into a wall takes 30 (+6 a level) more magic
  damage and freezes a shield onto him for as much and half again.
- **Q Chainhook.** His chain flies 900 u. It drags the first **enemy** it meets to his fists. If
  it meets a **wall** first, it drags *him* to the wall.
- **W Rimeguard.** For 2 s he braces: 35% less damage, and he stores what hits him. Recast, or
  the end, bursts it out around him: base damage and 60% of what he stored, and a slow.
- **E Haymaker.** A heavy punch in front of him that knocks enemies back 350 u. Whoever hits a
  wall is stunned for a second.
- **R Breakthrough.** A long wind-up, then a punch that carries the first champion it lands on
  800 u, **through** any wall, with him behind them. The blow sheds his outer stone: for 8 s
  he's **Unbound**, faster and hitting harder, with a third less armor and magic resistance.

*Decision:* Breakthrough takes one enemy away from their team, and him from his. *Skill:* standing
on the right side of somebody before the punch. *Counterplay:* fight him in the open, keep a minion
between you and the hook, don't hit him while he braces, and kill him while he's Unbound.

### 3.3 Quill: never a straight line

*Strong at the edge of the screen; helpless when somebody is on her.*

- **Trajectory** (passive). Her abilities deal up to 30% more damage the farther their target is
  from her, from 500 u to 1,300 u.
- **Q Forked Star.** A star flies out. When it hits, **or when she recasts**, it splits into two
  that fly off to both sides at right angles.
- **W Crescent.** A star that always swings out to her left and comes round to burst exactly
  where she aims, slowing. Along the way it passes through everything.
- **E Recoil.** She fires the staff into the ground: a short, wide blast that slows, and the kick
  throws her 400 u **backwards, over any wall**.
- **R Starfall Lance.** Her beam, on the first enemy in its path for 1.5 s. The recoil lifts her:
  the whole time she flies slowly backwards, over walls too.

*Decision:* Recoil is her damage up close and her only escape. *Skill:* splitting the star level
with somebody behind a minion wave. *Counterplay:* Crescent always comes from the same side; dodge
forward, not back; get in and make her use Recoil.

### 3.4 Wren: everything bounces

*Strong in crowds and between walls; weak against one enemy in the open.*

- **Ricochet** (passive). His basic attacks bounce to the nearest other enemy within 450 u for 45%
  of their damage (from level 11, to one more).
- **Q Bank Shot.** A bolt that banks off walls, up to twice. Each bank gives back half its range
  and makes it hit 35% harder.
- **W Shiny.** Tosses a trinket that hangs in the air for 5 s. His bolts that touch it fly at the
  nearest enemy champion within 800 u, 25% harder.
- **E Skip.** A hop. If he lands beside **any** unit, friend, foe or minion, he can hop again;
  three hops at most.
- **R Magpie's Due.** One big bolt that jumps from enemy to enemy up to six times, coming back to
  the same ones if there's nobody else, a little weaker each time.

*Decision:* where to leave the trinket, which everyone can see. *Skill:* a banked shot into it.
*Counterplay:* spread out; stand away from your minions; once the trinket is up, he wants to
shoot at it.

### 3.5 Vesper: walls are hers

*Strong next to terrain and late; weak where there's none, and fragile when found.*

- **Vantage** (passive). Within 200 u of a wall her basic attacks reach 75 u farther.
- **Q Thermal.** An arrow through everything in its line. Over walls it rides the air: that
  distance costs only a fifth of its range.
- **W Duskline.** Mist runs along the wall nearest the cursor, following its contour, for 5 s.
  Inside it she can't be seen until she attacks or casts.
- **E Skim.** A dash. If it meets a wall she skims along it, around its corners, up to three times
  as far.
- **R On the Wing.** For 6 s she flies: over walls and units, 15% faster, her attacks reaching 100 u
  farther.

*Decision:* flying over a wall is brilliant until the six seconds are over. *Skill:* planning a
skim along a wall that ends where you want to be. *Counterplay:* fight her away from walls, sweep
or shell the mist (it's in plain sight), and hold your stun for when she flies.

## 4. The engine parts

No champion has code of its own. A kit is data: shapes and small parts with numbers, which
recipes and the champion creator use the same way.

### 4.1 Terrain (`terrain.rs`)

**Fixtures** are things set into the world at a place: a **wall**, a **tunnel**, a **mirror** for
shots. Each has an exact start and end on the integer timeline. It's announced when it's cast and
works from a moment later (at least 250 ms), so a client knows about a wall before its own
champion could have walked into it: the announcement gives prediction its lead at any playable
ping. Clients get a fixture when its caster is on their team or any of it comes into view.

**A standing wall is terrain.** While one stands, the simulation uses the map with it built in:
walls, sight, the navigation grid, all patched around the stone. Walking, paths, blinks, vision
and bots need no special case. Patching costs 0.46 ms on the 5v5 map, once when a wall rises and
nothing after; the last four sets are kept, so re-simulating across a wall's start is free. A unit
that a wall rises under is moved to the nearest open spot.

**Movement** through and along walls, all closed or stepwise-deterministic, all predicted:
- a dash **slides** along walls (as before), goes **through** them (coming down on the far side
  if that's near enough, else before the wall), or **skims**: on touching a wall it follows its
  contour, corners included, for a longer distance;
- a **push** sends its target away from the blow until a wall stops it, with a stun if it does, or
  through the wall;
- a **flying** unit ignores walls and units, and settles on the nearest open spot at the end.

### 4.2 Flight (`flight.rs`)

Options on any line skillshot, which combine: **pierce**, **bow** (an arc to the caster's left),
**to the point** aimed at, **gathering speed**, **walls** (ignore, stop, bank off, soar over),
**split** to both sides, **chain** to the next enemy, **return**, **burst** at the end (with
its own crowd control against a wall), and **grapple** (a wall it meets pulls its caster in).

A path is always a closed form of the missile's spawn parameters. What a wall, a hit or a recast
changes is a new missile from that point, so there's nothing a client has to guess, and an enemy
who sees a curved shot half way learns nothing of where it came from.

### 4.3 Strikes (`strike.rs`)

A weapon's reach as a shape on the ground (rectangle, cone or circle ahead) that hits everything
inside at one instant after a windup shown to all. Options: a **sweet spot** with its own damage
and crowd control, a **step** forward during the windup, a **kick** backwards after it, the
**first** champion only, **following** whoever it pushes.

