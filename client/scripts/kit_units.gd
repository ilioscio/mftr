extends Node3D
## The small bodies a kit makes (25 §4.6): bones, the puppets that get up from them, motes of
## light. Built of rigid pieces and moved by hand, which is what a marionette is. Souls and the
## risen are champions' own bodies, dressed here. `main.gd` makes one of these, asks it for a body
## (`make`) and calls `tick` every frame after the bodies are placed.

const SMALL := ["bones", "puppet", "mote"]     # bodies made here; the other kinds are champions
const LYING := ["bones", "mote"]               # nothing to hit: no bar, no hover
const BONE := Color(0.80, 0.75, 0.62)
const BONE_DARK := Color(0.52, 0.46, 0.36)
const LIGHT := Color(1.0, 0.92, 0.62)
const STEP := 1.0 / 14.0                       # a puppet moves by jerks: its pose is held this long
const STRING := 2.3                            # how far up the strings are seen

## What each kind plays when it comes and when it goes: [action, phase]; an action of "" is the
## ability that makes them, whatever slot it's on.
const COMES := {"bones": ["passive", "start"], "puppet": ["", "rise"], "mote": ["passive", "start"], "soul": ["", "rise"], "risen": ["", "rise"]}
const GOES := {"bones": ["passive", "land"], "puppet": ["", "expire"], "mote": ["passive", "impact"], "soul": ["", "expire"], "risen": ["", "expire"]}

var main                                       # main.gd
var _known := {}                               # unit id -> {kind, champion, pos}
var _makers := {}                              # unit id -> its champion, once seen

const MatchClock := preload("res://scripts/match_clock.gd")
const KitFire := preload("res://scripts/kit_fire.gd")

static var _meshes := {}
static var _mats := {}


# --- Bodies -----------------------------------------------------------------------------------

func make(u: Dictionary, team: Color) -> Node3D:
	var root := Node3D.new()
	match String(u.summon):
		"bones":
			_bones(root, int(u.id))
		"puppet":
			_puppet(root, team, float(u.radius) * 0.01)
		"mote":
			_mote(root, team)
	return root


## Whose name stands over it.
static func title(u: Dictionary) -> String:
	match String(u.get("summon", "")):
		"soul":
			return "%s's soul" % u.champion
		"risen":
			return "%s, risen" % u.champion
	return u.champion


func _signature(champion: String) -> Color:
	# (Whoever made it: a creator's champion strings its puppets in its own color.)
	var r: Array = []
	for e in main._effects(champion, main.client.action_of(champion, "puppet"), "rise"):
		r = e.ramp if r.is_empty() else r
	return r[1] if r.size() > 1 else Color(1.0, 0.36, 0.78)


## A pile: a skull on its cheek, ribs, two long bones crossed; every pile lies its own way.
func _bones(root: Node3D, id: int) -> void:
	var pile := MeshInstance3D.new()
	pile.name = "Pile"
	pile.mesh = _mesh("pile")
	pile.material_override = _bone_mat()
	pile.rotation.y = id * 2.4
	pile.scale = Vector3.ONE * 1.25
	root.add_child(pile)
	var eye := MeshInstance3D.new()
	eye.name = "Glow"
	var disc := QuadMesh.new()
	disc.size = Vector2(1.1, 1.1)
	disc.orientation = PlaneMesh.FACE_Y
	eye.mesh = disc
	eye.position.y = 0.03
	eye.material_override = _glow_mat("pile", Color(1.0, 0.3, 0.72, 0.38), true)
	root.add_child(eye)


func _puppet(root: Node3D, team: Color, r: float) -> void:
	var rig := Node3D.new()
	rig.name = "Rig"
	root.add_child(rig)
	var torso := _piece(rig, "torso", Vector3(0, 0.62, 0))
	var head := _piece(torso, "skull", Vector3(0, 0.62, 0.02))
	for side in [-1.0, 1.0]:
		var arm := _piece(torso, "limb", Vector3(0.21 * side, 0.46, 0))
		arm.name = "Arm" + ("L" if side < 0.0 else "R")
		_piece(arm, "claw", Vector3(0, -0.29, 0)).name = "Fore"
		var leg := _piece(rig, "limb", Vector3(0.10 * side, 0.60, 0))
		leg.name = "Leg" + ("L" if side < 0.0 else "R")
		_piece(leg, "shin", Vector3(0, -0.29, 0)).name = "Fore"
	torso.name = "Torso"
	head.name = "Head"
	for n in ["StringH", "StringL", "StringR"]:
		var s := MeshInstance3D.new()
		s.name = n
		s.mesh = _mesh("string")
		s.material_override = _glow_mat("string", Color.WHITE)
		s.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		root.add_child(s)
	var ring := MeshInstance3D.new()
	var torus := TorusMesh.new()
	torus.outer_radius = r * 1.25
	torus.inner_radius = torus.outer_radius - 0.035
	torus.rings = 20
	torus.ring_segments = 4
	ring.mesh = torus
	ring.position.y = 0.03
	ring.material_override = main._unshaded(team)
	root.add_child(ring)
	root.set_meta("born", MatchClock.ms() / 1000.0)


