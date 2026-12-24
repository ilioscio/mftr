extends Node3D
## Rook's rings spent at once (29 §4.11): a bell of bronze light around whoever was struck, swinging
## from the blow and ringing on, and each ring that was spent rolling out as a wave of sound,
## gone before it could pass for an area. It holds for half a second, as its sound does, then
## fades. It frees itself.

const HOLD := 0.5                        # how long the bell stands at full strength (s)
const FADE := 0.4
const WAVE := 0.5                        # how long one wave takes to roll out (s)
const APART := 0.13                      # from one wave to the next (s)
const REACH := 1.6                       # how far a wave rolls (m)
const BRONZE := Color(0.92, 0.46, 0.17)
const DEEP := Color(0.78, 0.47, 0.03)

var _age := 0.0
var _full := 1.0                       # more on snow, where it covers instead of glowing
var _away := Vector3.RIGHT               # where the blow drove it
var _bell: MeshInstance3D
var _waves: Array[MeshInstance3D] = []
var _follow: Node3D
static var _hoop: TorusMesh


## Strike it around `body`, for `rings` rings, from `from`; `mesh` is the bell's shape. On snow it
## covers instead of adding light, in a deeper bronze.
func strike(body: Node3D, rings: int, from: Vector3, mesh: Mesh, snowy: bool) -> void:
	_follow = body
	_full = 1.9 if snowy else 1.0
	_away = body.global_position - from
	_away.y = 0.0
	_away = _away.normalized() if _away.length() > 0.05 else Vector3.RIGHT
	_bell = MeshInstance3D.new()
	_bell.mesh = mesh
	_bell.material_override = _mat(DEEP if snowy else BRONZE, snowy)
	_bell.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(_bell)
	if _hoop == null:
		_hoop = TorusMesh.new()
		_hoop.inner_radius = 0.965
		_hoop.outer_radius = 1.0
		_hoop.rings = 48
		_hoop.ring_segments = 5
	for i in clampi(rings, 1, 3):
		var w := MeshInstance3D.new()
		w.mesh = _hoop
		w.material_override = _mat(DEEP if snowy else BRONZE, true)
		w.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		w.visible = false
		add_child(w)
		_waves.append(w)
	_process(0.0)


static func _mat(color: Color, covers: bool) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	m.blend_mode = BaseMaterial3D.BLEND_MODE_MIX if covers else BaseMaterial3D.BLEND_MODE_ADD
	m.cull_mode = BaseMaterial3D.CULL_DISABLED
	m.vertex_color_use_as_albedo = true
	m.albedo_color = color
	return m


func _process(delta: float) -> void:
	_age += delta
	if _age > maxf(HOLD + FADE, WAVE + APART * _waves.size()):
		queue_free()
		return
	if is_instance_valid(_follow) and _follow.is_inside_tree() and _follow.visible:
		global_position = Vector3(_follow.global_position.x, 0.0, _follow.global_position.z)
	# It swings from the crown, wide at first, and shivers as struck metal does.
	var left := exp(-_age * 4.0)
	var swing := 0.34 * left * cos(_age * 15.0)
	var shiver := 1.0 + 0.05 * left * sin(_age * 70.0)
	var axis := Vector3.UP.cross(_away).normalized()
	var turn := Basis(axis, swing)
	var crown := Vector3(0.0, 2.5, 0.0)
	_bell.transform = Transform3D(turn.scaled_local(Vector3(shiver, 1.0, 2.0 - shiver)), crown - turn * crown)
	# Brightest as it's struck.
	var a := clampf(1.0 - (_age - HOLD) / FADE, 0.0, 1.0) * _full
	var m: StandardMaterial3D = _bell.material_override
	m.albedo_color.a = a * (0.8 + 0.5 * exp(-_age * 12.0))
	for i in _waves.size():
		var t := (_age - APART * i) / WAVE
		var w := _waves[i]
		w.visible = t >= 0.0 and t < 1.0
		if not w.visible:
			continue
		var out := 1.0 - pow(1.0 - t, 2.2)
		var r := lerpf(0.7, REACH, out)
		w.position = Vector3(0.0, lerpf(0.45 + 0.42 * i, 0.25, out), 0.0)
		w.scale = Vector3(r, 0.8, r)
		(w.material_override as StandardMaterial3D).albedo_color.a = 0.85 * pow(1.0 - t, 1.6)
