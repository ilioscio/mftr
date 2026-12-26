extends SceneTree
## What threads between people sound like (26 §6): from the match's threads through `tie_fx.gd`'s
## moments to the voices. Uses the real banks. Needs no server:
## godot --headless --path client --script res://tests/tie_sounds_test.gd

const Sfx := preload("res://scripts/sfx.gd")

var fails := 0
var game: Game


## Stands in for main.gd and its client: we are unit 1, at the origin.
class Game extends Node3D:
	var client = self
	var sfx
	var sounds
	var tie_fx
	var threads := []
	var bodies := {}

	func own_unit_id() -> int:
		return 1

	func ties() -> Array:
		return threads

	func _body_of(id: int):
		return bodies.get(id)

	func _sfx_table(_champion: String) -> Dictionary:
		return {}


## Notes every voice, in the order they start.
class Ear extends Sfx:
	var heard := []

	func play(key: String, variants: Array, pos: Vector3, how := {}) -> AudioStreamPlayer3D:
		heard.append([key.trim_suffix("'"), snappedf(pos.x, 0.1), how.bus, how.rank, snappedf(_clock, 0.01)])
		return super(key, variants, pos, how)


class Sounds extends Node:
	var ties


func _init() -> void:
	_run.call_deferred()


func check(ok: bool, what: String) -> void:
	fails += 0 if ok else 1
	print("%s  %s%s" % ["PASS" if ok else "FAIL", what, "" if ok else " (heard %s)" % [game.sfx.heard]])


func thread(a: int, b: int, more := {}) -> Dictionary:
	return {"id": 7, "owner": 9, "champion": "Troth", "action": "q", "ours": false, "on_us": a == 1 or b == 1, "kind": "thread",
		"a": a, "b": b, "len": 900.0, "knot": 0, "until_up": 0.0, "left": 3.0, "haul_in": -1.0}.merged(more, true)


## Half a second of the match with these threads. What was heard: [event, x, bus, rank, when].
func frames(threads: Array) -> Array:
	game.threads = threads
	game.sfx.heard = []
	for i in 30:
		game.sfx._clock += 1.0 / 60.0
		game.tie_fx.tick(1.0 / 60.0)
		game.sounds.ties.tick(1.0 / 60.0)
	return game.sfx.heard


func ends(snapped: bool, ids := [7]) -> Array:
	for id in ids:
		game.tie_fx.notice({"kind": "untied", "tie": id, "snapped": snapped})
	return frames([])


func events(heard: Array) -> Array:
	return heard.map(func(h): return h[0])


