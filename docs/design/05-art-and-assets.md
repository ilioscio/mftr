# 05 — Art & Assets

**Direction:** stylized, modern-lit models in the genre's bold shapes, flat or cel-shaded, with **materials generated procedurally in shaders** from noise, gradients and geometry data, and soft, glowing effects ([23](23-effects.md)). Bitmap textures are the exception and need justification. Polygon counts are a size budget, not a retro look (D79).

The style serves two goals, in this order:
1. **Readability:** gameplay must be legible at a glance in a 10-champion teamfight.
2. **Size:** the whole game downloads in under 150 MB.

## 1. Readability rules (non-negotiable)

These rules apply to every asset, including future skins and mods.

1. **Hitbox honesty.** A projectile's or area's visual extent matches its gameplay shape (±5%). Per D14 this may be a slim bright core plus a faint, always-visible full-width edge sheath (the reference game's core is only ~half its hitbox, see [R01 §4](reference/R01-video-ezreal-flash-barrier-q.md#4-mystic-shot-reference-line-skillshot)). Trails, sparks and glow may extend *behind* a projectile but never *ahead* of it or *wider* than it. The ability's `width` in data drives the VFX scale. Artists do not set it by eye.
2. **Value hierarchy.** Ground and environment are lowest contrast and slightly desaturated. Units sit in the middle. **Ability VFX and telegraphs are the highest contrast on screen.**
3. **Team color language.** Enemy threats carry a consistent **enemy accent** (default: warm red/orange rim or edge), and allied ones the **ally accent** (default: cool blue/teal). It applies to projectile edges, ground indicators and health bars. Ships with colorblind presets (deuteranopia, protanopia, tritanopia) and custom colors.
4. **Telegraph grammar.**
   - *Delayed ground AoE:* outline appears at cast start, and the inside fills toward detonation, so you can read how long you have.
   - *Linear skillshot:* a distinct leading edge, a constant-width body, and a trail behind.
   - *Zones:* persistent edge shimmer, with an animated interior that shows the tick rhythm.
   - *Hard CC* abilities share a recognizable accent shape (e.g. a chevron or ring motif), so "this one stuns" is learnable across champions.
5. **Silhouettes.** Each champion is identifiable from its silhouette alone at default zoom. Skins may never change the silhouette class, hitbox, telegraph shapes or audio cues.
6. **Clutter control.** Allied VFX opacity can be reduced (setting), and enemy VFX always render at full strength. Particle counts are capped per ability.

## 2. Procedural materials

| Technique | Use |
|---|---|
| **Noise in shaders** (simplex, value, Worley/cellular, fBm, domain warp) | Grass, stone, dirt, water, bark, fabric, metal wear |
| **Triplanar mapping** | Terrain and props with no UV texture work |
| **Gradient ramps** (tiny 256×1 textures or uniforms) | Toon shading bands, color palettes per material |
| **Vertex colors and baked AO/curvature in vertices** | Edge highlights, cavity darkening on champions and props |
| **SDF shapes in shaders** | Ability indicators, VFX shapes, UI elements |
| **Godot `NoiseTexture2D` / `FastNoiseLite` resources** | Stored as a handful of parameters, generated at load and cached to disk on first run |

**Tools:** [Material Maker](https://www.materialmaker.org/) (open source and Godot-based) for authoring procedural materials that export as shaders, and Blender for modeling and animation. Everything in the pipeline is open source.

### Texture policy
Allowed without review: gradient ramps (≤ 256×4), LUTs (≤ 32³), font atlases, SDF icon/glyph atlases, the few UI images that must be bitmaps. Anything else needs a **texture budget review** in the PR, with the size impact reported by CI.

**Generated at load (D81): the world's noise.** The ground's and cliffs' value noise is one R8
texture, 2048² with mipmaps, that `mftr_client::noise` builds at start (about 0.2 s) from the
shaders' own hash. It's never a file, so it costs the download nothing; in video memory it's
about 5 MB. Other textures generated at load follow the same rule: built from code or a
handful of parameters, reviewed like any other texture for their memory.

**Exception (D70): paint images.** Champion-creator parts may carry a hand-painted image: palette-indexed (16 colors from the shared palette), 64×64 or 128×128, nearest-filtered, stored in the champion's recipe ([20 §11.1](20-champion-creator.md#111-the-recipe)). Nothing else gains textures.

## 3. Map construction

- Authored as **vector data** in `maps-src/`: lane splines, wall and brush polygons, river path, height control points.
- A bake step generates: terrain mesh (height = SDF falloff from walls + low-frequency noise), wall meshes (extruded polygons with procedural rock detail), navmesh and vision grid ([04](04-architecture.md)), and prop scatter points (seeded).
- Visual detail comes from shaders, so the shipped map is mostly **meshes + parameters**. Target: ≤ 8 MB for the main map.
- Elemental-wyrm terrain changes are shader parameter sets plus a few prop variants, not new textures.
- **As built on The Bridge:** the structures, landmarks and scenery are map props (kind `prop`,
  [11 §3](11-content-packs-and-mods.md#3-what-a-pack-may-contain)), built by scripts in `art/props`
  with `mftr_blender.prop` in the champions' style (smooth bends and crisp creases, D80; the
  team color on `accent`). Turrets are round stone towers, the Gatehouse a gate between two towers, the
  Base a crystal shrine, all in the paving's stone with the team color in their crystals, banners
  and runes; the fountain is a platform, relics float over pads, and structures collapse into
  rubble. The client scatters the scenery from a fixed seed in batches (pines on the cliffs and
  past the map, boulders at the cliffs' feet, tall grass in the brush, small life), never close to
  the lane on the camera's side. Since D60 the ground, cliffs, structures, light, life and seasons
  follow [15](15-map-art-direction.md): one ground shader over grass, dirt, paving and water, from
  a control map baked from each map's own data, so editor maps look like official ones.
- **Light, as built:** a warm late-afternoon sun with soft shadows over the view, a cool sky
  fill (shade reads blue, not grey), a filmic tonemap with a gentle grade, bloom on what glows,
  and haze only toward the far edge of the view. Cloud shadows drift across the map: a shared
  shader include (`clouds.gdshaderinc`) dims the sun, not the fill, on terrain, props and
  champions alike, procedurally (no textures): puffy patches about 15 m across with soft edges,
  changing shape as they drift at a walk, over as much of the map as the season's cloud cover
  says (D80). The season's motes (pollen, leaves, snow) float
  near the camera, braziers burn, and a vignette darkens the corners ([15 §7](15-map-art-direction.md#7-light-and-shaders)).
  Shadows, bloom, and clouds with motes can each be turned down or off in Settings → Graphics,
  where the season can be chosen too. Weather (D82, `weather.gd`, each player's choice) lays rain,
  night or a night storm over the season: soaked ground with puddles, moonlight with the
  braziers lighting the fight, lightning and thunder.
- **Display** (Settings → Graphics, `settings.gd`, `main.gd` `_apply_graphics`; D81). Every
  setting that costs frame time is a control the player can turn, and a **quality preset** sets
  them together:

  | Preset | Render scale | World detail | Anti-aliasing | Shadows | Bloom, clouds and motes |
  |---|---|---|---|---|---|
  | Ultra | 100 % | High | MSAA 4× | Ultra | on |
  | High (the design) | 100 % | High | MSAA 4× | High | on |
  | Medium | 90 % | Medium | FXAA | Low | on |
  | Low | 75 % | Low | FXAA | off | off |

  Changing any of these makes the preset Custom. On the first run (and for settings from
  before the presets whose graphics were never changed) the game guesses: a discrete graphics
  card gets High; integrated graphics get Medium, which keeps the shadows; only a software
  renderer gets Low (`Settings.detect_preset`). The controls:
  - **Window:** borderless fullscreen (the default), exclusive fullscreen or windowed. Scripted
    captures keep the window they started with.
  - **Render scale (50–150 %):** the world's resolution as a share of the window's, scaled
    bilinearly: the biggest lever, since the ground and cliffs are shaded per pixel. Under
    100 % is faster and softer; over 100 % supersamples, and is costly (the pixels go as the
    square). FSR 1.0 is only in the Forward+ renderer (checked in Godot 4.7: Mobile warns and
    stays bilinear). The HUD always draws at the window's own resolution.
  - **World detail (High, Medium, Low):** the `world_detail` shader global. Medium drops the
    finest octave of the ground's and cliffs' noise; Low keeps two, and drops the grain, the
    blades of grass, the dirt's cracks and pebbles and the cliffs' crevices, and draws the
    12 nearest contact shadows instead of 32. What's dropped adds its mean, so shapes and
    colors stay where they were.
  - **Anti-aliasing:** MSAA 4× (the default), MSAA 2×, FXAA or off. Without it, the edges of
    the models stair-step; with it, they're smooth. The portraits and the map editor's view
    always use MSAA 4×.
  - **Shadows (Ultra, High, Medium, Low, Off):** the sun's shadow map: 8192² with the soft
    filter's high quality, 4096² (the design's), 2048², and 2048² in one split with the
    cheapest soft filter.
  - **Bloom; Clouds and motes; Damage at the edges:** on or off.
  - **Frame rate limit** (unlimited by default, or 30–240 fps) and **VSync** (off by default):
    a limit keeps a laptop cool and its frame pacing even.

## 4. Champions

Full specification: **[10 — Characters & Animation](10-characters-and-animation.md)**. In short:

- Stylized low-poly meshes ([10 §2](10-characters-and-animation.md#2-character-visual-style), D79), **5,000–8,000 triangles** (cap 12,000; D59), with vertex colors and ≤ 4 material slots including the team accent; no texture maps (D48).
- Shading (D80): normals smooth across bends and crisp at creases, a soft light with a stylized shoulder, rim light, a highlight on metal, the team-accent region and procedural detail noise.
- Skeletal animation on a shared rig standard, with the **complete animation set** per champion (~35–45 clips: locomotion, attacks, every ability phase, CC poses, recall, death, emotes), timed by the sim's action contract. Exported as glTF plus a marker sidecar, and shipped inside content packs ([11](11-content-packs-and-mods.md)).
- Optional **outline** pass (inverted hull or post-process) to strengthen silhouettes. A user setting.

## 5. VFX

- **Modern** ([23](23-effects.md), D79): procedural particles (glows, sparks, flames, smoke, shards, stars, ground rings) and ribbons (lightning, lasers, swing smears, cracks, columns of light), all drawn by shaders with no texture files; light over 1 that blooms; colors blended through each effect's ramp; motion at the frame rate. Gameplay edges and telegraphs stay exact. (D48's pixel style, snapped to screen pixels and stepped on twos, is retired.)
- Each ability VFX reads its **gameplay shape from content data** (width, radius, length, duration), so it can't drift from the hitbox.
- A VFX "kit" library (impact, trail, burst, zone edge, ground warning) gives consistent grammar and saves size.

### 5.1 The kit (A4b)
The client's built-in kit (`client/scripts/vfx.gd`, `client/shaders/vfx_particle.gdshader`, `client/shaders/vfx_ribbon.gdshader`; how it draws: [23](23-effects.md)). Packs only pick kits and tune them, in `<id>.vfx.ron` ([11 §3.1](11-content-packs-and-mods.md#31-vfx-files)).

| Kit | Phase | What it draws |
|---|---|---|
| `flare` | `release` | A spark at the projectile socket and a spray along the shot |
| `burst` | `impact`, `detonate`, `fire` | Sparks that fly out and fall |
| `ring` | `impact`, `detonate`, `fire` | A ring of light on the area's edge, at the **radius from gameplay data**, glimmers rising off it |
| `dust` | `start`, `land`, `detonate` | Slow, swelling puffs that hug the ground, lit by the sun |
| `trail` | `projectile` | Sparks shed behind the projectile |
| `arrow`, `net`, `orb` | `projectile` | A style *inside* the projectile's gameplay body (a shaft, a spinning frame, nothing) plus a trail behind it |
| `wave`, `shard`, `beam`, `bones`, `flame`, `bolt` | `projectile` | The body's shape in the missile shader ([14 §4.4](14-champion-art-direction.md#44-projectiles-and-indicators-in-character)): a crescent wave, a jagged shard, a long beam (its trail stretched to 400–900 u), a rattle of bone spurs, a licking flame, a fat bolt; the body is the champion's color, the sheath the team's |
| `grab` | `projectile` | An open hand, fingers spread, inside the body, and a chain strung back to the caster's fist every frame (a grapple reads as an arm) |
| `lob` | `projectile` (areas) | A bomb that arcs from the socket to the area's centre and sizzles until it detonates |
| `slash` | `fire`, `start`, `land` | A swing's arc smear ([14 §4.3](14-champion-art-direction.md#43-effects-that-sell-the-hit)): a crescent drawn all at once, thick in the middle, fading in 3–4 frames. `arc` sets its sweep, `tilt` its plane (0 a level sweep centered on the point, 90 an overhead blow ending on it). With no direction (novas) it rings the area's radius |
| `flash` | any | An impact star: a white-hot core and a few short rays, 2–3 frames |
| `crack` | `fire`, `land`, `detonate` | Jagged lines radiating over the ground that linger (radius from gameplay data, else from `size`) |
| `pillar` | `land`, `fire`, `detonate` | A column of light rising from the ground |
| `shock` | `fire`, `detonate`, `land` | A ring expanding from the center to the **gameplay radius** over its lifetime |
| `rocks` | `detonate`, `land`, `fire` | Stones dropped from above across the radius, landing with a bounce |
| `rain` | `detonate` | A volley that keeps falling across the area for its lifetime (up to 4 s): streaks of arrows that die where they land, kicking up dust |
| `vortex` | `release`, `fire`, `start` | Power drawn in: streaks wound on a helix rising round the point and tightening |
| `fire` | `detonate`, `fire`, `land`, `impact` | A fire burning across the area for its lifetime (up to 4 s): flames licking up off the ground, embers, smoke over it, a glow on the ground; fiercest at first |
| `lightning` | `detonate`, `fire`, `impact`, `land` | `count` bolts from the sky onto points across the area (the first at once): forked, flickering, each with a flash, a scorch and sparks |
| `embers` | any | Sparks lifting off and drifting, cooling through the ramp |
| `shards` | `impact`, `detonate`, `fire` | Crystals bursting out and up, then falling hard |
| `smoke` | `start`, `fire`, `detonate` | Puffs that swell and rise slowly and hang (a smoke bomb, a vanishing) |
| `motes` | `fire`, `impact` | Glimmers hovering about the point, drifting and shrinking (blessings, heals) |
| any particle kit | `travel` | Streamed off a dashing champion every step until the dash lands, so a quarter-second dash leaves a visible path |
| `plain`, `cracks`, `rocks`, `frost`, `flames`, `bones`, `stars`, `arrows`, `sigil`, `shadow` | `telegraph` | The *inside* of a delayed area's ground indicator, in the champion's colors (its outline keeps the team's): cracks that spread, rock shadows that grow, frost, flames, strewn bones, stars, arrowheads, a turning sigil, a pool of shadow |

- **How it draws** ([23](23-effects.md)): particles are procedural shapes in two MultiMeshes (what covers, then what glows), ribbons are strips rebuilt each frame; both move at the frame rate, their colors blended through the 2–6 color ramp, the hot ones over 1 so they bloom. A `beam` is also a laser down its length and a `flame` sheds licks of fire; a `burst` of a dark ramp throws debris, not sparks.
- **Honest sizes:** projectile kits can't set a size. Shafts and frames are fitted inside the body's gameplay width, and trails only fall *behind* it (§1.1). Rings take the area's radius from the render state.
- **`fire`** (A6): when an action's animation passes its `fire` marker. It is centered and sized for novas, at reach in front for melee blows and slams, and at the chest otherwise; any particle kit plays there (10 §6).
- **Events:** the client fires `<action>.<phase>`. It finds the action from the kit: an area's or missile's radius is matched against the owner's abilities (augment-widened too), bolts are `attack`, and dashes are the kit's dash slot. A champion's own `action.phase` wins, then its `*.phase`, then the shared library's (`biped_library.vfx.ron`).
- **Caps:** ≤ 48 particles per effect, ≤ 4 effects per event, ≤ 64 effects per pack, lifetimes ≤ 1.5 s (a `rain` or `fire` ≤ 4 s), 2,048 live particles and 64 ribbons client-wide.

## 6. UI

- SVG icons (imported by Godot as scalable vectors), a single UI theme, procedural panel backgrounds.
- Ability and item icons as SVG: a strong silhouette shape plus an element/color code. Many can share motifs.
  **As built:** item icons are `art/items/icons/<name>.svg`, drawn on a backdrop in their tier's
  colors (components slate, upgrades teal, legendaries gold on purple); an item without one gets
  its main stat's glyph. **Now (18 §8):** every item is a model (`art/items/<key>`, a prop
  pack), and the client renders its icon from it like a portrait, on the tier's backdrop
  (starters and role items bronze, components slate, epics teal, legendaries gold on violet,
  boots and hatchlings green); the SVGs stand in until a render is ready.
- **Champion portraits** are rendered by the client from each champion's own model (its idle
  pose, a warm key and cool rim light, a backdrop in its identity color), so they follow every
  change to a model: a bust, a round crop, a minimap icon and a full-body card. They're used in
  champion select (styled after the reference game's ARAM select: our team as cards, our
  champion large, the enemy hidden), on the loading screen that reveals both teams, the HUD and
  the minimap.
- Fonts: open-licensed (e.g. Inter, Noto for i18n), subset per language pack.
- **Minimap** (bottom right; shown and sized in Settings): the map painted by one top-down render
  of its ground, cliffs and scenery, the fog of war over it, icons for champions (their initial
  on their identity color, ringed by team), minions, structures and relics, and the camera's view
  on the ground. Left click or drag looks there while held; right click moves.
- **Fog of war** in the world as on the minimap: what the team doesn't see is darkened and cooled
  (the client computes its team's vision with the sim's rules; units in it are never sent). The
  vision grid stores how far inside each vision circle a cell lies, so its edges are smooth
  curves rather than the cells' stair steps.
- **As built (the theme):** ink panels with a thin gold rim, slate buttons that warm to gold on
  hover, one gold primary button per screen, recessed fields; one theme for every menu and
  panel (`ui_theme.gd`), the same colors in the HUD (`hud.gd`). Menus sit on a procedural dusk
  backdrop with the logo; champion select shows each team's champions as cards.
- **The HUD:** one bottom panel scaled with the window (and the HUD scale, below): stats, a portrait with the level and an
  XP ring, ability icons (a glyph per kind of effect on the champion's color) with cooldown
  sweeps, key tabs, rank pips and level-up tabs, a segmented health bar, items and gold. Hovering
  an ability shows its tooltip, generated from the sim's data: what it does, the numbers at the
  current rank with their AD/AP scaling (colored by damage type; status effects with icons),
  every rank, and what the next rank changes. The top right has K/D, the clock, fps and ping;
  the full net graph is on F1.
- **Windows** (the augment draft, the shop, the anvil, the match breakdown, the death recap,
  settings) are dragged by any spot that isn't a button and stay where they were left (saved as
  fractions of the screen). A window bigger than the screen (a big HUD scale on a small one) is
  shrunk to fit. Tooltips draw above them all: items (icon, cost, stats colored by stat,
  passive, active) and augments (on hover above the HUD) as well as abilities.
- **HUD scale** (Settings → Interface, 75–150 %): the HUD is laid out for 1080p, and everything
  drawn over the view (the bottom panel, minimap, bars over units, windows, menus, tooltips) is
  scaled by the window's height over 1080 (never below 1) times the player's share
  (`main.gd` `_apply_hud_scale`, the window's content scale). So 100 % takes the same share of
  the screen at 1080p, 1440p and 4K, and text stays sharp. The world isn't scaled: it always
  renders at the window's full resolution, and so does the map editor's Actual view. Windows under 1080 lines still shrink the bottom panel, down to 0.7.
- **The cursor** is a steel gauntlet in the genre's tradition, pointing up and to the left. It
  is rendered in Blender from the in-game hand (`art/ui/cursor/build.py`), not drawn:
  - **The gauntlet** (`mftr_blender.gauntlet`): a flared cuff with gilt trim, a back plate,
    knuckle plates and a lame for each finger joint, with leather between. It is built on the
    slim masculine base's right hand and posed as the owner's own hand showed it: a right hand
    seen from its back, the index pointing up and to the left, the other fingers closed in a fist
    (their knuckles along the top), the thumb straight alongside the index, aimed the same way
    (as the owner's second photo showed: it keeps the back of the gauntlet clean). The back of the hand is
    found from the thumb, not assumed, so the hand is never mirrored.
  - **The render** (`mftr_blender.cursor_render`): polished steel under a bright sky and a key
    light from the upper left. Each state is reduced from 4× its size, then given a dark outline
    all round, so it reads on snow, grass and stone alike, and a light edge on its lit sides.
  - **The click** is the fingertip. Its point is projected into each image (`hotspots.gd`), so
    the click lands where the finger points, to the pixel.
  - **The states:** steel, red plates over an enemy that can be attacked, teal over an ally, a
    bag of coins beside it over our shop, and a steel reticle with red enamel while an
    attack-move waits for its click. They share the pose, so the fingertip never moves between
    them.
  - **Size:** 48 px at 1080 lines and 100 % HUD scale, growing with the HUD's scale (custom
    cursors are drawn in screen pixels).
  - **On a champion too:** the same gauntlet is the creator's `arms.gauntlets` (both hands,
    1,350–1,410 triangles). There it is fitted by construction: the glove is the hand's own
    surface lifted 2.5 mm with the hand's weights, steel on the back and fingers, leather on the
    palm, under the cursor's cuff and back plate (`gauntlet.game_part`). It replaces the
    block-out, under the same id.
- **Augment icons** are generated: a glyph for the augment's mechanic (or a stat augment's main
  stat) on a backdrop in its tier's colors. They show in the draft, above the HUD, in the
  breakdown and in tooltips.
- **Over units:** health bars with a frame, 100-health ticks, a level box, a draining damage
  chip; champions' names, and icons for stun, root and slow. Damage numbers show only what
  concerns the player (dealt, taken, healed), colored by damage type, sized by the hit.

## 7. Audio

- **SFX:** a mix of procedurally generated (sfxr-style synthesis for UI and small impacts) and recorded/synthesized samples, compressed as **Ogg Vorbis/Opus**.
- **Gameplay audio cues are part of readability:** hard CC abilities and ultimates have distinct, learnable audio signatures.
- **Voice lines:** optional, downloadable per-language packs, not in the base download.
- **Music:** optional pack (or a small procedural/adaptive layer in base).

### 7.1 The SFX pipeline (A4c)

**Authoring.** First-party sounds are synthesized.
- A hand-written `sounds.ron` recipe sits next to each `.blend` and is the source of truth.
- `mftr-tools sfx build` renders each sound from layered voices: sine, triangle, square, saw, noise and NES-style "metal".
- Each voice has an exponential pitch slide, an attack/sustain/decay envelope with punch, vibrato, a swept low-pass, a high-pass and drive.
- Each sound can add an echo and a PS1-era crunch (bit depth and sample-and-hold).
- Output is mono at 22.05 kHz, in Ogg Vorbis (aoTuV, quality 0.3, a fixed stream serial), so the same recipe always gives the same bytes.
- The build writes `export/<id>.sfx.ron` (event bindings plus the recipe's hash) and `export/sfx/*.ogg`.
- A community pack may ship recorded Ogg files and a hand-written binding file instead.

**Events.**
- The VFX events (`<action>.<phase>`, §5.1), plus `cast`: a windup starting.
- `unit.foot`, from the walk and run clips' `foot_l`/`foot_r` markers, never while dashing.
- `unit.death` and `unit.respawn`.
- `unit.recall`, as a recall's channel starts (seen by anyone who can see the champion).
- `unit.emote`. This is authored but has no in-game trigger yet.
- `cc.hard`: the **shared hard-CC accent**, a clang over a low gong. It plays on top of any hard-CC hit or detonation, the same for every champion, so lockdown has one learnable sound.
- `match.victory` and `match.defeat`: a fanfare when a Base falls, from the shared library, played flat (not placed in the world).

**Variants.** Several sounds on one event are variants. One plays at random, never the same twice in a row, with the sound's random pitch spread. A champion's own `action.phase` wins, then its `*.phase`, then the shared library's (`biped_library.sfx.ron`).

**Playback** (`client/scripts/sfx.gd`).
- `mftr-pack` decodes the Ogg files with lewton under the caps. Godot receives 16-bit PCM as `AudioStreamWAV`, so pack bytes never reach it.
- A pool of 24 positional voices plays them, stealing the oldest when all are busy.
- The listener sits 6 m above the point the camera looks at, so units on screen sound near and off-screen ones fade.
- Attenuation is inverse distance, with a 9 m reference, a 40 m cutoff and no distance muffling.

**Caps** (11 §3.2):
- ≤ 3 s per sound; mono or stereo; 8–48 kHz;
- ≤ 128 KB per file;
- ≤ 4 variants per event and ≤ 48 sounds;
- ≤ 550 KB in total (10 §9).

## 8. Size budgets (compressed, per platform)

| Component | Budget |
|---|---|
| Engine + `mftr-gdext` + client scripts (custom Godot export template with unused modules stripped) | ≤ 40 MB |
| ARAM map | ≤ 4 MB |
| Main map | ≤ 8 MB |
| Per champion (meshes, anims, VFX, SFX, icons) | ≤ 1.7 MB |
| UI, fonts (base language) | ≤ 5 MB |
| **v1.0 total with 40 champions** | **≤ 125 MB** (150 MB hard cap; was 120 MB before D59 doubled the champion meshes) |
| Optional: music pack, voice packs, HD outlines, etc. | separate downloads |

CI produces a **size report per PR**, and the build fails if a budget is exceeded without an approved exception.

## 9. Performance targets

- 1080p / 60 fps on integrated graphics in a 10-champion teamfight. Stretch goal: 144 fps on a mid-range discrete GPU.
- Godot **Mobile** renderer (Vulkan) as default for its cost/quality balance, Forward+ optional, and **Compatibility** (OpenGL 3.3) as fallback for old hardware. All shaders must have Compatibility-safe variants.
- Bounded draw calls: instancing for minions and props, merged static map geometry.
- No shader compilation hitches during a match (pipeline warm-up at load, see [04](04-architecture.md#5-client-godot-4)).

### 9.1 Measuring (D81)

`--perf-report SECONDS` plays that many seconds after a few to settle, prints a line each second
and a summary (fps, 1 % low, frame-time percentiles, the 3D view's GPU and render-CPU time, draw
calls, primitives, and the machine and settings it ran with), then quits. With `--graphics
PRESET` (and `--render-scale`, `--world-detail`, `--shadow-quality`, `--antialias` after it) it
measures any combination without touching the player's settings:

```bash
godot --path client -- 127.0.0.1:7777 --graphics medium --perf-report 20 | grep "MFTR perf summary"
```

When the GPU time is about the frame time, the graphics card is the limit; when the frame is
longer, it's the CPU. Runs vary by about ±10 % with what's on screen, so compare runs of 15 s or
more, and repeat a close one.

**Measured** (2026-11-21, ARAM, early game; AMD Radeon 840M, integrated, at its native
2256×1504; Mobile renderer, Godot 4.7.2):

| | fps | GPU ms |
|---|---|---|
| Before D81, every setting at its default (High) | 15 | 66 |
| Ultra | 31 | 29 |
| High | 38–45 | 21–26 |
| Medium | 57 | 16 |
| Low | 89 | 7 |

From High, one control at a time (GPU ms saved): render scale 90 % 1–4, 75 % 6–9; World detail
Medium 3, Low 4; shadows Medium 3, Low 4, off 5; FXAA in place of MSAA 4× 1–4, AA off 2–5;
on Medium, MSAA 2× in place of FXAA costs 3. On this machine, Medium meets the 60 fps target at
1080p's pixel count; at its native resolution, Low does.

### 9.2 Shaders that cover the screen

The ground and the cliffs are most of every frame's pixels, so what they do per pixel is most of
the GPU's frame. Before D81 they hashed their noise per pixel (four integer hashes per value
noise, four octaves per fBm, about fifteen fBms per pixel) and took 60 ms on integrated
graphics, where integer multiplies run at a quarter of the float rate. The rules since:

- **Paint at load, not per pixel (D91).** The materials are layers painted when the client starts
  (`world_paint`, [15 §3.1](15-map-art-direction.md#31-painted-materials-d91)) and the broad
  variation is four fBms in one texture (`world_macro`): one mipmapped fetch each. Hash per pixel
  only what can't be a texture (raindrop rings, flower specks).
- **One footprint.** `w_footprint` works out a pixel's size once at the top of `fragment()`, and
  every fetch takes its mip level from it (`textureLod`), so fetches filter right inside branches
  and cost less than ones given gradients.
- **Bake what stands still (D92).** Occlusion and the still world's sun shadows are one fetch from
  the shade map.
- **Skip what can't show.** Branch around a material where its weight is 0 (the ground's dirt
  where there's none, the land under deep water, the cliffs' rock under their tops), and around
  per-pixel work out of its reach (the lamps' flicker). Branches on smooth masks are coherent, so
  they're cheap.
- **Honor `world_detail`.** Low keeps the paintings and the shade and drops the extras: a second
  layer against repeats, the bed under the water, flowers, contact shadows past the nearest 12.
- **Measure** with `--perf-report` before and after, and at Low on integrated graphics.
