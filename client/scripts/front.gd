extends Control
## The game's front end (27): the pages a player meets before a match and after it, over the
## living backdrop (stage.gd). Home has one thing to do, Play; everything else is a page of its
## own: play vs bots, join a server, champions, the workshop, hosting, and how the last match
## went. Main (`host`) owns the connection, the server list and the editors; this only shows and
## asks.
##
## Keyboard: every page starts with its main button focused, the arrows and Tab move, Enter
## presses, Esc goes back a page.

const Catalog := preload("res://scripts/catalog.gd")
const Solo := preload("res://scripts/solo.gd")
const Hosting := preload("res://scripts/hosting.gd")
const Recovery := preload("res://scripts/recovery.gd")
const UiTheme := preload("res://scripts/ui_theme.gd")
## The smallest canvas the pages are laid out for; a smaller one (a small window at a big HUD
## scale) gets this much, shrunk to fit.
const LEAST := Vector2(1280, 720)
const RANDOM_S := 9.0                    # how long each champion stands there while the pick is Random
## Each page's view of the stage, and how dark it is on the left and at the top and bottom.
const PAGES := {
	"home": ["home", 0.92, 0.35],
	"play": ["play", 0.0, 1.0],
	"join": ["side", 1.0, 0.35],
	"host": ["play", 0.0, 1.0],
	"champions": ["champions", 0.95, 0.75],
	"workshop": ["wide", 1.0, 0.6],
	"result": ["result", 0.5, 1.0],
}

var page := ""
var host                                 # main.gd
var solo
var stage                                # stage.gd, or null (headless, tests)
var error := ""                          # said once, on the first page shown
var first := "home"                     # the page it opens on; Esc from there: home

var _canvas: Control
var _left: TextureRect
var _bands: TextureRect
var _now: Control                        # the page on screen
var _trail: Array[String] = []           # the pages behind this one
var _groups := {}                        # name -> ButtonGroup
var _faces := {}                         # champion -> [TextureRect]
var _caption: Label                      # the champion on the stage, by name
var _coming: Label                       # …and that it's still being built
var _hook: Label
var _first: Control                      # what the page focuses
var _refresh := Callable()               # the page's own, after a choice
var _random_in := RANDOM_S
var _random := ""
var _dark := Vector2.ZERO
var _reach := 640.0                      # how far right the page's column goes
static var _names := {}                  # a champion file -> its champion's name, once read


func setup(host_, stage_) -> void:
	host = host_
	solo = host.solo
	stage = stage_
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _ready() -> void:
	# From the left, and from the top and bottom: dark enough to read over.
	_left = _shade(Vector2(0, 0.5), Vector2(1, 0.5), [[0.0, 0.88], [0.3, 0.84], [0.55, 0.7], [0.72, 0.42], [0.87, 0.14], [1.0, 0.0]])
	_bands = _shade(Vector2(0.5, 0), Vector2(0.5, 1), [[0.0, 0.88], [0.24, 0.5], [0.36, 0.0], [0.62, 0.0], [0.8, 0.66], [1.0, 0.92]])
	_left.modulate.a = 0.0
	_bands.modulate.a = 0.0
	_canvas = Control.new()
	_canvas.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_canvas)
	resized.connect(_fit)
	_fit()
	host.portraits.rendered.connect(_on_portrait)
	host.portraits.prepare(Array(host.roster))
	if page == "":
		_open(first, 1.0)
	if first != "home":
		_trail = ["home"]


func _shade(from: Vector2, to: Vector2, stops: Array) -> TextureRect:
	var g := Gradient.new()
	g.offsets = PackedFloat32Array(stops.map(func(s): return s[0]))
	g.colors = PackedColorArray(stops.map(func(s): return Color(0.02, 0.026, 0.045, s[1])))
	var t := GradientTexture2D.new()
	t.gradient = g
	t.fill_from = from
	t.fill_to = to
	t.width = 256 if to.x > from.x else 4
	t.height = 4 if to.x > from.x else 256
	var r := TextureRect.new()
	r.texture = t
	r.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	r.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	r.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(r)
	return r


func _fit() -> void:
	var fit := minf(1.0, minf(size.x / LEAST.x, size.y / LEAST.y))
	_canvas.scale = Vector2(fit, fit)
	_canvas.size = size / maxf(fit, 0.01)
	_shape()


## The left's shade reaches past the page's column, and the champion on the play page stands
## between the modes and the portraits, whatever the window.
func _shape() -> void:
	_left.set_anchors_preset(Control.PRESET_LEFT_WIDE)
	_left.offset_right = maxf(size.x * 0.55, _reach * _canvas.scale.x * 1.45)
	if stage != null and page in ["play", "host"]:
		stage.fit("play", 208.0 / _canvas.size.y, 1.0 - 226.0 / _canvas.size.y)


func _process(delta: float) -> void:
	if _cover != null:
		_uncover(delta)
	var want := Vector2(PAGES[page][1], PAGES[page][2]) if PAGES.has(page) else Vector2.ZERO
	_dark = _dark.lerp(want, minf(1.0, delta * 7.0))
	_left.modulate.a = _dark.x
	_bands.modulate.a = _dark.y
	if stage == null:
		return
	# Random: another of the roster every few seconds, never the same twice running.
	if solo.champion == "" and not page in ["champions", "result"]:
		_random_in -= delta
		if _random == "" or _random_in <= 0.0:
			_random_in = RANDOM_S
			# On a first start, those who are built already.
			var others := Array(host.roster).filter(func(n): return n != _random and (_random == "" or host._model_ready(n)))
			if others.is_empty():
				return
			_random = others.pick_random()
			_show_on_stage(_random)
	if _caption != null and is_instance_valid(_caption):
		var who: String = stage.wanted()
		_caption.text = who.to_upper() if page != "play" or solo.champion != "" else "RANDOM"
	if _coming != null and is_instance_valid(_coming):
		var who: String = stage.wanted()
		_coming.modulate.a = 0.0 if who == "" or host._model_ready(who) else 1.0


## ---- Pages ------------------------------------------------------------------------------------------

## Open page `to`, over this one: Esc comes back.
func go(to: String) -> void:
	if page != "" and page != to:
		_trail.append(page)
	_open(to, 1.0)


func back() -> void:
	if page == "champions" and is_instance_valid(_catalog) and _catalog.back():
		return
	solo.save_choices()
	if _trail.is_empty():
		if page != "home":
			_open("home", -1.0)
		return
	_open(_trail.pop_back(), -1.0)


