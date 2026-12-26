extends SceneTree
## The front end (27) without a window: every page opens, fits the smallest and the odd windows,
## starts with something focused, and Esc leads back home:
## godot --headless --path client --script res://tests/front_test.gd -- --no-update-check
const Front := preload("res://scripts/front.gd")
const SIZES := [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(2560, 1080), Vector2i(1024, 768)]
var fails := 0


func check(ok: bool, what: String) -> void:
	if not ok:
		print("FAIL  " + what)
		fails += 1


func _init() -> void:
	_run.call_deferred()


func _frames(n: int) -> void:
	for i in n:
		await process_frame


func _esc() -> void:
	var e := InputEventKey.new()
	e.keycode = KEY_ESCAPE
	e.pressed = true
	root.push_input(e)


func _scrolls(c: Control) -> Array:
	var out := []
	var up := c.get_parent()
	while up is Control:
		if up is ScrollContainer:
			out.append(up)
		up = up.get_parent()
	return out


func _texts(at: Node) -> Array:
	return at.find_children("*", "Control", true, false).filter(func(c): return c.is_visible_in_tree() and (c is Button or c is Label)).map(func(c): return c.text)


func _key(k: Key) -> void:
	var e := InputEventKey.new()
	e.keycode = k
	e.pressed = true
	root.push_input(e)


## The champion catalog (28): everyone has their page, the keys open the abilities, Esc closes
## them first; and a demonstration really plays.
func _catalog(main: Node, front: Control) -> void:
	front.go("champions")
	await _frames(3)
	var page: Control = front._catalog
	for who in main.roster:
		page._pick(who)
		check(page._tiles[who].button_pressed and page._tiles.values().filter(func(b): return b.button_pressed).size() == 1, "%s's tile is the lit one" % who)
		for i in 6:
			page._show(i)
			check(page._body.get_child_count() > 0, "%s's page %d says something" % [who, i])
		check(page._named(5) != "", "%s's ultimate has a name" % who)
		page._show(0)
		var heads: Array = page._body.get_children().filter(func(c): return c is Label).map(func(c): return c.text)
		check(heads.has("IN ARAM, HYPER AND MAYHEM") == (who in ["Bastion", "Shade", "Rook", "Cairn", "Marrow", "Kedge"]), "%s's page tells what one lane changes, if anything" % who)
	page._show(0)
	_key(KEY_W)
	await _frames(2)
	check(page.tab == 3 and page._tabs[3].button_pressed and not page._tabs[0].button_pressed, "W opens W")
	check(front.covers_stage(), "a demonstration covers the stage")
	_esc()
	await _frames(2)
	check(front.page == "champions" and page.tab == 0, "Esc closes the ability first")
	var demo: Node = load("res://scripts/demo.gd").new()
	demo.setup(main)
	root.add_child(demo)
	demo.view.size = Vector2(640, 400)
	root.add_child(demo.view)
	demo.start(PackedStringArray())
	for who in ["Bastion", "Quill"]:
		demo.play(who, 1)
		var until := Time.get_ticks_msec() + 20000
		while Time.get_ticks_msec() < until and (float(demo.on.get("t", 0.0)) < 2.0 or demo.problem != ""):
			await process_frame
		check(demo.problem == "", "the demonstrations start: %s" % demo.problem)
		check(int(demo.on.get("slot", -1)) == 1 and float(demo.on.t) >= 2.0, "%s's plays" % who)
		check(demo._game.remote_info.values().any(func(u): return u.champion == who), "%s is in it" % who)
	demo.view.free()
	demo.free()
	_esc()
	await _frames(3)
	check(front.page == "home", "Esc again: home")


class ScriptErrors extends Logger:
	var count := 0

	func _log_error(_function: String, _file: String, _line: int, _code: String, _rationale: String, _notify: bool, type: int, _traces: Array) -> void:
		if type == ERROR_TYPE_SCRIPT:
			count += 1