## A drop of light to pick up: a little cut star, turning, in a small glow, over a ring in the
## color of the side it's for. On snow the glow covers (light can't add to white), so there it's fainter.
func _mote(root: Node3D, team: Color) -> void:
	var core := MeshInstance3D.new()
	core.name = "Core"
	core.mesh = _mesh("star")
	core.material_override = _glow_mat("star", Color.WHITE)
	root.add_child(core)
	var snowy: bool = main.vfx.snowy
	var halo := MeshInstance3D.new()
	halo.name = "Halo0"
	var quad := QuadMesh.new()
	quad.size = Vector2.ONE * 1.1
	halo.mesh = quad
	halo.material_override = _glow_mat("mote" + ("s" if snowy else ""), Color(1.0, 0.72, 0.14, 0.5) if snowy else Color(LIGHT, 0.7))
	root.add_child(halo)
	var ring := MeshInstance3D.new()
	var torus := TorusMesh.new()
	torus.outer_radius = 0.36
	torus.inner_radius = 0.31
	torus.rings = 20
	torus.ring_segments = 4
	ring.mesh = torus
	ring.position.y = 0.03
	ring.material_override = main._unshaded(team)
	root.add_child(ring)


func _piece(parent: Node3D, mesh: String, at: Vector3) -> Node3D:
	var m := MeshInstance3D.new()
	m.mesh = _mesh(mesh)
	m.material_override = _bone_mat()
	m.position = at
	parent.add_child(m)
	return m


# --- Every frame ------------------------------------------------------------------------------

func tick(delta: float) -> void:
	var now := MatchClock.ms() / 1000.0
	var seen := {}
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		var kind: String = u.get("summon", "")
		if kind == "" or kind == "effigy" or not main.remote_bodies.has(id):
			continue
		var body: Node3D = main.remote_bodies[id]
		seen[id] = true
		if not _known.has(id):
			_known[id] = {"kind": kind, "champion": _maker(int(u.get("summoner", 0)))}
			_play(COMES, _known[id], body.global_position)
			if kind == "soul" or kind == "risen":
				_dress(body, kind, _known[id].champion)
		_known[id].pos = body.global_position
		match kind:
			"puppet":
				_move_puppet(body, u, now, delta)
			"mote":
				var bob := 0.75 + 0.12 * sin(now * 2.2 + int(id))
				body.get_node("Core").position.y = bob
				body.get_node("Core").rotation.y = now * 1.6 + int(id)
				var halo: Node3D = body.get_node("Halo0")
				halo.position.y = bob
				halo.look_at_from_position(halo.global_position, main.camera.global_position, Vector3.UP, true)
				halo.scale = Vector3.ONE * (1.0 + 0.12 * sin(now * 5.0 + int(id)))
			"bones":
				var g: Node3D = body.get_node("Glow")
				g.scale = Vector3.ONE * (0.9 + 0.12 * sin(now * 2.6 + int(id) * 1.7))
			"soul":
				_float_soul(body, now, int(id))
	for id in main.remote_info:
		if main.remote_info[id].champion != "":
			_makers[id] = KitFire.whose(main.remote_info[id])
	# How many answer to us, for the ability bar.
	var mine := {"bones": 0, "puppets": 0}
	for id in seen:
		if int(main.remote_info[id].get("summoner", 0)) == main.client.own_unit_id():
			var kind: String = _known[id].kind
			if kind == "bones":
				mine.bones += 1
			elif kind in ["puppet", "risen"]:
				mine.puppets += 1
	main.own_status.merge(mine, true)
	for id in _known.keys():
		if not seen.has(id):
			# (A mote that burns out goes quietly: its chime is for whoever took it.)
			if _known[id].kind != "mote" or _taken(_known[id].pos):
				_play(GOES, _known[id], _known[id].pos)
			_known.erase(id)


