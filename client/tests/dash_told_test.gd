extends SceneTree
## Whose dash a moving body is told as (dash_told.gd): a dash of its own starts and lands, being
## thrown or dragged is no dash, a blow's kick keeps its own name.
## Needs no server: godot --headless --path client --script res://tests/dash_told_test.gd

const DashTold := preload("res://scripts/dash_told.gd")

var fails := 0


func check(name: String, got: Variant, want: Variant) -> void:
	var ok: bool = got == want
	fails += 0 if ok else 1
	print("%s  %s%s" % ["PASS" if ok else "FAIL", name, "" if ok else " (%s, not %s)" % [got, want]])


func _init() -> void:
	var body := Node3D.new()
	var kick := [""]
	var turn := func(dashing: bool, own: bool, ends := 0) -> Array:
		return DashTold.turns(body, dashing, own, ends, func() -> String: return "e", func() -> String: return kick[0])

	check("standing still says nothing", turn.call(false, false), [])
	check("a dash starts", turn.call(true, true), [["e", "start"]])
	check("once", turn.call(true, true), [])
	check("and lands", turn.call(false, false), [["e", "land"]])

	body.set_meta("dash_slot", 2)
	check("hooked: not their dash", turn.call(true, false), [])
	check("nor its clip", int(body.get_meta("dash_slot")), -1)
	check("and no landing", turn.call(false, false), [])

	body.set_meta("dash_slot", 0)
	body.set_meta("dash_says", "q2")
	check("a later stage's dash has its own name", turn.call(true, true), [["q2", "start"]])
	check("caught in the middle of it", turn.call(true, false), [])
	check("its trail ends there", String(body.get_meta("dash_told")), "")
	check("it never lands", turn.call(false, false), [])

	check("dragged first", turn.call(true, false), [])
	body.set_meta("dash_slot", 2)
	check("then a dash of their own", turn.call(true, true), [["e", "start"]])
	check("which lands", turn.call(false, false), [["e", "land"]])

	DashTold.cast(body, 5000)
	check("a dash over before it was seen", turn.call(false, false), [["e", "start"], ["e", "land"]])
	check("told once", turn.call(false, false), [])
	check("the next one, seen", turn.call(true, true, 9000), [["e", "start"]])
	DashTold.cast(body, 9010)
	check("its cast, confirmed under way", turn.call(true, true, 9010), [])
	check("lands", turn.call(false, false), [["e", "land"]])
	DashTold.cast(body, 9010)
	check("its cast, confirmed after it landed", turn.call(false, false), [])
	DashTold.cast(body, 20000)
	check("over, and hooked already", turn.call(true, false), [["e", "start"], ["e", "land"]])
	turn.call(false, false)
	turn.call(true, true, 30000)
	check("a hop straight into the next", turn.call(true, true, 30600), [["e", "land"], ["e", "start"]])
	turn.call(false, false)

	kick[0] = "r"
	check("thrown back by their own blow", turn.call(true, false), [["r", "kicked"]])
	check("comes down as that blow", turn.call(false, false), [["r", "land"]])

	body.free()
	print("dash told: %d failures" % fails)
	quit(1 if fails > 0 else 0)
