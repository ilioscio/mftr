# 24 — Combat Styles and Body Mechanics

How champions move when they fight (D84). [14 §3](14-champion-art-direction.md#3-weight-and-feel)
says what a blow's timing must look like; this doc is about the body that makes it, and about
every champion fighting like themselves and nobody else.

## 1. The problem

A clip used to be a few key poses with every joint eased from one to the next at the same time.
However good the poses, that's a puppet: a sword swung on a straight arm, a torso that turns
with the hand instead of before it, feet that slide. And although the designs were distinct, the
fighting wasn't: everyone wound up and hit with the same body.

A person who knows how to swing leads with the hips. The chest follows, the shoulder, then the
elbow, still bent; the arm opens late, into the blow, and the weapon arrives last and fastest.
The knees give to put weight under it.

## 2. Body mechanics (`mftr_blender.kinetics`)

Poses stay exactly as authored **on their keys**. Everything between two keys is solved again on
every frame when the pack is built:

- **The kinetic chain.** A key that leaves with the `strike` ease moves hips, spine, chest,
  shoulder, elbow and hand one after another, the last ones accelerating into the contact. The
  arm stays folded until late. Other eases keep the same order, gently.
- **Arcs.** A hand travels round its shoulder in the chest's own frame, so a turning torso
  carries the weapon with it. `via(side, out, fwd, up)` on the key a strike leaves from says
  which way round the weapon goes.
- **Feet.** Planted feet stay planted on every frame; a foot with a new place to be lifts and
  steps. Knees bend over the toes.
- **Joints.** The collarbone rises with the arm, elbows and knees never lock straight, the
  forearm shares the hand's roll.
- **Impacts.** `jolts=[(frame, strength)]` drops the hips and rings through the spine, damped.

It's baked, a key per frame, and the exporter thins the keys: the game pays nothing for it.

`mftr_blender.combat` is the vocabulary clips are written in: `plant(l, r)` (where the feet are,
which heel is up), `body(turn, lean, side, …)` (the trunk, with the eyes kept on the mark),
`hips(drop, …)` (where the weight is), `arm`, `fist` and `via`.

The creator's own moves (`moveset.py`) and every champion's own clips go through it. The shared
library's other clips (stuns, `cast_utility`), minions, monsters and shopkeepers don't yet.

## 3. The styles

A style is one idea that answers every question about how the champion moves. Each `build.py`
states it above the clips.

| Champion | Style | How it shows |
|---|---|---|
| Rook | **The bell-ringer** | He never lifts the maul with his arms: he drops his weight and rides round after the head. What one swing ends with, the next one uses. Four blows |
| Shade | **The harvest** | A low, side-on knife game. The elbow first, the edge a moment later, one hand always guarding the throat. Four cuts |
| Ember | **The furnace** | Boxing: the heel, the hip, the shoulder rolled to the chin, and the flame leaves at full reach. The other hand is back at the jaw. Four punches |
| Wren | **The magpie** | A trick-shooter who weighs nothing: shots on the way somewhere, hops and pirouettes, then sudden stillness. Four shots |
| Bastion | **The landslide** | Mass that starts slowly and can't stop: hooks, a backhand, both fists into the ground. Four blows |
| Vesper | **The hawk** | The bow is drawn with the back: side on, the elbow leading round behind her, the chest opening between her hands |
| Quill | **The gunner** | The staff is a field piece and she's its crew: lay it, dig in, fire, be shoved back, look where it fell |
| Lumen | **The tide** | Nothing starts or stops: the lantern makes one long circle and the light is let go where it points |
| Cairn | **The mountain** | The foot comes down, the hips settle, and only then the staff arrives, with the ground behind it. Long stillness after |
| Kedge (new, not one of the ten yet) | **The docker** | Every movement is a lift: feet wide, hips under the load, the anchor across her shoulders and she turning under it, its ends last. Without it, up on her toes with short forearms. Four blows each |
| Marrow | **The puppeteer** | Folded and still, then a string is pulled and one part of her is elsewhere. The free hand does the work |
| Troth | **The maypole** | The distaff stands and she turns about it. Her feet hardly move; the spindle never stops, is thrown like a rope dart, and every blow ends with the cord drawn tight across her |

A creator champion gets a style with its attack: the stance's idles, runs and whole attack chain
come from the pack its attack is taken from ([20 §8](20-champion-creator.md)).

### 3.1 Attack chains

A pack with both `attack_3` and `attack_4` plays a chain of four; with only `attack_1` and
`attack_2` it alternates. Each clip should start near where the one before it ends. The sim's
attack counter picks the clip, and its two bits on the wire already allow four, so nothing
changed there. All of them fire on the sim's frame (the validator checks).

## 4. In the game (`mftr_pack::animator`)

- **Nothing pops.** When a new clip takes over, the difference between the pose last shown and
  the new one is kept as an offset that dies away in 120 ms, or in the first 60 % of the windup
  if that's sooner. A blow always lands in its own pose, at any attack speed. No second clip is
  sampled for it.
- **Blows end.** Once a basic attack has landed, its follow-through plays while the champion stands there (it was cut at
  the hit, for everybody). Walking, a cast, a stun or the next blow cut it. That it landed is known, not guessed from how
  far the clip got: one's own by the prediction (the windup ran out, no order reset the attack timer, no stun, the target
  still there), anybody else's by the damage or the shot the server tells of. A swing stopped a frame before the blow
  shows, sounds and flashes nothing. (An order that reaches the server too late stops the picture but not the blow.)
  Quick attacks: the animator sees from a unit's last swings how long they take and how far apart they are, and hurries
  the wind-up and the way back (up to four times) so that each is over when the next begins. Others' swings wait just
  short of the blow until it's told.
- **Empty hands.** What a stance carries can be out of its hands (`Drive::bare`): clips named `<clip>_bare` play then.
  A blow under way ends with the set it began with; its effects and sounds are `attack4.*`, or `attack.*` without them.
- **Cancelled follow-throughs.** The legs are free after 50 ms, as before; the upper body
  settles over 160 ms. Walking out of a swing is just as responsive, and looks like a person
  doing it.
- **Leaning.** Turning, setting off and stopping bank the whole body about its feet, up to 8°.
  Display only: positions, facing and hitboxes don't change.

### 4.1 Cost

`cargo run --release -p mftr-pack --example animator_cost` measures one unit's update. On the
development machine, the same pack (Rook, 34 bones):

| | Before | After |
|---|---|---|
| Running | 0.76 µs | 0.36 µs |
| A fight (runs, attacks, a cancel, a stun) | 0.97 µs | 0.52 µs |

Layers hidden under an opaque one aren't sampled, the pose buffers are kept from frame to frame,
and only bones that moved or scaled have their position and scale written to the skeleton.

In the client, watching the same bot match from the same second (ten champions running out, Low,
1080p, two 10 s runs each, development builds of the extension): 261 fps before, 305 after. A
release build spends less on the extension to begin with, so expect a smaller gain there.

## 5. Reviewing

```
godot --fixed-fps 60 --path client --resolution 1200x520 -- --clip-review "rook:attack_1,rook:q" --shot OUT_DIR
```

draws contact sheets of the **forged** champion, with their clothes and weapon, from three sides,
frame by frame (`--clip-review-step N` for every Nth, `--clip-review-game` for the gameplay
camera). `--fixed-fps 60` makes hair and cloth swing at their true speed. Look for: the hips
moving before the hands, a bent elbow until late, the back foot's heel, the weapon's path on the
frames either side of `fire`, and whether you could name the champion from the silhouette.
