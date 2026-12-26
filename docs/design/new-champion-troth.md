# New Champion: Troth, the Handfaster

*Built on `claude/new-champion-2`, as the eleventh official champion: `crates/mftr-sim/champions/troth.ron` (her
kit), `art/champions/troth/troth.champion.ron` (her looks), `art/champions/old/troth` (clips, effects, sounds).
Numbers below are at rank 1. [What changed on the way](#what-changed-while-building) is at the end.*

**The hook: she ties two together, and what happens to one happens to the other.**

**Role.** Enchanter who catches: a support with range who decides *who is near whom*. The ten have
nobody who works with the space between two people, and no support who starts a fight. Strong in
crowds and beside one brave friend; weak alone, and against a team that spreads out. Difficulty 3.

**Who she is.** For forty years she tied the cord round the hands of brides, of kings making peace,
of thieves swearing to share. A knot of hers holds until it's cut, and lately people have been cutting them.
She is about sixty, dry, unhurried, and has never raised her voice at a wedding or a war.

## The kit

One rule for every thread: it runs between two ends, everyone sees it, it lasts 4 s, and it
**snaps** when the ends are more than 900 u apart or either end dashes, blinks or is thrown. She has
at most one of each ability at once. What passes along a thread doesn't pass on again and never sets off on-hit effects.

| | What it does | Numbers |
|---|---|---|
| **Passive: One Flesh** | Two enemies tied to each other share pain: a part of the damage either takes from champions reaches the other. Any champion of hers who strikes somebody on a thread, one end or two, is healed by a part of the blow | 25% shared, as magic damage; 25% healed |
| **Q Spindle** | Throws her spindle past everyone but champions; the first one hit has the **loose end** in them. Again, thrown from her: the next one hit is **tied** to them. If it hits a wall instead, they're **nailed**: they can come nearer to the nail or go round it, but not get farther off than they were. **A first throw that hits nobody stands in the ground where it ended**: throw again to nail somebody to it, or haul it back | 1,000 u, 80 wide, 40 (+30% AP), slow 25% for 1 s; again within 4 s, the same; nailed 2 s; cooldown 12 s |
| **W Handfast** | Ties a friend to her, or (again) to another friend. A shield on both, and 30% of the damage one takes is kept off; half of that reaches the other, never the last of their health | range 800, holds to 1,000 u, shield 110 (+50% AP) for 3 s, again 65 (+30% AP), cooldown 14 s |
| **E Haul** | Pulls every thread she has tight. Two enemies are dragged toward each other and stunned if they meet; a nailed one is dragged to the nail; a friend is drawn to the other end; she stands her ground. A spindle nobody hangs on flies back to her and strikes everyone on its way. Whatever a pulled thread lies across is hurt too. With no thread, it can't be cast | 0.5 s of warning, 250 u each, a friend 400 u, 50 (+35% AP), stun 0.75 s on meeting; cooldown 13.5 s |
| **R The Banns** | A slow, heavy spindle. Where it strikes its first champion the knot drops **to the ground**, and threads run out from it to every enemy champion within 500 u. For 4 s they all share pain (15%, and 15% healed) and none can walk farther than 500 u from the knot | 1,000 u, 100 wide, speed 1,300, 150 (+50% AP); threads arrive after 0.5 s; cooldown 110 s |

**The decision.** Haul spends the threads: pull now, or leave them on and let the damage run along?
**The skill test.** The second throw: a man nailed to the right wall, or tied to the friend he's hiding
behind. **Rule by rule** ([25 §1](25-champion-kits.md#1-the-rules)): Q is worth something else at a wall,
in a crowd and in the open; the ultimate changes what standing together costs.

**Inside the limits.** By hand against `limits.rs`: Q reaches a centered target at full range after 0.94 s, R
after 1.07 s (at the 90% the rule checks, 0.87 and 0.99 s; needed 0.79 and 0.91 s). Haul's stun is hard crowd
control that can't be dodged at that moment, so it only works on people two dodgeable throws have tied, and any
dash in its half second snaps the thread. A **stand-in** made of today's parts (lines, a shield, a pull)
priced at 91 points of 100. For what the real kit costs, see [balance](#balance).

## Counterplay

Spread out: a thread needs two. Keep your dash for the thread, not for the spindle. The loose
end is a warning of up to 4 s: walk away from your friends *and* from walls. When a thread turns white, Haul is
coming. Hurt the friend she's tied to and she's hurt too. Stand clear of the line between her and a planted spindle.

## How a bot plays her

Q at whoever has a friend or a wall within reach behind them; second throw at once, at
whoever near the first it's surest to find (held, busy with a swing or cast, close by), else at a wall behind
the first; from a planted spindle, at the weakest by that chance. Haul when the two would meet, a nailed one would reach the wall, or a
tied friend is in trouble; else let the thread run while her team hits either end. Handfast on
whoever is about to be hit, never when she's below 35% health. The Banns at two or more within 500 u.
**Against her**, bots need one new habit: a tied one steps away from the other end, and dashes when
the thread goes white. All of it from the parts, not her name, as `hooks.rs` does.

## Look

**Silhouette.** Slim build, tall and upright. A forked distaff a head taller than she is, with a fat bundle
of thread between its tines; coils of cord over one shoulder only; a long pleated apron, narrow at the
hip and wide at the hem. Grey hair in one braid pinned up like a crown. From above: a fork, a ring, a fan.
**Colors.** Every hue near red and bone is taken (Rook, Marrow), so her signature is none at all: **jet
black thread with a chalk-white edge**, on undyed linen, dark walnut and warm brown skin. A slack thread is black; the
tighter it's pulled the whiter it burns. The white edge must read on dark stone and the black on snow;
that is the first thing to test, before any model. Team colors stay on edges and rings as for everyone.
**Fighting style ([24](24-combat-styles-and-body-mechanics.md)): the maypole.** The distaff stands where she sets it and she turns about
it; all her speed is in the spindle, thrown like a rope dart and drawn tight across her body afterwards. Two
attacks: a whirl underhand, and round the neck off the elbow. Haul is her one ugly movement: the heel dug in,
all her weight behind it. When she dies the distaff is left standing.

## Sound

Synthesized: a gut string (`pluck`) and cord creaking (`scrape`). Each end that's tied plays the same
note, so a pair is heard as a pair. The creak comes in two steps, at 60% and 85% of a thread's length; a snap is dry, with nothing
after it. Haul is the string drawn up to its limit, then the thud of two people. The Banns is one
sound for the knot, then a pluck for each person it ties. Her voice is only breath: she isn't one to shout.
Built: `art/champions/old/troth/sounds.ron` (47 sounds, 0.36 MB, 0.19 shipped); the threads' are played by
`client/scripts/tie_sounds.gd` ([26 §5–6](26-audio.md#5-identities)).

## What it took

- **A new engine part, the thread:** two ends (units or a point), a time, what passes along it, when it snaps.
  Sharing goes in where damage is dealt; "no farther than" is a circle round a fixed point, which the
  nailed player's own client can predict exactly. That's why the ultimate's knot lies on the ground and isn't tied
  to a moving person. Hauls of enemies arrive as today's pulls do.
- The thread's drawing (a rope that sags and tightens), limits and prices for all of it, bots, tooltips,
  tests; a new wire version. A champion pack: model, distaff, about 20 clips, effects, sounds, icons, a
  demonstration script.
- A plain "tie two enemies" move for the creator's library comes nearly free, and would fit `claude/triple-a`
  even if Troth is dropped.

**Risks.** Threads in a ten-player fight may be hard to read: two at most, and the slack ones thin. Shared
damage may be too good with area damage (it doesn't pass on, and I'd lower 25% first). Playing alone against
bots she is dull, like every support. **Names:** "Troth" is an old word for a pledge and "the banns" the
announcement of a wedding; I know of no MOBA champion called Troth, but haven't searched.

## What changed while building

**Readability** (threads drawn over real ten-bot fights before anything else, snow and summer, High and Low):
- **The Banns was drawn wrong, and is now another picture.** Five threads from a point at waist height couldn't be
  followed in a crowd. Now a knot and a ring lie on the ground, and whoever is in it has a white loop at their
  feet. There's no pair to find: whoever stands in white is in it.
- A friend's thread is a braid of two strands, an enemy's a single cord. The nail is her spindle, standing.
- The one about to haul is thick, white and straight, with beads running inward. It shows on the thread, so a
  victim sees it even when she's out of sight.
- A snap whips both halves back and bursts the loops at both ends: that's the picture for both sides. The
  client tells the sounds of it once, and whether our own champion was on it (`tie_fx.gd`, `moment`).

**Something to do alone:** the planted spindle, a nail or a strike on the way back.

**In a melee** the question is who hangs on whom. The two loops of one thread beat together, in their side's
color even while they burn; the thread is drawn faintly over bodies that hide it; whoever is on several has one
loop, not several; and a friend's braid beside an enemy's thread keeps its distance from it.

**Dropped or changed:** heals and shields don't pass on (nobody could see why they were healed). She isn't
moved by Haul herself. A friend's thread breaks only by distance, so a diver can carry it in.

**Rules of the engine part** (`crates/mftr-sim/src/world/tie.rs`): what passes along a thread has its own
origin, `DamageOrigin::Tie`. It runs after everything that answers to a tick's blows, so it sets off no
item, passive or turret, and no other thread. The blow stays its striker's, and so does a kill by it; whoever tied
them, and the striker, get the assist. A thread on a double stays on the double. A thread told to a client
never says where an unseen end is, but a team does learn that its own thread is in somebody it can't see.

## Balance

Bot matches in the enchanter's seat: 120 to 240 shuffled line-ups each, every other champion the same, one standard
error in brackets. Lumen in that seat wins 46–48% (4.6).

| Troth | Wins |
|---|---|
| as first built | 21–25% (4) |
| threads that cut, a shared burden halved | 28.4% (4.2) |
| whoever strikes the tied is healed, a wider spindle | 35.9% (3.1) |
| stronger shields, a weaker throw | 37.4% (3.2) |
| the same, and the spindle flies past minions | 41.8% (3.2) |
| as she is: the pull every 13.5 s, on the bots and champions of December 25 | 46.1% (3.3), Lumen 48.7% (3.2) |

- **Her spindle was the weak button.** With Lumen's Q in its place she won 52%; with Lumen's W in place of
  Handfast, 16%. Minions ate the throws, and a tied enemy gave her side nothing at once.
- More health, more damage, longer sharing, a stronger heal or a shorter cooldown moved nothing measurable. Telling
  bots to strike whoever is tied didn't either (32.0%), so they don't.
- **The second throw, counted** (240 matches of Veterans; `second_throws` in `mftr-bots/tests/threads.rs`). Of the
  first throws that catch somebody, 73% are followed by a second, 19% have nobody near enough to tie, and 46% end
  in a tie, to a person or a wall. (An older note here said four in ten were followed; that was before the last
  two changes.) A second throw at a person finds one 59% of the time.
- **Waiting for a better moment loses.** Bots that held the second throw until the target was rooted by a swing
  or a cast hit more (67–71%) and tied a quarter to a third fewer people, 13–15 pairs a match for 20: they walk out of reach first.
  Preferring a wall to a poor chance only swaps pairs for nails.
- **Choosing the surest target**, not the nearest to the first, is what Nightmares gain by: 51% to 55% of throws at a
  person hit, 14.8 to 17.1 pairs a match (40 matches). It changes nothing for Veterans, who aim too loosely for it to
  matter, and no win rate. A person who does better will win more than bots do.
- **The price** is 99.9, but not only by trimming: a second throw and the giving away of her own end
  used to be priced as if they always came off, and are now priced as often as bots manage them.

## Her model's weight

The forged Troth is **13,864 triangles**: the heaviest of the eleven (Lumen 13,445, Rook 13,257), under the
forge's cap of 14,000 and over the 10,000 a champion should aim for. Her nine parts are 10,279 of them:
apron 2,352, braided crown 1,452, cord coil 1,296, robe 1,254, leggings 1,144, distaff 888, boots 836,
spindle 652, hair 405. The rest is her body. To get under 10,000, about 3,900 have to go. An estimate, not built:

- a simpler apron, fewer pleats: 1,250
- crown and coil as smooth ropes with the braid painted on: 1,450
- no leggings under the apron, only the shins that show: 800
- a coarser distaff: 400

She keeps her outline, but the braids would be flat up close. Every humanoid champion is over 10,000, so it's
a pass over the whole cast's bodies and wardrobe rather than over her alone.
