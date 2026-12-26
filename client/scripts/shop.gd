extends PanelContainer
## The shop (01 §11, 18 §8.1). One rule above all: **a click never moves anything.** Clicking an
## item chooses it, and the pane on the right, whose parts keep their places and sizes, shows
## it. The window, the catalog, its order and its scroll stay as they are.
##
## - *Recommended*: the build the bots play for this champion (`recommended_build`), by style.
## - *All items*: everything by tier and class; search and the stat filters fade what doesn't
##   match and leave the rest where it was.
## - The pane keeps the *build* you opened (its recipe tree) while you look into its parts; an
##   item it builds into opens as a new build with a way back.
## - A *goal*, pinned by you or the recommended build's next step, says what you hold of it, what's
##   missing and the best part your gold buys now, here and in the HUD's strip (`draw_strip`).
##
## Buying and selling work while dead or in the own fountain, or at the own shop (the sim decides). Right-click or
## double-click buys; in the inventory it sells. Undo takes back a whole purchase.

const MatchClock := preload("res://scripts/match_clock.gd")
const Hud := preload("res://scripts/hud.gd")
const Windows := preload("res://scripts/windows.gd")
const ItemIcons := preload("res://scripts/item_icons.gd")
const ItemCell := preload("res://scripts/item_cell.gd")
const ItemCard := preload("res://scripts/item_card.gd")
const UiTheme := preload("res://scripts/ui_theme.gd")

signal refused                            # it couldn't be done (sounds.gd says so)
signal bought                             # something was bought (the shopkeeper reacts)

const SIZE_MOST := Vector2(1320, 876)
const SIZE_LEAST := Vector2(1180, 690)
const HUD_SPACE := 156.0                  # left free at the bottom for the ability bar
const DETAIL_W := 404.0
const CELL := 47.0
const NODE := 44.0                        # a build tree's icon
const NODE_GAP := Vector2(12, 34)         # between tree nodes (room for a price and the lines)
const TREE_LEVELS := 3
const FILTERS := [
	["ad", "AD", "Attack damage"], ["ap", "AP", "Ability power"], ["as", "Attack speed", "Attack speed"],
	["crit", "Crit", "Critical strikes"], ["pen", "Pen", "Penetration: lethality, armor and magic penetration, shredding"],
	["lifesteal", "Drain", "Life steal, omnivamp and healing"], ["hp", "Health", "Health"], ["armor", "Armor", "Armor"],
	["mr", "MR", "Magic resist"], ["haste", "Haste", "Ability haste"], ["ms", "Speed", "Movement speed"],
	["wounds", "Anti-heal", "Items that wound: their targets heal less"], ["active", "Active", "Items you can use"],
]
const BOOTS := 7

static var style := 0                     # the recommended build's style, kept between matches

var client
var settings
var catalog := {}                         # item id -> entry (`shop_catalog`)
var stat_colors := {}
var bold: Font
var hovered: ItemCell = null              # the item under the mouse (main shows its tooltip)
var strip_rect := Rect2()                 # the HUD's quick-buy strip this frame

var pretend := {}                         # tests and captures: over our status (`shop_pretend`)

var _status := {}                         # own_status, latest
var _prices := {}                         # item id -> [price, blocked]
var _gold := 0
var _open := false                        # buying works right now
var at_home := false                      # in our base, a few steps from where it does
var _refresh := 0.0
var _order := []                          # item ids in catalog order

# What the pane shows: the build (a tree's root), the item in it being looked at (a node index),
# and the builds we came from.
var _root := 0
var _node := 0
var _trail := []                          # [[root, node], …]
var _tree := []                           # `build_tree(_root)`

var _goal := 0                            # pinned; 0 follows the recommended build
var _build := {}                          # `recommended_build(style)`
var _build_key := ""
var _next := {}                           # `next_part(goal())`
var _undo_sizes: Array[int] = []          # trades in each purchase, for undoing it whole
var _sell_slot := -1
var _filters := {}                        # tag -> true

# The controls.
var _title: Label
var _gold_label: Label
var _notice: Label
var _notice_for := 0.0
var _search: LineEdit
var _tabs := []
var _pages := []                          # [recommended, all]
var _filter_buttons := {}
var _clear_filters: Button
var _cells := {}                          # item id -> ItemCell, in the catalog
var _style_buttons := []
var _build_title: Label
var _build_rows := {}                     # "starters" … -> { box, header, cards }
var _head_icon: TextureRect
var _head_name: Label
var _head_cost: Label
var _head_kind: Label
var _back: Button
var _where: Label
var _text: RichTextLabel
var _text_id := -1
var _tree_box: Control
var _tree_cells := []
var _into_list: VBoxContainer          # …and for an item without a recipe, in the tree's place
var _list_id := -1
var _into_box: HBoxContainer
var _into_label: Label
var _into_id := -1
var _pin: Button
var _buy: Button
var _goal_cell: ItemCell
var _goal_title: Label
var _goal_name: Label
var _goal_bar: ProgressBar
var _goal_left: Label
var _goal_parts: HBoxContainer
var _goal_parts_sig := ""
var _goal_buy: Button
var _goal_clear: Button
var _slots := []
var _sell: Button
var _undo: Button
var _anvil: Button
var _spell: Button
var _trinket: Button


func setup(match_client, player_settings, bold_font: Font, colors: Dictionary) -> void:
	client = match_client
	settings = player_settings
	bold = bold_font
	stat_colors = colors
	visible = false


## ---- For main -------------------------------------------------------------------------------

## Opens or closes the window.
func toggle() -> void:
	if visible:
		close()
		return
	if _cells.is_empty():
		_build_ui()
	_refresh = 0.0
	visible = true
	_fit()
	refresh_now()
	if _root == 0:
		choose(goal())
	modulate.a = 0.0
	create_tween().tween_property(self, "modulate:a", 1.0, 0.1)


func close() -> void:
	visible = false
	hovered = null
	if _search != null:
		_search.release_focus()


## Esc: leaves the search first, then closes. Mouse "back" goes back in the pane.
func escape() -> void:
	if typing():
		_search.release_focus()
	else:
		close()


## The player is typing in the search: keys aren't the game's.
func typing() -> bool:
	return _search != null and visible and _search.has_focus()


## A new match (perhaps on another map, or as another champion): everything starts over.
func reset() -> void:
	close()
	for c in get_children():
		c.queue_free()
	_cells.clear()
	catalog.clear()
	_order.clear()
	_root = 0
	_node = 0
	_trail.clear()
	_goal = 0
	_build = {}
	_build_key = ""
	_next = {}
	_undo_sizes.clear()
	_sell_slot = -1
	_filters.clear()
	_search = null


