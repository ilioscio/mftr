extends VBoxContainer
## The Moveset step's browser (20 §8.2): what the champion has in each place along the top, and
## under it everything that could go there: an icon, a name, a line of what it does, and marks for
## what it's for, what it costs and what it needs. Pointing at a move shows it on the champion
## (`move_look.gd`) with its numbers; pressing takes it.
##
## This is the part that stays put; the rows go in `list`, which the creator's panel scrolls.

## A move is pointed at ("" for none): the stage plays it.
signal pointed(slot: String, id: String, row: Dictionary)
## Something was taken: rebuild the champion.
signal taken

const UI := preload("res://scripts/ui_theme.gd")
const Hud := preload("res://scripts/hud.gd")
const KitIcons := preload("res://scripts/kit_icons.gd")
const Tooltip := preload("res://scripts/ability_tooltip.gd")

const SLOTS := ["attack", "q", "w", "e", "r", "passive", "resource"]
const TITLES := {"attack": "Attack", "q": "Q", "w": "W", "e": "E", "r": "R", "passive": "Passive", "resource": "Resource"}
const ABOUT := {
	"attack": "How they fight between abilities. It brings the weapon, the way they stand and move, and their health.",
	"q": "The move you'll cast most.", "w": "The second of three.", "e": "The third of three.",
	"r": "The ultimate: the big one, seldom ready.",
	"passive": "Always on, nothing to press.",
	"resource": "What casting spends. Costless kits are fine, but dearer in Balance.",
	"kit": "A champion's whole kit in one go: attack, Q W E R. A good place to start changing things.",
}
## What a move is for (`moves::USES`): the filters, their names and colors.
const USES := [
	["damage", "Damage", Color(0.86, 0.36, 0.28)], ["control", "Control", Color(0.62, 0.44, 0.88)],
	["movement", "Movement", Color(0.30, 0.68, 0.46)], ["protection", "Protection", Color(0.30, 0.56, 0.86)],
	["summons", "Summons", Color(0.80, 0.58, 0.24)], ["ultimate", "Ultimates", Color(0.88, 0.74, 0.34)],
]
const USE_TIPS := {
	"damage": "Hurts enemies.", "control": "Stuns, holds, slows, throws or blocks the way.",
	"movement": "Gets you, or somebody else, somewhere.", "protection": "Shields, heals, blocks or hides.",
	"summons": "Puts something on the ground that fights or fools for you.", "ultimate": "The big ones. They go on R.",
}
const WEAPONS := {"bow": "Bow", "heavy": "Maul", "blades": "Twin blades", "staff": "Staff", "crossbow": "Crossbow", "spindle": "Spindle and distaff", "unarmed": "Fists"}
const HOT := Color(1.0, 0.62, 0.25)
const OFF := Color(0.95, 0.52, 0.42)
const ROW := 78.0

var creator: MftrCreator
var list: VBoxContainer              # where the rows go
var slot := "q"                      # what's being chosen ("kit" for whole kits)
var use := ""                        # the filter
var _last := "q"                     # where Ultimates came from
var _tiles := {}
var _rows: Array[Dictionary] = []    # {id, button, name, words, uses, refresh}
var _line: Label
var _sum: Label
var _find: LineEdit
var _chips: HFlowContainer
var _none: Label
var _back := {}                      # the kit before a whole one was taken
var _over := ""                      # the row under the cursor


func setup(c: MftrCreator, rows: VBoxContainer) -> void:
	creator = c
	list = rows
	add_theme_constant_override("separation", 8)
	var bar := HBoxContainer.new()
	bar.add_theme_constant_override("separation", 5)
	add_child(bar)
	for s in SLOTS:
		var b := Button.new()
		b.toggle_mode = true
		b.focus_mode = Control.FOCUS_NONE
		b.custom_minimum_size = Vector2(0, 74)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		_card(b)
		var v := VBoxContainer.new()
		v.set_anchors_preset(Control.PRESET_FULL_RECT)
		v.alignment = BoxContainer.ALIGNMENT_CENTER
		v.add_theme_constant_override("separation", 3)
		v.mouse_filter = Control.MOUSE_FILTER_IGNORE
		var icon := _icon_rect(40)
		icon.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		v.add_child(icon)
		var l := Label.new()
		l.text = TITLES[s]
		l.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		l.add_theme_font_size_override("font_size", 14 if s.length() == 1 else 12)
		l.add_theme_color_override("font_color", UI.CREAM if s.length() == 1 else UI.TEXT)
		l.mouse_filter = Control.MOUSE_FILTER_IGNORE
		v.add_child(l)
		b.add_child(v)
		b.pressed.connect(show_slot.bind(s))
		bar.add_child(b)
		_tiles[s] = {"button": b, "icon": icon}
	_line = Label.new()
	_line.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_line.custom_minimum_size = Vector2(200, 0)
	add_child(_line)
	_chips = HFlowContainer.new()
	_chips.add_theme_constant_override("h_separation", 5)
	_chips.add_theme_constant_override("v_separation", 5)
	add_child(_chips)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 10)
	_find = LineEdit.new()
	_find.placeholder_text = "Find a move…"
	_find.clear_button_enabled = true
	_find.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_find.text_changed.connect(func(_t): _sift())
	row.add_child(_find)
	_sum = Label.new()
	_sum.mouse_filter = Control.MOUSE_FILTER_STOP
	_sum.tooltip_text = "What the whole kit is worth, of the points every champion gets.\nA little over is allowed; Balance brings it down."
	row.add_child(_sum)
	add_child(row)
	show_slot(slot)


