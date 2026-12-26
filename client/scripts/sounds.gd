## What is heard, and when (26 §6): turns what the client knows (units, hits, notices, purchases)
## into sounds for `sfx.gd` to play. It only looks: it reads the same per-frame facts the picture
## is drawn from, so it can't tell a player anything the picture doesn't.
extends Node

const Sfx := preload("res://scripts/sfx.gd")

## What each official champion is made of, for the sound of being hit; anyone else is in cloth.
const MADE_OF := {"Bastion": "stone", "Cairn": "stone", "Rook": "plate", "Marrow": "bone"}
## Long sounds of things that can end early, and the event that ends them: a boulder's roll stops
## when it bursts. `<champion>/<event>` -> the event it breaks off.
const ENDS := {"Cairn/q.detonate": "Cairn/q.release", "Rook/w.detonate": "Rook/w.fire",
		"Lumen/r2.detonate": "Lumen/r2.start",
		"Kedge/w.expire": "Kedge/w4.start", "Kedge/r.slack": "Kedge/r.rise"}
## Where these stand matters even off screen: an anchor that has landed.
const CARRIES := {"Kedge/w.rise": 1.35}
const BEAM_ECHO := 0.8             # seconds of a beam's sound that may outlast it
const U := 0.01                   # metres a unit
const SPARE := 90.0               # units past an ability's edge that still count as aimed at us
const SHOT_REACH := 1500.0        # how far ahead a missile is ours to worry about
const AT_THEM := 200.0             # units from a caster within which a sound is theirs
const HIT_US := 1.3               # metres from us that a hit is on us
const OUT_OF_US := 3.2            # and that who was inside us steps out to
const BIG_GOLD := 150.0
const ON_US := 1.6                # metres from us within which a stun is ours
const COMING := ["cast", "start", "fire", "release"]   # an ultimate's phases with time left to move
const STRIKING := ["area", "nova", "line", "beam", "strike", "wall"]   # shapes that can land on someone
const LOW := 0.3                  # health under which we are told so, once
const LOW_AGAIN := 0.45           # and how much we need back before we are told again
const MULTI_WINDOW := 10.0        # seconds between kills that count together

var sfx                           # scripts/sfx.gd
var client
var settings
var ambience                      # scripts/ambience.gd
var always := ""                  # the weather heard whatever the settings say (a demonstration's)
var _own_at := Vector3.INF        # where we stand, while we do
var _remotes := {}
var unit_pos: Callable            # id -> world position or null
var ties                          # scripts/tie_sounds.gd, in a match

var _t := 0.0
var _phase := ""
var _units := {}                  # id -> what we last knew of it
var _own := {}                    # own_status, last frame
var _own_pos := Vector3.ZERO
var _recalls := {}                # id (-1 us) -> [voice, key]
var _hits := {}                   # source and target -> when
var _warned := {}                 # turret -> when it last shot at us
var _last_kill := -100.0
var _low := false
var _coming := []                 # enemies' ultimates sounding that aren't for us so far: [voice, its key, champion, key, place]
var _fire := 0.0                  # how much we have been hit lately, in hits
var _hurt := -10.0                # when we last heard one
var _held := INF                  # when something took hold of us that hasn't been heard yet
var _begun := false
var _lobby_t := 0.0
var _count := -1
var _was_ready := false
var _shop := false


func setup(sfx_, client_, settings_, unit_pos_: Callable) -> void:
	sfx = sfx_
	client = client_
	settings = settings_
	unit_pos = unit_pos_
	get_tree().node_added.connect(_on_node)
	ambience = preload("res://scripts/ambience.gd").new()
	add_child(ambience)
	ambience.setup(sfx)


## One of the game's own sounds in the world.
func _at(event: String, pos: Vector3, bus: String, rank: int, gain := 0.0, reach := 1.0) -> AudioStreamPlayer3D:
	return sfx.play(event, sfx.bank(event), pos, {"bus": bus, "rank": rank, "gain": gain, "reach": reach})


