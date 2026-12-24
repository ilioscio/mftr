extends MeshInstance3D
## A ribbon of light behind something that flies (29 §4.10): soft at its edges, white at the head
## and its own color down the tail, always facing the camera. It covers what's behind it rather
## than adding to it, so it shows on snow. Call `push` with the head's place each frame.

const ACROSS := [-1.0, -0.35, 0.35, 1.0]

var color := Color(1.0, 0.84, 0.42)
var width := 0.5                      # at the head (m)
var life := 0.45                      # how long the tail lasts (s)
var _points := []                     # [place, when], the newest first
var _now := 0.0
static var _mat: StandardMaterial3D


func _init() -> void:
	mesh = ImmediateMesh.new()
	top_level = true
	cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	if _mat == null:
		_mat = StandardMaterial3D.new()
		_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
		_mat.vertex_color_use_as_albedo = true
		_mat.vertex_color_is_srgb = true
		_mat.disable_fog = true
	material_override = _mat


func push(at: Vector3, camera: Camera3D, delta: float) -> void:
	_now += delta
	if _points.is_empty() or (_points[0][0] as Vector3).distance_to(at) > 0.04:
		_points.push_front([at, _now])
	fade(camera, 0.0)


## The head has stopped: what's left goes out by itself. Returns whether anything is left.
func fade(camera: Camera3D, delta: float) -> bool:
	_now += delta
	while not _points.is_empty() and _now - float(_points[-1][1]) > life:
		_points.pop_back()
	var m: ImmediateMesh = mesh
	m.clear_surfaces()
	if _points.size() < 2 or camera == null:
		return not _points.is_empty()
	var rows := []
	for i in _points.size():
		var p: Vector3 = _points[i][0]
		var along: Vector3 = (_points[maxi(i - 1, 0)][0] - _points[mini(i + 1, _points.size() - 1)][0])
		var side := along.cross(camera.global_position - p).normalized()
		var age := clampf((_now - float(_points[i][1])) / life, 0.0, 1.0)
		rows.append([p, side * width * 0.5 * (1.0 - age * 0.85), age])
	m.surface_begin(Mesh.PRIMITIVE_TRIANGLES)
	for i in rows.size() - 1:
		for c in ACROSS.size() - 1:
			for v in [[i, c], [i, c + 1], [i + 1, c + 1], [i, c], [i + 1, c + 1], [i + 1, c]]:
				var row: Array = rows[v[0]]
				var u: float = ACROSS[v[1]]
				var core: float = 1.0 - absf(u)
				var tint := color.lerp(Color(1.0, 0.98, 0.88), core * (1.0 - row[2]))
				m.surface_set_color(Color(tint, (0.0 if absf(u) > 0.9 else 0.92) * pow(1.0 - row[2], 1.3)))
				m.surface_add_vertex(row[0] + row[1] * u)
	m.surface_end()
	return true
