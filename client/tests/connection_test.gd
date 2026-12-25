extends SceneTree
## A first match, and a server gone silent (13 §4), with the match server built beside the game:
## godot --headless --path client --script res://tests/connection_test.gd -- --no-update-check
## The forge cache starts empty, so this takes a minute.

## Only a hang takes this long (s): a busy machine is slow, not wrong. What's awaited is what
## happens, never a time.
const HANG := 180.0
## Without a word from us for this long, the server lets us go (s).
const SERVER_WAITS := 10.0

# Our own, so that two copies can run side by side.
var mine := "connection_test_%d" % OS.get_process_id()
var fails := 0


func check(ok: bool, what: String) -> void:
	if not ok:
		fails += 1
		print("FAIL  ", what)


func _init() -> void:
	_run.call_deferred()


## A port nobody has now.
static func _free_port() -> int:
	var p := PacketPeerUDP.new()
	p.bind(0, "127.0.0.1")
	var n := p.get_local_port()
	p.close()
	return n


## Waits until `done` holds; the longest frame meanwhile, in ms, or -1 if it never does.
func _until(done: Callable) -> int:
	var start := Time.get_ticks_msec()
	var last := start
	var worst := 0
	while not done.call():
		if Time.get_ticks_msec() - start > HANG * 1000.0:
			return -1
		await process_frame
		worst = maxi(worst, Time.get_ticks_msec() - last)
		last = Time.get_ticks_msec()
	return worst


func _phase() -> String:
	return current_scene.client.phase() if current_scene != null and "client" in current_scene and current_scene.client != null else ""


## Whether the player is being told that the server is silent. A slow frame goes straight from
## hearing it to trying again, in a fresh scene that says so on its first.
func _told(Lifeline: GDScript) -> bool:
	return not Lifeline.again.is_empty() or (current_scene != null and current_scene.get("lifeline") != null and current_scene.lifeline.shown())


## In the match, and not on the way back into it.
func _in_match(Lifeline: GDScript) -> bool:
	return Lifeline.again.is_empty() and _phase() == "playing"


func _wipe(dir: String) -> void:
	for f in DirAccess.get_files_at(dir) if DirAccess.dir_exists_absolute(dir) else PackedStringArray():
		DirAccess.remove_absolute(dir.path_join(f))


