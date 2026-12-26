extends PanelContainer
## The ability bar's hover tooltip (01 §13): what an ability does, its numbers at the current rank
## with their scaling, every rank's values, and what the next rank changes, colored the way
## MOBA players read them (physical orange, magic blue, AP green, hard CC gold, slows light
## blue). Everything comes from the sim's own data (`MftrClient.ability_info`), so a tooltip
## can't drift from the game.
##
## It opens short: one plain sentence and the numbers. While `FULL_KEY` is held it tells the whole
## mechanism instead (25 §7).

const WIDTH := 400.0
const FULL_KEY := KEY_SHIFT
const SHIELDS := ["support", "tunnel", "ride"]   # kinds whose shield grows with rank

# Text colors, as hex for BBCode.
const C_PHYSICAL := "ff9a3c"
const C_MAGIC := "6fb6ff"
const C_TRUE := "ffffff"
const C_AD := "ffb066"
const C_AP := "7ee07e"
const C_HEAL := "5fe08a"
const C_SHIELD := "d8e4f0"
const C_CC := "ffd24a"
const C_SLOW := "8fd8ff"
const C_DIM := "8a93a0"
const C_TEXT := "d6dbe2"
const C_NUM := "ffffff"
const C_UP := "8fe36f"

# Status icons, 24×24 SVG, drawn inline at the text's height.
const ICONS := {
	# Item effects (18): a cracked heart (Wounds), a flame (a burn), an amber crystal (stasis).
	"wounds": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 21C5 15.5 2.5 12 2.5 8.4A4.9 4.9 0 0 1 12 6.3a4.9 4.9 0 0 1 9.5 2.1C21.5 12 19 15.5 12 21z" fill="#b8323c" stroke="#3a0b10" stroke-width="1.2" stroke-linejoin="round"/><path d="M12.4 6.6l-2 4.2 3.2 1.6-2.3 4.4" fill="none" stroke="#1a0507" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>',
	"burn": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 22c-4.4 0-7-2.9-7-6.6 0-4.3 3.6-6.2 4.3-10.4 2.9 1.9 3.6 4.4 3.3 6.4 1.2-.6 2-1.9 2.2-3.5 2.4 2 4.2 4.7 4.2 7.7 0 3.6-2.6 6.4-7 6.4z" fill="#ff8a2a" stroke="#6a2a00" stroke-width="1.2" stroke-linejoin="round"/><path d="M12 21c-1.9 0-3-1.2-3-2.8 0-1.9 1.6-2.6 2-4.4 1.7 1.2 4 2.6 4 4.6 0 1.5-1.2 2.6-3 2.6z" fill="#ffd24a"/></svg>',
	"stasis": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 2l6 5-1.5 11L12 22l-4.5-4L6 7z" fill="#e8a83a" stroke="#5a3a00" stroke-width="1.2" stroke-linejoin="round"/><path d="M12 2v20M6 7l6 3 6-3" fill="none" stroke="#fff0b8" stroke-width="1" opacity=".8"/></svg>',
	# A dizzy star.
	"stun": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 2l2.6 6.3 6.8.5-5.2 4.4 1.6 6.6L12 16.3 6.2 19.8l1.6-6.6L2.6 8.8l6.8-.5z" fill="#ffd24a" stroke="#7a5a00" stroke-width="1.2" stroke-linejoin="round"/></svg>',
	# Chains around a boot: two linked rings.
	"root": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><ellipse cx="8.5" cy="12" rx="6" ry="4" fill="none" stroke="#c9b27a" stroke-width="2.6"/><ellipse cx="15.5" cy="12" rx="6" ry="4" fill="none" stroke="#e8d49a" stroke-width="2.6"/><path d="M4 21h16" stroke="#7aa35a" stroke-width="2.4" stroke-linecap="round"/></svg>',
	# An upward arrow over the ground.
	"knockup": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 2l7 8h-4.2v7H9.2v-7H5z" fill="#ffd24a" stroke="#7a5a00" stroke-width="1.2" stroke-linejoin="round"/><path d="M3 21h18" stroke="#c9a46a" stroke-width="2.4" stroke-linecap="round"/></svg>',
	# A hook pulling inward.
	"pull": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M20 4v9a6 6 0 0 1-12 0v-2" fill="none" stroke="#ffd24a" stroke-width="2.8" stroke-linecap="round"/><path d="M4 12l4-4 4 4" fill="none" stroke="#ffd24a" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/></svg>',
	# An arrow into a wall.
	"push": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M2 9.5h8V5l7 7-7 7v-4.5H2z" fill="#ffd24a" stroke="#7a5a00" stroke-width="1.2" stroke-linejoin="round"/><path d="M20.5 3v18" stroke="#c9a46a" stroke-width="3" stroke-linecap="round"/></svg>',
	# Down-pointing chevrons.
	"slow": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M5 5l7 6 7-6M5 12l7 6 7-6" fill="none" stroke="#8fd8ff" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/></svg>',
	"shield": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 2l8 3v6c0 5-3.5 9-8 11-4.5-2-8-6-8-11V5z" fill="#c6d4e2" stroke="#55606c" stroke-width="1.4" stroke-linejoin="round"/><path d="M12 5v14" stroke="#ffffff" stroke-width="1.6" opacity=".7"/></svg>',
	"heal": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M9 3h6v6h6v6h-6v6H9v-6H3V9h6z" fill="#5fe08a" stroke="#1f6b39" stroke-width="1.4" stroke-linejoin="round"/></svg>',
	# Crossed blades.
	"physical": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M4 4l11 11M20 4L9 15" stroke="#ff9a3c" stroke-width="2.6" stroke-linecap="round"/><path d="M13 17l4 4M11 17l-4 4" stroke="#b86a22" stroke-width="2.6" stroke-linecap="round"/></svg>',
	# A four-point spark.
	"magic": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 1.5c.8 5.2 2.3 7.7 7.5 10.5-5.2 2.8-6.7 5.3-7.5 10.5-.8-5.2-2.3-7.7-7.5-10.5C9.7 9.2 11.2 6.7 12 1.5z" fill="#6fb6ff" stroke="#24508a" stroke-width="1.2" stroke-linejoin="round"/></svg>',
	"true": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M12 2l9 10-9 10-9-10z" fill="#ffffff" stroke="#80868f" stroke-width="1.4" stroke-linejoin="round"/></svg>',
	"cooldown": '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><circle cx="12" cy="13" r="8.5" fill="none" stroke="#b9c3cf" stroke-width="2.2"/><path d="M12 8v5l3.5 2" fill="none" stroke="#b9c3cf" stroke-width="2.2" stroke-linecap="round"/><path d="M9 2h6" stroke="#b9c3cf" stroke-width="2.2" stroke-linecap="round"/></svg>',
}

