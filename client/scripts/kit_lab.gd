extends Node
## Scripted play for looking at abilities (25): `--kit-lab "STEPS" --shot OUT_DIR` runs the steps
## in the match it joined and quits after the last. Steps are separated by spaces, each
## `TIME:WHAT[:X,Y]`: TIME in seconds of the server's clock (two clients of one duel share it, so
## one can show what the other's enemy sees), WHAT one of `q w e r d f` (cast), `go`, `hit` (attack
## the nearest enemy champion), `kite:N` (N times: attack it, and walk off the moment the blow is out), `amove`, `stop`, `tip:N` (hold slot N's tooltip open; `tip:N,1` the full one), `aim:SLOT,X,Y` (show what slot q w e r d f would do there; `aim` alone puts it away), `shot` (save a picture) or `film:N,EVERY` (N
## pictures EVERY seconds apart). `down:KEY`, `up:KEY` and `click:left|right` go through the game's own
## input as a player's would, at the cursor; `say` prints where we stand, what is being aimed and the cooldowns. X,Y are game units on the map, or from our champion with a `~`
## before them; `!` is where the nearest enemy champion stands. `learn` spends what ability points we have.
##
##     godot --path client -- 127.0.0.1:45001 --champion Shade --zoom 1.6 \
##         --kit-lab "20:go:~0,600 20.5:w:~0,300 21:shot 21.2:film:8,0.1" --shot OUT_DIR

var main
var steps := []
var out := ""
var _kites := 0                         # walks out of a blow still to do
var _walked := 0.0
var _swung := false
var _film := []                          # [pictures left, every, next]
var _pictures: Array[Image] = []       # written at the end: saving one takes longer than a frame


func setup(m, script: String, dir: String) -> void:
	main = m
	out = dir
	for s in script.split(" ", false):
		var p := s.split(":")
		steps.append({"t": float(p[0]), "what": p[1], "arg": p[2] if p.size() > 2 else ""})
	DirAccess.make_dir_recursive_absolute(out)


func _process(_delta: float) -> void:
	if main.client == null or main.client.phase() != "playing" or main.own_body == null:
		return
	var t: float = main.client.match_seconds()
	if _delta > 0.1:
		print("MFTR: slow frame at %.2f: %d ms" % [t, roundi(_delta * 1000.0)])
	while not steps.is_empty() and t >= steps[0].t:
		_do(steps.pop_front())
	if not _film.is_empty() and t >= _film[2]:
		_save()
		_film = [_film[0] - 1, _film[1], _film[2] + _film[1]] if _film[0] > 1 else []
	if _kites > 0:
		var own: Dictionary = main.own_status
		if _walked > 0.0 and t >= _walked + 0.45:
			_walked = 0.0
			_do({"what": "hit", "arg": ""})
		elif _walked == 0.0 and own.get("landed", false) and not own.get("attacking", false) and _swung:
			_kites -= 1
			_walked = t
			_swung = false
			_do({"what": "go", "arg": "~-250,%d" % (250 if _kites % 2 == 0 else -250)})
		_swung = _swung or own.get("attacking", false)
	if steps.is_empty() and _film.is_empty():
		set_process(false)
		for i in _pictures.size():
			_pictures[i].save_png("%s/%03d.png" % [out, i])
		print("MFTR: kit lab done, %d pictures" % _pictures.size())
		get_tree().quit()


func _nearest() -> int:
	var best := -1
	var near := INF
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		var d: float = main.client.own_position().distance_to(u.pos)
		if u.champion != "" and not u.ally and d < near:
			best = id
			near = d
	return best


func _point(arg: String) -> Vector2:
	if arg == "!":
		var who := _nearest()
		return main.remote_info[who].pos if who >= 0 else main.client.own_position()
	var from: Vector2 = main.client.own_position() if arg.begins_with("~") else Vector2.ZERO
	var p := arg.trim_prefix("~").split(",")
	return from + (Vector2(float(p[0]), float(p[1])) if p.size() > 1 else Vector2.ZERO)


func _do(s: Dictionary) -> void:
	var slot := "qwerdf".find(s.what) if String(s.what).length() == 1 else -1
	if slot >= 0:
		main.client.cast(slot, _point(s.arg))
		return
	match String(s.what):
		"go":
			main.client.move_to(_point(s.arg))
		"amove":
			main.client.attack_move(_point(s.arg))
		"learn":
			for ability in [3, 0, 1, 2]:
				main.client.level_up(ability)
		"stop":
			main.client.stop()
		"hit":
			var best := _nearest()
			if best >= 0:
				main.client.attack_unit(best)
		"kite":
			_kites = int(s.arg)
			_do({"what": "hit", "arg": ""})
		"aim":
			var a := String(s.arg).split(",", false, 1)
			main.aim_preview.show_at("qwerdf".find(a[0]) if a.size() > 1 else -1, _point(a[1]) if a.size() > 1 else Vector2.ZERO)
		"tip":
			main._shot_hover = int(String(s.arg).get_slice(",", 0)) if s.arg != "" else -1
			main.ability_tip.full_shown = String(s.arg).ends_with(",1")
		"down", "up":
			var e := InputEventKey.new()
			e.keycode = OS.find_keycode_from_string(s.arg)
			e.physical_keycode = e.keycode
			e.pressed = s.what == "down"
			Input.parse_input_event(e)
		"click":
			for down in [true, false]:
				var e := InputEventMouseButton.new()
				e.button_index = MOUSE_BUTTON_LEFT if s.arg == "left" else MOUSE_BUTTON_RIGHT
				e.pressed = down
				e.position = main.get_viewport().get_mouse_position()
				Input.parse_input_event(e)
		"say":
			print("MFTR: kit lab %.2f at %s, aiming %d, %d shapes, cooldowns %s" % [main.client.match_seconds(), main.client.own_position().round(), main.aim_preview.held,
				main.aim_preview._shapes.filter(func(m): return m.visible).size(), main.own_status.get("cooldowns", [])])
		"shot":
			_save()
		"film":
			var p := String(s.arg).split(",")
			_film = [int(p[0]), float(p[1]), float(s.t)]


func _save() -> void:
	_pictures.append(main.get_viewport().get_texture().get_image())