## Choose for `s`.
func show_slot(s: String) -> void:
	if s != "r" and s in SLOTS:
		_last = s
	slot = s
	_find.text = ""
	_over = ""
	pointed.emit(slot, "", {})
	# Ultimates are R's, and R's are ultimates: the filter follows the slot.
	if use == "ultimate" or not s in ["q", "w", "e", "r"]:
		use = ""
	for c in list.get_children():
		list.remove_child(c)
		c.queue_free()
	_rows.clear()
	match s:
		"passive": _passive_rows()
		"resource": _resource_rows()
		"kit": _kit_rows()
		_: _move_rows()
	_none = Label.new()
	_none.theme_type_variation = "HintLabel"
	_none.text = "Nothing like that goes here."
	list.add_child(_none)
	_build_chips()
	_sift()
	refresh()
	var scroll := list.get_parent().get_parent() as ScrollContainer
	if scroll != null:
		scroll.scroll_vertical = 0


## The kit changed: the tiles, the marks, the sum.
func refresh() -> void:
	for s in SLOTS:
		_tiles[s].button.set_pressed_no_signal(s == slot)
		var has := _has(s)
		_tiles[s].icon.texture = has.icon
		_tiles[s].button.tooltip_text = "%s: %s" % [TITLES[s], has.name]
	for r in _rows:
		r.refresh.call()
	_say()


## What's in place `s`: its name and icon.
func _has(s: String) -> Dictionary:
	if s == "passive":
		var p: String = creator.passive()
		for e in creator.passives():
			if e.id == p:
				return {"name": e.label, "icon": _passive_icon(p)}
		return {"name": "none", "icon": _passive_icon("")}
	if s == "resource":
		var r: String = creator.resource()
		for e in creator.resources():
			if e.id == r:
				return {"name": e.label, "icon": _resource_icon(r)}
		return {"name": "costless", "icon": _resource_icon("")}
	var on: String = creator.move_on(s)
	for m in creator.move_library(s):
		if m.id == on:
			return {"name": _name(m), "icon": move_icon(m)}
	return {"name": "", "icon": null}


static func _name(m: Dictionary) -> String:
	return WEAPONS.get(m.weapon, "Fists") if m.has("weapon") else String(m.name)


static func use_color(m: Dictionary) -> Color:
	for u in USES:
		if not m.uses.is_empty() and u[0] == m.uses[0]:
			return u[2]
	return UI.DIM


static func move_icon(m: Dictionary) -> Texture2D:
	if m.has("weapon"):
		return Hud.ability_icon("arms.%s" % m.weapon, Color(0.55, 0.5, 0.42))
	return Hud.ability_icon(m.id if KitIcons.GLYPHS.has(m.id) else m.kind, use_color(m))


static func _passive_icon(id: String) -> Texture2D:
	return Hud.ability_icon("passive.%s" % id if id != "" else "passive.none", HOT if id == "furnace" else Color(0.45, 0.42, 0.6))


static func _resource_icon(id: String) -> Texture2D:
	var c: Color = {"mana": Color(0.25, 0.5, 0.9), "energy": Color(0.9, 0.78, 0.3), "rage": Color(0.85, 0.3, 0.2),
		"health": Color(0.4, 0.75, 0.35)}.get(id, Color(0.4, 0.43, 0.48))
	return Hud.ability_icon("resource.%s" % (id if id != "" else "none"), c)


# --- What's under the tiles --------------------------------------------------------------------

