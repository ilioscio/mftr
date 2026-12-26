extends Node3D
## What an ability would do, shown on the ground before it's cast (25 §8). With the cast modes
## "press_preview" and "release" (Settings → Keys) a cast key holds the ability instead of casting
## it; a click, the key again or letting go of it casts, a right click or Esc calls it off.
##
## The shapes come from the sim, which carries the cast out on a copy of us (`client.aim_preview`):
## they are the true ones, banks and landings included.

const U := 0.01
const SHADER := preload("res://shaders/aim.gdshader")
const MOST := 48                        # points a shape may have (aim.gdshader)
const KINDS := ["line", "discs", "area"]
const AIR := Color(0.1, 0.55, 1.0)       # the same for every champion: it's ours, and only we see it
const WHITE := Color(0.92, 0.97, 1.0)
const GOLD := Color(1.0, 0.78, 0.22)
const STONE := Color(0.86, 0.82, 0.72)
## role -> [order, fill, line, line width (units), dash (units)]
const LOOKS := {
	"reach": [0, 0.0, 0.4, 4.0, 0.0],
	"way": [1, 0.0, 0.75, 12.0, 28.0],
	"then": [2, 0.12, 0.6, 4.0, 24.0],
	"place": [3, 0.26, 0.8, 5.0, 0.0],
	"hit": [4, 0.28, 0.95, 5.0, 0.0],
	"sweet": [5, 0.22, 0.95, 4.0, 0.0],
	"land": [6, 0.25, 0.9, 5.0, 0.0],
	"target": [7, 0.0, 1.0, 9.0, 0.0],
}

var main                                # main.gd
var held := -1                          # the slot being aimed
var _key: InputEvent                    # what pressed it
var _fixed = null                       # aimed there instead of at the cursor (kit_lab.gd)
var _shapes: Array[MeshInstance3D] = []


## A cast key was pressed. True: it's held for now; false: cast it at once.
func begin(slot: int, event: InputEvent) -> bool:
	if main.settings.cast_mode == "press" or _blocked() or not main.client.aims(slot):
		drop()
		return false
	if held == slot and main.settings.cast_mode == "press_preview":
		drop()
		return false                    # the key again: that's a yes
	held = slot
	_key = event
	_fixed = null
	main.attack_move_armed = false
	return true


## Our part of an input event; true if it's used up.
func takes(event: InputEvent) -> bool:
	if held < 0 or _fixed != null:
		return false
	if not event.is_pressed():
		if main.settings.cast_mode == "release" and _same_key(event):
			_cast()
			return true
		return false
	if event.is_echo():
		return false
	if event is InputEventKey and event.keycode == KEY_ESCAPE:
		drop()
		return true
	if event is InputEventMouseButton:
		if event.button_index == MOUSE_BUTTON_RIGHT:
			drop()
			return true
		if event.button_index == MOUSE_BUTTON_LEFT and main.settings.cast_mode == "press_preview" \
				and not event.alt_pressed and not main._bar_rect.has_point(main.overlay.get_local_mouse_position()):
			_cast()
			return true
	if event.is_action_pressed("stop") or event.is_action_pressed("attack_move") or event.is_action_pressed("move"):
		drop()
	return false


## Put it away without casting.
func drop() -> void:
	held = -1
	_key = null
	_fixed = null
	_draw([])


func show_at(slot: int, at: Vector2) -> void:
	drop()
	held = slot
	_fixed = at


func _cast() -> void:
	var slot := held
	drop()
	main.cast_at_cursor(slot)


## Letting go counts whatever became of Shift, Alt and Ctrl meanwhile.
func _same_key(event: InputEvent) -> bool:
	if _key is InputEventKey and event is InputEventKey:
		return event.physical_keycode == _key.physical_keycode and event.keycode == _key.keycode
	return _key is InputEventMouseButton and event is InputEventMouseButton and event.button_index == _key.button_index


## Whether something else has our attention: menus, the shop, death, typing.
func _blocked() -> bool:
	return main.client.phase() != "playing" or main.client.is_spectator() or main.own_status.get("dead", false) \
		or main.shop.visible or main.menu_panel != null or (main.pause_panel != null and main.pause_panel.visible) \
		or (main.settings_panel != null and main.settings_panel.visible) \
		or (main.blind_panel != null and main.blind_panel.visible) \
		or get_viewport().gui_get_focus_owner() is LineEdit


func _process(_delta: float) -> void:
	if held < 0:
		return
	if _blocked():
		drop()
		return
	var at = _fixed if _fixed != null else main._cursor_ground()
	_draw(main.client.aim_preview(held, at) if at != null else [])


func _draw(pieces: Array) -> void:
	for i in maxi(pieces.size(), _shapes.size()):
		if i >= _shapes.size():
			_shapes.append(_make())
		_shapes[i].visible = i < pieces.size()
		if i < pieces.size():
			_lay(_shapes[i], pieces[i])


func _make() -> MeshInstance3D:
	var node := MeshInstance3D.new()
	var quad := PlaneMesh.new()
	quad.size = Vector2.ONE
	node.mesh = quad
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	node.material_override = ShaderMaterial.new()
	node.material_override.shader = SHADER
	add_child(node)
	return node


func _lay(node: MeshInstance3D, piece: Dictionary) -> void:
	var look: Array = LOOKS[piece.role]
	var points: PackedVector2Array = piece.points
	# A plain line is as wide as its look says.
	var radius: float = piece.radius if piece.kind == "area" or piece.radius > 0.0 else look[3] * 0.5
	if points.size() > MOST:
		var fewer := PackedVector2Array()
		for i in MOST:
			fewer.append(points[roundi(i * (points.size() - 1) / float(MOST - 1))])
		points = fewer
	var box := Rect2(points[0], Vector2.ZERO)
	for p in points:
		box = box.expand(p)
	box = box.grow(radius + 2.0)
	var color := AIR
	match String(piece.role):
		"sweet":
			color = GOLD
		"place":
			color = STONE
		"reach":
			color = WHITE
		"target":
			color = GOLD
	var m: ShaderMaterial = node.material_override
	m.render_priority = look[0]
	m.set_shader_parameter("bounds", Vector4(box.position.x, box.position.y, box.end.x, box.end.y))
	m.set_shader_parameter("count", points.size())
	points.resize(MOST)
	m.set_shader_parameter("points", points)
	m.set_shader_parameter("kind", KINDS.find(piece.kind))
	m.set_shader_parameter("radius", radius)
	m.set_shader_parameter("fill_color", color)
	m.set_shader_parameter("line_color", color.lerp(Color.WHITE, 0.55))
	m.set_shader_parameter("fill", look[1])
	m.set_shader_parameter("line", look[2])
	m.set_shader_parameter("width", look[3])
	m.set_shader_parameter("dash", look[4])
	var mid := box.get_center()
	node.position = Vector3(mid.x * U, 0.04, mid.y * U)
	node.scale = Vector3(box.size.x * U, 1.0, box.size.y * U)