## The page again, after something it shows changed.
func reload() -> void:
	_open(page, 0.0)


func _open(to: String, way: float) -> void:
	page = to
	if to == "home":
		_trail.clear()
	var old := _now
	if old != null:
		if way == 0.0:
			_canvas.remove_child(old)
			old.queue_free()
		else:
			old.mouse_filter = Control.MOUSE_FILTER_IGNORE
			for b in old.find_children("*", "BaseButton", true, false):
				b.focus_mode = Control.FOCUS_NONE
				b.mouse_filter = Control.MOUSE_FILTER_IGNORE
			var out := create_tween().set_parallel()
			out.tween_property(old, "modulate:a", 0.0, 0.12)
			out.tween_property(old, "position:x", -36.0 * way, 0.14).set_ease(Tween.EASE_IN).set_trans(Tween.TRANS_QUAD)
			out.chain().tween_callback(old.queue_free)
	_groups = {}
	_faces = {}
	_caption = null
	_coming = null
	_hook = null
	_first = null
	_refresh = Callable()
	_now = Control.new()
	_now.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_now.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_canvas.add_child(_now)
	call("_page_" + to)
	if _refresh.is_valid():
		_refresh.call()
	if not _met:
		_met = true
		_first_look(way)
	elif way != 0.0:
		_enter(way)
	_shape()
	if stage != null:
		stage.look(PAGES[to][0])
	if to in ["home", "play", "join", "host", "workshop"]:
		if solo.champion != "":
			_show_on_stage(solo.champion)
		elif _random != "":
			_show_on_stage(_random)
	error = ""
	if _first != null:
		var first := _first
		(func():
			if is_instance_valid(first) and first.is_inside_tree() and first == _first:
				first.grab_focus()).call_deferred()


## The page's way in, from the side it lies on.
func _enter(way: float) -> void:
	_now.modulate.a = 0.0
	_now.position.x = 48.0 * way
	var enter := create_tween().set_parallel()
	enter.tween_property(_now, "modulate:a", 1.0, 0.22).set_delay(0.06)
	enter.tween_property(_now, "position:x", 0.0, 0.32).set_delay(0.04).set_ease(Tween.EASE_OUT).set_trans(Tween.TRANS_CUBIC)


## The game's first page: drawn under a cover that looks like the empty backdrop until the graphics
## card has what it needs for it, which takes the first frames up to a second on a slow computer.
## Then it comes in like any other, without the stutter.
static var _met := false
const FIRST_FRAMES := 12                 # at most
var _cover: ColorRect
var _covered := 0                        # frames under it…
var _quick := 0                          # …and how many of the last ones came quickly
var _first_way := 0.0
## What the map behind the pages and the match are drawn with. Read under the cover, one a frame:
## the engine compiles them on threads of its own from then on, before the map needs them.
const SHADERS := ["ground", "prop", "wall", "champion_model", "outline", "vfx_particle", "brush"]
static var _shaders: Array[Shader] = []

func _first_look(way: float) -> void:
	_first_way = way
	_cover = ColorRect.new()
	_cover.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_cover.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_cover.material = host.backdrop.get_child(0).material
	add_child(_cover)


func _uncover(delta: float) -> void:
	_covered += 1
	if _shaders.size() < SHADERS.size():
		_shaders.append(load("res://shaders/%s.gdshader" % SHADERS[_shaders.size()]))
	_quick = _quick + 1 if delta < 0.04 else 0
	if _covered < SHADERS.size() or (_quick < 2 and _covered < FIRST_FRAMES):
		return
	_cover.queue_free()
	_cover = null
	if _first_way != 0.0:
		_enter(_first_way)


## `who`: a champion's name, or a champion file. One still being built goes first in line.
func _show_on_stage(who: String) -> void:
	if who == "":
		return
	if Solo.is_file(who):
		who = _name_of(who)
	if who == "":
		return
	host._unbuilt(PackedStringArray([who]))
	if stage != null:
		stage.show_champion(who)


## The champion in a file, read and set to forging once.
func _name_of(file: String) -> String:
	if not _names.has(file):
		_names[file] = MftrModel.load_champion_file(file)
		if _names[file] != "":
			MftrModel.forge_start(host._art_root(), _names[file])
	return _names[file]


## ---- Home ---------------------------------------------------------------------------------------------

func _page_home() -> void:
	var col := _column(480)
	var word := _label("MFTR")
	var f := FontVariation.new()
	f.base_font = ThemeDB.fallback_font
	f.variation_embolden = 1.1
	f.spacing_glyph = 16
	word.add_theme_font_override("font", f)
	word.add_theme_font_size_override("font_size", 96)
	word.add_theme_color_override("font_color", Color(0.97, 0.9, 0.72))
	word.add_theme_color_override("font_shadow_color", Color(0, 0, 0, 0.6))
	word.add_theme_constant_override("shadow_offset_y", 4)
	word.custom_minimum_size.y = 104
	col.add_child(word)
	# What MFTR stands for today, rolled from splashes.txt.
	var tag := _label(host.splash.to_upper())
	var spaced := FontVariation.new()
	spaced.base_font = ThemeDB.fallback_font
	spaced.spacing_glyph = 3
	spaced.spacing_space = 6
	tag.add_theme_font_override("font", spaced)
	tag.add_theme_font_size_override("font_size", 13)
	tag.add_theme_color_override("font_color", UiTheme.GOLD)
	col.add_child(tag)
	_gap(col, 22)
	var play := _hero("PLAY", "against bots, on your own computer", host._start_solo)
	play.custom_minimum_size = Vector2(480, 92)
	col.add_child(play)
	_first = play
	var plan := Button.new()
	plan.text = solo.summary()
	plan.alignment = HORIZONTAL_ALIGNMENT_LEFT
	plan.clip_text = true
	plan.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	plan.custom_minimum_size = Vector2(0, 44)
	plan.add_theme_font_size_override("font_size", 14)
	plan.tooltip_text = "Pick the mode, the map, the bots and your champion"
	for s in ["normal", "hover", "pressed"]:
		var sb: StyleBoxFlat = UiTheme._box(Color(UiTheme.INK, 0.72 if s == "normal" else 0.9), Color(UiTheme.GOLD, 0.35 if s == "normal" else 1.0), 1, 4, Vector4(16, 6, 92, 6))
		plan.add_theme_stylebox_override(s, sb)
	plan.pressed.connect(func(): go("play"))
	var change := _label("Change")
	change.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	change.offset_right = -16
	change.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	change.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	change.add_theme_font_size_override("font_size", 14)
	change.add_theme_color_override("font_color", UiTheme.GOLD)
	plan.add_child(change)
	col.add_child(plan)
	_gap(col, 18)
	for item in [
		["Join a server", func(): go("join")],
		["Host for friends", func(): go("host")],
		["Champions", func(): go("champions")],
		["Workshop", func(): go("workshop")],
		["Settings", host._open_settings],
		["Quit", func(): get_tree().quit()],
	]:
		col.add_child(_link(item[0], item[1]))
	_foot("MFTR %s" % MftrRelease.current())
	_name_plate(true)
	_news()


