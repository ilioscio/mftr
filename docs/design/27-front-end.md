# 27 — Front End: the Menus

What a player sees before a match and after it. Decision: D88.

## 1. What it's for

Someone who has just installed the game wants to play it. So:

- **Home has one thing to do: Play.** It starts a match against bots at once ([13 §9](13-server-instances.md#9-play-vs-bots-the-players-own-server)).
  The line under it says exactly what will start, and changes it.
- **Everything else is a page of its own,** one step from home, with a sentence on what it's for.
- **Tools for making things are in the Workshop,** not on the home screen. Options for developers
  and testers are folded away under *Advanced*.
- **The game is on screen from the first page:** the real map in its season with a champion
  standing in it, not a form on a dark background.

## 2. The pages

| Page | What it does |
|---|---|
| **Home** | Play; what Play will start, with Change; Join a server, Champions, Workshop, Settings, Quit. News (a newer release, why the last match ended early) at the top right |
| **Play vs bots** | Mode, map, bots and champion around the chosen champion, and Play |
| **Join a server** | An address, play or spectate, recent servers one click away. Advanced: the blind playtest and a champion for duel servers |
| **Host for friends** | A match on this computer that friends on the home network join: the mode, the map, the bots, and whether friends play together or against each other, chosen as in Play vs bots ([13 §10](13-server-instances.md#10-host-for-friends)) |
| **Champions** | The catalog ([28](28-champion-catalog.md)): everyone up close, their abilities with live demonstrations, and Play |
| **Workshop** | The champion creator and the map editor: what each is for, what can be done with the result; each thing made has **Play it now** and **Edit** |
| **Result** | After a match against bots: won or lost, everyone by name with the damage they dealt to champions, Play again |

Queues, connecting, champion select, loading and the match menu use the same stage, colors and
type. The match menu is titled **Menu** and says that the match goes on: nothing pauses.

**Keys.** Each page starts with its main button focused. Arrows and Tab move, Enter presses, and Esc
goes back the way you came. At home Esc does nothing. Closing an
editor returns to the Workshop; leaving a server returns to Join.

**Nothing made is lost.** Closing an editor, or opening something else in it, with unsaved changes
asks first (`unsaved.gd`), and so does the window's own close button.
What isn't saved is kept within a few seconds beside the player's files (`recovery.gd`, never over
one), so a crash loses next to nothing: the Workshop says it's there, the editor offers it, and
it's gone once it's saved or thrown away. A practice duel plays a copy, so trying a champion
doesn't save it. *Save* puts a new map or champion with the player's others, where the play
page finds it, and never over one that's there.

**The first start.** The menu opens at once. The champions are built behind it, on all
but two of the computer's threads (at least one), and the portraits fill in where their
initials stood, moving nothing. Whoever is looked at, here, in the catalog or in champion select, or
about to be played, goes to the head of the line (`MftrModel.forge_first`). Until a champion is built the
stage is empty and says so over its name. What a match does about it is in
[13 §4](13-server-instances.md).

**The first match.** The loading screen shows the keys a match is played with, as they're bound. Over
the ability bar, one line says how to move, and one how to find the champion again once they've been
out of sight for two seconds. Each goes for good once its key has been used (`hints.gd`).
What a match is about is said the same way: three lines on the loading screen, and over the bar one
at a time: walk with the minions, break the turrets in order, then the Gatehouse and the Base. Each
goes once it has been done, and all of them after three matches; Horde has lines of its own.
Mayhem, Hyper and Horde say what's different in them the first two times each is played, on the
loading screen, under the augment choice, and in Horde over the bar between the first waves.
Nobody's first PLAY is random: it picks Vesper and says why (`Solo.FIRST`), and after that match
it's random until a champion is picked.

**Sizes.** Pages are laid out for at least 1280×720; a smaller canvas (a small window at a large
HUD scale) shows that layout shrunk to fit.

`client/scripts/front.gd` holds the pages. `main.gd` keeps the connection, the server list and
the editors.

## 3. The living backdrop

`client/scripts/stage.gd` builds the map with the match's own code in a SubViewport with a world of
its own, and puts a champion on the lane before blue's outer turret, with a key and a rim light of its own. Each page has a view of it,
and the camera glides from one to the next.

- **The menu never waits for it.** Pages draw at once over a flat backdrop. The map is built half a
  second later, about 5 ms a frame over some 45 frames (`pace.gd`; the baked shade on a thread of
  its own), and fades in. The longest single piece takes 40 to 65 ms in a debug build; it was 350 ms
  when the map was built in three steps.
- **The first page waits for its shaders under a cover.** On a first start the first frames take
  0.25 s, or 1.8 s with two threads, while the graphics driver compiles. The page is drawn meanwhile
  under a cover that looks like the empty backdrop, and slides in once frames come quickly (at most 12
  of them). The map's shaders are read there too, so they compile before it needs them. The longest
  frame anyone sees on a first start went from 0.25 s to 0.13 s, and from 2.0 s to 0.37 s with two
  threads: the map's first picture, which is left.
- **At most 30 pictures a second,** except while the camera glides, and at most 1440 lines.
- **In layers where it would cost too much.** With World detail under High, on integrated graphics,
  or where a whole picture takes over 9 ms of GPU time, the map is a still and only the champion is
  drawn live over it. The camera then cuts instead of gliding.
- **It's gone during a match:** freed when the match starts, built again after it. The match's own
  3D view is off while the menus are up.

Measured at 1920×1080 with uncapped frames in a debug build, one run each:

| | Front end, High | Front end, Low | The menu before, High | The menu before, Low |
|---|---|---|---|---|
| AMD integrated graphics | 322 fps | 333 fps | 86 fps | 134 fps |

The first version drew the whole map live on integrated graphics and ran at 21 fps there; that's
why the layers exist.

### The match's own world

A match is built the same way, behind its loading screen, about 16 ms of each frame (`_build_map` in
`main.gd`, `BUILD_MS`): the champions' models and effects and their shaders are read while a thread
looks for the shops' places, then the cliffs, the scenery and the sky go up, then everybody on the map
gets a body, a few a frame, and the stalls and their keepers. The server hears from us in every frame
of it; it gives up a player it hasn't heard from in 10 s, which building in one go could come near on
a slow computer. The bar shows how far it is, and the screen goes once everything is there and has
been drawn for 0.3 s, but never before 3 s.

Release build, 1920×1080, median of three starts, "threads" the ones the game was allowed to use:

| | Longest frame before | now | From the match's start to playing, before | now |
|---|---|---|---|---|
| Classic, 16 threads | 1378 ms | 94 ms | 4.5 s | 3.3 s |
| Classic, 4 | 1353 ms | 99 ms | 4.5 s | 3.3 s |
| Classic, 2 | 1800 ms | 127 ms | 4.9 s | 3.3 s |
| ARAM, 16 | 651 ms | 84 ms | 3.9 s | 3.4 s |
| ARAM, 4 | 555 ms | 88 ms | 3.8 s | 3.4 s |
| ARAM, 2 | 768 ms | 115 ms | 4.0 s | 3.4 s |

Changing the season in the middle of a match works the same way at 4 ms a frame (`IN_USE_MS`), beside the
old map, which stays until the new one is whole: the snow goes first, the new trees about a second later.
Its longest frame went from 352 to 391 ms down to 46 to 83 ms. The demonstrations on a champion's page (28 §3)
set their stage at that pace too, which took the longest frame from 206 to 286 ms
down to 105 to 125 ms.

## 4. Tests

`client/tests/front_test.gd` opens every page at four window sizes and checks that each button is on
the screen and something is focused, that Esc goes back the way in, and that home shows no tools:

```
godot --headless --path client --script res://tests/front_test.gd -- --no-update-check
```

## 5. Open

- **Friends over the internet.** Host for friends stops at the home network; from elsewhere it takes a
  dedicated server ([hosting.md](../hosting.md)).
