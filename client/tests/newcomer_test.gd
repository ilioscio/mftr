extends SceneTree
## Somebody's first matches (27): who the first PLAY picks, what the match is about and when that
## has been said, and the HUD strip's call home, which leaves off once it's old. Needs no server:
## godot --headless --path client --script res://tests/newcomer_test.gd

const Hints := preload("res://scripts/hints.gd")
const Solo := preload("res://scripts/solo.gd")
const Shop := preload("res://scripts/shop.gd")

var fails := 0
var checks := 0


func check(ok: bool, what: String) -> void:
	checks += 1
	fails += 0 if ok else 1
	print("%s  %s" % ["PASS" if ok else "FAIL", what])


func _init() -> void:
	Hints.saved = "user://newcomer_test_hints.cfg"
	Solo.saved = "user://newcomer_test_play.cfg"
	_clean()
	_first_pick()
	_goals()
	_call_home()
	_clean()
	print("newcomer: %d checks, %s" % [checks, "ok" if fails == 0 else "%d failed" % fails])
	quit(1 if fails > 0 else 0)


func _clean() -> void:
	for p in [Hints.saved, Solo.saved]:
		if FileAccess.file_exists(p):
			DirAccess.remove_absolute(ProjectSettings.globalize_path(p))


func _solo() -> Node:
	var s := Solo.new()
	s.load_choices()
	return s


func _first_pick() -> void:
	var s := _solo()
	check(s.champion == Solo.FIRST and s.suggested, "a first match is played with %s" % Solo.FIRST)
	s.save_choices()                       # as its PLAY does
	s.free()
	s = _solo()
	check(s.champion == "" and not s.suggested, "the next is random, as before")
	s.free()
	_clean()
	s = _solo()
	s.suggested = false                    # picked by hand: hers from now on
	s.save_choices()
	s.free()
	s = _solo()
	check(s.champion == Solo.FIRST, "unless she was picked by hand")
	s.free()
	_clean()


func _unit(kind: String, ally: bool, x: float) -> Dictionary:
	return {"kind": kind, "ally": ally, "pos": Vector2(x, 0)}


## `s` seconds of a match at x 0.
func _play(h, units: Array, s: float, won := false) -> PackedStringArray:
	var said: PackedStringArray = []
	for i in roundi(s * 10.0):
		var now: String = h.goal(units, Vector2.ZERO, won, 0.1)
		if said.is_empty() or said[-1] != now:
			said.append(now)
	return said


func _goals() -> void:
	var h := Hints.new()
	check(h.goal_lines("ARAM").size() == 3, "the loading screen says what a match is about")
	var turrets := [_unit("turret", false, 4000), _unit("turret", false, 6000), _unit("base", false, 9000), _unit("turret", true, -500)]
	var said := _play(h, turrets, 30.0)
	check(said.size() == 1 and "minions" in said[0], "first the minions, until we walk with them: %s" % said)
	said = _play(h, turrets + [_unit("minion", true, 300)], 40.0)
	check(said.size() == 3 and "turrets, the front one first" in said[1] and said[2] == "", "then the turrets, for a while: %s" % said)
	said = _play(h, [_unit("turret", false, 1200)] + turrets.slice(1), 5.0)
	check("this turret" in said[-1], "again beside one: %s" % said)
	said = _play(h, turrets.slice(1), 30.0)
	check(said.size() == 2 and "Gatehouse" in said[0] and said[1] == "", "one down: what's next, for a while: %s" % said)
	_play(h, turrets.slice(1), 1.0, true)
	h = Hints.new()
	check(h.goal_lines("ARAM").is_empty() and "".join(_play(h, turrets, 30.0)) == "", "won once: never again")
	_clean()
	for i in Hints.GOAL_MATCHES:
		h = Hints.new()
		check(not h.goal_lines("Classic").is_empty(), "match %d says it" % (i + 1))
		check(_play(h, turrets, 1.0)[0] != "", "and over the bar")
	h = Hints.new()
	check(h.goal_lines("Classic").is_empty() and _play(h, turrets, 1.0)[0] == "", "match %d doesn't" % (Hints.GOAL_MATCHES + 1))
	_clean()
	h = Hints.new()
	check(h.goal_lines("Mayhem: Horde").is_empty(), "Horde isn't about turrets")
	var at: PackedInt32Array = [1, 7, 11, 15]
	for i in Hints.MODE_MATCHES:
		check("Waves" in h.mode_lines("Mayhem: Horde", at)[0], "but about waves (%d)" % (i + 1))
	check("wait for them" in h.horde_line({"preparing": true, "cleared": 0}) and "go home" in h.horde_line({"preparing": true, "cleared": 1}), "and what to do between them")
	h = Hints.new()
	check(h.mode_lines("Mayhem: Horde", at).is_empty() and h.horde_line({"preparing": true}) == "", "then that's known")
	check("the start and at levels 7, 11 and 15" in h.mode_lines("ARAM: Mayhem", at)[0], "Mayhem says when augments come")
	check("level 7" in h.draft_line(0, at, false) and "whole match" in h.draft_line(0, at, false), "and a choice says what it is")
	check(not "level" in h.draft_line(3, at, false), "the last one names no next")
	check(h.mode_lines("ARAM", at).is_empty(), "ARAM needs none of it")
	check(_play(h, [], 1.0)[0] == "", "nothing where nothing stands")
	_clean()


func _call_home() -> void:
	var shop := Shop.new()
	shop.settings = preload("res://scripts/settings.gd").new()
	shop.catalog = {7: {"name": "Knife", "cost": 300}, 8: {"name": "Boots", "cost": 300}}
	shop._status = {"items": [0, 0, 0, 0, 0, 0]}
	shop._gold = 1200
	shop._next = {"id": 7, "price": 300}
	check(shop._note_now(1.0)[1], "gold for something: called home")
	check(not shop._note_now(Shop.CALL_S)[1] and "gold" in shop._note_now(1.0)[0], "not for ever")
	shop._next = {"id": 8, "price": 300}
	check(not shop._note_now(1.0)[1], "nor again at once")
	check(shop._note_now(Shop.CALL_AGAIN_S)[1], "but later, for something else")
	shop._open = true
	shop._note_now(0.1)
	shop._open = false
	check(shop._note_now(0.1)[1], "and anew after a visit")
	shop.free()
