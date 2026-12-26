# MFTR — Moba For The Rest (of us)

> Working title. A free, open-source, self-hostable 5v5 MOBA built on the Godot engine.

MFTR aims to deliver the thing players love about the best-known lane-based MOBA: the **realtime feel**. You can see skillshots coming and react to them, and good mechanics let you dodge them. It does this without kernel anti-cheat, paid skins, a launcher-sized download, or depending on one company's servers.

- **5v5, three lanes, jungle, epic objectives.** We start from the familiar formula, then make it our own.
- **Netcode first.** Server-authoritative, built so that what you see is what the server decides.
- **Self-host in one binary.** Run your own server for friends, a community or a tournament. Federation comes later.
- **Tiny download.** Stylized low-poly art with materials generated from noise in shaders, so there are almost no texture files.
- **Linux is first-class.** So are Windows and macOS.

## Status

**M0 (foundations)** is in place: a deterministic Rust simulation, the netcode core (sub-tick commands, own-champion prediction, reconciliation, clock and margin control loops), a dedicated UDP server, a headless Netcode Lab, and a Godot client. **M1 (Duel Sandbox)** is in progress: unit collision, skillshots and the dodge rig, an arena with walls, brush and fog of war, and placeholder champions you can duel with (slices 1–4; six since M2, ten since M3). Design docs: start with the [design index](docs/design/README.md). Results so far: [roadmap](docs/design/08-roadmap.md).

## Build & run

**New here? Start with the [setup guide](docs/setup.md).** On Windows, `scripts\setup.cmd` checks and installs everything, then `scripts\play.cmd` runs a server and the client.

