extends RefCounted
## What a first match needs to be told, one line at a time over the ability bar: how to move, and
## how to find the champion again once it's out of sight. Each goes for good (`user://hints.cfg`)
## once its key has been used.
##
## And what a match is about (`goal`, `goal_lines`): follow the minions, the turrets in order, then
## the Base. Each goes for good once it has been done, all of them after a few matches.

const PATH := "user://hints.cfg"
static var saved := PATH                # tests have their own
const LOST_S := 2.0                      # out of sight this long before we say how to get back

const GOALS := ["minions", "turrets", "base"]
const GOAL_MATCHES := 3                  # after so many, they've been read
const MODE_MATCHES := 2                  # what's different in a mode is said this often
const WALK_S := 10.0                     # this long beside minions is following them
const NEAR_U := 900.0
const TURRET_U := 1700.0                 # an enemy turret this near: its line shows
const SAY_S := 15.0                      # how long a goal that waits for something is said

var _known := {}                         # action or goal -> done at least once
var _away := 0.0
var _matches := 0                        # begun so far, up to one more than they're needed for
var _modes := {}                         # mayhem, hyper, horde -> matches begun, while they're new
var _mode_new := false                   # …this one's is
var _walked := 0.0
var _said := 0.0                         # the goal now, for how long
var _was := ""
var _foes := -1                          # enemy structures standing, as last counted
var _look := 0.0
var _by_turret := false


func _init() -> void:
	var cfg := ConfigFile.new()
	if cfg.load(saved) == OK:
		for a in ["move", "camera"] + GOALS:
			_known[a] = cfg.get_value("known", a, false)
		_modes = cfg.get_value("known", "modes", {})
		# (Somebody who played before there were goals knows them.)
		_matches = cfg.get_value("known", "matches", GOAL_MATCHES if _known.move and _known.camera else 0)


func _learn(what: String) -> void:
	if _known.get(what, false):
		return
	_known[what] = true
	_save()


func _save() -> void:
	var cfg := ConfigFile.new()
	for a in _known:
		cfg.set_value("known", a, _known[a])
	cfg.set_value("known", "matches", _matches)
	cfg.set_value("known", "modes", _modes)
	cfg.save(saved)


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


## A match begins: what it's about, for its loading screen, a line each; nothing once it's known.
func goal_lines(mode: String) -> PackedStringArray:
	_walked = 0.0
	_foes = -1
	_was = ""
	var left := _goals_left()
	_matches = mini(_matches + 1, GOAL_MATCHES + 1)
	_save()
	if not left or mode == "" or "Horde" in mode:
		return []
	return ["Walk with your minions: turrets shoot them before you.",
		"Break the enemy's turrets one after another, the front one first.",
		"Then the Gatehouse, and the Base behind it. When the Base falls, you win."]


## What's different in this mode, for the loading screen: the first times it's played, whatever
## else has been. `drafts`: the levels an augment comes at, or in Horde the waves.
func mode_lines(mode: String, drafts: PackedInt32Array) -> PackedStringArray:
	_mode_new = false
	var kind := "horde" if "Horde" in mode else ("hyper" if "Hyper" in mode else ("mayhem" if "Mayhem" in mode else ""))
	if kind == "":
		return []
	var seen: int = _modes.get(kind, 0)
	if seen >= MODE_MATCHES:
		return []
	_mode_new = true
	_modes[kind] = seen + 1
	_save()
	var when := Array(drafts).slice(0 if kind == "horde" else 1).map(func(n): return str(n))
	var last: String = when.pop_back()
	var at := "%s and %s" % [", ".join(when), last]
	match kind:
		"horde":
			return ["Waves of minions come down the lane for your Base. Lose it and it's over; beat wave 20 and you have won.",
				"Between waves there are 30 seconds: go home, heal, and spend your gold.",
				"Before waves %s you choose one of three augments: powers that last the whole match." % at]
		"hyper":
			return ["Your Q, W and E are back almost at once, and everyone attacks faster.",
				"At the start and at levels %s you choose one of three augments: powers that last the whole match." % at]
	return ["At the start and at levels %s you choose one of three augments: powers that last the whole match." % at,
		"Later on, the shop sells Stat Anvils: more stats for gold you have left."]


## Horde says what to do over the bar, the first times: `status` as the client has it.
func horde_line(status: Dictionary) -> String:
	if not _mode_new or status.get("ended", false) or int(status.get("cleared", 0)) > 2:
		return ""
	if not status.get("preparing", false):
		return "Hold the lane by your turret: they come from the far end" if int(status.get("cleared", 0)) == 0 else ""
	if int(status.get("cleared", 0)) == 0:
		return "Buy something first, then wait for them by your front turret"
	return "Wave cleared: go home, heal and spend your gold before the next"


## Under an augment choice. `held`: how many we have; `drafts` as for `mode_lines`.
func draft_line(held: int, drafts: PackedInt32Array, horde: bool, golden := false) -> String:
	var next := "" if held + 1 >= drafts.size() else ("The next comes before wave %d." if horde else "The next comes at level %d.") % drafts[held + 1]
	if _mode_new:
		return ("Click the one you want: it's yours for the whole match. The match goes on meanwhile. " + ("The golden reroll gives a better one instead. " if golden else "") + next).strip_edges()
	return (next + "  Drag this window anywhere: your abilities' tooltips stay in reach.").strip_edges()


func mode_is_new() -> bool:
	return _mode_new


func _goals_left() -> bool:
	return _matches < GOAL_MATCHES and GOALS.any(func(g): return not _known.get(g, false))


## The goal to say now, or "". `units`: everyone else in the match; `at`: where we are; `won`: the
## match is, for us.
func goal(units: Array, at: Vector2, won: bool, delta: float) -> String:
	if _matches > GOAL_MATCHES or GOALS.all(func(g): return _known.get(g, false)):
		return ""
	if won:
		_learn("base")
	_look -= delta
	if _look <= 0.0:
		_look = 0.25
		var foes := 0
		var near := false
		_by_turret = false
		for u in units:
			if u.kind in ["turret", "gatehouse", "base"] and not u.ally:
				foes += 1
				_by_turret = _by_turret or (u.kind == "turret" and at.distance_to(u.pos) < TURRET_U)
			elif u.kind == "minion" and u.ally and at.distance_to(u.pos) < NEAR_U:
				near = true
		if near:
			_walked += 0.25
			if _walked >= WALK_S:
				_learn("minions")
		if foes == _foes - 1:            # (more at once is a new match)
			_learn("turrets")
			_was = ""
		_foes = foes
		if foes == 0 and not near:
			return ""                    # practice: nothing to break
	var now := "minions" if not _known.get("minions", false) else ("turrets" if not _known.get("turrets", false) else "base")
	if now != _was:
		_was = now
		_said = 0.0
	_said += delta
	match now:
		"minions":
			return "Walk with your minions: turrets shoot them before you" if _foes > 0 else ""
		"turrets":
			return "Break this turret, with your minions in front of you" if _by_turret else ("Break the enemy's turrets, the front one first" if _said < SAY_S else "")
	if _known.get("base", false):
		return ""
	return "One down! Next the turret behind it, then the Gatehouse and the Base" if _said < SAY_S else ""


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
