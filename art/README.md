# MFTR art sources

Champion models and animations, built to [10 — Characters & Animation](../docs/design/10-characters-and-animation.md). Art, audio and content data are **CC BY-SA 4.0** ([09 §3](../docs/design/09-naming-and-legal.md)).

```
art/
├─ rigs/biped_v1.blend            # the biped v1 reference skeleton + faceted template mesh
│  └─ export/biped_v1.glb (+ .anims.ron)
├─ library/biped/biped_library.blend   # shared clips: walk, cast_utility, attack_melee_alt, cc_*
├─ library/docker/docker.blend         # a stance of its own, not a champion's (24 §3): Kedge's
│  └─ export/biped_library.glb (+ .anims.ron, .vfx.ron)
├─ audio/<game|ambience>/           # the game's own sound banks (docs/design/26): sounds.ron and export/
├─ champions/<id>/                 # one folder per champion (see champions/README.md)
│  ├─ <id>.champion.ron             # Rook, Bastion, Cairn: the champion as a creator recipe (CR8, 20 §12)
│  └─ examples/*.champion.ron       # champions made as files (the creator's recipes, 20 §11.1)
├─ creator/<build>/                 # the champion creator's catalog (20 §11.4): humanoid_slim, humanoid_heavy,
│                                   #   beast, serpent, spectre, machine (the last four with their own clips)
│  ├─ build.py                     # one base per gender, sliders as shape keys (mftr_blender.creator)
│  └─ export/<build>_<gender>.glb   # kind `base`: the sliders as morph targets, read by mftr-forge
├─ minions/<kind>/<kind>.blend      # lane minions: melee, caster, siege, super (build.py generates all four)
├─ items/<key>/<key>.blend         # every item's model (build.py generates all 75; the client renders icons from them)
└─ shopkeepers/<key>/<key>.blend   # the four shopkeepers (build.py; their stalls are props/stall_<key>*, stalls.py)
```

`.blend` files are the source of truth. `export/` holds generated files that are committed so CI (and the game) can check and load them without Blender. `review/` folders hold generated renders and are git-ignored.

The exception is `<id>.vfx.ron`. It is **authored by hand** next to the `.glb`, and the exporter never touches it. It picks effects from the client's VFX kit for each `<action>.<phase>` ([11 §3.1](../docs/design/11-content-packs-and-mods.md#31-vfx-files)). The library's file holds the defaults that every champion falls back to. `pack validate` checks it with the model.

Sounds work like the models: a hand-written **`sounds.ron`** recipe next to the `.blend` is the source of truth. `mftr-tools sfx build` renders it into `export/<id>.sfx.ron` and `export/sfx/*.ogg` ([26](../docs/design/26-audio.md)). A test fails if a recipe changed and the export wasn't rebuilt.

## Setup

1. **Blender 5.2 or newer.**
2. **The MFTR add-on** (`tools/blender/mftr_blender`, an "MFTR" tab in the 3D view sidebar). Link it into your Blender extensions folder so edits in the repo take effect on restart:
   - Windows: `mklink /J "%APPDATA%\Blender Foundation\Blender\5.2\extensions\user_default\mftr_blender" "<repo>\tools\blender\mftr_blender"`
   - Linux: `ln -s <repo>/tools/blender/mftr_blender ~/.config/blender/5.2/extensions/user_default/mftr_blender`
   - macOS: `ln -s <repo>/tools/blender/mftr_blender ~/Library/Application\ Support/Blender/5.2/extensions/user_default/mftr_blender`

   Then enable **MFTR Tools** in *Edit → Preferences → Add-ons*.
3. **Optional, for working with Claude:** the official Blender Lab MCP server. In Blender, add the extensions repository `https://lab.blender.org/` and enable the **MCP** add-on (it needs *Online Access* allowed in the system preferences, and listens on `localhost:9876`). Then install the server half and register it with Claude Code:
   ```
   uv tool install "git+https://projects.blender.org/lab/blender_mcp.git#subdirectory=mcp"
   claude mcp add blender --scope user -- blender-mcp
   ```
   Keep Blender open while Claude works; it drives your running instance.

## Everyday commands

Everything the add-on panel does also runs headless (`tools/blender/run.py`):

```
blender -b art/library/biped/biped_library.blend --python tools/blender/run.py -- export --id biped_library --kind library
blender -b art/library/biped/biped_library.blend --python tools/blender/run.py -- review [--clips walk,cast_utility]
cargo run -p mftr-tools -- sfx build art
cargo run -p mftr-tools -- pack validate art
```

- **Export** writes `<id>.glb` and `<id>.anims.ron` into `export/` next to the `.blend`. The output is deterministic: the same `.blend` gives the same bytes, so a diff in `export/` always means a real change.
- **Review** renders a contact sheet (PNG) and a looping GIF per clip into `review/`: the gameplay camera of [R01](../docs/design/reference/R01-video-ezreal-flash-barrier-q.md) at its true 1080p size (shown 2× with nearest filtering) next to a ¾ close-up. The strip under each sheet tile shows the frame number and the markers (red `fire`, blue loop, green foot contacts, white the playhead). Attach these to PRs.
- **Clip review** (`--clip-review`, [24 §5](../docs/design/24-combat-styles-and-body-mechanics.md#5-reviewing)) draws the same kind of sheet in the game itself, with the forged champion's clothes, weapon and cloth.
- **Sfx build** renders every `sounds.ron` under the folder whose recipe changed, by modeling what makes the noise (struck bodies, air, strings, throats), as 44.1 kHz Ogg Vorbis. It is deterministic on one machine, like the export. `sfx report`, `sfx mask` and `sfx page` measure the result and make a page to listen to it ([26 §9](../docs/design/26-audio.md#9-working-on-sounds)). The recipe format is documented at the top of `crates/mftr-synth/src/recipe.rs`.
- **Validate** checks the rig standard, caps, clip catalogue, markers, root motion and loop seams ([10 §8.4](../docs/design/10-characters-and-animation.md#84-validation-ci-and-add-on)). CI runs it on every push.

## Authoring rules (short version)

- Face **−Y** (towards you in Front view), Z up, 1 unit = 1 m = 100 u, A-pose. `_l` bones on +X.
- One clip = one action on its own NLA track (the **New clip** button does this). Clips play **in place**: the sim moves the unit.
- Set markers with the panel buttons on the current frame: `fire` exactly where the sim fires (the validator checks it against the champion's data), `end` on one-shots, `loop_in`/`loop_out` for loop regions, `foot_l`/`foot_r` on locomotion contacts.
- A looping clip's last frame repeats its first.
- A bone with no channel in a clip is at **rest** there. The exporter drops channels that never leave rest.
- Material slots: `skin`, `cloth`, `metal`, `emissive`, plus `accent` (the team color). Colors live in the vertex color attribute `Col` (alpha = baked occlusion). No textures.

The library clips in `library/biped` started as **scripted block-outs** (`tools/blender/mftr_blender/library.py`): key poses and timing that already follow the markers and the timing contract. Polish them in Blender. Re-running the block-out script overwrites them.
