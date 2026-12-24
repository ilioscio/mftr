extends SceneTree
## The shop's rule (18 §8.1): a click never moves anything. Clicks every item, every part and
## every "builds into", and checks that the window, the catalog, its scroll and the pane's
## parts stay put; then the ways back, the goal, filters and the search. Needs no server:
## godot --headless --path client --script res://tests/shop_test.gd

const Shop := preload("res://scripts/shop.gd")
const LONG_KNIFE := 1
const WHETTED_KRIS := 49
const DUSKFANG := 60
const VEILRUNNER := 59
const BOOTS := 7
const FLASK := 28

var fails := 0
var client: MatchClient
var shop


func check(ok: bool, what: String) -> void:
	if not ok:
		fails += 1
	if not ok or not what.begins_with("  "):
		print(("PASS  " if ok else "FAIL  ") + what)


func _init() -> void:
	_run.call_deferred()


func _click(c: Control, button := MOUSE_BUTTON_LEFT) -> void:
	var e := InputEventMouseButton.new()
	e.button_index = button
	e.pressed = true
	c._gui_input(e)


func _hold(items: Array, gold: int) -> void:
	client.shop_pretend(PackedInt32Array(items), gold)
	shop.pretend = {"gold": gold, "items": items, "charges": [0, 0, 0, 0, 0, 0], "can_undo": false}
	shop.update(1.0, {"ranked": true, "champion": "Shade"})


## Where everything that must not move is.
func _places() -> Dictionary:
	var out := {"window": shop.get_global_rect(), "scale": shop.scale, "scroll": shop._pages[1].get_child(1).scroll_vertical}
	for id in shop._cells:
		out["item %d" % id] = shop._cells[id].get_global_rect()
	for part in ["_back", "_head_icon", "_head_name", "_text", "_pin", "_buy", "_goal_cell", "_goal_buy", "_sell", "_undo", "_search", "_gold_label"]:
		var r: Rect2 = shop.get(part).get_global_rect()
		# Its words change, its place doesn't; without a recipe the text takes the tree's room too.
		out[part] = r.position if part == "_back" or part == "_text" else r
	if shop._tree.size() > 1:
		out["text size"] = shop._text.size
		out["tree"] = shop._tree_box.get_global_rect()
		out["into"] = shop._into_box.get_global_rect()
	return out


func _same(before: Dictionary, what: String) -> bool:
	var now := _places()
	for k in before:
		if now.has(k) and before[k] != now[k]:
			check(false, "%s moved %s: %s -> %s" % [what, k, before[k], now[k]])
			return false
	return true


func _run() -> void:
	ThemeDB.get_default_theme().merge_with(preload("res://scripts/ui_theme.gd").build())
	client = MatchClient.new()
	root.add_child(client)
	for screen in [Vector2i(1920, 1080), Vector2i(1280, 720)]:
		root.size = screen
		root.content_scale_factor = 1.0
		shop = Shop.new()
		shop.setup(client, preload("res://scripts/settings.gd").new(), ThemeDB.fallback_font, {})
		root.add_child(shop)
		await process_frame
		_hold([LONG_KNIFE, 0, 0, 0, 0, 0], 700)
		shop.toggle()
		shop._open_tab(1)
		for i in 5:
			await process_frame
		await _clicks("%d×%d" % [screen.x, screen.y])
		shop.queue_free()
		await process_frame
	await _behaviour()
	print("shop: %d failures" % fails)
	quit(1 if fails > 0 else 0)


func _clicks(at: String) -> void:
	check(Rect2(Vector2.ZERO, root.size).encloses(shop.get_global_rect()), "%s: the window is on the screen" % at)
	shop.choose(DUSKFANG)
	await process_frame
	await process_frame
	var before := _places()
	var still := true
	var n := 0
	for id in shop._cells:
		_click(shop._cells[id])
		await process_frame
		await process_frame
		n += 1
		check(shop._chosen() == id, "  %s is shown" % shop.catalog[id].name)
		still = _same(before, "choosing %s" % shop.catalog[id].name) and still
		for i in shop._tree_cells.size():
			_click(shop._tree_cells[i])
			await process_frame
			n += 1
			check(shop._root == id, "  its build stays while looking at a part")
			still = _same(before, "a part of %s" % shop.catalog[id].name) and still
		if shop._into_box.get_child_count() > 0:
			_click(shop._into_box.get_child(0))
			await process_frame
			n += 1
			still = _same(before, "what %s builds into" % shop.catalog[id].name) and still
		for c in shop._tree_cells:
			check(Rect2(Vector2(-1, -1), shop._tree_box.size + Vector2(2, 2)).encloses(Rect2(c.position, c.size)), "  %s's tree fits" % shop.catalog[id].name)
	check(still, "%s: nothing moved in %d clicks" % [at, n])


