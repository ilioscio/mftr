extends Node3D
## The match's threads (`MatchClient.ties`), given to `ties.gd` to draw between the bodies as they
## stand this frame. `main.gd` makes one, calls `tick` after the bodies are placed, and offers it
## notices.

const Ties := preload("res://scripts/ties.gd")
## Something happened to a thread, for sounds: `what` is "in" (a loose end goes in), "tied" (its
## second end), "nailed", "bound" (friends), "taut" (it passes a mark of its length; `n` 0 or 1),
## "haul" (the warning), "pulled" (its ends have come together), "snap", "knot" (it lands) or "web"
## (its threads arrive; `n` people). `on_us`: one end is on our own champion. "in" has `n` 1 for a
## spindle standing in the ground. `more`: `action` (the ability it came from), `ours` (our side's),
## `mine` (our own champion's) and `ends`, where the people on it are, as far as we see them, the last one tied first.
signal moment(what: String, champion: String, at: Vector3, on_us: bool, n: int, more: Dictionary)

const MARKS := [0.6, 0.85]                # of its length
const HAUL_S := 0.5                       # the pull's warning is this long

var main                                  # main.gd, for bodies
var _ties: Node3D
var _last := {}                           # unit id -> where it was last seen
var _seen := {}                           # id -> what was last said of it
var _spokes := {}                         # a knot's thread -> its two ends


func _ready() -> void:
	_ties = Ties.new()
	add_child(_ties)


func tick(delta: float) -> void:
	if main.client == null or not main.client.has_method("ties"):
		return
	var all: Array = main.client.ties()
	var held := {}                         # knot -> the people tied to it
	var ours := {}                         # knots we're tied to
	var pull := {}
	for t in all:
		if t.kind == "spoke":
			var at = _at(t.a)
			if at != null:
				held.get_or_add(t.knot, []).append(at)
				_spokes[t.id] = [at, _ground(t.at), t.ours]
			if t.on_us:
				ours[t.knot] = true
			pull[t.knot] = maxf(pull.get(t.knot, 0.0), _haul(t))
	for t in all:
		match t.kind:
			"knot":
				_ties.show_web(t.id, _ground(t.at), t.len * 0.01, held.get(t.id, []), pull.get(t.id, 0.0), t.ours)
			"spoke":
				pass
			_:
				_show(t)
	_ties.tick(delta)
	_tell(all, held, ours)


func _show(t: Dictionary) -> void:
	var about := {"friend": t.kind == "friend", "haul": _haul(t), "left": t.left, "ours": t.ours}
	# A loose end is in its owner's hand.
	var a = _at(t.a if t.a != 0 else t.owner)
	var b = _ground(t.at) if t.has("at") else _at(t.b if t.b != 0 else t.owner)
	about.nail = t.has("at")
	if a == null and b == null:
		return
	if a == null or b == null:
		if about.nail:
			_ties.show_tie(t.id, b, b, about)
			return
		# One end is out of sight: the thread leads off toward where that was.
		var here: Vector3 = b if a == null else a
		var there: Vector3 = _last.get(t.a if a == null else (t.b if t.b != 0 else t.owner), here + Vector3(0, 0, 3))
		var way := (there - here).normalized()
		a = here
		b = here + (way if way.length() > 0.1 else Vector3(0, 0, 1)) * minf(maxf(here.distance_to(there), 1.0), 3.0)
		about.cut = true
	_ties.show_tie(t.id, a, b, about)


## Every moment once, at the place it happens.
func _tell(all: Array, held: Dictionary, ours: Dictionary) -> void:
	for t in all:
		var s: Dictionary = _seen.get_or_add(t.id, {"stage": "", "mark": 0, "haul": false})
		if t.haul_in >= 0.0:
			for id in [int(t.a), int(t.b)]:
				var body = main._body_of(id) if id != 0 else null
				if body != null:
					body.set_meta("hauled", Time.get_ticks_msec())
		var a = _at(t.a) if t.a != 0 else null
		var b = _ground(t.at) if t.has("at") else (_at(t.b) if t.b != 0 else null)
		var at = a if b == null else (b if a == null else (a + b) * 0.5)
		if at != null:
			s.at = at
		var on_us: bool = t.on_us or ours.has(t.id)
		s.on_us = on_us
		s.champion = t.champion
		s.more = {"action": t.action, "ours": t.ours, "mine": t.owner == main.client.own_unit_id(), "ends": held.get(t.id, []) if t.kind == "knot" \
			else [_at(t.b) if t.b != 0 else null, a].filter(func(p): return p != null)}
		if s.more.ends.is_empty() and s.has("ends"):
			s.more.ends = s.ends                # gone in the frame it broke
		s.ends = s.more.ends
		if at == null or t.kind == "spoke":
			continue
		var stage := "in"
		if t.kind == "knot":
			stage = "web" if held.has(t.id) else "knot"
		elif t.kind == "friend":
			stage = "bound"
		elif t.a != 0 and t.has("at"):
			stage = "nailed"
		elif t.a != 0 and t.b != 0:
			stage = "tied"
		if stage != s.stage:
			s.stage = stage
			moment.emit(stage, t.champion, b if stage == "nailed" else at, on_us,
				held.get(t.id, []).size() if t.kind == "knot" else int(stage == "in" and t.a == 0), s.more)
		if t.haul_in >= 0.0 and not s.haul:
			moment.emit("haul", t.champion, at, on_us, 0, s.more)
		s.haul = t.haul_in >= 0.0
		if stage == "tied" and a != null and b != null:
			var far: float = a.distance_to(b) / (t.len * 0.01)
			var mark := MARKS.filter(func(m): return far >= m).size()
			if mark > s.mark:
				moment.emit("taut", t.champion, at, on_us, mark - 1, s.more)
			s.mark = mark


## Whether a pull is what moves `body`, which begins (or ends) a dash: nothing of its own to show,
## though the match moves it as if it leapt.
func drags(body: Node3D, begins: bool) -> bool:
	if begins:
		body.set_meta("dragged", Time.get_ticks_msec() - int(body.get_meta("hauled", -9999)) < 250)
		if body.get_meta("dragged"):
			body.set_meta("dash_slot", -1)
	return body.get_meta("dragged", false)


func _haul(t: Dictionary) -> float:
	return clampf(1.0 - t.haul_in / HAUL_S, 0.05, 1.0) if t.haul_in >= 0.0 else 0.0


func _ground(p: Vector2) -> Vector3:
	return Vector3(p.x, 0, p.y) * 0.01


func _at(id: int):
	var body = main._body_of(id)
	if body == null or not body.visible:
		return null
	_last[id] = body.position
	return body.position


## A thread's end (`MatchClient.take_notices`); true if it was one.
func notice(n: Dictionary) -> bool:
	if n.kind != "untied":
		return false
	if n.snapped:
		_ties.snap(n.tie)
		if _spokes.has(n.tie):
			_ties.burst(_spokes[n.tie][0] + Vector3(0, 0.3, 0), _spokes[n.tie][1] + Vector3(0, 0.1, 0), false, _spokes[n.tie][2])
	_spokes.erase(n.tie)
	var s: Dictionary = _seen.get(n.tie, {})
	if s.has("at") and (n.snapped or s.get("haul", false)):
		moment.emit("snap" if n.snapped else "pulled", s.champion, s.at, s.on_us, 0, s.more)
	_seen.erase(n.tie)
	return true