static var _textures := {}

var _text: RichTextLabel
var _shown_key := ""
var full_shown := false                 # as if the key were held (scripted looks)


var _page := false                       # part of a page (`page`)


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	visible = false
	custom_minimum_size = Vector2(WIDTH, 0)
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color(0.035, 0.05, 0.07, 0.96)
	sb.border_color = Color(0.62, 0.52, 0.3)
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(3)
	sb.set_content_margin_all(12)
	sb.shadow_color = Color(0, 0, 0, 0.5)
	sb.shadow_size = 6
	add_theme_stylebox_override("panel", sb)
	_text = RichTextLabel.new()
	_text.bbcode_enabled = true
	_text.fit_content = true
	_text.scroll_active = false
	_text.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_text.custom_minimum_size = Vector2(WIDTH - 24, 0)
	_text.add_theme_font_size_override("normal_font_size", 14)
	_text.add_theme_font_size_override("bold_font_size", 14)
	_text.add_theme_color_override("default_color", Color.html(C_TEXT))
	add_child(_text)


static func icon(name: String) -> Texture2D:
	if not _textures.has(name):
		var img := Image.new()
		img.load_svg_from_string(ICONS[name], 2.0)
		_textures[name] = ImageTexture.create_from_image(img)
	return _textures[name]


## Shows the tooltip for `info` (from `ability_info`) above `anchor` (overlay coordinates),
## clamped to `bounds`. `key` is the cast binding; `level_key` the level-up binding.
func show_for(info: Dictionary, key: String, level_key: String, anchor: Rect2, bounds: Vector2) -> void:
	if info.is_empty():
		hide()
		return
	var full := full_shown or Input.is_key_pressed(FULL_KEY)
	var shown := "%s|%s|%s|%s" % [info, key, level_key, full]
	if shown != _shown_key or not visible:
		_shown_key = shown
		_build(info, key, level_key, full)
		reset_size()
	visible = true
	var sz := get_combined_minimum_size()
	var pos := Vector2(anchor.position.x + anchor.size.x / 2.0 - sz.x / 2.0, anchor.position.y - sz.y - 14.0)
	pos.x = clampf(pos.x, 8.0, bounds.x - sz.x - 8.0)
	pos.y = maxf(pos.y, 8.0)
	position = pos


## The same as part of a page (the catalog, 28): no frame, as wide as its place, the numbers of
## every rank and nobody's rank in particular.
func page(info: Dictionary, key: String) -> void:
	_page = true
	visible = true
	add_theme_stylebox_override("panel", StyleBoxEmpty.new())
	custom_minimum_size = Vector2.ZERO
	size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_text.custom_minimum_size = Vector2.ZERO
	for s in ["normal_font_size", "bold_font_size"]:
		_text.add_theme_font_size_override(s, 16)
	_build(info, key, "", true)


## Shows a tooltip written by `fill` (called with the RichTextLabel when `key` changes) above
## `anchor`: items, augments.
func show_custom(key: String, fill: Callable, anchor: Rect2, bounds: Vector2) -> void:
	if key != _shown_key or not visible:
		_shown_key = key
		_text.clear()
		fill.call(_text)
		reset_size()
	visible = true
	var sz := get_combined_minimum_size()
	var pos := Vector2(anchor.position.x + anchor.size.x / 2.0 - sz.x / 2.0, anchor.position.y - sz.y - 14.0)
	pos.x = clampf(pos.x, 8.0, bounds.x - sz.x - 8.0)
	pos.y = maxf(pos.y, 8.0)
	position = pos


func _build(info: Dictionary, key: String, level_key: String, full: bool) -> void:
	var t := _text
	t.clear()
	var rank: int = info.rank
	var max_rank: int = info.max_rank
	var ranked: bool = info.ranked
	var now := clampi(rank, 1, max_rank) - 1  # index into the per-rank lists

	# Title line: name, binding, rank.
	t.append_text("[font_size=19][b][color=#f2e2b0]%s[/color][/b][/font_size]" % info.name)
	t.append_text("  [color=#%s][%s][/color]" % [C_DIM, key])
	if ranked and not _page:
		t.append_text("\n[color=#%s]Rank %d / %d[/color]" % [C_DIM, rank, max_rank] if rank > 0 else "\n[color=#%s]Not learned yet[/color]" % C_DIM)
	t.append_text("\n")

	if not full:
		_brief(info, now, level_key)
		return

	# Facts: cooldown, range, size, speed, cast time.
	var cds: PackedFloat32Array = info.cooldowns
	t.add_image(icon("cooldown"), 17, 17)
	t.append_text(" " + _per_rank(cds, now, "s", 1) if ranked else " %s s" % _num(cds[0], 1))
	if info.get("haste", 0.0) > 0.0:
		t.append_text(" [color=#%s](%d ability haste)[/color]" % [C_DIM, roundi(info.haste)])
	var facts := []
	if info.get("range", 0.0) > 0.0:
		facts.append("Range %d" % roundi(info.range))
	if info.kind == "strike" and info.get("cone", false):
		pass  # a fan: its indicator shows how wide
	elif info.has("radius") and info.kind in ["area", "nova", "brace", "guard", "tunnel", "mirror", "mist", "effigy", "strings", "throw", "moor", "hold", "tide"]:
		facts.append("Radius %d" % roundi(info.radius))
	elif info.has("radius") and info.kind != "wall":
		facts.append("Width %d" % roundi(info.radius * 2.0))
	if info.get("speed", 0.0) > 0.0:
		facts.append("Speed %d" % roundi(info.speed))
	if info.get("windup", 0.0) > 0.0:
		facts.append("Cast %s s" % _num(info.windup, 2))
	if info.get("channel", 0.0) > 0.0:
		facts.append("Channel %s s" % _num(info.channel, 2))
	if not facts.is_empty():
		t.append_text("\n[color=#%s]%s[/color]" % [C_DIM, "   ·   ".join(facts)])

	# What it does.
	t.append_text("\n\n")
	_describe(info, now)
	_riders(info, false)
	_stages(info, now)
	_riders(info, true)

	# Every rank, and what the next one changes.
	if ranked and max_rank > 1:
		var rows := []
		if info.has("damage"):
			rows.append(["Damage", _per_rank(info.damage.base, now, "", 0, _damage_color(info.damage.kind))])
		if info.has("heal"):
			rows.append(["Heal", _per_rank(info.heal.base, now, "", 0, C_HEAL)])
		if info.has("shield") and info.kind in SHIELDS:
			rows.append(["Shield", _per_rank(info.shield.base, now, "", 0, C_SHIELD)])
		if not _page:
			rows.append(["Cooldown", _per_rank(cds, now, "s", 1)])
		t.append_text("\n")
		for r in rows:
			t.append_text("\n[color=#%s]%s:[/color] %s" % [C_DIM, r[0], r[1]])
		if _page:
			return
		if rank < max_rank:
			var changes := []
			if rank == 0:
				changes.append("learn it")
			else:
				changes = _changes(info, rank)
			if not changes.is_empty():
				t.append_text("\n\n[color=#%s]Next rank[/color] [color=#%s](%s)[/color][color=#%s]:[/color] %s" % [C_UP, C_DIM, level_key, C_UP, ",  ".join(changes)])
		else:
			t.append_text("\n\n[color=#%s]Max rank[/color]" % C_DIM)
	_mode(info)