## Each frame, open or not: the goal and prices follow our gold and inventory.
func update(delta: float, status: Dictionary) -> void:
	_status = status
	if not pretend.is_empty():
		_status = status.merged(pretend, true)
	if status.is_empty() or not status.get("ranked", false) or client.is_spectator():
		return
	_notice_for -= delta
	_refresh -= delta
	if _refresh > 0.0:
		return
	refresh_now()


func refresh_now() -> void:
	_refresh = 0.12
	if catalog.is_empty():
		for it in client.shop_catalog():
			catalog[it.id] = it
			_order.append(it.id)
	_prices = client.shop_prices()
	_open = client.can_shop() or not pretend.is_empty()
	at_home = client.at_home()
	_gold = _status.get("gold", 0)
	if not _status.get("can_undo", false):
		_undo_sizes.clear()
	_refresh_build()
	if _goal != 0 and _holds(_goal):
		_say("%s is done." % catalog[_goal].name, false)
		_goal = 0
	var g := goal()
	_next = client.next_part(g) if g != 0 else {}
	if visible and not _cells.is_empty():
		if _done_with != 0 and _holds(_done_with):
			_done_with = 0
			if g != 0:
				choose(g)       # what was looked at is bought: on to what's next
				return
		_show()


## The item being built towards: the pinned one, else the recommended build's next step.
func goal() -> int:
	return _goal if _goal != 0 else _suggested()


## Buys the best part of the goal our gold pays for (the HUD strip, its key, the goal's button).
func quick_buy() -> void:
	refresh_now()
	if _next.is_empty():
		var g := goal()
		if g != 0:
			_say(_why_not(g))
		return
	buy(int(_next.id))


var _done_with := 0                      # bought while it was looked at: move on once it's ours


## ---- Trades ---------------------------------------------------------------------------------

func buy(id: int) -> void:
	var why := _why_not(id)
	if why != "":
		_say(why)
		return
	var trades: int = client.buy(id)
	if trades > 0:
		_undo_sizes.append(trades)
		_say("Bought %s." % catalog[id].name, false)
		_done_with = id if id == _root and _node == 0 and not catalog[id].consumable else 0
		bought.emit()
	_refresh = 0.0


func _sell_item(slot: int) -> void:
	var id := _held(slot)
	if id == 0:
		return
	if not _open:
		_say("Sell at your shop or fountain, or while dead.")
		return
	client.sell(slot)
	_undo_sizes.append(1)
	_say("Sold %s." % catalog.get(id, {}).get("name", "it"), false)
	_sell_slot = -1
	_refresh = 0.0


func _undo_last() -> void:
	var n: int = _undo_sizes.pop_back() if not _undo_sizes.is_empty() else 1
	for i in n:
		client.undo_trade()
	_say("Undone.", false)
	_refresh = 0.0


## Why `id` can't be bought right now, "" when it can.
func _why_not(id: int) -> String:
	var row: Array = _prices.get(id, [0, "Not for sale"])
	if not catalog.has(id) or not catalog[id].buyable:
		return "Not for sale"
	if row[1] != "":
		return row[1]
	if not _open:
		return "Buy at your shop or fountain, or while dead"
	if row[0] > _gold:
		return "%s more gold needed" % _n(row[0] - _gold)
	return ""


## ---- What we hold and want ------------------------------------------------------------------

func _held(slot: int) -> int:
	var inv: Array = _status.get("items", [])
	return inv[slot] if slot < inv.size() else 0


func _holds(id: int) -> bool:
	return _status.get("items", []).has(id)


func _price(id: int) -> int:
	return _prices.get(id, [catalog.get(id, {}).get("cost", 0), ""])[0]


func _affordable(id: int) -> bool:
	var row: Array = _prices.get(id, [1 << 30, ""])
	return row[0] <= _gold and row[1] == ""


## The recommended build changes only with the style, the champion and who we face.
func _refresh_build() -> void:
	var foes := []
	for r in client.scoreboard():
		if not r.ally:
			foes.append(r.champion)
	foes.sort()
	var key := "%d|%s|%s" % [style, _status.get("champion", ""), ",".join(foes)]
	if key == _build_key:
		return
	_build_key = key
	_build = client.recommended_build(style)
	if not _cells.is_empty():
		_fill_build()


## The first step of the recommended build we don't have, as a player would take them: the
## opener (while we hold nothing), Boots, then the core and the rest.
func _suggested() -> int:
	if _build.is_empty():
		return 0
	var held := []
	for id in _status.get("items", []):
		if id != 0 and catalog.has(id) and not catalog[id].consumable:
			held.append(catalog[id])
	if held.is_empty() and not _build.starters.is_empty():
		return _build.starters[0].id
	if not held.any(func(it): return int(it.tier) == 4):
		return BOOTS
	for step in _build.core + _build.finish:
		var why: String = _prices.get(step.id, [0, ""])[1]
		if not _holds(step.id) and (why == "" or why.begins_with("Your inventory")):
			return step.id
	return 0


## ---- Choosing -------------------------------------------------------------------------------

## Opens item `id` in the pane as a build of its own.
func choose(id: int) -> void:
	if not catalog.has(id):
		return
	_trail.clear()
	_open_build(id, 0)


func _open_build(id: int, node: int) -> void:
	_root = id
	_node = node
	_show()


## An item the current one builds into: a new build, with the way back to this one.
func _choose_into(id: int) -> void:
	if id == _root:
		_node = 0  # it's the build we're in: back up to it
		_show()
		return
	_trail.append([_root, _node])
	_open_build(id, 0)


func _go_back() -> void:
	if _node != 0:
		_node = 0
		_show()
	elif not _trail.is_empty():
		var to: Array = _trail.pop_back()
		_open_build(to[0], to[1])


func _chosen() -> int:
	return int(_tree[_node].id) if _node < _tree.size() else _root


## ---- Building the window (once a match) -------------------------------------------------------

func _build_ui() -> void:
	refresh_now()
	var margin := MarginContainer.new()
	for s in ["left", "right", "top", "bottom"]:
		margin.add_theme_constant_override("margin_" + s, 14)
	margin.mouse_filter = Control.MOUSE_FILTER_PASS
	add_child(margin)
	var v := _box(VBoxContainer.new(), 10)
	margin.add_child(v)
	v.add_child(_make_header())
	var body := _box(HBoxContainer.new(), 14)
	body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	v.add_child(body)
	var left := _box(VBoxContainer.new(), 10)
	left.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body.add_child(left)
	_pages = [_make_recommended(), _make_catalog()]
	for p in _pages:
		p.size_flags_vertical = Control.SIZE_EXPAND_FILL
		left.add_child(p)
	left.add_child(_make_goal())
	left.add_child(_make_inventory())
	body.add_child(_make_detail())
	if not has_meta("movable"):
		set_meta("movable", true)
		Windows.make_movable(self, "store", settings)
	_open_tab(0)
	_fill_build()


