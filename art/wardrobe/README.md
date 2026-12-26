# The wardrobe (22 §4, BW5)

Clothing, armour and accessories for the humanoid builds, each **authored once** and fitted to
all four humanoid bases (slim and heavy, masculine and feminine) when the bases are built.

## An item

`<slot>/<name>/` holds:

| File | What |
|---|---|
| `item.ron` | `id` (`<slot>.<name>`), `slot`, `name`, `layer` (`under`, `over`, `armor`, `accessory`), `accent` (it shows the team color), `rigid` (a plate: little of the body's growth); `sleeves` (a torso item with sleeves, fitted to the arms too); `on_cloth` (belts, buttons and buckles that lie on the garment: they are put back on it after the fit and take its weights and shapes, so the cloth never comes through them); `binds` (what lay on the bare skin, like rope round a forearm, is laid on it again after the fit, not held off it as armor is); `hides` (body bones whose skin the item replaces outright: a great helm's `head`, a stone fist's `hand_l hand_r`, a mask's nose and lips); `hold` (a bone: what stands off the body, like a quiver's arrows, rides it whole rather than following the arm under it); for a hanging item, its spring-bone chains (below); for a **held** item (a weapon), `grip` and its frame (below) |
| `item.blend` | One mesh object, `item`, authored around the **reference body**: `body_male` in `art/creator/bodies/body_source.blend`, standing as it is there. Faces use materials named for the material slots (`cloth`, `metal`, `accent`…); the color attribute `Col` holds its paint regions (linear colors: 0.26 shows as a pale 0.55), its alpha the occlusion. Vary a surface with grain in the alpha (`plates.grain`), not with more colors: each distinct color is a region the creator repaints. |
| `build.py` | Optional: what makes `item.blend`. A sewn garment's pattern (`mftr_blender.sewing`). |

## Making one

- **Sewn cloth** (shirts, tunics, skirts, coats, robes): write its pattern, flat panels and
  seams, in `build.py`, and run it with Blender:

  ```
  blender -b --python art/wardrobe/torso/tunic/build.py
  ```

  Blender's cloth simulation sews the panels onto the reference body; the folds and the drape
  are physics (D77, M1). The result is welded, trimmed at its open edges and lined there.

  A panel may have its own color (`sewing.Panel(color=…)`): a ranger's tunic's cream sleeves on
  its green body. Each color is a paint region of its own.

  The trims are cut along their own line, a set width from the open edges, so they run smooth
  beside the hem; only the garment's real openings are lined and rimmed, not the trim's line.

  A garment worn over another (`Garment(over=[…])`: a skirt's tails over the skirt) is
  simulated on the body alone and then laid over it, each point out along its level line from
  the body's middle to just past the other's outside: as colliders in the sim, the tails caught
  on the skirt and bunched at the waist.

  `sewing.build_ironed(garment, path, triangles)` is the way to finish one now: it irons the
  sim's crumples out and keeps its folds, thins the middle of the cloth and leaves the edges,
  evens the hems and trims them. Give the garment `budget=sewing.WHOLE` and say the triangles
  there. (`sewing.build` is the older finish; the veteran's gambeson still uses it.)

  **Sleeves** aren't sewn on. Sew the body with its armholes open, draw the waist in, then
  `sewing.loft_sleeves(obj, body, end, width)` grows even rings from the armholes down the arm:
  flat sleeves simulated this coarsely tear at the armpit and end in points. Each point
  remembers how far down its sleeve it is, and the fit carries, weights and shapes sleeves by
  the arm alone, so a cuff beside the hip never sticks to it.

- **The plain set** (`basics.py`): the 28 items every new champion starts from, in one file, a
  function each: `blender -b --python art/wardrobe/basics.py -- torso.robe feet.boots`. It
  writes their `item.blend`s; `inner="edge"` gives a plate thickness only at its rim, where it
  shows.

- **Modelled** (armour, accessories): model it in Blender around `body_male` and save it as
  `item.blend`, the object named `item`. A hard object can also be built by its `build.py`
  (the ranger's quiver), its strap laid on the body's surface.

- **Shells** (boots, bracers, gloves: close-fitting, not cloth): a region of the reference
  body's own skin, lifted off it, smoothed, enveloping the body under it, thickened and colored
  by region (`mftr_blender.shell`). The item's `build.py` says which region and how.

- **Plates** (breastplates, gorgets, a boot's shaft, pauldrons, knee cops: hard, standing off the
  body): `mftr_blender.plates`. *Lathed* round an upright axis through the body, or a *tube*
  round a path through it (a foot, heel to toe): rings of rays find the skin, each point stood
  off it, smoothed into a plate; its edges and bands are the grid's rows, straight lines rather
  than the low-poly reference body's facets. *Domes* (an ellipsoid's cap) and *strips* of them
  for pauldrons, their lames and knee cops. See `shoulders/veteran_plate/build.py`. *Ribbons*
  are straps laid on the body as seen from the front (a collar's laces); a face whose color is
  `None` is left out. Closed pieces (a spike, a kunai) are finished with `thickness=None`:
  turned out each on its own, not thickened. Held and head items are modelled with the armory's
  `Kit` (`mftr_blender.armory`); `Kit.branch` bends a tube along a path (an antler, a root).

Then rebuild the bases (`art/creator/humanoid_*/build.py --export`), or only what you changed
(`-- --export --only torso.robe,feet.boots`: seconds instead of minutes; the other parts stay as
they are, a new part joins them, and a part's own chains come with it). `mftr_blender.wardrobe`
fits every item to every base:

1. carried onto the female body (same topology as the male) for the feminine bases;
2. carried onto the base, through each body vertex's place on its source body;
3. pushed out to its layer's distance from the skin. A torso, waist, legs or back item ignores
   the arms below the shoulder: it hangs beside them. A `shoulders` item keeps only the shoulder
   caps (fitted and weighted): a pauldron rides the shoulder, but a cloak's side doesn't follow
   the elbow or the hand;
4. weighted from the body under it, the body's helper bones included, so it follows the body
   sliders and the sculpting.

In the base it is a catalog part flagged `covers`: the forge hides the body under it by its
geometry (`mftr_forge::wardrobe`). Worn together, an outer item is pushed clear of an inner
one, except over boots, bracers and gloves (the `feet`, `arms` and `hands` slots): what's under
them is tucked in instead.

## Swinging (22 §4.5, BW6)

What hangs swings on **spring-bone chains** of its own (`mftr_blender.chains`), which the client
simulates with Godot's spring bones, with the body as colliders (`client/scripts/springs.gd`):

| `item.ron` field | What |
|---|---|
| `chains` | how many chains: round the hips (a skirt, a coat's skirts) or across the back (a cape) |
| `chain_turn` | where the first is, or the middle of an arc, in degrees round from the front (180 is the back) |
| `chain_arc` | optional: the chains spread across this many degrees instead of all round |
| `chain_from` | the bone they hang from: `pelvis` (the default; they start at the hip joints) or `chest` |
| `swing` | how much of the hem they carry (1: all; the skirt's 0.6 leaves the rest following the legs; an ankle robe closed in front wants 0.2 or less, or a running knee comes through it) |

Each chain is two bones laid down the garment where it settled, and the item's vertices below
where they start blend onto them. Hair marks its hanging lock sets in `groom.py` instead
(`Locks(chain=…)`): a tail's chain, or loose hair's (`split`: a chain each side and down the
back). The base carries every item's chains; the forge keeps only the worn ones', 32 bones at
most (a coat, a skirt and long hair together fit). Past that, the innermost garments go still
first.

## Items

| Item | Slot, layer | How | Triangles |
|---|---|---|---|
| `torso.linen_tunic` | torso, over | sewn: front and back, mirrored; four chains round the hips | 1,343 |
| `legs.wool_trousers` | legs, under | sewn: four panels, crotch extension | 952 |
| `torso.sleeved_shirt` | torso, over | sewn: front, back, sleeves along the arm | 1,209 |
| `waist.wrap_skirt` | waist, over | sewn: front and back, flared; four chains round the hips | 1,194 |
| `back.long_coat` | back, armor | sewn: back and two open fronts, mirrored; four chains round the hips | 1,991 |
| `back.travel_cape` | back, armor | sewn: a flared back panel on a collar round the neck; three chains from the chest | 1,180 |
| `torso.ranger_tunic` | torso, over | sewn: green body to the upper thigh, cream sleeves, teal trims; four chains round the hips (Vesper's) | 1,922 |
| `shoulders.ranger_cloak` | shoulders, armor | sewn: a cloak off the left shoulder on a leather collar and pauldron, lined all over; three chains from the chest (Vesper's) | 1,260 |
| `back.ranger_quiver` | back, accessory | modelled: leather, steel bands, teal-fletched arrows, a strap across the chest; held on the chest (Vesper's) | 545 |
| `feet.ranger_boots` | feet, over | shell: knee-high leather, a flared cuff, an ankle strap, dark soles (Vesper's) | 1,204 |
| `arms.ranger_bracers` | arms, over | shell: leather forearms, two teal bands, flaring at the elbow (Vesper's) | 864 |
| `torso.veteran_gambeson` | torso, over | sewn: padded brown, a high neck, long sleeves to the wrist, bound in dark leather (Rook's) | 1,638 |
| `shoulders.veteran_plate` | shoulders, armor | plates: an iron breastplate and backplate, open at the sides, a gorget, crimson-lacquered pauldrons with brass rims over two lames each; rigid (Rook's) | 2,200 |
| `waist.veteran_tabard` | waist, armor | sewn: long crimson panels front and back from a band at the waist, open at the sides, lined; two chains (Rook's) | 904 |
| `feet.veteran_boots` | feet, over | plates: heavy leather tubes from heel to toe and shafts to under the knee, two iron bands, an iron toe cap, thick soles, domed iron knee cops (Rook's) | 1,684 |
| `offhand.ranger_bow` | offhand, held | modelled: a tall recurve, flat wide limbs, a leather grip between silver bands with a teal stone, silver caps, teal-glowing tips, the string; bones that draw with Vesper's shots (Vesper's) | 472 |
| `head.priestess_circlet` | head, accessory | modelled round the slim feminine head: a gold band at the brow, a sun stone in a gold setting, a double halo of sun gold floating behind the head; worn on the head bone, scaled to each base's (Lumen's) | 440 |
| `torso.priestess_bodice` | torso, under | sewn: white linen on narrow straps to just below the waist, edged in ivory (Lumen's) | 1,065 |
| `shoulders.priestess_collar` | shoulders, armor | plates: a sky collar round the neck and over the shoulders, a gold rim, a sun stone; gold laces down the front in a V to a second stone at the waist; rigid (Lumen's) | 664 |
| `arms.priestess_sleeves` | arms, over | plates: gold armlets on the biceps; ivory sleeves belling open from the elbow to the wrist, a gold band, a sky hem (Lumen's) | 576 |
| `waist.priestess_skirt` | waist, over | sewn: white linen from the waist to mid-shin, flaring, a gold hem; four chains round the hips (Lumen's) | 1,148 |
| `back.priestess_tails` | back, armor | sewn: a sky sash round the waist, three white tails finely edged in sky, down the back and behind each hip to above its hem, laid over the skirt; a chain down each (Lumen's) | 1,072 |
| `feet.priestess_boots` | feet, over | plates: soft ivory leather to above the ankle, thin pale soles, two gold straps across the foot, a gold cuff and anklet (Lumen's) | 772 |
| `weapon.lantern_staff` | weapon, held | modelled: a pale shaft shod and banded in gold, a sun ring with rays round a caged lantern burning sun-white; held as the staff (Lumen's) | 544 |
| `head.shadow_hood` | head, over | plates round the slim masculine head: a tall indigo hood closed under the chin, a violet rim at the face, sweeping up and back into a point; worn on the head bone, scaled to each base's (Shade's) | 620 |
| `face.shadow_mask` | face, accessory | plates round the slim masculine face: a smooth black mask from the brow to under the chin, two slits of violet burning at the eyes; worn on the head bone (Shade's) | 284 |
| `torso.shadow_jerkin` | torso, over | sewn: close indigo cloth, a round neck scooped in front, long sleeves, a hem over the hips, bound in black (Shade's) | 1,242 |
| `shoulders.shadow_guard` | shoulders, armor | plates: a dark steel dome on the right shoulder only over one lame, steel-rimmed, three spikes rising up and back; a black strap across the chest and back; rigid (Shade's) | 382 |
| `arms.shadow_wraps` | arms, armor | plates: grey-violet wraps round the forearms between black bands, a dark steel plate along the outside of each (Shade's) | 728 |
| `waist.shadow_belt` | waist, armor | plates: black leather round the hips over a team-colored band; a strap round each thigh with three kunai, points down (Shade's) | 772 |
| `back.shadow_scarf` | back, armor | plates: violet cloth rolled round the base of the neck, two long tails laid down the back; a chain down each (Shade's) | 440 |
| `legs.shadow_leggings` | legs, under | sewn: the wool trousers' pattern, narrow down the leg, black, to the middle of the calf (Shade's) | 1,144 |
| `feet.shadow_boots` | feet, over | plates: soft black leather, two wraps across the foot, shafts wound in wraps to the middle of the calf (Shade's) | 836 |
| `weapon.shadow_blade` | weapon, held | modelled: a long curved blade held forward past the knuckles over a dark steel guard, its outer edge burning violet, a wrapped grip and a violet stone (Shade's right hand) | 154 |
| `offhand.shadow_blade` | offhand, held | the shadow blade mirrored, for the left hand (Shade's) | 154 |
| `offhand.distaff` | offhand, held | modelled: a forked walnut staff as tall as she is, a fat bundle of jet thread with chalk turns between its tines, a bone foot; carried upright (Troth's) | 888 |
| `weapon.spindle` | weapon, held | modelled: a walnut shaft, an iron point, a bone whorl, jet thread and a loop of cord (Troth's) | 652 |
| `head.braid_crown` | head | modelled: a thick braid pinned up round the head, two bone pins; worn over short hair (Troth's) | 1452 |
| `shoulders.cord_coil` | shoulders, armor | coils of jet and chalk cord over the right shoulder and across the chest, one knotted end (Troth's) | 1296 |
| `waist.pleated_apron` | waist, armor | undyed linen in knife pleats to the ankles, bound in jet and chalk, a team-colored band under cords; swings on 4 chains (Troth's) | 2352 |
| `head.cairn_antlers` | head, accessory | modelled (the armory's bending tubes) on the heavy masculine head: great branching antlers of weathered bone from the brow, three tines on each beam, emerald beads set in a burr at each root; worn on the head bone, scaled to each base's (Cairn's) | 640 |
| `shoulders.stone_mantle` | shoulders, armor | plates: granite slabs over the chest and the back up to the neck, a granite pauldron over each shoulder above a slab, moss over whatever looks up; rigid (Cairn's) | 840 |
| `torso.bark_cuirass` | torso, over | plates: strips of bark close round the chest and the belly on a leather band, open under the arms top to bottom (the arms pass there), lower at the back (under a cloak's top), an emerald in a granite boss at the breastbone; rigid (Cairn's) | 936 |
| `arms.bark_bracers` | arms, armor | plates: a leather sleeve round each forearm, bound at both ends, strips of bark over all but its inside (Cairn's) | 904 |
| `waist.bark_kilt` | waist, armor | plates: a broad leather belt over a team-colored band; bark slats hanging from it to above the knee, each its own shade and length, flaring clear of the thighs, moss over their tops (Cairn's) | 832 |
| `back.moss_cloak` | back, armor | plates, cast from behind onto the body in Cairn's cuirass and kilt: moss-green wool from under the mantle to the calves, hanging straight from the furthest point above, its hem torn into points; three chains (Cairn's) | 584 |
| `feet.bark_greaves` | feet, over | plates: brown leather boots to under the knee, a strap across the foot, a greave of bark strips over each shin (Cairn's) | 908 |
| `weapon.warden_staff` | weapon, held | modelled: a gnarled, wandering shaft of dark wood, knotted, wrapped at the grip, four twisted roots at its head holding a glowing emerald (Cairn's) | 628 |
| `head.flame_crest` | head, accessory | modelled (the armory's bending tubes) on the slim masculine head: tongues of fire from the hairline to behind the crown, sweeping up and back, white-hot at the roots to ember red at the tips; worn on the head bone, scaled to each base's, over a buzz cut (Ember's) | 880 |
| `shoulders.ember_collar` | shoulders, armor | plates: a band round the neck's base with a gold brooch; tall soot-black petals rising round the back of the neck and flaring clear of the head, lined in ember red, cut into flame-like points; ember-red lapels in a V and two rows of gold buttons; rigid (Ember's) | 1,136 |
| `torso.ember_coat` | torso, over | sewn: the shadow jerkin's pattern a little longer, charcoal, long sleeves, edged in ember red, roomier sleeves (Ember's) | 1,254 |
| `arms.ember_sleeves` | arms, armor | plates: the priestess's sleeves without the armlets, flaring wider: charcoal bells from the elbow, a gold band at the top, the ember-red lining and a glowing cuff at the hem (Ember's) | 864 |
| `waist.ember_sash` | waist, armor | plates: an ember-red sash over a coat round a team-colored band, a round gold buckle with a flame stone (Ember's) | 480 |
| `back.ember_tails` | back, armor | plates, cast from behind onto the body in Ember's coat as the moss cloak is: two charcoal tails from under the sash to the backs of the knees, narrowing, a vent between them, ember-red edges, a gold hem; a chain down each (Ember's) | 440 |
| `feet.ember_boots` | feet, over | plates: Shade's boots' build plain, soot black to under the knee, fuller at the top, a gold hem, closed points past the toes, a shallow gold cap over each knee (Ember's) | 1,000 |
| `head.marrow_hood` | head, over | plates round the slim masculine head: a deep plum hood set back so the face shows, roomy over the crown, a heavy rolled rim of lighter plum round the opening, its peak drooping over the back of the head to behind the nape; worn on the head bone, scaled to each base's (Marrow's) | 1,048 |
| `shoulders.grave_shawl` | shoulders, armor | plates, each ray cast in from outside (over the arms, not between them and the chest): grave-grey wool round the neck and over the shoulders, to the chest in front and a long point down the back, its hem torn into points of their own lengths and darker; a bone toggle at the throat (Marrow's) | 956 |
| `torso.marrow_robe` | torso, over | sewn: the shadow jerkin's pattern with the ember coat's roomy sleeves, plum, over the hips, bound in darker plum (Marrow's) | 1,254 |
| `waist.bone_corset` | waist, armor | plates: black-plum leather from the hips to under the chest over a team-colored band, a ribcage of bone over its front (a breastbone, four pairs of ribs curving down round the sides, the lower ones opening an arch); a skull lantern with burning eyes on an iron chain at the left hip; rigid (Marrow's) | 1,342 |
| `legs.rag_skirt` | legs, over | plates, as the bark kilt's slats: eighteen strips of plum, darker plum and grave grey from the hips to the shins, each its own length, torn on a slant, overlapping, flaring clear of the seat; four chains round the hips (Marrow's) | 792 |
| `weapon.bone_staff` | weapon, held | modelled: a shaft of black wood shod in iron, crooked over the hands and near straight below them, a plum wrap at the grip, a horned skull at its head with magenta fire in its eye sockets and ram's horns, bone charms on cords under it (Marrow's) | 770 |
| `head.astronomer_hat` | head, over | modelled (the armory's lathes and bending tube) round the slim masculine head: a wide deep purple brim, a tall crown bending back to a point, a violet band, brass goggles with glowing lenses on it, a star at the tip, leaning back; worn on the head bone, scaled to each base's (Quill's) | 794 |
| `shoulders.astral_capes` | shoulders, armor | plates, the grave shawl's build: two short violet capes, the upper one shorter and further out, hemmed in darker violet; violet lapels in a V and two rows of brass buttons (Quill's) | 1,304 |
| `torso.astral_coat` | torso, over | sewn: the ember coat's cut, deep purple bound in violet (Quill's) | 1,254 |
| `waist.astral_belt` | waist, armor | plates: brown leather on a team-colored band, a square brass buckle, a leather scroll case at the right hip and a brass spyglass at the left (Quill's) | 560 |
| `back.astral_tails` | back, armor | plates, cast from behind onto the body in Quill's coat as the ember tails are: the coat's long skirts from under the belt to the shins, widening, a vent, violet edges, a brass hem, glowing stars above it; a chain down each (Quill's) | 784 |
| `weapon.orrery_staff` | weapon, held | modelled: a dark wooden shaft shod and banded in brass, a leather grip, three brass rings crossing round a glowing star and two little planets on them; its foot the plain staff's length (Quill's) | 750 |
| `head.feather_crest` | head, accessory | modelled (the armory's blades) on the slim masculine head: a wren's cap of russet and tan feathers tipped in lime, lying swept back from the crown over the back of the head; worn on the head bone, scaled to each base's (Wren's) | 288 |
| `shoulders.feather_capelet` | shoulders, armor | plates, the astral capes' build: three layers of dark russet feathers over the shoulders, each hem cut into feather points, the lowest in a point down the back (Wren's) | 1,200 |
| `torso.wren_tunic` | torso, over | sewn: the ranger's tunic's pattern in russet, trimmed in lime; four chains round the hips (Wren's) | 1,570 |
| `waist.feather_belt` | waist, armor | plates: leather on a team-colored band, an iron buckle, a fan of russet and tan tail feathers tipped in lime at the back, a quiver of bolts with glowing lime fletching at the right hip (Wren's) | 780 |
| `weapon.hand_crossbow` | weapon, held | modelled: a wooden stock along the hand forward from the fist, an iron prod swept back with lime tips, the string, a crank, a bolt with glowing lime fletching (Wren's right hand) | 222 |
| `head.knit_cap` | head, over | modelled (rings of rays) round the heavy feminine head: navy wool to the brow, a thick ribbed fold (Kedge's) | 432 |
| `shoulders.oilskin` | shoulders, armor | plates, the grave shawl's build: a short ochre cape to above the elbows, a standing collar lined in navy, two wooden toggles (Kedge's) | 1,116 |
| `torso.dock_jersey` | torso, under | sewn: the shadow jerkin's pattern in thick navy wool, high at the neck, sleeves to the elbows, ribbed edges (Kedge's) | 1,242 |
| `arms.docker_wraps` | arms, armor | plates: sleeves rolled up over the elbows, the forearms bare, rope wound above each wrist (Kedge's) | 832 |
| `waist.rope_belt` | waist, armor | plates: two turns of rope over a band of the team's color, a leather apron, a coil and a wooden fid at the hips (Kedge's) | 1,361 |
| `feet.sea_boots` | feet, over | plates: the veteran's boots' build in tarred leather, tops folded down in a broad pale cuff (Kedge's) | 1,444 |

## Held items (22 §4.7, BW7)

A weapon (or a shield, a lantern) is **held**, not worn: it isn't fitted to the body, it is
placed on the hand. Its `item.blend` is modelled in its own **grip frame**: the grip at the
origin, +Z along it (a blade's point, a bow's upper limb), +Y its back (a bow's string side).

| `item.ron` field | What |
|---|---|
| `grip` | the bone it is placed by (`hand_l`, `hand_r`, `forearm_l`); without `grasp_radius` it rides that bone alone, rigid |
| `grip_at` | where along that bone the grip sits, as a fraction of its length |
| `grip_up`, `grip_back` | where the item's +Z and +Y point, in the bone's own frame (+Y along the bone) |
| `grip_scale` | worn rather than held (a circlet on the `head` bone): the length of the bone it was modelled round; it is scaled to each base's bone |

An item **gripped in the fist** adds (22 §4.7, "Hands that hold"):

| `item.ron` field | What |
|---|---|
| `grasp_radius` | the haft's radius where it is held (m). With it, the item rides that hand's prop bone and the forge closes the hand on it in every clip |
| `grasp_at` | where along the item (its +Z) the fist's middle sits |
| `grasp_span` | how far along it a hand may hold: a second hand closes on it there |
| `grasp_edge` | it has an edge (the knuckles lead it) |
| `grasp_on_hand` | the clips carry it on the hand bone itself, not the prop bone (the ranger's bow) |
| `grasp_upright` | carried upright whatever the hand does (the orb, the lantern) |
| `grasp_strap` | strapped to the forearm (a shield): it keeps its `grip` bone, is slid in its own plane till the fist is behind its middle, gets a grip bar there on posts to its back, and the fist closes on it |

Model a haft no thicker than a hand closes on: a radius of 12 to 30 mm.

`class` and `weight` (light, medium, heavy) record its weapon class and weight class. Model one
with `mftr_blender.armory` (a `Kit` of lathes, slabs, blades, boxes and stones in the grip
frame): see `weapon/sword/build.py`. The weapons: `weapon.dagger`, `sword`, `hammer`, `staff`,
`spear`, `great_axe`, `maul`; `offhand.shield`, `tower_shield`, `orb`, `lantern`, `ranger_bow`.

A held item can have **bones of its own**: `mftr_bones` on its `item.blend` object, a JSON list
of `[name, head, tail, parent]` in the grip frame (`"grip"` is the hand), with vertex groups by
those names (and `grip` for what rides the hand). They're added to each base's rig with it.
Named as the official champion's, they play its clips: the ranger's bow's limbs and string
draw with Vesper's shots.

The frame comes from the official champion whose moves the weapon class plays, so their clips
aim it as they aim their own: the ranger's bow's was read off the hand-made Vesper, so it stands
upright at her full draw. A held item covers nothing and isn't layered.

## Hair

`hair/<style>/` holds a hairstyle (22 §7 item 5, BH1): `item.ron` (`slot: "hair"`) and
`groom.py`, its **grooming pattern** (`mftr_blender.grooming`): a cap above the hairline,
locks (where they root, how long, which way they're combed, how stiff), and ties. There is no
`item.blend`: each base grows its own hair when it is built. The locks are combed over that
base's head, Blender's cloth simulation drops them onto its head and shoulders, and they are
given their body. Places are in the source head's frame (`art/creator/heads`), so one pattern
fits every head.

| Style | Pattern |
|---|---|
| `hair.buzz` | the cap alone, 3.5 mm |
| `hair.short` | short locks combed back, lying on the skull |
| `hair.swept` | parted on the left, the top swept across |
| `hair.long` | parted in the middle, past the shoulders |
| `hair.ponytail` | drawn to a tie behind the crown, a round tail |
| `hair.swept_ponytail` | side-swept bangs, the rest drawn to a tie behind the crown, a round tail (Vesper's) |
| `hair.topknot` | drawn to a tie on the crown, a coiled knot |
| `hair.mohawk` | a standing crest, the sides shaved |
| `hair.braids` | drawn to two ties behind the ears, plaited tails |
| `hair.plait` | drawn to one tie at the nape, a thick plait down the back (Kedge's) |
| `hair.locs` | round, even locks to the shoulders |
| `hair.coils` | a deep cap with knots of coils |

Every style but the buzz cut and the coils also has a **length control**. It is grown shorter and
longer too, with the same mesh, as the morph targets `hair_length-` and `hair_length+`.

## Beards

`beard/<style>/` holds a beard: the same files on the `beard` slot. It grows on the beard's area
(`grooming.beard`), takes the jaw's weights from the skin right under it, and has the
`beard_length` control.

| Style | Pattern |
|---|---|
| `beard.full` | jaw, chin and lip, locks falling from the chin |
| `beard.goatee` | chin and lip only |
| `beard.braided` | full, with a plaited braid from the chin |
| `beard.moustache` | the lip, drooping past the mouth's corners |
| `torso.tunic` | torso, over | sewn, lofted sleeves: to the thigh, a sash in the team's color (`basics.py`) | 1,490 |
| `torso.robe` | torso, over | sewn, lofted sleeves: to the ankle, wide-sleeved, dark collar and cuffs, a sash (`basics.py`) | 1,802 |
| `torso.coat` | torso, over | sewn, lofted sleeves: open below the belt, lapels, two rows of buttons (`basics.py`) | 2,042 |
| `torso.jerkin` | torso, over | plates: leather in panels, laced, a buckled strap across it (`basics.py`) | 1,204 |
| `torso.breastplate` | torso, armor | plates: front and back in one, two lames at the waist, shoulder straps (`basics.py`) | 852 |
| `shoulders.pauldrons` | shoulders, armor | plates: round iron, a rolled rim, two lames each (`basics.py`) | 612 |
| `shoulders.slabs` | shoulders, armor | plates: three faceted slabs stepping down each arm (`basics.py`) | 904 |
| `shoulders.boulders` | shoulders, armor | plates: cut stones, moss on top (`basics.py`) | 640 |
| `shoulders.mantle` | shoulders, armor | sewn: over both shoulders, clasped at the throat (`basics.py`) | 1,151 |
| `shoulders.fur` | shoulders, armor | plates: three rows of locks round the neck (`basics.py`) | 820 |
| `arms.bracers` | arms, over | plates: leather, a band in the team's color (`basics.py`) | 480 |
| `arms.stone_fists` | arms, over | plates: a block, knuckle stones, a thumb (`basics.py`) | 560 |
| `waist.belt` | waist, armor | plates: buckled, three pouches (`basics.py`) | 554 |
| `waist.skirt` | waist, over | plates: studded leather strips over a red row (`basics.py`) | 920 |
| `waist.tassets` | waist, armor | plates: three lames a side and one behind (`basics.py`) | 588 |
| `legs.greaves` | legs, armor | plates: keeled, two straps (`basics.py`) | 552 |
| `feet.boots` | feet, over | plates: a turned cuff, a buckled strap, a heel (`basics.py`) | 756 |
| `feet.wraps` | feet, over | plates: cloth wound up the shin (`basics.py`) | 804 |
| `back.cape` | back, armor | sewn: long, on two clasps and a cord (`basics.py`) | 1,588 |
| `back.quiver` | back, accessory | modelled: six arrows, a strap (`basics.py`) | 622 |
| `back.backpack` | back, accessory | modelled: side pockets, a bedroll (`basics.py`) | 772 |
| `offhand.bow` | offhand, held | modelled: a plain recurve (`basics.py`) | 328 |
| `head.hood` | head | modelled: soft, its point behind (`basics.py`) | 568 |
| `head.helmet` | head | modelled: four plates under crossed bands, a nasal, cheek plates (`basics.py`) | 818 |
| `head.great_helm` | head | modelled: a flat-crowned barrel, a glowing slit; replaces the head (`basics.py`) | 752 |
| `head.horns` | head | modelled: ridged, back and up (`basics.py`) | 436 |
| `face.mask` | face | modelled: brow to chin, eye holes (`basics.py`) | 472 |
| `face.scarf` | face | modelled: over the nose, a point on the breast (`basics.py`) | 912 |

To try a pattern without rebuilding a base, grow it on a saved base `.blend` with
`mftr_blender.grooming.Head` and `grow`.

## Built on the hand

`arms.gauntlets` has no folder here. It is built on each base's own hands
(`mftr_blender.gauntlet.game_part`), the same steel gauntlet the cursor is rendered from
(05 §6). The glove is the hand's surface lifted off the skin with the hand's weights; the
cuff and the back plate ride on it.

## Checking

Check them all, on every base at every body slider's ends:

```
cargo run --release -p mftr-tools -- wardrobe check art
```