## What there is to say, at the top right: a newer release, why the last match ended early, an
## error. Empty most of the time.
func _news() -> void:
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT)
	v.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	v.offset_left = -480
	v.offset_right = -40
	v.offset_top = 36
	v.add_theme_constant_override("separation", 10)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_now.add_child(v)
	host.menu_update = VBoxContainer.new()
	v.add_child(host.menu_update)
	host._fill_update_notice()
	var said: String = error if error != "" else host._menu_notice
	if said == "":
		return
	var card := _card(v)
	var l := _label(said)
	l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	if error != "" or host._menu_notice_log:
		l.add_theme_color_override("font_color", Color(1.0, 0.66, 0.5))
	card.add_child(l)
	if host._menu_notice_log:
		var log := _button("Show the server's log", func(): OS.shell_show_in_file_manager(ProjectSettings.globalize_path(Solo.LOG)))
		log.tooltip_text = "Attach it if you report this"
		log.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		card.add_child(log)
	host._menu_notice = ""
	host._menu_notice_log = false


## ---- Play vs bots ----------------------------------------------------------------------------------------

var _maps: VBoxContainer
var _summary: Label


func _page_play() -> void:
	_match_page(false)


## Play vs bots and Host for friends choose a match the same way; hosting, the champion is picked
## in champion select, together with everyone.
func _match_page(for_friends: bool) -> void:
	var m := _whole(24)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 12)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	m.add_child(v)
	if for_friends:
		v.add_child(_head("Host for friends", "A match on your computer that friends on your home network can join. Bots take the empty places."))
		var said := _why_back()
		if said != null:
			said.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
			_outline(said)
			v.add_child(said)
	else:
		v.add_child(_head("Play vs bots", "A match on your own computer: no server, no account. Leave whenever you like."))
	var modes := HBoxContainer.new()
	modes.add_theme_constant_override("separation", 10)
	v.add_child(modes)
	for info in Solo.MODES:
		modes.add_child(_mode_card(info))

	# The middle is the champion's: the map to its left, the bots to its right.
	var mid := HBoxContainer.new()
	mid.size_flags_vertical = Control.SIZE_EXPAND_FILL
	mid.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(mid)
	var maps := _side(mid, "MAP")
	_maps = VBoxContainer.new()
	_maps.add_theme_constant_override("separation", 6)
	maps.add_child(_maps)
	_show_maps()
	var open := Control.new()
	open.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	open.mouse_filter = Control.MOUSE_FILTER_IGNORE
	mid.add_child(open)
	var bots := _side(mid, "BOTS")
	for i in Solo.TIERS.size():
		var b := _choice("tier", "", solo.tier == i, func(): solo.tier = i)
		b.custom_minimum_size = Vector2(0, 52)
		_two_lines(b, Solo.TIERS[i], Solo.TIER_HINTS[i])
		bots.add_child(b)
	if for_friends:
		_sides(bots)
		_host_foot(v)
		return

	var plate := VBoxContainer.new()
	plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	plate.add_theme_constant_override("separation", 0)
	v.add_child(plate)
	_caption = _label("", "TitleLabel")
	_caption.add_theme_font_size_override("font_size", 30)
	_caption.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_outline(_caption)
	_coming = _coming_label()
	_coming.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	plate.add_child(_coming)
	plate.add_child(_caption)
	_hook = _label("", "HintLabel")
	_hook.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_hook.add_theme_color_override("font_color", UiTheme.TEXT)
	_outline(_hook)
	plate.add_child(_hook)

	var foot := HBoxContainer.new()
	foot.add_theme_constant_override("separation", 18)
	v.add_child(foot)
	foot.add_child(_faces_row(_canvas.size.x - 80.0 - 270.0 - 18.0))
	var play := _hero("PLAY", "", _start)
	play.custom_minimum_size = Vector2(270, 0)
	foot.add_child(play)
	_first = play
	_summary = play.get_meta("sub")
	_refresh = func():
		_summary.text = "%s  ·  %s" % [Solo.mode_info(solo.mode).name, Solo.TIERS[solo.tier]]
		_hook.text = "A different one every match" if solo.champion == "" else (Solo.FIRST_WHY if solo.suggested and solo.champion == Solo.FIRST else _hook_of(solo.champion))


func _start() -> void:
	solo.save_choices()
	host._start_solo()


## What a champion is about, in a sentence, once the kits say so.
func _hook_of(champion: String) -> String:
	if Solo.is_file(champion):
		return "Your champion, from the workshop"
	if host.client.has_method("champion_about"):
		return host.client.champion_about(champion).get("hook", "")
	return ""


func _side(parent: Control, title: String) -> VBoxContainer:
	var v := VBoxContainer.new()
	v.custom_minimum_size = Vector2(350, 0)
	v.add_theme_constant_override("separation", 6)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var h := _label(title, "HeaderLabel")
	_outline(h)
	v.add_child(h)
	parent.add_child(v)
	return v


func _mode_card(info: Dictionary) -> Button:
	var b := _choice("mode", "", solo.mode == info.id, func():
		if solo.mode != info.id:
			solo.mode = info.id
			solo.map = ""
			_show_maps())
	b.custom_minimum_size = Vector2(0, 84)
	b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_two_lines(b, info.name, info.text, 19)
	return b