## Whether a champion stands where a mote was.
func _taken(at: Vector3) -> bool:
	var bodies: Array = [main.own_body]
	for id in main.remote_info:
		if main.remote_info[id].champion != "" and main.remote_info[id].get("summon", "") == "":
			bodies.append(main.remote_bodies.get(id))
	for b in bodies:
		if b != null and Vector2(b.position.x - at.x, b.position.z - at.z).length() < 2.0:
			return true
	return false


func _maker(id: int) -> String:
	if id == main.client.own_unit_id():
		return KitFire.whose(main.own_status)
	if main.remote_info.has(id):
		_makers[id] = KitFire.whose(main.remote_info[id])
	return _makers.get(id, "")


func _play(table: Dictionary, k: Dictionary, at: Vector3) -> void:
	if table.has(k.kind):
		var what: Array = table[k.kind]
		var action: String = what[0] if what[0] != "" else main.client.action_of(k.champion, k.kind)
		main._vfx_play(k.champion, action, what[1], Vector3(at.x, 0.05, at.z))


## A marionette's gait: the pose jumps from one to the next, the body hangs from the head and the
## hands, the feet only brush the ground.
func _move_puppet(body: Node3D, u: Dictionary, now: float, delta: float) -> void:
	var last: Vector3 = body.get_meta("last", body.position)
	body.set_meta("last", body.position)
	var speed: float = lerpf(float(body.get_meta("speed", 0.0)), last.distance_to(body.position) / maxf(delta, 0.001), 0.3)
	body.set_meta("speed", speed)
	var rig: Node3D = body.get_node("Rig")
	var born: float = body.get_meta("born", 0.0)
	var up := clampf((now - born) / 0.45, 0.0, 1.0)
	var attacking: bool = u.get("attacking", false)
	if attacking and not bool(body.get_meta("swinging", false)):
		body.set_meta("swing_at", now)
	body.set_meta("swinging", attacking)
	rig.rotation.y = lerp_angle(rig.rotation.y, PI / 2.0 - float(u.get("facing", 0.0)), minf(1.0, delta * 14.0))
	if now - float(body.get_meta("posed", 0.0)) >= STEP:
		body.set_meta("posed", now)
		_pose(rig, u, now, speed, up, now - float(body.get_meta("swing_at", -9.0)))
	var pull := 1.0 if u.get("dashing", false) else 0.0
	for s in [["StringH", rig.get_node("Torso/Head"), Vector3(0, 0.22, 0)], ["StringL", rig.get_node("Torso/ArmL/Fore"), Vector3(0, -0.28, 0)], ["StringR", rig.get_node("Torso/ArmR/Fore"), Vector3(0, -0.28, 0)]]:
		var line: Node3D = body.get_node(s[0])
		line.position = body.to_local((s[1] as Node3D).to_global(s[2]))
		line.scale = Vector3(1.0 + pull * 0.7, up * (1.0 + 0.3 * pull), 1.0 + pull * 0.7)


