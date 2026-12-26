extends Control
## The champion catalog (28): who everyone is and what they can do. The champion stands large on
## the backdrop's stage, lit for it, to turn and look at closely; each ability is there with its
## numbers at every rank and a live demonstration, played by the game itself. All of it is read
## from the champions' own data (`champion_about`), so it follows every change to a kit and shows
## the player's own champions as well as ours.
##
## Keyboard: P and the abilities' own keys open an ability, A the champion; Esc goes back to the champion, then out.

const Demo := preload("res://scripts/demo.gd")
const AbilityTooltip := preload("res://scripts/ability_tooltip.gd")
const Hud := preload("res://scripts/hud.gd")
const KitIcons := preload("res://scripts/kit_icons.gd")
const Solo := preload("res://scripts/solo.gd")
const UiTheme := preload("res://scripts/ui_theme.gd")
const DIFFICULTY := ["", "Easy to pick up", "Takes some practice", "Hard to master"]
const WARM_UP_S := 0.8                   # after the page is up, before the demonstrations' stage is set

var front                                # front.gd: its parts, its host and stage
var shown := ""                          # the champion, by name
var file := ""                           # …and the file it's from ("" for ours)
var tab := 0                             # 0 the champion, 1 the passive, 2 to 5 Q W E R

var _about := {}
var _name: Label
var _class: Label
var _pips: Control
var _hook: Label
var _tabs := []                          # the six buttons
var _keys := ["A", "P"]                  # …and what opens each: the player's own keys for abilities
var _body: VBoxContainer                 # what the tab says
var _scroll: ScrollContainer
var _pad: Control                        # over the champion: drag to turn it, the wheel to come closer
var _hint: Label
var _screen: PanelContainer              # the demonstration's frame
var _hold: Control
var _say: Label
var _along: ColorRect                    # how far into the scene it is
var _waiting: Label
var _demo: Node
var _age := 0.0
var _dragged := 0.0