## A champion's event is about to sound: what it brings to an end is broken off.
func ending(champion: String, keys: Array, pos: Vector3) -> void:
	for key in keys:
		var ended: String = ENDS.get(champion + "/" + key, "")
		if ended != "":
			sfx.hush_near(ended, pos)


## A beam is gone. If it was cut short its roar stops with it; one that ran its time is already in
## its last echo, which stays.
func beam_over(champion: String, action: String, pos: Vector3) -> void:
	sfx.hush_near("%s/%s.release" % [champion, action], pos, BEAM_ECHO)


## How a champion's `<action>.<phase>` or `unit.<what>` sits in the mix.
func place(key: String, ours: bool, champion := "", pos := Vector3.INF) -> Dictionary:
	ours = ours and _nearer_us(champion, pos)
	var act := key.get_slice(".", 0)
	var ult: bool = act == "r" or (act.length() == 2 and act[0] == "r" and act[1].is_valid_int())
	var coming: bool = ult and key.get_slice(".", 1) in COMING
	if coming and _own_at != Vector3.INF:
		# A stolen ultimate sounds like whoever it was stolen from, and belongs to the thief.
		var thief := _thief(pos)
		ours = thief == 1 or (ours and thief == 0)
	var how := {"bus": "Own" if ours else "Abilities", "rank": Sfx.ABILITY}
	if key.begins_with("unit.foot"):
		how = {"bus": "World", "rank": Sfx.STEP, "gain": 0.0 if ours else -3.0}
	elif key.begins_with("attack."):
		how = {"bus": "Own" if ours else "Attacks", "rank": Sfx.ATTACK, "gain": 0.0 if ours else -2.0}
	elif ult:
		# Ultimates carry: hearing one start off screen is part of the game, as seeing it is.
		how.rank = Sfx.ULTIMATE
		how.reach = 1.35
		how.gain = 0.0 if ours else 1.5
	elif key == "cc.hard" or key.ends_with(".held"):
		# On us it's a warning; one that lands elsewhere is news. (Held: a dash or a push that held
		# ground refused, which must never feel like a button that didn't work.)
		var on_us := _own_at != Vector3.INF and Vector2(pos.x - _own_at.x, pos.z - _own_at.z).length() < ON_US
		how = {"bus": "Warning" if on_us else "Own", "rank": Sfx.VITAL}
	how.merge({"reach": CARRIES[champion + "/" + key]} if CARRIES.has(champion + "/" + key) else {}, true)
	if ours:
		how.rank += 1
	elif how.bus == "Abilities" and client != null and _own_at != Vector3.INF and _at_us(champion, key, pos, coming):
		# What's coming at us is ours to hear: over the others' fights, and never without a voice.
		# An ultimate on its way is a warning, while there's still time to move.
		how.bus = "Warning" if coming else "Own"
		how.rank = Sfx.VITAL
	elif how.bus == "Abilities" and client != null and _own_at != Vector3.INF and _carries_us(champion, key, pos):
		how.bus = "Own"
		how.rank = Sfx.VITAL
	elif how.bus == "Abilities" and client != null and coming and _is_enemy(champion, true):
		how.coming = true
	return how


## Whether a friend's ability has hold of us: somebody goes inside us or comes out, or we are
## called and thrown. It happens to us, so it is ours to hear.
func _carries_us(champion: String, key: String, pos: Vector3) -> bool:
	var near := OUT_OF_US if key.get_extension() == "land" else HIT_US
	if not key.left(1) in ["q", "w", "e", "r"] or Vector2(pos.x - _own_at.x, pos.z - _own_at.z).length() > near:
		return false
	return client.action_info(champion, key.left(1)).get("shape", "") in ["ride", "call"]