## The window's size follows the screen, never its contents.
func _fit() -> void:
	var screen := get_viewport_rect().size
	custom_minimum_size = Vector2(clampf(screen.x - 24.0, SIZE_LEAST.x, SIZE_MOST.x), clampf(screen.y - HUD_SPACE, SIZE_LEAST.y, SIZE_MOST.y))
	reset_size()
	Windows.place(self, "store", settings, Vector2((screen.x - size.x) / 2.0, 12.0), screen)


static func _box(b: BoxContainer, gap: int) -> BoxContainer:
	b.add_theme_constant_override("separation", gap)
	b.mouse_filter = Control.MOUSE_FILTER_PASS
	return b


func _label(text: String, size: int, color: Color, strong := false) -> Label:
	var l := Label.new()
	l.text = text
	l.add_theme_font_size_override("font_size", size)
	l.add_theme_color_override("font_color", color)
	if strong:
		l.add_theme_font_override("font", bold)
	l.mouse_filter = Control.MOUSE_FILTER_PASS
	return l


func _button(text: String, on_press: Callable, kind := "") -> Button:
	var b := Button.new()
	b.text = text
	b.focus_mode = Control.FOCUS_NONE
	if kind != "":
		b.theme_type_variation = kind
	b.pressed.connect(on_press)
	return b


## A quiet button that stays lit while it's on (tabs, styles, filters).
func _toggle(text: String, tip: String, on_press: Callable, size := 14) -> Button:
	var b := _button(text, on_press)
	b.toggle_mode = true
	b.tooltip_text = tip
	b.add_theme_font_size_override("font_size", size)
	for state in ["normal", "hover", "pressed", "hover_pressed"]:
		var on: bool = state.ends_with("pressed")
		var fill := Color(0.36, 0.27, 0.09) if on else (UiTheme.SLATE_HI if state == "hover" else UiTheme.SLATE)
		b.add_theme_stylebox_override(state, UiTheme._box(fill, UiTheme.GOLD if on else Color(0.24, 0.26, 0.3), 1, 4, Vector4(9, 4, 9, 4)))
	return b


func _cell(entry: Dictionary, side: float, with_label: bool) -> ItemCell:
	return _wire(ItemCell.new(entry, side, with_label))


## Hover, buy and choose, the same wherever an item shows.
func _wire(c: ItemCell) -> ItemCell:
	c.mouse_entered.connect(func(): hovered = c)
	c.mouse_exited.connect(func():
		if hovered == c:
			hovered = null)
	c.tree_exiting.connect(func():
		if hovered == c:
			hovered = null)
	return c


func _make_header() -> Control:
	var h := _box(HBoxContainer.new(), 10)
	_title = _label("Shop", 24, UiTheme.CREAM, true)
	h.add_child(_title)
	var tab_gap := Control.new()
	tab_gap.custom_minimum_size = Vector2(6, 0)
	h.add_child(tab_gap)
	for i in 2:
		var b := _toggle(["Recommended", "All items"][i], "", func(): _open_tab(i), 15)
		b.custom_minimum_size = Vector2(126, 34)
		_tabs.append(b)
		h.add_child(b)
	_search = LineEdit.new()
	_search.placeholder_text = "Search items, stats, effects"
	_search.clear_button_enabled = true
	_search.custom_minimum_size = Vector2(250, 34)
	_search.text_changed.connect(func(_t):
		if _search.text != "":
			_open_tab(1)
		_show_catalog()
		_reveal_match())
	_search.text_submitted.connect(func(_t):
		var id := _first_match()
		if id != 0:
			choose(id)
		_search.release_focus())
	h.add_child(_search)
	_notice = _label("", 14, UiTheme.DIM)
	_notice.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_notice.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_notice.clip_text = true
	_notice.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	h.add_child(_notice)
	var coin := TextureRect.new()
	coin.texture = Hud.stat_icon("gold")
	coin.custom_minimum_size = Vector2(22, 22)
	coin.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	coin.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	h.add_child(coin)
	_gold_label = _label("0", 22, ItemCell.GOLD, true)
	_gold_label.custom_minimum_size = Vector2(74, 0)
	h.add_child(_gold_label)
	var x := _button("×", close)
	x.custom_minimum_size = Vector2(34, 34)
	x.tooltip_text = "Close (%s)" % settings.primary_binding("toggle_shop")
	h.add_child(x)
	return h


func _open_tab(i: int) -> void:
	for t in 2:
		_tabs[t].button_pressed = t == i
		_pages[t].visible = t == i


func _scroll(content: Control) -> ScrollContainer:
	var s := ScrollContainer.new()
	s.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	s.size_flags_vertical = Control.SIZE_EXPAND_FILL
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	s.add_child(content)
	return s


## ---- Recommended -------------------------------------------------------------------------------

const BUILD_ROWS := [["starters", "START WITH"], ["core", "CORE BUILD, IN ORDER"], ["finish", "FINISH WITH"], ["situational", "SITUATIONAL: SWAP IN WHEN IT FITS THE MATCH"]]


func _make_recommended() -> Control:
	var v := _box(VBoxContainer.new(), 8)
	var top := _box(HBoxContainer.new(), 6)
	v.add_child(top)
	_build_title = _label("", 16, UiTheme.CREAM, true)
	_build_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	top.add_child(_build_title)
	_style_buttons.clear()
	var styles: Array = client.build_styles()
	for i in styles.size():
		var b := _toggle(styles[i].name, styles[i].about, func():
			style = i
			_refresh = 0.0
			refresh_now())
		_style_buttons.append(b)
		top.add_child(b)
	var rows := _box(VBoxContainer.new(), 9)
	for row in BUILD_ROWS:
		var header := Label.new()
		header.text = row[1]
		header.theme_type_variation = "HeaderLabel"
		rows.add_child(header)
		var grid := GridContainer.new()
		grid.columns = 4
		grid.add_theme_constant_override("h_separation", 8)
		grid.add_theme_constant_override("v_separation", 8)
		grid.mouse_filter = Control.MOUSE_FILTER_PASS
		rows.add_child(grid)
		_build_rows[row[0]] = {"header": header, "grid": grid, "cards": []}
	v.add_child(_scroll(rows))
	return v


