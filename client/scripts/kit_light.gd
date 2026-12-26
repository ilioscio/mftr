extends Node3D
## People as light (25 §3.9): whoever rides in a friend, or was called and is being carried, has
## no body, only a small sun with a tail that flies to its host and circles them, and the host
## shines while it's there. Whoever is thrown on flies an arc, glowing, and lands on their mark.
## `main.gd` makes one, calls `tick` after the bodies are placed, and asks `ridden` where our own
## champion is seen.

const GOLD := Color(1.0, 0.84, 0.42)
const WHITE := Color(1.0, 0.98, 0.86)
const TAIL := Color(1.0, 0.76, 0.18)
const NEAR := 1.3                    # this near a friend it's riding in them (m)
const MatchClock := preload("res://scripts/match_clock.gd")
const LightTrail := preload("res://scripts/light_trail.gd")
const HALO := 2.5                    # how wide the light round somebody thrown is (m)
const ARC := 2.6                     # how high a throw goes (m)

var main
var _suns := {}                      # unit id -> its light
var _thrown := {}                    # unit id -> {at, len}
var _shining := {}                   # body -> when it last carried somebody
var _over: ShaderMaterial
var _lit: ShaderMaterial             # a body that is light through and through (thrown)
var _comets := {}                    # unit id -> {trail, halo}, while they fly
var _tails := []                     # trails whose head has landed
static var _ball: SphereMesh
const KitFire := preload("res://scripts/kit_fire.gd")

static var _mats := {}


func _now() -> float:
	return MatchClock.ms() / 1000.0


## Everyone who can be light: [id, body, is riding, is dashing, is on our side, champion]
## (whoever stole a call home makes light as its owner does).
func _people() -> Array:
	var out := []
	if main.own_body != null:
		var s: Dictionary = main.own_status
		out.append([main.client.own_unit_id(), main.own_body, float(s.get("riding", 0.0)) > 0.0 and not s.get("dead", false), s.get("dashing", false), true, KitFire.whose(s)])
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		if u.champion != "" and u.get("summon", "") == "" and main.remote_bodies.has(id):
			out.append([id, main.remote_bodies[id], u.get("riding", false), u.get("dashing", false), u.ally, KitFire.whose(u)])
	return out


## Whose body `at` is in: the nearest friend's who has one.
func _host(people: Array, id: int, ally: bool, at: Vector3) -> Node3D:
	var best: Node3D = null
	var near := NEAR
	for p in people:
		if p[0] == id or p[2] or p[4] != ally:
			continue
		var d := Vector2(p[1].position.x - at.x, p[1].position.z - at.z).length()
		if d < near:
			near = d
			best = p[1]
	return best


## Where our own champion is seen: inside a friend, exactly where they are drawn.
func ridden(own: Vector3) -> Vector3:
	if float(main.own_status.get("riding", 0.0)) <= 0.0 or main.own_body == null:
		return own
	var host := _host(_people(), main.client.own_unit_id(), true, own)
	return host.position if host != null else own