## Whether an enemy's ability sound is about us: it landed on us, or what it belongs to is drawn
## on its way over us (26 §7). Only what's on the screen counts, so it gives nothing away.
func aimed(champion: String, key: String, pos: Vector3, missiles: Array, areas: Array, strikes: Array, beams: Array) -> bool:
	var slot := key.left(1)
	if not slot in ["q", "w", "e", "r"]:
		return false
	if key.get_extension() == "impact":
		return Vector2(pos.x - _own_at.x, pos.z - _own_at.z).length() < HIT_US
	var p := Vector2(_own_at.x, _own_at.z) / U
	for list in [missiles, areas, strikes, beams]:
		for d: Dictionary in list:
			if d.side == "enemy" and d.champion == champion and String(d.action).left(1) == slot and _covers(d, p):
				return true
	return false


## Whether the shape an ability is drawn as (units) reaches `p`, with a step to spare.
static func _covers(d: Dictionary, p: Vector2) -> bool:
	if d.has("center"):
		return p.distance_to(d.center) < d.radius + SPARE
	var from: Vector2 = d.at if d.has("at") else (d.origin if d.has("origin") else d.pos)
	var v := p - from
	var on := v.dot(d.dir)
	var off := absf(v.cross(d.dir))
	match d.get("shape", ""):
		"rect":
			return on > d.from - SPARE and on < d.to + SPARE and off < d.half_width + SPARE
		"cone":
			return v.length() < d.radius + SPARE and (v.length() < SPARE or absf(v.angle_to(d.dir)) < d.angle * 0.5 + 0.2)
		"circle":
			return (v - d.dir * d.get("ahead", 0.0)).length() < d.radius + SPARE
	return on > -SPARE and on < d.get("length", SHOT_REACH) and off < d.radius + SPARE


## With someone else playing our champion, a sound is ours if we're nearer to it than they are.
func _nearer_us(champion: String, pos: Vector3) -> bool:
	if pos == Vector3.INF:
		return true
	var p := Vector2(pos.x, pos.z) / U
	var us := p.distance_to(Vector2(_own_at.x, _own_at.z) / U) if _own_at != Vector3.INF else INF
	for id in _remotes:
		var u: Dictionary = _remotes[id]
		if u.get("champion", "") == champion and u.has("pos") and p.distance_to(u.pos) < us:
			return false
	return true


## An enemy's ultimate that isn't for us as it starts may be yet: we walk into its circle, or are
## thrown there. Its sound goes on as a warning from then (`_frame_coming`).
func follow(voice: AudioStreamPlayer3D, champion: String, key: String, pos: Vector3, how: Dictionary) -> void:
	if voice != null and how.get("coming", false) and _coming.size() < 8 \
			and client.action_info(champion, key.get_slice(".", 0)).get("shape", "") in STRIKING:
		_coming.append([voice, voice.get_meta("key", ""), champion, key, pos])


func _frame_coming() -> void:
	for c in _coming.duplicate():
		if not sfx.still(c[0], c[1]):
			_coming.erase(c)
		elif _own_at != Vector3.INF and _at_us(c[2], c[3], c[4], true):
			sfx.move(c[0], c[1], "Warning", Sfx.VITAL)
			_coming.erase(c)


## Whether an enemy's `key`, sounding at `pos`, is meant for us.
func _at_us(champion: String, key: String, pos: Vector3, coming: bool) -> bool:
	if not _is_enemy(champion, coming):
		return false
	return aimed(champion, key, pos, client.missiles(), client.areas(), client.strikes(), client.beams()) \
			or (coming and (_wound_at_us(champion, key.get_slice(".", 0), pos) or _wall_at_us(champion)))


func _is_enemy(champion: String, or_thief := false) -> bool:
	for id in _remotes:
		var u: Dictionary = _remotes[id]
		if not u.ally and (u.get("champion", "") == champion or (or_thief and u.get("lent", false))):
			return true
	return false


## Who casts a stolen ultimate at `pos`: 1 us, -1 someone else, 0 nobody.
func _thief(pos: Vector3) -> int:
	var p := Vector2(pos.x, pos.z) / U
	for id in _remotes:
		var u: Dictionary = _remotes[id]
		if u.get("lent", false) and u.has("pos") and p.distance_to(u.pos) < AT_THEM:
			return -1
	return 1 if _own.get("lent", false) and p.distance_to(Vector2(_own_at.x, _own_at.z) / U) < AT_THEM else 0


