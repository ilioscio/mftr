extends Node3D
## Ember's fire (25 §3.10): hands that burn white when the next spell is white-hot, the flame that
## tears loose from whoever he steals from and flies to him, and the token over his head that says
## whose ultimate he holds. Everyone who sees him sees all three. `main.gd` makes one and calls
## `tick` every frame after the bodies are placed.
##
## An ultimate in somebody else's hands looks and sounds like its owner's: `whose` says by which
## champion's name a unit's R goes, and `borrow` and `event` give the body its own clip for it.

const MatchClock := preload("res://scripts/match_clock.gd")
const KitIcons := preload("res://scripts/kit_icons.gd")
const FLIGHT_S := 0.38
const WHITE := Color(1.0, 0.95, 0.80)
const ORANGE := Color(1.0, 0.52, 0.12)
const FLARE := [Color(1.0, 0.97, 0.82), Color(1.0, 0.66, 0.20), Color(0.86, 0.26, 0.05)]

var main                                # main.gd, for bodies and effects
var _hot := {}                          # unit id -> its two coals, while its hands burn
var _tokens := {}                       # unit id -> [the token, whose ultimate it shows]
var _loot := {}                         # unit id -> what it held when last seen
var _flights: Array = []                # [the flame, from whom, to whom, since]
var _spat := 0.0

static var _halo: GradientTexture2D
static var _faces := {}


func _now() -> float:
	return MatchClock.ms() / 1000.0


## Whose ultimate a unit casts: its own champion's, or whoever it stole one from.
static func whose(info: Dictionary) -> String:
	var loot: String = info.get("loot", "")
	return loot if loot != "" and info.get("lent", false) else String(info.get("champion", ""))


## Before a body is animated: a borrowed ultimate plays the clip its own pack has for that (`r4`).
static func borrow(body: Node3D, info: Dictionary) -> void:
	if info.get("lent", false) and int(info.get("anim_slot", -1)) == 3 and info.get("anim_action", "") == "cast":
		body.set_meta("borrowed", int(info.get("anim_stage", 0)))
		info["anim_stage"] = 3


## What that clip's event is called, and by whose name.
static func event(body: Node3D, info: Dictionary, e: String) -> Array:
	if e.ends_with("r4") and info.get("lent", false):
		return [whose(info), e.trim_suffix("4") + ["", "2", "3", ""][int(body.get_meta("borrowed", 0)) & 3]]
	return [String(info.get("champion", "")), e]


func tick(delta: float) -> void:
	var seen := {}
	_one(main.client.own_unit_id(), main.own_body, main.own_status, true, seen)
	for id in main.remote_info:
		_one(id, main.remote_bodies.get(id), main.remote_info[id], main.remote_info[id].get("ally", false), seen)
	for id in _hot.keys():
		if not seen.has(id):
			_cool(id)
	for id in _tokens.keys():
		if not seen.has(id):
			_drop(id)
	for id in _loot.keys():
		if not main.remote_info.has(id) and id != main.client.own_unit_id():
			_loot.erase(id)
	_spat -= delta
	if _spat <= 0.0:
		_spat = 0.09
	for f in _flights.duplicate():
		_fly(f)


func _one(id: int, body, info: Dictionary, ally: bool, seen: Dictionary) -> void:
	if body == null or info.get("champion", "") == "" or not body.visible or info.get("dead", false):
		return
	seen[id] = true
	# (Kedge's next cast is another one too, but from her anchor: her hands are empty, not burning.)
	var hot: bool = info.get("hot", false) and main.client.action_of(whose(info), "moor") == ""
	if hot and not _hot.has(id):
		_kindle(id, body, info.champion)
	elif not hot and _hot.has(id):
		_cool(id)
	if hot:
		_burn(id, body)
	var loot: String = info.get("loot", "")
	if loot != "" and _loot.get(id, loot) != loot and not info.get("lent", false) and info.get("summon", "") == "":
		_steal(body, info, loot, ally)
	_loot[id] = loot
	var held: bool = loot != "" and not info.get("lent", false)
	if _tokens.has(id) and (not held or _tokens[id][1] != loot):
		_drop(id)
	if held:
		_hold(id, body, loot)


# --- White-hot hands ----------------------------------------------------------------------------

func _kindle(id: int, body: Node3D, champion: String) -> void:
	var coals := []
	for i in 2:
		var coal := Node3D.new()
		coal.add_child(_glow(ORANGE, 0.72))
		coal.add_child(_glow(WHITE, 0.38))
		add_child(coal)
		coals.append(coal)
	_hot[id] = coals
	main._vfx_play(champion, "passive", "empower", Vector3(body.position.x, 1.1, body.position.z), Vector3.UP, 0.0, "hot%d" % id)


func _cool(id: int) -> void:
	for coal in _hot[id]:
		coal.queue_free()
	_hot.erase(id)


func _burn(id: int, body: Node3D) -> void:
	var hands := _hands(body)
	for i in 2:
		var coal: Node3D = _hot[id][i]
		coal.position = hands[i]
		coal.scale = Vector3.ONE * (1.0 + 0.16 * sin(_now() * 17.0 + i * 2.0) + 0.08 * sin(_now() * 31.0 + id))
		if _spat <= 0.0:
			main.vfx.play({"kit": "flare", "ramp": PackedColorArray(FLARE), "count": 2, "speed": 1.5, "size": 0.75, "lifetime": 0.34}, hands[i], Vector3.UP)