## What this mode makes of the champion's damage (25 §7): the numbers above don't count it.
func _mode(info: Dictionary) -> void:
	if info.get("one_lane", "") != "":
		_text.append_text("\n\n[color=#%s]In this mode[/color]  %s [color=#%s]Not counted above.[/color]" % [C_CC, info.one_lane, C_DIM])


## The short form: what it's for in a sentence, its numbers one to a line, what the next rank adds.
func _brief(info: Dictionary, now: int, level_key: String) -> void:
	var t := _text
	t.append_text("\n")
	if info.get("text", "") != "":
		t.append_text("%s\n" % info.text)
	else:
		_describe(info, now)
		t.append_text("\n")
	_numbers(info, now, "")
	if info.kind == "haul":
		_row("Control", "[color=#%s]stunned[/color] for [color=#%s]%s s[/color] if they meet" % [C_CC, C_NUM, _num(info.stun, 2)])
	var steps: Array = info.get("steps", [])
	var again := 0
	var said := {}
	for s in steps:
		# (The same blow again needs no line of its own.)
		if ["damage", "cc", "shield"].any(func(what): return s.get(what, {}) != info.get(what, {})):
			var k := str([s.get("damage", {}), s.get("cc", {}), s.get("shield", {})])
			if not said.has(k):
				_numbers(s, now, "Again" if again == 0 else "Then")
			said[k] = true
		again += 1
	if info.has("recast") and info.recast.has("beat_amp"):
		_row("On the beat", "[color=#%s]%d%%[/color] damage" % [C_NUM, roundi(info.recast.beat_amp * 100.0)])
	if info.has("hot"):
		_numbers(info.hot, now, info.hot_name)
	for r in info.get("riders", []):
		_rider_row(r, now)
	var cds: PackedFloat32Array = info.cooldowns
	var cd := "[color=#%s]%s s[/color]" % [C_NUM, _num(cds[now], 1)]
	if info.get("range", 0.0) > 0.0:
		cd += "[color=#%s]   ·   Range[/color] [color=#%s]%d[/color]" % [C_DIM, C_NUM, roundi(info.range)]
	_row("Cooldown", cd)
	var rank: int = info.rank
	if info.ranked and rank > 0 and rank < int(info.max_rank):
		var changes := _changes(info, rank)
		if not changes.is_empty():
			t.append_text("\n\n[color=#%s]Next rank[/color] [color=#%s](%s)[/color]  %s" % [C_UP, C_DIM, level_key, ",  ".join(changes)])
	_mode(info)
	t.append_text("\n\n[color=#%s][font_size=12]Hold Shift for every detail[/font_size][/color]" % C_DIM)


func _row(label: String, value: String) -> void:
	_text.append_text("\n[color=#%s]%s[/color]  %s" % [C_DIM, label, value])


## One effect's numbers, a line each: damage, healing, shield, what it does to whoever it hits.
func _numbers(info: Dictionary, now: int, when: String) -> void:
	var t := _text
	var lead := func(label: String) -> void:
		var l := label if when == "" else "%s: %s" % [when, label.to_lower()]
		t.append_text("\n[color=#%s]%s[/color]  " % [C_DIM, l])
	if info.has("damage"):
		lead.call("Damage")
		_damage(info.damage, now)
	for pair in [["heal", "Heals", C_HEAL], ["shield", "Shield", C_SHIELD]]:
		if info.has(pair[0]):
			var h: Dictionary = info[pair[0]]
			lead.call(pair[1])
			t.append_text("[color=#%s]%s[/color]" % [pair[2], _num(h.base[now], 0)])
			if h.get("ap", 0.0) > 0.0:
				t.append_text(" [color=#%s](+%d%% AP)[/color] [color=#%s](%s now)[/color]" % [C_AP, roundi(h.ap * 100.0), C_DIM, _num(h.total, 0)])
			if h.get("missing_pct", 0.0) > 0.0:
				t.append_text(" [color=#%s]+%d%% of missing health[/color]" % [C_HEAL, roundi(h.missing_pct)])
			if h.has("seconds"):
				t.append_text(" for %s s" % _num(h.seconds, 1))
	if info.has("cc"):
		lead.call("Control")
		_cc_short(info.cc)
		if info.get("need", 1) > 1:
			t.append_text(" [color=#%s](%d together)[/color]" % [C_DIM, info.need])
	if info.has("pulses"):
		lead.call("Burns on")
		t.append_text("[color=#%s]%s s[/color], %d%% every %s s" % [C_NUM, _num(info.pulses.every * info.pulses.count, 1), roundi(info.pulses.share * 100.0), _num(info.pulses.every, 2)])
	if info.kind in ["effigy", "wall", "tunnel", "mirror", "mist", "guard", "brace", "ride", "steal", "form", "hold", "tide"] and info.has("duration"):
		lead.call("Lasts")
		t.append_text("[color=#%s]%s s[/color]" % [C_NUM, _num(info.duration, 1)])


func _cc_short(cc: Dictionary) -> void:
	var t := _text
	t.add_image(icon(cc.kind), 17, 17)
	var secs := _num(cc.seconds, 2)
	match cc.kind:
		"slow":
			t.append_text(" [color=#%s]slowed %d%%[/color] for %s s" % [C_SLOW, cc.pct, secs])
		"pull":
			t.append_text(" [color=#%s]pulled[/color] to you" % C_CC)
			if cc.seconds > 0.0:
				t.append_text(", stunned %s s" % secs)
		"push":
			t.append_text(" [color=#%s]knocked back[/color] %d" % [C_CC, cc.distance])
			if cc.hold > 0.0:
				t.append_text(", stunned %s s" % _num(cc.hold, 2))
			if cc.seconds > 0.0:
				t.append_text(", %s s against a wall" % secs if cc.hold > 0.0 else ", stunned %s s against a wall" % secs)
		_:
			t.append_text(" [color=#%s]%s[/color] for %s s" % [C_CC, {"stun": "stunned", "root": "rooted", "knockup": "knocked up"}.get(cc.kind, cc.kind), secs])


