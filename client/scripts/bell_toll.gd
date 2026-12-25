extends Node3D
## Rook's rings spent at once (29 §4.11): a small bronze bell over the head of whoever was struck.
## It swings from the blow, its clapper a beat behind, and throws off a wave for each ring spent;
## then it's drawn up and is gone. Everything stays above the head: nothing on the ground, which
## belongs to areas. The bell is solid metal in two shared meshes, so any number may ring at once.

const HOLD := 0.62                       # how long it hangs there (s)
const GO := 0.16                         # and how long it takes to go
const APART := 0.11                      # from one wave to the next (s)
const HEIGHT := 3.55                     # its crown over the ground (m): clear of the health bar
const BRONZE := Color(0.56, 0.29, 0.09)
const LIGHT := Color(0.86, 0.55, 0.22)
const DARK := Color(0.15, 0.07, 0.03)
const SIZE := 0.62
const TILT := 0.85                       # its mouth is turned this far to the camera (rad)
const WAVE := [Color(1.0, 0.86, 0.56), Color(0.92, 0.52, 0.18), Color(0.55, 0.24, 0.06)]
## The bell from crown to lip and in again: [radius, height under the crown, color].
const PROFILE := [[0.0, 0.0, BRONZE], [0.15, 0.015, BRONZE], [0.25, 0.09, LIGHT], [0.285, 0.22, BRONZE], [0.295, 0.25, DARK],
	[0.295, 0.29, DARK], [0.31, 0.32, BRONZE], [0.36, 0.55, BRONZE], [0.44, 0.70, LIGHT], [0.46, 0.72, DARK], [0.54, 0.84, DARK],
	[0.55, 0.88, DARK], [0.46, 0.88, DARK], [0.34, 0.60, DARK], [0.0, 0.40, DARK]]

var _age := 0.0
var _axis := Vector3.BACK                # what it swings about, across the blow
var _follow: Node3D
var _vfx: Node3D
var _waves := 0
var _bell: MeshInstance3D
var _clapper: MeshInstance3D
static var _meshes: Array[Mesh] = []
static var _mat: StandardMaterial3D


## Ring over `body` for `rings` rings; the blow came from `from`. `vfx` draws the waves.
func strike(body: Node3D, rings: int, from: Vector3, vfx: Node3D) -> void:
	_follow = body
	_vfx = vfx
	_waves = clampi(rings, 1, 3)
	var away := body.global_position - from
	away.y = 0.0
	# Swung across the screen as much as it can be, or the swing is lost in depth.
	_axis = Vector3(0.0, 0.0, -1.0 if away.x >= 0.0 else 1.0)
	if _meshes.is_empty():
		_build()
	_bell = _piece(_meshes[0])
	_clapper = _piece(_meshes[1])
	_process(0.0)


func _piece(mesh: Mesh) -> MeshInstance3D:
	var node := MeshInstance3D.new()
	node.mesh = mesh
	node.material_override = _mat
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(node)
	return node


static func meshes() -> Array[Mesh]:
	if _meshes.is_empty():
		_build()
	return _meshes.duplicate()


static func material() -> Material:
	meshes()
	return _mat


static func _build() -> void:
	_mat = StandardMaterial3D.new()
	_mat.vertex_color_use_as_albedo = true
	_mat.vertex_color_is_srgb = true
	_mat.metallic = 0.35
	_mat.roughness = 0.38
	_mat.emission_enabled = true          # (it reads in a wall's shade and at night)
	_mat.emission = Color(0.12, 0.055, 0.015)
	_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	_meshes.append(_lathe(PROFILE, 20))
	_meshes.append(_lathe([[0.0, 0.3, DARK], [0.035, 0.31, DARK], [0.035, 0.86, DARK], [0.11, 0.92, LIGHT], [0.12, 1.0, LIGHT], [0.07, 1.07, BRONZE], [0.0, 1.09, BRONZE]], 10))


static func _lathe(profile: Array, sides: int) -> ArrayMesh:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	for i in profile.size() - 1:
		for s in sides:
			var q := []
			for c in [[i, s], [i + 1, s], [i + 1, s + 1], [i, s + 1]]:
				var row: Array = profile[c[0]]
				var a: float = TAU * c[1] / sides
				q.append([Vector3(cos(a) * row[0], -row[1], sin(a) * row[0]), row[2]])
			for j in [0, 2, 1, 0, 3, 2]:
				st.set_color(q[j][1])
				st.add_vertex(q[j][0])
	st.index()
	st.generate_normals()
	return st.commit()


func _process(delta: float) -> void:
	var was := _age
	_age += delta
	if _age > HOLD + GO or not is_instance_valid(_follow) or not _follow.is_inside_tree() or not _follow.visible:
		queue_free()
		return
	global_position = Vector3(_follow.global_position.x, HEIGHT, _follow.global_position.z)
	# In with a snap, away by shrinking up to its crown.
	var size := minf(_age / 0.06, 1.0) * (1.0 + 0.25 * exp(-_age * 16.0)) * (1.0 - smoothstep(HOLD, HOLD + GO, _age))
	basis = Basis(Vector3.RIGHT, -TILT).scaled(Vector3.ONE * maxf(size * SIZE, 0.001))
	var left := exp(-_age * 2.6)
	_bell.basis = Basis(_axis, 0.62 * left * sin(_age * 17.0 + 0.9))
	_clapper.basis = Basis(_axis, 0.72 * left * sin(_age * 17.0 - 0.5))
	for i in _waves:
		var at := 0.02 + APART * i
		if was <= at and _age > at:
			_vfx.ripple(global_position - Vector3(0.0, 0.35, 0.0), 0.36, 0.9, 0.28, WAVE)