func _pose(rig: Node3D, u: Dictionary, now: float, speed: float, up: float, swing: float) -> void:
	var id := int(u.id)
	var torso: Node3D = rig.get_node("Torso")
	var head: Node3D = rig.get_node("Torso/Head")
	var limbs := [rig.get_node("Torso/ArmL"), rig.get_node("Torso/ArmR"), rig.get_node("LegL"), rig.get_node("LegR")]
	var jitter := func(k: float) -> float: return sin(floorf(now / STEP) * k + id * 1.3)
	var lift: float = 0.04 + 0.03 * jitter.call(1.9)
	rig.position.y = lift - 0.95 * (1.0 - up) * (1.0 - up)
	head.rotation = Vector3(0.12 + 0.10 * jitter.call(0.7), 0.25 * jitter.call(0.37), 0.30 * jitter.call(0.51))
	torso.rotation = Vector3(0.10, 0.0, 0.06 * jitter.call(1.1))
	if u.get("dashing", false):
		# Yanked off the ground: head and hands first, the rest trails.
		rig.position.y = 0.75
		torso.rotation.x = 0.75
		for i in 4:
			limbs[i].rotation = Vector3(-2.7 if i < 2 else 0.9, 0, 0.25 * (-1.0 if i % 2 == 0 else 1.0))
			limbs[i].get_node("Fore").rotation.x = -0.3 if i < 2 else 0.8
		return
	if up < 1.0:
		# Out of the ground by its hands.
		for i in 4:
			limbs[i].rotation = Vector3(-2.9 * (1.0 - up * 0.5) if i < 2 else 0.0, 0, 0)
			limbs[i].get_node("Fore").rotation.x = -0.5 if i < 2 else 0.0
		return
	var run := clampf(speed / 3.0, 0.0, 1.0)
	var phase := now * 10.5 + id
	for i in 4:
		var s := sin(phase + (0.0 if i in [0, 3] else PI))
		if i < 2:
			# The arms hang from the wrists, forward and up.
			limbs[i].rotation = Vector3(-0.75 - 0.45 * s * run + 0.12 * jitter.call(0.9 + i), 0, (-0.35 if i == 0 else 0.35))
			limbs[i].get_node("Fore").rotation.x = -1.25 + 0.25 * s * run
		else:
			limbs[i].rotation = Vector3(-0.75 * s * run - 0.05, 0, 0.05 * jitter.call(1.3 + i))
			limbs[i].get_node("Fore").rotation.x = 0.15 + run * maxf(0.0, 0.9 * cos(phase + (0.0 if i == 3 else PI)))
	if swing < 0.55:
		# Both arms go up together, and are dropped.
		var raised := swing < 0.26
		torso.rotation.x = -0.25 if raised else 0.65
		for i in 2:
			limbs[i].rotation = Vector3(-2.9 if raised else -0.9, 0, -0.25 if i == 0 else 0.25)
			limbs[i].get_node("Fore").rotation.x = -0.6 if raised else -0.1


# --- Champions' bodies, dressed ------------------------------------------------------------------

## A soul is the champion as light: see-through, pale, no shadow. The risen keep their body, dead
## in the face: greyed, their eyes and edges the color of whoever raised them.
func _dress(body: Node3D, kind: String, by: String) -> void:
	var tint := _signature(by)
	var over := ShaderMaterial.new()
	over.shader = load("res://shaders/kit_ghost.gdshader")
	over.set_shader_parameter("tint", tint)
	over.set_shader_parameter("body", 1.25 if kind == "soul" else 0.45)
	over.set_shader_parameter("rim", 1.6 if kind == "soul" else 0.9)
	over.set_shader_parameter("flow", 1.0 if kind == "soul" else 0.35)
	var stack: Array = [body]
	while not stack.is_empty():
		var n: Node = stack.pop_back()
		if n is MeshInstance3D and n.name == "Mesh":
			(n as MeshInstance3D).material_overlay = over
			if kind == "soul":
				(n as MeshInstance3D).transparency = 0.30
				(n as MeshInstance3D).cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		stack.append_array(n.get_children())


## A soul hangs a little off the ground and sways.
func _float_soul(body: Node3D, now: float, id: int) -> void:
	if body.has_meta("rig"):
		var model: Node3D = body.get_meta("rig").model
		model.position.y = main.MODEL_LIFT + 0.22 + 0.07 * sin(now * 2.0 + id)


# --- Meshes and materials ---------------------------------------------------------------------

static func _bone_mat() -> StandardMaterial3D:
	if not _mats.has("bone"):
		var m := StandardMaterial3D.new()
		m.vertex_color_use_as_albedo = true
		m.vertex_color_is_srgb = true
		m.roughness = 0.85
		m.rim_enabled = true
		m.rim = 0.35
		_mats["bone"] = m
	return _mats["bone"]


## Light that adds: a string (faded by its vertex colors) or a soft disc.
static func _glow_mat(key: String, color: Color, disc := false) -> Material:
	if not _mats.has(key):
		var m := StandardMaterial3D.new()
		m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		# (Strings cover rather than add: they have to show on snow.)
		m.blend_mode = BaseMaterial3D.BLEND_MODE_MIX if key in ["string", "star"] or key.ends_with("s") else BaseMaterial3D.BLEND_MODE_ADD
		m.cull_mode = BaseMaterial3D.CULL_DISABLED
		m.vertex_color_use_as_albedo = true
		m.albedo_color = color
		if disc or key.begins_with("mote"):
			var g := GradientTexture2D.new()
			g.width = 64
			g.height = 64
			g.fill = GradientTexture2D.FILL_RADIAL
			g.fill_from = Vector2(0.5, 0.5)
			g.fill_to = Vector2(1.0, 0.5)
			var ramp := Gradient.new()
			ramp.set_color(0, Color.WHITE)
			ramp.set_color(1, Color(1, 1, 1, 0))
			ramp.add_point(0.45, Color(1, 1, 1, 0.35))
			g.gradient = ramp
			m.albedo_texture = g
		_mats[key] = m
	return _mats[key]


