extends SceneTree
## Checks the cast modes (01 §13): what holds an ability, what casts it and what calls it off:
## godot --headless --path client --script res://tests/aim_preview_test.gd
const Settings = preload("res://scripts/settings.gd")
const Aim = preload("res://scripts/aim_preview.gd")
var fails := 0


class Client:
	var playing := true
	func phase() -> String: return "playing" if playing else "ended"
	func is_spectator() -> bool: return false
	func aims(slot: int) -> bool: return slot != 5
	func aim_preview(_slot: int, at: Vector2) -> Array:
		return [{"role": "hit", "points": PackedVector2Array([Vector2.ZERO, at]), "radius": 60.0, "kind": "line"}]


class Main:
	extends Node
	var settings
	var client = Client.new()
	var own_status := {}
	var shop := Control.new()
	var overlay := Control.new()
	var menu_panel = null
	var pause_panel = null
	var settings_panel = null
	var blind_panel = null
	var attack_move_armed := false
	var _bar_rect := Rect2(-500, -500, 1, 1)
	var casts := []
	func cast_at_cursor(slot: int) -> void: casts.append(slot)
	func _cursor_ground(): return Vector2(300, 0)


func check(ok: bool, what: String) -> void:
	if not ok:
		print("FAIL  " + what)
		fails += 1


func key(code: Key, down := true, shift := false) -> InputEventKey:
	var e := InputEventKey.new()
	e.keycode = code
	e.physical_keycode = code
	e.pressed = down
	e.shift_pressed = shift
	return e


func click(button: MouseButton) -> InputEventMouseButton:
	var e := InputEventMouseButton.new()
	e.button_index = button
	e.pressed = true
	return e


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var m := Main.new()
	m.settings = Settings.new()
	m.settings.cast_mode = "press"
	m.shop.visible = false
	for n in [m.shop, m.overlay]:
		m.add_child(n)
	root.add_child(m)
	var a := Aim.new()
	a.main = m
	m.add_child(a)
	check(not a.begin(0, key(KEY_Q)) and a.held < 0, "on the press, nothing is held")
	check(not a.takes(click(MOUSE_BUTTON_LEFT)), "and clicks are the game's")

	m.settings.cast_mode = "press_preview"
	check(a.begin(0, key(KEY_Q)), "the key shows it")
	a._process(0.0)
	check(a._shapes.size() == 1 and a._shapes[0].visible, "a shape is drawn")
	check(not a.takes(key(KEY_Q, false)) and m.casts.is_empty(), "letting go doesn't cast")
	check(a.takes(click(MOUSE_BUTTON_LEFT)) and m.casts == [0] and a.held < 0, "a click casts once")
	check(not a._shapes[0].visible, "and the shape goes")
	a.begin(1, key(KEY_W))
	check(a.takes(click(MOUSE_BUTTON_RIGHT)) and m.casts == [0] and a.held < 0, "a right click calls it off, and moves nobody")
	a.begin(1, key(KEY_W))
	check(a.takes(key(KEY_ESCAPE)) and a.held < 0 and m.casts == [0], "so does Esc, opening no menu")
	a.begin(1, key(KEY_W))
	check(a.begin(2, key(KEY_E)) and a.held == 2, "another key changes to that one")
	check(not a.begin(2, key(KEY_E)) and a.held < 0, "the key again casts")
	check(not a.begin(5, key(KEY_F)), "what isn't aimed is cast at once")

	m.settings.cast_mode = "release"
	m.casts.clear()
	check(a.begin(3, key(KEY_R)), "held")
	check(not a.takes(key(KEY_W, false)) and a.held == 3, "another key let go of is nothing")
	check(a.takes(key(KEY_R, false, true)) and m.casts == [3], "letting go casts, whatever Shift does by then")
	a.begin(3, key(KEY_R))
	a.takes(click(MOUSE_BUTTON_RIGHT))
	check(not a.takes(key(KEY_R, false)) and m.casts == [3], "called off, letting go does nothing")
	for stop in ["shop", "death", "end"]:
		a.begin(3, key(KEY_R))
		m.shop.visible = stop == "shop"
		m.own_status = {"dead": stop == "death"}
		m.client.playing = stop != "end"
		a._process(0.0)
		check(a.held < 0 and m.casts == [3], "put away by the %s" % stop)
		m.shop.visible = false
		m.own_status = {}
		m.client.playing = true
	print("aim preview: %s" % ("OK" if fails == 0 else "%d failed" % fails))
	quit(1 if fails else 0)