func _hands(body: Node3D) -> Array:
	var out := [body.position + Vector3(-0.3, 1.1, 0), body.position + Vector3(0.3, 1.1, 0)]
	if body.has_meta("rig"):
		var skel: Skeleton3D = body.get_meta("rig").skeleton
		for i in 2:
			var bone := skel.find_bone(["hand_l", "hand_r"][i])
			if bone >= 0:
				var pose := skel.get_bone_global_pose(bone)
				out[i] = skel.global_transform * (pose.origin + pose.basis.y.normalized() * 0.09)
	return out


# --- What he stole ------------------------------------------------------------------------------

## The nearest enemy of his with that name: the flame starts there.
func _steal(body: Node3D, info: Dictionary, loot: String, ally: bool) -> void:
	var from = null
	var near := 14.0
	if not ally and main.own_status.get("champion", "") == loot and main.own_body != null:
		from = main.own_body
		near = main.own_body.position.distance_to(body.position)
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		if u.champion == loot and u.ally != ally and main.remote_bodies.has(id):
			var d: float = main.remote_bodies[id].position.distance_to(body.position)
			if d < near:
				near = d
				from = main.remote_bodies[id]
	if from == null:
		return
	var flame := Node3D.new()
	flame.add_child(_glow(ORANGE, 1.5))
	flame.add_child(_glow(WHITE, 0.75))
	flame.position = from.position + Vector3(0, 1.3, 0)
	add_child(flame)
	main._vfx_play(info.champion, "r", "impact", flame.position, (from.position - body.position).normalized())
	_flights.append([flame, flame.position, body, _now()])


func _fly(f: Array) -> void:
	var t: float = (_now() - f[3]) / FLIGHT_S
	if t >= 1.0 or not is_instance_valid(f[2]):
		if is_instance_valid(f[2]):
			main.vfx.play({"kit": "burst", "ramp": PackedColorArray(FLARE), "count": 16, "speed": 2.6}, _hands(f[2])[1])
		f[0].queue_free()
		_flights.erase(f)
		return
	var to: Vector3 = _hands(f[2])[1]
	var last: Vector3 = f[0].position
	f[0].position = (f[1] as Vector3).lerp(to, t * t) + Vector3(0, 1.5 * t * (1.0 - t), 0)
	main.vfx.play({"kit": "flare", "ramp": PackedColorArray(FLARE), "count": 3, "speed": 1.2, "size": 1.1, "lifetime": 0.3}, f[0].position, last - f[0].position)


func _hold(id: int, body: Node3D, loot: String) -> void:
	if not _tokens.has(id):
		var token := Node3D.new()
		var back := _glow(ORANGE, 0.95)
		token.add_child(back)
		var face := Sprite3D.new()
		face.texture = _face(loot)
		face.pixel_size = 0.0040
		face.billboard = BaseMaterial3D.BILLBOARD_ENABLED
		face.no_depth_test = true
		face.render_priority = 3
		token.add_child(face)
		add_child(token)
		_tokens[id] = [token, loot]
	var token: Node3D = _tokens[id][0]
	token.position = Vector3(body.position.x, 2.95 + float(body.get_meta("lift", 0.0)) + 0.05 * sin(_now() * 3.1), body.position.z)
	token.get_child(0).scale = Vector3.ONE * (1.0 + 0.10 * sin(_now() * 13.0))


func _drop(id: int) -> void:
	_tokens[id][0].queue_free()
	_tokens.erase(id)


# --- Pieces -------------------------------------------------------------------------------------

static func _face(champion: String) -> Texture2D:
	if not _faces.has(champion):
		var glyph: String = KitIcons.GLYPHS.get(champion.to_lower() + ".r", KitIcons.GLYPHS["steal"])
		var img := Image.new()
		img.load_svg_from_string('<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">' + glyph.replace("#fff", "#fff3cf").replace("#000", "#5a1604") + "</svg>", 2.0)
		_faces[champion] = ImageTexture.create_from_image(img)
	return _faces[champion]


## A round light that always faces the camera, `size` m across.
static func _glow(color: Color, size: float) -> MeshInstance3D:
	if _halo == null:
		var g := Gradient.new()
		g.offsets = PackedFloat32Array([0.0, 0.25, 0.6, 1.0])
		g.colors = PackedColorArray([Color.WHITE, Color(1, 1, 1, 0.75), Color(1, 1, 1, 0.18), Color(1, 1, 1, 0)])
		_halo = GradientTexture2D.new()
		_halo.gradient = g
		_halo.fill = GradientTexture2D.FILL_RADIAL
		_halo.fill_from = Vector2(0.5, 0.5)
		_halo.fill_to = Vector2(0.5, 0.0)
	var quad := QuadMesh.new()
	quad.size = Vector2(size, size)
	var m := StandardMaterial3D.new()
	m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	m.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
	m.billboard_mode = BaseMaterial3D.BILLBOARD_ENABLED
	m.billboard_keep_scale = true
	m.albedo_texture = _halo
	m.albedo_color = color
	var node := MeshInstance3D.new()
	node.mesh = quad
	node.material_override = m
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	return node