## What comes along with a cast, short; what the sentence at the top already says is left to it.
func _rider_row(r: Dictionary, now: int) -> void:
	match String(r.kind):
		"stealth":
			_row("Unseen", "[color=#%s]%s s[/color]" % [C_NUM, _num(r.seconds, 2)])
		"haste":
			_row("Speed", "[color=#%s]+%d%%[/color] for %s s" % [C_NUM, r.haste_pct, _num(r.seconds, 2)])
		"wake":
			_row("Puppets", "fight for [color=#%s]%s s[/color]" % [C_NUM, _num(r.seconds, 1)])
		"doom":
			_row("Marked", "[color=#%s]%s s[/color], risen for [color=#%s]%s s[/color]" % [C_NUM, _num(r.seconds, 1), C_NUM, _num(r.rise, 1)])
		"soul":
			_row("Soul", "[color=#%s]%s s[/color], its owner takes [color=#%s]%d%%[/color] of its damage" % [C_NUM, _num(r.seconds, 1), C_NUM, r.share_pct])
		"thread":
			_row("Thread", "[color=#%s]%s s[/color], snaps at [color=#%s]%d[/color]; [color=#%s]%d%%[/color] shared; nailed for [color=#%s]%s s[/color]" % [C_NUM, _num(r.seconds, 1), C_NUM, r.reach, C_NUM, r.share_pct, C_NUM, _num(r.nail, 1)] + _feed_row(r))
		"bind":
			_row("Bound", "[color=#%s]%s s[/color], up to [color=#%s]%d[/color] apart; [color=#%s]%d%%[/color] kept off either" % [C_NUM, _num(r.seconds, 1), C_NUM, r.reach, C_NUM, r.share_pct])
		"knot":
			_row("Knot", "after [color=#%s]%s s[/color], within [color=#%s]%d[/color], for [color=#%s]%s s[/color]; [color=#%s]%d%%[/color] shared" % [C_NUM, _num(r.delay, 1), C_NUM, r.reach, C_NUM, _num(r.seconds, 1), C_NUM, r.share_pct] + _feed_row(r))
		"mend":
			_row("Heals allies", "[color=#%s]%s[/color] [color=#%s](+%d%% AP)[/color] [color=#%s](%s now)[/color]" % [C_HEAL, _num(r.base[now], 0), C_AP, roundi(r.ap * 100.0), C_DIM, _num(r.total, 0)])


## What rank `rank` + 1 changes.
func _changes(info: Dictionary, rank: int) -> Array:
	var out := []
	for pair in [["damage", "Damage"], ["heal", "Heal"], ["shield", "Shield"]]:
		if info.has(pair[0]) and (pair[0] != "shield" or info.kind in SHIELDS):
			var base: PackedFloat32Array = info[pair[0]].base
			if not is_equal_approx(base[rank - 1], base[rank]):
				out.append("%s %s → [color=#%s]%s[/color]" % [pair[1], _num(base[rank - 1], 0), C_UP, _num(base[rank], 0)])
	var cds: PackedFloat32Array = info.cooldowns
	if not is_equal_approx(cds[rank - 1], cds[rank]):
		out.append("Cooldown %s → [color=#%s]%s s[/color]" % [_num(cds[rank - 1], 1), C_UP, _num(cds[rank], 1)])
	return out


