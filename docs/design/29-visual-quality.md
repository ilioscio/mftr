# 29 — Visual Quality: Audit, Options and the First Wins

An art-direction audit of the whole picture as the player sees it, a ranked list of what would
raise it most, and what has been built from that list (D91–D93). It builds on
[05](05-art-and-assets.md) (readability, budgets), [14](14-champion-art-direction.md) (champions),
[15](15-map-art-direction.md) (map) and [23](23-effects.md) (effects); those stay the rules.

**The owner's brief:** the best in the genre is still miles ahead of us in visual design and
execution. Find options that keep raising the quality of the map, champions, particles, weather,
lighting and textures, without costing weaker machines their frame rate.

## 1. How it was judged

Everything is judged at the real game camera: 56° pitch, 19 m up, about 69 pixels a meter at
1080p. A champion is about 130 pixels tall, a minion 60, a blade of grass 2 or 3. What can't be
seen there isn't worth a triangle or a texel. The same seeded match (seed 7, ten bots, spectated)
is shot from the same seven places on Crossroads (a mid-lane fight, two jungle paths, the river
with its brush, a base, a turret, the far lane) and three on The Bridge, in each season, in rain,
at night, at each preset, and close up.

## 2. The audit: where we stood

| | What the best do | What ours did |
|---|---|---|
| **Value structure** | Lane mid-tone and quiet, walls dark, units the brightest and most contrasted things on screen | Saturated grass and orange dirt as loud as the champions; jungle shadows nearly black |
| **Ground texture** | Hand-painted: brush direction, clumps, stones in drifts, detail at two or three scales with rest between | Airbrushed color patches with identical grey pebbles sprinkled evenly; grass a blurred green |
| **Edges between materials** | Tufts overhang the path, slabs break off | One soft airbrushed gradient, about the same width everywhere |
| **Material definition** | Stone, cloth, metal, skin and water told apart by how they take the light | One matte response for almost everything; water a flat teal pool with blobs and a white outline |
| **Light direction** | One painted key light, repeated in every texture, model and shadow | Right in the 3D light, absent from the ground's materials |
| **Grounding** | Occlusion painted under everything | Contact discs under units only; at Low, trees and turrets stood on the ground like stickers |
| **Champion separation** | Bright upper body, dark feet, a rim from the light | Evenly lit head to foot, and no rim: dark champions sank into the ground |
| **Color grouping** | Every season or place has one color script | The same neutral grade in every season |
| **Effects** | Shapes with a hot core, a colored body and a dark or soft edge, gone quickly | Good kit effects, but hits ended in an opaque cream-colored ball, and basic attacks and shields were flat discs |
| **Prop density** | Few, large, clear shapes; the lane empty | Good already |
| **Minions** | Three or four materials each, readable class by silhouette | Smooth one-color plastic; the silhouettes are good |
| **Interface over the world** | Bars, numbers and rings share one treatment | Good already; the rings are plain |

The bones were good: silhouettes, camera, prop placement, seasons and kit effects. What was missing
was mostly **surface and light**, and most of that is work that can be done once at load, not every
frame.

## 3. The options, ranked

Ranked by what a player would notice at the game camera for the cost. Cost is GPU time at 1080p on
the lowest preset (L, integrated graphics) and the highest (H). Size: S a day or less, M a few
days, L a week or more.