func _behaviour() -> void:
	root.size = Vector2i(1920, 1080)
	shop = Shop.new()
	shop.setup(client, preload("res://scripts/settings.gd").new(), ThemeDB.fallback_font, {})
	root.add_child(shop)
	_hold([0, 0, 0, 0, 0, 0], 500)
	shop.toggle()
	check(shop.goal() != 0 and int(shop.catalog[shop.goal()].tier) == 0, "with nothing held, the goal is a starter")
	# The first thing the shop says, with each mode's starting gold: buy your opener.
	for gold in [500, 1400]:
		var openers := 0
		for name in client.champion_names():
			client.shop_pretend(PackedInt32Array([0, 0, 0, 0, 0, 0]), gold)
			shop.pretend = {"gold": gold, "items": [0, 0, 0, 0, 0, 0], "charges": [0, 0, 0, 0, 0, 0], "can_undo": false}
			shop.update(1.0, {"ranked": true, "champion": name})
			if not shop._next.is_empty() and int(shop.catalog[shop._next.id].tier) == 0:
				openers += 1
			else:
				print("  %s at %d gold: %s" % [name, gold, shop._next])
		check(openers == client.champion_names().size(), "with %d gold, every champion is told to buy an opener" % gold)
	_hold([0, 0, 0, 0, 0, 0], 500)
	# The HUD strip's note, away from the shop: what to do with the gold, never a name twice.
	shop._open = false
	check("Nothing bought yet" in shop.strip_note()[0] and "[B]" in shop.strip_note()[0], "never bought: the strip sends the player home")
	shop.at_home = true
	check("Open the shop" in shop.strip_note()[0] and not "home" in shop.strip_note()[0], "in the base it offers the shop instead")
	shop.at_home = false
	shop._status = {"items": [LONG_KNIFE, 0, 0, 0, 0, 0]}
	shop._next = {"id": shop.goal(), "price": 0}
	check(not String(shop.catalog[shop.goal()].name) in shop.strip_note()[0], "affordable goal: its name isn't repeated")
	_hold([0, 0, 0, 0, 0, 0], 500)
	# Into a part, out through what it builds into, and back again.
	shop.choose(DUSKFANG)
	_click(shop._tree_cells[1])
	check(shop._chosen() == WHETTED_KRIS and shop._root == DUSKFANG, "looking at a part keeps the build")
	for c in shop._into_box.get_children():
		if c.item.id == VEILRUNNER:
			_click(c)
	check(shop._root == VEILRUNNER, "an item it builds into opens as a build")
	shop._go_back()
	check(shop._root == DUSKFANG and shop._chosen() == WHETTED_KRIS, "back: the part we came from")
	shop._go_back()
	check(shop._chosen() == DUSKFANG and shop._trail.is_empty(), "back: the build")
	# The goal: pinned, its parts, what gold buys, done.
	shop._toggle_pin()
	_hold([LONG_KNIFE, 0, 0, 0, 0, 0], 700)
	check(shop.goal() == DUSKFANG and shop._price(DUSKFANG) == 2650, "a part of a part counts towards the goal")
	check(int(shop._next.id) == WHETTED_KRIS and int(shop._next.price) == 650, "the best part 700 gold buys")
	_hold([LONG_KNIFE, 0, 0, 0, 0, 0], 100)
	check(shop._next.is_empty() and shop._goal_buy.disabled, "nothing to buy with 100 gold")
	_hold([DUSKFANG, BOOTS, 0, 0, 0, 0], 100)
	check(shop._goal == 0 and shop.goal() != DUSKFANG, "a finished goal gives way to the next")
	# Why something can't be bought.
	check(shop._why_not(BOOTS) == "Only one pair of boots", "a second pair of boots says why")
	check(shop._why_not(FLASK) == "50 more gold needed", "too little gold says how much more")
	# Filters and search fade, never move.
	shop._open_tab(1)
	for i in 4:
		await process_frame
	var before := _places()
	shop._filter_buttons["crit"].pressed.emit()
	await process_frame
	var lit: Array = shop._cells.keys().filter(func(id): return shop._cells[id].look.dim > 0.5)
	check(lit.size() >= 4 and lit.all(func(id): return shop.catalog[id].tags.has("crit")), "the Crit filter lights %d items" % lit.size())
	shop._clear_filters.pressed.emit()
	shop._search.text = "heal less"
	shop._search.text_changed.emit("")
	check(shop._first_match() == 0 or shop._matches(shop.catalog[shop._first_match()]), "a search without matches is fine")
	shop._search.text = "dusk"
	shop._search.text_changed.emit("")
	shop._search.text_submitted.emit("")
	check(shop._chosen() == DUSKFANG, "Enter shows the best match")
	await process_frame
	check(_same(before, "searching"), "filters and search move nothing")
	# Every style has a build.
	for i in client.build_styles().size():
		shop.style = i
		shop.refresh_now()
		check(shop._build.core.size() == 4 and not shop._build.situational.is_empty(), "style %s has a build" % client.build_styles()[i].name)
	shop.style = 0