func tick(delta: float) -> void:
	for t in _tails.duplicate():
		if not t.fade(main.camera, delta):
			_tails.erase(t)
			t.queue_free()
	var people := _people()
	var seen := {}
	for p in people:
		var id: int = p[0]
		var body: Node3D = p[1]
		if p[2]:
			seen[id] = true
			_thrown.erase(id)
			if not _suns.has(id):
				_suns[id] = _sun(body.position)
				var maker := _light_of(people, id, p[5])
				main._vfx_play(maker, main.client.action_of(maker, "ride") if maker == p[5] else "r", "start", Vector3(body.position.x, 1.0, body.position.z), Vector3.UP, 0.0, "light%d" % id)
			body.visible = false
			var host := _host(people, id, p[4], body.position)
			_fly(_suns[id], body.position, host, delta, id)
			if host != null:
				if host == main.own_body and not _suns[id].has_meta("inside") and _light_of(people, id, p[5]) == p[5]:
					# Somebody goes inside us. The rest hear where they went from; we hear it here.
					_suns[id].set_meta("inside", true)
					main._sfx_play(p[5], [main.client.action_of(p[5], "ride") + ".enter"], Vector3(host.position.x, 1.0, host.position.z))
				_shining[host] = _now()
		elif _suns.has(id):
			_suns[id].queue_free()
			_suns.erase(id)
			body.visible = true
			if p[3]:
				# Straight from somebody's hands into a dash: thrown.
				_thrown[id] = {"at": _now(), "len": _airtime(people)}
			else:
				main._vfx_play(p[5], main.client.action_of(p[5], "release"), "land", Vector3(body.position.x, 1.0, body.position.z), Vector3.UP)
		if _thrown.has(id):
			_soar(id, body, p[3], delta)
	for id in _comets.keys():
		if not _thrown.has(id):
			_end_comet(id)
	for id in _suns.keys():
		if not seen.has(id):
			_suns[id].queue_free()
			_suns.erase(id)
	for body in _shining.keys():
		if not is_instance_valid(body):
			_shining.erase(body)
			continue
		var on: bool = _now() - _shining[body] < 0.1
		_shine(body, on)
		if not on:
			_shining.erase(body)


## Whose effects to play: the one who makes light of people, who need not be the one who is it.
func _light_of(people: Array, id: int, champion: String) -> String:
	if main.client.action_of(champion, "ride") != "":
		return champion
	for p in people:
		if p[0] != id and main.client.action_info(p[5], "r").get("shape", "") == "call":
			return p[5]
	return champion


## How long a throw is in the air: what its landing takes to walk out of (`Throw::airtime`).
func _airtime(people: Array) -> float:
	for p in people:
		var info: Dictionary = main.client.action_info(p[5], "r2")
		if main.client.action_info(p[5], "r").get("shape", "") == "call":
			return 0.42 + (float(info.get("radius", 1.75)) * 100.0 + 65.0) / 335.0
	return 1.1


func _soar(id: int, body: Node3D, dashing: bool, delta: float) -> void:
	var t: float = (_now() - _thrown[id].at) / _thrown[id].len
	var model = body.get_node_or_null("Model")
	if (not dashing and t > 0.15) or t > 1.2:
		_thrown.erase(id)
		_shine(body, false)
		return
	_shine(body, true, true)
	var up := ARC * 4.0 * clampf(t, 0.0, 1.0) * (1.0 - clampf(t, 0.0, 1.0))
	body.set_meta("lift", float(body.get_meta("lift", 0.0)) + up)
	if model != null:
		model.position.y += up
	# A comet: the light round them, and what they leave in the air.
	if not _comets.has(id):
		var trail := LightTrail.new()
		trail.color = TAIL
		trail.width = 1.15
		trail.life = 0.55
		add_child(trail)
		var halo := _halo(HALO)
		add_child(halo)
		_comets[id] = {"trail": trail, "halo": halo}
	var at: Vector3 = (model as Node3D).global_position + Vector3(0.0, 0.95, 0.0) if model != null else body.global_position + Vector3(0.0, 1.0 + up, 0.0)
	_comets[id].trail.push(at, main.camera, delta)
	var halo: Node3D = _comets[id].halo
	# Behind them, so that their own shape stays dark against it no more than it must.
	var away: Vector3 = (at - main.camera.global_position).normalized()
	halo.look_at_from_position(at + away * 0.7, main.camera.global_position, Vector3.UP, true)
	halo.scale = Vector3.ONE * (1.0 + 0.08 * sin(_now() * 14.0))


func _end_comet(id: int) -> void:
	_tails.append(_comets[id].trail)
	_comets[id].halo.queue_free()
	_comets.erase(id)


## Soft light, `size` m across, to be turned to the camera.
static func _halo(size: float) -> MeshInstance3D:
	var halo := MeshInstance3D.new()
	var quad := QuadMesh.new()
	quad.size = Vector2.ONE * size
	halo.mesh = quad
	halo.material_override = _halo_mat()
	halo.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	halo.top_level = true
	return halo