func _show_maps() -> void:
	for c in _maps.get_children():
		_maps.remove_child(c)
		c.queue_free()
	_groups.erase("map")
	var list: Array = Solo.maps(solo.mode)
	for m in list.slice(0, 6):
		var b := _choice("map", "", solo.map == m.path, func(): solo.map = m.path)
		b.custom_minimum_size = Vector2(0, 52)
		b.disabled = m.problem != ""
		_two_lines(b, m.name, "Can't be played yet: %s" % m.problem if m.problem != "" else ("The game's own" if m.path == "" else "Yours, from the workshop"), 16)
		b.tooltip_text = m.problem
		_maps.add_child(b)
	if list.size() == 1:
		var note := _label("Maps you draw in the workshop for this mode show up here.", "HintLabel")
		note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		note.add_theme_color_override("font_color", UiTheme.TEXT)
		_outline(note)
		_maps.add_child(note)


## Random, the roster and the player's own, in one row across `width`; more than fit scroll.
func _faces_row(width: float) -> Control:
	var ids: Array = [""] + Array(host.roster) + host._saved_champions()
	var w := clampf(floorf(width / ids.size()) - 6.0, 68.0, 128.0)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	for id in ids:
		row.add_child(_face(id, w))
	var scroll := ScrollContainer.new()
	scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.follow_focus = true
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(row)
	var chosen: Control = _groups.champion.get_pressed_button()
	if chosen != null:
		(func(): scroll.ensure_control_visible(chosen)).call_deferred()
	return scroll


func _face(id: String, w: float) -> Button:
	var b := _choice("champion", "", solo.champion == id, func():
		solo.champion = id
		solo.suggested = false
		if id == "":
			_random_in = 0.0
		_show_on_stage(id))
	b.custom_minimum_size = Vector2(w, w + 26.0)
	b.tooltip_text = "Your champion, from the creator" if Solo.is_file(id) else ("A different one every match" if id == "" else "")
	_portrait_in(b, id, "Random" if id == "" else Solo.champion_label(id))
	return b


## ---- Join a server ------------------------------------------------------------------------------------------

func _page_join() -> void:
	var col := _column(620, "Join a server", "Play with other people, or watch them: a server runs the matches, and anyone can host one.")
	col.add_child(_label("ADDRESS", "HeaderLabel"))
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	col.add_child(row)
	var servers: Array = host._load_servers()
	var address := LineEdit.new()
	address.placeholder_text = "play.example.net:7777"
	address.tooltip_text = "host:port, as whoever runs the server gave it to you.\nhost:port#fingerprint also checks the server's key."
	address.text = servers[0].get("address", "") if servers.size() > 0 else ""
	address.custom_minimum_size = Vector2(0, 48)
	address.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	address.text_submitted.connect(func(_t): host._menu_join(address.text))
	address.gui_input.connect(func(e: InputEvent):   # the box would keep the first Esc for itself
		if e.is_action_pressed("ui_cancel"):
			address.accept_event()
			back())
	row.add_child(address)
	host.menu_address = address
	var join := _button("Join", func(): host._menu_join(address.text), "PrimaryButton")
	join.custom_minimum_size = Vector2(130, 48)
	join.add_theme_font_size_override("font_size", 18)
	row.add_child(join)
	_first = join if address.text != "" else address
	# Playing or watching.
	var how := HBoxContainer.new()
	how.add_theme_constant_override("separation", 8)
	col.add_child(how)
	var blind := CheckBox.new()              # in the fold below; it's a way to play, not to watch
	var plays: Button
	for i in 2:
		var b := _choice("how", ["Play", "Spectate"][i], (host._menu_mode == 1) == (i == 1), func():
			host._menu_mode = i
			blind.set_pressed_no_signal(false))
		if i == 0:
			plays = b
		b.custom_minimum_size = Vector2(110, 38)
		b.tooltip_text = ["Take a seat in a match", "Watch a match without playing"][i]
		how.add_child(b)
	var said := _why_back()
	if said != null:
		col.add_child(said)
	_nearby(col)

	_gap(col, 4)
	col.add_child(_label("RECENT SERVERS", "HeaderLabel"))
	if servers.is_empty():
		col.add_child(_text("Servers you join are kept here, one click away."))
	else:
		var list := VBoxContainer.new()
		list.add_theme_constant_override("separation", 6)
		list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		for e in servers:
			list.add_child(_server_row(e))
		var scroll := ScrollContainer.new()
		scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
		scroll.follow_focus = true
		scroll.custom_minimum_size = Vector2(0, minf(servers.size() * 58.0, 174.0))
		scroll.add_child(list)
		col.add_child(scroll)

	_gap(col, 4)
	var links := HBoxContainer.new()
	links.add_theme_constant_override("separation", 10)
	col.add_child(links)
	links.add_child(_button("Host for friends", func(): go("host")))
	# What developers and testers need, folded away.
	var fold := VBoxContainer.new()
	fold.visible = host._menu_mode == 2 or host._menu_champion != ""
	fold.add_theme_constant_override("separation", 6)
	var more := _button("Advanced", func(): fold.visible = not fold.visible)
	links.add_child(more)
	col.add_child(fold)
	var ask := HBoxContainer.new()
	ask.add_theme_constant_override("separation", 12)
	fold.add_child(ask)
	ask.add_child(_label("Ask for a champion"))
	var pick := OptionButton.new()
	pick.add_item("The server picks")
	for n in host.roster:
		pick.add_item(n)
		if String(n).to_lower() == host._menu_champion.to_lower():
			pick.selected = pick.item_count - 1
	pick.item_selected.connect(func(i): host._menu_champion = "" if i == 0 else host.roster[i - 1])
	pick.tooltip_text = "For duel and sandbox servers. In the other modes you choose in champion select."
	ask.add_child(pick)
	blind.text = "Blind playtest"
	blind.button_pressed = host._menu_mode == 2
	blind.toggled.connect(func(on):
		host._menu_mode = 2 if on else 0
		plays.button_pressed = true)
	fold.add_child(blind)
	fold.add_child(_text("Rounds under hidden network conditions, rated after each: a test for the developers."))


## Why the player is back on this page: an error, or how the last match ended. Null if there's
## nothing to say.
func _why_back() -> Label:
	var said: String = error if error != "" else host._menu_notice
	host._menu_notice = ""
	if said == "":
		return null
	var l := _label(said)
	l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	l.add_theme_color_override("font_color", Color(1.0, 0.6, 0.48))
	return l


