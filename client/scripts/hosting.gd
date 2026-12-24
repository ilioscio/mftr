extends PanelContainer
## Hosting for friends (13 §10), while it's on: says so, with the address to give them and a way
## to stop. In champion select and in the match's menu; `badge` is the small one during the match.

const Solo := preload("res://scripts/solo.gd")
const UiTheme := preload("res://scripts/ui_theme.gd")

static var _chosen := ""                 # the address picked when there are several

var host                                 # main.gd
var _address: Label
var _copy: Button
var _who: Label


## This computer's addresses on home networks, the likeliest one for friends first:
## `[{ ip, name }]`. Virtual adapters (WSL, virtual machines, some VPNs) have them too, so the
## first is the one the system uses towards the rest of the network.
static func addresses() -> Array:
	var out := []
	var best: String = MftrLan.main_address()
	for adapter in IP.get_local_interfaces():
		for ip in adapter.addresses:
			if MftrLan.worth_giving(ip) and not out.any(func(a): return a.ip == ip):
				out.append({"ip": ip, "name": adapter.friendly if adapter.friendly != "" else adapter.name})
	if best != "" and not out.any(func(a): return a.ip == best):
		out.append({"ip": best, "name": ""})
	var rank := func(a) -> int:
		if a.ip == best:
			return 0
		return 3 if a.ip.begins_with("169.254.") else (1 if a.ip.begins_with("192.168.") else 2)
	out.sort_custom(func(a, b): return rank.call(a) < rank.call(b) if rank.call(a) != rank.call(b) else a.ip < b.ip)
	return out


## What friends type, or "" when this computer isn't on a network.
static func to_give() -> String:
	var all := addresses()
	if all.is_empty():
		return ""
	var ip: String = _chosen if all.any(func(a): return a.ip == _chosen) else all[0].ip
	return "%s:%d" % [ip, Solo.port]


func setup(main) -> void:
	host = main
	name = "Hosting"
	add_theme_stylebox_override("panel", UiTheme._box(Color(UiTheme.INK, 0.9), Color(UiTheme.GOLD, 0.7), 1, 8, Vector4(14, 10, 14, 10)))
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 6)
	add_child(v)
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 10)
	v.add_child(top)
	var title := Label.new()
	title.text = "HOSTING FOR FRIENDS"
	title.theme_type_variation = "HeaderLabel"
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	top.add_child(title)
	var stop := Button.new()
	stop.text = "Stop hosting"
	stop.focus_mode = Control.FOCUS_NONE
	stop.tooltip_text = "Ends the match for everyone. Friends are told."
	stop.pressed.connect(func(): host._leave())
	top.add_child(stop)

	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	v.add_child(row)
	_address = Label.new()
	_address.add_theme_font_size_override("font_size", 20)
	_address.add_theme_color_override("font_color", UiTheme.TEXT)
	_address.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(_address)
	_copy = Button.new()
	_copy.text = "Copy"
	_copy.custom_minimum_size = Vector2(84, 0)
	_copy.focus_mode = Control.FOCUS_NONE
	_copy.pressed.connect(func():
		DisplayServer.clipboard_set(to_give())
		_copy.text = "Copied"
		get_tree().create_timer(1.6).timeout.connect(func():
			if is_instance_valid(_copy):
				_copy.text = "Copy"))
	row.add_child(_copy)

	var all := addresses()
	if all.size() > 1:
		var pick := OptionButton.new()
		pick.focus_mode = Control.FOCUS_NONE
		pick.fit_to_longest_item = false
		pick.clip_text = true
		pick.tooltip_text = "This computer has several network connections. Friends need the address of the one they share with you; the first is the likeliest."
		for a in all:
			pick.add_item("%s  ·  %s" % [a.name, a.ip] if a.name != "" else a.ip)
			if a.ip == _chosen:
				pick.selected = pick.item_count - 1
		pick.item_selected.connect(func(i):
			_chosen = all[i].ip
			_show())
		v.add_child(pick)
	_who = Label.new()
	_who.theme_type_variation = "HintLabel"
	_who.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	v.add_child(_who)
	_show()


func _show() -> void:
	var at := to_give()
	_address.text = at if at != "" else "Not on a network"
	_copy.visible = at != ""


## How many friends are here.
func friends(n: int) -> void:
	if to_give() == "":
		_who.text = "This computer isn't connected to a home network, so friends can't reach it."
	elif n == 0:
		_who.text = "Friends on your home network find it under Join a server, or type this address. It starts when you're ready."
	else:
		_who.text = "%s here. It starts when you're ready." % ("1 friend is" if n == 1 else "%d friends are" % n)


## The match is on.
func in_match() -> void:
	_who.text = "Friends can still join and take over a bot's champion. Stopping ends the match for everyone."


## The small one, on screen during the match.
static func badge() -> Label:
	var l := Label.new()
	l.name = "HostingBadge"
	l.text = "●  Hosting for friends  ·  %s" % to_give() if to_give() != "" else "●  Hosting for friends"
	l.add_theme_font_size_override("font_size", 15)
	l.add_theme_color_override("font_color", UiTheme.GOLD.lightened(0.25))
	l.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.9))
	l.add_theme_constant_override("outline_size", 5)
	l.position = Vector2(16, 12)
	l.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return l
