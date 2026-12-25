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
	# (Their color, but more of it: what is left of a muted one after this much grey is only grey.)
	champion = Color.from_hsv(champion.h, minf(champion.s * 1.5, 0.8), maxf(champion.v, 0.42))
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/mist.gdshader")
	m.set_shader_parameter("color", champion.lerp(Color.from_hsv(champion.h, minf(champion.s * 1.5, 0.5), 0.16), 0.55))
	m.set_shader_parameter("light", champion.lerp(Color.from_hsv(champion.h, 0.12, 0.80), 0.5))
	m.set_shader_parameter("edge_color", side)
	m.set_shader_parameter("radius", radius)
	m.set_shader_parameter("seed", float(key % 97) / 97.0)
	m.set_shader_parameter("snowy", 1.0 if snowy else 0.0)
	m.set_shader_parameter("strength", 0.0)
	material_override = m


## The smoke that drifts off it, in its colors.
func puffs() -> PackedColorArray:
	var m: ShaderMaterial = material_override
	var pale: Color = m.get_shader_parameter("light")
	var dark: Color = m.get_shader_parameter("color")
	return PackedColorArray([Color(pale.lerp(dark, 0.35), 0.6), Color(pale.lerp(dark, 0.7), 0.38), Color(dark, 0.0)])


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