func setup(front_, champion: String, from: String) -> void:
	front = front_
	shown = champion
	file = from
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _ready() -> void:
	for i in 4:
		_keys.append(front.host.settings.primary_binding(front.host.SLOT_ACTIONS[i]))
	var size_: Vector2 = front._canvas.size
	var tight := size_.y < 860.0
	var strip_h := 100.0 if tight else 122.0
	var left_w := clampf(size_.x * 0.33, 470.0, 640.0)
	var bottom := 22.0 + strip_h + 18.0

	var col := VBoxContainer.new()
	col.set_anchors_and_offsets_preset(Control.PRESET_LEFT_WIDE)
	col.offset_left = 40
	col.offset_right = 40 + left_w
	col.offset_top = 20 if tight else 32
	col.offset_bottom = -bottom
	col.add_theme_constant_override("separation", 6)
	col.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(col)
	front._reach = col.offset_right
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 16)
	top.mouse_filter = Control.MOUSE_FILTER_IGNORE
	col.add_child(top)
	var back: Button = front._button("‹", front.back)
	back.tooltip_text = "Back (Esc)"
	back.custom_minimum_size = Vector2(48, 48)
	back.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	back.add_theme_font_size_override("font_size", 26)
	top.add_child(back)
	var who := VBoxContainer.new()
	who.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	who.add_theme_constant_override("separation", -2)
	who.mouse_filter = Control.MOUSE_FILTER_IGNORE
	top.add_child(who)
	_name = front._label("", "TitleLabel")
	_name.add_theme_font_size_override("font_size", 42 if tight else 52)
	_name.clip_text = true
	who.add_child(_name)
	var kind := HBoxContainer.new()
	kind.add_theme_constant_override("separation", 12)
	kind.mouse_filter = Control.MOUSE_FILTER_IGNORE
	who.add_child(kind)
	_class = front._label("")
	_class.add_theme_color_override("font_color", UiTheme.GOLD)
	_class.add_theme_font_size_override("font_size", 16)
	kind.add_child(_class)
	_pips = Control.new()
	_pips.custom_minimum_size = Vector2(54, 16)
	_pips.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_pips.mouse_filter = Control.MOUSE_FILTER_PASS
	_pips.draw.connect(_draw_pips)
	kind.add_child(_pips)
	_hook = front._text("")
	_hook.add_theme_font_size_override("font_size", 16 if tight else 18)
	_hook.add_theme_color_override("font_color", UiTheme.CREAM)
	front._gap(col, 4)
	col.add_child(_hook)
	front._gap(col, 6)

	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	col.add_child(row)
	for i in 6:
		row.add_child(_tab_button(i, 60.0 if tight else 68.0))
	front._gap(col, 4)
	_scroll = ScrollContainer.new()
	_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	col.add_child(_scroll)
	_body = VBoxContainer.new()
	_body.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_body.add_theme_constant_override("separation", 8)
	_body.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_scroll.add_child(_body)

	# The champion's side of the page: the stage shows through it, or the demonstration covers it.
	_pad = Control.new()
	_pad.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_pad.offset_left = col.offset_right + 28
	_pad.offset_right = -40
	_pad.offset_top = 32
	_pad.offset_bottom = -bottom
	_pad.mouse_default_cursor_shape = Control.CURSOR_DRAG
	_pad.gui_input.connect(_on_pad)
	add_child(_pad)
	_hint = front._label("Drag to turn  ·  wheel to come closer  ·  click for a move", "HintLabel")
	_hint.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	_hint.offset_top = -26
	_hint.offset_bottom = 0
	_hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	front._outline(_hint)
	_pad.add_child(_hint)
	front._coming = front._coming_label()
	front._coming.set_anchors_and_offsets_preset(Control.PRESET_HCENTER_WIDE)
	front._coming.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_pad.add_child(front._coming)

	_screen = PanelContainer.new()
	_screen.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_screen.offset_left = _pad.offset_left
	_screen.offset_right = _pad.offset_right
	_screen.offset_top = _pad.offset_top
	_screen.offset_bottom = _pad.offset_bottom
	var frame: StyleBoxFlat = UiTheme._box(Color(0.03, 0.04, 0.055), UiTheme.RIM, 2, 8, Vector4(2, 2, 2, 2))
	frame.shadow_color = Color(0, 0, 0, 0.5)
	frame.shadow_size = 18
	_screen.add_theme_stylebox_override("panel", frame)
	_screen.visible = false
	add_child(_screen)
	_hold = Control.new()
	_hold.clip_contents = true
	_hold.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_screen.add_child(_hold)
	_waiting = front._label("Setting the scene…", "HintLabel")
	_waiting.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_waiting.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_waiting.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_hold.add_child(_waiting)
	var shade: TextureRect = front._shade(Vector2(0.5, 0), Vector2(0.5, 1), [[0.0, 0.0], [0.45, 0.62], [1.0, 0.9]])
	front.remove_child(shade)
	shade.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	shade.offset_top = -86
	shade.offset_bottom = 0
	_hold.add_child(shade)
	_say = front._label("")
	_say.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	_say.offset_left = 24
	_say.offset_right = -24
	_say.offset_top = -62
	_say.offset_bottom = -12
	_say.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_say.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_say.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_say.add_theme_font_size_override("font_size", 17)
	_say.add_theme_color_override("font_color", Color(1, 0.97, 0.9))
	front._outline(_say)
	shade.add_sibling(_say)
	_along = ColorRect.new()
	_along.color = UiTheme.GOLD
	_along.set_anchors_preset(Control.PRESET_BOTTOM_LEFT)
	_along.offset_top = -3
	_along.offset_bottom = 0
	_along.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_hold.add_child(_along)

	# Everyone, along the bottom, and the way into a match.
	var foot := HBoxContainer.new()
	foot.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	foot.offset_left = 40
	foot.offset_right = -40
	foot.offset_top = -22 - strip_h
	foot.offset_bottom = -22
	foot.add_theme_constant_override("separation", 18)
	foot.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(foot)
	foot.add_child(_everyone(size_.x - 80.0 - 270.0 - 18.0, strip_h))
	var play: Button = front._hero("PLAY", " ", func():
		front.solo.champion = file if file != "" else shown
		front.solo.suggested = false
		front._start())
	play.custom_minimum_size = Vector2(270, 0)
	play.tooltip_text = "A match against bots, now"
	foot.add_child(play)
	_play = play
	_place_stage()
	_show_champion()


var _play: Button


## The champion stands in the middle of its side of the page.
func _place_stage() -> void:
	if front.stage == null:
		return
	var size_: Vector2 = front._canvas.size
	var middle := (_pad.offset_left + size_.x + _pad.offset_right) / 2.0 / size_.x
	front.stage.fit("champions", (_pad.offset_top + 34.0) / size_.y, 1.0 + (_pad.offset_bottom - 34.0) / size_.y, middle * 2.0 - 1.0)


var _tiles := {}                         # champion's name or file -> its button, along the bottom


func _everyone(width: float, high: float) -> Control:
	var ids: Array = Array(front.host.roster) + front.host._saved_champions()
	var w := clampf(floorf(width / ids.size()) - 6.0, 68.0, high - 24.0)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	for id in ids:
		var own := Solo.is_file(id)
		var name: String = Solo.champion_label(id) if own else id
		var on: bool = id == (file if file != "" else shown)
		var b: Button = front._choice("shown", "", on, func(): _pick(id))
		b.custom_minimum_size = Vector2(w, high - 6.0)
		if own:
			b.tooltip_text = "Your champion, from the creator"
		front._portrait_in(b, id, name)
		row.add_child(b)
		_tiles[id] = b
		if on:
			front._first = b
	var scroll := ScrollContainer.new()
	scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.follow_focus = true
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(row)
	return scroll