## The sentence(s) saying what the ability does, numbers at the current rank.
func _describe(info: Dictionary, now: int) -> void:
	var t := _text
	match info.kind:
		"line":
			var f: Dictionary = info.get("flight", {})
			t.append_text("Fires a missile that goes through every enemy it hits" if f.get("pierce", false) else "Fires a missile that stops at the first enemy %sit hits" % ("champion " if info.get("riders", []).any(func(r): return r.kind in ["thread", "knot"]) else ""))
			if info.has("damage"):
				t.append_text(", dealing ")
				_damage(info.damage, now)
			_cc(info, "it", info.has("damage"))
			t.append_text(".")
			_flight(f)
		"area", "nova":
			var where := "around you" if info.kind == "nova" else "at the target point"
			if info.delay > 0.0:
				t.append_text("Marks a circle %s that erupts after [color=#%s]%s s[/color], dealing " % [where, C_NUM, _num(info.delay, 2)])
			else:
				t.append_text("Strikes everywhere in a circle %s at once, dealing " % where)
			_damage(info.damage, now)
			t.append_text(" to every enemy inside")
			_cc(info, "them", true)
			t.append_text(".")
			if info.has("pulses"):
				# A lingering area: it keeps striking whoever stays in it.
				var p: Dictionary = info.pulses
				var every: float = p.every
				t.append_text(" It keeps striking every [color=#%s]%s s[/color] for [color=#%s]%s s[/color] more, dealing [color=#%s]%d%%[/color] of that to everyone still inside" % [C_NUM, _num(every, 2), C_NUM, _num(every * float(p.count), 2), C_NUM, roundi(float(p.share) * 100.0)])
				_cc(p, "them", true)
				t.append_text(".")
		"beam":
			var strikes: int = info.strikes
			t.append_text("After aiming, channels a beam for [color=#%s]%s s[/color] that strikes the first enemy in its path [color=#%s]%d[/color] times, dealing " % [C_NUM, _num(info.channel, 2), C_NUM, strikes])
			_damage(info.damage, now)
			t.append_text(" in all ([color=#%s]%s[/color] a strike" % [_damage_color(info.damage.kind), _num(float(info.damage.base[now]) / strikes, 0)])
			if info.damage.ad > 0.0 or info.damage.ap > 0.0:
				t.append_text(", [color=#%s]%s now[/color]" % [C_DIM, _num(float(info.damage.total) / strikes, 0)])
			t.append_text(")")
			_cc(info, "it", true)
			t.append_text(". You can't move while channeling; being stunned, knocked up or pulled ends it.")
			if info.get("recoil", 0.0) > 0.0:
				t.append_text(" Its recoil carries you [color=#%s]%d[/color] backwards, over walls." % [C_NUM, roundi(info.recoil)])
		"lunge":
			t.append_text("Dashes onto the enemy nearest the cursor and strikes it for ")
			_damage(info.damage, now)
			_cc(info, "it", true)
			t.append_text(". Needs an enemy in range.")
		"dash":
			if info.get("skim", 0.0) > 0.0:
				t.append_text("Dashes toward the cursor. Along a wall it goes on for up to [color=#%s]%d[/color], round the corners." % [C_NUM, roundi(info.skim)])
			elif info.get("through", false):
				t.append_text("Dashes toward the cursor, through walls and units.")
			elif info.get("hop", false):
				t.append_text("Hops toward the cursor, over units.")
			else:
				t.append_text("Dashes toward the cursor, through units, sliding along walls.")
			if info.has("veil_radius"):
				t.append_text(" Where it ends, a cloud [color=#%s]%d[/color] across hangs for [color=#%s]%s s[/color]: inside it enemies can't see you, except for a moment when you attack or cast." % [C_NUM, roundi(info.veil_radius * 2.0), C_NUM, _num(info.veil_seconds, 1)])
		"blink":
			t.append_text("Teleports toward the cursor, landing short of walls.")
			if info.has("left_radius"):
				t.append_text(" Where you stood bursts after [color=#%s]%s s[/color] in a radius of [color=#%s]%d[/color], dealing " % [C_NUM, _num(info.left_delay, 2), C_NUM, roundi(info.left_radius)])
				_damage(info.damage, now)
				_cc(info, "them", true)
				t.append_text(".")
		"strings":
			t.append_text("Every puppet within [color=#%s]%d[/color] of the point leaps to it. They land together after [color=#%s]%s s[/color], dealing " % [C_NUM, roundi(info.reach), C_NUM, _num(info.delay, 2)])
			_damage(info.damage, now)
			t.append_text(", and [color=#%s]%d%%[/color] more for each puppet after the first. With [color=#%s]%d[/color] or more, whoever they land on is " % [C_NUM, roundi(info.each_pct), C_NUM, info.need])
			if info.has("cc"):
				_cc_short(info.cc)
			t.append_text(". Without a puppet there's nothing to pull.")
		"ride":
			t.append_text("You become light inside the allied champion nearest the cursor for up to [color=#%s]%s s[/color]. Nothing can touch you there, and you can go on casting everything but movement." % [C_NUM, _num(info.duration, 1)])
			if info.has("shield"):
				t.append_text(" They carry ")
				t.add_image(icon("shield"), 17, 17)
				t.append_text(" [color=#%s]%s[/color] shield meanwhile." % [C_SHIELD, _num(info.shield.base[now], 0)])
			t.append_text(" You step out up to [color=#%s]%d[/color] toward the cursor." % [C_NUM, roundi(info.step)])
		"call":
			t.append_text("The allied champion nearest the cursor turns into light, untouchable, and flies to you. You hold them for up to [color=#%s]%s s[/color]; they can get off by pressing stop." % [C_NUM, _num(info.duration, 1)])
		"throw":
			t.append_text("Throws whoever you hold. They land on the mark, dealing ")
			_damage(info.damage, now)
			_cc(info, "them", true)
			t.append_text(".")
		"moor":
			t.append_text("Throws the anchor to the point, over anything. It lands after [color=#%s]%s s[/color] and deals " % [C_NUM, _num(info.delay, 2)])
			_damage(info.damage, now)
			_cc(info, "everyone under it", true)
			t.append_text(". It stays there until you walk up to it: meanwhile you're quick and easier to hurt, and your abilities come from where it stands. The cooldown starts when you have it back.")
		"haul_in":
			t.append_text("You haul yourself in to the anchor, over walls too, from up to [color=#%s]%d[/color] away. A stun or a root stops you. You have it in hand when you arrive." % [C_NUM, roundi(info.range)])
		"hold":
			t.append_text("After [color=#%s]%s s[/color], for [color=#%s]%s s[/color], nobody within [color=#%s]%d[/color] can dash, blink, be pushed or be pulled: friend, foe or you. Walking is free, and a dash refused isn't spent." % [C_NUM, _num(info.delay, 1), C_NUM, _num(info.duration, 1), C_NUM, roundi(info.radius)])
		"tide":
			t.append_text("After [color=#%s]%s s[/color] water runs to the middle for [color=#%s]%s s[/color]. Your side walks in [color=#%s]%d%%[/color] faster, enemies walk out [color=#%s]%d%%[/color] slower." % [C_NUM, _num(info.delay, 1), C_NUM, _num(info.duration, 1), C_NUM, info.with_pct, C_SLOW, info.against_pct])
		"turn":
			t.append_text("The tide turns, after [color=#%s]%s s[/color]: your side walks out faster, enemies walk in slower." % [C_NUM, _num(info.delay, 1)])
		"haul":
			t.append_text("Needs a thread. After [color=#%s]%s s[/color] all of yours pull tight: tied enemies are dragged up to [color=#%s]%d[/color] together, dealing " % [C_NUM, _num(info.delay, 1), C_NUM, roundi(info.distance)])
			_damage(info.damage, now)
			t.append_text(", and stunned for [color=#%s]%s s[/color] if they meet." % [C_CC, _num(info.stun, 2)])
			if info.friend > 0.0:
				t.append_text(" A tied ally is drawn [color=#%s]%d[/color] to the other end." % [C_NUM, roundi(info.friend)])
			t.append_text(" Enemies a thread is pulled across are hurt as well.")
			t.append_text(" A thread in the ground with nobody on it flies back to you and strikes everyone on its way.")
		"steal":
			t.append_text("Copies the ultimate of the enemy champion nearest the cursor. You keep it for [color=#%s]%s s[/color] and can cast it once, at your own rank; what it did with attack damage it does with ability power. The same champion can't be robbed again for [color=#%s]%s s[/color]." % [C_NUM, _num(info.duration, 0), C_NUM, _num(info.again, 0)])
		"strike":
			t.append_text("Strikes %s in front of you, dealing " % ("the first enemy champion" if info.first else "everyone"))
			_damage(info.damage, now)
			_cc(info, "it" if info.first else "them", true)
			t.append_text(".")
			if info.get("follow", false):
				t.append_text(" You go after whoever it hits.")
			if info.get("kick", 0.0) > 0.0:
				t.append_text(" It kicks you [color=#%s]%d[/color] backwards, over walls." % [C_NUM, roundi(info.kick)])
			if info.has("sweet"):
				t.append_text(" The outer edge hits for [color=#%s]%d%%[/color]" % [C_NUM, roundi(info.sweet.amp * 100.0)])
				_cc(info.sweet, "them", true)
				t.append_text(".")
		"wall":
			t.append_text("Raises a wall [color=#%s]%d[/color] long after [color=#%s]%s s[/color]. It stands for [color=#%s]%s s[/color]" % [C_NUM, roundi(info.length), C_NUM, _num(info.delay, 2), C_NUM, _num(info.duration, 1)])
			t.append_text(" and stops enemy missiles." if info.stops_shots else ".")
			if info.has("damage"):
				t.append_text(" Enemies it comes up under take ")
				_damage(info.damage, now)
				_cc(info, "them", true)
				t.append_text(".")
			if info.ride:
				t.append_text(" You ride its crest until you give a move order.")
		"tunnel":
			t.append_text("The tunnel stays open for [color=#%s]%s s[/color] and goes one way. Enemies can use it too." % [C_NUM, _num(info.duration, 1)])
			if info.has("shield"):
				t.append_text(" You and your allies come out with ")
				t.add_image(icon("shield"), 17, 17)
				t.append_text(" [color=#%s]%s[/color] shield for %s s." % [C_SHIELD, _num(info.shield.base[now], 0), _num(info.shield.seconds, 1)])
		"mirror":
			t.append_text("Hangs in the air for [color=#%s]%s s[/color]. Up to [color=#%s]%d[/color] of your bolts that touch it turn on the nearest enemy champion within %d, dealing [color=#%s]%d%%[/color] of their damage." % [C_NUM, _num(info.duration, 1), C_NUM, info.uses, roundi(info.reach), C_NUM, roundi(info.amp * 100.0)])
		"mist":
			t.append_text("Lays [color=#%s]%d[/color] clouds along the wall for [color=#%s]%s s[/color]. With no wall near the cursor it is a single cloud." % [C_NUM, info.clouds, C_NUM, _num(info.duration, 1)])
		"brace":
			t.append_text("For up to [color=#%s]%s s[/color] you take [color=#%s]%d%%[/color] less damage and store [color=#%s]%d%%[/color] of what gets through, up to [color=#%s]%d[/color]. The burst deals " % [C_NUM, _num(info.duration, 1), C_NUM, info.reduction_pct, C_NUM, info.stored_pct, C_NUM, roundi(info.cap)])
			_damage(info.damage, now)
			t.append_text(" plus what you stored")
			_cc(info, "them", true)
			t.append_text(".")
		"guard":
			t.append_text("For up to [color=#%s]%s s[/color] the next enemy ability that would hit you is stopped." % [C_NUM, _num(info.duration, 2)])
			if info.has("damage"):
				t.append_text(" Stopping one bursts around you for ")
				_damage(info.damage, now)
				_cc(info, "them", true)
				t.append_text(".")
		"form":
			_form(info, "For")
		"effigy":
			var how := "Throws a double of you ahead, where it stands" if info.count == 1 and info.range > 0.0 else ""
			if how != "":
				t.append_text("%s for up to [color=#%s]%s s[/color]." % [how, C_NUM, _num(info.duration, 1)])
			else:
				t.append_text("Leaves %s standing for up to [color=#%s]%s s[/color]." % ["a double of you" if info.count == 1 else "%d doubles of you" % info.count, C_NUM, _num(info.duration, 1)])
			if info.has("damage"):
				t.append_text(" When one goes it bursts for ")
				_damage(info.damage, now)
				_cc(info, "them", true)
				t.append_text(".")
		"trade":
			t.append_text("Trades places with your double nearest the cursor.")
		"release":
			t.append_text("Lets it go.")
		"claim":
			t.append_text("Strikes the monster or enemy minion nearest the cursor for ")
			_damage(info.damage, now)
			t.append_text(". On a monster it also heals you. Becomes [color=#%s]%s[/color] once you've taken %d big monsters ([color=#%s]%d[/color] so far)." % [C_NUM, _num(info.claim_upgraded, 0), info.claim_upgrade_at, C_NUM, info.claim_camps])
		"barrier":
			t.append_text("Shields you for ")
			t.add_image(icon("shield"), 17, 17)
			t.append_text(" [color=#%s]%s[/color] damage for %s s." % [C_SHIELD, _num(info.shield.total, 0), _num(info.shield.seconds, 1)])
		"support":
			var who := "yourself" if info.range <= 0.0 else "the ally nearest the cursor (or yourself)"
			var parts := 0
			if info.has("heal"):
				var h: Dictionary = info.heal
				t.append_text("Heals %s for " % who)
				t.add_image(icon("heal"), 17, 17)
				t.append_text(" [color=#%s]%s[/color]" % [C_HEAL, _num(h.base[now], 0)])
				if h.ap > 0.0:
					t.append_text(" [color=#%s](+%d%% AP)[/color]" % [C_AP, roundi(h.ap * 100.0)])
					if not _page:
						t.append_text(" [color=#%s](%s now)[/color]" % [C_DIM, _num(h.total, 0)])
				if h.get("missing_pct", 0.0) > 0.0:
					t.append_text(" plus [color=#%s]%d%% of missing health[/color]" % [C_HEAL, roundi(h.missing_pct)])
				parts += 1
			if info.has("shield"):
				var s: Dictionary = info.shield
				t.append_text(" and shields them for " if parts > 0 else "Shields %s for " % who)
				t.add_image(icon("shield"), 17, 17)
				t.append_text(" [color=#%s]%s[/color]" % [C_SHIELD, _num(s.base[now], 0)])
				if s.ap > 0.0:
					t.append_text(" [color=#%s](+%d%% AP)[/color]" % [C_AP, roundi(s.ap * 100.0)])
					if not _page:
						t.append_text(" [color=#%s](%s now)[/color]" % [C_DIM, _num(s.total, 0)])
				t.append_text(" for %s s" % _num(s.seconds, 1))
			t.append_text(".")


