extends Node3D
## Solid things that burst out of the ground where something struck: crystals of ice, fangs of
## bone, slabs of stone (29 §4.12). They fill the circle that was hit and never leave it, stand a
## moment and are gone. One batch per material, drawn only while something of it stands.

const KINDS := ["ice", "fangs", "slabs"]
const CAPACITY := 192
const CLOCK := 1000.0                    # the shader's clock starts over after this long (s)

var _batches := {}                       # kind -> {mm, node, mat, next, until}
var _rng := RandomNumberGenerator.new()
var _t := 0.0


func _ready() -> void:
	_rng.seed = 23
	# Made and drawn once now, empty: the first of them in a fight would stall it (29 §5).
	for kind in KINDS:
		_batch(kind).until = 0.5


## `count` of `kind` across the circle of `radius` m at `at`, `height` m tall at the rim, standing
## for `life` s. Those at the rim come first when `inward`, else the middle does.
func burst(kind: String, at: Vector3, radius: float, count: int, height: float, life: float, ramp: PackedColorArray) -> void:
	var b := _batch(kind)
	var mm: MultiMesh = b.mm
	b.node.visible = true
	b.until = maxf(b.until, _t + life + 0.3)
	set_process(true)
	for i in count:
		# Two thirds of them ring the rim, evenly; the rest fill the middle.
		var rim := i * 3 < count * 2
		var ring := ceili(count * 2 / 3.0)
		var a := TAU * (float(i) / ring if rim else _rng.randf()) + _rng.randf_range(-0.12, 0.12)
		var h := height * (_rng.randf_range(0.75, 1.1) if rim else _rng.randf_range(0.4, 0.7))
		var wide := h * _rng.randf_range(0.30, 0.42) * (0.72 if kind == "fangs" else 1.0)
		# Leaning out, its tip no farther out than the circle.
		var lean := _rng.randf_range(0.25, 0.5) if rim else _rng.randf_range(-0.2, 0.3)
		var out := maxf(radius - sin(maxf(lean, 0.0)) * h - wide * 0.5, radius * 0.3) if rim else radius * 0.62 * sqrt(_rng.randf())
		var dir := Vector3(cos(a), 0.0, sin(a))
		var basis := Basis(dir.cross(Vector3.UP).normalized(), -lean) * Basis(Vector3.UP, _rng.randf() * TAU) * Basis.from_scale(Vector3(wide, h, wide))
		var n: int = b.next
		b.next = (n + 1) % CAPACITY
		mm.set_instance_transform(n, Transform3D(basis, Vector3(at.x, 0.0, at.z) + dir * out))
		mm.set_instance_color(n, ramp[0].lerp(ramp[mini(1, ramp.size() - 1)], _rng.randf()).srgb_to_linear())
		mm.set_instance_custom_data(n, Color(_t + 0.05 * out / maxf(radius, 0.1), life * _rng.randf_range(0.85, 1.0), _rng.randf(), {"ice": 0.55, "fangs": 0.10, "slabs": 0.0}[kind]))


## Whether anything stands (for measurements).
func standing() -> bool:
	return is_processing()


func _process(delta: float) -> void:
	_t += delta
	var any := false
	for kind in _batches:
		var b: Dictionary = _batches[kind]
		b.node.visible = _t < b.until
		any = any or b.node.visible
		if b.node.visible:
			b.mat.set_shader_parameter("now", _t)
	if not any:
		if _t > CLOCK:
			# Nothing stands: the clock can start over, and what's left of the old one is cleared.
			_t = 0.0
			for kind in _batches:
				_batches[kind].until = 0.0
				for i in CAPACITY:
					_batches[kind].mm.set_instance_custom_data(i, Color(-1.0, 0.0, 0.0, 0.0))
		set_process(false)


func _batch(kind: String) -> Dictionary:
	if _batches.has(kind):
		return _batches[kind]
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.use_custom_data = true
	mm.mesh = piece(kind)
	mm.instance_count = CAPACITY
	for i in CAPACITY:
		mm.set_instance_custom_data(i, Color(-1.0, 0.0, 0.0, 0.0))
	var node := MultiMeshInstance3D.new()
	node.multimesh = mm
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	node.custom_aabb = AABB(Vector3(-1e4, -1e4, -1e4), Vector3(2e4, 2e4, 2e4))
	var mat := ShaderMaterial.new()
	mat.shader = load("res://shaders/erupt.gdshader")
	mat.set_shader_parameter("gloss", 1.0 if kind == "ice" else 0.0)
	node.material_override = mat
	add_child(node)
	_batches[kind] = {"mm": mm, "node": node, "mat": mat, "next": 0, "until": 0.0}
	return _batches[kind]


## One of them, a metre tall and about a metre wide, standing on the origin.
static func piece(kind: String) -> ArrayMesh:
	# Rings from foot to tip: [height, half width, how far it bends, shade].
	var rings: Array = {
		"ice": [[-0.12, 0.42, 0.0, 0.55], [0.55, 0.50, 0.0, 0.85], [0.78, 0.36, 0.02, 1.05], [1.0, 0.0, 0.06, 1.2]],
		"fangs": [[-0.12, 0.40, 0.0, 0.18], [0.10, 0.36, 0.0, 0.35], [0.45, 0.25, 0.10, 0.72], [0.78, 0.13, 0.34, 0.95], [1.0, 0.0, 0.72, 1.05]],
		"slabs": [[-0.12, 0.50, 0.0, 0.60], [0.62, 0.46, 0.05, 0.85], [0.92, 0.30, 0.10, 1.05], [1.0, 0.16, 0.12, 1.15]],
	}[kind]
	var sides: int = {"ice": 5, "fangs": 6, "slabs": 4}[kind]
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	st.set_smooth_group(-1)
	var at := func(k: int, s: int) -> Vector3:
		var ring: Array = rings[k]
		var a := TAU * (s % sides) / sides
		var w: float = ring[1] * (1.0 + 0.22 * sin((s % sides) * 2.4 + 0.7))
		return Vector3(cos(a) * w + ring[2] * 0.5, ring[0], sin(a) * w * 0.8)
	for k in rings.size() - 1:
		for s in sides:
			# Facets catch the light each in its own way.
			var facet := 0.88 + 0.24 * absf(sin(s * 1.9 + k))
			for c in [[k, s], [k + 1, s], [k + 1, s + 1], [k, s], [k + 1, s + 1], [k, s + 1]]:
				var shade: float = rings[c[0]][3] * facet
				st.set_color(Color(shade, shade, shade))
				st.add_vertex(at.call(c[0], c[1]))
	if rings[-1][1] > 0.0:
		for s in range(1, sides - 1):
			for v in [0, s, s + 1]:
				st.set_color(Color.WHITE * rings[-1][3])
				st.add_vertex(at.call(rings.size() - 1, v))
	st.generate_normals()
	return st.commit()
