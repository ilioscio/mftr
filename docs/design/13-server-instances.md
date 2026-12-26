# 13 — One server, many matches

A server process listens on one port and plays whatever its players ask for: they connect, pick
a mode, and land in a **match instance** of it. Instances come and go with their players; a
busy server runs many at once (D57). This replaces one process (and one port) per mode.

## 1. Queues

What a server offers is a list of **queues**, each a mode on a map, played one of two ways:

| Part | Values |
|---|---|
| **Mode** | ARAM, ARAM: Mayhem, ARAM: Hyper (on The Bridge), Classic (on Crossroads, or on each map file the host lists: one queue per map) |
| **Side** | **Versus**: humans on both teams, bots filling in. **Co-op vs bots**: humans on blue, bots on red |

So a server with one extra map offers 5 × 2 = 10 queues. The host can narrow the modes, and
offer a mode on one side only (`aram-coop`, `classic-versus`). The
sandboxes (Duel, Minions, Dodge, Empty) aren't offered by hosted servers; `--scenario NAME`
still runs a single-queue server of any scenario for development and tests.

Mayhem: Horde adds one co-op-only queue on The Bridge (and on each hosted ARAM map). It
has five blue champion seats, filled by humans or bots, against horde waves, with the
existing champion-pick lobby. `horde` and `horde-coop` select it; `horde-versus` is rejected.
Clearing wave 20 secures campaign victory and continues into endless, so the instance
remains joinable until its Base falls. See [the Horde rules and balance](../horde.md).

## 2. Joining

1. The client connects (the secure handshake, D40) and says hello without a queue. The server
   answers with its queues: for each, its name, its map, and how many humans are playing it.
2. The player picks one. The client says hello again with it.
3. The server **places** the player:
   - Among the queue's instances with room for a human, the one with the most humans; on a
     tie, one still in champion select, then the oldest. Room: a bot to replace that isn't
     holding a dropped player's seat (§4); in co-op, on blue.
   - None has room: a **new instance**, in champion select. At the host's limit of instances,
     the player is told the server is busy.
   - The team (Versus): the one with fewer humans that has a bot to replace; on a tie, blue.
4. In champion select, the player gets a slot as today. In a match already playing, the player
   gets a short champion select of their own (§3), then takes over a bot.

A spectator picks a queue too and watches its busiest instance.

## 3. Champions

- **ARAM modes** stay all-random: champion select deals each player a random champion their
  team doesn't have, with rerolls and the team bench (06 §2). At most two champions are on both
  teams, in every mode: bots take others to keep it so (`Lobby::spread`), as long as any are free.
- **Classic** becomes a pick: any champion the team doesn't have yet (the opposing team may
  have it too). A player who doesn't pick before the countdown ends keeps the one dealt to
  them at the start.
- **Joining mid-match**, the player has 20 s to choose: in ARAM modes, a dealt champion with
  one reroll; in Classic, a pick. Then the bot's champion leaves and the player's appears in
  the fountain with the bot's experience (so its level and ability points), and gold equal to
  the bot's gold plus the full price of its items (a refund: the player buys their own build).
  It's recorded in the replay as a *takeover*, which re-simulates like a join.

## 4. Drops

- A player whose connection goes silent (10 s) is replaced by a bot at once. The bot keeps
  the champion, its items and its gold, and plays on (shopping only steps of its own build
  path that still fit).
- The seat stays the player's for the rest of the match: nobody joining takes it over. When
  the player reconnects (the same session token, from any address), the bot hands the
  champion back as it is then.
- When a match ends and champion select starts again, dropped players' seats are freed.

**What the player sees** (`client/scripts/lifeline.gd`). The server lets go of a silent player without
a word, so the client watches the silence itself. After 3 s without a packet it says "Connection lost,
trying again…", with Leave; after 5 s it starts over in a fresh scene and connects with the match's
token, without a goodbye (which would give the seat up). After 25 s of that it goes back to the menu and
says why. Only time in which the client was listening counts, so a freeze of its own isn't mistaken for
the server's.