func _say() -> void:
	if slot == "kit":
		_line.text = ABOUT.kit
	else:
		var text: String = ABOUT[slot]
		var i := ["q", "w", "e", "r"].find(slot)
		if i >= 0:
			var cost: float = creator.slot_costs()[i]
			if cost > 0.0:
				text += " Costs %d %s." % [cost, _has("resource").name.to_lower()]
		_line.text = text
	_line.theme_type_variation = "HintLabel"
	var p: Dictionary = creator.price()
	var now := roundi(p.total)
	var next := now
	for r in _rows:
		if r.id == _over and r.has("total"):
			next = roundi(r.total)
	_sum.text = "%d / %d points" % [now, p.budget] if next == now else "%d → %d / %d points" % [now, next, p.budget]
	_sum.add_theme_color_override("font_color", OFF if next > p.cap else (HOT if next > p.budget else UI.DIM))


func _build_chips() -> void:
	for c in _chips.get_children():
		_chips.remove_child(c)
		c.queue_free()
	_find.visible = slot in ["attack", "q", "w", "e", "r"]
	if slot in ["q", "w", "e", "r"]:
		_chip("", "All", UI.TEXT)
		for u in USES:
			if u[0] == "ultimate" or _rows.any(func(r): return u[0] in r.uses):
				_chip(u[0], u[1], u[2])
	var kits := Button.new()
	kits.text = "Whole kits…" if slot != "kit" else "Back to single moves"
	kits.focus_mode = Control.FOCUS_NONE
	kits.tooltip_text = ABOUT.kit
	kits.add_theme_font_size_override("font_size", 13)
	kits.pressed.connect(func(): show_slot(_last if slot == "kit" else "kit"))
	_chips.add_child(kits)
	if slot == "kit" and not _back.is_empty():
		var undo := Button.new()
		undo.text = "Put my kit back"
		undo.focus_mode = Control.FOCUS_NONE
		undo.add_theme_font_size_override("font_size", 13)
		undo.pressed.connect(_put_back)
		_chips.add_child(undo)


func _chip(id: String, text: String, color: Color) -> void:
	var b := Button.new()
	b.text = text
	b.toggle_mode = true
	b.focus_mode = Control.FOCUS_NONE
	b.button_pressed = id == use or (id == "ultimate" and slot == "r")
	b.tooltip_text = USE_TIPS.get(id, "")
	b.set_meta("use", id)
	b.add_theme_font_size_override("font_size", 13)
	var m := Vector4(9, 4, 9, 4)
	b.add_theme_stylebox_override("normal", UI._box(UI.INK_2, Color(color, 0.45), 1, 10, m))
	b.add_theme_stylebox_override("hover", UI._box(UI.SLATE, color, 1, 10, m))
	for state in ["pressed", "hover_pressed"]:
		b.add_theme_stylebox_override(state, UI._box(Color(color.darkened(0.55), 1.0), color, 1, 10, m))
	b.pressed.connect(filter.bind(id))
	_chips.add_child(b)


## Only the moves for `id` ("" all). Ultimates live on R: that filter goes there, and back.
func filter(id: String) -> void:
	if id == "ultimate":
		use = ""
		show_slot("r" if slot != "r" else (_last if _last in ["q", "w", "e"] else "q"))
		return
	use = "" if use == id else id
	for c in _chips.get_children():
		if c.has_meta("use"):
			c.set_pressed_no_signal(c.get_meta("use") == use or (c.get_meta("use") == "ultimate" and slot == "r"))
	_sift()


func _sift() -> void:
	var words := _find.text.to_lower().split(" ", false)
	var any := false
	for r in _rows:
		var on: bool = use == "" or use in r.uses
		for w in words:
			on = on and r.words.contains(w)
		r.button.visible = on
		any = any or on
	_none.visible = not any


# --- Rows --------------------------------------------------------------------------------------