func _run() -> void:
	var Main: GDScript = load("res://scripts/main.gd")
	var Lifeline: GDScript = load("res://scripts/lifeline.gd")
	var Solo: GDScript = load("res://scripts/solo.gd")
	Main._back_to_menu = true
	Main.forge_cache = mine
	Main.servers_path = "user://%s.cfg" % mine
	var cache := OS.get_user_data_dir().path_join(mine)
	_wipe(cache)
	change_scene_to_file("res://scenes/main.tscn")
	await _until(func(): return current_scene != null and current_scene.menu_panel != null)

	# A match started at once, with nothing forged: it waits, then keeps answering.
	var main = current_scene
	main.solo.mode = "aram"
	main.solo.map = ""
	main.solo.champion = "Rook"
	# Whoever is looked at goes to the head of the line.
	main.menu_panel._show_on_stage("Shade")
	check(await _until(func(): return main._model_ready("Shade")) >= 0, "the champion looked at is built")
	if Array(main.roster).all(main._model_ready):
		print("all were built when we looked: whether the one looked at came first wasn't seen")
	main._start_solo()
	# (On a slow start of the server they may all be built by then: nothing is left to wait for.)
	var waits := func(): return main._forge_wait != null and main._forge_wait.get_child(0).visible
	var built := func(): return Array(main.roster).all(func(n): return main._model_ready(n))
	await _until(func(): return waits.call() or _phase() in ["joining", "playing"])
	if waits.call():
		var screen = main._forge_wait.get_child(0)
		check(_phase() == "lobby" and screen._names[0] == "Rook" and "Still to come" in screen._left.text, "connected, ours first, saying who is left (%s)" % screen._left.text)
	else:
		check(built.call(), "a match waits for its champions")
		print("all were built before the match was there: the wait wasn't seen")
	var silent := 0.0
	var began := Time.get_ticks_msec()
	while _phase() == "lobby" and Time.get_ticks_msec() - began < HANG * 1000.0:
		silent = maxf(silent, current_scene.client.silent_for())
		await process_frame
	print("the longest the server was silent meanwhile: %.1f s" % silent)
	check(await _until(_in_match.bind(Lifeline)) >= 0, "the match starts")
	check(current_scene._model_ready("Rook"), "with our champion as itself")
	# The match is built in a frame or two: on a machine busy enough, long ones.
	var shown := func(): return _in_match(Lifeline) and current_scene._map_built and current_scene.own_body != null \
		and current_scene.loading_panel == null and current_scene._stand_ins.is_empty()
	var built_in: int = await _until(shown)
	print("the longest frame while it was built: %d ms" % built_in)
	check(built_in >= 0, "and is shown")
	var seat: int = current_scene.client.own_unit_id()
	main = current_scene
	var start := Time.get_ticks_msec()
	var worst: int = await _until(func(): return Time.get_ticks_msec() - start > 13000)
	print("the longest frame of its first 13 s: %d ms" % worst)
	check(worst < SERVER_WAITS * 1000.0, "the game keeps answering (%d ms)" % worst)
	# Our champion's still ours. (A machine so busy that the server says nothing for 5 s has us
	# connect again: that's as it should be.)
	check(await _until(_in_match.bind(Lifeline)) >= 0 and current_scene.client.own_unit_id() == seat, "and we're in the match")
	if not is_instance_valid(main):
		print("the server went silent for a while: connected again")
	main = current_scene

	# A champion not built here yet: a stand-in, no tables kept, then its own model.
	var who: String = MftrModel.load_champion_file(ProjectSettings.globalize_path("res://../art/champions/examples/stormwarden.champion.ron"))
	var body: Node3D = main._make_champion(Color.RED, who)
	main.add_child(body)
	check(main._stand_ins.size() == 1, "a champion that isn't built yet holds nobody up: it has a stand-in")
	main._vfx_table(who)
	main._sfx_table(who)
	if main._model_ready(who):
		print("it was built before its tables were asked for: that they aren't kept wasn't seen")
	else:
		check(not main._vfx_tables.has(who) and not main._sfx_tables.has(who), "whose tables aren't kept")
	var stand_in: Node3D = body.get_meta("rig").model
	check(await _until(func(): return main._stand_ins.is_empty()) >= 0, "the forge finishes")
	check(body.get_meta("rig").model != stand_in and main._model_for(who) != main.champion_model, "and its own model takes its place")
	body.queue_free()

	# We freeze for longer than the server waits: it lets us go, and we get our champion back.
	var unit: int = main.client.own_unit_id()
	OS.delay_msec(12000)
	check(await _until(func(): return _told(Lifeline)) >= 0, "the player is told")
	var old := main.get_instance_id()
	main = null
	check(await _until(func(): return _phase() == "playing" and current_scene.get_instance_id() != old) >= 0, "and is back in the match")
	check(current_scene.client.own_unit_id() == unit, "as the same champion")
	current_scene._leave()
	await _until(func(): return current_scene != null and current_scene.get("menu_panel") != null)

	# A server that stops for good: the player is told, then home, with why.
	var key := OS.get_user_data_dir().path_join(mine + ".key")
	var said := []
	OS.execute(Solo.program(), ["--key", key, "--fingerprint"], said)
	var address := "127.0.0.1:%d" % _free_port()
	var pid := OS.create_process(Solo.program(), ["--bind", address, "--modes", "aram-coop", "--key", key])
	main = current_scene
	# With its key: another run's server may have had this port, and we'd remember that one's.
	main._connect("%s#%s" % [address, String(said[0]).strip_edges()])
	check(await _until(func(): return _phase() == "lobby") >= 0, "on a server (%s, %s)" % [_phase(), main.client.last_error()])
	Lifeline.give_up_s = 6.0
	OS.kill(pid)
	check(await _until(func(): return _told(Lifeline)) >= 0, "a server that stopped: the player is told")
	check(await _until(func(): return not Lifeline.again.is_empty()) >= 0, "it's tried again")
	check(await _until(func(): return Lifeline.again.is_empty() and current_scene != null and current_scene.get("menu_panel") != null) >= 0, "then home")
	await create_timer(1.5).timeout          # still there once the page has settled
	check(current_scene.menu_panel.page == "join", "on the Join page")
	check(current_scene.menu_panel._now.find_children("*", "Label", true, false).any(func(l): return "was lost" in l.text), "with why")
	_wipe(cache)
	DirAccess.remove_absolute(cache)
	DirAccess.remove_absolute(key)
	DirAccess.remove_absolute(ProjectSettings.globalize_path(Main.servers_path))
	print("connection: %d failures" % fails)
	quit(1 if fails > 0 else 0)