static func _mesh(name: String) -> Mesh:
	if not _meshes.has(name):
		var st := SurfaceTool.new()
		st.begin(Mesh.PRIMITIVE_TRIANGLES)
		match name:
			"skull":
				_skull(st, Transform3D.IDENTITY)
			"limb":
				_long(st, Vector3.ZERO, Vector3(0, -0.29, 0), 0.028)
			"shin":
				_long(st, Vector3.ZERO, Vector3(0, -0.28, 0), 0.025)
				_box(st, Vector3(0, -0.29, 0.05), Vector3(0.07, 0.035, 0.17), BONE)
			"claw":
				_long(st, Vector3.ZERO, Vector3(0, -0.24, 0), 0.024)
				for i in 3:
					var x := (i - 1) * 0.035
					_spike(st, Vector3(x, -0.24, 0.0), Vector3(x * 1.9, -0.40, 0.05), 0.017)
			"torso":
				_box(st, Vector3(0, 0.0, 0), Vector3(0.20, 0.08, 0.11), BONE_DARK)
				_long(st, Vector3(0, 0, -0.03), Vector3(0, 0.56, -0.03), 0.026)
				for i in 4:
					var w := 0.15 + 0.028 * i - (0.03 if i == 3 else 0.0)
					_rib(st, 0.20 + 0.085 * i, w, 0.115 + 0.01 * i)
				_long(st, Vector3(-0.21, 0.47, -0.02), Vector3(0.21, 0.47, -0.02), 0.024)
			"pile":
				_skull(st, Transform3D(Basis.from_euler(Vector3(0.5, 0.6, 1.0)), Vector3(0.05, 0.13, 0.12)))
				_long(st, Vector3(-0.32, 0.04, -0.16), Vector3(0.24, 0.07, 0.22), 0.03)
				_long(st, Vector3(-0.22, 0.09, 0.26), Vector3(0.28, 0.05, -0.20), 0.03)
				_long(st, Vector3(-0.36, 0.03, 0.12), Vector3(-0.08, 0.05, -0.30), 0.024)
				for i in 3:
					var a := Vector3(-0.22 + 0.10 * i, 0.02, -0.02 + 0.07 * i)
					_spike(st, a, a + Vector3(-0.05, 0.26, 0.05), 0.02)
			"star":
				# Four long points and four short, thicker in the middle; light above, gold below.
				var hub := [Vector3(0, 0, 0.07), Vector3(0, 0, -0.07)]
				for k in 8:
					var tip := func(n: int) -> Vector3: return Vector3(sin(TAU * n / 16.0), cos(TAU * n / 16.0), 0) * [0.30, 0.09, 0.17, 0.09][n % 4]
					for side in 2:
						for n in [2 * k - 1, 2 * k]:
							var a: Vector3 = tip.call(posmod(n, 16))
							var b: Vector3 = tip.call(posmod(n + 1, 16))
							var lit := clampf(0.55 + (a.y + b.y) * 0.9 + (0.25 if n % 2 == 0 else -0.1), 0.0, 1.0)
							_tri(st, hub[side], a, b, Color(0.93, 0.58, 0.10).lerp(Color(1.0, 0.97, 0.80), lit))
			"string":
				for d in [Vector3(0.011, 0, 0), Vector3(0, 0, 0.011)]:
					var c0 := Color(0.95, 0.20, 0.66, 0.95)
					var c1 := Color(0.95, 0.20, 0.66, 0.0)
					for q in [[-d, c0], [d, c0], [d + Vector3(0, STRING, 0), c1], [-d, c0], [d + Vector3(0, STRING, 0), c1], [-d + Vector3(0, STRING, 0), c1]]:
						st.set_color(q[1])
						st.add_vertex(q[0])
		if name != "string":
			st.generate_normals()
		_meshes[name] = st.commit()
	return _meshes[name]


static func _tri(st: SurfaceTool, a: Vector3, b: Vector3, c: Vector3, col: Color) -> void:
	for v in [a, b, c]:
		st.set_color(col)
		st.set_smooth_group(-1)
		st.add_vertex(v)