func _fill_build() -> void:
	if _build.is_empty():
		return
	_build_title.text = "%s  ·  %s" % [_build.champion, _build["class"]]
	for i in _style_buttons.size():
		_style_buttons[i].button_pressed = i == style
	var step := 1
	for row in BUILD_ROWS:
		var r: Dictionary = _build_rows[row[0]]
		for c in r.grid.get_children():
			r.grid.remove_child(c)
			c.queue_free()
		r.cards.clear()
		var items: Array = _build[row[0]]
		r.header.visible = not items.is_empty()
		for entry in items:
			var id: int = entry.id
			if not catalog.has(id):
				continue
			var card: ItemCell = _wire(ItemCard.new(catalog[id]))
			card.picked.connect(func(): choose(id))
			card.traded.connect(func(): buy(id))
			card.set_meta("why", entry.why)
			if row[0] in ["core", "finish"]:
				card.set_meta("step", step)
				step += 1
			r.grid.add_child(card)
			r.cards.append(card)
		# Four columns whatever a row holds, so cards line up from row to row.
		for i in range(items.size(), 4):
			var pad := Control.new()
			pad.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			pad.custom_minimum_size = Vector2(150, 0)
			r.grid.add_child(pad)


## ---- All items ----------------------------------------------------------------------------------

func _make_catalog() -> Control:
	var v := _box(VBoxContainer.new(), 8)
	var top := _box(HBoxContainer.new(), 5)
	v.add_child(top)
	for f in FILTERS:
		var tag: String = f[0]
		var b := _toggle(f[1], f[2], func():
			if _filters.has(tag):
				_filters.erase(tag)
			else:
				_filters[tag] = true
			_show_catalog(), 13)
		_filter_buttons[tag] = b
		top.add_child(b)
	_clear_filters = _button("Clear", func():
		_filters.clear()
		_search.text = ""
		_show_catalog())
	_clear_filters.flat = true
	_clear_filters.add_theme_font_size_override("font_size", 13)
	top.add_child(_clear_filters)

	var groups := _box(VBoxContainer.new(), 8)
	# Each line: blocks of [title, entries], side by side.
	var of := func(tiers: Array, cls := "") -> Array:
		return _order.map(func(id): return catalog[id]).filter(func(it):
			return tiers.has(int(it.tier)) and it.buyable and (cls == "" or it["class"] == cls))
	var lines := [
		[["STARTERS", of.call([0])], ["CONSUMABLES", of.call([5])], ["SUPPORT QUEST", of.call([6])], ["HATCHLINGS", of.call([7])]],
		[["BASIC COMPONENTS", of.call([1])]],
		[["EPIC", of.call([2])]],
		[["BOOTS", of.call([4])], ["FIGHTER", of.call([3], "Fighter")], ["ASSASSIN", of.call([3], "Assassin")]],
		[["MARKSMAN", of.call([3], "Marksman")], ["MAGE", of.call([3], "Mage")], ["SUPPORT", of.call([3], "Support")]],
		[["TANK", of.call([3], "Tank")]],
	]
	for line in lines:
		var flow := HFlowContainer.new()
		flow.add_theme_constant_override("h_separation", 22)
		flow.add_theme_constant_override("v_separation", 8)
		flow.mouse_filter = Control.MOUSE_FILTER_PASS
		groups.add_child(flow)
		for block in line:
			if block[1].is_empty():
				continue
			var b := _box(VBoxContainer.new(), 3)
			var l := Label.new()
			l.text = block[0]
			l.theme_type_variation = "HeaderLabel"
			l.add_theme_font_size_override("font_size", 13)
			b.add_child(l)
			var h := _box(HBoxContainer.new(), 7)
			b.add_child(h)
			for it in block[1]:
				var id: int = it.id
				var c := _cell(it, CELL, true)
				c.picked.connect(func(): choose(id))
				c.traded.connect(func(): buy(id))
				_cells[id] = c
				h.add_child(c)
			flow.add_child(b)
	v.add_child(_scroll(groups))
	return v


func _matches(it: Dictionary) -> bool:
	for tag in _filters:
		if not it.tags.has(tag):
			return false
	var q := _search.text.strip_edges().to_lower()
	if q == "":
		return true
	var hay: String = "%s %s %s" % [it.name, it["class"], it.stats]
	for line in it.lines:
		hay += " " + line.text
	hay = hay.to_lower()
	for word in q.split(" ", false):
		if not hay.contains(word):
			return false
	return true


## The best match for the search: a name that starts with it, else the first match.
func _first_match() -> int:
	var q := _search.text.strip_edges().to_lower()
	var first := 0
	for id in _order:
		if _cells.has(id) and _matches(catalog[id]):
			if q != "" and catalog[id].name.to_lower().begins_with(q):
				return id
			if first == 0:
				first = id
	return first


## After typing: if none of the matches is in view, scroll to the first (only then).
func _reveal_match() -> void:
	if _search.text.strip_edges() == "":
		return
	var id := _first_match()
	if id == 0:
		return
	var scroll: ScrollContainer = _pages[1].get_child(1)
	var view := scroll.get_global_rect()
	for other in _cells:
		if _matches(catalog[other]) and view.encloses(_cells[other].get_global_rect()):
			return
	scroll.ensure_control_visible(_cells[id])


func _show_catalog() -> void:
	var goal_ids := {}
	var g := goal()
	if g != 0:
		for n in client.build_tree(g):
			if not n.owned and not n.covered:
				goal_ids[n.id] = true
	var chosen := _chosen()
	for id in _cells:
		var it: Dictionary = catalog[id]
		var fits := _matches(it)
		var can := _affordable(id)
		_cells[id].show_as(_n(_price(id)), {
			"chosen": id == chosen, "owned": _holds(id), "goal": goal_ids.has(id), "affordable": can,
			"dim": (1.0 if can or _holds(id) else 0.72) if fits else 0.13,
		})
	for tag in _filter_buttons:
		_filter_buttons[tag].button_pressed = _filters.has(tag)
	_clear_filters.disabled = _filters.is_empty() and _search.text == ""


## ---- The pane -----------------------------------------------------------------------------------