## Whether whoever winds up `champion`'s ultimate at `pos` has turned to us with it, near enough to
## reach. (There is nothing in the air yet: it's read from how they stand, as on the screen.)
func _wound_at_us(champion: String, act: String, pos: Vector3) -> bool:
	for id in _remotes:
		var u: Dictionary = _remotes[id]
		if u.ally or not u.has("windup_dir") or int(u.get("windup_slot", -1)) != 3 or not u.has("pos"):
			continue
		if Vector2(pos.x, pos.z).distance_to(u.pos * U) > AT_THEM * U:
			continue
		var what: Dictionary = client.action_info(champion, act)
		var wide: float = float(what.get("radius", 0.0)) / U
		var far: float = float(what.get("reach", 0.0)) / U
		match what.get("shape", ""):
			"area":
				far += wide   # where on its way it'll come down isn't told
			"line", "beam", "strike", "wall":
				pass
			_:
				continue
		var v: Vector2 = Vector2(_own_at.x, _own_at.z) / U - u.pos
		var on: float = v.dot(u.windup_dir)
		if on > -SPARE and on < far + SPARE and absf(v.cross(u.windup_dir)) < wide + SPARE:
			return true
	return false


## Whether an enemy's wall is about to come up under us.
func _wall_at_us(champion: String) -> bool:
	var p := Vector2(_own_at.x, _own_at.z) / U
	for w: Dictionary in client.fixtures():
		if not w.ours and w.kind == "wall" and w.champion == champion and String(w.action).left(1) == "r" and float(w.until_up) > 0.0:
			if p.distance_to(Geometry2D.get_closest_point_to_segment(p, w.a, w.b)) < float(w.radius) + SPARE:
				return true
	return false


# ---- Every frame ---------------------------------------------------------------------------------

func frame(delta: float, phase: String, own: Dictionary, own_pos, remotes: Dictionary, shop_open: bool) -> void:
	_t += delta
	if phase != _phase:
		if phase == "lobby" and _phase != "":
			sfx.play_flat("ui.match")
		if phase != "playing":
			_units.clear()
			_own = {}
			_begun = false
		_phase = phase
	var playing := phase == "playing"
	ambience.update(delta, playing, always if always != "" else settings.weather, sfx.look())
	_own_at = own_pos if playing and own_pos != null and not own.get("dead", false) else Vector3.INF
	_remotes = remotes
	if phase == "lobby":
		_lobby(delta)
	if not playing:
		return
	if shop_open != _shop:
		_shop = shop_open
		sfx.play_flat("shop.open" if _shop else "shop.close")
	if own_pos != null and not own.is_empty():
		_us(own, own_pos)
	_others(remotes)
	if not _coming.is_empty():
		_frame_coming()


func _us(own: Dictionary, pos: Vector3) -> void:
	var was := _own
	_own = own
	var moved := _own_pos.distance_to(pos)
	_own_pos = pos
	if was.is_empty():
		if not _begun and int(own.get("level", 1)) <= 3:
			sfx.play_flat("match.begin")
		_begun = true
		return
	if int(own.level) > int(was.level):
		sfx.play_flat("level.up", "Own")
	if _sum(own.get("ranks", [])) > _sum(was.get("ranks", [])):
		sfx.play_flat("ability.rank")
	var now_cd: Array = own.get("cooldowns", [])
	var was_cd: Array = was.get("cooldowns", [])
	if now_cd.size() > 3 and was_cd.size() > 3 and float(was_cd[3]) > 0.0 and float(now_cd[3]) <= 0.0 and not own.get("dead", false):
		sfx.play_flat("ability.ult")
	_shield(was, own, pos, true)
	var held: bool = own.get("stunned", false) or own.get("rooted", false)
	if held and not (was.get("stunned", false) or was.get("rooted", false)) and not own.get("encased", false):
		_held = _t
	if _t - _held > 0.1:
		# Whatever holds us says so, not only what is drawn as a shot or an area (05 §7). Those have
		# said it themselves, at the hit: up to a round trip before the server told us we're held.
		_held = INF
		if not sfx.lately("cc.hard", 0.7, pos, 2.5):
			_at("cc.hard", pos, "Warning", Sfx.VITAL)
	var share := float(own.get("health", 1.0)) / maxf(1.0, float(own.get("max_health", 1.0)))
	if own.get("dead", false) or share > LOW_AGAIN:
		_low = false
	elif share < LOW and not _low:
		_low = true
		sfx.play_flat("unit.low", "Warning")
	_recall(-1, float(was.get("recall", 0.0)) > 0.0, float(own.get("recall", 0.0)) > 0.0, pos, true, moved > 12.0)
	# Trades show as gold and items changing together (a coin or two is only income).
	if own.get("items", []) != was.get("items", []):
		var spent: float = float(was.gold) - float(own.gold)
		if spent >= 10.0:
			sfx.play_flat("shop.buy")
		elif spent <= -10.0:
			sfx.play_flat("shop.sell")