func _pick(id: String) -> void:
	file = id if Solo.is_file(id) else ""
	shown = front._name_of(id) if file != "" else id
	front._shown = id
	_show_champion()


## ---- What it says ------------------------------------------------------------------------------

func _show_champion() -> void:
	# The lit tile is the champion shown, however we got here.
	var lit: Button = _tiles.get(file if file != "" else shown)
	if lit != null:
		lit.button_pressed = true
	_about = front.host.client.champion_about(shown)
	_name.text = shown.to_upper()
	_class.text = str(_about.get("class", "")).capitalize()
	_pips.visible = int(_about.get("difficulty", 0)) > 0
	_pips.tooltip_text = DIFFICULTY[clampi(int(_about.get("difficulty", 0)), 0, 3)]
	_pips.queue_redraw()
	_hook.text = _about.get("hook", "")
	if _hook.text == "" and file != "":
		_hook.text = "Your champion, from the workshop."
	_hook.visible = _hook.text != ""
	_play.get_meta("sub").text = "as %s against bots" % shown
	var color: Color = front.host.CHAMPION_COLORS.get(shown, Color(0.5, 0.55, 0.62))
	for i in range(1, 6):
		var art: TextureRect = _tabs[i].get_meta("art")
		art.texture = Hud.ability_icon("passive", color) if i == 1 else Hud.ability_icon(_icon(i), color)
		_tabs[i].tooltip_text = _named(i)
	front._show_on_stage(file if file != "" else shown)
	_show(tab)


func _icon(i: int) -> String:
	var abilities: Array = _about.get("abilities", [])
	if abilities.size() < i - 1:
		return "line"
	return KitIcons.key(shown, "qwer"[i - 2], abilities[i - 2].kind)


func _named(i: int) -> String:
	if i == 1:
		return _about.get("passive", {}).get("name", "")
	var abilities: Array = _about.get("abilities", [])
	return abilities[i - 2].name if abilities.size() > i - 2 else ""


## Open tab `i`.
func _show(i: int) -> void:
	tab = i
	for j in _tabs.size():
		_tabs[j].set_pressed_no_signal(j == i)
	for c in _body.get_children():
		_body.remove_child(c)
		c.queue_free()
	_scroll.scroll_vertical = 0
	if i == 0:
		_tips("HOW TO PLAY %s" % shown.to_upper(), _about.get("playing", []))
		_tips("HOW TO PLAY AGAINST", _about.get("against", []))
		if _about.get("one_lane", "") != "":
			_tips("IN ARAM, HYPER AND MAYHEM", [_about.one_lane])
		if _body.get_child_count() == 0:
			_tips("WHAT IT CAN DO", range(1, 6).map(_named).filter(func(n): return n != ""))
	elif i == 1:
		var p: Dictionary = _about.get("passive", {})
		_text_of(func(t: RichTextLabel):
			t.append_text("[font_size=22][b][color=#f2e2b0]%s[/color][/b][/font_size]  [color=#8a93a0]Passive[/color]\n\n" % p.get("name", "Passive"))
			t.append_text(p.get("text", "")))
	else:
		var abilities: Array = _about.get("abilities", [])
		if abilities.size() > i - 2:
			var tip := AbilityTooltip.new()
			_body.add_child(tip)
			tip.page(abilities[i - 2], _keys[i])
	_pad.visible = i == 0
	_screen.visible = i != 0
	if i != 0:
		_play_demo()


func _tips(title: String, tips) -> void:
	if tips.is_empty():
		return
	if _body.get_child_count() > 0:
		front._gap(_body, 6)
	_body.add_child(front._label(title, "HeaderLabel"))
	for tip in tips:
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 10)
		row.mouse_filter = Control.MOUSE_FILTER_IGNORE
		var dot: Label = front._label("◆")
		dot.add_theme_font_size_override("font_size", 10)
		dot.add_theme_color_override("font_color", UiTheme.GOLD)
		dot.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		dot.custom_minimum_size.y = 24
		dot.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		row.add_child(dot)
		var l: Label = front._text(tip)
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		l.add_theme_color_override("font_color", UiTheme.TEXT)
		l.add_theme_font_size_override("font_size", 16)
		row.add_child(l)
		_body.add_child(row)


func _text_of(fill: Callable) -> void:
	var t := RichTextLabel.new()
	t.bbcode_enabled = true
	t.fit_content = true
	t.scroll_active = false
	t.mouse_filter = Control.MOUSE_FILTER_IGNORE
	t.add_theme_font_size_override("normal_font_size", 16)
	t.add_theme_color_override("default_color", UiTheme.TEXT)
	_body.add_child(t)
	fill.call(t)