**A match waits for its champions, connected.** An update means that every champion is forged again,
which happens behind the menu ([27 §2](27-front-end.md)). Joining doesn't wait for it: the waiting is done
in champion select, where the server hears from us all along. Our own match against bots says
it's ready once the champions in it are built, ours first, behind the forge screen; the player can start
without the others. In a champion select with other players, Ready is held until then, and a line
says who is still being built. If the server's minute runs out first, the loading screen waits on: up to
45 s for our own champion and 12 s for the others. Whoever is later than that, or has just been brought by
somebody, is drawn as the template until its own model is there: nothing in a match waits for a forge.

`client/tests/connection_test.gd` plays all of it with real servers: a match on an empty forge cache, a
champion not built yet, a freeze of 12 s and the way back to the same champion, and a server that stops.

## 5. Instances

- An instance is what one server process ran before: a match, its bots, champion select, its
  connections and its replay. The server routes each connection to its instance.
- An instance with no humans (connected, in champion select, choosing a champion, or holding
  a dropped seat) stops. One whose humans have all dropped stops 60 s after the last one did,
  so a solo player with a flaky connection can still come back.
- On a `--scenario` server (development) a spectator can watch bots alone: a match starts for
  them if none runs, and it keeps running while anyone watches. When its bots take every seat
  (`--bots` counts toward `--max-players`), a player is told the server is full; no match is
  started for them.