func _others(remotes: Dictionary) -> void:
	var fresh := _units.is_empty()
	for id in remotes:
		var u: Dictionary = remotes[id]
		var was = _units.get(id)
		var pos = unit_pos.call(id)
		if was == null:
			if u.kind == "ward" and u.ally and not fresh and pos != null:
				_at("ward.place", pos, "World", Sfx.WORLD)
		elif pos != null:
			if u.kind == "champion":
				_shield(was, u, pos, false)
				_recall(id, was.recalling, u.recalling, pos, false, false)
			elif int(u.plates) < int(was.plates):
				_at("structure.plate", pos, "World", Sfx.ULTIMATE, 0.0, 1.5)
		# Each frame's facts are a new dictionary: the last one is kept as it is.
		u["at"] = pos if pos != null else (was.at if was != null else Vector3.INF)
		_units[id] = u
	if _units.size() == remotes.size():
		return
	var gone := _units.keys().filter(func(id): return not remotes.has(id))
	# Structures fall one at a time: when several go at once the match was reset.
	var reset: bool = gone.filter(func(id): return _units[id].kind in ["turret", "gatehouse", "base"]).size() > 2
	for id in gone:
		if not reset:
			_gone(_units[id])
		_units.erase(id)


## Structures are always seen, so one we no longer see fell. (Whatever else dies is told, `notice`.)
func _gone(u: Dictionary) -> void:
	if u.at == Vector3.INF:
		return
	match u.kind:
		"turret", "gatehouse":
			_at("structure.fall", u.at, "Own", Sfx.VITAL, 0.0, 4.0)
		"base":
			_at("base.fall", u.at, "Own", Sfx.VITAL, 0.0, 9.0)


func _shield(was: Dictionary, now: Dictionary, pos: Vector3, ours: bool) -> void:
	var bus := "Own" if ours else "World"
	var big: float = maxf(30.0, float(now.get("max_health", 0.0)) * 0.04)
	if float(now.get("shield", 0.0)) > float(was.get("shield", 0.0)) + big:
		_at("unit.shield", pos, bus, Sfx.WORLD)
	elif float(was.get("shield", 0.0)) > 1.0 and float(now.get("shield", 0.0)) <= 0.0 and float(now.health) < float(was.health):
		_at("unit.shield_break", pos, bus, Sfx.ATTACK)


## The channel starts, is broken off, or takes them home.
func _recall(id: int, was: bool, now: bool, pos: Vector3, ours: bool, home: bool) -> void:
	if now and not was:
		var voice := _at("unit.recall", pos + Vector3(0, 0.6, 0), "Own" if ours else "World", Sfx.WORLD)
		_recalls[id] = voice
	elif was and not now:
		sfx.hush(_recalls.get(id), "unit.recall")
		_recalls.erase(id)
		if home:
			sfx.play_flat("unit.recalled", "Own")