func _run() -> void:
	game = Game.new()
	root.add_child(game)
	game.sfx = Ear.new()
	game.add_child(game.sfx)
	game.sfx.set_process(false)
	MftrModel.bank_start(ProjectSettings.globalize_path("res://").path_join("../art"), PackedStringArray(["game"]))
	var got := []
	while not MftrModel.bank_done():     # (they come in one by one)
		await process_frame
		got.append_array(MftrModel.bank_take(20.0))
	for s in got:
		for event in s.events:
			game.sfx._bank.get_or_add(event, []).append(s)
	for id in [1, 2, 3, 4, 5, 6, 9]:
		var body := Node3D.new()
		body.position = Vector3(id - 1.0, 0, 0)
		game.add_child(body)
		game.bodies[id] = body
	game.sounds = Sounds.new()
	game.add_child(game.sounds)
	game.tie_fx = preload("res://scripts/tie_fx.gd").new()
	game.tie_fx.main = game
	game.add_child(game.tie_fx)
	var ts := preload("res://scripts/tie_sounds.gd").new()
	ts.setup(game)
	ts.set_process(false)
	await process_frame

	var h := frames([thread(2, 0)])
	check(events(h) == ["Troth/*.tie"] and h[0][1] == 1.0 and h[0][2] == "Abilities", "a loose end is one note, where it hangs")
	h = frames([thread(2, 3)])
	check(events(h) == ["Troth/*.tie", "Troth/*.tie"] and h[0][1] == 2.0 and h[1][1] == 1.0 and h[1][4] - h[0][4] > 0.06,
		"two people tied: the note at one, then at the other")
	h = frames([thread(2, 3)])
	check(h.is_empty(), "and then nothing while nothing happens")
	game.bodies[3].position.x = 6.6
	check(events(frames([thread(2, 3)])) == ["Troth/*.taut"], "it creaks at 60% of its length")
	game.bodies[3].position.x = 9.0
	check(events(frames([thread(2, 3)])) == ["Troth/*.strain"], "and groans at 85%")
	h = ends(true)
	check(events(h) == ["Troth/*.snap"] and h[0][3] == Sfx.ULTIMATE, "a snap between others is heard")
	check(ends(false).is_empty(), "a thread that ran out ends in silence")
	game.bodies[3].position.x = 2.0

	# On us.
	h = frames([thread(1, 3)])
	check(events(h) == ["Troth/*.tie", "Troth/*.tie"] and h.all(func(v): return v[2] == "Own" and v[3] == Sfx.VITAL), "a thread on us is ours to hear")
	h = frames([thread(1, 3, {"haul_in": 0.5})])
	check(events(h) == ["Troth/*.haul"] and h[0][2] == "Warning", "an enemy's haul on us is a warning")
	h = ends(false)
	check(events(h) == ["Troth/*.pull"] and h[0][2] == "Own", "and then its pull")
	frames([thread(1, 9, {"kind": "friend", "action": "w", "ours": true})])
	h = frames([thread(1, 9, {"kind": "friend", "action": "w", "ours": true, "haul_in": 0.5})])
	check(events(h) == ["Troth/*.haul"] and h[0][2] == "Own", "a friend's haul is none")
	h = ends(true)
	check(events(h) == ["Troth/*.snap"] and h[0][2] == "Own", "a snap on us is ours")
	h = frames([thread(2, 3, {"ours": true, "owner": 1})])
	check(h.size() == 2 and h.all(func(v): return v[2] == "Own"), "so is every thread we tied")
	h = ends(true)
	check(events(h) == ["Troth/*.snap"] and h[0][2] == "Own", "and its snap")

	# In the ground.
	check(events(frames([thread(0, 0, {"at": Vector2(300, 0)})])) == ["Troth/*.nail"], "a spindle in the ground knocks")
	h = frames([thread(2, 0, {"at": Vector2(300, 0)})])
	check(events(h) == ["Troth/*.nail", "Troth/*.tie"] and h[0][1] == 3.0 and h[1][1] == 1.0, "one nailed: the knock at the nail, the note at him")
	ends(false)

	# The Banns: a knot, then five people; a haul of all her threads is one sound, and ours if one is on us.
	var knot := thread(0, 0, {"id": 20, "kind": "knot", "action": "r", "at": Vector2(200, 0), "knot": 20, "on_us": false})
	check(events(frames([knot])) == ["Troth/*.nail"], "the knot drops")
	var web := [knot]
	for i in 5:
		web.append(thread(i + 1, 0, {"id": 21 + i, "kind": "spoke", "action": "r", "at": Vector2(200, 0), "knot": 20}))
	h = frames(web)
	check(events(h).count("Troth/*.tie") == 5 and h[4][4] - h[0][4] > 0.2, "a note for each of five, one after another")
	var pulled := web.map(func(t): return t.merged({"haul_in": 0.5}, true)) + [thread(3, 4, {"haul_in": 0.5})]
	h = frames(pulled)
	check(events(h).count("Troth/*.haul") == 1 and h.filter(func(v): return v[0] == "Troth/*.haul")[0][2] == "Warning", "all her threads hauled are one warning")
	h = ends(false, [7, 20, 21, 22, 23, 24, 25])
	check(events(h) == ["Troth/*.pull"], "and one pull")

	# Shared hurt: the two ends again, softly and not with every blow.
	frames([thread(2, 3)])
	game.sfx.heard = []
	var where := func(id: int): return game.bodies[id].position
	ts._t += 5.0
	ts.passed({"target": 3}, where)
	h = game.sfx.heard + frames([thread(2, 3)])
	check(events(h) == ["Troth/*.tie", "Troth/*.tie"] and h[0][1] == 1.0 and h[1][1] == 2.0, "hurt that comes along a thread sounds at both ends")
	game.sfx.heard = []
	ts.passed({"target": 3}, where)
	check(game.sfx.heard.is_empty(), "but not with every blow")
	ts._t += 5.0
	frames([thread(2, 3, {"kind": "friend"})])
	game.sfx.heard = []
	ts.passed({"target": 3}, where)
	check(game.sfx.heard.is_empty() and ts._due.is_empty(), "nor for friends who aren't us")
	# One end out of sight: only the one we see.
	ends(false)
	game.bodies[3].visible = false
	h = frames([thread(2, 3)])
	check(h.size() == 1 and h[0][1] == 1.0, "an end out of sight is silent")

	print("threads' sounds: %d failures" % fails)
	for p in game.sfx.get_children():
		if p.has_method("stop"):
			p.stop()
	for i in 30:
		await process_frame
	quit(1 if fails > 0 else 0)
