extends "res://scripts/item_cell.gd"
## An item in a recommended build (18 §8.1): its icon, its name, when to take it and its price,
## numbered when the order matters. Clicks work as on any item.

const HEIGHT := 78.0


func _init(entry: Dictionary) -> void:
	super(entry, 56.0, false)
	custom_minimum_size = Vector2(150, HEIGHT)
	size_flags_horizontal = Control.SIZE_EXPAND_FILL


func _draw() -> void:
	var box := Rect2(Vector2.ONE, size - Vector2(2, 2))
	var chosen: bool = look.get("chosen", false)
	var next: bool = look.get("goal", false)
	draw_rect(box, Color(0.17, 0.145, 0.08) if chosen else (Color(0.13, 0.145, 0.175) if _hover else Color(0.075, 0.088, 0.112)))
	draw_rect(box, Color(1.0, 0.92, 0.65) if chosen else (GOLD.darkened(0.25) if next else Color(0.2, 0.22, 0.27)), false, 2.0 if chosen else 1.0)
	var icon := Rect2(Vector2(10, 11), Vector2(side, side))
	draw_texture_rect(ItemIcons.icon(item), icon, false)
	var x := icon.end.x + 10.0
	var w := size.x - x - 6.0
	var font := ThemeDB.fallback_font
	_line(font, Vector2(x, 25), item.name, w, 14, Color(0.95, 0.9, 0.78))
	_line(font, Vector2(x, 43), look.get("why", ""), w, 12, Color(0.66, 0.7, 0.76))
	var owned: bool = look.get("owned", false)
	draw_string(font, Vector2(x, 63), "Owned" if owned else label, HORIZONTAL_ALIGNMENT_LEFT, w, 13, GREEN if owned else (GOLD if look.get("affordable", false) else DEAR))
	# How much of it is paid for, along the bottom.
	var paid: float = look.get("paid", 0.0)
	if paid > 0.0 and not owned:
		draw_rect(Rect2(box.position + Vector2(1, box.size.y - 4), Vector2((box.size.x - 2.0) * paid, 3)), GREEN.darkened(0.1))
	var step: int = look.get("step", 0)
	if step > 0:
		var c := icon.position + Vector2(2, 2)
		draw_circle(c, 11.0, Color(0.05, 0.05, 0.06))
		draw_circle(c, 9.5, GREEN.darkened(0.3) if owned else GOLD.darkened(0.15))
		draw_string(font, c + Vector2(-10, 5), "%d" % step, HORIZONTAL_ALIGNMENT_CENTER, 20, 13, Color(0.08, 0.07, 0.04))


## One line of text, ending in "…" where it doesn't fit.
func _line(font: Font, at: Vector2, text: String, w: float, px: int, color: Color) -> void:
	var line := TextLine.new()
	line.add_string(text, font, px)
	line.width = w
	line.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	line.draw(get_canvas_item(), at - Vector2(0, line.get_line_ascent()), color)