## Games hosted on the home network right now, above the servers already known. It asks only
## while this page is open, and shows nothing until something answers.
func _nearby(col: VBoxContainer) -> void:
	var box := VBoxContainer.new()
	box.name = "Nearby"
	box.visible = false
	box.add_theme_constant_override("separation", 6)
	col.add_child(box)
	box.add_child(_label("ON YOUR NETWORK", "HeaderLabel"))
	var rows := VBoxContainer.new()
	rows.add_theme_constant_override("separation", 6)
	box.add_child(rows)
	var finder: MftrLan = MftrLan.finder(PackedStringArray(Hosting.addresses().map(func(a): return a.ip)))
	var shown := [""]
	var look := func():
		var games: Array = finder.games()
		if str(games) == shown[0]:
			return
		shown[0] = str(games)
		for c in rows.get_children():
			rows.remove_child(c)
			c.queue_free()
		box.visible = not games.is_empty()
		for g in games.slice(0, 3):
			var b := Button.new()
			b.custom_minimum_size = Vector2(0, 52)
			var what := "%s, %s  ·  %d of %d players  ·  %s" % [g.map, "together against bots" if g.coop else "against each other",
				g.humans, g.seats, "playing" if g.playing else "choosing champions"]
			_two_lines(b, "%s  ·  %s" % [g.mode, g.address], what if g.same else "It runs MFTR %s, you have %s: you need the same version to play together." % [g.release, MftrRelease.current()], 16)
			b.tooltip_text = "Join the game at %s" % g.address
			b.pressed.connect(func(): host._menu_join(g.address))
			rows.add_child(b)
	var timer := Timer.new()
	timer.wait_time = 0.25
	timer.autostart = true
	timer.timeout.connect(look)
	box.add_child(timer)
	look.call()


func _server_row(e: Dictionary) -> Control:
	var address: String = e.get("address", "")
	var line := HBoxContainer.new()
	line.add_theme_constant_override("separation", 6)
	line.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var b := Button.new()
	b.custom_minimum_size = Vector2(0, 52)
	b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_two_lines(b, address, "%s  ·  %s" % [e.get("game", "?"), host._ago(float(e.get("at", 0.0)))], 16)
	b.tooltip_text = "Join %s" % address
	b.pressed.connect(func(): host._menu_join(address))
	line.add_child(b)
	var x := _button("✕", func():
		host._forget_server(address)
		reload())
	x.tooltip_text = "Forget this server"
	x.custom_minimum_size = Vector2(44, 0)
	line.add_child(x)
	return line


## ---- Hosting --------------------------------------------------------------------------------------------------

const GUIDE := "https://github.com/ilioscio/mftr/blob/release/docs/hosting.md"


func _page_host() -> void:
	_match_page(true)


func _sides(parent: Control) -> void:
	_gap(parent, 2)
	var h := _label("FRIENDS PLAY", "HeaderLabel")
	_outline(h)
	parent.add_child(h)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	parent.add_child(row)
	for i in 2:
		var b := _choice("sides", ["Together", "Against each other"][i], solo.versus == (i == 1), func(): solo.versus = i == 1)
		b.custom_minimum_size = Vector2(0, 42)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.tooltip_text = ["Everyone on one team, against bots", "Friends on both teams, with bots in the empty places"][i]
		row.add_child(b)


## Hosting: what to know, and the button.
func _host_foot(v: VBoxContainer) -> void:
	var foot := HBoxContainer.new()
	foot.add_theme_constant_override("separation", 24)
	v.add_child(foot)
	var notes := _card(foot, 14)
	notes.get_parent().size_flags_horizontal = Control.SIZE_EXPAND_FILL
	notes.add_theme_constant_override("separation", 5)
	var firewall := "Windows may ask whether mftr-server may use the network: allow it on private networks, or friends can't join. It asks only once; the hosting guide says how to change the answer." \
		if OS.get_name() == "Windows" else "If this computer has a firewall, friends need UDP port %d." % Solo.port
	for t in [
		"Friends open Join a server: your game shows up there, or they type the address that you see next.",
		firewall,
		"Everybody on your network can join, and nobody from outside it. It stops when you leave.",
	]:
		notes.add_child(_text(t))
	var guide := _button("The hosting guide, also for friends far away", func(): OS.shell_open(GUIDE))
	guide.tooltip_text = GUIDE
	guide.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	notes.add_child(guide)
	var go_ := _hero("HOST", "", func():
		solo.save_choices()
		host._start_solo(true))
	go_.custom_minimum_size = Vector2(270, 0)
	foot.add_child(go_)
	_first = go_
	_summary = go_.get_meta("sub")
	_refresh = func():
		for b in _groups.sides.get_buttons():
			b.disabled = solo.mode == "horde"
		_summary.text = "%s  ·  %s" % [Solo.mode_info(solo.mode).name, Solo.TIERS[solo.tier]]


## ---- Champions ----------------------------------------------------------------------------------------------------

var _shown := ""                         # a champion's name or file
var _catalog: Control                    # catalog.gd, while that page is up


func _page_champions() -> void:
	var files: Array = host._saved_champions()
	if not Array(host.roster).has(_shown) and not files.has(_shown):
		var stands: String = solo.champion if solo.champion != "" else _random
		_shown = stands if Array(host.roster).has(stands) or files.has(stands) else host.roster[0]
	_catalog = Catalog.new()
	_catalog.setup(self, _name_of(_shown) if Solo.is_file(_shown) else _shown, _shown if Solo.is_file(_shown) else "")
	_now.add_child(_catalog)


## Whether the page hides the stage: it can rest.
func covers_stage() -> bool:
	return page == "champions" and is_instance_valid(_catalog) and _catalog.covers()


## ---- The workshop --------------------------------------------------------------------------------------------------