func _tab_button(i: int, w: float) -> Button:
	var b: Button = front._choice("tab", "", i == 0, func(): _show(i))
	b.custom_minimum_size = Vector2(w, w)
	b.set_meta("name", ["Champion", "Passive", "Q", "W", "E", "R"][i])
	_tabs.append(b)
	var art := TextureRect.new()
	art.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT, Control.PRESET_MODE_MINSIZE, 5)
	art.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	art.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	art.mouse_filter = Control.MOUSE_FILTER_IGNORE
	b.add_child(art)
	b.set_meta("art", art)
	if i == 0:
		b.tooltip_text = "The champion (A)"
		art.texture = Hud.ability_icon("champion", Color(0.45, 0.38, 0.22))
		return b
	var key: Label = front._label(_keys[i])
	key.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_RIGHT)
	key.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	key.grow_vertical = Control.GROW_DIRECTION_BEGIN
	key.offset_right = -9
	key.offset_bottom = -4
	key.add_theme_font_size_override("font_size", 15)
	key.add_theme_color_override("font_color", UiTheme.CREAM)
	key.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.9))
	key.add_theme_constant_override("outline_size", 6)
	b.add_child(key)
	return b


func _draw_pips() -> void:
	var n := int(_about.get("difficulty", 0))
	for i in 3:
		var c := Vector2(8 + i * 18, 8)
		var pts := PackedVector2Array([c + Vector2(0, -7), c + Vector2(7, 0), c + Vector2(0, 7), c + Vector2(-7, 0)])
		if i < n:
			_pips.draw_colored_polygon(pts, UiTheme.GOLD)
		pts.append(pts[0])
		_pips.draw_polyline(pts, UiTheme.GOLD if i < n else UiTheme.DIM, 1.5, true)


## ---- The demonstrations --------------------------------------------------------------------------

func _play_demo() -> void:
	if _demo == null or _demo.problem != "":
		return
	_demo.play(shown, tab - 1)


func _set_stage() -> void:
	_demo = Demo.new()
	_demo.setup(front.host)
	add_child(_demo)
	_demo.view.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_waiting.add_sibling(_demo.view)
	_demo.start(PackedStringArray(front.host._saved_champions()))
	_demo.play(shown, tab - 1 if tab > 0 else 1)  # (a champion's own page: Q is ready behind it)


func _process(delta: float) -> void:
	# The page first; then the demonstrations' stage, so that it's there when it's asked for.
	_age += delta
	if _demo == null:
		if front.stage != null and (_age > WARM_UP_S and front.stage.alpha >= 1.0 or tab != 0 and _age > 0.4):
			_set_stage()
		return
	if tab == 0:
		return
	_waiting.text = _demo.problem if _demo.problem != "" else "Setting the scene…"
	_waiting.visible = _demo.problem != "" or not _demo.ready_
	_say.text = _demo.on.get("say", "")
	_say.modulate.a = _demo.view.self_modulate.a
	_along.offset_right = _hold.size.x * clampf(float(_demo.on.get("t", 0.0)) / maxf(float(_demo.on.get("seconds", 1.0)), 0.1), 0.0, 1.0)
	_along.modulate.a = 0.8 * _demo.view.self_modulate.a


## Whether the stage behind the page is out of sight.
func covers() -> bool:
	return tab != 0


## ---- Input -------------------------------------------------------------------------------------------

## Esc: from an ability back to the champion. False when we're there: the page closes.
func back() -> bool:
	if tab == 0:
		return false
	_show(0)
	_tabs[0].grab_focus()
	return true


func _unhandled_key_input(event: InputEvent) -> void:
	var e := event as InputEventKey
	var i := _keys.rfind(OS.get_keycode_string(e.keycode))
	if not e.pressed or e.echo or e.ctrl_pressed or e.alt_pressed or i < 0 or front.host.settings_panel != null:
		return
	get_viewport().set_input_as_handled()
	_show(i)
	_tabs[tab].grab_focus()


func _on_pad(event: InputEvent) -> void:
	if front.stage == null:
		return
	if event is InputEventMouseMotion and event.button_mask & MOUSE_BUTTON_MASK_LEFT:
		_dragged += event.relative.length()
		front.stage.turn(event.relative.x * 0.011)
	elif event is InputEventMouseButton:
		if event.button_index == MOUSE_BUTTON_LEFT:
			if event.pressed:
				_dragged = 0.0
			elif _dragged < 5.0:
				front.stage.move()
		elif event.pressed and event.button_index in [MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN]:
			front.stage.closer(0.2 if event.button_index == MOUSE_BUTTON_WHEEL_UP else -0.2)
