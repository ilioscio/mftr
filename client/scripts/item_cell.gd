extends Control
## One item in the shop (18 §8.1): its icon, its price under it, and how it stands with us:
## chosen, owned, part of our goal, affordable. It never changes size, so nothing around it
## moves. A left click chooses it, a right or double click buys (or sells) it.

const Hud := preload("res://scripts/hud.gd")
const ItemIcons := preload("res://scripts/item_icons.gd")

signal picked
signal traded

const GOLD := Color(1.0, 0.84, 0.4)
const DEAR := Color(0.62, 0.64, 0.68)
const GREEN := Color(0.45, 0.87, 0.52)

var item := {}                            # the catalog entry, or {} for an empty slot
var side := 50.0                          # the icon's size
var label := ""                           # under the icon; "" leaves none
## What's drawn over it: { chosen, owned, goal, affordable, dim (0–1: how present it is), badge }
var look := {}
var _has_label := true
var _hover := false


func _init(entry: Dictionary, icon_side: float, with_label := true) -> void:
	item = entry
	side = icon_side
	_has_label = with_label
	custom_minimum_size = Vector2(side, side + (18.0 if with_label else 0.0))
	mouse_filter = Control.MOUSE_FILTER_STOP
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	mouse_entered.connect(func(): _hover = true; queue_redraw())
	mouse_exited.connect(func(): _hover = false; queue_redraw())


## Sets its look, redrawing only when something changed.
func show_as(text: String, with: Dictionary, entry = null) -> void:
	var same: bool = text == label and with == look and (entry == null or entry.get("id", 0) == item.get("id", 0))
	if same:
		return
	label = text
	look = with
	if entry != null:
		item = entry
	queue_redraw()


func _gui_input(e: InputEvent) -> void:
	if not (e is InputEventMouseButton) or not e.is_pressed() or item.is_empty():
		return
	var mb := e as InputEventMouseButton
	if mb.button_index == MOUSE_BUTTON_RIGHT or (mb.button_index == MOUSE_BUTTON_LEFT and mb.double_click):
		accept_event()
		traded.emit()
	elif mb.button_index == MOUSE_BUTTON_LEFT:
		accept_event()
		picked.emit()


func _draw() -> void:
	var box := Rect2(Vector2.ZERO, Vector2(side, side))
	if item.is_empty():
		draw_rect(box, Color(0.02, 0.025, 0.035))
		draw_rect(box, Color(0.2, 0.22, 0.26), false, 1.0)
		return
	var dim: float = look.get("dim", 1.0)
	draw_texture_rect(ItemIcons.icon(item), box, false, Color(1, 1, 1, dim))
	if _hover:
		draw_rect(box, Color(1, 1, 1, 0.10))
	if look.get("owned", false):
		# Ours: a green corner with a check.
		var c := Vector2(side, 0)
		var s := side * 0.36
		draw_colored_polygon(PackedVector2Array([c + Vector2(-s, 0), c, c + Vector2(0, s)]), Color(0.2, 0.55, 0.28, dim))
		draw_polyline(PackedVector2Array([c + Vector2(-s * 0.5, s * 0.22), c + Vector2(-s * 0.34, s * 0.38), c + Vector2(-s * 0.1, s * 0.1)]), Color(1, 1, 1, dim), 1.8, true)
	if look.get("goal", false):
		# Part of what we're building towards: a gold tab in the other corner.
		var s := side * 0.26
		draw_colored_polygon(PackedVector2Array([Vector2.ZERO, Vector2(s, 0), Vector2(0, s)]), Color(GOLD, dim))
	if look.get("badge", "") != "":
		var fs := roundi(side * 0.28)
		Hud.text(self, ThemeDB.fallback_font, Vector2(0, side - 4.0), look.badge, fs, Color.WHITE, HORIZONTAL_ALIGNMENT_RIGHT, side - 4.0)
	if look.get("chosen", false):
		draw_rect(box.grow(1.0), Color(1.0, 0.92, 0.65), false, 3.0)
	elif look.get("frame", null) != null:
		draw_rect(box.grow(1.0), look.frame, false, 2.0)
	elif _hover:
		draw_rect(box, Color(1.0, 0.92, 0.65, 0.8), false, 1.5)
	if _has_label and label != "":
		var color := GOLD if look.get("affordable", false) else DEAR
		if look.get("owned", false) and label == "Owned":
			color = GREEN
		draw_string(ThemeDB.fallback_font, Vector2(-6.0, side + 14.0), label, HORIZONTAL_ALIGNMENT_CENTER, side + 12.0, 13, Color(color, maxf(dim, 0.25)))