func _make_detail() -> Control:
	var p := PanelContainer.new()
	p.custom_minimum_size = Vector2(DETAIL_W, 0)
	p.mouse_filter = Control.MOUSE_FILTER_PASS
	p.add_theme_stylebox_override("panel", UiTheme._box(UiTheme.INK_2, Color(0.2, 0.22, 0.27), 1, 5, Vector4(14, 12, 14, 14)))
	var v := _box(VBoxContainer.new(), 7)
	p.add_child(v)
	# The way back: always this line, so nothing below it moves.
	var nav := _box(HBoxContainer.new(), 8)
	nav.custom_minimum_size = Vector2(0, 36)
	_back = _button("‹ Back", _go_back)
	_back.add_theme_font_size_override("font_size", 14)
	nav.add_child(_back)
	_where = _label("", 13, UiTheme.DIM)
	_where.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_where.clip_text = true
	_where.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	nav.add_child(_where)
	_pin = _toggle("", "", _toggle_pin)
	_pin.custom_minimum_size = Vector2(124, 32)
	nav.add_child(_pin)
	v.add_child(nav)
	var head := _box(HBoxContainer.new(), 12)
	_head_icon = TextureRect.new()
	_head_icon.custom_minimum_size = Vector2(60, 60)
	_head_icon.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	head.add_child(_head_icon)
	var names := _box(VBoxContainer.new(), 0)
	names.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_head_name = _label("", 20, UiTheme.CREAM, true)
	_head_kind = _label("", 13, UiTheme.DIM)
	_head_cost = _label("", 15, ItemCell.GOLD, true)
	for l in [_head_name, _head_kind, _head_cost]:
		l.clip_text = true
		names.add_child(l)
	head.add_child(names)
	v.add_child(head)
	_text = RichTextLabel.new()
	_text.bbcode_enabled = true
	_text.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_text.custom_minimum_size = Vector2(0, 80)
	_text.mouse_filter = Control.MOUSE_FILTER_PASS
	_text.add_theme_font_size_override("normal_font_size", 15)
	_text.add_theme_font_size_override("bold_font_size", 15)
	_text.add_theme_font_override("bold_font", bold)
	v.add_child(_text)
	_tree_box = Control.new()
	_tree_box.custom_minimum_size = Vector2(0, TREE_LEVELS * NODE + (TREE_LEVELS - 1) * NODE_GAP.y + 20.0)
	_tree_box.mouse_filter = Control.MOUSE_FILTER_PASS
	_tree_box.draw.connect(_draw_tree)
	_tree_box.resized.connect(_place_tree)
	v.add_child(_tree_box)
	_into_label = Label.new()
	_into_label.theme_type_variation = "HeaderLabel"
	v.add_child(_into_label)
	_into_box = _box(HBoxContainer.new(), 6)
	_into_box.custom_minimum_size = Vector2(0, 40)
	v.add_child(_into_box)
	# An item without a recipe has no tree to show: what it builds into, by name, takes the
	# place of both, and its text the rest.
	_into_list = _box(VBoxContainer.new(), 6)
	_into_list.mouse_filter = Control.MOUSE_FILTER_PASS
	v.add_child(_into_list)
	_buy = _button("", func(): buy(_chosen()), "PrimaryButton")
	_buy.custom_minimum_size = Vector2(0, 46)
	_buy.clip_text = true
	v.add_child(_buy)
	return p


func _toggle_pin() -> void:
	if _goal == _root:
		_goal = 0
	else:
		_goal = _root
		_say("Building towards %s." % catalog[_root].name, false)
	refresh_now()


func _show_detail() -> void:
	if not catalog.has(_root):
		return
	_tree = client.build_tree(_root)
	if _node >= _tree.size():
		_node = 0
	var id := _chosen()
	var it: Dictionary = catalog[id]
	# The way back.
	if _node != 0:
		_back.text = "‹ %s" % catalog[_root].name
		_where.text = "a part of it"
	elif not _trail.is_empty():
		_back.text = "‹ %s" % catalog[_trail[-1][0]].name
		_where.text = "builds into this"
	_back.visible = _node != 0 or not _trail.is_empty()
	if not _back.visible:
		_where.text = "Click a part to look inside"
	# The item.
	_head_icon.texture = ItemIcons.icon(it)
	_head_name.text = it.name
	_head_name.add_theme_color_override("font_color", Color.html(ItemIcons.name_color(int(it.tier))))
	_head_kind.text = it.group + ("  ·  " + it["class"] if it["class"] != "" else "") + ("  ·  owned" if _holds(id) else "")
	var price := _price(id)
	_head_cost.text = "%s gold" % _n(it.cost) if price == it.cost else "%s gold  ·  %s left to pay" % [_n(it.cost), _n(price)]
	if _text_id != id:
		_text_id = id
		_text.clear()
		var parts := []
		for line in it.lines:
			var c: String = stat_colors.get(line.kind, "d6dbe2")
			if line.kind in ["passive", "active"]:
				var cut: int = line.text.find(":")
				parts.append("[color=#%s][b]%s[/b][/color][color=#c3c9d1]%s[/color]" % [c, line.text.left(cut), line.text.substr(cut)])
			else:
				parts.append("[color=#%s]%s[/color]" % [c, line.text])
		_text.append_text("\n".join(parts))
		_text.scroll_to_line(0)
	_show_tree()
	_show_into(it)
	var simple := _tree.size() == 1
	for c in [_tree_box, _into_label, _into_box]:
		c.visible = not simple
	_into_list.visible = simple
	if simple:
		_show_into_list(it)
	if simple and not _back.visible:
		_where.text = ""
	# The buttons: what they'd do, or why they can't.
	var mine := _goal == _root
	_pin.text = "★  Your goal" if mine else "☆  Set as goal"
	_pin.set_pressed_no_signal(mine)
	_pin.tooltip_text = "Stop building towards %s" % catalog[_root].name if mine else "Build towards %s: its parts light up, and the shop and the HUD say what to buy next" % catalog[_root].name
	_pin.disabled = catalog[_root].consumable or _holds(_root) and not mine
	var why := _why_not(id)
	_buy.disabled = why != ""
	_buy.text = "Buy  ·  %s gold" % _n(price) if why == "" else why


## The recipe tree: its shape changes only with the build; the looks follow what we hold.
func _show_tree() -> void:
	var shape := "%d" % _root
	if _tree_box.get_meta("shape", "") != shape:
		_tree_box.set_meta("shape", shape)
		for c in _tree_cells:
			c.queue_free()
		_tree_cells.clear()
		for i in _tree.size():
			var id: int = _tree[i].id
			var c := _cell(catalog.get(id, {}), NODE, true)
			c.picked.connect(func(): _node = i; _show())
			c.traded.connect(func(): buy(id))
			_tree_box.add_child(c)
			_tree_cells.append(c)
		_place_tree()
	for i in _tree.size():
		var n: Dictionary = _tree[i]
		var can := _affordable(n.id)
		var frame = null
		if n.owned:
			frame = ItemCell.GREEN
		elif can and not n.covered and _open:
			frame = ItemCell.GOLD
		_tree_cells[i].show_as("Owned" if n.owned else ("" if n.covered else _n(n.price)), {
			"chosen": i == _node, "owned": n.owned, "affordable": can, "frame": frame,
			"dim": 0.3 if n.covered else 1.0,
		})
	_tree_box.queue_redraw()


## Places the nodes: leaves side by side, each parent centered over its parts.
func _place_tree() -> void:
	if _tree_cells.is_empty() or _tree.size() != _tree_cells.size():
		return
	var kids := {}
	for i in _tree.size():
		kids[i] = []
		if _tree[i].parent >= 0:
			kids[_tree[i].parent].append(i)
	var at := {}
	var next := [0.0]
	var place := func(this: Callable, i: int) -> float:
		var x: float
		if kids[i].is_empty():
			x = next[0]
			next[0] += NODE + NODE_GAP.x
		else:
			var xs: Array = kids[i].map(func(k): return this.call(this, k))
			x = (xs[0] + xs[-1]) / 2.0
		at[i] = x
		return x
	place.call(place, 0)
	var left: float = (_tree_box.size.x - (next[0] - NODE_GAP.x)) / 2.0
	for i in _tree.size():
		_tree_cells[i].position = Vector2(roundf(left + at[i]), _tree[i].depth * (NODE + NODE_GAP.y))
	_tree_box.queue_redraw()