- When a match ends, its players go back to champion select together, as today.
- Instances tick on one shared grid, so they're due together, and step in parallel on a pool
  of worker threads (one per core by default, `--workers N`). The threads live as long as the
  server: what a thread keeps between ticks (pathfinding's scratch grid, megabytes) is built
  once. The results are exactly those of stepping the matches in turn.
- Each one's replay is written to the replay directory as
  `<started>-<queue>-<instance>.replay`.

## 6. Cost

A Classic match with ten bots simulates a tick in about 0.1 ms (release build). That's 0.3%
of a core at 30 ticks a second, so the simulation isn't what limits the count of matches. The
per-player work is: fog of war, snapshot deltas, encryption and bandwidth (§8 has the
measurements).

## 7. Hosting

`mftr-server` offers every full-match queue by default:

```
mftr-server [--bind ADDR] [--key FILE] [--modes aram,mayhem,hyper,classic]
            [--map FILE.mftrmap]... [--max-matches N] [--replay DIR]
            [--bot-tier recruit|veteran|elite|nightmare]
mftr-server --scenario NAME [...]   # one queue, any scenario (development)
```

NixOS: one `services.mftr` server replaces `services.mftr.servers.<name>`, and
`services.mftr.sandboxes.<name>` runs the Duel Sandbox, the dodge rig and the other test
grounds as servers of their own (hosting.md).

## 8. Measurements

`mftr-tools loadtest` runs many full matches in one hub, in process: ten simulated players per
match click around the whole map (moves and stops, 3–8 clicks a second in bursts) while server
bots fight in the other seats. It times only the server's work (no sockets or encryption).
With `--watch` the ten seats are bots and the players only watch, so every tick is a real fight; `--runs N`
repeats the same match and keeps each tick's least time, which tells our own slow ticks from the
machine's; `--champion-file` brings champions along,
and `--team NAME,...` says who plays, blue and red in turn: without it ten seats never see the eleventh champion
(a development server has `--lineup` for that).
Measured on a 16-thread desktop (release build, Windows), 20 s per run, with jump-point
search (D58):

| Mode | Matches | Workers | Time per tick (avg / worst) | Share of one core | Per match | Down per player |
|---|---|---|---|---|---|---|
| ARAM | 1 | 1 | 0.11 / 5.3 ms | 0.3% | 0.3% | 8.1 KB/s |
| ARAM | 8 | 1 | 0.87 / 7.4 ms | 2.7% | 0.3% | 8.2 KB/s |
| ARAM | 32 | 1 | 3.5 / 10 ms | 11% | 0.3% | 8.3 KB/s |
| Classic | 1 | 1 | 0.23 / 12 ms | 0.7% | 0.7% | 8.5 KB/s |
| Classic | 8 | 1 | 1.9 / 20 ms | 5.9% | 0.7% | 8.6 KB/s |
| Classic | 8 | 8 | 1.1 / 17 ms | (wall) 3.4% | | 8.6 KB/s |
| Classic | 32 | 8 | 2.9 / 22 ms | (wall) 9.0% | | 8.7 KB/s |

Before D58 (A* over every cell), the same machine:

| Mode | Matches | Workers | Time per tick (avg / worst) | Share of one core | Per match | Down per player |
|---|---|---|---|---|---|---|
| ARAM | 1 | 1 | 0.25 / 13 ms | 0.8% | 0.8% | 8.1 KB/s |
| ARAM | 8 | 1 | 2.1 / 30 ms | 6.2% | 0.8% | 8.2 KB/s |
| ARAM | 8 | 8 | 1.5 / 27 ms | (wall) 4.4% | | 8.2 KB/s |
| ARAM | 32 | 1 | 8.6 / 37 ms | 26% | 0.8% | 8.3 KB/s |
| ARAM | 32 | 8 | 3.7 / 30 ms | (wall) 11% | | 8.3 KB/s |
| Classic | 1 | 1 | 1.1 / 80 ms | 3.3% | 3.3% | 8.5 KB/s |
| Classic | 8 | 1 | 9.4 / 131 ms | 28% | 3.5% | 8.6 KB/s |

A real server (encrypted UDP on loopback) with two full ARAM matches of headless clients used
3.1% of one core in all, about 1.6% per match: sockets and encryption double the in-process
cost. It sent 172 KB/s (8.6 KB/s per player) and its ticks took 0.7 ms (worst 2.5 ms).

What it means:
- **The simulation is cheap; players cost.** Ten bots alone simulate an ARAM tick in 0.015 ms
  and a Classic one in 0.034 ms. A match's cost is its players' snapshots (vision, deltas,
  encoding) and **pathfinding** for their clicks. With A* over every cell, a path to a random
  point averaged 0.27 ms on The Bridge and 1.2 ms on Crossroads (worst 10 ms), on grids of 425²
  and 580² cells; jump-point search (D58) brings that to 0.07 ms and 0.20 ms (worst 1.2 ms):
  `cargo test --release -p mftr-sim path_bench -- --ignored --nocapture`.
- **Spikes come from clicks landing together.** Each test match has one big tick, when all ten
  players' first clicks arrive at once and ten long paths are searched out of the fountain:
  12 ms on Crossroads now (80 ms with A*), 5 ms on The Bridge. Real players don't click in
  lockstep.
- **Capacity:** per core, about 150 ARAM matches or 70 Classic ones (with networking, which
  about doubles the in-process cost, against the 33 ms tick). Bandwidth: 85 KB/s per match
  (0.7 Mbit/s), so a 100 Mbit/s uplink carries about 140 matches. On a small VPS, bandwidth or the default `--max-matches 32` comes first.

## 9. Play vs bots: the player's own server

**Play** on the home screen ([27](27-front-end.md)) starts a match on the player's own computer, as
last chosen, in one click; **Change** picks the mode (ARAM, Mayhem, Hyper, Classic, Horde), the map (the
mode's own, or one saved in the map editor), the bots' tier and the champion (any mode, random,
or one from the creator). There is no single-player engine: the client starts the same
`mftr-server` (D87), hidden, and joins it like any other. It ships beside the game in every
client package.

```
mftr-server --local --modes mayhem-coop [--map FILE.mftrmap] --bot-tier recruit --pick
            --max-matches 1 --workers 1 --player-champions on --champion-budget off
```

- **Reachable by nobody else.** `--local` listens on 127.0.0.1 alone, so nothing on the network
  sees it and Windows' firewall doesn't ask. The system picks a free port, so nothing it could
  be using is ever taken, and two games can run at once. The key is made for the run; the server
  prints `local 127.0.0.1:PORT#FINGERPRINT`, and the client joins with that key pinned.
- **It can't outlive the game.** The client holds the write end of the server's standard input,
  and the server ends when that closes. The operating system closes it however the client ends:
  leaving the match, quitting, a crash, a kill. A thread of its own waits for it, so a busy
  server ends too. When told to stop, the client also waits for it to be gone (milliseconds),
  and kills it after 1.5 s. What it prints goes to files of its own beside the log, which the
  client reads as it looks (`localserver.rs`): no threads read pipes, which could outlast the game.
- **If the server dies**, the client notices at once, goes back to the menu, says so, and offers
  the server's log (`match-server.log` in the game's data folder, replaced on every start).
- **No second champion select.** The player has chosen already: the client takes the champion
  and says ready, and the match starts at once (`ready_seconds` is 0). `--pick` lets a champion
  be picked in the all-random modes. If the server refuses the choice (a champion file with a
  problem), champion select opens and says why.
- **The match's menu pauses it**, and the settings opened from there. The client writes `pause` and
  `resume` on that same standard input, so nobody can over the network, and no protocol changed. The
  server answers `paused` only for a player alone in a running match on a `--local` server, never on
  one for friends (§10), and the client goes on if there's no answer in 1.5 s. Both sides stop the
  match's time (`clock::Stopwatch`), so timeouts, prediction and interpolation don't see a pause,
  however long. The connection has its own time, and a packet a second keeps it up. Nothing is won by
  it: the client takes no orders, the server drops what comes anyway, the camera stays and the
  view is dimmed. The match goes quiet, loops too, and sounds under way go on after;
  what's timed by a clock asks `match_clock.gd`, and `delta` is 0 meanwhile.
- **When the match ends**, the client shows how it went on a page of its own, with Play again, and
  the server stops. For Horde that's the wave reached, minions killed and damage to the waves. It isn't remembered as a server, and has no seat to come back to.

The creator's Test (20 §10) keeps its server inside the client's process: it is a sandbox for one
champion, opened and closed often.

## 10. Host for friends

**Host for friends** ([27](27-front-end.md)) is §9's server with a door to the home network (D100). The
player picks the mode, the map, the bots' tier and whether friends play together (co-op) or against
each other (versus), and presses Host. Their own game joins at once and stays in champion select with
the address to give, while friends arrive.

```
mftr-server --home --bind 0.0.0.0:7777 --key <user data>/host.key --modes aram-coop [--map FILE]
            --bot-tier recruit --pick --max-matches 1 --workers 1 --player-champions on
```

- **Nothing listens until Host is pressed**, and it ends as in §9, with the game's hold on its standard
  input: Stop hosting, leaving, quitting, a crash, a kill. Everyone in it is told first (`Closing`), so
  friends read that the host stopped instead of waiting out a lost connection. While it runs, champion
  select and the match's menu show it with **Stop hosting**, and the match has a line at the top left.
- **Only the home network is heard.** The server looks at where a datagram comes from before anything
  else, and drops it unread unless that's loopback, a private IPv4 address (10/8, 172.16/12,
  192.168/16), link-local (169.254/16, fe80::/10) or a unique local IPv6 one (fc00::/7). A port the
  router forwards, or a public address of the computer's own, opens nothing. What this can't tell
  apart: a router or tunnel that replaces the sender's address with its own private one, and
  strangers on a shared network such as a café's. There is no join password, as servers have none.
