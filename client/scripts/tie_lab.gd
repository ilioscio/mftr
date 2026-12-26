extends Node
## Threads drawn over a real fight, without anybody who makes them, to see whether they can be read
## (docs/design/new-champion-troth.md): `--tie-lab MODE,FROM,SHOTS --spectate --shot OUT_DIR`. From
## FROM seconds of the match on, whenever a fight suits MODE it ties people who are in it, plays the
## thread's life (slack, the pull's warning, a snap) and saves six pictures and who was tied:
##   two     two threads: enemies tied to each other, and a friend or a nail
##   banns   one knot on the ground and everybody of one side near it
##   snow    one of each kind beside somebody, for the ground they lie over
##   clash   both sides have a Troth: four threads, one of each side's hauling
##   real    draws nothing itself: watches the match's own threads (a server with
##           `--champion-file`), and prints every moment told to the sounds
##   web     as `real`, but waits for the Banns with at least WEB people tied (`web5`: five)
##   cost    what threads cost: over a fight, four threads and a five-way Banns are drawn for half a
##           second, then not, SHOTS times; prints the frame's time on both sides with and without

const LIFE := 3.4
const HAUL := 0.5
const AT := [0.35, 1.2, 2.2, 3.1, 3.3, 3.52]   # when the pictures are taken

var main
var ties
var mode := "two"
var from := 60.0
var left := 3
var out := ""
var _on := []                         # [{a, b (unit ids; b -1: a point), at, friend, hauls}]
var _age := -1.0
var _n := 0
var _shot := 0
var _pictures := []
var _rest := 0.0
var _moments := {}


func setup(m, arg: String, dir: String) -> void:
	main = m
	var p := arg.split(",")
	mode = p[0]
	if p.size() > 1:
		from = float(p[1])
	if p.size() > 2:
		left = int(p[2])
	out = dir
	DirAccess.make_dir_recursive_absolute(out)
	ties = preload("res://scripts/ties.gd").new()
	add_child(ties)


func _process(delta: float) -> void:
	if main.client.phase() != "playing" or main.client.match_seconds() < from:
		return
	if mode == "real" or mode.begins_with("web"):
		_watch(delta)
		return
	if mode == "cost":
		_cost(delta)
		return
	_rest -= delta
	if _age < 0.0:
		if _rest <= 0.0:
			_pick()
	else:
		_age += delta
		_play()
	ties.tick(delta)


## Real threads: the camera goes to the busiest place, and stays there for a few pictures.
func _watch(delta: float) -> void:
	if _age < 0.0:
		_rest -= delta
		if not main.tie_fx.moment.is_connected(_heard):
			main.tie_fx.moment.connect(_heard)
		var best := 0
		var need := int(mode.trim_prefix("web")) if mode.begins_with("web") else 0
		if need > 0:
			_find_web(need)
			return
		for t in main.client.ties():
			var id: int = t.a if t.a != 0 else t.owner
			var worth := 3 if t.kind == "spoke" else (2 if t.a != 0 and (t.b != 0 or t.has("at")) else 1)
			if worth > best and main.remote_info.has(id):
				best = worth
				main._shot_look = main.remote_info[id].pos
		if best >= 2 and _rest <= 0.0:
			_age = 0.0
			_shot = 0
		return
	_age += delta
	if _shot < 6 and _age >= 0.3 + _shot * 0.3:
		_pictures.append(["%d-%d" % [_n, _shot], main.get_viewport().get_texture().get_image()])
		var on := []
		for t in main.client.ties():
			on.append("%s %s-%s%s" % [t.kind, _name(t.a), _name(t.b), " HAULS" if t.haul_in >= 0.0 else ""])
		print("MFTR tie lab %d-%d: %s" % [_n, _shot, ", ".join(on)])
		_shot += 1
	if _age > 2.2:
		_age = -1.0
		_rest = 3.0
		_n += 1
		if _n >= left:
			for p in _pictures:
				p[1].save_png("%s/%s.png" % [out, p[0]])
			print("MFTR: tie lab heard ", _moments)
			main.get_tree().quit()


var _took := [[], []]                 # [[gpu ms, cpu ms, script ms]] without, with