func _page_workshop() -> void:
	var m := _whole(40)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 20)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	m.add_child(v)
	v.add_child(_head("Workshop", "Make your own part of the game, and play it at once."))
	var cards := HBoxContainer.new()
	cards.add_theme_constant_override("separation", 24)
	cards.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(cards)

	var files: Array = host._saved_champions()
	var champion := _tool(cards, "Champion creator",
		"Build a champion of your own: sculpt the face and body, dress them, pick a weapon and put together a kit of abilities.",
		["Play it here against bots, right away.", "Bring it to champion select on servers that allow it.", "It's one small file: send it to anyone."])
	var create := _button("New champion", func(): host._open_creator("", true))
	create.custom_minimum_size = Vector2(0, 48)
	_left_line(champion, "user://champions", "New champion")
	_result_row(champion, create, files.map(func(f): return {"path": f, "name": Solo.champion_label(f), "problem": ""}),
		"Champions you save show up here, ready to play.",
		func(e):
			solo.champion = e.path
			_start(),
		func(e): host._open_creator(e.path, true))
	_first = create

	var drawn := []
	for mode in ["aram", "classic"]:
		for e in Solo.maps(mode).slice(1):
			e["mode"] = mode
			drawn.append(e)
	var map := _tool(cards, "Map editor",
		"Draw a battlefield: lanes, river, jungle, walls and tall grass. The game turns your lines into cliffs, forest and roads as you go.",
		["Play it here against bots, right away.", "A one-lane map plays ARAM, a three-lane map Classic.", "Export it and any server can host it."])
	var draw := _button("New map", func(): host._open_map_editor("", true))
	draw.custom_minimum_size = Vector2(0, 48)
	_left_line(map, "user://maps", "New map")
	_result_row(map, draw, drawn, "Maps you save show up here, ready to play.", func(e):
		if Solo.mode_info(solo.mode).kind != Solo.mode_info(e.mode).kind:
			solo.mode = e.mode
		solo.map = e.path
		_start(),
		func(e): host._open_map_editor(e.path, true))


## What an editor left unsaved when the game stopped (recovery.gd): `button` offers it.
func _left_line(card: VBoxContainer, where: String, button: String) -> void:
	var left := Recovery.left(where)
	if left.is_empty():
		return
	var it: Dictionary = left[0]
	var l := _text("There's unsaved work from %s%s: %s asks about it." % [Recovery.when(it.at), " on %s" % it.name if it.name.strip_edges() != "" else "", button])
	l.add_theme_color_override("font_color", UiTheme.GOLD)
	card.add_child(l)


func _tool(parent: Control, title: String, what: String, uses: Array) -> VBoxContainer:
	var v := _card(parent, 26)
	v.get_meta("panel").custom_minimum_size = Vector2(minf((_canvas.size.x - 104.0) / 2.0, 560.0), 0)
	v.add_theme_constant_override("separation", 12)
	v.add_child(_label(title, "TitleLabel"))
	var t := _text(what)
	t.add_theme_font_size_override("font_size", 16)
	t.add_theme_color_override("font_color", UiTheme.TEXT)
	v.add_child(t)
	_gap(v, 2)
	v.add_child(_label("WHAT YOU CAN DO WITH IT", "HeaderLabel"))
	for u in uses:
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 10)
		var dot := _label("◆")
		dot.add_theme_font_size_override("font_size", 10)
		dot.add_theme_color_override("font_color", UiTheme.GOLD)
		dot.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		dot.size_flags_vertical = Control.SIZE_FILL
		row.add_child(dot)
		var l := _text(u)
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		l.add_theme_color_override("font_color", UiTheme.TEXT)
		l.add_theme_font_size_override("font_size", 14)
		row.add_child(l)
		v.add_child(row)
	var push := Control.new()
	push.size_flags_vertical = Control.SIZE_EXPAND_FILL
	push.custom_minimum_size = Vector2(0, 6)
	v.add_child(push)
	return v


## The tool's button, and what was made with it: which one, Play it now, and Edit.
func _result_row(card: VBoxContainer, open: Button, made: Array, none: String, play: Callable, edit: Callable) -> void:
	if made.is_empty():
		card.add_child(_text(none))
	else:
		var pick := OptionButton.new()
		pick.custom_minimum_size = Vector2(0, 48)
		pick.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		pick.fit_to_longest_item = false
		pick.clip_text = true
		for e in made:
			pick.add_item(e.name)
		var now := _button("Play it now", func(): play.call(made[pick.selected]), "PrimaryButton")
		now.custom_minimum_size = Vector2(130, 48)
		var change := _button("Edit", func(): edit.call(made[pick.selected]))
		change.custom_minimum_size = Vector2(76, 48)
		var why := _text("")
		var show := func(i: int):
			now.disabled = made[i].problem != ""
			why.text = "Can't be played yet: %s" % made[i].problem if made[i].problem != "" else "Against bots: %s" % Solo.TIERS[solo.tier]
		pick.item_selected.connect(show)
		show.call(0)
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		row.add_child(pick)
		row.add_child(now)
		row.add_child(change)
		card.add_child(row)
		card.add_child(why)
	card.add_child(open)


## ---- How the last match went ------------------------------------------------------------------------------------------

func _page_result() -> void:
	var r: Dictionary = host._last_match
	host.portraits.prepare(r.rows.map(func(x): return x.champion))
	host._catalog = r.items              # a match fills its own when it starts
	var m := _whole(36)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 14)
	v.alignment = BoxContainer.ALIGNMENT_CENTER
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	m.add_child(v)
	var title := _label(r.title, "TitleLabel")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_size_override("font_size", 72)
	title.add_theme_color_override("font_color", Color(1.0, 0.86, 0.5) if r.won else Color(0.95, 0.5, 0.42))
	_outline(title)
	v.add_child(title)
	var horde: Dictionary = r.get("horde", {})
	if not horde.is_empty():
		var wave := _label(_horde_words(horde), "HeaderLabel")
		wave.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		wave.add_theme_font_size_override("font_size", 28)
		_outline(wave)
		v.add_child(wave)
	var sub := _label("%s  ·  %d:%02d" % [r.what, int(r.seconds) / 60, int(r.seconds) % 60])
	sub.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_outline(sub)
	v.add_child(sub)
	_gap(v, 6)
	var board := HBoxContainer.new()
	board.alignment = BoxContainer.ALIGNMENT_CENTER
	board.add_theme_constant_override("separation", 10)
	v.add_child(board)
	var most := 1
	for x in r.rows:
		most = maxi(most, x.damage)
	for ally in [true, false]:
		var rows: Array = r.rows.filter(func(x): return x.ally == ally)
		if rows.is_empty():
			continue
		var side := VBoxContainer.new()
		side.add_theme_constant_override("separation", 4)
		var kills := 0
		for x in rows:
			kills += int(x.kills if horde.is_empty() else x.cs)
		var h := _label("%s  ·  %d %s" % ["YOUR TEAM" if ally else "ENEMY TEAM", kills, "KILLS" if horde.is_empty() else "MINIONS"], "HeaderLabel")
		h.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT if ally else HORIZONTAL_ALIGNMENT_RIGHT
		side.add_child(h)
		for x in rows:
			side.add_child(host._score_row(x, not ally, most))
		board.add_child(side)
	var key := _label("Gold: minions killed   ·   Orange: damage dealt" + (" to champions" if horde.is_empty() else ""), "HintLabel")
	key.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_outline(key)
	v.add_child(key)
	_gap(v, 6)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_CENTER
	foot.add_theme_constant_override("separation", 14)
	v.add_child(foot)
	var again := _hero("PLAY AGAIN", "", host._start_solo)
	again.custom_minimum_size = Vector2(300, 64)
	foot.add_child(again)
	_first = again
	for item in [["Change the match", func(): go("play")], ["Home", func(): _open("home", -1.0)]]:
		var b := _button(item[0], item[1])
		b.custom_minimum_size = Vector2(190, 64)
		foot.add_child(b)
	_show_on_stage(r.champion)