static func _halo_mat() -> StandardMaterial3D:
	if not _mats.has("halo"):
		var m := StandardMaterial3D.new()
		m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		var g := GradientTexture2D.new()
		g.width = 64
		g.height = 64
		g.fill = GradientTexture2D.FILL_RADIAL
		g.fill_from = Vector2(0.5, 0.5)
		g.fill_to = Vector2(1.0, 0.5)
		var ramp := Gradient.new()
		ramp.set_color(0, Color(1.0, 0.98, 0.84, 1.0))
		ramp.set_color(1, Color(1.0, 0.76, 0.16, 0.0))
		ramp.add_point(0.4, Color(1.0, 0.85, 0.36, 0.8))
		ramp.add_point(0.7, Color(1.0, 0.78, 0.2, 0.28))
		g.gradient = ramp
		m.albedo_texture = g
		_mats["halo"] = m
	return _mats["halo"]


# --- The light itself ---------------------------------------------------------------------------

func _sun(at: Vector3) -> Node3D:
	var root := Node3D.new()
	root.set_meta("at", Vector3(at.x, 1.1, at.z))
	var core := MeshInstance3D.new()
	if _ball == null:
		_ball = SphereMesh.new()
		_ball.radius = 0.17
		_ball.height = 0.34
		_ball.radial_segments = 16
		_ball.rings = 8
	core.mesh = _ball
	core.material_override = _mat(WHITE)
	core.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(core)
	root.add_child(_halo(1.25))
	var trail := LightTrail.new()
	trail.color = TAIL
	trail.width = 0.5
	trail.life = 0.4
	root.add_child(trail)
	add_child(root)
	return root


func _fly(sun: Node3D, at: Vector3, host: Node3D, delta: float, id: int) -> void:
	var to := Vector3(at.x, 1.1, at.z)
	if host != null:
		# Round the host's shoulders, once a second and a bit.
		var a := _now() * 5.2 + id
		to = host.position * Vector3(1, 0, 1) + Vector3(cos(a) * 0.62, 1.35 + 0.22 * sin(_now() * 2.3) + float(host.get_meta("lift", 0.0)), sin(a) * 0.62)
	var p: Vector3 = sun.get_meta("at")
	p = p.lerp(to, 1.0 - exp(-delta * 22.0))
	sun.set_meta("at", p)
	(sun.get_child(0) as Node3D).position = p
	var away: Vector3 = (p - main.camera.global_position).normalized()
	var halo: Node3D = sun.get_child(1)
	halo.look_at_from_position(p + away * 0.2, main.camera.global_position, Vector3.UP, true)
	halo.scale = Vector3.ONE * (1.0 + 0.1 * sin(_now() * 9.0))
	sun.get_child(2).push(p, main.camera, delta)


## The host shines at the edges: everyone can see who carries whom.
func _shine(body: Node3D, on: bool, through := false) -> void:
	if not body.has_meta("rig"):
		return
	var mesh = body.get_meta("rig").model.get_node_or_null("Skeleton/Mesh")
	if mesh == null:
		return
	if _over == null:
		_over = ShaderMaterial.new()
		_over.shader = load("res://shaders/kit_ghost.gdshader")
		_over.set_shader_parameter("tint", GOLD)
		_over.set_shader_parameter("body", 0.22)
		_over.set_shader_parameter("rim", 1.1)
		_over.set_shader_parameter("flow", 0.8)
		_lit = _over.duplicate()
		_lit.set_shader_parameter("tint", Color(1.0, 0.9, 0.56))
		_lit.set_shader_parameter("body", 1.72)
		_lit.set_shader_parameter("rim", 1.5)
	var ours: bool = mesh.material_overlay == _over or mesh.material_overlay == _lit
	if on and (mesh.material_overlay == null or ours):
		mesh.material_overlay = _lit if through else _over
	elif not on and ours:
		mesh.material_overlay = null


static func _mat(color: Color) -> StandardMaterial3D:
	var key := color.to_html()
	if not _mats.has(key):
		var m := StandardMaterial3D.new()
		m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		m.albedo_color = color
		_mats[key] = m
	return _mats[key]