func _draw_tree() -> void:
	for i in _tree.size():
		var n: Dictionary = _tree[i]
		if n.parent < 0 or i >= _tree_cells.size():
			continue
		var a: Vector2 = _tree_cells[n.parent].position + Vector2(NODE / 2.0, NODE + 18.0)
		var c: Vector2 = _tree_cells[i].position + Vector2(NODE / 2.0, -2.0)
		var mid := (a.y + c.y) / 2.0
		var color := ItemCell.GREEN if n.owned else Color(0.78, 0.65, 0.38, 0.3 if n.covered else 0.8)
		_tree_box.draw_polyline(PackedVector2Array([a, Vector2(a.x, mid), Vector2(c.x, mid), c]), color, 1.5)


func _show_into(it: Dictionary) -> void:
	if _into_id != it.id:
		_into_id = it.id
		for c in _into_box.get_children():
			_into_box.remove_child(c)
			c.queue_free()
		for other in it.into:
			if not catalog.has(other):
				continue
			var id: int = other
			var c := _cell(catalog[id], minf(40.0, floorf((DETAIL_W - 28.0) / maxf(it.into.size(), 1.0) - 6.0)), false)
			c.picked.connect(func(): _choose_into(id))
			c.traded.connect(func(): buy(id))
			_into_box.add_child(c)
	_into_label.text = "BUILDS INTO" if _into_box.get_child_count() > 0 else "BUILDS INTO NOTHING ELSE"
	if it.consumable:
		_into_label.text = "USED WITH ITS KEY, 1–6"
	for c in _into_box.get_children():
		c.show_as("", {"owned": _holds(c.item.id), "frame": Color(1.0, 0.92, 0.65) if c.item.id == _root and _node != 0 else null})


## The same for an item without a recipe: a row per item, two across, with names and prices.
func _show_into_list(it: Dictionary) -> void:
	if _list_id == it.id:
		return
	_list_id = it.id
	for c in _into_list.get_children():
		_into_list.remove_child(c)
		c.queue_free()
	var head := Label.new()
	head.theme_type_variation = "HeaderLabel"
	head.text = _into_label.text
	_into_list.add_child(head)
	var grid := GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 6)
	_into_list.add_child(grid)
	for other in it.into:
		if not catalog.has(other):
			continue
		var id: int = other
		var row := _box(HBoxContainer.new(), 8)
		row.custom_minimum_size = Vector2(floorf((DETAIL_W - 28.0 - 10.0) / 2.0), 40)
		var c := _cell(catalog[id], 40.0, false)
		c.picked.connect(func(): _choose_into(id))
		c.traded.connect(func(): buy(id))
		row.add_child(c)
		var names := _box(VBoxContainer.new(), 0)
		names.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		names.alignment = BoxContainer.ALIGNMENT_CENTER
		names.add_child(_label(catalog[id].name, 13, UiTheme.CREAM))
		names.add_child(_label(_n(catalog[id].cost), 12, ItemCell.GOLD))
		for l in names.get_children():
			l.clip_text = true
			l.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		row.add_child(names)
		grid.add_child(row)


## ---- The goal, the inventory ----------------------------------------------------------------------

func _strip_panel() -> PanelContainer:
	var p := PanelContainer.new()
	p.mouse_filter = Control.MOUSE_FILTER_PASS
	p.add_theme_stylebox_override("panel", UiTheme._box(UiTheme.INK_2, Color(0.2, 0.22, 0.27), 1, 5, Vector4(10, 8, 10, 8)))
	return p


func _make_goal() -> Control:
	var p := _strip_panel()
	var h := _box(HBoxContainer.new(), 12)
	p.add_child(h)
	_goal_cell = _cell({}, 48.0, false)
	_goal_cell.picked.connect(func(): choose(goal()))
	_goal_cell.traded.connect(func(): buy(goal()))
	h.add_child(_goal_cell)
	var v := _box(VBoxContainer.new(), 2)
	v.custom_minimum_size = Vector2(212, 0)
	_goal_title = Label.new()
	_goal_title.theme_type_variation = "HeaderLabel"
	_goal_title.add_theme_font_size_override("font_size", 12)
	v.add_child(_goal_title)
	_goal_name = _label("", 15, UiTheme.CREAM, true)
	_goal_name.clip_text = true
	v.add_child(_goal_name)
	_goal_bar = ProgressBar.new()
	_goal_bar.show_percentage = false
	_goal_bar.custom_minimum_size = Vector2(0, 6)
	_goal_bar.add_theme_stylebox_override("background", UiTheme._box(Color(0.02, 0.025, 0.035), Color.TRANSPARENT, 0, 3, Vector4.ZERO))
	_goal_bar.add_theme_stylebox_override("fill", UiTheme._box(ItemCell.GREEN.darkened(0.15), Color.TRANSPARENT, 0, 3, Vector4.ZERO))
	v.add_child(_goal_bar)
	h.add_child(v)
	var parts := _box(VBoxContainer.new(), 2)
	parts.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_goal_left = _label("", 13, UiTheme.DIM)
	parts.add_child(_goal_left)
	_goal_parts = _box(HBoxContainer.new(), 5)
	_goal_parts.custom_minimum_size = Vector2(0, 32)
	parts.add_child(_goal_parts)
	h.add_child(parts)
	_goal_buy = _button("", quick_buy, "PrimaryButton")
	_goal_buy.custom_minimum_size = Vector2(236, 42)
	_goal_buy.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_goal_buy.clip_text = true
	h.add_child(_goal_buy)
	_goal_clear = _button("×", func(): _goal = 0; refresh_now())
	_goal_clear.custom_minimum_size = Vector2(30, 30)
	_goal_clear.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_goal_clear.tooltip_text = "Stop building towards it and follow the recommended build"
	h.add_child(_goal_clear)
	return p


