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
| **Shade** | Assassin | His effigy: a perfect double that fights, lies and trades places with him | 3 |
| **Rook** | Bruiser | The bell's rhythm: blows struck on the beat toll | 3 |
| **Marrow** | Battlemage | Puppets: what dies near her gets up again | 2 |
| **Lumen** | Enchanter | People become light: she rides in allies and calls them home | 2 |
| **Ember** | Mage | Stolen fire: three casts make the next one white-hot, and his ultimate is somebody else's | 2 |

## 3. The kits

### 3.1 Cairn: the land does what he tells it

*Strong when he had time to choose the ground; weak in the open with everything on cooldown.*

- **Bedrock** (passive). Within 300 u of any wall, his own stones included, he takes 16% less
  damage.
- **Q Rolling Stone.** A boulder rolls out along the aim, slowly at first and gathering speed,
  until it hits an enemy or a wall and bursts: magic damage and a 40% slow to all around. Against
  a **wall** the burst throws them up for 1 s instead.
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

- **Shatter** (passive). An enemy champion he drives into a wall takes 40 (+9 a level) more magic
  damage and freezes a shield onto him for 1.3 times that.
- **Q Chainhook.** His chain flies 900 u. It drags the first **enemy** it meets to his fists and holds them 0.4 s. If
  it meets a **wall** first, it drags *him* to the wall.
- **W Rimeguard.** For 2 s he braces: 40% less damage, and he stores what hits him. Recast, or
  the end, bursts it out around him: base damage and 80% of what he stored, and a slow.
- **E Haymaker.** A heavy punch in front of him that knocks enemies back 325 u and
  stuns them 0.25 s where they stop, or 1.2 s against a wall.
- **R Breakthrough.** A long wind-up, then a punch that carries the first champion it lands on
  800 u, **through** any wall, and stuns them 0.4 s there, with him behind them. The blow sheds his outer stone: for 8 s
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
  the same ones if there's nobody else, a little weaker each time. A jump takes at least 0.125 s,
  however close they stand, so each can be seen (`flight::JUMP_SECONDS`).

*Decision:* where to leave the trinket, which everyone can see. *Skill:* a banked shot into it.
*Counterplay:* spread out; stand away from your minions; once the trinket is up, he wants to
shoot at it.

### 3.5 Vesper: walls are hers

*Strong next to terrain and late; weak where there's none, and fragile when found.*

- **Vantage** (passive). Within 200 u of a wall her basic attacks reach 50 u farther: 550 u
  instead of 500. She pays for that reach with slow, light shots.
- **Q Thermal.** An arrow through everything in its line. Over walls it rides the air: that
  distance costs only a fifth of its range.
- **W Duskline.** Mist runs along the wall nearest the cursor, following its contour, for 5 s.
  Inside it she can't be seen until she attacks or casts.
- **E Skim.** A dash. If it meets a wall she skims along it, around its corners, up to three times
  as far.
- **R On the Wing.** For 6 s she flies: over walls and units, 15% faster, attacking 15% faster and
  50 u farther.

