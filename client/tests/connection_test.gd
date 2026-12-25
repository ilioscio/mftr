extends SceneTree
## A first match, and a server gone silent (13 §4), with the match server built beside the game:
## godot --headless --path client --script res://tests/connection_test.gd -- --no-update-check
## The forge cache starts empty, so this takes a minute.

const CACHE := "forged_test"
const PORT := 41079                     # (its key stays between runs, as we remember it)

var fails := 0


func check(ok: bool, what: String) -> void:
	if not ok:
		fails += 1
		print("FAIL  ", what)


func _init() -> void:
	_run.call_deferred()


## Waits until `done` holds, at most `seconds`; the longest frame meanwhile, in ms, or -1.
func _until(done: Callable, seconds: float) -> int:
	var start := Time.get_ticks_msec()
	var last := start
	var worst := 0
	while not done.call():
		if Time.get_ticks_msec() - start > seconds * 1000.0:
			return -1
		await process_frame
		worst = maxi(worst, Time.get_ticks_msec() - last)
		last = Time.get_ticks_msec()
	return worst


func _phase() -> String:
	return current_scene.client.phase() if current_scene != null and "client" in current_scene and current_scene.client != null else ""


func _wipe(dir: String) -> void:
	for f in DirAccess.get_files_at(dir) if DirAccess.dir_exists_absolute(dir) else PackedStringArray():
		DirAccess.remove_absolute(dir.path_join(f))


func _run() -> void:
	var Main: GDScript = load("res://scripts/main.gd")
	var Lifeline: GDScript = load("res://scripts/lifeline.gd")
	var Solo: GDScript = load("res://scripts/solo.gd")
	Main._back_to_menu = true
	Main.forge_cache = CACHE
	Main.servers_path = "user://servers_test.cfg"
	var cache := OS.get_user_data_dir().path_join(CACHE)
	_wipe(cache)
	change_scene_to_file("res://scenes/main.tscn")
	await _until(func(): return current_scene != null and current_scene.menu_panel != null, 20.0)

	# A match started at once, with nothing forged: it waits, then keeps answering.
	var main = current_scene
	main.solo.mode = "aram"
	main.solo.map = ""
	main.solo.champion = "Rook"
	check(not main._model_ready("Rook"), "nothing is built yet")
	# Whoever is looked at goes to the head of the line.
	main.menu_panel._show_on_stage("Shade")
	check(await _until(func(): return main._model_ready("Shade"), 120.0) >= 0, "the champion looked at is built")
	check(Array(main.roster).any(func(n): return not main._model_ready(n)), "before the rest")
	main._start_solo()
	# (On a slow start of the server they may all be built by then: nothing is left to wait for.)
	var waits := func(): return main._forge_wait != null and main._forge_wait.get_child(0).visible
	var built := func(): return Array(main.roster).all(func(n): return main._model_ready(n))
	await _until(func(): return waits.call() or _phase() in ["joining", "playing"], 60.0)
	if waits.call():
		var screen = main._forge_wait.get_child(0)
		check(_phase() == "lobby" and screen._names[0] == "Rook" and "Still to come" in screen._left.text, "connected, ours first, saying who is left (%s)" % screen._left.text)
	else:
		check(built.call(), "a match waits for its champions")
		print("all were built before the match was there: the wait wasn't seen")
	var ours := -1
	var silent := 0.0
	var began := Time.get_ticks_msec()
	while _phase() == "lobby" and Time.get_ticks_msec() - began < 120000:
		silent = maxf(silent, main.client.silent_for())
		if ours < 0 and main._model_ready("Rook"):
			ours = Time.get_ticks_msec() - began
		await process_frame
	check(silent < 1.5, "and the server hears from us all along (%.1f s at most)" % silent)
	# Built early, it may be there before we looked even once.
	check(ours >= 0 or main._model_ready("Rook"), "our champion is there when the match starts")
	check(await _until(func(): return _phase() == "playing", 20.0) >= 0, "the match starts")
	check(await _until(func(): return main.loading_panel == null, 60.0) >= 0, "and is shown")
	check(main._model_ready("Rook"), "with our champion as itself")
	await _until(func(): return main._stand_ins.is_empty(), 60.0)
	var start := Time.get_ticks_msec()
	var worst: int = await _until(func(): return Time.get_ticks_msec() - start > 13000, 60.0)
	print("the longest frame of the match's first 13 s: %d ms" % worst)
	check(worst < 6000, "the game keeps answering (%d ms)" % worst)
	check(main.client.silent_for() < 1.0 and not main.lifeline.shown(), "and the server is still there")

	# A champion not built here yet: a stand-in, no tables kept, then its own model.
	var who: String = MftrModel.load_champion_file(ProjectSettings.globalize_path("res://../art/champions/examples/stormwarden.champion.ron"))
	var before := Time.get_ticks_msec()
	var body: Node3D = main._make_champion(Color.RED, who)
	main.add_child(body)
	check(Time.get_ticks_msec() - before < 1000, "a champion that isn't built yet holds nobody up")
	check(main._stand_ins.size() == 1, "and has a stand-in")
	main._vfx_table(who)
	main._sfx_table(who)
	check(not main._vfx_tables.has(who) and not main._sfx_tables.has(who), "whose tables aren't kept")
	var stand_in: Node3D = body.get_meta("rig").model
	check(await _until(func(): return main._stand_ins.is_empty(), 60.0) >= 0, "the forge finishes")
	check(body.get_meta("rig").model != stand_in and main._model_for(who) != main.champion_model, "and its own model takes its place")
	body.queue_free()

	# We freeze for longer than the server waits: it lets us go, and we get our champion back.
	var unit: int = main.client.own_unit_id()
	OS.delay_msec(12000)
	check(await _until(func(): return main.lifeline.shown(), 8.0) >= 0, "the player is told")
	var old := main.get_instance_id()
	main = null
	check(await _until(func(): return _phase() == "playing" and current_scene.get_instance_id() != old, 40.0) >= 0, "and is back in the match")
	check(current_scene.client.own_unit_id() == unit, "as the same champion")
	current_scene._leave()
	await _until(func(): return current_scene != null and current_scene.get("menu_panel") != null, 20.0)

	# A server that stops for good: the player is told, then home, with why.
	var pid := OS.create_process(Solo.program(), ["--bind", "127.0.0.1:%d" % PORT, "--modes", "aram-coop", "--key", OS.get_user_data_dir().path_join("connection_test.key")])
	main = current_scene
	main._connect("127.0.0.1:%d" % PORT)
	check(await _until(func(): return _phase() == "lobby", 20.0) >= 0, "on a server (%s, %s)" % [_phase(), main.client.last_error()])
	Lifeline.give_up_s = 6.0
	OS.kill(pid)
	check(await _until(func(): return main.lifeline.shown(), 8.0) >= 0, "a server that stopped: the player is told")
	check(await _until(func(): return not Lifeline.again.is_empty(), 10.0) >= 0, "it's tried again")
	check(await _until(func(): return Lifeline.again.is_empty() and current_scene != null and current_scene.get("menu_panel") != null, 30.0) >= 0, "then home")
	await create_timer(1.5).timeout          # still there once the page has settled
	check(current_scene.menu_panel.page == "join", "on the Join page")
	check(current_scene.menu_panel._now.find_children("*", "Label", true, false).any(func(l): return "was lost" in l.text), "with why")
	_wipe(cache)
	DirAccess.remove_absolute(ProjectSettings.globalize_path(Main.servers_path))
	print("connection: %d failures" % fails)
	quit(1 if fails > 0 else 0)