func _show_goal() -> void:
	var g := goal()
	var it: Dictionary = catalog.get(g, {})
	_goal_cell.show_as("", {}, it)
	_goal_cell.modulate.a = 1.0 if g != 0 else 0.0
	_goal_buy.visible = g != 0
	_goal_title.text = "YOUR GOAL" if _goal != 0 else "NEXT IN THE RECOMMENDED BUILD"
	_goal_clear.modulate.a = 1.0 if _goal != 0 else 0.0
	_goal_clear.disabled = _goal == 0
	var ids := []
	if g == 0:
		_goal_name.text = "Your build is complete"
		_goal_left.text = "Swap something in from above if the match asks for it."
		_goal_bar.value = 100.0
	else:
		var left := _price(g)
		_goal_name.text = it.name
		_goal_bar.value = 100.0 * (1.0 - left / maxf(it.cost, 1.0))
		for n in client.build_tree(g):
			if n.parent >= 0 and not n.owned and not n.covered:
				ids.append(n.id)
		if left <= _gold:
			_goal_left.text = "You can finish it now for %s" % _n(left)
		else:
			_goal_left.text = "%s of %s gold to pay" % [_n(left), _n(it.cost)]
			if not ids.is_empty():
				_goal_left.text += "  ·  missing:"
	var sig := "%s" % [ids]
	if sig != _goal_parts_sig:
		_goal_parts_sig = sig
		for c in _goal_parts.get_children():
			_goal_parts.remove_child(c)
			c.queue_free()
		for id in ids:
			var c := _cell(catalog[id], 32.0, false)
			c.picked.connect(func(): choose(goal()); _look_at(id))
			c.traded.connect(func(): buy(id))
			_goal_parts.add_child(c)
	for c in _goal_parts.get_children():
		var can := _affordable(c.item.id)
		c.show_as("", {"dim": 1.0 if can else 0.5, "frame": ItemCell.GOLD if can else null})
	if _next.is_empty():
		_goal_buy.disabled = true
		var least := 1 << 30
		for id in ids + ([g] if g != 0 else []):
			least = mini(least, _price(id))
		_goal_buy.text = "" if g == 0 else ("%s gold to the next part" % _n(least - _gold) if least > _gold else _why_not(g))
	else:
		_goal_buy.disabled = not _open
		_goal_buy.text = "%s  ·  %s" % [catalog[_next.id].name, _n(_next.price)]
	_goal_buy.tooltip_text = "Buys the dearest part you can afford (%s)" % settings.primary_binding("quick_buy")


## Looks at the first `id` in the build shown.
func _look_at(id: int) -> void:
	for i in _tree.size():
		if _tree[i].id == id:
			_node = i
			_show()
			return


func _make_inventory() -> Control:
	var p := _strip_panel()
	var h := _box(HBoxContainer.new(), 6)
	p.add_child(h)
	_slots.clear()
	for slot in 6:
		var c := _cell({}, 44.0, false)
		c.picked.connect(func():
			choose(_held(slot))
			_sell_slot = slot
			_show())
		c.traded.connect(func(): _sell_item(slot))
		_slots.append(c)
		h.add_child(c)
	var gap := Control.new()
	gap.custom_minimum_size = Vector2(4, 0)
	h.add_child(gap)
	_sell = _button("Sell", func(): _sell_item(_sell_slot))
	_sell.custom_minimum_size = Vector2(112, 36)
	_sell.tooltip_text = "Sells the item chosen in your inventory for 70% (a right click on it does too)"
	_undo = _button("Undo", _undo_last)
	_undo.custom_minimum_size = Vector2(76, 36)
	_undo.tooltip_text = "Takes back your last purchase or sale. Leaving the shop makes them final."
	var space := Control.new()
	space.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	space.mouse_filter = Control.MOUSE_FILTER_PASS
	# Mayhem: a Stat Anvil, for late gold. On maps with a jungle: Barrier or Claim in F. On maps
	# with wards: the Warding Totem or the Sweeping Lens.
	_anvil = _button("", func(): client.buy_anvil(); _refresh = 0.0, "PrimaryButton")
	_spell = _button("", func():
		client.choose_spell(0 if _status.get("spell_f", 0) == 1 else 1)
		_refresh = 0.0)
	_spell.tooltip_text = "Swap your F spell. Claim (for junglers) strikes a monster or minion for true damage and heals you on monsters; Barrier shields you. A swap puts it on at least a 15 s cooldown."
	_trinket = _button("", func():
		client.choose_trinket(0 if _status.get("trinket", 0) == 1 else 1)
		_refresh = 0.0)
	_trinket.tooltip_text = "Swap your trinket. The Warding Totem places stealth wards (2 charges, one back every 2 min); the Sweeping Lens reveals and disables enemy stealth wards around you for 6 s (90 s cooldown). A swap leaves the new one unready for 30 s."
	for b in [_sell, _undo, space, _anvil, _spell, _trinket]:
		b.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		if b is Button:
			b.add_theme_font_size_override("font_size", 14)
		h.add_child(b)
	return p


func _show_inventory() -> void:
	var charges: Array = _status.get("charges", [])
	for slot in 6:
		var id := _held(slot)
		var it: Dictionary = catalog.get(id, {})
		var n: int = charges[slot] if slot < charges.size() else 0
		_slots[slot].show_as("", {"badge": "%d" % n if it.get("consumable", false) else "", "frame": Color(1.0, 0.92, 0.65) if slot == _sell_slot and id != 0 else null}, it)
	var sell_id := _held(_sell_slot) if _sell_slot >= 0 else 0
	_sell.disabled = sell_id == 0 or not _open
	_sell.text = "Sell" if sell_id == 0 else "Sell  ·  %s" % _n(client.sell_value(_sell_slot))
	_undo.disabled = not _open or not _status.get("can_undo", false)
	var jungle: bool = _status.get("jungle", false)
	_spell.visible = jungle
	var claim: bool = _status.get("spell_f", 0) == 1
	_spell.text = "F: %s  ⇄" % ("Claim" if claim else "Barrier")
	_spell.disabled = not _open
	_trinket.visible = _status.get("wards", false)
	var lens: bool = _status.get("trinket", 0) == 1
	_trinket.text = "%s: %s  ⇄" % [settings.primary_binding("trinket"), "Lens" if lens else "Totem"]
	_trinket.disabled = not _open
	_anvil.visible = _status.get("mayhem", false)
	if _anvil.visible:
		var level: int = _status.get("level", 1)
		var need: int = _status.get("anvil_level", 9)
		var cost: float = _status.get("anvil_cost", 750.0)
		_anvil.text = "Stat Anvil  ·  %s" % _n(roundi(cost))
		_anvil.disabled = not _open or level < need or _gold < cost or not _status.get("anvil_offer", []).is_empty()
		_anvil.tooltip_text = "From level %d: a Silver, Gold or Prismatic anvil offers three stats; keep one for the match.%s" % [need, "" if level >= need else "  (You're level %d.)" % level]


## ---- Showing it all ---------------------------------------------------------------------------------