*Decision:* flying over a wall is brilliant until the six seconds are over. *Skill:* planning a
skim along a wall that ends where you want to be. *Counterplay:* fight her away from walls, sweep
or shell the mist (it's in plain sight), and hold your stun for when she flies.

### 3.6 Shade: which one is he?

*Strong when nobody's sure where he is; weak once the doubles are gone and everyone knows.*

- **From the Dark** (passive). For 2 s after he leaves stealth or trades places, his first hit on
  a champion deals 25 (+40% bonus AD) more.
- **Q Crossing Sickle.** A sickle flies out along the aim. **Every effigy throws one too**, from
  where it stands, at the same point, for half damage. Where two paths cross, both hit.
- **W Shadow Double.** He slips out of sight for 1.5 s, 20% faster, and a double walks on along
  his path in his place. To enemies it *is* him: name, health, level, everything. It fights the
  next champion it meets, falls quickly, and bursts into cold smoke when it does, slowing around it.
  Recast within 5 s: **trade places** with it.
- **E Veil Step.** A dash that leaves a cloud of dark to hide in.
- **R Four in the Field.** Three effigies at once: four Shades stand in a ring, and one of them,
  nobody else is told which, is real. All of them throw sickles. Recast: trade places with the
  one nearest the cursor.

*Decision:* is the double bait, or the way out? *Skill:* placing the double so two sickles cross on
somebody. *Counterplay:* doubles take double damage: one area ability finds the real one. A
double walks where he was going and fights badly; the one that dodges well is him.

### 3.7 Rook: strike on the toll

*Strong in long fights at his own tempo; weak when he can't get close, or is hurried.*

- **Resonance** (passive). His abilities leave a ring on the champions they hit, up to 3. His next
  basic attack spends them all: 12 (+15% bonus AD) more each.
- **Q Three Tolls.** Three swings of the maul on one button: a **sweep** in front, a **reach**
  forward, and an **overhead** that throws up whoever is under it. Each may follow the last within
  4 s, and the maul swings at its own pace: a blow struck **on the beat**, 0.55 to 0.95 s after
  the last one, hits 30% harder, and hits on champions bring Follow the Weight back sooner.
- **W Counter-Toll.** For 0.9 s he holds the maul up. The next enemy ability that would touch him
  does nothing, and the bell answers: everyone within 325 u is stunned for 1.25 s.
- **E Follow the Weight.** He throws the maul's weight at an enemy and goes with it.
- **R The Great Bell.** For 10 s the maul is as big as he is and rings like a bell tower: 75 u more reach, wider tolls, and a
  quarter of all he deals to champions rings on inside it. Recast, **Knell**: all of it leaves in
  one wave along the ground.

*Decision:* rush the third toll, or wait half a second for the beat. *Skill:* the rhythm, and
Counter-Toll on the ability that matters. *Counterplay:* the beat can be heard and seen: step
out just before the third toll. Bait Counter-Toll with something small. Don't stand in line with
him while the Great Bell hums.

### 3.8 Marrow: what falls near her gets up

*Strong in a wave or a long fight, where there are bones; weak in an empty lane.*

- **Remains** (passive). An enemy that dies within 900 u of her leaves bones for 20 s, 6 at most.
  Enemy champions crush bones by walking over them.
- **Q Raise.** Bone spikes break out of a patch of ground: damage, and all bones in it or up to 60 u
  beside it get up as **puppets** that fight for 8 s. What the spikes kill gets up too.
- **W Strings.** She pulls: every puppet within 1,000 u leaps to the point. They hit for more the
  more of them there are, and three or more root whoever they land on for 1.25 s. The button is
  dim while she has no puppets.
- **E Pull the Soul.** A line that tears the soul out of the first champion it hits and drops it
  beside her for 4 s. 40% of what the soul suffers, its owner suffers. Walking 750 u away from it
  tears it: the owner is slowed.
- **R Curtain Call.** A circle marks everyone in it for 6 s, a skull on a string over each, and
  raises every bone in it. A champion who dies marked **rises as her puppet** for 12 s, with two
  fifths of their strength.

*Decision:* spend the bones on the lane, or keep them for the fight. *Skill:* Strings from several
sides at once. *Counterplay:* walk over the bones. Fight her where nothing has died. Stay by
your soul or run far: standing between is worst.

### 3.9 Lumen: people become light

*Strong beside somebody good; on her own she's a lantern.*

- **Motes** (passive). Every 10 s a mote of light appears near her. An ally who takes it is healed
  for 14 and hurries on; each gives her 1 ability power for good, 50 at most.
- **Q Tide.** A slow wave of light that heals the allies it passes through and hurts and slows
  enemies.
- **W Lanternheart.** She becomes light inside an ally for up to 4 s: nothing touches her, and the
  ally carries a shield. Recast: she steps out toward the cursor; when the time is up she steps out
  beside them, on her own side.
- **E High Water.** A ring of light bursts from her, **or from whoever she's riding in**, half a
  second later, and slows.
- **R Homecoming.** Calls an ally from anywhere within 2,000 u: they turn into light, untouchable,
  and fly to her. Recast: she throws them on, up to 700 u, and they land hard enough to throw
  enemies up.

*Decision:* ride along and give up her own feet, or stand back. *Skill:* throwing a friend where
they want to be. *Counterplay:* fight her when her friends are elsewhere; Homecoming's landing is
marked on the ground.

### 3.10 Ember: three casts, then white-hot

*Strong when he plans three casts ahead; weak right after the big one.*

- **Furnace** (passive). Q, W and E each stoke him, for 10 s. At three, the next of them is
  **white-hot** and does something else:

  | | Cold | White-hot |
  |---|---|---|
  | **Q Jab** | a short, quick burst of flame | a fist of fire through the whole line that stuns |
  | **W Flashover** | a small burst where he points | the ground burns there for 4 s |
  | **E Afterglow** | a short blink | the same, and what he left behind explodes |

- **R Stolen Fire.** He takes a copy of an enemy champion's ultimate and keeps it for 25 s to cast
  **once**, as his own, at his rank, with his ability power. The same champion can't be robbed
  again for 60 s, and an Ember has nothing another could take. The flame over his head shows
  everyone which one he holds; what he casts looks and sounds like its owner's, and what scaled
  with attack damage scales with 0.7 of that in ability power.

*Decision:* which of the three gets the heat, and so in what order he casts. *Skill:* having
three stokes ready when it counts. *Counterplay:* his hands glow at three: that's when to keep
away. Ultimates that need their owner's own body are worth little to him; think of what you
bring him.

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
  through the wall; a push or a pull may also **hold** its target a while where it ends;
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

### 4.4 Casts that follow casts

An ability has up to two **recast** steps, each any effect at all, with a window, the least time
between them and an optional **beat** (a part of the window in which a step strikes harder).
Cooldown and cost belong to the first cast. An ability may also have a **white-hot** effect in
place of its own, and **riders**: stealth, haste, mirrored by effigies, releasing a form's bank,
shortening a cooldown on a hit. Which effect a cast is travels with it as a **variant** (three
bits), so everything in flight knows what it is.

### 4.5 What a body can be in the middle of (`kit.rs`)

`Kit`, part of the predicted state: recast stages, furnace, stealth, guard, form (reach, stats,
size, bank, flight), riding in an ally, a stolen ultimate, rings, doom. The owner's client predicts
all of it that its own buttons change; the rest arrives like damage does. In the state hash only
when it's something. One bit on the wire when it's nothing.

### 4.6 Units a kit makes

`Summon`: effigies, bones, puppets, the risen, souls and motes are ordinary units with an owner and
an end, so targeting, sight, collision and snapshots need nothing new. Their damage is their
owner's, without on-hit effects. Puppets fight whoever their owner fights, else what is nearest; turrets
rank them like minions, and bones are nothing anyone can hit: a champion walks over them.

What a kit does to other people is in `bonds.rs`: the strings, a soul and its tearing, the mark
that raises the dead, riding in an ally, calling and throwing one, and a stolen ultimate.

Someone who rides, or was called, has no body: nothing can target them, and the client draws a
small sun that flies to its host and circles them while the host shines (`kit_light.gd`), for both
teams alike, since who carries whom is what the enemy has to know. Whoever is held may press Stop
to get off: nobody is carried against their will. A throw is never in the air for less than the
dodge rule (D10) needs to see its mark and leave it.

### 4.7 Nobody is told (the honest double)

An enemy's client must not be *able* to know which Shade is real, or a changed client would.

- **He's not sent while he's unseen.** Stealth goes through the same vision rules as brush and
  veils: no snapshot, no event, nothing.
- **A double is sent as a champion**, with his name, health, level and augments; the kind of unit
  and its owner are only for his own team.
- **Ids belong to places, not people.** Every unit has the id its enemies know it by. When a
  double takes over his walk, it takes over his id too; he comes back under the double's. When
  he trades places, the ids stay where they are: on the other side nothing happened at all. The
  ultimate deals the ids out at random.
- **Everything else an enemy hears is translated** the same way: casts, hits, missiles, healing,
  death. The mirrored sickles all look alike: same wind-up, same speed, no hint of the damage.
- **Commands are translated back**: attack the one you see, and the one you see is attacked.
- **Bots** know what players know: a double is a champion to them, chased and shot at like one,
  until they've watched it for a while (1.8 s for one that only walks on, 3.5 s in a ring of four).

## 5. Generic abilities for the creator

The parts above are library moves too ([20](20-champion-creator.md)), each with its own clip and
effects and inside the same budget, for champions nobody has thought of yet.

- **From the ground and flight** *(as built, 2026-12-24)*: thirteen moves, listed in
  [20 §8.2](20-champion-creator.md#82-moves), with eight clips of their own (the rest play a
  library clip that fits), their own effects and sounds. Each is plainer than the champion's
  ability it's kin to: the hook stays the champion's.
- **From casts, bodies and units** *(as built, 2026-12-24)*: eight moves: a guard that slows, a
  line followed by a short dash, three strikes with a beat, a decoy, a vanish, a war shape, a
  burst with a white-hot field, and an effigy thrown ahead to trade places with. The last needed
  a new rule: an effigy with a range and no scatter stands still where it's aimed, under a name
  of its own (everybody saw it thrown); only the trade mixes the names up.
- **Retired classics:** four abilities the champions gave up for their hooks, kept for others: a
  heal by missing health, a rooting net, a lunge ultimate and a rain that goes on falling. The
  other retired ones are covered by moves the library has.

A creator champion has these on any slot, so the client asks which action makes a kit's double,
trade, ride, puppet or soul (`action_of`) and doesn't assume the official champion's key.

## 6. Bots

Bots play a kit from its parts, not its name, so a creator champion's kit gets the same plays
([17](17-bots.md)). `ground.rs` has the terrain: a wall behind whoever runs or before whoever
chases, a tunnel toward home, a throw worth more when it ends at a wall, a star split when a half
would meet somebody, a trinket to shoot at, mist beside a wall when focused, and a brace held
until it's full, its time is up or the last one in it is leaving. `hooks.rs` has a guard
held up for the ability they see coming, a form at the start of a real fight and its bank let go for
a kill or at its end, a double left behind or sent ahead, a trade to get out or to get in, and
follow-ups struck on the beat (learners mash). For friends it has a wave through whoever is
hurt, a ride with one who's in a fight or when in trouble, the burst set off from inside, a call
out of danger or into a fight, and a throw at whoever stands closest together; and everyone picks
up a mote when they've a use for it. A furnace isn't spent on minions once it's hot, and somebody
with two stokes hops aside for the third when the big one is ready. A thief takes whichever ultimate
is worth the most against whoever he's fighting, steps in for one with a short reach, and doesn't
let it burn out; enemies count burning hands and a held ultimate as what they are. They don't spend abilities on a raised guard. They dodge a curving or speeding
shot where it will be, not along a straight line, and step out of strikes while they're wound up.

`mftr-tools botmatch --seeds N` reports for every champion how often each ability is cast in a
game, its recasts, and where the damage came from. That table is how a kit's numbers are set.

## 7. Balance and the factors for one lane

A correction from outside the kit, for a champion the budget can't bring near the others in
one-lane games. `champion::one_lane` holds factors on the
damage champions' attacks and abilities deal, for the one who deals it and the one who takes it,
in one-lane modes (ARAM, Hyper, Mayhem; not Horde and not Classic). The damage dealt to minions is
left alone: a champion who clears waves alone holds every push up (§7.2). Item and passive damage keeps
its numbers. The champion's own ability tooltips (in those modes), its page in the
catalog and whoever inspects it say the factors, and bots reckon with them. It isn't part of a kit: it costs no budget, and no player-made champion can have one.
Use it only after the kit's own numbers have been tried inside the budget.

**Bastion deals 35% more and takes 28% less** *(start)*. As he was, he won 19% of 180 Veteran ARAM
games. Fighting near enemies he took 4,241 champion damage a minute and dealt 1,636 (Quill: 2,097
and 4,495), and he had somebody in reach 29% of that time: he pays with much health for little damage.

Tried first, 60 to 180 games each (at 60 games the noise is about 11 points either way, at 180
about 6):

| Tried | Won |
|---|---|
| Bots choosing targets by the time to catch them | 25%, against 25% without (90 games) |
| Bots not going in ahead of their team | 21%, against 19% without |
| More gold for assists | 23–27% |
| Any one ability, or Q and R, never cast | 18–28% |
| 380 move speed; 43% more health; faster and harder basic attacks | 28%; 28%; 23% |
| Higher ability numbers within the budget; the same with less growth | 26%; 27% |
| A battlemage's items | 20%, with four more deaths a game |
| Numbers well over the budget (124 points against a cap of 110) | 33% |
| Factors 1.25 dealt, 0.8 taken | 36% (120 games) |
| Factors 1.4 dealt, 0.7 taken | 54% (120 games) |
| Factors 1.3 dealt, 0.75 taken, bots reckoning with them | 38% |
| **Factors 1.35 dealt, 0.72 taken, bots reckoning with them** | **40%** |

So no single cause was found. The last row is in use.

**The budget formula moved with him.** What it charges for a brace was lowered at the same time, on
an estimate from bot games (`balance.rs`), and only that brings his new numbers under the cap of
110. The factors above aren't priced at all.

| Kit | Old formula | New formula |
|---|---|---|
| His old numbers | 109.1 | 103.7 |
| His new numbers | **116.9** | 109.8 |

**Accepted for a playtest only.** The factors are a crutch, not balance. If a player finds him
strong, they go, and how the bots play him is what's wrong.

**It isn't the bridge.** The obvious reason, too few walls in one lane, doesn't hold: in Classic,
with walls everywhere and no factors, he won 25% of 60 games with his old numbers and 30% of 90
with the new. He stays weak there, and that is open. All of this is bots playing bots: a player who
finds the walls better than they do may find him too strong in one lane. Playtests decide.

### 7.1 The round over all ten (2026-12-24)

Passes of Veteran ARAM games with all ten in every game, each on fresh seeds. The table shows
the last, with the fixes of §7.2 in. At 360 games the noise is about 5 points either way. Games that
reach 40 minutes without a winner are left out (6 of the 360).

| Champion | Before (180 games) | After (360 games) | What changed |
|---|---|---|---|
| Wren | 55% | 49% | up a hair: health, attack damage, Q |
| Marrow | 60% | 49% | down: ability power, Q, health growth |
| Cairn | 30% | 54% | up: health, attack damage, Q and R damage, shorter Q, W and E cooldowns, Bedrock 16% |
| Lumen | 58% | 54% | down: health, ability power, shield, motes, longer cooldowns |
| Rook | 33% | 49% | up: health, Q and E damage |
| Quill | 64% | 47% | down: ability power, health, Q and W damage |
| Ember | 66% | 58% | down: ability power, health, Q and W damage, his white-hot stun 0.9 s |
| Shade | 33% | 46% | up: health, armor, Q, the double's burst, shorter W and E cooldowns |
| Vesper | 53% | 47% | 15 more health |
| Bastion | 47% | 46% | nothing: he waits for the owner's playtest |

Only numbers changed, never what an ability does. **Three more champions have one-lane factors**
*(start)*, for the same reason as Bastion:

| Champion | Dealt | Taken | Why |
|---|---|---|---|
| Shade | +28% | −26% | 33% at the old numbers; with much higher ones 31% of 180 ARAM games but 58% of 60 Classic games, so more in the kit would break Classic |
| Rook | +23% | −18% | 36% of 180 with his kit already over the cap of 110 |
| Cairn | +12% | −8% | 41% of 240 with 106.6 points |

Shade's and Rook's factors are large, and both reward skill the bots lack (the trade, the toll): a good
player may find them too strong there. Playtests decide.

Classic wasn't tuned. Over 90 games on the last numbers (noise about 10 points): Marrow 64%, Vesper
54%, Ember and Shade 52%, Cairn 49%, Quill and Lumen 48%, Wren 47%, Bastion 46%, Rook 40%. Marrow won 71%
of 90 the batch before, so she is too strong there ([§7.3](#73-marrows-raise-2026-12-26)).

### 7.2 The games that never ended (2026-12-25)

At the round's end 29 of 360 ARAM games reached 40 minutes, against 3 of 180 before. The same 240
seeds, played by each build:

| Build | Average | Unfinished |
|---|---|---|
| Numbers before the round | 23.8 min | 5 |
| Numbers after it | 27.9 | 22 |
| … and the bots' memory mended (doc 17 §18) | 26.2 | 16 |
| … and without the three new factors | 24.3 | 4 |
| … or with them, but not against minions | 25.3 | 4 |

So there were two causes. **The factors:** Shade, Rook or Cairn alone cleared waves so fast that no push
reached a structure. **The bots:** they lost their memory whenever Cairn's wall rose or fell, and
with it who was dead and what the team was doing. After winning a fight they often didn't go on.

Watching the longest games also showed that builds are finished by about 20:00 and gold then piles up
unspent, so nothing breaks a stalemate. In one lane **the damage champions deal to structures now
goes on growing** *(start)*: +25% at 20:00, as before, to +100% at 35:00. Classic keeps its curve.

With all of it, 6 of 360 fresh games were unfinished (1.7%), and the average is 25.2 minutes.
Tried and dropped: bots marching on a structure whenever most of the enemy team is dead. It made no
difference over 360 pairs of games.

### 7.3 Marrow's Raise (2026-12-26)

Marrow went on winning too much in Classic: 61% of 360 Veteran games (noise 2.6 points), the most of the ten. By the owner's decision
Raise deals **30% less**: 34 (+17 a rank, +28% ability power), from 48 (+25, +40%). Its cooldown, its
size and the puppets it raises are as they were. Not measured since. In ARAM she won 55% before, so she may
need a one-lane factor.

**Tanks hold longer** (after 0.26.0). Their holds averaged 0.47 s against everybody else's 0.88 s,
and a dash or a flash undid them. Bastion's hook and shoves now hold on after the way, Rook's
third toll and stun and Cairn's two throws last longer; Bastion's Q and E deal 20 and 15 less, and
crowd control costs a quarter less of the budget, a decision and not a fit. One-lane factors:
Bastion 1.29/0.77 and Rook 1.13/0.90 (both less than before), Marrow 1.09/0.92 and Kedge 1.10/0.91
(new). 360 Classic and 240 ARAM Veteran matches each, the same seeds (one champion ±2.9 and ±3.6):

| | Classic before | after | ARAM before | after |
|---|---|---|---|---|
| Bastion | 42.9% | 44.6% | 47.6% | 43.2% |
| Rook | 45.2% | 46.2% | 57.1% | 47.7% |
| Cairn | 53.7% | 57.3% | 47.2% | 55.2% |
| The team with more tanks | 44.8% | 49.1% | 50.3% | 47.7% |
| Marrow | 54.4% | 56.4% | 43.5% | 49.2% |
| Kedge | 46.5% | 44.8% | 33.0% | 34.5% |

## 8. Aim previews

`World::aim` (`world/aim.rs`) says what casting a slot at a point would do. It runs the step's own
code (`try_cast`, `fire_due`, the flight's banks, mirrors, splits and returns, the dash tick by
tick) on a copy of the caster and turns what comes out into shapes, so it can't drift from the kits
and a new ability has its preview by itself. `tests/aim.rs` holds it to what the cast then does:
landings, the way of every shot, who is hit, where stone and tunnels stand.

| Role | Means | Drawn |
|---|---|---|
| `hit` | It hits here | Blue, solid edge |
| `then` | It may go on here: a split's halves, off a trinket | Blue, dashed edge |
| `sweet` | Where a strike hits hardest | Gold |
| `place` | Stone, a tunnel's mouths, a trinket, mist, doubles | Stone gray |
| `way`, `land` | The caster's way and where it ends | Dashes, a small circle |
| `target` | Who it would take | Gold ring |
| `reach` | How far it can be put, or find somebody | Thin white ring |

The blue is the same for every champion: only the caster sees it, and nothing in it fills or moves,
so it can't be taken for a telegraph. People are left out of a shot's way (it's drawn at full
length) except where a star would part on the first of them. Nothing is shown while the ability
can't be cast; casting then does what a press would. What only the server knows, like who hides in
brush, isn't in it.
