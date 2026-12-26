# New Champion: Kedge, the Harborwoman

*Design on `claude/new-champion-1`; the engine's half is built (see [Built](#built-the-engines-half)), she and her anchor are modelled, her moves are borrowed. Numbers are* (start) *values at rank 1,
set by eye against the ten: not priced, not simulated.*

**The hook: she sets her anchor down, and every ability comes from where it stands.**

**Role.** Juggernaut: slow, very hard to kill, and terrible to stand next to. The ten have a tank who
throws people (Bastion), a warden who builds (Cairn) and a bruiser with a rhythm (Rook), and nobody who
simply wins the ground she's on. She also has no dash of her own: she gets anywhere fast only by hauling
herself to an anchor everybody saw land. Strong in a fight over one place; weak against whoever
won't come there. Difficulty 2.

**Who she is.** She moored ships by hand at a harbor that has since silted up. The last ship
left its anchor behind, and she's bringing it back. Fifty, broad, bow-legged, good-humored, and in no hurry.

## The kit

One rule for the anchor: it is **in her hands** or **planted**. Planted, everyone sees it, nobody can
hurt or move it, it blocks nothing, and it waits until she walks onto it or hauls to it. If she dies or
recalls, it goes with her.

| | Anchor in hand | Anchor planted | Numbers |
|---|---|---|---|
| **Passive: Dead Weight** | Basic attacks are slow and deal extra damage from her own maximum health | Bare hands: attacks 50% faster without the extra, she walks 30 u/s faster, and has 20% less armor and magic resist | +3% of her maximum health; 0.55 attacks a second. Taking it up again gives a shield of 8% of her maximum health for 3 s, once in 10 s |
| **Q Slew** | One slow, heavy swing in front of her; the flukes at its end hit hardest | The anchor swings round once where it stands | 0.45 s windup; in hand 300 u, 170°; planted a ring of 275 u; 70 (+60% bonus AD), 40% more in the outer 90 u; planted 70% of it, no sweet spot; cooldown 7 s |
| **W Let Go** | Throws it to a point, over anything: damage and a slow where it lands | **Again: Kedge.** She hauls herself to it hand over hand, over walls too, and has it in hand when she arrives | 600 u, lands after 0.6 s, 150 u wide, 60 (+50% bonus AD), slow 30% for 1.5 s; hauling from up to 1,000 u at 800 u/s, a root or stun stops her; cooldown 14 s, from when it's taken up |
| **E Holding Ground** | For 2.5 s nobody near **her** can dash, blink, be pushed or pulled | The same, near **the anchor** | 350 u, friend, foe and Kedge herself; walking is free; shown for 0.4 s before it holds; cooldown 18 s |
| **R Tide Race** | For 8 s water runs in a wide ring **toward** her: everyone walks faster along it and slower against it | The same, toward the anchor. **Again, once: the tide turns**, 0.4 s after everyone has seen it slacken, and runs outward | 800 u; 25% faster with it, 35% slower against it, nothing across it; both teams, minions too; no damage; cooldown 110 s |

