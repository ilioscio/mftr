extends SceneTree
## Where the ambience puts each place (26 §7): needs no server.
## godot --headless --path client --script res://tests/ambience_test.gd

const Ambience := preload("res://scripts/ambience.gd")


class Bank:
	extends Node
	var beds := {}

	func bed(event: String, want: float) -> void:
		beds[event] = want

	func bank(_event: String) -> Array:
		return []

	func play(_key: String, _variants: Array, _pos: Vector3, _how := {}):
		return null


var fails := 0


func check(what: String, ok: bool) -> void:
	fails += 0 if ok else 1
	print("%s  %s" % ["PASS" if ok else "FAIL", what])


func _init() -> void:
	var sfx := Bank.new()
	var a := Ambience.new()
	a.setup(sfx)
	var rift := {
		"season": "summer", "roads": [1, 2, 3],
		"river": PackedVector2Array([Vector2(0, 0), Vector2(9000, 0), Vector2(9000, 1500), Vector2(0, 1500)]),
		"fountains": [{"center": Vector2(500, 9000)}],
		"walls": [PackedVector2Array([Vector2(4000, 6000), Vector2(5000, 6000), Vector2(5000, 7000)])],
	}
	var at := func(geo: Dictionary, weather: String, x: float, y: float) -> Dictionary:
		a.dress(geo)
		a.update(0.1, true, weather, Vector3(x, 0, y) * 0.01)
		return sfx.beds.duplicate()
	var b: Dictionary = at.call(rift, "clear", 4500, 750)
	check("the river, standing in it", b["place.river"] > 0.6 and b["place.forest"] == 0.0 and b["place.gorge"] == 0.0)
	b = at.call(rift, "clear", 4500, 5900)
	check("the woods, by a wall", b["place.forest"] > 0.5 and b["place.river"] == 0.0)
	b = at.call(rift, "clear", 500, 8800)
	check("the fountain, at home", b["place.fountain"] > 0.6 and b["place.river"] == 0.0)
	check("summer air by day", b["air.day"] > 0.6 and b["air.winter"] == 0.0 and b["air.night"] == 0.0)
	b = at.call(rift, "storm", 4500, 750)
	check("night air and rain in a storm", b["air.night"] > 0.6 and b["weather.rain"] == 1.0 and b["air.day"] == 0.0)
	b = at.call(rift.merged({"season": "winter"}, true), "clear", 4500, 5900)
	check("winter: thin air, bare trees", b["air.winter"] > 0.6 and b["place.forest"] == 0.0)
	b = at.call({"season": "summer", "roads": [1], "walls": []}, "clear", 0, 0)
	check("The Bridge's gorge", b["place.gorge"] > 0.6)
	a.update(0.1, false, "clear", Vector3.ZERO)
	check("nothing in the menus", sfx.beds.values().max() == 0.0)
	print("ambience: %d failures" % fails)
	a.free()
	sfx.free()
	quit(1 if fails > 0 else 0)
