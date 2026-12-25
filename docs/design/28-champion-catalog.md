# 28 — The Champion Catalog

The Champions page of the front end ([27](27-front-end.md)): who everyone is, what they can do, and what it
looks like when they do it. Decision: D90.

## 1. What's on the page

- **The champion, large, on the backdrop's stage.** Drag to turn it, the wheel comes closer until the
  face fills the picture, a click shows one of its moves. It has a warm key light and a cool rim
  light of its own, on the champion alone, so it looks the same whatever the map's season.
- **The left column:** name, class, difficulty (one to three diamonds), the hook in a sentence, then six
  buttons: the champion (how to play, how to play against), the passive, and Q W E R. An ability
  shows what the tooltip in a match shows, with the numbers of every rank.
- **The demonstration** takes the stage's place while an ability is open: the ability used on somebody,
  with its animation, effects, damage numbers and sound, over and over, and a sentence under it on
  what to look for.
- **Everyone along the bottom,** the player's own champions from the creator too, and **Play** as this
  one.

Keys: P and the player's own ability keys open an ability, A the champion. Esc goes from an ability
back to the champion, then out.

## 2. Where it comes from

Nothing about a champion is written in the client. `MatchClient.champion_about` gives the recipe's
`about` block ([25](25-champion-kits.md)) and the abilities' data; the text is the tooltip's
(`AbilityTooltip.page`), and the icons are the HUD's. A changed kit changes its page. A
champion whose `about` isn't written yet shows its abilities' names in place of the tips.

## 3. Demonstrations

A demonstration is the real game: a practice server on this computer (`LocalServer`, as the creator's
Test) runs the arena, and a **director** (`mftr-server/src/demo.rs`) sets a scene before the tick and
hands in commands as players would. The simulation does the rest, so a demonstration can't show something the
ability doesn't do.

The page watches as a spectator through a second instance of the main scene in a viewport of its own
(`client/scripts/demo.gd`, `main.gd` with `demo_of` set): the same bodies, effects and sounds as a
match, on a summer's day whatever the season and weather, and without the menus, the HUD, the settings
or the window. It shares the champions' models, the portraits and the sound banks with the game. The
camera holds everyone in the scene and follows whoever is carried out of it. The server and the
second instance start with the page, reachable from this computer only (127.0.0.1), and
end with it. While a demonstration is on, the stage behind it isn't drawn.

### Scripts

`crates/mftr-server/demos/<champion>.demo` has one scene per ability:

```text
[q] Chainhook                 the ability it's for, by name
say The first enemy it meets comes to him.
wall 850                      a wall this far ahead; without it, open ground
foe 560,-150                  who's there: foe, foe2, ally, ally2, minion, minion2…
for 6.5                       seconds until it starts over (4.5)
0.8 q 850,-227                at 0.8 s he casts Q there
2.4 hit foe
```

Points are game units from where the champion starts: `x` ahead (right on the screen), `y` toward the
camera. A name means where that unit is by then. A foe can be a champion of choice and start hurt
(`foe 300,0 Rook @0.4`). A step can name who acts (`1.4 foe go 300,0`). What they can do: `q w e r d f`,
`go`, `hit`, `stop`, `hurt`, `mote`, `stoke`.

**A script belongs to an ability by name.** When a slot's ability has another name, or no script,
the scene is made from the ability's data instead: somebody at a sensible distance (a hurt ally for
an ability for allies), the cast, every recast inside its window or on its beat, and a blow after
it. That covers the player's own champions and kits that changed since.

`cargo test -p mftr-server demo` plays all of them without a window: every script must be readable, every
ability must be cast, and every ability that deals damage by its own shape must hurt somebody. With
`-- --nocapture` it lists who lost how much health.

## 4. Cost

Measured at 1920×1080 with uncapped frames in a debug build, one run each, the average of 4 s on
Bastion's page, then on his Q:

| | The champion | A demonstration |
|---|---|---|
| RTX 5070, High | 666 fps | 590 fps |
| AMD integrated graphics, High | 176 fps | 38 fps, before its edges were smoothed at 2x there instead of 4x (18% faster) |
| AMD integrated graphics, Medium | 267 fps | 75 fps |
| AMD integrated graphics, Low | 250 fps | 137 fps |

A demonstration draws what a match draws, on about half of the window, with the Graphics settings. The page
first draws without it and sets its stage 0.8 s later. That, and each champion's first
appearance in a scene, costs one or a few frames of 60 to 350 ms in a debug build.

## 5. Open

- The scenes run at level 1, rank 1, without items.
- Marks only the player of a champion sees in a match (the beat ring of Three Tolls, which double is real)
  aren't in the demonstrations: they are watched from outside.