## How far a Horde match got.
static func _horde_words(h: Dictionary) -> String:
	var cleared := "%d wave%s cleared" % [h.cleared, "" if h.cleared == 1 else "s"]
	if h.won:
		return cleared if h.wave <= h.goal else "%s  ·  held out to wave %d" % [cleared, h.wave]
	return "You fell on wave %d  ·  %s" % [h.wave, cleared]


## ---- Parts ----------------------------------------------------------------------------------------------------------------

func _unhandled_input(event: InputEvent) -> void:
	# Esc is main's (settings close first); the mouse's back button goes back too.
	if event is InputEventMouseButton and event.is_pressed() and (event as InputEventMouseButton).button_index == MOUSE_BUTTON_XBUTTON1:
		get_viewport().set_input_as_handled()
		back()


## A page down the left side, centered; with a title it's a page with a way back.
func _column(width: float, title := "", text := "") -> VBoxContainer:
	var v := VBoxContainer.new()
	v.set_anchors_preset(Control.PRESET_LEFT_WIDE)
	v.offset_left = clampf(_canvas.size.x * 0.055, 48.0, 150.0)
	v.offset_right = v.offset_left + width
	_reach = v.offset_right
	v.offset_top = 32
	v.offset_bottom = -32
	v.alignment = BoxContainer.ALIGNMENT_CENTER
	v.add_theme_constant_override("separation", 8)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_now.add_child(v)
	if title != "":
		v.add_child(_head(title, text))
		_gap(v, 8)
	return v


func _whole(margin: int) -> MarginContainer:
	var m := MarginContainer.new()
	m.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	for side in ["left", "right"]:
		m.add_theme_constant_override("margin_" + side, 40)
	for side in ["top", "bottom"]:
		m.add_theme_constant_override("margin_" + side, margin)
	m.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_now.add_child(m)
	return m


## A page's title, with the way back before it and a sentence under it.
func _head(title: String, text: String) -> Control:
	var h := HBoxContainer.new()
	h.add_theme_constant_override("separation", 16)
	h.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var b := _button("‹", back)
	b.tooltip_text = "Back (Esc)"
	b.custom_minimum_size = Vector2(48, 48)
	b.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	b.add_theme_font_size_override("font_size", 26)
	h.add_child(b)
	var v := VBoxContainer.new()
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	v.add_theme_constant_override("separation", 2)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var t := _label(title, "TitleLabel")
	t.add_theme_font_size_override("font_size", 34)
	v.add_child(t)
	v.add_child(_text(text))
	h.add_child(v)
	return h


## The champion's name on the stage, at the bottom right.
func _name_plate(with_choice: bool) -> void:
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_RIGHT)
	v.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	v.grow_vertical = Control.GROW_DIRECTION_BEGIN
	v.offset_right = -40
	v.offset_bottom = -28
	v.add_theme_constant_override("separation", 0)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_now.add_child(v)
	_caption = _label("", "TitleLabel")
	_caption.add_theme_font_size_override("font_size", 34)
	_caption.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_outline(_caption)
	_coming = _coming_label()
	_coming.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	v.add_child(_coming)
	v.add_child(_caption)
	if with_choice:
		var l := _label(Solo.FIRST_WHY if solo.suggested and solo.champion == Solo.FIRST else ("Your champion" if solo.champion != "" else "Random: a different one every match"))
		l.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
		l.add_theme_font_size_override("font_size", 14)
		_outline(l)
		v.add_child(l)


## Over the name of a champion that isn't built yet. Its line is always there, seen or not.
func _coming_label() -> Label:
	var l := _label("Being built on this computer: here in a moment")
	l.add_theme_font_size_override("font_size", 14)
	l.modulate.a = 0.0
	_outline(l)
	return l


func _foot(text: String) -> void:
	var l := _label(text, "HintLabel")
	l.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_LEFT)
	l.grow_vertical = Control.GROW_DIRECTION_BEGIN
	l.offset_left = 24
	l.offset_bottom = -14
	_now.add_child(l)


## The one big thing to do on a page: gold, with a line under it.
func _hero(text: String, sub: String, pressed: Callable) -> Button:
	var b := Button.new()
	b.theme_type_variation = "PrimaryButton"
	var looks := {"normal": [Color(0.72, 0.52, 0.16), Color(0.98, 0.82, 0.45)], "hover": [Color(0.86, 0.64, 0.22), Color(1.0, 0.94, 0.74)],
		"pressed": [Color(0.55, 0.39, 0.11), UiTheme.GOLD]}
	for s in looks:
		var sb: StyleBoxFlat = UiTheme._box(looks[s][0], looks[s][1], 2, 6)
		sb.shadow_color = Color(0.95, 0.65, 0.2, 0.28 if s == "normal" else 0.45)
		sb.shadow_size = 10 if s == "normal" else 16
		b.add_theme_stylebox_override(s, sb)
	b.add_theme_stylebox_override("focus", UiTheme._box(Color(0, 0, 0, 0), Color(1.0, 0.97, 0.86), 2, 6))
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	v.alignment = BoxContainer.ALIGNMENT_CENTER
	v.add_theme_constant_override("separation", -2)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	b.add_child(v)
	var big := _label(text, "TitleLabel")
	big.add_theme_font_size_override("font_size", 34 if text.length() < 6 else 24)
	big.add_theme_color_override("font_color", Color(0.12, 0.075, 0.02))
	big.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	v.add_child(big)
	var small := _label(sub)
	small.add_theme_font_size_override("font_size", 14)
	small.add_theme_color_override("font_color", Color(0.17, 0.11, 0.04))
	small.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	small.visible = text != "PLAY AGAIN"
	v.add_child(small)
	b.set_meta("sub", small)
	b.set_meta("name", text)
	b.pressed.connect(pressed)
	return b


