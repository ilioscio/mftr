extends RefCounted
## Small effects made of light on simple shapes (23 §8): attack bolts, a hit's flash, wards.

const FLASH_S := 0.24


static func _made(shader: String, params: Dictionary) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/%s.gdshader" % shader)
	for k in params:
		m.set_shader_parameter(k, params[k])
	return m


## A bolt flying along +x, `width` m across at its head.
static func bolt(color: Color, width: float) -> MeshInstance3D:
	var node := MeshInstance3D.new()
	var quad := PlaneMesh.new()
	quad.size = Vector2(width * 3.2, width)
	quad.center_offset = Vector3(-width * 3.2 * 0.28, 0, 0)   # its head at the node (`HEAD`)
	node.mesh = quad
	node.material_override = bolt_material(color)
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	return node


static func bolt_material(color: Color) -> ShaderMaterial:
	return _made("bolt", {"color": color})


## A hit's flash at `at` (in `parent`'s space), `size` m across: it opens and goes by itself.
static func flash(parent: Node3D, at: Vector3, color: Color, core: Color, size: float) -> void:
	var node := MeshInstance3D.new()
	var quad := QuadMesh.new()
	quad.size = Vector2(size, size)
	node.mesh = quad
	var mat := _made("burst", {"color": color, "core_color": core, "turn": randf() * TAU})
	node.material_override = mat
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	node.position = at
	parent.add_child(node)
	var t := node.create_tween()
	t.tween_method(func(age: float): mat.set_shader_parameter("age", age), 0.0, 1.0, FLASH_S)
	t.tween_callback(node.queue_free)


static func bubble_material(color: Color, strength := 1.0) -> ShaderMaterial:
	return _made("bubble", {"color": color, "strength": strength})
