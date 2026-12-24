extends Control
## Play vs bots (13 §9): the mode, the map, how well the bots play and the champion, all on one
## screen, as last chosen. Play starts the match; Esc goes back.

signal play
signal closed

const Solo := preload("res://scripts/solo.gd")
const UiTheme := preload("res://scripts/ui_theme.gd")
const WIDTH := 1080.0
const FACE := 78.0

var solo                                # solo.gd: the choices
var portraits                           # portraits.gd
var champions: PackedStringArray
var files := []                         # the creator's champion files

var _panel: PanelContainer
var _maps: HFlowContainer
var _tier_hint: Label
var _summary: Label
var _faces := {}                        # champion -> its card's TextureRect
var _groups := {}                       # name -> ButtonGroup
var _play: Button


func setup(s, p, names: PackedStringArray, saved: Array) -> void:
	solo = s
	portraits = p
	champions = names
	files = saved


func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_STOP
	_panel = PanelContainer.new()
	_panel.custom_minimum_size = Vector2(WIDTH, 0)
	add_child(_panel)
	var margin := MarginContainer.new()
	for side in ["left", "right", "top", "bottom"]:
		margin.add_theme_constant_override("margin_" + side, 28)
	_panel.add_child(margin)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	margin.add_child(v)
	v.add_child(_label("Play vs bots", "TitleLabel"))
	v.add_child(_label("You and a team of bots, on your own computer. No server or account needed.", "HintLabel"))

	v.add_child(_header("MODE"))
	var modes := HBoxContainer.new()
	modes.add_theme_constant_override("separation", 8)
	v.add_child(modes)
	for m in Solo.MODES:
		modes.add_child(_mode_card(m))
	v.add_child(_header("MAP"))
	_maps = HFlowContainer.new()
	_maps.add_theme_constant_override("h_separation", 8)
	v.add_child(_maps)
	_show_maps()

	v.add_child(_header("BOTS"))
	var tiers := HBoxContainer.new()
	tiers.add_theme_constant_override("separation", 8)
	v.add_child(tiers)
	for i in Solo.TIERS.size():
		var b := _choice("tier", Solo.TIERS[i], solo.tier == i, func(): solo.tier = i)
		b.custom_minimum_size = Vector2(130, 38)
		b.mouse_entered.connect(func(): _tier_hint.text = Solo.TIER_HINTS[i])
		b.mouse_exited.connect(_refresh)
		tiers.add_child(b)
	_tier_hint = _label("", "HintLabel")
	_tier_hint.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_tier_hint.size_flags_vertical = Control.SIZE_FILL
	tiers.add_child(_tier_hint)

	v.add_child(_header("CHAMPION"))
	var grid := HFlowContainer.new()
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 8)
	grid.add_child(_face("", "Random"))
	for n in champions:
		grid.add_child(_face(n, n))
	for f in files:
		grid.add_child(_face(f, Solo.champion_label(f)))
	# A dozen fit without scrolling; a creator with a shelf of their own scrolls.
	if champions.size() + files.size() + 1 > 22:
		var scroll := ScrollContainer.new()
		scroll.custom_minimum_size = Vector2(0, (FACE + 34.0) * 2.0)
		scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
		grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		scroll.add_child(grid)
		v.add_child(scroll)
	else:
		v.add_child(grid)

	var gap := Control.new()
	gap.custom_minimum_size = Vector2(0, 4)
	v.add_child(gap)
	var foot := HBoxContainer.new()
	foot.add_theme_constant_override("separation", 14)
	v.add_child(foot)
	var back := Button.new()
	back.text = "Back"
	back.custom_minimum_size = Vector2(120, 52)
	back.pressed.connect(_close)
	foot.add_child(back)
	_summary = _label("", "HintLabel")
	_summary.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_summary.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_summary.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_summary.size_flags_vertical = Control.SIZE_FILL
	_summary.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	foot.add_child(_summary)
	_play = Button.new()
	_play.text = "Play"
	_play.theme_type_variation = "PrimaryButton"
	_play.add_theme_font_size_override("font_size", 22)
	_play.custom_minimum_size = Vector2(240, 52)
	_play.pressed.connect(_start)
	foot.add_child(_play)

	portraits.rendered.connect(_on_portrait)
	portraits.prepare(Array(champions))
	resized.connect(_place)
	_panel.resized.connect(_place)
	_refresh()
	_place()
	_play.grab_focus.call_deferred()


func _unhandled_input(event: InputEvent) -> void:
	if event.is_action_pressed("ui_cancel"):
		get_viewport().set_input_as_handled()
		_close()