## An entry of the home menu: just the words, a gold bar beside the one pointed at.
func _link(text: String, pressed: Callable) -> Button:
	var b := _button(text, pressed)
	b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	b.custom_minimum_size = Vector2(0, 40)
	b.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	b.custom_minimum_size.x = 260
	b.add_theme_font_size_override("font_size", 20)
	var rest := UiTheme._box(Color(0, 0, 0, 0), Color(0, 0, 0, 0), 0, 0, Vector4(16, 4, 16, 4))
	var hot := UiTheme._box(Color(1, 1, 1, 0.07), UiTheme.GOLD, 0, 0, Vector4(22, 4, 10, 4))
	hot.border_width_left = 3
	b.add_theme_stylebox_override("normal", rest)
	b.add_theme_stylebox_override("hover", hot)
	b.add_theme_stylebox_override("pressed", hot)
	var ring := hot.duplicate()
	ring.bg_color = Color(1, 1, 1, 0.04)
	b.add_theme_stylebox_override("focus", ring)
	b.add_theme_color_override("font_focus_color", UiTheme.CREAM)
	return b


## One of a set: the chosen one is lit in gold.
func _choice(group: String, text: String, on: bool, chosen: Callable) -> Button:
	if not _groups.has(group):
		_groups[group] = ButtonGroup.new()
	var b := Button.new()
	b.text = text
	b.toggle_mode = true
	b.button_group = _groups[group]
	b.button_pressed = on
	b.add_theme_stylebox_override("normal", UiTheme._box(Color(UiTheme.SLATE, 0.86), Color(0.3, 0.33, 0.38, 0.9), 1, 5))
	b.add_theme_stylebox_override("hover", UiTheme._box(Color(UiTheme.SLATE_HI, 0.94), UiTheme.GOLD, 1, 5))
	b.add_theme_stylebox_override("focus", UiTheme._box(Color(0, 0, 0, 0), Color(1.0, 0.97, 0.86, 0.85), 2, 5))
	for state in ["pressed", "hover_pressed"]:
		b.add_theme_stylebox_override(state, UiTheme._box(Color(0.33, 0.25, 0.09, 0.94), UiTheme.GOLD if state == "pressed" else UiTheme.CREAM, 2, 5))
	b.pressed.connect(func():
		chosen.call()
		if _refresh.is_valid():
			_refresh.call())
	return b


## A button's own two lines: a name, and what it means.
func _two_lines(b: Button, name: String, text: String, size_ := 17) -> void:
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	v.offset_left = 14
	v.offset_right = -12
	v.alignment = BoxContainer.ALIGNMENT_CENTER
	v.add_theme_constant_override("separation", 0)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	b.add_child(v)
	var n := _label(name, "TitleLabel")
	n.add_theme_font_size_override("font_size", size_)
	n.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	v.add_child(n)
	var t := _label(text)
	t.add_theme_font_size_override("font_size", 14)
	t.add_theme_color_override("font_color", Color(0.72, 0.76, 0.81))
	t.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	t.max_lines_visible = 2
	t.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	v.add_child(t)
	b.set_meta("name", name)


## A button showing a champion: the portrait over the name.
func _portrait_in(b: Button, id: String, label: String) -> void:
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT, Control.PRESET_MODE_MINSIZE, 4)
	v.add_theme_constant_override("separation", 0)
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	b.add_child(v)
	b.set_meta("name", label)
	if id == "" or Solo.is_file(id):
		var mark := _label("?" if id == "" else "★", "TitleLabel")
		mark.add_theme_font_size_override("font_size", 40)
		mark.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		mark.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		mark.size_flags_vertical = Control.SIZE_EXPAND_FILL
		v.add_child(mark)
	else:
		var face := TextureRect.new()
		face.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		face.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
		face.size_flags_vertical = Control.SIZE_EXPAND_FILL
		face.mouse_filter = Control.MOUSE_FILTER_IGNORE
		face.texture = host.portraits.portrait(id, "bust")
		if face.texture == null:
			# Its initial, in its color, until it's built and drawn.
			var initial := _label(id.left(1), "TitleLabel")
			initial.add_theme_font_size_override("font_size", 34)
			initial.add_theme_color_override("font_color", Color(host.CHAMPION_COLORS.get(id, UiTheme.DIM), 0.55))
			initial.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
			initial.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
			initial.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
			face.add_child(initial)
		v.add_child(face)
		_faces[id] = face
	var name := _label(label)
	name.add_theme_font_size_override("font_size", 14)
	name.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	name.clip_text = true
	name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	v.add_child(name)


func _on_portrait(champion: String) -> void:
	if _faces.has(champion) and is_instance_valid(_faces[champion]):
		_faces[champion].texture = host.portraits.portrait(champion, "bust")
		for c in _faces[champion].get_children():
			c.queue_free()
	# The result's rows are drawn once: again when the last of their faces is there.
	if page == "result" and host._last_match.rows.all(func(r): return host.portraits.is_done(r.champion)):
		reload()


func _card(parent: Control, pad := 18) -> VBoxContainer:
	var p := PanelContainer.new()
	p.add_theme_stylebox_override("panel", UiTheme._box(Color(UiTheme.INK, 0.86), Color(UiTheme.RIM, 0.9), 1, 8, Vector4(pad, pad, pad, pad)))
	parent.add_child(p)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	p.add_child(v)
	v.set_meta("panel", p)
	return v


func _button(text: String, pressed: Callable, variation := "") -> Button:
	var b := Button.new()
	b.text = text
	b.theme_type_variation = variation
	b.pressed.connect(pressed)
	return b


func _label(text: String, variation := "") -> Label:
	var l := Label.new()
	l.text = text
	l.theme_type_variation = variation
	l.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return l


## A sentence or two under something, wrapped.
func _text(text: String) -> Label:
	var l := _label(text)
	l.add_theme_font_size_override("font_size", 15)
	l.add_theme_color_override("font_color", Color(0.72, 0.76, 0.81))
	l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	return l


## Text over the bare stage: a dark edge keeps it readable on anything.
func _outline(l: Label) -> void:
	l.add_theme_color_override("font_outline_color", Color(0.02, 0.026, 0.045, 0.75))
	l.add_theme_constant_override("outline_size", 6)


func _gap(parent: Control, h: float) -> void:
	var c := Control.new()
	c.custom_minimum_size = Vector2(0, h)
	c.mouse_filter = Control.MOUSE_FILTER_IGNORE
	parent.add_child(c)