**What Holding Ground refuses** (with kits-a and kits-b). A dash or blink doesn't start and isn't spent; one already
under way when it reaches the edge goes on.
A push or pull fails and its damage still lands; Troth's Haul fails too, its thread spent, and nobody is stunned for a
meeting that didn't happen. **Knockups still work,** straight up. Kedge's own haul is refused like anyone's, on purpose.
Rulings, as built: Cairn's wall rises and she stays off it; a tunnel takes nobody from a mouth on held ground; Vesper may
take wing (that's walking, over things); Lumen can't go into a friend, be sent a friend who stands on it, or throw one
from it, and stepping out of a friend goes only to their side; Shade can't trade places. A strike's step or kick and a
beam's recoil are left out, and the blow falls. It hits Bastion hardest, whose Q, E and R all move people: hence 18 s and a clear edge on the ground.

**The decision.** Every throw disarms her. The anchor in the enemy's midst holds ground she isn't
standing on, and until she gets there she's a soft, quick woman with her fists up.
**The skill test.** Turning the tide: in while they run, out when their help arrives. And Slew from two
places: throw, swing it there, haul in, swing again.
**Rule by rule** ([25 §1](25-champion-kits.md#1-the-rules)): five buttons, five jobs. Walls are something she throws over
and hauls over. Holding Ground is worth nothing against people who walk, and everything against those who fly:
it stops Bastion's punch and Wren's hops, and her own way in. The ultimate gives the fight a slope.

**Hard crowd control: none.** Only a slow, a field and a current. Everything she does can be walked out of,
which is what she pays for being so hard to kill.

## Counterplay

Watch the anchor, not her. While it's planted, hit **her**: she's soft and has lost her best attack. Stand off it and let
her choose between fetching it and fighting without it. Use your dash before the ring closes, or wait: it's
2.5 s in 18. In the tide go **across**, not against. Root her on the way in.

## How a bot plays her

Throws at whoever is slowed, busy or under her tower, then hauls if she would arrive with health to spare
and not under theirs. Slew from wherever the anchor has more champions in reach. Holding Ground when an enemy
beside it has a dash ready, never just before her own haul. Tide in at two or more who are leaving, out when she's
outnumbered. **Against her**, bots need two habits: go for her while she's bare-handed, and cross a current sideways.

**Built** (`mftr-bots`' `mooring.rs`), much as above. What building it settled:

- With somebody already in her face she keeps the anchor, for it's her best blow, unless it would land at her own feet
  and be back in her hands at once, with its shield.
- She hauls to it only when it stands by whoever she's after, the odds there aren't against her, and it isn't under their
  turret. A few steps off, she walks. With nobody about, she fetches it.
- She holds the ground on somebody whose kit has a dash that may be ready, never on people who only walk.
- Nobody's bots press a dash, an item's dash or a call that the ground would refuse.
- A tide is left sideways only with somebody close behind. Otherwise straight out is sooner over: 0.65 of the pace
  against 0.42 made good at 65 degrees.

## Look

**Silhouette.** Heavy build, a woman: the ten have three heavy men and no heavy woman. Wide hips and shoulders under
an oilskin cape cut short, sleeves rolled over great forearms, sea boots folded at the knee, a knitted cap, one thick
gray plait. The anchor is as tall as she is: old iron with a wooden crossbeam, a rope-bound ring, two broad
flukes. From above: a cross and a crescent, across her shoulders or biting the ground. The two states have to be told
apart from the whole outline, with no icon.
**Not a diver.** The first idea was a diver in a brass helmet, and it's dropped: a well-known champion elsewhere is a
giant in a diving suit with an anchor for a hook. Hers is never a hook, never on a chain, and drags nobody.
**Colors.** Oilskin in weathered ochre, tarred navy wool, rust, bleached rope. Signature hue **205**, dark sea-blue, always
with white foam or bleached rope, which carry it. (The page first said 222; see below.)
**Fighting style ([24](24-combat-styles-and-body-mechanics.md)): the docker.** Every movement is a lift: feet wide, hips
under the load, the back straight. She carries the anchor across her shoulders like a yoke and strikes by turning her whole
body under it, so the ends come round last. (Rook swings his weight and follows it; she never lets hers get away from her.)
Four blows: the crossbeam, the flukes, a drop off the shoulder, a shove with the crown. Bare-handed she's another person:
light on her feet, short clubbing forearms, an open slap. Taking the anchor up is the one movement that costs her: a breath,
a squat, a stand.

## Sound

Synthesized. In hand, the anchor is low iron that never rings: a dull knock with wood in it. Planted, it does ring,
once, long and far off, so its place is heard even off screen. Holding Ground is rope taking strain, then **silence** in the
low end until it lets go. The tide is filtered noise that rises while it runs in and falls while it runs out, so its direction
can be heard. She hums while she hauls.

**Made** (`art/champions/old/kedge/sounds.ron`, 33 sounds, 0.27 MB; [26 §5](26-audio.md#5-identities)): everything the
anchor, the ground and the tide do. While the ground holds nothing sounds; the rest of the match isn't quieted for it.
An armed blow is iron, oak and weight, then, quieter, the anchor hauled back onto her shoulders (`attack.settle`, 1.1 s
after the hit, cut if she walks off); with bare hands a wet sleeve and a forearm, no iron. Her steps, voice and death are
still borrowed. Until she has a model `kedge_sounds.gd` lays these
over the sounds of the moves she borrows.

## What it would take

- **The anchor as a thing of hers in the world, from which abilities are cast.** Small to medium: a new kind of summon, as
  effigies and souls are, so sight and ownership exist. The work is where a cast starts, its preview and range rings, the bots'
  aim, and a stand-in her own client shows for the moment before the server's anchor arrives. (Troth's planted spindle is only
  a thread's end and can't carry it.)
- **A zone every client knows and predicts with,** built once, for the field and the tide both. Without it a dash starts on
  screen and snaps back.
- **The field:** medium. Dashes, pulls and knockbacks start in about ten places in the sim, blinks in others; each asks.
- **The tide:** medium to large, and the riskiest. Speed is one number for a body today, used in 17 places, bots included; here
  it depends on heading. A cheaper form feels nearly the same: enemies walking away from it are slowed, allies walking to it
  are hastened. I'd build that one first and see whether the full current is missed.
- All three change the wire. Teaching the bots may take longer than the rules (it did for Troth). An attack with two forms;
  limits, prices, tooltips, tests. A champion pack: a heavy woman's outfit, the anchor in hand and planted, about 24 clips
  (two sets of idles, runs and attacks), effects, sounds, icons.
- The field and the tide would both fit the creator's library if Kedge is dropped.

**Tried before any model** (`--kedge-lab`, a rough blockout and anchor over ten-bot fights; winter and summer, High and Low,
the river). What it changed:

- *Hue 222 failed.* Laid thinly over snow or dirt it turns violet, Quill's and Marrow's color. 205 reads as water; the wash on
  the ground leans 10° further to green (195) and is dark, for warm dirt pulls it back to mauve. That is close to Bastion's
  195, so blue alone must never say "Kedge": his is pale ice, hers dark water with foam or rope.
- *The tide has to be quiet.* A first form in unbroken lines of foam covered the screen like lace for its eight seconds. Now
  separate chevrons point the way the water runs, bright near the edge and faint in the middle. A still picture tells the
  way. In the river the wash can't be seen, and the edge and chevrons do the work alone.
- *The field is a mooring rope,* pegged down round the anchor. It stands still, so it isn't taken for the tide it may lie in.
- *The planted anchor lies as anchors bite:* one fluke in the ground, the other in the air, its crescent always turned to the
  camera. Driven in upright, it was a plank and two scraps from above.
- *It needs a ring and a pennant in its side's color.* In the middle of a melee it's hidden behind bodies, Bastion's most.
- *The two states pass by outline alone,* from three sides, standing and running, next to Rook and Bastion. The yoke carry
  is the clearest, so idle and run both use it; the anchor held in front is only for blows.

**The anchor through bodies** (`seen_through.gd`). Where somebody hides it, its shape is drawn over them faintly in its
side's color, with a stronger line round it; in the open nothing changes, and health bars stay on top. It's Troth's rule for
threads (full in the open, faint over bodies), but a thread is flat and can be drawn twice, while a solid thing would tint its
own front. So this is drawn only where something is in front (inverted depth test), each pixel once (stencil). The line is
0.75 where a thread is 0.38: a thread brings its own black and chalk, one plain color that faint is lost on Bastion's stone.

**What it costs** at Low on integrated graphics (AMD Radeon, 1440 x 810 for a 1080p window), each piece switched on and off
in random order within one run (`--kedge-lab cost`), a frame of 9.2 ms in summer and 8.5 in winter:

| | summer | winter |
|---|---|---|
| Tide Race | +0.69 ms (was 1.07) | +0.67 ms |
| Holding Ground | +0.14 | +0.13 |
| the anchor, seen through bodies | +0.03 | +0.04 |
| all three at once | +0.77 | +0.82 |

The tide's soft parts are worked out at the corners of its disc (`kedge_fx.gd`), and its torn foam only where there is foam.

## Built: playable, with her body and anchor

She can be played in a match with her own body, clothes, anchor and stance, but borrowed moves
for her abilities (`art/champions/examples/kedge.champion.ron`), her own sounds and all her own effects:

    .\scripts\play-local.ps1 -Join -ServerArgs '--scenario','aram','--bots','9','--champion-file','art\champions\examples\kedge.champion.ron' -ClientArgs '--champion-file','..\art\champions\examples\kedge.champion.ron','--champion','Kedge'

(The client starts in `client`, so its path goes up one.)

**What a match shows** (`kedge_fx.gd`). The anchor hangs from her hand until she throws it, flies over
everybody's heads and stands where it lands; her planted Slew swings it round once there. A rope is laid
round held ground and runs back when it lets go. The tide spreads, stands slack while it turns, and runs
the other way. Hauling in, she goes along the rope, and it isn't told as a dash. Whoever's dash is refused
gets a loop of rope pegged round the feet, "HELD" over the head and the sound, at the press; others see it
smaller.

**The anchor's mark.** In a crowd the outline wasn't enough: at full game size the anchor was hard to find.
So a planted anchor carries a disc in its side's color with a white anchor on it and a line down to the
spot, over the bodies, the bars and the damage numbers. It's always there, not only when something hides
the anchor: a mark that comes and goes would say something happened. It lands large and settles in 0.35 s.

Looked at as a stranger would, full-size pictures of ten-bot fights in summer, where the eye goes first:

| Fight | Whose | First | Then |
| --- | --- | --- | --- |
| Eight champions, Bastion on top of it | enemy | the red disc | the golden beam |
| In a purple pool | ally | the disc | |
| Open lane | enemy | the red disc, with the pennant | |
| The densest, golden area and numbers | ally | the golden area | the disc |
| Mid-size | enemy | the red disc | |

An anchor that isn't in view is on the minimap instead, a small one in its side's color. An enemy's is there
only once somebody on our team has seen it.

The mark costs +0.02 ms at Low on integrated graphics, which is within the noise.

**Her body and clothes.** A recipe on the heavy feminine base (`looks` in her champion file) in seven new
wardrobe parts, which fit all four humanoid bodies and are in the creator for everybody: `head.knit_cap`,
`hair.plait`, `shoulders.oilskin`, `torso.dock_jersey`, `arms.docker_wraps`, `waist.rope_belt`, `feet.sea_boots`.
Ochre over navy with pale cuffs is hers alone among the eleven, and it's what the eye finds from the game's camera.

**Her anchor** is a prop of its own (`art/props/kedge_anchor`), the same one in her hands, in the air and in
the ground: rust climbing the iron, broad flukes with worn edges, a wooden crossbeam in iron bands, a ring
served in rope with a frayed end, barnacles at the crown. She has 12,503 triangles and it 1,404: 13,907
together, under a champion's cap of 14,000. Planted it costs +0.04 ms at Low on integrated graphics.

**How she moves** (24 §3, "the docker"; `art/library/docker`). The anchor lies across her shoulders and she turns under it:
its ends come round last and carry on after her. Four blows in turn: the crossbeam, the flukes the other way and further,
a drop off the shoulder with her weight behind it, a shove crown first. Each ends with the work of getting it back up. Thrown, she's
another woman: fists on her hips, long springy steps, short clubbing forearms, an open slap. Both sets have their own idle, ready
stance, walk, run, fast run and four attacks; which one plays follows what the player sees in her hands, and a blow ends with
the hands it began with. In menus and portraits, which show no anchor, she stands with empty hands.

**Not there yet.** Her abilities' own moves: they are borrowed until she's approved, and the anchor lies in them wherever the
lender's weapon did. From behind, with an arm drawn back, a sliver of jersey still shows through the cape at the armpit. The left fist
leaves the shank by up to a hand's breadth for some frames of a lift overhead.

## Built: the engine's half

`mftr_sim::anchor` has the effects and rules, `world::mooring` plays them; her numbers are a test's file,
`crates/mftr-sim/tests/kedge.ron`. What the page left open or the build changed:

- **The ground stays where it was made.** Holding Ground and Tide Race cast with the anchor in hand lie around where she
  stood, and don't follow her. So their edge is fixed, every client knows start and end, and a refusal is seen at the press.
- **Pressing haul while the anchor is in the air** waits for it to land. A swing asked of an anchor in the air falls when it does.
- **The tide is the simpler one:** her side walks in faster, the other walks out slower, within 60 degrees of straight; turned,
  the other way round. Nothing in the middle 60 units. The full current needs one condition changed in `anchor::current`.
- **Two numbers break the ten's dodge rule (D10)** for who stands in the middle: Slew gives 0.80 s where 1.06 s (in hand) and
  1.44 s (planted) are needed, Let Go 0.85 s where 1.06 s is. They're filed as not meant to be dodged from the middle, only
  from the edge. To meet the rule instead, Let Go needs 0.82 s in the air or a radius under 80 units; the ring can't, at that size.
- **Prices** are guesses still. In Veteran bots' hands she wins 40% of Classic matches (240; 44% in a lane, 31% in the
  jungle, which they now leave to others) and 22% of ARAM ones (120). How much of that is her and how much them isn't known.

**Risks.** A field that refuses dashes can feel like a broken button, so the refusal must be seen and heard. The Banns also
keeps people near a point, but it's a fence that hurts and this a slope that turns: the tide must never hold anyone or deal
damage. Two attack sets cost clips and bones (the cap on extras is 32). No hard crowd control may leave her too easy to walk
away from.
**Names:** a kedge is a light anchor a ship is hauled forward by. I know of no MOBA champion called Kedge, but haven't searched.

**Asked:** kits-a and kits-b both find the hook new and buildable, and nothing they have or plan competes. Sizes are their
estimates from reading the engine; nothing has been tried. Nearest neighbors: Rook's first toll is also a wide swing (hence
one slow blow with a sweet spot, no combo), and Bastion's chain also hauls him (hers goes only to her own anchor).