func _move_rows() -> void:
	var moves: Array = creator.move_library(slot)
	# What's on first, then by what they're for, the lightest on the points first.
	var on_now: String = creator.move_on(slot)
	var rank := func(m: Dictionary) -> float:
		if m.id == on_now:
			return -1.0
		for i in USES.size():
			if USES[i][0] == m.uses[0]:
				return i * 1000.0 + float(m.points)
		return 1e6
	moves.sort_custom(func(a, b): return rank.call(a) < rank.call(b))
	for m in moves:
		var about: String = m.get("about", "")
		if m.has("weapon"):
			about = "%s, reach %d. A blow of %d every %.1f s, on a body of %d health." % ["Close up" if m.melee else "From afar", m.range, m.damage, m.period, m.health]
		var whose := "as %s" % m.from if m.has("weapon") else ("%s's" % m.from if m.from != "" else "")
		var row := _row(m.id, move_icon(m), _name(m), whose, about, m.uses)
		row.total = m.total
		row.words += " " + " ".join(m.uses)
		var marks: HBoxContainer = row.marks
		row.refresh = func():
			var on: bool = creator.move_on(slot) == m.id
			row.button.set_pressed_no_signal(on)
			for c in marks.get_children():
				marks.remove_child(c)
				c.queue_free()
			for s in ["q", "w", "e", "r"]:
				if s != slot and creator.move_on(s) == m.id:
					_mark(marks, "on %s" % s.to_upper(), UI.GOLD, "The champion has it already.")
			if m.get("hot", false):
				match creator.passive():
					"furnace": _mark(marks, "white-hot", HOT, "Has a white-hot version, and your Furnace passive heats it.")
					"": _mark(marks, "brings Furnace", HOT, "Has a white-hot version. Taking it gives you the Furnace passive, which heats it.")
					_: _mark(marks, "white-hot needs Furnace", HOT.darkened(0.15), "Has a white-hot version that only the Furnace passive brings on.\nIt works without, but never glows.")
			if m.get("needs", "") == "puppets":
				var has := _kit_has("puppets", m)
				_mark(marks, "has puppets" if has else "needs puppets", UI.DIM if has else OFF,
					"Pulls on what your other moves raise: Raise or Curtain Call.")
			elif m.get("needs", "") == "effigies":
				var has := _kit_has("effigies", m)
				_mark(marks, "has doubles" if has else "needs doubles", UI.DIM if has else OFF, "Trades places with a double: something has to make one.")
			if m.has("cooldown"):
				_mark(marks, "%s s" % String.num(m.cooldown, 1).trim_suffix(".0"), UI.DIM, "Cooldown at rank 1.", "cooldown")
				_mark(marks, ("1 pt" if roundi(m.points) == 1 else "%d pts" % roundi(m.points)), UI.DIM, "What it takes of the champion's 100 points.")
		row.button.pressed.connect(func():
			creator.set_move(slot, m.id)
			_taken())


## Whether the rest of the kit has what move `m` leans on, as it is now.
func _kit_has(_what: String, m: Dictionary) -> bool:
	for now in creator.move_library(slot):
		if now.id == m.id:
			return now.has
	return false


func _passive_rows() -> void:
	for p in [{"id": "", "label": "None", "hint": "Nothing extra. Leaves the most points for the moves."}] + Array(creator.passives()):
		var row := _row(p.id, _passive_icon(p.id), p.label, "", p.hint, [])
		row.refresh = func():
			row.button.set_pressed_no_signal(creator.passive() == p.id)
			for c in row.marks.get_children():
				row.marks.remove_child(c)
				c.queue_free()
			if p.id == "furnace":
				var n := _hot_moves()
				_mark(row.marks, "heats %d of your moves" % n if n > 0 else "needs a white-hot move", HOT if n > 0 else OFF,
					"Moves marked with a flame have a white-hot version: Jab, Flashover, Afterglow, Kindle.")
		row.button.pressed.connect(func():
			creator.set_passive(p.id)
			_taken())


func _hot_moves() -> int:
	var n := 0
	for s in ["q", "w", "e"]:
		var on: String = creator.move_on(s)
		n += int(creator.move_info(s, on).has("hot"))
	return n


func _resource_rows() -> void:
	for r in [{"id": "", "label": "None (costless)", "hint": "Only cooldowns hold the abilities back.", "costs": []}] + Array(creator.resources()):
		var row := _row(r.id, _resource_icon(r.id), r.label, "", r.hint, [])
		if not r.costs.is_empty():
			_mark(row.marks, "Q %d · W %d · E %d · R %d" % [r.costs[0], r.costs[1], r.costs[2], r.costs[3]], UI.DIM, "What each cast spends.")
		row.refresh = func(): row.button.set_pressed_no_signal(creator.resource() == r.id)
		row.button.pressed.connect(func():
			creator.set_resource(r.id)
			_taken())


func _kit_rows() -> void:
	for k in creator.kits():
		var names: Array = []
		var icons: Array = []
		for s in ["q", "w", "e", "r"]:
			for m in creator.move_library(s):
				if m.id == "%s.%s" % [k.to_lower(), s]:
					names.append(m.name)
					icons.append(move_icon(m))
		var row := _row(k, null, k, "", ", ".join(names), [])
		for t in icons:
			var i := _icon_rect(30)
			i.texture = t
			row.marks.add_child(i)
		row.refresh = func(): row.button.set_pressed_no_signal(creator.kit() == k)
		row.button.pressed.connect(func():
			if _back.is_empty():
				_back = {"passive": creator.passive(), "resource": creator.resource()}
				for s in ["attack", "q", "w", "e", "r"]:
					_back[s] = creator.move_on(s)
			creator.set_kit(k)
			# Its weapon too: the attack's hands hold it.
			creator.set_move("attack", "%s.attack" % k.to_lower())
			_build_chips()
			_taken())


