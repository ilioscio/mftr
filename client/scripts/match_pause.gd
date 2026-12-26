extends RefCounted
## A match against bots stands still while its menu is open (13 §9): the player's own server stops
## the match's time, and we stop ours, so nothing happened when it goes on. Only our own hidden
## server can (`MftrLocal.hold`), and only with nobody else in the match; never one for friends.
##
## Nothing is to be won by it: no order is taken, the camera stays, and what's behind is dimmed.

const Solo := preload("res://scripts/solo.gd")
const MatchClock := preload("res://scripts/match_clock.gd")
const ANSWER_MS := 1500                  # the server says so within this, or the match goes on

var host                                 # main.gd
var on := false                          # our side stands still
var _asked := 0
var _said := false                       # …and so does the server
var _refused := false                    # until the menu is closed
var _shade: ColorRect


## Whether the menu open now stops the match (what the menu says about it).
func can() -> bool:
	return Solo.active() and not _refused


## Every frame. `open`: the match's menu, or the settings from it, is up.
func update(open: bool) -> void:
	if not open:
		_refused = false
	var want: bool = open and can() and host.client.phase() == "playing" and host._map_built and host.loading_panel == null
	if want != on:
		_stand(want)
	if on:
		var stands: bool = Solo.server.paused()
		if stands:
			_said = true
		elif _said or Time.get_ticks_msec() - _asked > ANSWER_MS:
			_refused = true
			_stand(false)
			host._say_paused()


## However the match is left, everything runs again.
func end() -> void:
	if on:
		_stand(false)


func _stand(now_on: bool) -> void:
	on = now_on
	_said = false
	_asked = Time.get_ticks_msec()
	if Solo.server != null:
		Solo.server.hold(on)
	host.client.hold(on)
	# What moves by itself (effects, animations, water) stands too.
	Engine.time_scale = 0.0 if on else 1.0
	MatchClock.hold(on)
	host.sfx.hold(on)
	if on and _shade == null:
		_make()
	if _shade != null:
		_shade.visible = on
		if on:
			var first: int = _shade.get_parent().get_child_count() - 1
			for panel in [host.pause_panel, host.settings_panel]:
				if panel != null:
					first = mini(first, panel.get_index() - (1 if panel.get_index() > _shade.get_index() else 0))
			_shade.get_parent().move_child(_shade, first)
	print("MFTR: the match %s" % ("is paused" if on else "goes on"))


func _make() -> void:
	_shade = ColorRect.new()
	_shade.name = "Paused"
	_shade.color = Color(0.01, 0.015, 0.03, 0.66)
	_shade.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	var l := Label.new()
	l.text = "PAUSED"
	l.theme_type_variation = "TitleLabel"
	l.add_theme_font_size_override("font_size", 84)
	l.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	l.anchor_top = 0.12
	l.anchor_bottom = 0.12
	l.offset_bottom = 110
	l.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_shade.add_child(l)
	host.overlay.get_parent().add_child(_shade)