## What a missile does besides flying straight, one short sentence each.
func _flight(f: Dictionary) -> void:
	if f.is_empty():
		return
	var t := _text
	var n := func(v: Variant) -> String: return "[color=#%s]%s[/color]" % [C_NUM, v]
	if f.get("accel", 0.0) > 0.0:
		t.append_text(" It gathers speed as it goes.")
	if absf(f.get("bow", 0.0)) > 0.0:
		t.append_text(" It flies in an arc%s." % (" and ends where you aimed" if f.get("to_point", false) else ""))
	match f.get("walls", ""):
		"stop":
			t.append_text(" Walls stop it%s." % (", and it drags you there" if f.get("grapple", false) else ""))
		"bank":
			t.append_text(" It banks off walls up to %s times, each time dealing %s of its damage and getting back %s of its range." % [n.call(f.banks), n.call("%d%%" % roundi(f.amp * 100.0)), n.call("%d%%" % roundi(f.refill * 100.0))])
		"soar":
			t.append_text(" Over walls it uses only %s of its range." % n.call("%d%%" % roundi(f.cost * 100.0)))
	if f.has("split_range"):
		t.append_text(" The two halves fly %s to either side and deal %s of its damage." % [n.call(roundi(f.split_range)), n.call("%d%%" % roundi(f.split_share * 100.0))])
	if f.has("jumps"):
		t.append_text(" It jumps up to %s times to an enemy within %s, dealing %s of the last hit each time." % [n.call(f.jumps), n.call(roundi(f.jump_reach)), n.call("%d%%" % roundi(f.jump_share * 100.0))])
	if f.has("burst_radius"):
		t.append_text(" It bursts in a radius of %s for %s of its damage" % [n.call(roundi(f.burst_radius)), n.call("%d%%" % roundi(f.burst_share * 100.0))])
		if f.has("burst_cc"):
			_cc({"cc": f.burst_cc}, "them", true)
		t.append_text(".")
		if f.has("wall_cc"):
			t.append_text(" Against a wall, the burst hits")
			_cc({"cc": f.wall_cc}, "them", false)
			t.append_text(".")
	if f.get("returns", false):
		t.append_text(" Then it comes back to you.")


