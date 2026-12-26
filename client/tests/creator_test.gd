extends SceneTree
## The champion creator (20): the nine steps one after the other, and the Moveset step's browser.
## Every move can be pointed at and plays on the champion, on a humanoid and on a creature; the
## filters keep what they say; the marks tell what a move needs; a whole kit can be put back; and
## leaving while a move is being forged is no trouble.
##   godot --headless --path client --script res://tests/creator_test.gd
var fails := 0
var checks := 0


func check(ok: bool, what: String) -> void:
	checks += 1
	if not ok:
		print("FAIL  " + what)
		fails += 1


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var c: Control = load("res://scripts/creator.gd").new()
	c.setup(ProjectSettings.globalize_path("res://").path_join("../art").simplify_path())
	root.add_child(c)
	for i in c.STEPS.size():
		check(c.step == c.STEPS[i][0], "step %d is %s" % [i + 1, c.STEPS[i][0]])
		check(c._panel.get_child_count() > 0, "%s has something in it" % c.step)
		await process_frame
		if i < c.STEPS.size() - 1:
			c._go(1)
	_undo(c)
	c = await _duel(c)
	c._show_step("moves")
	await _browse(c)
	var played := await _point_at_all(c)
	for build in ["beast", "serpent", "spectre", "machine"]:
		c.creator.set_build(build)
		c._rebuild()
		c.creator.set_passive("")
		played += await _point_at_all(c)
	# Gone in the middle of a forge.
	c.creator.set_build("humanoid_heavy")
	c._look.point("q", "lib.whirlwind")
	await process_frame
	c.queue_free()
	await process_frame
	print("creator: %d checks, %d looks at moves, %s" % [checks, played, "ok" if fails == 0 else "%d failed" % fails])
	quit(1 if fails > 0 else 0)


## Trying a champion leaves its file alone, and the creator goes on where it was, undo and all.
func _duel(c: Control) -> Control:
	c.creator.set_name("Duel Test")
	c._changed(false)
	c._save()
	var file: String = c.file_path
	var on_disk := FileAccess.get_file_as_string(file)
	c._randomize()
	c._settle()
	c.creator.set_name("")
	c._changed(false)
	var tried := []
	c.test.connect(func(path, champion): tried.append([path, champion]))
	c._test()
	check(tried.is_empty() and not c.is_queued_for_deletion(), "one without a name can't be tried")
	c._undo()
	check(c.creator.name() == "Duel Test", "and the name taken away comes back")
	c.creator.set_name("Duel Test Two")
	c._changed(false)
	c._show_step("body")
	c._test()
	check(tried.size() == 1 and tried[0][0] != file and tried[0][1] == "Duel Test Two" and "Duel Test Two" in FileAccess.get_file_as_string(tried[0][0]), "what's tried is a copy, as it is now")
	check(FileAccess.get_file_as_string(file) == on_disk, "its own file isn't touched")
	check(not tried[0][0].get_base_dir().ends_with("champions"), "and the copy isn't among the player's champions")
	var bench: Dictionary = c.bench()
	var was: String = c.creator.draft()
	var art: String = c.art_root
	await process_frame
	var d: Control = load("res://scripts/creator.gd").new()
	d.setup(art)
	root.add_child(d)
	d.go_on(bench)
	check(d.creator.draft() == was and d.step == "body" and d.file_path == file and d.dirty, "back from it: the same champion, step and file, and still unsaved")
	d._undo()
	check(d.creator.name() == "Duel Test" and d.dirty, "undo goes on from before the duel")
	d._redo()
	check(d.creator.name() == "Duel Test Two", "and so does redo")
	d._undo()
	d._undo()
	check(not d.dirty and d.creator.text() == on_disk, "back to what's saved")
	# New ones have names of their own, and a renamed one is listed by its name.
	d._start_over()
	var first: String = d.creator.name()
	d._save()
	var other: String = d.file_path
	d._start_over()
	check(first.begins_with("New Champion") and d.creator.name() != first and d.creator.name().begins_with("New Champion"), "a new one isn't called what another is (%s, %s)" % [first, d.creator.name()])
	d.load_file(other)
	d.creator.set_name("Back\\slash Két")
	d._save()
	check(load("res://scripts/solo.gd").champion_label(other) == "Back\\slash Két", "renamed, it's listed by the new name")
	d.creator.set_name("Bob")
	d._save()
	check(load("res://scripts/solo.gd").champion_label(other) == "Bob", "and again")
	DirAccess.remove_absolute(other)
	DirAccess.remove_absolute(file)
	DirAccess.remove_absolute(tried[0][0])
	return d