func _show() -> void:
	if _cells.is_empty() or _status.is_empty():
		return
	_gold_label.text = _n(_gold)
	if _notice_for <= 0.0:
		_notice.text = "Open" if _open else "Just browsing: buy at your shop or fountain, or while dead"
		_notice.add_theme_color_override("font_color", ItemCell.GREEN if _open else UiTheme.DIM)
	_show_detail()
	_show_catalog()
	var chosen := _chosen()
	var g := goal()
	for row in _build_rows.values():
		for card in row.cards:
			var id: int = card.item.id
			card.show_as("%s gold" % _n(_price(id)), {
				"chosen": id == chosen, "owned": _holds(id), "affordable": _affordable(id), "goal": id == g,
				"why": card.get_meta("why"), "step": card.get_meta("step", 0),
				"paid": 1.0 - _price(id) / maxf(catalog[id].cost, 1.0),
			})
	_show_goal()
	_show_inventory()


## A word in the header: what a click did, or why it did nothing.
func _say(text: String, problem := true) -> void:
	if problem:
		refused.emit()
	if _notice == null:
		return
	_notice.text = text
	_notice.add_theme_color_override("font_color", Color(1.0, 0.55, 0.42) if problem else ItemCell.GREEN)
	_notice_for = 2.5


static func _n(v: int) -> String:
	return "%d,%03d" % [v / 1000, v % 1000] if v >= 1000 else "%d" % v


func _gui_input(e: InputEvent) -> void:
	if e is InputEventMouseButton and e.is_pressed() and (e as InputEventMouseButton).button_index == MOUSE_BUTTON_XBUTTON1:
		accept_event()
		_go_back()


## ---- The HUD's quick-buy strip ------------------------------------------------------------------------

## What the strip says under the goal, and whether it's something to do now: `[text, hint]`.
## With the gold in hand away from the shop, it says how to get there (the shop is at home).
func strip_note() -> Array:
	var none: bool = not _status.get("items", []).any(func(id): return id != 0)
	if not _next.is_empty() and _open and none:
		return ["Your first item. Shop: [%s]" % settings.primary_binding("toggle_shop"), true]
	if _next.is_empty() or _open:
		var short := _price(goal()) - _gold
		return ["%s gold to go" % _n(short) if short > 0 else "You can afford it", false]
	if at_home:
		return ["Shop: [%s]. Buy at its stand or the fountain" % settings.primary_binding("toggle_shop"), true]
	var home: String = settings.primary_binding("recall")
	if none:
		return ["Nothing bought yet! Go home to shop: [%s]" % home, true]
	if int(_next.id) == goal():
		return ["You can afford it. Go home: [%s]" % home, true]
	return ["%s: buy it at home [%s]" % [catalog[_next.id].name, home], true]


const CALL_S := 15.0                     # how long the strip calls us home for something…
const CALL_AGAIN_S := 90.0               # …and then leaves us alone
var _call_age := 0.0
var _drawn_ms := 0
var _called := 0                         # what for

## The note, and whether it's a call to act on now: one that has been up for a while is only the
## goal again, until it's worth calling anew.
func _note_now(delta: float) -> Array:
	var note := strip_note()
	if not note[1] or _open or at_home:
		if _open or at_home:
			_call_age = 0.0
			_called = 0
		return note
	if _called == 0:
		_called = int(_next.id)
	_call_age += delta
	if _call_age > CALL_AGAIN_S and int(_next.id) != _called:
		_call_age = 0.0
		_called = int(_next.id)
	return note if _call_age < CALL_S else ["%s gold" % _n(int(_gold)), false]


## Over the ability bar's right end: the goal, how far along it is, and the part our gold buys
## now. It lights up where it can be bought. Drawn by main on its overlay.
func draw_strip(ci: CanvasItem, bar: Rect2, lift: float, k: float, font: Font) -> void:
	strip_rect = Rect2()
	var g := goal()
	if visible or g == 0 or not catalog.has(g) or _prices.is_empty():
		return
	var it: Dictionary = catalog[g]
	# Buying is only offered where it can be done: elsewhere the strip is a dim note of the goal,
	# and says when the gold is there.
	var ready := not _next.is_empty() and _open
	var h := 44.0 * k
	var now := MatchClock.ms()
	var note := _note_now(clampf((now - _drawn_ms) / 1000.0, 0.0, 0.5))
	_drawn_ms = now
	var hint: bool = note[1]
	var note_size := roundi((13.0 if hint else 11.0) * k)      # a call has to be read in passing
	var text_w := maxf(126.0 * k, font.get_string_size(note[0], HORIZONTAL_ALIGNMENT_LEFT, -1, note_size).x + 2.0 * k)
	var w := (136.0 if ready else 56.0) * k + text_w
	var r := Rect2(bar.end.x - w, bar.position.y - h - 6.0 * k - lift, w, h)
	strip_rect = r
	var faint := 1.0 if _open or hint else 0.6
	Hud.panel(ci, r, k)
	if ready:
		var beat := 0.5 + 0.5 * sin(MatchClock.ms() / 260.0)
		ci.draw_rect(r, Color(ItemCell.GOLD, 0.35 + 0.5 * beat), false, 2.0 * k)
	var s := 32.0 * k
	var icon := Rect2(r.position + Vector2(6.0, 6.0) * k, Vector2(s, s))
	ci.draw_texture_rect(ItemIcons.icon(it), icon, false, Color(faint, faint, faint))
	var x := icon.end.x + 8.0 * k
	var left := _price(g)
	ci.draw_string(font, Vector2(x, r.position.y + 17.0 * k), it.name, HORIZONTAL_ALIGNMENT_LEFT, text_w, roundi(13.0 * k), Color(Hud.TEXT, faint))
	var track := Rect2(Vector2(x, r.position.y + 22.0 * k), Vector2(text_w, 4.0 * k))
	ci.draw_rect(track, Color(0, 0, 0, 0.6))
	ci.draw_rect(Rect2(track.position, Vector2(track.size.x * (1.0 - left / maxf(it.cost, 1.0)), track.size.y)), ItemCell.GREEN.darkened(0.1))
	ci.draw_string(font, Vector2(x, r.position.y + 38.0 * k), note[0], HORIZONTAL_ALIGNMENT_LEFT, text_w, note_size, ItemCell.GOLD if hint else Hud.DIM)
	if ready:
		# The part our gold buys: its icon, its price and, at the fountain, the key.
		var p := Rect2(Vector2(x + text_w + 8.0 * k, icon.position.y), Vector2(s, s))
		ci.draw_texture_rect(ItemIcons.icon(catalog[_next.id]), p, false)
		var tx := p.end.x + 5.0 * k
		ci.draw_string(font, Vector2(tx, r.position.y + 19.0 * k), _n(_next.price), HORIZONTAL_ALIGNMENT_LEFT, -1, roundi(13.0 * k), ItemCell.GOLD)
		ci.draw_string(font, Vector2(tx, r.position.y + 35.0 * k), "[%s]" % settings.primary_binding("quick_buy"), HORIZONTAL_ALIGNMENT_LEFT, -1, roundi(12.0 * k), Hud.TEXT)