| # | Option | What the player notices | Cost L / H | Risk | Size | State |
|---|---|---|---|---|---|---|
| 1 | **Painted ground materials** (§4.1): grass, dirt, paving, rock, water and snow painted at load | The floor goes from airbrushed to hand-painted; most of every frame changes | saves time on both | Repeats, busy ground under units | L | **Built** |
| 2 | **Baked shade** (§4.2): what stands still shades the ground | Trees, rocks and turrets belong to the ground; Low has sun shadows for the first time | about 0 / about 0 | A shade that doesn't match the live shadows | M | **Built** |
| 3 | **Champions out of the ground** (§4.3): bright above, dark below, a rim from the key light, metal, cloth, skin and hair that differ | Champions pop, the more so the darker they are | about 0 / small | Washing out identity colors | S | **Built** |
| 4 | **Color script per season** (§4.4) | Each season has a mood; greens stop shouting; shadows are blue, not black | 0 / 0 | Team colors shifting | S | **Built** |
| 5 | **Light, not balls** (§4.5): hits, attack bolts, shields | Fights look like an effect artist touched them | 0 / 0 | Too much glitter in a wave fight | S | **Built** |
| 6 | **Grass that answers**: brush bends round whoever is in it, gusts cross the map | The brush feels alive | off / small | Giving away a hidden unit (it can't: only units you see bend it) | S | **Built** |
| 7 | **Champion materials in the forge**: painted folds, worn edges, trim and gradients baked into vertex color for every recipe at once (§4.8) | Clothes with folds and wear instead of flat fields of color | 0 / small | Muddying the clean color blocks | L | **Built** |
| 8 | **Minions with materials**: cloth hood, leather, metal and a painted face-shadow, per class (§4.6) | The thing on screen most stops looking like plastic | 0 / 0 | Team color must stay the largest mass | S | **Built** |
| 9 | **Telegraph interiors** ([23 §8](23-effects.md#8-next)): ground marks with depth and motion, exact edges | Abilities look expensive and stay honest | small / small | Hiding the edge | M | Milestone 3 |
| 10 | **Kit effects pass**: tunnels, wall ribbons, afterimages, spell shields, weapon trails, tethers | Every ultimate a moment | capped / small | Clutter in teamfights | L | Milestone 3 |
| 11 | **Softer forest** (§4.7): rounder tree crowns of leaf clumps, a broadleaf among the pines | The walls between lanes stop being repeated cones | small / small | Triangles: forests are instanced by the hundred | M | **Built** |
| 12 | **Structures with paint**: tone changes by stone, soot, edge wear, banners that move | Turrets and bases hold up next to the new ground | 0 / small | None to speak of | M | Open |
| 13 | **Weather that lands**: snow that gathers on the wind side, rain running off roofs, wet highlights on units | Weather changes the place, not only the light | off / small | Readability in storms | M | Open |
| 14 | **Hair and cloth in motion** at the shoulders and hem | Movement reads richer | off / CPU | CPU time for ten champions | M | Open |
| 15 | **Light shafts and ground mist** in the jungle | Depth between forest and path | off / 1 ms or more | Fog hides units; the Mobile renderer has no volumetrics | M | Open |
| 16 | **Screen-space occlusion or a Forward+ preset** | Small contact shadows everywhere | off / 2 to 4 ms | A second renderer to keep right; 1 to 3 give most of it | L | Not recommended |
| 17 | **Raising polygon caps** | Little at 130 pixels | small / small | Download size, forge time | M | Not recommended |

## 4. What was built

### 4.1 Painted materials (D91)

`mftr_client::materials` paints seven tiling layers when the client starts, on worker threads while
the menu comes up: grass, dirt, paving, rock, water, snow and leaves, 1024² texels over 8 m. There are no
texture files, so nothing is added to the download. It works as a painter would: grass is some
27,000 blades laid far to near, each dark at the root and lit at the tip; dirt is dabs of a dry
brush, then cracks where it dried, then stones in drifts with a shadow each; flagstones each have a
tone, a tilt and a worn middle.

- **Tone, not color.** A layer holds tone, a mask, openness and height. The season's palette still
  sets every color, so all three seasons and any new one come from the same paintings.
- **Light is painted in,** from the key light's own side.
- **Blades stand up the screen.** The camera never turns, so the grass is painted for the one
  direction it's seen from.
- **Edges by height.** Where grass meets dirt, whichever stands higher shows: tufts lean over the
  path and stones hold out in the verge.
- **No visible repeat.** Four broad noises in one texture tint and mix each layer (above Low, a
  layer is mixed with itself from elsewhere).
- **Water** has a bed seen through bent, light-netted shallows, ripples that take the light, and a
  foam lace that breaks up from the bank.

It replaces the per-pixel noise of D81, about ten texture fetches a pixel in place of up to sixty.

### 4.2 The still world's shade (D92)

`mftr_client::shade` bakes a map of the whole playfield as it's built, from the cliffs, trees,
rocks, bushes and structures: how much sky each spot sees, and whether the sun reaches it. The sky
part is always used, under live shadows too. The sun part is used only when shadows are off, so the
Low preset has soft sun shadows from the world at the cost of one texture fetch.

When a structure falls or rises again its shade is baked anew without it, on a thread, and swapped in
a moment later.

### 4.3 Champions, minions and monsters (D93)

In the shared model shader, so every recipe, minion, monster and shopkeeper has it:

- a fall of light from head to foot, scaled to each model's own height, cooler as it darkens;
- a rim on the key light's side, in its color, so it goes blue at night and dim under clouds;
- metal that mirrors a painted sky, skin that warms where light turns to shade, a nap on cloth, a
  band of light on hair, creases tinted rather than greyed.

### 4.4 Color script (D93)

Each season has a grade: summer green-gold with the greens held back, autumn amber over plum shade,
winter clean and blue in the shade. Shadows are lifted out of black; night keeps its mood but the
jungle can be read.

### 4.5 Light, not balls

`glows.gd`: a hit opens a star and a ring in the ability's own color for a quarter of a second,
basic attacks are bolts with a hot head and a tail in the shooter's color, and shields are clear in
the middle and bright at the rim. They're laid over the picture, not added to it, so they show on
snow.

### 4.6 Minions with materials

Each kind of minion is dressed in three or four materials instead of one: pleated robes and sewn
hoods in the team's color, still the largest mass, with an iron helmet, shield and shoulder plate on
the melee, a stole and a book on the caster, a leather apron, goggles and a gun shield on the siege,
and a fur ruff and tabard on the super. The model's painted tone carries the pleats and seams, so
dyed cloth has shade in it (`painted_accent` in the shared shader).

### 4.7 Foliage, rocks and the ground's litter

- **Crowns are built of leaves** (`Prop.leaf_clumps`): overlapping balls of broad leaves over a dark
  heart, lit above and deep below; what a neighbor hides isn't built. Pines are whorls of drooping
  boughs. A broadleaf stands among the pines, so a forest isn't one cone repeated.
- **Autumn turns.** The broadleaves and bushes have an autumn model and each tree its own tint from
  green-gold to rust; leaves gather on the ground at the foot of the walls. In winter the broadleaf
  is bare.
- **Rocks** take their strata and moss from the rock painting.
- **Drawn by the stretch.** Scenery is batched per 26 m of map, so only what's near the camera is
  drawn. Before, one batch held every tree on the map and all of them were drawn every frame.

### 4.8 The champion's finish

`mftr-forge`'s `finish.rs` gives every forged champion a last coat once it's dressed and settled, as
a miniature painter would, so official and player-made champions rise together:

- **shade** under collars, in hoods and between limbs, from short rays cast off every vertex;
- **worn edges**, strongest on metal, and darker creases;
- **hems** where cloth ends;
- a slow **drift** in tone and warmth.

The shader adds what's finer than the vertices, from the world's own noise texture: folds down cloth
and dapples on metal. It places them by where each vertex rests on the body (`CUSTOM0`), so they move
with the champion. Pale cloth is held back so the light has room to shape it. Eyes, brows, lips and
glowing parts are left alone, and hair only gets a soft depth. It takes about 0.1 s of a forge that
takes seconds, and the result is cached with the forge. It must come out the same to the last bit
every time (tested).

### 4.9 Champions up close

The menus show a champion at full screen height, four times nearer than the match does. Looked at
there, the ten had crumpled boots, torn hems and skirts drawn in between the legs. The causes, and
what was done:

- **Clothes go onto a body as one shape.** Fitting moved each vertex by the bit of skin nearest it,
  so a boot followed five toes at once. Now the moves are averaged over each piece, wider below the
  hips, and a small hard piece (a knee plate, a buckle) is moved and weighted whole
  ([22 §4.2](22-body-and-wardrobe.md#42-fitting-at-build-time)).
- **Boots have feet.** Six boots share one authored foot (`plates.foot`): a flat sole, a heel, a
  rounded toe. The ranger's boots were the skin of the toes, blown up.
- **What hangs together swings together.** A jacket's skirt under Rook's tabard takes the tabard's
  weights, and flecks of skin or lining up to 1.5 cm through a garment are hidden at the forge.
- **A shoulder guard hides nothing under it.** It moves with the shoulder, not the sleeve, so the
  cloth cut away under Shade's showed as a hole when his arm went up.
- **Skin enclosed by clothes goes too.** An armpit's crease faces the arm, not the sleeve, so it
  wasn't "covered", and came through a raised sleeve (`wardrobe::hide_enclosed`).
- **Rook's tabard** is cut from straight panels, each on two chains, one over each leg, and ends
  above the knee.
- **The edge light leaves the feet alone.** From eye height the top of a boot lies at a slant, and
  the rim light turned black boots tan.

Look at a new item with every base before it's done: the fitted copy should look like the authored
one.

### 4.10 Light on snow

Light added to white is white, so whatever a kit draws in light has to cover on snow, in a deeper color.
`vfx.gd`'s `snowy` says whether this view's ground is white (the catalog's is summer even in December):
rings then cover in their ramp's own colors, and Lumen's motes are drawn in deeper gold.
Trails behind things that fly are ribbons (`light_trail.gd`), which cover in every season.
Whoever Lumen throws is light all through, with a halo and such a trail; so is the small sun she rides as.

### 4.11 Rook's rings, spent

The blow that spends his rings rings a small bronze bell over the victim's head (`bell_toll.gd`): solid
metal with a dark lip and a clapper, clear of the health bar, its mouth tipped to the camera so its outline
reads. It swings from the blow for 0.6 s and throws off one wave for each ring spent, so three rings are
three waves. Nothing is drawn on the ground, since a shape there would say an area: the first version, a
see-through bell round the victim, was taken for one and hid both fighters.

### 4.12 The champions' effects, second pass

What every effect says first, in this order: whose it is (the edge, in the side's color), where it hits
(its true shape) and when (the fill). Only then may it say what it's made of.

- **Eruptions** (`erupt.gd`, `erupt.gdshader`; kits `ice`, `fangs`, `slabs`): solid crystals, bones and
  stones burst out of the circle that was hit, ringing its rim and leaning out, never past it. Each stands
  0.5 to 0.8 s. The shader works out the whole motion from when a piece was born, so nothing is written
  after that, and one kind is one draw call however many stand. Bastion's Rimeguard, his third blow and
  Shatter; Marrow's Raise and Curtain Call; Cairn's Rolling Stone and the earth over whoever is in his tunnel.
- **Motifs in strikes** (`motifs.gdshaderinc`): a strike's ground carries its champion's motif as an area's
  does: frost for Bastion, cracks for Rook and Cairn, stars for Quill. A beam winding up is drawn in the same
  grammar (it was a flat orange slab). Aim lines take the side's color; they were orange for friend and foe.
- **Veils** (`veil.gd`, `mist.gdshader`): four layers of drifting mist over a line at the exact radius, in the
  side's color. Clouds that run into each other show one outline.
- **Rimeguard** stands crystals round him, low before the camera and tall behind, growing with what he holds.
- **Rook's guard** is drawn at a bell's outline and bands only, and ends above the ground. His answer's
  waves run to its true radius.
- **Shots and hits** go from the champion's color to white only at the very middle. Smoke is ragged and
  breaks up; a soul keeps its folds and face.

### 4.13 Crowded fights

Judged on films of the same ARAM fights taken from both sides at once, in every season, at High and Low:

- An area's edge and a strike's are nearly the pure side's color, broader on snow. Gold (it holds whoever it
  catches) runs inside the side's color, so an area never stops saying whose it is. Blast rings with a true
  radius take the side's color too.
- Motifs are fainter than edges. Flames are running tongues; their noise is hashed in whole numbers, since
  the old one tore into blocks as the match clock grew.
- On snow an area's fill covers more: light added to snow is only white.
- Lumen's motes are a small cut star over a ring in the side's color; Rook's hoops are bell metal, which
  can't be taken for the gold of hard control. Damage numbers step aside for his bell.
- Shields are clearest in the middle, where the champion is. Vesper's mist keeps a little of her green.

### 4.14 The clothes a new champion starts from

The creator's 28 plain items were block-outs beside the official champions' clothes. They are sewn,
plated and trimmed like those now: [22, "The plain clothes"](22-body-and-wardrobe.md#the-plain-clothes-2026-12-25-the-creators-own-wardrobe-at-the-champions-level).

## 5. Cost

### 5.1 The first round (§4.1–4.5)

GPU milliseconds a frame, before and after, on Crossroads' mid lane with ten bots at 1920×1080
(`--perf-report 12`, summer, builds taking turns, two rounds that agreed within 2 %; Ultra on integrated once):

| Preset | AMD Radeon, integrated | | RTX 5070 | |
|---|---|---|---|---|
| | before | after | before | after |
| Low | 20.8 (45 fps) | **15.5 (60 fps)** | 0.39 | 0.37 |
| Medium | 43.5 (21 fps) | **30.7 (30 fps)** | 0.76 | 0.62 |
| High | 63.9 (14 fps) | **45.7 (20 fps)** | 1.12 | 0.85 |
| Ultra | 69.3 (13 fps) | **50.5 (18 fps)** | 1.33 | 1.03 |

Every preset got faster, by 26 to 29 % on integrated graphics, because fetches from paintings
replaced noise worked out per pixel. Compare the
columns with each other, not with [05 §9.1](05-art-and-assets.md#91-measuring-d81)'s table: that's another map and
view, and other work ran beside these.

### 5.2 The second round (§4.6–4.8)

AMD Radeon, integrated, summer, ten bots, the same method; "before" is the first round with the new
minions. The Bridge is 90 seconds of its first minutes with all ten champions in one lane. The new
kits had been merged into "after" and not into "before".

| Preset, view | GPU before | GPU after | Frame rate |
|---|---|---|---|
| Low, mid lane | 15.6 ms | **9.0 ms** | 58 to 96 fps |
| Low, over the forest | 17.4 ms | **12.5 ms** | 53 to 72 fps |
| Low, The Bridge | 16.6 ms | **12.8 ms** | 55 to 68 fps (1 % low 47 to 48) |
| Low, The Bridge in rain | 16.8 ms | **13.0 ms** | 53 to 67 fps (1 % low 40 to 48) |
| Medium, mid lane | 30.8 ms | **19.5 ms** | 30 to 47 fps |
| High, mid lane | 44.4 ms | **28.1 ms** | 21 to 32 fps |

All of it comes from batching the scenery by stretch of map. The new trees and grass have more
triangles, and with the old single batches they made Low a third slower.

### 5.3 Memory and download

The paintings take about 40 MB of video memory with their mipmaps, and the noise texture they
replace gave back 5 MB. They add nothing to the download.

### 5.4 Script work won back, and what the effects cost

Both builds run at once under the same load (one after the other can't be compared), ten bots, fps before and after:

| View | Preset, graphics | before | after |
|---|---|---|---|
| Crossroads, forest, summer | High, RTX 5070 | 129 | **177** |
| Crossroads, forest, winter | High, RTX 5070 | 102 | **134** |
| ARAM, the middle, summer (with §4.12) | High, RTX 5070 | 169 | **186** |
| ARAM, the middle, winter (with §4.12) | Low, RTX 5070 | 188 | **208** |

The time was in posing champions nobody sees and moving eyes nobody can make out. A champion out of the
camera's view keeps its animation's time and sounds, but its skeleton isn't written, so nothing poses or skins it;
eyes and blinks run within 12 m of the camera. The forest view gains most, since most champions are elsewhere.

At Low on integrated graphics (AMD Radeon), GPU ms a frame: the forest went from 17.0 (the old scenery) to **11.1** in
summer and from 19.5 to **10.4** in winter. The ARAM middle, before and after §4.12, is level: 19.3 to 18.2 and 13.3 to 13.5.

Rook's bell costs about 5 µs of script a frame while it hangs and two draw calls; an eruption 20 to 80 µs once
and one draw call for each kind standing. The first one of a match took 24 ms, for its shader: what a kit may
draw is now drawn once while the match loads (`vfx.gd` `_warm`).

### 5.5 The plain clothes

At Low on integrated graphics, ten bots in the ARAM, both builds at once: level. 32.8 and 32.6 fps before, 33.1 and
32.6 after; GPU 14.03 and 14.08 ms before, 13.86 and 14.00 after. (Two copies of one build differ by up to 0.4%. With other
work on the machine a pair can differ by 10% either way, so measure a build against itself first.) Those bots play the
official champions, which wear little of the plain set. The eight example champions, which wear most of it, went from 72,331
triangles together to 75,962 (5% more), each under 10,000.

### 5.6 The rings at the feet

Godot's own torus has 4096 triangles, and every unit stands on one. In an ARAM fight at Low on integrated graphics (up to
45 rings), with and without them in random order within one run: 13.39 ms of GPU time with them, 0.86 less with none, 0.87
less with coarse ones (`main.gd` `_hoop`, 384 triangles), 0.01 between two rounds of the same. They look the same.

## 6. Rules from here

1. **Judge at the game camera,** before and after from the same place (§1), in summer and in winter,
   at High and at Low.
2. **Anything that stands still is worked out at load.** Per-pixel work is for what moves.
3. **The ground stays the quietest layer.** If a champion's outline is lost, the ground is wrong.
4. **Low gets a cheaper version of the idea,** not its absence, wherever that costs one fetch.
5. **Effects are light with a core, a body and an edge,** never a flat, solid shape.