func _put_back() -> void:
	for s in ["attack", "q", "w", "e", "r"]:
		creator.set_move(s, _back[s])
	creator.set_passive(_back.passive)
	creator.set_resource(_back.resource)
	_back = {}
	_build_chips()
	_taken()


func _taken() -> void:
	refresh()
	taken.emit()


## A row: its icon, name, whose it is and marks on the first line, what it does under them.
func _row(id: String, icon: Texture2D, title: String, whose: String, about: String, uses: Array) -> Dictionary:
	var b := Button.new()
	b.toggle_mode = true
	b.custom_minimum_size = Vector2(0, ROW)
	b.clip_contents = true
	_card(b)
	var h := HBoxContainer.new()
	h.set_anchors_preset(Control.PRESET_FULL_RECT)
	h.offset_left = 10
	h.offset_right = -10
	h.offset_top = 7
	h.offset_bottom = -7
	h.add_theme_constant_override("separation", 12)
	h.mouse_filter = Control.MOUSE_FILTER_IGNORE
	b.add_child(h)
	if icon != null:
		var i := _icon_rect(48)
		i.texture = icon
		i.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		h.add_child(i)
	var v := VBoxContainer.new()
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	v.alignment = BoxContainer.ALIGNMENT_CENTER
	v.add_theme_constant_override("separation", 1)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	h.add_child(v)
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 7)
	top.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(top)
	var name_l := Label.new()
	name_l.text = title
	name_l.add_theme_color_override("font_color", UI.CREAM)
	name_l.mouse_filter = Control.MOUSE_FILTER_IGNORE
	top.add_child(name_l)
	var whose_l := Label.new()
	whose_l.text = whose
	whose_l.theme_type_variation = "HintLabel"
	whose_l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	whose_l.clip_text = true
	whose_l.mouse_filter = Control.MOUSE_FILTER_IGNORE
	top.add_child(whose_l)
	var marks := HBoxContainer.new()
	marks.add_theme_constant_override("separation", 8)
	marks.mouse_filter = Control.MOUSE_FILTER_IGNORE
	top.add_child(marks)
	var about_l := Label.new()
	about_l.text = about
	about_l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	about_l.max_lines_visible = 2
	about_l.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	about_l.add_theme_font_size_override("font_size", 13)
	about_l.add_theme_color_override("font_color", Color(0.68, 0.72, 0.77))
	about_l.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(about_l)
	list.add_child(b)
	var row := {"id": id, "button": b, "marks": marks, "uses": uses, "refresh": func(): pass,
		"words": ("%s %s %s" % [title, whose, about]).to_lower()}
	b.mouse_entered.connect(_point.bind(row))
	b.focus_entered.connect(_point.bind(row))
	b.mouse_exited.connect(func():
		if _over == id:
			_point({}))
	_rows.append(row)
	return row


func _point(row: Dictionary) -> void:
	_over = row.get("id", "")
	_say()
	pointed.emit(slot, _over if slot in ["attack", "q", "w", "e", "r"] else "", row)


func _mark(into: HBoxContainer, text: String, color: Color, tip: String, icon := "") -> void:
	if icon != "":
		var i := _icon_rect(14)
		i.texture = Tooltip.icon(icon)
		i.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		into.add_child(i)
	var l := Label.new()
	l.text = text
	l.tooltip_text = tip
	l.mouse_filter = Control.MOUSE_FILTER_PASS
	l.add_theme_font_size_override("font_size", 13)
	l.add_theme_color_override("font_color", color)
	into.add_child(l)


static func _icon_rect(px: float) -> TextureRect:
	var i := TextureRect.new()
	i.custom_minimum_size = Vector2(px, px)
	i.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	i.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	i.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return i


static func _card(b: Button) -> void:
	var m := Vector4(8, 6, 8, 6)
	var on := UI._box(UI.SLATE_HI, UI.GOLD, 1, 6, m)
	b.add_theme_stylebox_override("normal", UI._box(UI.INK_2, Color(0.2, 0.22, 0.26), 1, 6, m))
	b.add_theme_stylebox_override("hover", UI._box(UI.SLATE, UI.CREAM, 1, 6, m))
	b.add_theme_stylebox_override("pressed", on)
	b.add_theme_stylebox_override("hover_pressed", on)
