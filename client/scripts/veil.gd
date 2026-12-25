extends MeshInstance3D
## A cloud to hide in, as layers of mist over its true circle (29 §4.12).

const LAYERS := [[0.045, 1.0], [0.40, 0.93], [0.80, 0.80], [1.15, 0.60]]     # height (m), share of the radius
var _others := 0
static var _shared: ArrayMesh


func setup(radius: float, side: Color, champion: Color, key: int, snowy: bool) -> void:
	if _shared == null:
		_shared = _build()
	mesh = _shared
	scale = Vector3(radius, 1.0, radius)
	cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/mist.gdshader")
	m.set_shader_parameter("color", champion.lerp(Color(0.10, 0.08, 0.16), 0.72))
	m.set_shader_parameter("light", champion.lerp(Color(0.72, 0.70, 0.80), 0.60))
	m.set_shader_parameter("edge_color", side)
	m.set_shader_parameter("radius", radius)
	m.set_shader_parameter("seed", float(key % 97) / 97.0)
	m.set_shader_parameter("snowy", 1.0 if snowy else 0.0)
	m.set_shader_parameter("strength", 0.0)
	material_override = m


## The clouds it runs into: [middle, radius] of each, in its own radii.
func beside(others: Array[Vector3]) -> void:
	if others.size() == _others:
		return
	_others = others.size()
	var list: Array[Vector3] = others.slice(0, 4)
	while list.size() < 4:
		list.append(Vector3.ZERO)
	(material_override as ShaderMaterial).set_shader_parameter("others", PackedVector3Array(list))


func show_at(strength: float) -> void:
	(material_override as ShaderMaterial).set_shader_parameter("strength", strength)


static func _build() -> ArrayMesh:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	for i in LAYERS.size():
		var h: float = LAYERS[i][0]
		var s: float = LAYERS[i][1]
		for c in [Vector2(-1, -1), Vector2(1, -1), Vector2(1, 1), Vector2(-1, -1), Vector2(1, 1), Vector2(-1, 1)]:
			st.set_uv(c * 0.5 + Vector2(0.5, 0.5))
			st.set_uv2(Vector2(float(i) / (LAYERS.size() - 1), 0.0))
			st.set_normal(Vector3.UP)
			st.add_vertex(Vector3(c.x * s, h, c.y * s))
	return st.commit()
