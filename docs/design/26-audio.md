# 26 — Audio

How the game's sounds are made, mixed and judged (D89). It replaces the first synthesizer
([05 §7](05-art-and-assets.md#7-audio)), whose sounds were near-pure tones sliding up and down for a
tenth of a second: beeps and whistles that could have belonged to anything.

## 1. What a sound is for

1. **It says what happened.** Stone sounds like stone, a bow like a bow. With eyes shut, a player
   can tell what hit whom.
2. **It has the event's shape:** anticipation, release, travel, impact, tail, on the simulation's
   timing. The part that gives a warning is heard before the part that hurts.
3. **It's worth hearing a thousand times.** The more often it plays, the softer, shorter and duller
   it is, and the more takes it has.
4. **It leaves room.** Every sound has a place in the mix: a level, a register, and a rank that says
   what gives way to what.
5. **It leaks nothing.** The client only voices what the server told it, and that is what the
   picture shows (03 §10).

**No whistles or beeps.** Nothing above about 1.5 kHz may hold a pitch without a stated reason.
What sings on purpose says so in its recipe (`sings`), and those are few: coins, two tuned pings.

## 2. How sounds are made

Everything is synthesized, by `crates/mftr-synth`: no samples, nothing downloaded. It models what
makes the noise, not the waveform.

| Generator | The physics | For |
|---|---|---|
| `strike` | **Modal synthesis:** a struck body rings at its own frequencies, each dying at its own rate. 19 materials set the mode ratios, how they crowd and how fast they lose energy; size, hardness and roughness do the rest | Blows, drums, bells, wood, armor |
| `grains` | Hundreds of small strikes with sizes, timing and places drawn at random, some bouncing | Rubble, chain, coins, ice, rain |
| `scrape` | **Stick and slip:** a train of small catches drives the same modes | Stone grinding, wood and gut creaking |
| `noise`, `whoosh` | Air: a noise band that moves, and turbulence from a body passing (its speed sets level and pitch, its shape the width) | Swings, wind, arrows, cloth |
| `boom`, `thump` | A pressure wave: crack, falling sub, rumble that breaks up; a body's low knock | Explosions, weight |
| `fire`, `spark` | Turbulent combustion with crackle; an arc's chaotic pulses | Flame, lightning |
| `pluck` | **Karplus–Strong:** a noise burst round a lossy delay line | Bowstrings |
| `tone` | Detuned strings, breath, brass whose brightness follows its loudness, choir through formants, glass, FM | Low swells, fanfares |
| `throat` | A glottal pulse through a moving vocal tract (vowels as formants) with breath and roughness | Grunts, growls, falls |

A sound is layers of these, each at its time and gain, then a shared finish: saturation (4×
oversampled), a three-band compressor that glues the layers, a **room** (early reflections and an
eight-line feedback delay network: field, canyon, hall, crypt, ether, tight), and a look-ahead limiter.

**Takes.** `takes: 4` renders the sound four times with every piece landing a little differently, as
in life. The player never repeats the last two, and adds a small random pitch and level.

**Level.** A recipe gives the loudness in the game (`level`: LUFS over the loudest 300 ms) and the
build works out the volume, so sounds are balanced on paper and stay balanced when a layer changes:

| | LUFS | | LUFS |
|---|---|---|---|
| Structures falling, the end of a match | −14 to −17 | Gold | −28 |
| Ultimates, own kills, hard crowd control | −14 to −19 | Interface | −27 to −42 |
| Abilities landing | −17 to −22 | Minions | −30 to −38 |
| Attacks, hits | −23 to −29 | Footsteps | −35 to −43 |
| Pings | −20 to −24 | Wind, rain | −33 to −42 |

**Tails.** A sound ends once its tail is under -56 LUFS in the game, more than 12 dB under the softest wind, and at least
26 dB under its own height. Ultimates, a match's own moments, the weather, loops and everything that `sings` keep theirs
to the last, and so does a sound with `whole: true` (the library's ultimates).

**Mono or stereo.** Stereo costs about half as much again. It's for ultimates and for what surrounds somebody; a
blow or a burst at one spot is mono.

**Pitch.** What is tuned is in D minor and low, so cues that land together agree.

### Why files and not synthesis at load

Recipes are rendered **at build time** to Ogg Vorbis at 44.1 kHz.

| | Rendered to Ogg | Synthesized at load |
|---|---|---|
| Download | About 6 MB for twelve champions and the shared sounds (§5) | Almost nothing |
| Load | 194 sounds decode on a thread, in 1 to 2 s on two processors, and each goes to the engine as it's done, about 2 ms a frame (§4) | Many times that, on every machine |
| Quality | Reverb and oversampling cost nothing at runtime | Limited by the slowest machine |
| The same everywhere | The bytes are committed | Floating point differs by platform and compiler |
| Recorded samples later | Same format and loader: drop in a file | A second path |

The download is the only thing lost, and it's inside the budget.

## 3. Judging sounds without ears

Agents write these recipes and can't hear them, so `mftr-tools sfx` measures:

- `sfx report`: loudness, crest factor (a blow is 10–16 dB, a wash under 9), attack time, spectral
  centroid, flatness, energy in five bands, **tonality** (how much of it is a few narrow partials) and
  the strongest **whistle** (a partial above 1.5 kHz: where, how long, how far it stands out).
- `sfx mask`: how much of each cue a player must not miss is covered by the loudest things that can
  play with it, on 24 ear bands with masking spread upward.
- `sfx wav` with `tools/audio/spectro.py`: contact sheets of spectrograms. A blow should be a vertical
  line with a fan of dying modes, a whoosh a hump, a grind a row of ticks; a beep is a horizontal bar.
- `sfx page`: one HTML file to audition everything by name, **old next to new**, one take at a time or
  as whole abilities with their timing. The last word is a person's.

A test holds the committed sounds to it: nothing whistles or beeps without a reason, and no cue in the
list is more than 60% covered.

**The old sounds against the new:**

| | Old (138) | New (255) |
|---|---|---|
| Flagged as beeps | 23 | 0 |
| Flagged as whistles | 2 | 1 (coins, on purpose) |
| Nearly pure tones (tonality over 0.8) | 37 | 1 (a wooden tick) |
| Sample rate | 22 kHz | 44.1 kHz |

The measures catch what is wrong. They don't say that something is good.

## 4. Banks and packs

- **Banks** hold the game's own sounds: `art/audio/game` (what every match is full of, and a fallback for
  every ability phase) and `art/audio/ambience`. Events are the client's own names (`minion.death`).
  Caps: 400 sounds, 4 MB, 640 KB and 40 s a file.
- **Champion packs** hold only their own (caps as in [11 §3.2](11-content-packs-and-mods.md#32-sound-files)). Any
  event a champion doesn't bind falls back to its `*.<phase>`, then to the bank's (except `fire`, a
  marker most moves pass while something else already sounds).
  A champion forged from moves gets only what is bound to each move's own slot: write `q.snap`, `w.snap`, never `*.snap`.
- **The creator's library moves** ([20 §8.2](20-champion-creator.md)) have a bank too, `art/audio/moves`, with events
  `<move>.<phase>` that the forge renames for the slot a move is put on. They sound of what a move does (steel,
  frost, thunder, smoke), never of a champion. Every library move has its own; one without would borrow an
  official one's (`sounds_like`). An official champion's move brings that champion's sounds.
  Moves share takes where the same thing happens: a step is a step, and a double bursts and fades the same way
  whoever left it. A guard's answer binds `detonate` (its burst), a lunge's hit `land`.
- **What's heard first is decoded first** (`heard_first`): the menu's clicks and a match's opening, the wind and the
  places, the game's own, then the weather and the leaves. The first are there with the menu's first frame. Once in, the
  banks are kept, so the next match or menu has them at once.
- `looped` sounds have their end faded into their beginning by the build.

**Size:** what is shipped may take 8 MB, and the repository's files 9 MB (a test holds both). Now they are 5.5 and
8.2 MB: a champion is 0.3 to 0.5, the game's bank 1.4, the library moves' 1.4 and the ambience 1.0.

The two differ because every Ogg Vorbis file opens with the same 3 to 4 KB of decoder tables, a third of all the
bytes in sounds as short as ours. In the repository every sound is an ordinary `.ogg` that any program opens.
Packaging (`scripts/package-client.sh`, with `mftr-tools sfx shorten`) turns the copies it ships into `.oggshort`
files without those tables; `mftr-pack` carries them once and puts them back when it loads a pack, byte for byte, so
nothing about the sound changes. It takes both kinds, and checks a shortened file like any other: an opening it
doesn't have is an error that names the file. With a new Vorbis encoder the openings are written anew by
`mftr-tools sfx openings`; until then a test and the packaging both fail.

## 5. Identities

Each champion has materials, a register and a motif, so they're told apart in a fight.

| Champion | Made of | Register | Motif |
|---|---|---|---|
| **Bastion** | Quarried stone, frost in the joints, an iron chain | The lowest | Stone grinds before every blow |
| **Vesper** | Yew and gut, feathers, the air that lifts them | Middle, dry, close | Wood creaks taut, the string cracks, air opens behind it |

| **Cairn** | Granite in the open, moss, antler and a wooden staff | Low, dry and wide | One stone set on another: a knock, then the settling |
| **Quill** | Glass, brass rings, the thin air high up | High and clear, with a deep recoil | A brass click, then something small thrown very far |
| **Wren** | A wooden crossbow, coins and tin, feathers | High-middle, short, no tail | A snap, then a tick wherever it bounces, each a little higher |
| **Shade** | Cloth, straw, thin steel, cold breath | Quiet, dry, above the voice | A breath in, and the cut comes out of the silence |
| **Rook** | A cast bell with a stone maul inside it, iron, leather | Low-middle, long tails | The toll. The only champion who rings |
| **Marrow** | Dry bone, sinew, gravel, her own breath | Middle, brittle, uneven | Bones rattle together, then stand up |
| **Kedge** | Old iron with a wooden crossbeam, wet hawser, mud, running water | Low, wet, heavy | The anchor biting: a dull clang, the rope slapping down after it |
| **Lumen** | Water, breath, a bowed glass rim | Middle-high, soft edges, no crack | A wave drawing in and letting go |
| **Ember** | Gas and flame, soot, a furnace's draught | Wide: a hiss on top, a body below | Air sucked in, then ignition |
| **Troth** | Gut and hemp cord, a walnut spindle, linen, breath | Low-middle, dry, close | One plucked note, played by both ends of a thread |

Three champions could be mistaken for one another in stone or metal, so each keeps to its own: Bastion *grinds* and
is wet with frost, Cairn *knocks* and is dry, Rook *rings*. Marrow's bones are never struck like Cairn's stones: many
small ones, not one large one. Kedge's iron is one great lump, dull and wet, where Bastion's is a dry chain; Lumen's water
is a glass and a breath, Kedge's a current with weight in it.

**Each ability has a shape in time**, so it is known by its outline even under other sounds:

- **Cairn.** Q: a roll that quickens, then a burst; harder with stone in it on a wall. W: a rumble for the half second
  it takes to rise, stopped by a slam; crumbling when it goes. E: earth opening, then a hollow draught at each mouth.
  R: a run of slabs, one after another, going away from him. Shield (passive): no sound of its own.
- **Quill.** Q: a glass dart; the split is one crack into two that part left and right. W: a long curve of air that
  swells as it comes round, and bursts. E: a mortar's thud and scattering dirt. R: a rising charge, then a torn,
  steady roar for as long as the beam holds. It is noise, never a held note.
- **Wren.** Q: a snap and a hiss; each bank ticks on stone. W: a coin spun up, a glint when a bolt takes it. E: cloth
  and a light foot. R: a heavier snap, then a clatter that runs from enemy to enemy.
- **Shade.** Q: a thin whirl, dry enough for four at once. W: to him, a breath; to enemies, nothing, since any sound
  would tell them which is real. The double bursts as straw and cold air. E: cloth snapping shut. R: a hush, then the
  four appearing one after another. Passive: a cold, close bite.
- **Rook.** Q: three blows on a muffled bell, each lower in weight and higher in pitch; on the beat the bell is
  unmuffled and rings true, so the ear learns the rhythm. W: the bell held and humming, then the biggest single stroke
  in the game when it answers. E: chain and air, a landing. R: the hum of a tower under everything; Knell is one low
  toll rolling away. Passive: the rings let go as one short chord.
- **Marrow.** Q: spikes cracking upward through gravel, then rattles gathering into something that stands. W: sinew
  drawn tight and let go, many small landings. E: a gasp pulled backwards, tearing. R: a circle of bones chattering,
  a low breath under it; a champion rising is the same rattle, larger.
- **Kedge.** Q: weight taken, then iron and air coming round; planted, it drags through mud. W: heaved off, the hawser
  running out faster and faster; it lands as two sounds, mud thrown up and the iron, whose one long low note carries off
  screen (`CARRIES` in `sounds.gd`), since where it stands matters. Hauling: three pulls on wet rope, and she hums. E: rope
  pulled round, a hard stop as it holds, nothing while it holds, a sag as it lets go. A dash it refuses (`e.held`) is a
  warning to whoever it happens to: a rope snapping tight, no note. R: the tide can be told by ear: it rises and comes nearer
  as it runs in, goes slack in a few drops, and breaks and falls away as it runs out. Attacks, steps and voice wait for her clips.
- **Lumen.** Q: a slow wave, in and out. W: water closing overhead, and opening again. E: a drop, half a second of
  drawing in, a ring going outward. R: a call that swells toward her; the throw ends in a wave breaking. The friend
  hears which it is: being ridden sinks and closes over them (`w.enter`, for them alone), being called rises, being
  thrown is a gust that lasts the flight. Where they will land the sea draws back under three knocks that close up,
  for the enemy who stands there.
- **Ember.** Cold casts are short and dry: a spurt, a puff, a gust. White-hot ones have the draught first and a body
  under them: Q a roaring lance, W ground that surges each time it burns, for its 4 s, E the blast left behind. The
  third stoke is a soft ignition that everyone near hears: a warning to step back. The mark of W smoulders until it
  goes, heavier when white-hot. R: flame sucked inward when he steals; what he casts then sounds as its owner's.
- **Troth.** Whoever is tied sounds: a pluck at one end, and the same pluck at the other a tenth of a second later. Q is
  D3, the friend's cord a soft A2, the Banns D2, and none has any pitch spread, or it wouldn't be the same note. The
  pair sounds again, softly, when the hurt of one reaches the other. Cord creaks at 60% of a thread's length and groans
  at 85%; a snap is dry, with nothing after it. Haul winds up for half a second and breaks off where the pull begins.
  The Banns: one drop of the knot, then a note for each person it ties. Her voice is only breath.

**Tones are rationed.** Rook's bell and Lumen's glass rim may hold a pitch, and say so with `sings`. The others get
theirs from noise and struck things. Rook's stays short of a second and a half except in his ultimate.

## 6. Events

Champion events are `<action>.<phase>`: actions `attack q w e r d f passive`, and phases

- `cast release impact detonate start land fire`, which any ability can have;
- `ready recast empower expire beat`: charges, recasts, empowered states, stacks reaching full; `beat` is also each
  tick of ground that goes on hurting;
- `rise enter exit wall slam bounce split`: walls and tunnels, shots meeting terrain;
- `swap hatch`: doubles and puppets;
- `held slack turn`: a dash or push that held ground refuses; a tide going slack, and turning;
- `settle`: the second half of a basic attack, for those who need one (`settling.gd`). It starts with the hit, its own
  silence before it included, gives way to anything, and stops when they walk off or wind up the next blow.
- `tie nail taut strain haul pull snap`: threads between people. The bank has one of each, so any champion with
  threads is heard.

The client plays them with their effects through `_vfx_play`. Everything else is decided in
`client/scripts/sounds.gd`, which watches the same facts the picture is drawn from:

- **Hits are two sounds.** The weapon's own (`attack.impact`), and under it what it landed on, at the target:
  `hit.cloth plate stone wood bone`. A critical strike adds `hit.crit`, and being hit adds `hit.own`. So
  weapons and materials combine without a file for each pair. Ticks of damage under about 1% don't knock.
- **Turrets** warn once (`turret.warn`) when their first shot is aimed at you, before it arrives.
- **Checked** by `client/tests/sounds_test.gd` (gold, levels, kills, deaths, trades, a turret's warning, what is
  aimed at us) and `client/tests/ambience_test.gd`.
- **Deaths** are the server's word (`died`), never a guess from a unit going out of sight. A structure that is
  gone fell, since structures are always in sight.
- **Held sounds** of things that can end early (Cairn's boulder rolls up to 2 s) are broken off by the event that
  ends them: `ENDS` in `sounds.gd`; a beam's roar goes with the beam (`beam_over`).
- **`cast`** is the start of a windup. An area that opens around its caster with a delay instead of a windup
  (Lumen's High Water) sounds its own `cast` as it opens. One thrown onto the ground has its `release` at the
  thrower, or, if the champion binds one, a `start` at its mark (the throw is then its `fire`).
- **A press can raise both `fire` and `release`.** Bind one: `release` for whatever is thrown or shot, `fire` for the
  rest. An event nobody binds falls back to the shared bank (`*.release`), except `fire`, which stays silent.
- **Threads** are told once a moment by `tie_fx.gd` (`moment`) and placed by `client/scripts/tie_sounds.gd`: a thread
  on you, or one you made, is on the Own bus, and an enemy's haul on you is a Warning. A haul of several threads is one
  sound. An end you can't see is silent. Checked by `client/tests/tie_sounds_test.gd`.
- **Buttons** all sound, without their panels knowing. Set the meta `sound` on a button for another
  event, or `""` for none. A control of ours does it with the signals `picked` and `refused`.

## 7. The mix

`client/scripts/sfx.gd`. Settings has Master, Effects, Interface and Ambience.

```
Master (limiter) ─┬─ Effects ─┬─ World       minions, steps, structures   ducks under Abilities
                  │           ├─ Attacks     others' attacks and hits     ducks under Abilities
                  │           ├─ Abilities   others' abilities            ducks under Own
                  │           ├─ Own         ours, what's aimed at us, kills  ducks under Warning
                  │           └─ Warning     a stun or root on us, our life low, a turret's aim, our death
                  ├─ Interface
                  └─ Ambience                                             ducks under Own
```

- **Ducking** is a sidechained compressor on each bus: 4 to 6 dB as a rule, 10 (our own) to 13 under the loudest warning,
  back in a quarter of a second. Godot's compressor turns down 2.08 times what its ratio says, so `ensure_buses`
  converts; before that a warning took up to 40 dB off everything else, and our own blows were gone for a second.
- **What's aimed at you** is heard like your own. An enemy's ability moves to the Own bus, with the highest rank, when
  what it's drawn as (a missile's path, an area, a wound-up blow, a beam) reaches you with a step to spare, or when it
  lands on you (`sounds.gd aimed`). It reads only what's on the screen, so it gives nothing away.
- **What a friend does with you** is yours to hear too: being ridden, called or thrown moves to the Own bus
  (`_carries_us`).
- **Two of the same champion:** a sound is yours if you are nearer to it than they are (`_nearer_us`).
- **Distance** is measured from what the camera looks at. Full loudness within 9 m, 4 dB down at the edge
  of the screen (15 m), then falling fast and losing its highs until it's gone at 34 m. Ultimates carry
  a third farther, and a falling structure is heard everywhere.
- **Hits on you** (`hit.own`) are felt at once, and thin out and step back under steady fire (`sounds.gd _hurts`): a blow
  of a tenth of your health or more always comes through.
- **What you must not miss** has a bus of its own, which everything else dips under, and is said whatever drew it: a
  stun or a root on you always sounds (`cc.hard`), also when it comes from a dash or a grab rather than a shot or an
  area; your health falling below 30% is a heartbeat (`unit.low`), told once until you're back above 45%.
- **An enemy's ultimate meant for you** is on that bus as well, from its first sound: while it's wound up at you (told from
  how its caster stands, `_wound_at_us`), when its shot, beam, circle or wall reaches where you are, and from the moment
  you walk or are thrown into one that has begun (`follow`). A stolen one counts as the thief's. A circle whose caster is
  out of sight is heard where it lies.
- **On a slow connection** the server tells you of a burst or a hit up to a round trip after it happened. It's shown and
  heard for its moment from when you're told (`effects.rs`, `missiles.rs`), unless it was already shown as foreseen.
  Each shot leaves the hand and hits, and each cast bursts, once on screen, however wrong the prediction was: what the
  server confirms keeps the key it was predicted with.
- **Voices:** 32 in the world and 10 flat. Each sound has a rank (step, minion, world, attack, ability,
  ultimate, vital; one more if it's yours). When voices run out, the least of rank, loudness and time left
  gives way, or the newcomer isn't started. One event holds at most four voices.

### Ambience

`client/scripts/ambience.gd` mixes beds by where the camera looks, and `sfx.gd bed` fades them.

| Bed | Where and when |
|---|---|
| `air.day`, `air.winter`, `air.night` | Everywhere: one of the three, by season and weather |
| `place.river` | Within 20 m of the river's bank; a third as strong in winter, half under ice |
| `place.forest` | Within 16 m of a wall, where the trees stand; silent in winter |
| `place.fountain` | Within 20 m of a fountain |
| `place.gorge` | The Bridge |
| `weather.rain` | Rain and storms, with thunder |

Each bed swells and sinks on two slow waves of its own, and no two loops are equally long, so the whole doesn't come
round again. Every 7 to 19 seconds a small sound plays near the camera: leaves (dry in autumn), a bough, pebbles, water,
snow sliding off a branch. None of them sounds like a person (no steps, no twigs snapping), because in this game a
rustle would read as an enemy. The beds are encoded at a lower quality than the rest (`LOOP_QUALITY`): they're long
and play at -36 LUFS or below.

### Checking the mix in a match

`--sound-record FILE.wav` saves the mix and each bus by itself (`FILE.own.wav`…), and `--sound-log` prints every sound
in the recording's own time. So each sound can be compared with everything else at the moment it starts. The log also
names every sound that found no free voice. `--link NAME` (`typical`, `mid`, `rough`…, or a round trip in ms) plays as over such a connection.

## 8. Not done yet

- Music.

## 9. Working on sounds

```
cargo run -p mftr-tools -- sfx build art                    # render every recipe that changed
cargo run -p mftr-tools -- sfx report --filter bastion/     # measure
cargo run -p mftr-tools -- sfx mask
cargo run -p mftr-tools -- sfx page --out sounds.html --old <an older art folder>
git archive ad18185 art | tar -x -C <somewhere>             # the first synthesizer's sounds, for --old
```

The recipe format is documented in `crates/mftr-synth/src/recipe.rs` and the generators beside it. In the
client, `--sound-log` prints each sound as it starts, with its bus and level, and `--sound-record FILE.wav`
keeps the whole mix.
