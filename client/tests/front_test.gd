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


func _texts(at: Node) -> Array:
	return at.find_children("*", "Control", true, false).filter(func(c): return c.is_visible_in_tree() and (c is Button or c is Label)).map(func(c): return c.text)


func _run() -> void:
	load("res://scripts/main.gd")._back_to_menu = true  # the menu, whatever the arguments
	change_scene_to_file("res://scenes/main.tscn")
	while current_scene == null or current_scene.menu_panel == null:
		await process_frame
	var main := current_scene
	var front: Control = main.menu_panel
	main._last_match = {"won": true, "title": "VICTORY", "rows": [], "items": {}, "what": "ARAM", "seconds": 754.0, "champion": main.roster[0]}
	while not get_nodes_in_group("forge_screen").is_empty():
		await process_frame                  # a first run: the champions are being made
	await _frames(3)
	check(front.page == "home", "the game opens on home")
	check(root.gui_get_focus_owner() != null and root.gui_get_focus_owner().get_meta("name", "") == "PLAY", "home starts on Play")
	check(not _texts(front).any(func(t): return "Blind" in t or "editor" in t or "creator" in t), "no tools on home")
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
				if not b.is_visible_in_tree() or b.get_parent().get_parent() is ScrollContainer:
					continue
				var r := front.get_global_transform().affine_inverse() * b.get_global_rect()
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
	main._open_map_editor()
	await _frames(3)
	check(main.menu_panel == null, "the map editor takes the menu's place")
	get_first_node_in_group("editors")._close()
	await _frames(3)
	check(main.menu_panel != null and main.menu_panel.page == "workshop", "and closes back to the workshop")
	print("front: %d failures" % fails)
	quit(1 if fails > 0 else 0)