func _lobby(delta: float) -> void:
	_lobby_t -= delta
	if _lobby_t > 0.0:
		return
	_lobby_t = 0.1
	var l: Dictionary = client.lobby_state()
	if l.is_empty():
		return
	var left := ceili(float(l.starts_in))
	if left != _count and left <= 5 and left > 0:
		sfx.play_flat("ui.tick")
	_count = left
	for s in l.slots:
		if s.you:
			if s.ready and not _was_ready:
				sfx.play_flat("ui.confirm")
			_was_ready = s.ready


static func _sum(a) -> int:
	var n := 0
	for v in a:
		n += int(v)
	return n


# ---- Events --------------------------------------------------------------------------------------

## A hit or a heal the server confirmed (`take_combat_text`): what struck, on what it struck. The
## champion's own weapon already sounded; this is the target's side of it.
func combat(c: Dictionary, me: int) -> void:
	var pos = unit_pos.call(int(c.target))
	if pos == null:
		return
	pos += Vector3(0, 0.8, 0)
	var total: float = c.amount + c.absorbed
	var ours: bool = c.source == me or c.target == me
	var target: Dictionary = _own if c.target == me else _units.get(int(c.target), {})
	var most: float = maxf(1.0, float(target.get("max_health", 1000.0)))
	var tag := Vector2i(int(c.source), int(c.target))
	if c.heal:
		# Real heals, not regeneration.
		if total >= maxf(30.0, most * 0.03) and _t - float(_hits.get(tag, -10.0)) > 1.2:
			_hits[tag] = _t
			_at("unit.heal", pos, "Own" if ours else "World", Sfx.WORLD)
		return
	if _t - float(_hits.get(tag, -10.0)) < 0.12:
		return
	if _hits.size() > 400:
		_hits.clear()
	_hits[tag] = _t
	if c.get("tied", false):
		# It came along a thread: nothing struck here, but both ends sound of it.
		if ties != null:
			ties.passed(c, unit_pos)
		if c.target == me:
			_hurts(total / most, pos)
		return
	var from: Dictionary = {"kind": "champion"} if c.source == me else _units.get(int(c.source), {})
	match from.get("kind", ""):
		"minion":
			_at("minion.%s.hit" % from.minion_kind, pos, "World", Sfx.MINION, 2.0 if c.target == me else 0.0)
			return
		"turret", "gatehouse", "base":
			_at("turret.hit", pos, "Own" if c.target == me else "World", Sfx.ABILITY if c.target == me else Sfx.WORLD)
		"monster":
			_at("monster.hit", pos, "World", Sfx.WORLD)
		_:
			# Burns and other small ticks don't knock.
			if total < maxf(8.0, most * 0.012):
				return
			_at("hit." + _made_of(target), pos, "Own" if ours else "Attacks", Sfx.ATTACK, clampf(total / most * 14.0, 0.0, 6.0) - 3.0)
			if c.get("crit", false):
				_at("hit.crit", pos, "Own" if ours else "Attacks", Sfx.ABILITY)
	if c.target == me:
		_hurts(total / most, pos)


## What hits us is felt at once; under steady fire it thins out and steps back, so it tells of the
## first blow and the big ones and doesn't drum along with every shot.
func _hurts(share: float, pos: Vector3) -> void:
	var gap := _t - _hurt
	var fire := _fire * exp(-gap / 1.6)
	var big := share >= 0.1
	if gap < (0.15 if big else minf(0.15 + 0.25 * fire, 1.1)):
		return
	_at("hit.own", pos, "Own", Sfx.ABILITY, clampf(share * 30.0, 0.0, 5.0) - 2.0 - minf(fire * (1.0 if big else 2.5), 7.0))
	_fire = fire + 1.0
	_hurt = _t


func _made_of(u: Dictionary) -> String:
	match u.get("kind", "champion"):
		"turret", "gatehouse", "base":
			return "stone"
		"minion":
			return "plate" if u.minion_kind == "super" else "wood"
		"ward":
			return "wood"
	return MADE_OF.get(u.get("champion", ""), "cloth")