- **The key and the encryption are those of any server** (D40). The key is kept (`host.key`), because
  friends' games remember it.
- **The match waits for the host.** There's no countdown until the host is ready; then the others have
  the usual minute. The host is the player who connects from the computer itself. Friends may also
  join later, in a bot's place (§3). After a match everyone is back in champion select.
- **The address** is the one the system uses towards the rest of the network, asked of the system
  without sending anything. Virtual adapters (WSL, virtual machines) have private addresses too, so
  with several there's a list, that one first.
- **Friends' games find it.** While the Join page is open it asks the network by broadcast every 1.5 s,
  on ports 7777 to 7780, and lists what answers: the mode, the map, how many are there, and whether the
  version fits. Only a server that hosts for friends answers, only to the home network, and never
  with more bytes than the question had, so it can't be used to flood anybody. The answer names
  neither the computer nor the player. It isn't trusted: joining checks the key as ever.
- **When it doesn't work, it says why.** A taken port: said, and Host uses the next one. Another version:
  as on any server, with the button to update. No answer at a home address: the three usual reasons
  (not hosting now, not the same network, the host's firewall).
- **Windows' firewall** asks the host the first time. The page says so and what to answer. MFTR never
  changes a firewall rule or asks for administrator rights. Refusing or closing the question
  leaves a rule that blocks the server, and Windows doesn't ask again; [hosting.md](../hosting.md)
  says how to undo it.

Tests: the address ranges, the gate, the question and its answer, waiting for the host, a taken port,
the goodbye and the kept key (`mftr-net`, `mftr-server`), and all of it through the real client with a
friend (`client/tests/hosting_test.gd`), kept to loopback.