Requirements: Rust (stable, via [rustup](https://rustup.rs); `rust-toolchain.toml` pins the channel) and [Godot](https://godotengine.org) 4.7.2 (4.5 or newer runs it). On Windows, Rust needs the MSVC C++ build tools.

**NixOS / Nix:** `nix develop` (flakes enabled) gives you the pinned Rust toolchain, Godot and the runtime libraries Godot needs. The first run creates `flake.lock`; commit it. Inside the shell, `$MFTR_GODOT` points at the Godot binary.

**A fresh checkout run from the command line** (not opened in the editor first) needs Godot to import it once, or the extension's classes are missing and the game shows a grey screen: `godot --headless --path client --import`.

Start a server:

```bash
cargo run --release -p mftr-server -- --bind 127.0.0.1:7777
```

Build the Godot extension (once, and after Rust changes):

```bash
cargo build -p mftr-gdext
```

Then open `client/project.godot` in Godot (4.5+) and press Play. **Play** starts a match on your own computer with no server to run (the game starts one, hidden, and stops it with the match; from source, build it first: `cargo build -p mftr-server`); **Change** picks the mode, map, bots and champion. To play with others, **Join a server** asks for one (`127.0.0.1:7777` for your own; servers you've joined are remembered, with their game type, for one-click joining), whether to play or spectate and, under **Advanced**, the blind playtest and a champion for duel and sandbox servers. Then pick what to play: the server offers ARAM, ARAM: Mayhem, ARAM: Hyper and Classic 5v5, each **Versus** (humans on both teams, bots in the empty seats) or **Co-op vs bots** (humans together on blue), and puts you in a match of it, starting a new one when the others are full ([13](docs/design/13-server-instances.md)). Esc leaves a server. For the **Duel Sandbox** (blue spawns west, red east, with minion clumps in between), start the server with `--scenario duel`. Twelve champions: **Ember** (skillshot mage), **Vesper** (marksman), **Bastion** (tank: pull, knock-up), **Rook** (bruiser: cleave, heal, lunge), **Lumen** (enchanter: heals and shields allies), **Shade** (assassin: lunges), **Quill** (artillery mage: long-range areas), **Cairn** (warden: ally shield, root, knock-up), **Marrow** (battlemage: drain nova, root, self heal), **Wren** (skirmisher: poke, caltrops, pounce), **Troth** (enchanter: threads that tie people together) and **Kedge** (bruiser: an anchor every ability comes from). Duels alternate Ember and Vesper and ARAM hands them out in turn; or pick one in the menu (or with user arguments, which skip the menu: `godot --path client -- 127.0.0.1:7777 --champion shade`).

| Input | Action |
|---|---|
| Right-click ground / enemy | Move / attack |
| A, then left-click, or Shift + right-click | Attack-move |
| Q W E R | Abilities, cast at the cursor (skillshot, delayed area, dash or blink, hard-CC skillshot) |
| D / F | Blink / Barrier |
| Ctrl + Q / W / E / R | Spend an ability point (ARAM) |
| P | Shop (ARAM: buy while dead or in your fountain) |
| S | Stop |
| Drag an item on the bar | Rearrange your items (any time) |
| F1 / F2 | Net graph / client collision proxies (to feel the difference) |
| F3 | Champion models / placeholder shapes |

**Blind playtest** (helps us tune netcode against how it *feels*): choose **Blind playtest** under **Join a server → Advanced** (or start it with `godot --path client -- --blind 127.0.0.1:7777`). You'll play 10 one-minute rounds under hidden network conditions and rate each one. Your answers go to `blind_results.tsv` in Godot's user data folder (the path is shown at the end). Send us that file; `mftr-tools blind-report blind_results.tsv` summarizes it. The [playtest guide](docs/playtest.md) has the full steps for testers and organizers.

**ARAM on The Bridge** (M2): pick ARAM. You get one lane with turrets, a Gatehouse and a Base per team, minion waves every 30 s, health relics and a fountain; destroy the enemy Base to win. You start at level 3 with 1,400 gold: press **P** in the fountain to shop. Bots (`mftr-tools bot --duel`) also play it, though not well yet.

**Art:** champion models and animations are Blender 5.2 sources in `art/`, built to the rig standard and timing contract of [10](docs/design/10-characters-and-animation.md). See the [art guide](art/README.md) for the add-on, headless export and review renders; `cargo run -p mftr-tools -- pack validate art` checks them.

**Hosting:** see the [hosting guide](docs/hosting.md). The short version: `docker compose -f deploy/compose.yaml up -d` runs a server on UDP 7777 that plays every mode, as many matches at once as players fill. On NixOS, import the flake's module and set `services.mftr.enable = true` (see the guide).

**Releasing:** run `scripts/bump-version.sh X.Y.Z` (it updates `Cargo.toml`, `Cargo.lock` and the macOS export preset together; CI builds with `--locked`, so a hand-edited version fails), merge that to `main`, then tag the merge commit on `main` with `scripts/tag-release.sh`. The tag builds and publishes the release from exactly that commit, with `latest.json`: the signed manifest clients check at start to tell players a newer version is out. Once the release is published, CI moves the `release` branch to it, which servers follow ([hosting](docs/hosting.md#updating)). Signing needs the `MFTR_RELEASE_KEY` repository secret, the private half of the key whose public half is `RELEASE_KEY` in `crates/mftr-client/src/update.rs`; `mftr-tools release-key FILE` makes a new pair (then replace `RELEASE_KEY`; clients built before trust only the old one).

**ARAM: Mayhem** (M3) is ARAM with augment drafts. At levels 1, 7, 11 and 15 you're offered three augments (60 in all) and click one to keep it (or reroll once) while you keep playing. Every champion's augments show as diamonds above its health bar. ARAM: Mayhem (Hyper) plays it under Hyper rules: Q, W and E recharge four times as fast and attacks are 50% faster.

**Mayhem: Horde** is five-champion PvE co-op on The Bridge: defend your Base against 20 growing minion hordes, with the Azure Warden miniboss on wave 10 and the Ember Brute boss on wave 20. Clear wave 20 to win, then continue into endless survival with the same build. Pick **Mayhem: Horde → Co-op Horde** in the mode list; bots fill empty blue seats. Gold and XP are shared, and existing Mayhem augment drafts open before waves 1, 6, 11 and 16. Recall home to heal and shop between waves. See the [Horde guide and balance notes](docs/horde.md); `mftr-tools botmatch --horde` checks a complete run and its replay.

**Classic 5v5 on Crossroads** (M4, in progress) is the three-lane map, with a river and jungle between the lanes. You start at level 1 with 500 gold, the fountain heals, and B recalls you home (8 s). Outer turrets shed gold-paying plates until 14:00, and structures shrug off most champion damage while none of your minions are near. Twelve jungle camps spawn at 1:30: take **Claim** in F (the shop's switch, in your fountain) to finish them, and the Azure Warden and Ember Brute give buffs. Press T to place a stealth ward (or sweep with the Sweeping Lens), and buy control wards to find the enemy's. The epic objectives come next ([roadmap](docs/design/08-roadmap.md)).

**Map editor:** in the Workshop, from the home screen (or `-- --map-editor`) draws lane maps: lanes, the river, jungle paths, tall grass, clearings, rocks, camps, great objectives and (ARAM maps) health relics on one team's half, turned half a turn for the other (as on the reference 5v5 map). Maps are Classic (like Crossroads) or ARAM (one lane, like The Bridge); both built-in maps open in it. It checks the rules as you go, shows the map as the game will draw it (Actual view), and exports `.mftrmap` files. Host one with `mftr-server --map FILE` (it adds Classic, or the ARAM modes, on that map to what players can pick): players download it as they join. Trace over an image with Load image, or start it with `-- --dev-overlay FILE`.

**Champion select, spectating, reconnect:** every match starts with champion select, humans replacing bots: ARAM modes are all random with rerolls and a team bench; in Classic you pick any champion your team doesn't have. A match already under way takes newcomers too: you choose a champion and take over a bot's seat, at its level and with its gold plus a refund of its items. After each match, everyone still connected gets a new champion select. Start the client with `-- --spectate` to watch (N cycles champions, Tab shows the match breakdown). If the client crashes or the connection drops, a bot plays your champion until you join the server again, and then you get it back (the match holds your seat until it ends). Leaving with Esc leaves your champion to a bot for good.

**Bots and replays:** server bots take every seat no human has, and `--replay DIR` records each match into DIR. `mftr-tools replay FILE` re-simulates a recording and checks it, and `mftr-tools botmatch --seed 3` plays a 10-bot ARAM match headless in a couple of seconds.

No one to duel? With `--scenario duel` on the server, start a sparring bot: `cargo run --release -p mftr-tools -- bot --server 127.0.0.1:7777 --duel --seconds 600`. Other development scenarios: `--scenario minions` (minion-block sandbox), `--scenario dodge` (turrets that fire skillshots at you) and `--scenario empty`. To join another machine's server, type its address in the start menu (or pass it as a user argument: `godot --path client -- 192.168.1.10:7777`).

**Graphics and performance:** Settings → Graphics has quality presets (Ultra, High, Medium, Low) for everything that costs frame rate; the first run picks one for your graphics card, and laptops with integrated graphics get Medium. To measure: `godot --path client -- 127.0.0.1:7777 --graphics low --perf-report 20` plays 20 s and prints frame and GPU times ([05 §9](docs/design/05-art-and-assets.md#9-performance-targets)).

Headless tools:

```bash
cargo test --workspace --release
```

```bash
cargo run --release -p mftr-tools -- netlab --profile all --scenario dodge
cargo run --release -p mftr-tools -- netlab --profile mid --clients 2 --scenario duel
cargo run --release -p mftr-tools -- blind-report blind_results.tsv
```

```bash
cargo run --release -p mftr-tools -- bot --server 127.0.0.1:7777 --profile rough
```

## Repository layout

| Path | What |
|---|---|
| `crates/mftr-sim` | Deterministic simulation: ticks, movement, pathing, vision, champions, combat, analytic projectiles |
| `crates/mftr-net` | Wire protocol: bit-packing, packets, messages, link conditioner, clock sync |
| `crates/mftr-client` | Engine-independent client runtime: prediction, reconciliation, interpolation |
| `crates/mftr-server` | Authoritative server core and the `mftr-server` UDP binary |
| `crates/mftr-tools` | Netcode Lab (headless, link-conditioned) and UDP bot |
| `crates/mftr-gdext` | Godot GDExtension (`MatchClient` node) |
| `client/` | Godot project: scenes, shaders, GDScript |
| `docs/design/` | Design documents and decision log |

## License

Code: **AGPL-3.0-or-later**. Art and content: **CC BY-SA 4.0**. See [naming & legal](docs/design/09-naming-and-legal.md).

MFTR is an independent project, not affiliated with or endorsed by Riot Games. It aims to feel familiar to players of the genre while using only original names, characters, art, audio and text.
