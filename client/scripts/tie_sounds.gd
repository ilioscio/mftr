extends Node
## What threads between people sound like (26 §6, docs/design/new-champion-troth.md). `tie_fx.gd` tells
## of every moment once (`moment`); this decides where it is heard, how loud, and what of it to leave out.
##
## **Both ends of a thread play the same note**, one just after the other, so two people in a crowd are
## heard as a pair. It comes back whenever the hurt of one reaches the other. Each ability has a note of
## its own, in the champion's `q.tie`, `w.tie` and `r.tie`.

const Sfx := preload("res://scripts/sfx.gd")
const AFTER := 0.08                       # seconds from the blow that ties to its note
const ANSWER := 0.09                      # seconds from one end's note to the other's
const ROUND := 0.075                      # and between people in a ring
const PULSE := 0.7                        # shared hurt is heard this often at most, a thread
const MANY := 2                           # of one kind of moment told at once, by one champion
const LIFT := Vector3(0, 0.9, 0)

var sfx
var sounds                                # scripts/sounds.gd
var table: Callable                       # champion -> {event: [sound]}
var ties: Callable                        # the match's threads
var own_id: Callable
var _told := []                           # this frame's moments: [phase, champion, at, on_us, more]
var _due := []                            # [seconds left, champion, key, at, how, tag]
var _pulsed := {}                         # thread -> when its hurt was last heard
var _t := 0.0


func setup(main) -> void:
	main.add_child(self)
	sfx = main.sfx
	sounds = main.sounds
	table = main._sfx_table
	ties = main.client.ties
	own_id = main.client.own_unit_id
	main.tie_fx.moment.connect(heard)
	sounds.ties = self


func heard(what: String, champion: String, at: Vector3, on_us: bool, n: int, more: Dictionary) -> void:
	match what:
		"in", "tied", "bound", "web":
			# A spindle in the ground has nobody at its end yet.
			_told.append(["nail" if what == "in" and n == 1 else "tie", champion, at, on_us, more])
		"nailed":
			_told.append(["nail", champion, at, on_us, more])
			_told.append(["tie", champion, at, on_us, more])
		"knot":
			_told.append(["nail", champion, at, on_us, more])
		"taut":
			_told.append(["strain" if n > 0 else "taut", champion, at, on_us, more])
		"pulled":
			_told.append(["pull", champion, at, on_us, more])
		"haul", "snap":
			_told.append([what, champion, at, on_us, more])


func _process(delta: float) -> void:
	tick(delta)


func tick(delta: float) -> void:
	_t += delta
	if not _told.is_empty():
		_tell()
	for d in _due:
		d[0] -= delta
		if d[0] <= 0.0:
			_play(d[1], d[2], d[3], d[4], d[5])
	_due = _due.filter(func(d): return d[0] > 0.0)


## This frame's moments. Whatever is on us comes first and is never the one left out: a haul pulls
## every thread at once, and is one sound.
func _tell() -> void:
	var all := _told
	_told = []
	all.sort_custom(func(a, b): return a[3] and not b[3])
	var count := {}
	for m in all:
		var kind: String = m[1] + "." + m[0]
		count[kind] = count.get(kind, 0) + 1
		if count[kind] > (1 if m[0] in ["haul", "pull"] else MANY):
			continue
		var key: String = "%s.%s" % ["e" if m[0] == "haul" else m[4].action, m[0]]
		var how := place(m[0], m[3], m[4].ours, m[4].mine)
		if m[0] != "tie":
			_play(m[1], key, m[2] + LIFT, how)
			continue
		var gap := ROUND if m[4].ends.size() > 2 else ANSWER
		for i in m[4].ends.size():
			_later(AFTER + i * gap, m[1], key, m[4].ends[i] + LIFT, how, i)


## Hurt that came along a thread (`take_combat_text`, `tied`): its two ends sound again, softly.
func passed(c: Dictionary, where: Callable) -> void:
	var on := {}
	for t in ties.call():
		if t.a == c.target or t.b == c.target:
			# Of two threads on somebody, the one that has another person on it.
			if on.is_empty() or (on.a == 0 or on.b == 0):
				on = t
	if on.is_empty() or _t - float(_pulsed.get(on.id, -10.0)) < PULSE:
		return
	var mine: bool = on.owner == own_id.call()
	if on.kind == "friend" and not (on.on_us or mine):
		return   # others' friends share every small blow: too much to be told
	if _pulsed.size() > 60:
		_pulsed.clear()
	_pulsed[on.id] = _t
	var how := place("pulse", on.on_us, on.ours, mine)
	var i := 0
	for id in [on.b if c.target == on.a else on.a, c.target]:
		var at = where.call(int(id)) if int(id) != 0 else null
		if at != null:
			_later(i * ANSWER, on.champion, on.action + ".tie", at + LIFT, how, i)
			i += 1


## How a moment sits in the mix. A thread on us is ours to hear, and one we made; an enemy's haul on
## us is the warning to dodge. Between others only the tying and the snap matter much.
func place(phase: String, on_us: bool, ours: bool, mine: bool) -> Dictionary:
	var how := {"bus": "Own" if on_us or mine else "Abilities", "rank": Sfx.VITAL if on_us or mine else Sfx.ABILITY, "gain": 0.0}
	match phase:
		"tie":
			how.gain = 0.0 if on_us or mine else 2.5   # it has a whole fight to come through
		"haul":
			if on_us and not ours:
				how.bus = "Warning"
			how.rank = Sfx.VITAL if on_us or mine else Sfx.ULTIMATE
		"snap":
			how.rank = Sfx.VITAL if on_us or mine else Sfx.ULTIMATE
		"taut", "strain":
			how.rank = Sfx.ABILITY if on_us or mine else Sfx.WORLD
			how.gain = 0.0 if on_us else -5.0
		"pulse":
			how.rank = Sfx.ABILITY if on_us or mine else Sfx.WORLD
			how.gain = -7.0 if on_us or mine else -11.0
	return how


func _later(after: float, champion: String, key: String, at: Vector3, how: Dictionary, tag: int) -> void:
	if after <= 0.0:
		_play(champion, key, at, how, tag)
	else:
		_due.append([after, champion, key, at, how, tag])


## `tag` keeps the notes of one ring apart, so none cuts another short.
func _play(champion: String, key: String, at: Vector3, how: Dictionary, tag := 0) -> void:
	var own: Dictionary = table.call(champion)
	for k in [key, "*." + key.get_extension()]:
		var variants: Array = own[k] if own.has(k) else sfx.bank(k)
		if not variants.is_empty():
			sfx.play("%s/%s%s" % [champion, k, "'" if tag % 2 == 1 else ""], variants, at, how)
			return