static func _quad(st: SurfaceTool, a: Vector3, b: Vector3, c: Vector3, d: Vector3, col: Color) -> void:
	_tri(st, a, b, c, col)
	_tri(st, a, c, d, col)


static func _box(st: SurfaceTool, at: Vector3, size: Vector3, col: Color, t := Transform3D.IDENTITY) -> void:
	var h := size / 2.0
	var p := []
	for i in 8:
		p.append(t * (at + Vector3(h.x if i & 1 else -h.x, h.y if i & 2 else -h.y, h.z if i & 4 else -h.z)))
	for f in [[0, 1, 3, 2], [5, 4, 6, 7], [4, 0, 2, 6], [1, 5, 7, 3], [2, 3, 7, 6], [4, 5, 1, 0]]:
		_quad(st, p[f[0]], p[f[1]], p[f[2]], p[f[3]], col)


## A prism from `a` to `b`, `ra` and `rb` thick at its ends.
static func _rod(st: SurfaceTool, a: Vector3, b: Vector3, ra: float, rb: float, col: Color, sides := 5) -> void:
	var y := (b - a).normalized()
	var x := y.cross(Vector3.RIGHT if absf(y.x) < 0.8 else Vector3.UP).normalized()
	var z := x.cross(y)
	for i in sides:
		var u := TAU * i / sides
		var v := TAU * (i + 1) / sides
		var du := x * cos(u) + z * sin(u)
		var dv := x * cos(v) + z * sin(v)
		_quad(st, a + du * ra, b + du * rb, b + dv * rb, a + dv * ra, col)
		_tri(st, b, b + dv * rb, b + du * rb, col)
		_tri(st, a, a + du * ra, a + dv * ra, col)


## A long bone: thin in the middle, knuckled at both ends.
static func _long(st: SurfaceTool, a: Vector3, b: Vector3, r: float) -> void:
	var d := (b - a).normalized() * r * 1.3
	_rod(st, a - d * 0.4, a + d, r * 1.25, r * 1.6, BONE)
	_rod(st, a + d, b - d, r * 0.9, r * 0.8, BONE.darkened(0.08))
	_rod(st, b - d, b + d * 0.4, r * 1.5, r * 1.2, BONE)


static func _spike(st: SurfaceTool, a: Vector3, b: Vector3, r: float) -> void:
	_rod(st, a, b, r, r * 0.15, BONE)


## Half a hoop round the front, open at the breastbone.
static func _rib(st: SurfaceTool, y: float, w: float, d: float) -> void:
	for side in [-1.0, 1.0]:
		var prev := Vector3(0, y + 0.02, -0.04)
		for i in range(1, 6):
			var a := PI * 0.86 * i / 5.0
			var p := Vector3(side * w * sin(a), y + 0.02 - 0.05 * i / 5.0, 0.03 - (d + 0.02) * cos(a))
			_rod(st, prev, p, 0.016, 0.014, BONE, 4)
			prev = p


static func _skull(st: SurfaceTool, t: Transform3D) -> void:
	# The dome: a faceted ball, deeper than it is wide; the face is flat, the jaw hangs open.
	const RINGS := 4
	const SIDES := 8
	var pt := func(i: int, k: int) -> Vector3:
		var th := PI * i / RINGS
		var ph := TAU * k / SIDES
		return t * (Vector3(0, 0.13, -0.01) + Vector3(0.115 * sin(th) * sin(ph), 0.115 * cos(th), 0.135 * sin(th) * cos(ph)))
	for i in RINGS:
		for k in SIDES:
			_quad(st, pt.call(i, k), pt.call(i + 1, k), pt.call(i + 1, k + 1), pt.call(i, k + 1), BONE)
	_box(st, Vector3(0, 0.045, 0.075), Vector3(0.115, 0.06, 0.085), BONE, t)          # upper jaw
	_box(st, Vector3(0, -0.03, 0.065), Vector3(0.105, 0.03, 0.09), BONE_DARK, t)       # lower jaw
	for side in [-1.0, 1.0]:
		_box(st, Vector3(0.048 * side, 0.115, 0.108), Vector3(0.056, 0.05, 0.03), Color(0.10, 0.05, 0.08), t)
		_box(st, Vector3(0.048 * side, 0.112, 0.124), Vector3(0.022, 0.022, 0.008), Color(1.0, 0.45, 0.85), t)
	_box(st, Vector3(0, 0.075, 0.118), Vector3(0.022, 0.03, 0.012), Color(0.10, 0.05, 0.08), t)
