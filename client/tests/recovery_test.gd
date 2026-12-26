extends SceneTree
## Unsaved work in the workshop's editors outlives the game (27): it's kept beside the player's
## files, never over one, offered the next time, and gone once it's saved or let go. Needs no
## server: godot --headless --path client --script res://tests/recovery_test.gd

const Recovery := preload("res://scripts/recovery.gd")
const CHAMPIONS := "user://champions"
const MAPS := "user://maps"

var fails := 0
var checks := 0


func check(ok: bool, what: String) -> void:
	checks += 1
	fails += 0 if ok else 1
	print("%s  %s" % ["PASS" if ok else "FAIL", what])


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	_clean()
	_say_when()
	await _champion()
	await _map()
	_clean()
	print("recovery: %d checks, %s" % [checks, "ok" if fails == 0 else "%d failed" % fails])
	quit(1 if fails > 0 else 0)


func _clean() -> void:
	for where in [CHAMPIONS, MAPS]:
		for r in Recovery.left(where):
			DirAccess.remove_absolute(r.path)


func _say_when() -> void:
	check(Recovery.when(Time.get_date_string_from_system() + "T14:32:09") == "14:32", "today's is told by its time")
	check(Recovery.when("2020-12-24T09:05:00") == "24 Dec, 09:05", "an older one by its day too")


func _creator() -> Control:
	var c: Control = load("res://scripts/creator.gd").new()
	c.setup(ProjectSettings.globalize_path("res://").path_join("../art").simplify_path())
	root.add_child(c)
	return c


func _editor() -> Control:
	var e: Control = load("res://scripts/map_editor.gd").new()
	root.add_child(e)
	return e


## The game stops: nobody closes anything.
func _crash(screen: Control) -> void:
	screen.free()


func _dialog(screen: Control) -> ConfirmationDialog:
	var open := screen.find_children("*", "ConfirmationDialog", true, false).filter(func(d): return not d.is_queued_for_deletion())
	return open[0] if not open.is_empty() else null


## Until what's changed has been kept (or it's clear it won't be).
func _kept() -> void:
	await create_timer(Recovery.EVERY + 1.0).timeout