## What pressing the button again does, and what a white-hot cast does.
func _stages(info: Dictionary, now: int) -> void:
	var t := _text
	var steps: Array = info.get("steps", [])
	if not steps.is_empty():
		var r: Dictionary = info.recast
		var same := true
		for s in steps:
			same = same and s.kind == info.kind and s.get("damage", {}) == info.get("damage", {}) and s.get("shield", {}) == info.get("shield", {})
		t.append_text("\n\n[color=#%s]Press again[/color] [color=#%s](within %s s)[/color] " % [C_UP, C_DIM, _num(r.window, 1)])
		if steps[0].kind == "release":
			t.append_text("to let it go early.")
		elif same and info.get("riders", []).any(func(x): return x.kind == "thread"):
			t.append_text("to throw it a second time, just as hard.")
		elif same:
			t.append_text("for the same again, up to [color=#%s]%d[/color] more %s." % [C_NUM, steps.size(), "time" if steps.size() == 1 else "times"])
		else:
			for i in steps.size():
				t.append_text("" if i == 0 else "\n[color=#%s]Then:[/color] " % C_UP)
				_describe(steps[i], now)
		if r.has("beat_amp"):
			t.append_text(" Pressed on the beat, [color=#%s]%s[/color] to [color=#%s]%s s[/color] after the last, it deals [color=#%s]%d%%[/color] damage." % [C_NUM, _num(r.beat_from, 2), C_NUM, _num(r.beat_to, 2), C_NUM, roundi(r.beat_amp * 100.0)])
	if info.has("hot"):
		t.append_text("\n\n[color=#%s]%s:[/color] " % [C_CC, "Planted" if info.hot_name == "Planted" else "Empowered"])
		if info.hot_name == "Planted" and info.hot.kind in ["hold", "tide"]:
			t.append_text("The same, around the anchor.")
		elif info.hot_name == "Planted" and info.hot.kind == "strike":
			t.append_text("The anchor swings round once where it stands, dealing ")
			_damage(info.hot.damage, now)
			t.append_text(" to everyone round it.")
		else:
			_describe(info.hot, now)


## What comes along with a cast; `last`: what the press that ends it does.
func _riders(info: Dictionary, last: bool) -> void:
	var t := _text
	var now := clampi(int(info.rank), 1, int(info.max_rank)) - 1
	for r in info.get("riders", []):
		if (r.kind == "bank") != last:
			continue
		t.append_text("\n")
		match r.kind:
			"stealth":
				t.append_text("You vanish for [color=#%s]%s s[/color]" % [C_NUM, _num(r.seconds, 2)])
				t.append_text(", moving [color=#%s]%d%%[/color] faster." % [C_NUM, r.haste_pct] if r.haste_pct > 0 else ".")
			"haste":
				t.append_text("You move [color=#%s]%d%%[/color] faster for [color=#%s]%s s[/color]." % [C_NUM, r.haste_pct, C_NUM, _num(r.seconds, 2)])
			"mirror":
				t.append_text("Your doubles cast it too, for [color=#%s]%d%%[/color] of its damage." % [C_NUM, r.share_pct])
			"wake":
				t.append_text("Your bones in it, or just beside it, get up as puppets that fight for [color=#%s]%s s[/color]." % [C_NUM, _num(r.seconds, 1)])
			"doom":
				t.append_text("It marks champions for [color=#%s]%s s[/color]. One who dies marked rises on your side for [color=#%s]%s s[/color] with [color=#%s]%d%%[/color] of their health." % [C_NUM, _num(r.seconds, 1), C_NUM, _num(r.rise, 1), C_NUM, r.share_pct])
			"soul":
				t.append_text("A champion's soul is set down beside you for [color=#%s]%s s[/color]. Its owner takes [color=#%s]%d%%[/color] of the damage it takes. Once they're [color=#%s]%d[/color] away from it, it tears loose and slows them by [color=#%s]%d%%[/color] for %s s." % [C_NUM, _num(r.seconds, 1), C_NUM, r.share_pct, C_NUM, r.tear, C_SLOW, r.slow_pct, _num(r.slow, 1)])
			"thread":
				t.append_text("Its thread stays for [color=#%s]%s s[/color] in the first enemy champion it meets, or in the ground where it ends; it flies past everyone else. Cast it again to tie whoever that one hits to it. Two tied enemies each take [color=#%s]%d%%[/color] of what champions do to the other, as magic damage. One tied to a wall or to the ground can't get farther from it for [color=#%s]%s s[/color]. A dash, a blink or [color=#%s]%d[/color] between them snaps it." % [C_NUM, _num(r.seconds, 1), C_NUM, r.share_pct, C_NUM, _num(r.nail, 1), C_NUM, r.reach] + _feed(r))
			"bind":
				t.append_text("You're tied for [color=#%s]%s s[/color], and shielded too. Of what either of you suffers, [color=#%s]%d%%[/color] is kept off, and the other takes half of that; it never kills. The thread holds up to [color=#%s]%d[/color]. Cast again to give your end to another ally." % [C_NUM, _num(r.seconds, 1), C_NUM, r.share_pct, C_NUM, r.reach])
			"knot":
				t.append_text("It flies past everyone but champions and leaves a knot. After [color=#%s]%s s[/color] it ties every enemy champion within [color=#%s]%d[/color] for [color=#%s]%s s[/color]: they each take [color=#%s]%d%%[/color] of what the others suffer, and can't walk out of the ring." % [C_NUM, _num(r.delay, 1), C_NUM, r.reach, C_NUM, _num(r.seconds, 1), C_NUM, r.share_pct] + _feed(r))
			"mend":
				t.append_text("Allied champions it passes are healed for ")
				t.add_image(icon("heal"), 17, 17)
				t.append_text(" [color=#%s]%s[/color] [color=#%s](+%d%% AP)[/color]." % [C_HEAL, _num(r.base[now], 0), C_AP, roundi(r.ap * 100.0)])
			"bank":
				t.append_text("It adds all the damage you have stored, and ends the form.")
			"form":
				_form(r, "Afterwards, for")
			"refund":
				t.append_text("Hitting a champion brings %s back [color=#%s]%s s[/color] sooner." % ["QWER"[clampi(int(r.slot), 0, 3)], C_NUM, _num(r.seconds, 1)])


