extends Node3D
## People as light (25 §3.9): whoever rides in a friend, or was called and is being carried, has
## no body, only a small sun with a tail that flies to its host and circles them, and the host
## shines while it's there. Whoever is thrown on flies an arc, glowing, and lands on their mark.
## `main.gd` makes one, calls `tick` after the bodies are placed, and asks `ridden` where our own
## champion is seen.

const GOLD := Color(1.0, 0.84, 0.42)
const WHITE := Color(1.0, 0.98, 0.86)
const TAIL := 9
const NEAR := 1.3                    # this near a friend it's riding in them (m)
const ARC := 2.6                     # how high a throw goes (m)

var main
var _suns := {}                      # unit id -> its light
var _thrown := {}                    # unit id -> {at, len}
var _shining := {}                   # body -> when it last carried somebody
var _over: ShaderMaterial
static var _ball: SphereMesh
static var _mats := {}


func _now() -> float:
	return Time.get_ticks_msec() / 1000.0


## Everyone who can be light: [id, body, is riding, is dashing, is on our side, champion].
func _people() -> Array:
	var out := []
	if main.own_body != null:
		var s: Dictionary = main.own_status
		out.append([main.client.own_unit_id(), main.own_body, float(s.get("riding", 0.0)) > 0.0 and not s.get("dead", false), s.get("dashing", false), true, s.get("champion", "")])
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		if u.champion != "" and u.get("summon", "") == "" and main.remote_bodies.has(id):
			out.append([id, main.remote_bodies[id], u.get("riding", false), u.get("dashing", false), u.ally, u.champion])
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
				main._vfx_play(maker, "w" if maker == p[5] else "r", "start", Vector3(body.position.x, 1.0, body.position.z), Vector3.UP, 0.0, "light%d" % id)
			body.visible = false
			var host := _host(people, id, p[4], body.position)
			_fly(_suns[id], body.position, host, delta, id)
			if host != null:
				if host == main.own_body and not _suns[id].has_meta("inside") and _light_of(people, id, p[5]) == p[5]:
					# Somebody goes inside us. The rest hear where they went from; we hear it here.
					_suns[id].set_meta("inside", true)
					main._sfx_play(p[5], ["w.enter"], Vector3(host.position.x, 1.0, host.position.z))
				_shining[host] = _now()
		elif _suns.has(id):
			_suns[id].queue_free()
			_suns.erase(id)
			body.visible = true
			if p[3]:
				# Straight from somebody's hands into a dash: thrown.
				_thrown[id] = {"at": _now(), "len": _airtime(people)}
			else:
				main._vfx_play(p[5], "w2", "land", Vector3(body.position.x, 1.0, body.position.z), Vector3.UP)
		if _thrown.has(id):
			_soar(id, body, p[3])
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
	for action in ["q", "w", "e"]:
		if main.client.action_info(champion, action).get("shape", "") == "ride":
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


func _soar(id: int, body: Node3D, dashing: bool) -> void:
	var t: float = (_now() - _thrown[id].at) / _thrown[id].len
	var model = body.get_node_or_null("Model")
	if (not dashing and t > 0.15) or t > 1.2:
		_thrown.erase(id)
		_shine(body, false)
		return
	_shine(body, true)
	var up := ARC * 4.0 * clampf(t, 0.0, 1.0) * (1.0 - clampf(t, 0.0, 1.0))
	body.set_meta("lift", float(body.get_meta("lift", 0.0)) + up)
	if model != null:
		model.position.y += up


# --- The light itself ---------------------------------------------------------------------------

func _sun(at: Vector3) -> Node3D:
	var root := Node3D.new()
	root.set_meta("at", Vector3(at.x, 1.1, at.z))
	root.set_meta("trail", [])
	for i in TAIL + 2:
		var m := MeshInstance3D.new()
		if _ball == null:
			_ball = SphereMesh.new()
			_ball.radius = 1.0
			_ball.height = 2.0
			_ball.radial_segments = 16
			_ball.rings = 8
		m.mesh = _ball
		m.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		# The core, a halo round it, then the tail.
		m.material_override = _mat(WHITE, 1.0) if i == 0 else (_mat(GOLD, 0.38) if i == 1 else _mat(GOLD, 0.62 * (1.0 - float(i - 2) / TAIL)))
		m.scale = Vector3.ONE * (0.17 if i == 0 else (0.34 if i == 1 else 0.15 * (1.0 - 0.8 * float(i - 2) / TAIL)))
		root.add_child(m)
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
	var trail: Array = sun.get_meta("trail")
	if trail.is_empty() or _now() - float(trail[0][1]) > 0.018:
		trail.push_front([p, _now()])
		if trail.size() > TAIL:
			trail.pop_back()
	for i in sun.get_child_count():
		var c: Node3D = sun.get_child(i)
		if i < 2:
			c.position = p
		else:
			c.visible = i - 2 < trail.size()
			if c.visible:
				c.position = trail[i - 2][0]
	(sun.get_child(1) as Node3D).scale = Vector3.ONE * (0.34 + 0.04 * sin(_now() * 9.0))


## The host shines at the edges: everyone can see who carries whom.
func _shine(body: Node3D, on: bool) -> void:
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
	if on and mesh.material_overlay == null:
		mesh.material_overlay = _over
	elif not on and mesh.material_overlay == _over:
		mesh.material_overlay = null


static func _mat(color: Color, alpha: float) -> StandardMaterial3D:
	var key := "%s%.2f" % [color.to_html(), alpha]
	if not _mats.has(key):
		var m := StandardMaterial3D.new()
		m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		m.albedo_color = Color(color, alpha)
		if alpha < 1.0:
			m.rim_enabled = false
		_mats[key] = m
	return _mats[key]
