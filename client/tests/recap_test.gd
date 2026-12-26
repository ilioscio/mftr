extends SceneTree
## Checks how the death recap tells a wave of minions:
## godot --headless --path client --script res://tests/recap_test.gd
var fails := 0

func check(ok: bool, what: String) -> void:
	if not ok:
		print("FAIL  " + what)
		fails += 1

func _source(name: String, total: float, killer := false, hits := 2) -> Dictionary:
	return {"name": name, "champion": "", "killer": killer, "total": total,
		"lines": [{"what": "Basic attacks", "key": "", "kind": "physical", "total": total, "hits": hits}]}

func _init() -> void:
	var main := load("res://scripts/main.gd")
	var given := [_source("Quill", 100.0), _source("Minion", 80.0), _source("Turret", 60.0), _source("Minion", 41.0, true, 3)]
	var told: Array = main._minions_as_one(given)
	check(told.map(func(s): return s.name) == ["2 minions", "Quill", "Turret"], "a wave is one source, most damage first: %s" % [told.map(func(s): return s.name)])
	check(told[0].total == 121.0 and told[0].killer, "…with all its damage, and the killing blow")
	check(told[0].lines.size() == 1 and told[0].lines[0].hits == 5 and told[0].lines[0].total == 121.0, "…and its hits together")
	check(given[1].total == 80.0 and given[1].lines[0].hits == 2, "what was given isn't changed")
	check(main._minions_as_one([_source("Minion", 5.0)])[0].name == "Minion", "one minion is a minion")
	check(main._minions_as_one([]).is_empty(), "nothing is nothing")
	print("recap: %s" % ("ok" if fails == 0 else "%d failed" % fails))
	quit(1 if fails > 0 else 0)