func _run() -> void:
	var Main: GDScript = load("res://scripts/main.gd")
	Main._back_to_menu = true  # the menu, whatever the arguments
	# Someone who has played on dozens of servers.
	var many := ConfigFile.new()
	many.set_value("servers", "list", range(40).map(func(i): return {"address": "a-long-name-%d.example.org:7777" % i, "game": "ARAM", "at": 0.0}))
	Main.servers_path = "user://servers_test_%d.cfg" % OS.get_process_id()
	many.save(Main.servers_path)
	change_scene_to_file("res://scenes/main.tscn")
	while current_scene == null or current_scene.menu_panel == null:
		await process_frame
	var main := current_scene
	var front: Control = main.menu_panel
	main._last_match = {"won": true, "title": "VICTORY", "rows": [], "items": {}, "what": "ARAM", "seconds": 754.0, "champion": main.roster[0]}
	while not Array(main.roster).all(main._model_ready):
		await process_frame                  # a first run: the champions are being made
	await _frames(3)
	check(front.page == "home", "the game opens on home")
	check(root.gui_get_focus_owner() != null and root.gui_get_focus_owner().get_meta("name", "") == "PLAY", "home starts on Play")
	check(not _texts(front).any(func(t): return "Blind" in t or "editor" in t or "creator" in t), "no tools on home")
	for w in [[4, 3, false, "You fell on wave 4  ·  3 waves cleared"], [2, 1, false, "You fell on wave 2  ·  1 wave cleared"], [20, 20, true, "20 waves cleared"], [23, 22, true, "22 waves cleared  ·  held out to wave 23"]]:
		var words: String = Front._horde_words({"wave": w[0], "cleared": w[1], "won": w[2], "goal": 20})
		check(words == w[3], "a Horde match's result: %s" % words)
	for size in SIZES:
		root.size = size
		await _frames(2)
		for page in Front.PAGES:
			front._open(page, 0.0)
			await _frames(3)
			var focus := root.gui_get_focus_owner()
			check(focus != null and front.is_ancestor_of(focus), "%s at %s: something is focused" % [page, size])
			var screen := Rect2(Vector2(-1, -1), front.size + Vector2(2, 2))
			for b: Button in front._now.find_children("*", "Button", true, false):
				if not b.is_visible_in_tree():
					continue
				# What's in a list that scrolls is on the screen when the list is.
				var at: Control = b
				for up in _scrolls(b):
					at = up
				var r := front.get_global_transform().affine_inverse() * at.get_global_rect()
				check(screen.encloses(r), "%s at %s: `%s` is on the screen (%s)" % [page, size, b.get_meta("name", b.text), r])
	# In, and back out with Esc, the way it was entered.
	front._open("home", 0.0)
	front.go("join")
	await _frames(3)
	check(not _texts(front._now).any(func(t): return "Blind" in t), "the blind playtest is folded away")
	front.go("host")
	await _frames(3)
	_esc()
	await _frames(3)
	check(front.page == "join", "Esc from hosting: back to joining")
	_esc()
	await _frames(3)
	check(front.page == "home", "Esc again: home")
	_esc()
	await _frames(3)
	check(front.page == "home" and main.menu_panel == front and main.pause_panel == null, "Esc at home does nothing")
	await _catalog(main, front)
	main._open_map_editor()
	await _frames(3)
	check(main.menu_panel == null, "the map editor takes the menu's place")
	get_first_node_in_group("editors")._close()
	await _frames(3)
	check(main.menu_panel != null and main.menu_panel.page == "workshop", "and closes back to the workshop")
	DirAccess.remove_absolute(ProjectSettings.globalize_path(Main.servers_path))
	# A match that starts while the backdrop is still being built: it stops and goes, cleanly.
	var errors := ScriptErrors.new()
	OS.add_logger(errors)
	for frames in [0, 1, 4, 12]:
		var half: Node = load("res://scripts/stage.gd").new()
		root.add_child(half)
		half.setup(main._model_for, main._model_ready, main.CHAMPION_COLORS)
		half.set_quality(false, 100.0, "off", false, false)
		half.load_map(MftrMaps.bridge(), "winter")
		await _frames(frames)
		half.leave()
		var end := Time.get_ticks_msec() + 15000
		while is_instance_valid(half) and Time.get_ticks_msec() < end:
			await process_frame
		check(not is_instance_valid(half), "a backdrop left after %d frames goes" % frames)
	OS.remove_logger(errors)
	check(errors.count == 0, "without a script error (%d)" % errors.count)
	print("front: %d failures" % fails)
	quit(1 if fails > 0 else 0)
