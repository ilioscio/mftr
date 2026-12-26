extends SceneTree
## The second half of a blow (26 §6): heard after a hit by those who have a sound for it, and gone
## when they walk off or strike again.
##   godot --headless --path client --script res://tests/settling_test.gd
var fails := 0
var checks := 0


class Host extends Node:
	var own_champion := "Kedge"
	var sounds := Mix.new()
	var sfx := Player.new()
	func _sfx_table(champion: String) -> Dictionary:
		return {"attack.fire": [1], "attack.settle": [1]} if champion == "Kedge" else {"attack.fire": [1]}


class Mix:
	func place(_key: String, _ours: bool, _champion: String, _pos: Vector3) -> Dictionary:
		return {"bus": "Own", "rank": 4}


class Player:
	var voice := AudioStreamPlayer3D.new()
	var played := []
	var hushed := []
	var how := {}
	func play(key: String, _variants: Array, _pos: Vector3, h: Dictionary) -> AudioStreamPlayer3D:
		played.append(key)
		how = h
		return voice
	func hush(_v: AudioStreamPlayer3D, key: String) -> void:
		hushed.append(key)


func check(ok: bool, what: String) -> void:
	checks += 1
	if not ok:
		print("FAIL  " + what)
		fails += 1


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var host := Host.new()
	var body := Node3D.new()
	root.add_child(host)
	root.add_child(body)
	var s = load("res://scripts/settling.gd").new()
	s.host = host
	s.struck(body, "Rook", "attack")
	check(host.sfx.played.is_empty(), "nothing for one without the sound")
	s.struck(body, "Kedge", "attack4")
	s.struck(body, "Kedge", "q")
	check(host.sfx.played.is_empty(), "empty hands and abilities don't haul the anchor back up")
	s.struck(body, "Kedge", "attack")
	check(host.sfx.played == ["Kedge/attack.settle"] and host.sfx.how.rank == 0, "it plays, and gives way first")
	s.tick(body, true)
	check(host.sfx.hushed.is_empty(), "it goes on while the blow is shown")
	s.tick(body, false)
	s.tick(body, false)
	check(host.sfx.hushed.size() == 1, "walking off stops it, once")
	s.struck(body, "Kedge", "attack")
	s.stop(body)
	check(host.sfx.hushed.size() == 2, "so does the next blow")
	host.sfx.voice.free()
	print("settling: %d checks, %s" % [checks, "ok" if fails == 0 else "%d failed" % fails])
	quit(1 if fails > 0 else 0)