## Undo takes back whatever was done, one thing at a time, and the champion is as it was.
func _undo(c: Control) -> void:
	var texts := [c.creator.draft()]
	for what in [c._randomize, func(): c.creator.set_kit("Shade"); c._changed(true), func(): c.creator.fill("body", 0, 20); c._changed(true),
			func(): c.creator.set_build("beast"); c._changed(true), c._reset]:
		what.call()
		c._settle()
		if c.creator.draft() != texts[-1]:
			texts.append(c.creator.draft())
	check(texts.size() >= 5, "%d changes were made" % (texts.size() - 1))
	var all := texts.duplicate()
	texts.pop_back()
	var right := true
	while not texts.is_empty():
		c._undo()
		right = c.creator.draft() == texts.pop_back() and right
	check(right, "each is taken back whole")
	check(not c.dirty and c._undo_button.disabled, "nothing's unsaved then, and there's nothing to undo")
	for i in range(1, all.size()):
		c._redo()
		right = c.creator.draft() == all[i] and right
	check(right and c.dirty and c._redo_button.disabled, "each is put back whole")
	c._undo()
	c.creator.set_name("Other")
	c._changed(false)
	c._redo()
	check(c.creator.name() == "Other" and c._next.is_empty(), "after something new there's nothing to redo")
	while not c._past.is_empty():
		c._undo()
	var same := 0
	for i in 60:
		c.creator.randomize(i)
		var was: String = c.creator.draft()
		c.creator.set_draft(was)
		same += 1 if c.creator.draft() == was else 0
	check(same == 60, "a champion reads back as it was written (%d of 60)" % same)
	c.creator.set_draft(c._at)
	check(not c.dirty and c._undo_button.disabled, "and then there's nothing unsaved, and nothing to undo")


func _browse(c: Control) -> void:
	var b = c._browser
	b.show_slot("q")
	check(b._rows[0].id == c.creator.move_on("q"), "the move that's on comes first")
	for u in b.USES:
		if u[0] == "ultimate":
			continue
		b.filter(u[0])
		var shown: Array = b._rows.filter(func(r): return r.button.visible)
		check(shown.size() >= 3 and shown.size() < b._rows.size(), "%s keeps some moves (%d)" % [u[0], shown.size()])
		check(shown.all(func(r): return u[0] in r.uses), "%s keeps only its own" % u[0])
	b.filter("ultimate")
	check(b.slot == "r" and b._rows.all(func(r): return "ultimate" in r.uses), "ultimates are R's")
	b.filter("ultimate")
	check(b.slot == "q", "and back to where it was")
	b._find.text = "boulder"
	b._sift()
	check(b._rows.any(func(r): return r.button.visible and r.id == "lib.runaway_boulder"), "found by name")
	b._find.text = ""
	# White-hot: says so without Furnace, brings it to a kit with no passive.
	c.creator.set_passive("cleave")
	b.show_slot("w")
	check("white-hot needs Furnace" in _marks(b, "lib.kindle"), "Kindle needs Furnace")
	check("needs puppets" in _marks(b, "marrow.w"), "Strings needs puppets")
	c.creator.set_move("q", "marrow.q")
	b.refresh()
	check("has puppets" in _marks(b, "marrow.w"), "Strings has puppets once Raise is on Q")
	c.creator.set_passive("")
	b.refresh()
	check("brings Furnace" in _marks(b, "lib.kindle"), "Kindle brings Furnace")
	_row(b, "lib.kindle").button.pressed.emit()
	check(c.creator.move_on("w") == "lib.kindle" and c.creator.passive() == "furnace", "Kindle is taken, with Furnace")
	check("white-hot" in _marks(b, "lib.kindle"), "and is lit")
	# A whole kit, and back.
	b.show_slot("kit")
	_row(b, "Shade").button.pressed.emit()
	check(c.creator.kit() == "Shade", "Shade's kit is taken")
	b._put_back()
	check(c.creator.move_on("w") == "lib.kindle" and c.creator.move_on("q") == "marrow.q" and c.creator.passive() == "furnace", "the old kit is put back")
	await process_frame


func _row(b, id: String) -> Dictionary:
	return b._rows.filter(func(r): return r.id == id)[0]


func _marks(b, id: String) -> Array:
	return _row(b, id).marks.get_children().filter(func(l): return l is Label).map(func(l): return l.text)


## Point at every move of every place, and let each play a little.
func _point_at_all(c: Control) -> int:
	var n := 0
	for slot in ["attack", "q", "r"]:
		c._browser.show_slot(slot)
		for row in c._browser._rows:
			row.button.mouse_entered.emit()
			var frames := 0
			while c._look.playing() != row.id and frames < 20000:
				await process_frame
				frames += 1
			check(c._look.playing() == row.id and c._look._anim != null, "%s plays on %s" % [row.id, slot])
			for i in 40:
				c._look.tick(0.06)     # 2.4 s of it
			n += 1
	return n
