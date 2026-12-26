extends SceneTree
## The map editor's tools, run headless against the real editor and MftrMaps (12):
##   godot --headless --path client --script res://tests/map_editor_test.gd
## Prints PASS/FAIL per check and exits 1 on any failure.
var fails := 0
func check(ok: bool, what: String) -> void:
	print(("PASS  " if ok else "FAIL  ") + what)
	if not ok:
		fails += 1
func _init() -> void:
	root.size = Vector2i(1600, 900)
	var ed: Control = load("res://scripts/map_editor.gd").new()
	root.add_child(ed)
	ed.set_anchors_preset(Control.PRESET_TOP_LEFT)
	ed.size = Vector2(1600, 900)
	await process_frame
	await process_frame
	await process_frame
	print("canvas size ", ed.canvas.size)
	ed._new_map()
	check(ed.spec.lane.size() == 0, "new map is empty")
	var S: float = ed.spec.size
	ed._set_tool("lane")
	ed._press(Vector2(2000, S - 2000), false, false)
	ed._press(Vector2(7000, 7300), false, false)
	ed._finish_line()
	check(ed.spec.lane.size() == 1, "a lane is drawn")
	var last: Vector2 = ed.spec.lane[0].points[1]
	check(absf(last.x - last.y) < 1.0, "the lane's end snaps onto the river line")
	ed._set_tool("camp")
	ed.camp_kind = "brute"
	ed._press(Vector2(9000, 5000), false, false)
	var cp: Vector2 = ed.spec.camps[0].pos
	check(cp == Vector2(S - 9000, S - 5000), "a camp on red's half is turned onto blue's")
	ed._set_tool("objective")
	ed._press(Vector2(4000, 3500), false, false)
	check(ed.spec.objectives.size() == 2 and ed.spec.objectives[1] == Vector2(S, S) - Vector2(4000, 3500), "an objective comes with its twin")
	ed._rebuild_now()
	check(ed.built.get("ok", false), "the map builds")
	var turret := Vector2.ZERO
	for st in ed.built.structures:
		if st.team == "blue" and int(st.tier) == 1:
			turret = st.pos
	ed._set_tool("select")
	ed._press(turret, false, false)
	check(ed.selected.get("what", "") == "structure", "a turret is picked")
	ed._drag_to(Vector2(3000, S - 3000))
	ed.dragging = false
	check(ed.spec.structures.size() == 1 and int(ed.spec.structures[0].tier) == 1, "dragging a turret records its spot")
	ed._press(ed.spec.camps[0].pos, false, false)
	ed._delete_selected(false)
	check(ed.spec.camps.size() == 0, "Delete removes the camp")
	ed._undo()
	check(ed.spec.camps.size() == 1, "Ctrl+Z brings it back")
	var text: String = ed.to_text()
	var back: Dictionary = MftrMaps.parse(text)
	check(back.ok and back.lane.size() == 1 and back.camps.size() == 1 and back.objectives.size() == 2 and back.structures.size() == 1, "the text reads back")
	var probs: PackedStringArray = MftrMaps.problems(text)
	check(probs.size() > 0, "a half-made map has problems: %s" % " | ".join(probs))
	ed._open_text(MftrMaps.crossroads(), "")
	check(MftrMaps.problems(ed.to_text()).is_empty(), "Crossroads opens without problems and writes back the same")
	# Load default map: every built-in map opens without problems.
	var opened := 0
	for m in ed.DEFAULT_MAPS:
		ed.open_map(m[0])
		if ed.spec.name == m[1] and MftrMaps.problems(ed.to_text()).is_empty():
			opened += 1
	check(opened == ed.DEFAULT_MAPS.size(), "every default map loads from the dropdown (%d of %d)" % [opened, ed.DEFAULT_MAPS.size()])
	# ARAM maps (12 §1): The Bridge opens as one, relics and rocks round-trip.
	ed._open_text(MftrMaps.bridge(), "")
	check(ed.spec.kind == "aram" and ed.spec.relics.size() == 2 and ed.spec.rocks.size() == 2 and ed.spec.grass.size() == 6, "The Bridge opens as an ARAM map with its relics, rocks and brush")
	check(MftrMaps.problems(ed.to_text()).is_empty(), "The Bridge writes back without problems")
	check(ed.built.has("base_court") and ed.built.relics.size() == 4 and float(ed.built.fountain_radius) == 600.0, "its base court, four relics and small fountains are drawn")
	check(ed.tool_buttons.camp.disabled and not ed.tool_buttons.relic.disabled, "ARAM maps have no camp tool but a relic tool")
	var B: float = ed.spec.size
	ed._set_tool("relic")
	ed._press(Vector2(B - 4000, B - 6000), false, false)
	check(ed.spec.relics.size() == 3 and ed.spec.relics[2] == Vector2(4000, 6000), "a relic on red's half is turned onto blue's")
	ed._set_tool("rock")
	ed._press(Vector2(4200, 5800), false, false)
	ed._rebuild_now()
	var back2: Dictionary = MftrMaps.parse(ed.to_text())
	check(back2.ok and back2.kind == "aram" and back2.relics.size() == 3 and back2.rocks.size() == 3, "relics and rocks read back")
	ed._new_map()
	check(ed.spec.kind == "aram", "a new map keeps the kind")
	ed._set_kind("classic")
	check(ed.spec.kind == "classic" and float(ed.spec.size) in Array(MftrMaps.sizes("classic")) and not ed.tool_buttons.camp.disabled and ed.tool_buttons.relic.disabled, "switching to Classic picks a Classic size and its tools")
	# From nothing to a match: what's next is said, and Play it saves and plays.
	ed.ask_start(false)
	check(ed._start != null, "a new map begins with what to start from")
	for b in ed._start.find_children("*", "Button", true, false):
		if b.text == "An empty one-lane map":
			b.pressed.emit()
	check(ed._start == null and ed.spec.kind == "aram" and ed.spec.lane.is_empty() and "Press Lane" in ed.next_label.text and ed.play_button.disabled, "an empty one says to draw a lane")
	var A: float = ed.spec.size
	ed._set_tool("lane")
	for f in [0.14, 0.3, 0.4]:
		ed._press(Vector2(f, 1.0 - f) * A, false, false)
	check("right-click" in ed.next_label.text, "and how to finish it")
	ed._undo()
	check(ed.drawing.size() == 2, "Undo takes the line's last point back")
	ed._press(Vector2(0.5, 0.5) * A, false, false)
	ed._finish_line()
	ed._rebuild_now()
	check(ed.problems.is_empty() and not ed.play_button.disabled and "Play it" in ed.next_label.text, "one line, and it can be played: %s" % " | ".join(ed.problems))
	ed.dirty = false
	ed._set_tool("select")
	ed._press(Vector2(0.3, 0.7) * A, false, false)
	var still: String = ed.to_text()
	check(not ed.dirty, "picking something up changes nothing")
	ed._drag_to(Vector2(0.3, 0.68) * A)
	var moved: String = ed.to_text()
	check(ed.dirty and moved != still, "moving it does")
	ed._undo()
	check(ed.to_text() == still, "and is undone")
	ed._redo()
	check(ed.to_text() == moved and ed.future.is_empty(), "and redone")
	ed._undo()
	ed._set_tool("rock")
	ed._press(Vector2(0.3, 0.7) * A, false, false)
	ed._redo()
	check(ed.spec.rocks.size() == 1 and ed.spec.structures.is_empty(), "something new: there's nothing to redo any more")
	while not ed.history.is_empty():
		ed._undo()
	check(ed.spec.lane.is_empty() and not ed.dirty, "all of it undone: nothing's unsaved")
	while not ed.future.is_empty():
		ed._redo()
	check(ed.spec.lane.size() == 1 and ed.spec.rocks.size() == 1 and ed.dirty, "and all of it back")
	ed._undo()
	# Esc: the line under way first, then what's picked, then out, which asks.
	ed._set_tool("jungle")
	ed._press(Vector2(0.2, 0.6) * A, false, false)
	ed._escape()
	check(ed.drawing.is_empty() and ed.find_children("*", "ConfirmationDialog", true, false).is_empty(), "Esc drops the line under way")
	ed._escape()
	var leaving: Array = ed.find_children("*", "ConfirmationDialog", true, false)
	check(leaving.size() == 1, "Esc again asks as Close does")
	leaving[0].canceled.emit()
	await process_frame
	ed.ask_start(true)
	ed._escape()
	check(ed._start == null and not ed.is_queued_for_deletion(), "Esc closes the new map's question")
	# Ground on its own is shown, until it's joined.
	ed._set_tool("clearing")
	var alone := Vector2(0.15, 0.4) * A
	ed._press(alone, false, false)
	ed._rebuild_now()
	var red := func(p: Vector2) -> bool: return Array(ed.built.cut_off).any(func(r): return Rect2(r.x, r.y, r.z, r.w).has_point(p))
	check(red.call(alone) and red.call(Vector2(A, A) - alone) and not red.call(Vector2(0.3, 0.7) * A) and "marked red" in ed.next_label.text, "a clearing on its own is marked, on both halves, and nothing else")
	ed._set_tool("jungle")
	ed._press(alone, false, false)
	ed._press(Vector2(0.3, 0.7) * A, false, false)
	ed._finish_line()
	ed._rebuild_now()
	check(ed.built.cut_off.is_empty() and ed.problems.is_empty(), "a path to it, and it's fine: %s" % " | ".join(ed.problems))
	# A tool's help is for this kind of map.
	ed._set_tool("lane")
	var for_aram: String = ed.help_label.text
	ed._set_kind("classic")
	check(for_aram.length() < 120 and ed.help_label.text != for_aram and "five lanes" in ed.help_label.text and not "five lanes" in for_aram, "the Lane tool's help is for the map's kind")
	ed._set_kind("aram")
	# Saving: with the player's maps, under a name of its own.
	ed.open_map("bridge")
	ed._save()
	var first: String = ed.file_path
	check(ed.spec.name == "My Bridge", "one of the game's maps is saved as the player's own (%s)" % ed.spec.name)
	check(first.get_base_dir() == ed._maps_dir() and FileAccess.file_exists(first), "in the folder the play page reads")
	ed.open_map("bridge")
	ed._save()
	check(ed.file_path != first and FileAccess.file_exists(ed.file_path), "a second one doesn't replace the first")
	check(ed.spec.name == "My Bridge 2", "and has a name of its own (%s)" % ed.spec.name)
	ed._new_map("aram")
	var plain: String = ed.spec.name
	ed._save()
	var third: String = ed.file_path
	ed._new_map("aram")
	check(ed.spec.name != plain and ed.spec.name.begins_with("Untitled"), "a new map isn't called what another is (%s, %s)" % [plain, ed.spec.name])
	DirAccess.remove_absolute(third)
	ed.open_map("bridge")
	ed._save()
	DirAccess.remove_absolute(first)
	DirAccess.remove_absolute(first.replace("my_bridge", "my_bridge_2"))
	DirAccess.remove_absolute(ed.file_path)
	# Leaving with something unsaved asks, and goes on only when told to.
	var went := [0]
	ed.dirty = false
	ed._leaving_it(func(): went[0] += 1)
	check(went[0] == 1, "nothing unsaved: nothing is asked")
	ed.dirty = true
	ed._leaving_it(func(): went[0] += 1)
	var asked: ConfirmationDialog = ed.find_children("*", "ConfirmationDialog", true, false).back()
	check(went[0] == 1 and asked != null, "unsaved: it asks")
	asked.canceled.emit()
	await process_frame
	check(went[0] == 1 and ed.dirty, "keep editing: nothing happens")
	ed._leaving_it(func(): went[0] += 1)
	ed.find_children("*", "ConfirmationDialog", true, false).back().custom_action.emit("drop")
	check(went[0] == 2, "don't save: on it goes")
	print("FAILS: %d" % fails)
	quit(1 if fails > 0 else 0)