## A bolt no champion shot (minions', turrets'), as it appears.
func bolt(b: Dictionary, pos: Vector3) -> void:
	var from: Dictionary = _units.get(int(b.owner), {})
	match from.get("kind", ""):
		"minion":
			var siege: bool = from.minion_kind in ["siege", "super"]
			_at("minion.siege.shot" if siege else "minion.caster.shot", pos, "World", Sfx.MINION)
		"turret", "gatehouse", "base":
			var to := Vector2(_own_pos.x - pos.x, _own_pos.z - pos.z)
			var at_us: bool = not (from.ally or _own.is_empty() or _own.get("dead", false)) \
					and to.length() < 12.0 and to.normalized().dot(Vector2(b.dir.x, b.dir.y)) > 0.985
			# One at us is ours to hear, over the others' fight.
			_at("turret.shot", pos, "Own" if at_us else "World", Sfx.ABILITY if at_us else Sfx.ATTACK, 0.0, 1.3)
			if at_us:   # and the warning, said once, not with every shot
				if _t - float(_warned.get(int(b.owner), -10.0)) > 4.0:
					sfx.play_flat("turret.warn", "Warning")
				_warned[int(b.owner)] = _t


## The server's notices (`take_notices`).
func notice(n: Dictionary, me: int) -> void:
	match n.kind:
		"reward":
			if n.gold >= BIG_GOLD:
				sfx.play_flat("gold.big", "Own")
			elif n.gold >= 1.0:
				sfx.play_flat("gold.gain", "Own")
		"ping":
			sfx.play_flat("ping." + String(n.ping))
		"horde_won":
			sfx.play_flat("match.victory")
		"match_ended":
			sfx.play_flat("match.victory" if n.won else "match.defeat")
		"died":
			if n.unit == me:
				sfx.play_flat("death.own", "Warning")
				return
			var victim: Dictionary = _units.get(int(n.unit), {})
			match victim.get("kind", ""):
				"minion":
					var big: bool = victim.minion_kind in ["siege", "super"]
					_at("minion.siege.death" if big else "minion.death", victim.at, "World", Sfx.MINION)
					return
				"monster":
					_at("monster.death", victim.at, "World", Sfx.WORLD, 2.0 if victim.get("big", false) else 0.0)
					return
				"champion":
					pass
				_:
					return
			if n.killer == me:
				sfx.play_flat("kill.multi" if _t - _last_kill < MULTI_WINDOW else "kill.own", "Own")
				_last_kill = _t
			else:
				sfx.play_flat("kill.enemy" if victim.ally else "kill.ally")


## A key pressed for an ability that isn't ready. The last moments of a cooldown are buffered, so
## they aren't refused.
func tried(slot: int) -> void:
	var cds: Array = _own.get("cooldowns", [])
	if slot < cds.size() and float(cds[slot]) > 0.4:
		sfx.play_flat("ui.deny")


# ---- The interface -------------------------------------------------------------------------------

## Every button in the game sounds, without its panel having to know. A button can carry its own
## event in the meta `sound` ("" for none).
func _on_node(n: Node) -> void:
	if n is BaseButton:
		n.mouse_entered.connect(func():
			if not n.disabled and n.get_meta("sound", "ui.click") != "":
				sfx.play_flat("ui.hover"))
		n.button_down.connect(func():
			var back: bool = n is Button and n.text in ["Back", "Cancel", "Close", "Leave", "Resume", "×", "✕"]
			var s: String = n.get_meta("sound", "ui.back" if back else "ui.click")
			if s != "" and not n.disabled:
				sfx.play_flat(s))
	elif n is TabContainer:
		n.tab_clicked.connect(func(_i): sfx.play_flat("ui.click"))
	elif n is Control and n.get_script() != null:
		# Our own controls say it with signals: `picked` like a button, `refused` when they can't.
		if n.has_signal("picked"):
			n.mouse_entered.connect(func(): sfx.play_flat("ui.hover"))
			n.connect("picked", func(): sfx.play_flat("ui.click"))
		if n.has_signal("refused"):
			n.connect("refused", func(): sfx.play_flat("ui.deny"))