func _cost(delta: float) -> void:
	var view: RID = main.get_viewport().get_viewport_rid()
	if _age < 0.0:
		var all := _alive()
		if all.size() < 6:
			return
		RenderingServer.viewport_set_measure_render_time(view, true)
		_age = 0.0
	_age += delta
	var all := _alive().map(func(c): return main.remote_bodies[c[0]].position)
	if all.is_empty():
		return
	var mid := Vector3.ZERO
	for p in all:
		mid += p / all.size()
	main._shot_look = Vector2(mid.x, mid.z) * 100.0
	var half := int(_age / 0.5)
	var on := half % 2 == 1
	var began := Time.get_ticks_usec()
	if on:
		var ring := []
		for i in 5:
			ring.append(mid + Vector3(cos(i * 1.25), 0, sin(i * 1.25)) * 3.5)
		ties.show_web("web", mid, 5.0, ring, 0.5)
		for i in 4:
			ties.show_tie(i, mid + Vector3(-6, 0, i * 2 - 3), mid + Vector3(2, 0, i * 2 - 4), {"friend": i % 2 == 0, "haul": 0.5 * (i / 2), "ours": i < 2})
	ties.tick(delta)
	var script_ms := (Time.get_ticks_usec() - began) / 1000.0
	# (The first frames of each half still show, or fade, the other.)
	if fmod(_age, 0.5) > 0.3:
		_took[int(on)].append([RenderingServer.viewport_get_measured_render_time_gpu(view), RenderingServer.viewport_get_measured_render_time_cpu(view), script_ms])
	if half >= left * 2:
		for i in 2:
			var line := "MFTR tie lab, %s threads, %d frames:" % ["with" if i == 1 else "without", _took[i].size()]
			for k in 3:
				var v: Array = _took[i].map(func(t): return t[k])
				v.sort()
				line += " %s %.3f ms" % [["GPU", "CPU", "script"][k], v[v.size() / 2]]
			print(line)
		main.get_tree().quit()


func _find_web(need: int) -> void:
	var tied := {}
	for t in main.client.ties():
		if t.kind == "spoke":
			tied[t.knot] = tied.get(t.knot, 0) + 1
			if tied[t.knot] >= need and _rest <= 0.0:
				main._shot_look = t.at
				_age = 0.0
				_shot = 0


func _heard(what: String, _champion: String, _at: Vector3, _on_us: bool, _count: int, _more: Dictionary) -> void:
	_moments[what] = _moments.get(what, 0) + 1


func _alive() -> Array:
	var out_ := []
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		if u.champion != "" and u.health > 0.0 and main.remote_bodies.has(id) and main.remote_bodies[id].visible:
			out_.append([id, u])
	return out_


func _pick() -> void:
	var all := _alive()
	var best: Array = []
	var score := 0
	for c in all:
		var near := all.filter(func(o): return o[1].pos.distance_to(c[1].pos) < 850.0)
		var a := near.filter(func(o): return o[1].ally).size()
		var b := near.size() - a
		var s := near.size() * 2 + (3 if mini(a, b) >= 2 else 0)
		if s > score and mini(a, b) >= 1:
			score = s
			best = near
	var mine := best.filter(func(o): return o[1].ally)
	var foes := best.filter(func(o): return not o[1].ally)
	if mine.size() > foes.size():
		var x := mine
		mine = foes
		foes = x
	_on = []
	match mode:
		"two":
			if foes.size() < 2 or mine.size() < 1:
				return
			_on.append({"a": foes[0][0], "b": foes[1][0], "hauls": true})
			if mine.size() >= 2:
				_on.append({"a": mine[0][0], "b": mine[1][0], "friend": true, "hauls": false})
			else:
				_on.append({"a": mine[0][0], "b": -1, "at": mine[0][1].pos + Vector2(320, 180), "hauls": false})
		"clash":
			if foes.size() < 3 or mine.size() < 2:
				return
			_on.append({"a": foes[0][0], "b": foes[1][0], "hauls": true})
			_on.append({"a": mine[0][0], "b": mine[1][0], "friend": true, "hauls": false})
			_on.append({"a": foes[0][0], "b": foes[2][0], "friend": true, "hauls": false})
			_on.append({"a": mine[1][0], "b": -1, "at": mine[1][1].pos + Vector2(-280, 220), "hauls": true})
		"snow":
			_on.append({"a": all[0][0], "b": -1, "at": all[0][1].pos, "hauls": false})
		"banns":
			if foes.size() < 3:
				return
			var mid := Vector2.ZERO
			for f in foes:
				mid += f[1].pos / foes.size()
			foes = foes.filter(func(f): return f[1].pos.distance_to(mid) < 500.0)
			if foes.size() < 3:
				return
			for f in foes:
				_on.append({"a": f[0], "b": -1, "at": mid, "hauls": true, "knot": true})
	_age = 0.0
	_shot = 0