func _champion() -> void:
	var c := _creator()
	await _kept()
	check(Recovery.left(CHAMPIONS).is_empty(), "nothing changed: nothing's kept")
	c.creator.set_name("Lost One")
	c.creator.randomize(5)
	c._changed(true)
	await _kept()
	var left := Recovery.left(CHAMPIONS)
	check(left.size() == 1 and left[0].name == "Lost One" and left[0].of == "", "a new champion's changes are kept")
	c.creator.set_name("")
	c._changed(false)
	await _kept()
	check(Recovery.left(CHAMPIONS).size() == 1 and Recovery.left(CHAMPIONS)[0].name == "", "over the last ones, without a name too")
	c.creator.set_name("Lost One")
	c._changed(false)
	await _kept()
	var was: String = c.creator.draft()
	left = Recovery.left(CHAMPIONS)
	_crash(c)

	c = _creator()
	c.offer()
	var d := _dialog(c)
	check(d != null and "Lost One" in d.dialog_text and Recovery.when(left[0].at) in d.dialog_text, "the next time it's offered: %s" % (d.dialog_text if d != null else "no"))
	d.canceled.emit()
	await process_frame
	check(Recovery.left(CHAMPIONS).size() == 1 and c.creator.name() != "Lost One", "not now: it stays")
	c.creator.set_name("Another")
	c._changed(false)
	await _kept()
	check(Recovery.left(CHAMPIONS).size() == 2, "and other work isn't kept over it")
	c._undo()
	await process_frame
	check(Recovery.left(CHAMPIONS).size() == 1, "undone to what's saved: nothing to keep")
	c.offer()
	_dialog(c).confirmed.emit()
	await process_frame
	check(c.creator.draft() == was and c.dirty and Recovery.left(CHAMPIONS).size() == 1, "gone on with: all of it, and still unsaved")
	c._save()
	var file: String = c.file_path
	check(FileAccess.file_exists(file) and Recovery.left(CHAMPIONS).is_empty(), "saved: it's gone")

	# One that has a file: the file is never written.
	var on_disk := FileAccess.get_file_as_string(file)
	c.creator.randomize(6)
	c._changed(true)
	await _kept()
	left = Recovery.left(CHAMPIONS)
	check(left.size() == 1 and left[0].of == file and FileAccess.get_file_as_string(file) == on_disk, "a saved one's changes are kept beside its file, not in it")
	was = c.creator.draft()
	_crash(c)
	c = _creator()
	c.load_file(file)
	c.offer("somewhere/else.champion.ron")
	check(_dialog(c) == null, "another champion: it isn't mentioned")
	c.offer(file)
	_dialog(c).confirmed.emit()
	await process_frame
	check(c.creator.draft() == was and c.file_path == file, "gone on with, it's still that file's")
	c._leaving_it(c._close)
	_dialog(c).custom_action.emit("drop")
	await process_frame
	check(Recovery.left(CHAMPIONS).is_empty() and FileAccess.get_file_as_string(file) == on_disk, "closed without saving: gone, and the file as it was")

	# Two of them: thrown away, the next is asked about.
	for name in ["First", "Second"]:
		c = _creator()
		c.creator.set_name(name)
		c._changed(false)
		await _kept()
		_crash(c)
	c = _creator()
	c.offer()
	_dialog(c).custom_action.emit("drop")
	await process_frame
	await process_frame
	check(Recovery.left(CHAMPIONS).size() == 1 and "First" in _dialog(c).dialog_text, "thrown away: it's gone, and the one before is offered")
	_dialog(c).custom_action.emit("drop")
	await process_frame
	await process_frame
	check(Recovery.left(CHAMPIONS).is_empty() and _dialog(c) == null, "then there's nothing more to ask")
	# What can't be read bothers nobody.
	var bad := ProjectSettings.globalize_path(CHAMPIONS).path_join("bad.champion.ron.recovery")
	var f := FileAccess.open(bad, FileAccess.WRITE)
	f.store_string("{\"of\": \"x\", \"te")
	f.close()
	c.offer()
	check(_dialog(c) == null, "half a file is passed over")
	DirAccess.remove_absolute(bad)
	DirAccess.remove_absolute(file)
	c.free()


func _map() -> void:
	var e := _editor()
	await process_frame
	e._new_map("aram")
	var z: float = e.spec.size
	e._set_tool("lane")
	for f in [0.14, 0.3, 0.5]:
		e._press(Vector2(f, 1.0 - f) * z, false, false)
	e._finish_line()
	e.spec["name"] = "Lost Map"
	await _kept()
	var was: String = e.to_text()
	var left := Recovery.left(MAPS)
	check(left.size() == 1 and left[0].name == "Lost Map" and left[0].text == was, "a new map's changes are kept")
	_crash(e)
	e = _editor()
	await process_frame
	e.offer()
	check("Lost Map" in _dialog(e).dialog_text and e._start == null, "the next time it's offered, before the question what to start from")
	_dialog(e).confirmed.emit()
	await process_frame
	check(e.to_text() == was and e.dirty and e._start == null and Recovery.left(MAPS).size() == 1, "gone on with: all of it, and still unsaved")
	e._save()
	var file: String = e.file_path
	check(FileAccess.get_file_as_string(file) == was and Recovery.left(MAPS).is_empty(), "saved: it's gone")
	e._set_tool("rock")
	e._press(Vector2(0.3, 0.7) * z, false, false)
	await _kept()
	check(Recovery.left(MAPS).size() == 1 and Recovery.left(MAPS)[0].of == file and FileAccess.get_file_as_string(file) == was, "a saved one's changes are kept beside its file, not in it")
	_crash(e)
	e = _editor()
	await process_frame
	e.offer()
	_dialog(e).custom_action.emit("drop")
	await process_frame
	await process_frame
	check(Recovery.left(MAPS).is_empty() and e._start != null, "thrown away: gone, and on to the new map's question")
	DirAccess.remove_absolute(file)
	e.free()
