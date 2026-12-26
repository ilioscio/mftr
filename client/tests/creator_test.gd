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


## Undo takes back whatever was done, one thing at a time, and the champion is as it was.
func _undo(c: Control) -> void:
	var texts := [c.creator.text()]
	for what in [c._randomize, func(): c.creator.set_kit("Shade"); c._changed(true), func(): c.creator.fill("body", 0, 20); c._changed(true),
			func(): c.creator.set_build("beast"); c._changed(true), c._reset]:
		what.call()
		c._settle()
		if c.creator.text() != texts[-1]:
			texts.append(c.creator.text())
	check(texts.size() >= 5, "%d changes were made" % (texts.size() - 1))
	texts.pop_back()
	var right := true
	while not texts.is_empty():
		c._undo()
		right = right and c.creator.text() == texts.pop_back()
	check(right, "each is taken back whole")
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