## What a thread gives back to whoever strikes somebody on it, in a row and in the text.
func _feed_row(r: Dictionary) -> String:
	return "; who strikes it is healed [color=#%s]%d%%[/color]" % [C_HEAL, r.feed_pct] if r.get("feed_pct", 0) > 0 else ""


func _feed(r: Dictionary) -> String:
	if r.get("feed_pct", 0) <= 0:
		return ""
	return " Your side's champions are healed for [color=#%s]%d%%[/color] of what they deal to a champion who hangs on it." % [C_HEAL, r.feed_pct]


## "For 8 s: +25% attack damage, +15% speed, -33% armor and magic resist."
func _form(f: Dictionary, lead: String) -> void:
	var parts := []
	for p in [["attack_damage_pct", "+%d%% attack damage"], ["attack_speed_pct", "+%d%% attack speed"], ["speed_pct", "+%d%% movement speed"], ["resist_pct", "+%d%% armor and magic resist"],
			["frail_pct", "−%d%% armor and magic resist"], ["wide_pct", "areas and strikes %d%% larger"], ["bank_pct", "%d%% of the damage you deal to champions is stored"]]:
		if f.has(p[0]):
			parts.append("[color=#%s]%s[/color]" % [C_NUM, p[1] % f[p[0]]])
	if f.get("reach", 0.0) > 0.0:
		parts.append("[color=#%s]+%d attack range[/color]" % [C_NUM, roundi(f.reach)])
	if f.get("flying", false):
		parts.append("[color=#%s]flight[/color] over walls and units" % C_NUM)
	_text.append_text("%s [color=#%s]%s s[/color]: %s." % [lead, C_NUM, _num(f.duration, 1), ", ".join(parts)])


## "80 (+60% AP) magic damage", with an icon, in the damage type's color.
func _damage(d: Dictionary, now: int) -> void:
	var t := _text
	var c := _damage_color(d.kind)
	t.add_image(icon(d.kind), 17, 17)
	t.append_text(" [color=#%s]%s[/color]" % [c, _num(d.base[now], 0)])
	if d.ad > 0.0:
		t.append_text(" [color=#%s](+%d%% AD)[/color]" % [C_AD, roundi(d.ad * 100.0)])
	if d.ap > 0.0:
		t.append_text(" [color=#%s](+%d%% AP)[/color]" % [C_AP, roundi(d.ap * 100.0)])
	t.append_text(" [color=#%s]%s damage[/color]" % [c, d.kind])
	if d.ad > 0.0 or d.ap > 0.0:
		if not _page:
			t.append_text(" [color=#%s](%s now)[/color]" % [C_DIM, _num(d.total, 0)])


## ", stunning it for 1.2 s" (with the status icon), or nothing.
func _cc(info: Dictionary, obj: String, after_damage: bool) -> void:
	if not info.has("cc"):
		return
	var cc: Dictionary = info.cc
	var t := _text
	t.append_text(" and " if after_damage else ", ")
	t.add_image(icon(cc.kind), 17, 17)
	var secs := _num(cc.seconds, 2)
	match cc.kind:
		"stun":
			t.append_text(" [color=#%s]stunning[/color] %s for %s s" % [C_CC, obj, secs])
		"root":
			t.append_text(" [color=#%s]rooting[/color] %s for %s s" % [C_CC, obj, secs])
		"knockup":
			t.append_text(" [color=#%s]knocking %s up[/color] for %s s" % [C_CC, obj, secs])
		"pull":
			t.append_text(" [color=#%s]pulling %s[/color] to you" % [C_CC, obj])
			if cc.seconds > 0.0:
				t.append_text(" and [color=#%s]stunning[/color] for %s s" % [C_CC, secs])
		"push":
			t.append_text(" [color=#%s]knocking %s back[/color] %d" % [C_CC, obj, cc.distance])
			if cc.through:
				t.append_text(", through any wall")
			if cc.hold > 0.0:
				t.append_text(", and [color=#%s]stunning[/color] for %s s" % [C_CC, _num(cc.hold, 2)])
			if cc.seconds > 0.0 and not cc.through:
				t.append_text(". Meeting a wall [color=#%s]stuns[/color] for %s s" % [C_CC, secs])
		"slow":
			t.append_text(" [color=#%s]slowing[/color] %s by [color=#%s]%d%%[/color] for %s s" % [C_SLOW, obj, C_SLOW, cc.pct, secs])


## "80 / 120 / [b]160[/b] / 200 / 240 s", the current rank bright, the rest dim.
func _per_rank(values: PackedFloat32Array, now: int, unit: String, decimals: int, color: String = C_NUM) -> String:
	var parts := []
	for i in values.size():
		var v := _num(values[i], decimals)
		parts.append("[b][color=#%s]%s[/color][/b]" % [color, v] if i == now else "[color=#%s]%s[/color]" % [C_DIM, v])
	var out := "[color=#%s] / [/color]" % C_DIM
	return out.join(parts) + ((" " + unit) if unit != "" else "")


static func _damage_color(kind: String) -> String:
	match kind:
		"physical":
			return C_PHYSICAL
		"true":
			return C_TRUE
	return C_MAGIC


## A number with up to `decimals` places, trailing zeros dropped.
static func _num(v: float, decimals: int) -> String:
	if decimals == 0:
		return str(roundi(v))
	if is_equal_approx(v, roundf(v)):
		return str(roundi(v))
	return String.num(v, decimals)
