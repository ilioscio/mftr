extends RefCounted
## What a first match needs to be told, one line at a time over the ability bar: how to move, and
## how to find the champion again once it's out of sight. Each goes for good (`user://hints.cfg`)
## once its key has been used.

const PATH := "user://hints.cfg"
const LOST_S := 2.0                      # out of sight this long before we say how to get back

var _known := {}                         # action -> used at least once
var _away := 0.0


func _init() -> void:
	var cfg := ConfigFile.new()
	if cfg.load(PATH) == OK:
		for a in ["move", "camera"]:
			_known[a] = cfg.get_value("known", a, false)


func _learn(what: String) -> void:
	if _known.get(what, false):
		return
	_known[what] = true
	var cfg := ConfigFile.new()
	for a in _known:
		cfg.set_value("known", a, _known[a])
	cfg.save(PATH)


## The line to show now, or "". `seen`: our champion is in the picture.
func line(settings, seen: bool, delta: float) -> String:
	if _known.get("move", false) and _known.get("camera", false):
		return ""
	if Input.is_action_pressed("move"):
		_learn("move")
	if Input.is_action_pressed("camera_center") or Input.is_action_pressed("camera_lock"):
		_learn("camera")
	_away = 0.0 if seen else _away + delta
	if _away > LOST_S and not _known.get("camera", false):
		return "[%s] shows your champion   ·   [%s] keeps the camera on them" % [settings.primary_binding("camera_center"), settings.primary_binding("camera_lock")]
	if not _known.get("move", false):
		return "%s to move, or on an enemy to attack" % click_name(settings.primary_binding("move"))
	return ""


static func click_name(binding: String) -> String:
	return {"Mouse Right": "Right-click", "Mouse Left": "Left-click"}.get(binding, "[%s]" % binding)


## The keys a match is played with, for the loading screen: [key, what it does].
static func keys(settings) -> Array:
	var k := func(a): return settings.primary_binding(a)
	return [
		[click_name(k.call("move")), "move, attack"],
		["%s %s %s %s" % [k.call("cast_q"), k.call("cast_w"), k.call("cast_e"), k.call("cast_r")], "abilities"],
		["%s %s" % [k.call("cast_d"), k.call("cast_f")], "spells"],
		[k.call("toggle_shop"), "shop"],
		[k.call("recall"), "go home"],
		[k.call("camera_center"), "find yourself"],
		[k.call("scoreboard"), "score"],
	]


static func keys_row(settings) -> Control:
	var UI := preload("res://scripts/ui_theme.gd")
	var row := HBoxContainer.new()
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_theme_constant_override("separation", 22)
	for pair in keys(settings):
		var one := HBoxContainer.new()
		one.add_theme_constant_override("separation", 8)
		var cap := PanelContainer.new()
		cap.add_theme_stylebox_override("panel", UI._box(UI.INK_2, UI.RIM, 1, 4, Vector4(8, 2, 8, 2)))
		var key := Label.new()
		key.text = pair[0]
		key.add_theme_font_size_override("font_size", 14)
		key.add_theme_color_override("font_color", UI.CREAM)
		cap.add_child(key)
		one.add_child(cap)
		var what := Label.new()
		what.text = pair[1]
		what.add_theme_font_size_override("font_size", 14)
		one.add_child(what)
		row.add_child(one)
	return row