func _close() -> void:
	solo.save_choices()
	closed.emit()
	queue_free()


func _start() -> void:
	solo.save_choices()
	play.emit()
	queue_free()


## Centered, and shrunk to fit a small window at a big HUD scale.
func _place() -> void:
	var fit := minf(1.0, minf(size.x / maxf(_panel.size.x, 1.0), size.y / maxf(_panel.size.y, 1.0)))
	_panel.scale = Vector2(fit, fit)
	_panel.position = ((size - _panel.size * fit) / 2.0).max(Vector2.ZERO)


func _label(text: String, variation := "") -> Label:
	var l := Label.new()
	l.text = text
	l.theme_type_variation = variation
	return l


func _header(text: String) -> Label:
	var l := _label(text, "HeaderLabel")
	l.custom_minimum_size = Vector2(0, 28)
	l.vertical_alignment = VERTICAL_ALIGNMENT_BOTTOM
	return l


## One of a set: the chosen one is lit in gold.
func _choice(group: String, text: String, on: bool, chosen: Callable) -> Button:
	if not _groups.has(group):
		_groups[group] = ButtonGroup.new()
	var b := Button.new()
	b.text = text
	b.toggle_mode = true
	b.button_group = _groups[group]
	b.button_pressed = on
	for state in ["pressed", "hover_pressed"]:
		b.add_theme_stylebox_override(state, UiTheme._box(Color(0.3, 0.23, 0.09), UiTheme.GOLD if state == "pressed" else UiTheme.CREAM, 2, 4))
	b.pressed.connect(func():
		chosen.call()
		_refresh())
	return b


func _mode_card(m: Dictionary) -> Button:
	var b := _choice("mode", "", solo.mode == m.id, func():
		if solo.mode != m.id:
			solo.mode = m.id
			solo.map = ""
			_show_maps())
	b.custom_minimum_size = Vector2(0, 122)
	b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT, Control.PRESET_MODE_MINSIZE, 12)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	b.add_child(v)
	var name := _label(m.name, "TitleLabel")
	name.add_theme_font_size_override("font_size", 19)
	name.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(name)
	var text := _label(m.text)
	text.add_theme_font_size_override("font_size", 13)
	text.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	text.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(text)
	return b


func _show_maps() -> void:
	for c in _maps.get_children():
		_maps.remove_child(c)
		c.queue_free()
	_groups.erase("map")
	var list: Array = Solo.maps(solo.mode)
	for m in list:
		var b := _choice("map", m.name, solo.map == m.path, func(): solo.map = m.path)
		b.custom_minimum_size = Vector2(130, 38)
		b.disabled = m.problem != ""
		b.tooltip_text = "Can't be played yet: %s" % m.problem if m.problem != "" else ("" if m.path == "" else "Your map, from the map editor")
		_maps.add_child(b)
	if list.size() == 1:
		var note := _label("Maps you make in the map editor for this mode show up here.", "HintLabel")
		note.custom_minimum_size = Vector2(0, 38)
		note.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		_maps.add_child(note)


## A champion to pick: the portrait over the name.
func _face(id: String, label: String) -> Button:
	var b := _choice("champion", "", solo.champion == id, func(): solo.champion = id)
	b.custom_minimum_size = Vector2(FACE, FACE + 24.0)
	b.tooltip_text = "Your champion, from the creator" if Solo.is_file(id) else ("A different one every match" if id == "" else "")
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT, Control.PRESET_MODE_MINSIZE, 4)
	v.add_theme_constant_override("separation", 0)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	b.add_child(v)
	if id == "" or Solo.is_file(id):
		var mark := _label("?" if id == "" else "★", "TitleLabel")
		mark.add_theme_font_size_override("font_size", 38)
		mark.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		mark.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		mark.size_flags_vertical = Control.SIZE_EXPAND_FILL
		mark.mouse_filter = Control.MOUSE_FILTER_IGNORE
		v.add_child(mark)
	else:
		var face := TextureRect.new()
		face.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		face.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
		face.size_flags_vertical = Control.SIZE_EXPAND_FILL
		face.mouse_filter = Control.MOUSE_FILTER_IGNORE
		face.texture = portraits.portrait(id, "bust")
		v.add_child(face)
		_faces[id] = face
	var name := _label(label)
	name.add_theme_font_size_override("font_size", 13)
	name.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	name.clip_text = true
	name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	name.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(name)
	return b


func _on_portrait(champion: String) -> void:
	if _faces.has(champion):
		_faces[champion].texture = portraits.portrait(champion, "bust")


func _refresh() -> void:
	_tier_hint.text = Solo.TIER_HINTS[solo.tier]
	_summary.text = solo.summary()