func _play() -> void:
	var mid := Vector2.ZERO
	if mode == "snow":
		var at := Vector3(_on[0].at.x, 0, _on[0].at.y) * 0.01
		ties.show_tie("slack", at + Vector3(1.5, 0, -1.5), at + Vector3(7.5, 0, 0.5))
		ties.show_tie("haul", at + Vector3(1.5, 0, 0.5), at + Vector3(7.5, 0, 2.5), {"haul": 0.7})
		ties.show_tie("friend", at + Vector3(1.5, 0, 2.5), at + Vector3(7.5, 0, 4.5), {"friend": true})
		ties.show_tie("nail", at + Vector3(1.5, 0, 4.5), at + Vector3(6.5, 0, 5.5), {"nail": true})
		main._shot_look = _on[0].at + Vector2(400, 150)
		_picture()
		return
	if mode == "banns":
		var people := []
		for t in _on:
			if main.remote_bodies.has(t.a) and main.remote_info.has(t.a):
				people.append(main.remote_bodies[t.a].position)
		if _age < LIFE:
			ties.show_web("knot", Vector3(_on[0].at.x, 0, _on[0].at.y) * 0.01, 5.0, people, 0.0, not main.remote_info[_on[0].a].ally if main.remote_info.has(_on[0].a) else true)
		main._shot_look = _on[0].at
		_picture()
		return
	var snapped_: bool = _age >= LIFE
	for i in _on.size():
		var t: Dictionary = _on[i]
		if not main.remote_info.has(t.a) or not main.remote_bodies.has(t.a) or (t.b >= 0 and not main.remote_bodies.has(t.b)):
			continue
		var a: Vector2 = main.remote_info[t.a].pos
		var b: Vector2 = main.remote_info[t.b].pos if t.b >= 0 else t.at
		mid += (a + b) / 2.0 / _on.size()
		if snapped_ and (t.hauls or t.has("knot")):
			ties.snap(i)
			continue
		var pull := clampf((_age - (LIFE - HAUL)) / HAUL, 0.0, 1.0) if t.hauls else 0.0
		ties.show_tie(i, main.remote_bodies[t.a].position, main.remote_bodies[t.b].position if t.b >= 0 else Vector3(b.x, 0, b.y) * 0.01,
			{"friend": t.get("friend", false), "nail": t.b < 0, "haul": pull, "ours": main.remote_info[t.a].ally == t.get("friend", false)})
	if mid != Vector2.ZERO:
		main._shot_look = mid
	_picture()


func _picture() -> void:
	if _shot < AT.size() and _age >= AT[_shot]:
		_pictures.append(["%d-%d" % [_n, _shot], main.get_viewport().get_texture().get_image()])
		_shot += 1
	if _age > LIFE + 0.6:
		for t in _on:
			print("MFTR tie lab %d: %s %s %s%s" % [_n, _name(t.a), "friend" if t.get("friend", false) else "tied", _name(t.b) if t.b >= 0 else "a point", " HAULS" if t.hauls else ""])
		_age = -1.0
		_rest = 3.0
		_n += 1
		if _n >= left:
			for p in _pictures:
				p[1].save_png("%s/%s.png" % [out, p[0]])
			print("MFTR: tie lab done")
			main.get_tree().quit()


func _name(id: int) -> String:
	return "%s(%s)" % [main.remote_info[id].champion, "blue" if main.remote_info[id].ally else "red"] if main.remote_info.has(id) else "gone"
