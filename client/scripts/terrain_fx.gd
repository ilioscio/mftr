extends Node3D
## What the ground-shaping kits put in the world (25 §4): strikes winding up, walls rising, tunnel
## mouths, trinkets, champions in the air or on a wall's crest, and the effects of shots that turn,
## split, break on a wall or pass through people. `main.gd` makes one, calls `tick` every frame
## after the bodies are placed, and offers it notices, missiles, bolts and damage as they come.
##
## Every shape is drawn at its true size: what it covers is what it hits or blocks.

const SHOT_FLIES := 1.5                  # how long after it was sent a hit is still that shot's (s)
const U := 0.01
const MatchClock := preload("res://scripts/match_clock.gd")
const STRIKE := preload("res://shaders/strike.gdshader")
const KedgeFx := preload("res://scripts/kedge_fx.gd")
const Erupt := preload("res://scripts/erupt.gd")
const HOLLOW := preload("res://shaders/hollow.gdshader")
const WALL_HEIGHT := 1.9
const EARTH := [Color(0.46, 0.38, 0.28), Color(0.30, 0.25, 0.19)]
const EARTH_DUST := [Color(0.54, 0.48, 0.38, 0.6), Color(0.43, 0.39, 0.32, 0.35), Color(0.32, 0.30, 0.26, 0.0)]
const RISE := 0.16                      # seconds a wall takes to come up
const SINK := 0.4
const FLIGHT := 1.5                     # how high somebody in the air is drawn (m)

var main                                # main.gd, for bodies, effects and colors
var _strikes := {}                      # unit id -> MeshInstance3D
var _fixtures := {}                     # key -> Node3D
var _lifts := {}                        # unit id -> how high it's drawn
var _shots := {}                        # missile key -> the leg last seen
var _trips := {}                        # unit id -> the tunnel it's in
var _sent := {}                         # unit id and slot -> [the stage of it last shot, when]
var _thrown := {}                       # unit id -> who is sending it through walls, and till when
var _boulders := []                     # [the rolling mesh, its radius, where it was]
var _legs_at := {}                      # "owner action leg" -> when it was shown
var _stone: ShaderMaterial
var kedge: KedgeFx                       # her anchor, held ground and tide


func _ready() -> void:
	kedge = KedgeFx.new()
	kedge.main = main
	add_child(kedge)


func _now() -> float:
	return MatchClock.ms() / 1000.0


func _ground(p: Vector2, y := 0.0) -> Vector3:
	return Vector3(p.x * U, y, p.y * U)


func _color(champion: String) -> Color:
	return main.CHAMPION_COLORS.get(champion, Color(0.8, 0.75, 0.6))


func tick(delta: float) -> void:
	_roll()
	_show_strikes()
	_show_fixtures(delta)
	_lift_bodies(delta)


## A kit's notice (`MatchClient.take_notices`); true if it was one.
func notice(n: Dictionary) -> bool:
	if kedge.notice(n):
		return true
	if n.kind != "slammed":
		return false
	# Driven into a wall: the stone cracks where they met it.
	var champ := _champion_of(int(n.by))
	main._vfx_play(champ, "passive", "slam", _ground(n.at, 0.9), Vector3.ZERO, 0.0, "slam%d" % n.unit)
	return true


func _champion_of(id: int) -> String:
	if id == main.client.own_unit_id():
		return main.own_status.get("champion", "")
	return main.remote_info[id].champion if main.remote_info.has(id) else ""


# ---- strikes ---------------------------------------------------------------------------


func _show_strikes() -> void:
	var seen := {}
	for s in main.client.strikes():
		seen[s.unit] = true
		if not _strikes.has(s.unit):
			_strikes[s.unit] = _decal(s.champion, s.action, s.side)
			main._vfx_play(s.champion, s.action, "start", _ground(s.at, 0.9), Vector3.ZERO, 0.0, "start%d_%s" % [s.unit, s.action])
		var node: MeshInstance3D = _strikes[s.unit]
		var m: ShaderMaterial = node.material_override
		var b := _shape(m, "shape", "dims", s)
		if s.has("sweet"):
			_shape(m, "sweet", "sweet_dims", s.sweet)
		_lay(node, s.at, s.dir, b)
		m.set_shader_parameter("progress", s.progress)
		m.set_shader_parameter("hard_cc", 1.0 if s.hard_cc else 0.0)
	for id in _strikes.keys():
		if not seen.has(id):
			_strikes[id].queue_free()
			_strikes.erase(id)


## A beam about to fire: its whole length and width on the ground, filling until it does, in the
## same grammar as a strike. `progress` under 0: none.
func beam_aim(body: Node3D, progress: float, dir: Vector2, length: float, width: float, side: String, champion: String, action: String) -> void:
	var node = body.get_meta("beam_aim") if body.has_meta("beam_aim") else null
	if progress < 0.0:
		if node != null:
			node.queue_free()
			body.remove_meta("beam_aim")
		return
	if node == null:
		node = _decal(champion, action, side)
		remove_child(node)
		body.add_child(node)
		node.top_level = true
		body.set_meta("beam_aim", node)
	var at := Vector2(body.global_position.x, body.global_position.z) / U
	var s := {"shape": "rect", "from": 0.0, "to": length / U, "half_width": width * 0.5 / U}
	_lay(node, at, dir, _shape(node.material_override, "shape", "dims", s))
	(node.material_override as ShaderMaterial).set_shader_parameter("progress", progress)


## A flat shape on the ground in the champion's color, edged in the side's.
func _decal(champion: String, action: String, side: String) -> MeshInstance3D:
	var node := MeshInstance3D.new()
	var quad := PlaneMesh.new()
	quad.size = Vector2.ONE
	node.mesh = quad
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	var m := ShaderMaterial.new()
	m.shader = STRIKE
	var style: Dictionary = main._style(champion, action, "telegraph", main.TELEGRAPH_MOTIFS)
	m.set_shader_parameter("color", style.get("color", _color(champion)))
	m.set_shader_parameter("edge_color", main._side_color(side))
	m.set_shader_parameter("snowy", 1.0 if main.vfx.snowy else 0.0)
	m.set_shader_parameter("motif", style.get("motif", 0))
	m.set_shader_parameter("core", style.get("core", Color(1.0, 0.95, 0.85)))
	node.material_override = m
	add_child(node)
	return node


## Hands the shader a shape; returns the box around it (from, to, to each side), in units.
func _shape(m: ShaderMaterial, kind: String, dims: String, s: Dictionary) -> Vector3:
	var out := Vector3.ZERO
	match s.shape:
		"rect":
			m.set_shader_parameter(kind, 0)
			m.set_shader_parameter(dims, Vector3(s.from, s.to, s.half_width))
			out = Vector3(s.from, s.to, s.half_width)
		"cone":
			m.set_shader_parameter(kind, 1)
			m.set_shader_parameter(dims, Vector3(s.radius, s.angle * 0.5, 0.0))
			out = Vector3(0.0, s.radius, s.radius * sin(minf(s.angle * 0.5, PI * 0.5)))
		"arc":
			m.set_shader_parameter(kind, 4)
			m.set_shader_parameter(dims, Vector3(s.radius, s.angle * 0.5, s.from))
			out = Vector3(0.0, s.radius, s.radius * sin(minf(s.angle * 0.5, PI * 0.5)))
		"circle":
			m.set_shader_parameter(kind, 2)
			m.set_shader_parameter(dims, Vector3(s.ahead, s.radius, 0.0))
			out = Vector3(s.ahead - s.radius, s.ahead + s.radius, s.radius)
		"capsule":
			m.set_shader_parameter(kind, 3)
			m.set_shader_parameter(dims, Vector3(s.length, s.radius, 0.0))
			out = Vector3(-s.radius, s.length + s.radius, s.radius)
	return out


## Lays a quad over the box `b` (`_shape`) in front of `at` along `dir`.
func _lay(node: MeshInstance3D, at: Vector2, dir: Vector2, b: Vector3) -> void:
	(node.material_override as ShaderMaterial).set_shader_parameter("bounds", b)
	var mid := at + dir * (b.x + b.y) * 0.5
	node.position = _ground(mid, 0.035)
	node.rotation = Vector3(0, -atan2(dir.y, dir.x), 0)
	node.scale = Vector3((b.y - b.x) * U, 1.0, b.z * 2.0 * U)


# ---- walls, tunnels, trinkets ----------------------------------------------------------


func _show_fixtures(delta: float) -> void:
	var seen := {}
	var all: Array = main.client.fixtures()
	for f in all:
		seen[f.key] = true
		if not _fixtures.has(f.key):
			var made := _make_fixture(f)
			add_child(made)
			_fixtures[f.key] = made
		var node: Node3D = _fixtures[f.key]
		node.set_meta("f", f)
		match f.kind:
			"wall":
				_move_wall(node, f)
			"tunnel":
				_move_tunnel(node, f)
			"mirror":
				_move_mirror(node, f, delta)
			"anchor", "hold", "tide":
				kedge.move(node, f, delta)
				for phase in KedgeFx.phases(f):
					_say(node, phase, f, _middle(f), f.radius * U)
	kedge.tick(delta, all)
	for key in _fixtures.keys():
		if not seen.has(key):
			var f: Dictionary = _fixtures[key].get_meta("f")
			# Gone early (a trinket's last shot, its owner's death) or sunk back: either way it
			# says so once.
			# (A tide that was turned goes on as the one that turned it.)
			if not f.get("slack", false):
				_say(_fixtures[key], "expire", f, _middle(f))
			_fixtures[key].queue_free()
			_fixtures.erase(key)


func _middle(f: Dictionary) -> Vector3:
	return _ground((f.a + f.b) * 0.5 if f.kind == "wall" else f.a, 0.1)


## Plays a fixture's `<action>.<phase>` once.
func _say(node: Node3D, phase: String, f: Dictionary, at: Vector3, radius := 0.0) -> void:
	if node.has_meta(phase):
		return
	node.set_meta(phase, true)
	main._vfx_play(f.champion, f.action, phase, at, Vector3.ZERO, radius)


func _make_fixture(f: Dictionary) -> Node3D:
	var root := Node3D.new()
	var side: String = "own" if f.own else ("ally" if f.ours else "enemy")
	var dir: Vector2 = (f.b - f.a).normalized() if f.a.distance_to(f.b) > 1.0 else Vector2.RIGHT
	match f.kind:
		"anchor", "hold", "tide":
			return kedge.make(f)
		"wall":
			var mark := _decal(f.champion, f.action, side)
			remove_child(mark)
			mark.name = "Mark"
			root.add_child(mark)
			var shape := {"shape": "capsule", "length": f.a.distance_to(f.b), "radius": f.radius}
			_lay(mark, f.a, dir, _shape(mark.material_override, "shape", "dims", shape))
			var stone := MeshInstance3D.new()
			stone.name = "Stone"
			stone.mesh = _slabs(f.a.distance_to(f.b) * U, f.radius * U, int(f.key))
			stone.material_override = _stone_material()
			stone.position = _ground(f.a, -WALL_HEIGHT - 0.4)
			stone.rotation = Vector3(0, -atan2(dir.y, dir.x), 0)
			stone.visible = false
			root.add_child(stone)
		"tunnel":
			for end in [["In", f.a, 1.0], ["Out", f.b, -1.0]]:
				var mouth := Node3D.new()
				mouth.name = end[0]
				mouth.position = _ground(end[1])
				mouth.rotation = Vector3(0, -atan2(dir.y, dir.x), 0)
				var pit := MeshInstance3D.new()
				pit.name = "Pit"
				var quad := PlaneMesh.new()
				quad.size = Vector2.ONE * f.radius * 2.0 * U
				pit.mesh = quad
				pit.position.y = 0.04
				var m := ShaderMaterial.new()
				m.shader = HOLLOW
				m.set_shader_parameter("color", _color(f.champion).lightened(0.15))
				m.set_shader_parameter("edge_color", main._side_color(side))
				m.set_shader_parameter("inward", end[2])
				pit.material_override = m
				mouth.add_child(pit)
				var lip := MeshInstance3D.new()
				lip.name = "Lip"
				lip.mesh = _lip(f.radius * U, int(f.key) + (0 if end[2] > 0.0 else 7), 0.75 if end[2] > 0.0 else 0.4)
				lip.material_override = _stone_material()
				mouth.add_child(lip)
				root.add_child(mouth)
		"mirror":
			var color := _color(f.champion)
			var ring := _ring(f.radius * U, 0.05, main._side_color(side), 0.9)
			ring.name = "Catch"
			root.add_child(ring)
			if f.ours:
				# How far it looks for somebody to send a shot at.
				var reach := _ring(f.reach * U, 0.03, color, 0.28)
				root.add_child(reach)
			var gem := MeshInstance3D.new()
			gem.name = "Gem"
			var cut := SphereMesh.new()
			cut.radius = 0.24
			cut.height = 0.62
			cut.radial_segments = 6
			cut.rings = 1
			gem.mesh = cut
			var shine := StandardMaterial3D.new()
			shine.albedo_color = color.lightened(0.45)
			shine.metallic = 0.9
			shine.metallic_specular = 1.0
			shine.roughness = 0.12
			shine.emission_enabled = true
			shine.emission = color.lightened(0.2)
			shine.emission_energy_multiplier = 0.9
			gem.material_override = shine
			root.add_child(gem)
			root.position = _ground(f.a)
	return root


func _move_wall(node: Node3D, f: Dictionary) -> void:
	var stone: Node3D = node.get_node("Stone")
	var mark: MeshInstance3D = node.get_node("Mark")
	var m: ShaderMaterial = mark.material_override
	# It comes up at the last moment before it stands, a little past its height, and sinks away
	# as its time runs out.
	var up := clampf(1.0 - f.until_up / RISE, 0.0, 1.0)
	var over := sin(minf(-f.until_up / 0.18, 1.0) * PI) * 0.16 if f.until_up < 0.0 else 0.0
	var down := clampf(1.0 - f.left / SINK, 0.0, 1.0)
	stone.visible = up > 0.0
	stone.position.y = -(WALL_HEIGHT + 0.4) * (1.0 - up * up) + over - (WALL_HEIGHT + 0.4) * down * down
	if not node.has_meta("lead"):
		node.set_meta("lead", maxf(f.until_up, 0.05))
	m.set_shader_parameter("progress", clampf(1.0 - f.until_up / node.get_meta("lead"), 0.0, 1.0))
	# Standing, only its outline stays: whose it is, and exactly how far it reaches.
	m.set_shader_parameter("strength", 1.0 if f.until_up > 0.0 else 0.55 * (1.0 - down))
	if f.until_up <= RISE:
		_say(node, "rise", f, _middle(f), maxf(f.a.distance_to(f.b) * 0.5, f.radius) * U)
	if f.left <= SINK:
		_say(node, "expire", f, _middle(f), f.a.distance_to(f.b) * 0.5 * U)


func _move_tunnel(node: Node3D, f: Dictionary) -> void:
	var open := clampf(1.0 - f.until_up / 0.3, 0.0, 1.0) * clampf(f.left / 0.35, 0.0, 1.0)
	for end in ["In", "Out"]:
		var mouth: Node3D = node.get_node(end)
		(mouth.get_node("Pit").material_override as ShaderMaterial).set_shader_parameter("open", open)
		mouth.get_node("Lip").position.y = -0.8 * (1.0 - open)
	if f.until_up <= 0.0:
		_say(node, "rise", f, _ground(f.a, 0.1), f.radius * U)
		_say_out(node, f)


func _say_out(node: Node3D, f: Dictionary) -> void:
	if not node.has_meta("rose_out"):
		node.set_meta("rose_out", true)
		for e in main._effects(f.champion, f.action, "rise"):
			if e.kit in main.PARTICLE_KITS:
				main.vfx.play(e, _ground(f.b, 0.1), Vector3.ZERO, f.radius * U)


func _move_mirror(node: Node3D, f: Dictionary, delta: float) -> void:
	var gem: Node3D = node.get_node("Gem")
	var on := clampf(1.0 - f.until_up / 0.2, 0.0, 1.0)
	gem.position.y = 1.1 + 0.1 * sin(_now() * 2.4)
	gem.rotation.y += delta * (2.2 + 9.0 * float(node.get_meta("spin", 0.0)))
	node.set_meta("spin", move_toward(float(node.get_meta("spin", 0.0)), 0.0, delta * 1.5))
	gem.scale = Vector3.ONE * maxf(0.05, on) * (0.75 + 0.25 * clampf(f.left / 0.5, 0.0, 1.0))
	if f.until_up <= 0.0:
		_say(node, "rise", f, _ground(f.a, 1.1))
	if f.left < 0.05:
		_say(node, "expire", f, _ground(f.a, 1.1))


## The cliffs' own rock (15 §4), so a raised stone belongs to the map it stands on.
func _stone_material() -> ShaderMaterial:
	var from: ShaderMaterial = null
	var view = main.get_node_or_null("MapView")
	if view != null and view.has_method("rock_material"):
		from = view.rock_material()
	if from != null and _stone != null and _stone.has_meta("of") and _stone.get_meta("of") == from:
		return _stone
	_stone = from.duplicate() if from != null else ShaderMaterial.new()
	if from == null:
		_stone.shader = load("res://shaders/wall.gdshader")
	_stone.set_meta("of", from)
	# No grass on top of it: the ledges carry its moss.
	_stone.set_shader_parameter("height", 90.0)
	_stone.set_shader_parameter("control_on", false)
	return _stone


## A standing slab `length` long and `radius` to each side: a row of leaning blocks, no two alike,
## that fill the capsule it blocks and never stick out of it.
func _slabs(length: float, radius: float, key: int) -> ArrayMesh:
	var rng := RandomNumberGenerator.new()
	rng.seed = key * 7919 + 13
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var n := maxi(2, ceili((length + radius * 2.0) / 0.62))
	var step := (length + radius * 2.0) / n
	for i in n:
		var x := -radius + step * (i + 0.5)
		# Narrower where the capsule rounds off.
		var past := maxf(0.0, maxf(-x, x - length)) / radius
		var half := radius * sqrt(maxf(0.12, 1.0 - past * past)) * rng.randf_range(0.86, 0.98)
		var h := WALL_HEIGHT * rng.randf_range(0.78, 1.0) * (1.0 - 0.28 * past)
		_block(st, rng, Vector3(x, -0.35, 0.0), Vector3(step * 0.54, h + 0.35, half))
		# Rubble at its foot, inside the outline.
		if i % 2 == 0:
			var side := -1.0 if rng.randf() < 0.5 else 1.0
			_block(st, rng, Vector3(x + rng.randf_range(-0.1, 0.1), -0.1, side * half * 0.72), Vector3(0.17, rng.randf_range(0.25, 0.5), half * 0.26))
	st.generate_normals()
	return st.commit()


## The stones around a tunnel's mouth, standing taller at the back.
func _lip(radius: float, key: int, height: float) -> ArrayMesh:
	var rng := RandomNumberGenerator.new()
	rng.seed = key * 104729 + 3
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	const N := 9
	for i in N:
		var a := TAU * (i + rng.randf_range(-0.2, 0.2)) / N
		var back := 0.5 + 0.5 * cos(a)      # +x: down the tunnel
		var p := Vector3(cos(a), 0, sin(a)) * radius * 0.94
		_block(st, rng, p + Vector3(0, -0.15, 0), Vector3(0.16, 0.2 + height * (0.35 + 0.65 * back), 0.16))
	st.generate_normals()
	return st.commit()


## One rough block standing on `foot`: `size` is half its width, its height and half its depth.
func _block(st: SurfaceTool, rng: RandomNumberGenerator, foot: Vector3, size: Vector3) -> void:
	var lean := Vector3(rng.randf_range(-0.1, 0.1), 0, rng.randf_range(-0.12, 0.12)) * size.y * 0.35
	var rings := []
	for k in 3:
		var y: float = [0.0, rng.randf_range(0.5, 0.72), 1.0][k]
		var slim: float = [1.0, 0.95, 0.68][k]
		var ring := []
		for c in [Vector2(-1, -1), Vector2(1, -1), Vector2(1, 1), Vector2(-1, 1)]:
			var jag := Vector3(rng.randf_range(-0.12, 0.06) * c.x, 0, rng.randf_range(-0.12, 0.0) * c.y)
			var tip := rng.randf_range(-0.12, 0.0) * size.y if k == 2 else 0.0
			ring.append(foot + Vector3(c.x * slim * size.x, y * size.y + tip, c.y * slim * size.z) + Vector3(jag.x * size.x, 0, jag.z * size.z) + lean * y)
		rings.append(ring)
	for k in 2:
		for i in 4:
			var j := (i + 1) % 4
			_quad(st, rings[k][i], rings[k][j], rings[k + 1][j], rings[k + 1][i])
	_quad(st, rings[2][0], rings[2][1], rings[2][2], rings[2][3])


func _quad(st: SurfaceTool, a: Vector3, b: Vector3, c: Vector3, d: Vector3) -> void:
	st.set_smooth_group(-1)
	for v in [a, b, c, a, c, d]:
		st.add_vertex(v)


func _ring(radius: float, width: float, color: Color, alpha: float) -> MeshInstance3D:
	var node := MeshInstance3D.new()
	var torus := TorusMesh.new()
	torus.inner_radius = radius - width
	torus.outer_radius = radius
	torus.rings = 48
	torus.ring_segments = 4
	node.mesh = torus
	node.scale = Vector3(1, 0.3, 1)
	node.position.y = 0.04
	node.material_override = main._unshaded(color, minf(alpha, 0.99))
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	return node


# ---- bodies ----------------------------------------------------------------------------


## Draws whoever is in the air there, whoever rides a wall on its crest, and notes who goes into a
## tunnel and comes out of it. Where they stand in the game never changes: the ring stays on the
## ground under them.
func _lift_bodies(delta: float) -> void:
	var seen := {}
	if main.own_body != null:
		var id: int = main.client.own_unit_id()
		seen[id] = true
		var s: Dictionary = main.own_status
		_lift(id, main.own_body, float(s.get("flying", 0.0)) > 0.0, s.get("dashing", false), delta)
		_formed(main.own_body, s.get("champion", ""), float(s.get("form", 0.0)) > 0.0)
		_brace(main.own_body, float(s.get("brace", 0.0)) > 0.0, clampf(float(s.get("stored", 0.0)) / 250.0, 0.0, 1.0), delta)
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		if u.champion != "" and main.remote_bodies.has(id):
			seen[id] = true
			_lift(id, main.remote_bodies[id], u.get("flying", false), u.get("dashing", false), delta)
			_formed(main.remote_bodies[id], u.champion, u.get("formed", false))
			_brace(main.remote_bodies[id], u.get("bracing", false), 0.4, delta)
	for id in _lifts.keys():
		if not seen.has(id):
			_lifts.erase(id)
			_trips.erase(id)


## Stone bursts where somebody sent through a wall goes in, and where they come out.
func _breach(id: int, p: Vector2) -> void:
	var th: Dictionary = _thrown[id]
	if _now() > th.until:
		_thrown.erase(id)
		return
	var inside: bool = main.client.in_wall(p)
	if inside != th.inside:
		th.inside = inside
		main._vfx_play(th.champion, th.action, "wall", _ground(p, 0.9), Vector3.UP, 0.0, "breach%d_%s" % [id, inside])


func _lift(id: int, body: Node3D, flying: bool, dashing: bool, delta: float) -> void:
	var p := Vector2(body.position.x, body.position.z) / U
	if _thrown.has(id):
		_breach(id, p)
	_skimming(id, body, p, dashing)
	var up := FLIGHT if flying else 0.0
	var fast := delta * (6.0 if flying or up == 0.0 else 9.0)
	for node in _fixtures.values():
		var f: Dictionary = node.get_meta("f")
		if f.kind == "wall" and dashing and f.owner == id and f.until_up < 0.1:
			if _off_line(p, f.a, f.b) <= f.radius + 20.0:
				up = WALL_HEIGHT * 0.82
				fast = delta * 16.0
		elif f.kind == "tunnel":
			_trip(id, p, f, dashing)
	var lift := move_toward(float(_lifts.get(id, 0.0)), up, fast)
	_lifts[id] = lift
	body.set_meta("lift", lift)
	var model = body.get_node_or_null("Model")
	if model == null:
		return
	if not model.has_meta("ground_y"):
		model.set_meta("ground_y", model.position.y)
	model.position.y = float(model.get_meta("ground_y")) + lift
	# Under the ground while the tunnel carries them.
	model.visible = not _trips.has(id)
	if _trips.has(id):
		_furrow(id, body)


## Somebody going by under the ground: the earth heaves where they pass, and no bubble shows over
## it. Their ring and bar stay, as they always did.
func _furrow(id: int, body: Node3D) -> void:
	var bubble = body.get_node_or_null("Shield")
	if bubble != null:
		bubble.visible = false
	var p := Vector3(body.global_position.x, 0.0, body.global_position.z)
	if p.distance_to(body.get_meta("furrow", Vector3.INF)) < 0.55:
		return
	body.set_meta("furrow", p)
	if main.client.in_wall(Vector2(p.x, p.z) / U):
		return
	main.vfx.play({"kit": "slabs", "ramp": PackedColorArray(EARTH), "count": 6, "size": 0.62, "lifetime": 0.6}, p, Vector3.ZERO, 0.55)
	main.vfx.play({"kit": "dust", "ramp": PackedColorArray(EARTH_DUST), "count": 4, "speed": 0.8, "size": 1.3}, p)


## A form taken or lost, said once each way.
func _formed(body: Node3D, champion: String, on: bool) -> void:
	if bool(body.get_meta("formed", false)) == on:
		return
	body.set_meta("formed", on)
	var p := Vector3(body.global_position.x, 0.9, body.global_position.z)
	main._vfx_play(champion, "r", "empower" if on else "expire", p, Vector3.UP, 1.0)


## Bracing: crystals of ice stand up round whoever does it, low before the camera and tall behind,
## so he's seen inside. They grow and brighten with what they hold.
func _brace(body: Node3D, on: bool, full: float, delta: float) -> void:
	var shell: Node3D = body.get_node_or_null("IceShell")
	if shell == null:
		if not on:
			return
		shell = Node3D.new()
		shell.name = "IceShell"
		var mat := StandardMaterial3D.new()
		mat.vertex_color_use_as_albedo = true
		mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_ALWAYS
		mat.albedo_color = Color(0.48, 0.80, 1.0, 0.80)
		mat.roughness = 0.12
		mat.metallic_specular = 0.8
		mat.rim_enabled = true
		mat.rim = 1.0
		mat.emission_enabled = true
		mat.emission = Color(0.14, 0.42, 0.75)
		var rng := RandomNumberGenerator.new()
		rng.seed = 11
		var crystal := Erupt.piece("ice")
		for i in 13:
			var plate := MeshInstance3D.new()
			plate.mesh = crystal
			plate.material_override = mat
			plate.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
			var a := TAU * i / 13.0 + rng.randf_range(-0.1, 0.1)
			var behind := 0.5 - 0.5 * cos(a)            # 1 away from the camera (it looks along -z)
			var h := lerpf(0.62, 1.75, behind) * rng.randf_range(0.85, 1.12)
			plate.set_meta("at", Vector3(sin(a), h, cos(a)))
			plate.set_meta("wide", rng.randf_range(0.42, 0.56))
			plate.basis = Basis(Vector3(cos(a), 0, -sin(a)), rng.randf_range(0.05, 0.28)) * Basis(Vector3.UP, rng.randf() * TAU)
			shell.add_child(plate)
		shell.set_meta("shut", 0.0)
		body.add_child(shell)
	var shut := move_toward(float(shell.get_meta("shut")), 1.0 if on else 0.0, delta * (9.0 if on else 14.0))
	shell.set_meta("shut", shut)
	shell.visible = shut > 0.0
	if not shell.visible:
		return
	shell.global_position = Vector3(body.global_position.x, 0.0, body.global_position.z)
	shell.global_rotation = Vector3.ZERO
	var held := move_toward(float(shell.get_meta("held", 0.0)), full, delta * 2.5)
	shell.set_meta("held", held)
	for plate in shell.get_children():
		var at: Vector3 = plate.get_meta("at")
		var r := lerpf(1.35, 1.02, shut)
		plate.position = Vector3(at.x * r, 0.0, at.z * r)
		var wide: float = plate.get_meta("wide") * (0.85 + 0.3 * held)
		var turn: Basis = plate.basis.orthonormalized()
		plate.basis = turn * Basis.from_scale(Vector3(wide, maxf(0.03, at.y * shut * (0.8 + 0.35 * held)), wide))
	var m: StandardMaterial3D = (shell.get_child(0) as MeshInstance3D).material_override
	m.emission_energy_multiplier = 0.35 + 1.5 * held


func _off_line(p: Vector2, a: Vector2, b: Vector2) -> float:
	return p.distance_to(Geometry2D.get_closest_point_to_segment(p, a, b))


func _trip(id: int, p: Vector2, f: Dictionary, dashing: bool) -> void:
	if _trips.has(id):
		if _trips[id] == f.key and (not dashing or p.distance_to(f.b) < 60.0):
			_trips.erase(id)
			main._vfx_play(f.champion, f.action, "exit", _ground(f.b, 0.2), Vector3.UP, f.radius * U)
		return
	var inside: float = (p - f.a).dot((f.b - f.a).normalized())
	if dashing and f.until_up <= 0.0 and _off_line(p, f.a, f.b) < 30.0 and inside > 20.0 and inside < f.a.distance_to(f.b) * 0.6:
		_trips[id] = f.key
		main._vfx_play(f.champion, f.action, "enter", _ground(f.a, 0.2), Vector3.UP, f.radius * U)


# ---- shots -----------------------------------------------------------------------------


## A rolling stone on a missile's node, as big as what it hits.
func boulder(node: Node3D, ramp: PackedColorArray, radius: float) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 5
	var from := SphereMesh.new()
	from.radius = 1.0
	from.height = 2.0
	from.radial_segments = 9
	from.rings = 5
	var arrays := from.get_mesh_arrays()
	var verts: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var index: PackedInt32Array = arrays[Mesh.ARRAY_INDEX]
	var dents := {}
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	st.set_smooth_group(-1)
	for i in range(0, index.size(), 3):
		var tone := ramp[0].lerp(ramp[mini(1, ramp.size() - 1)], rng.randf())
		for k in 3:
			var v: Vector3 = verts[index[i + k]]
			var at := (v * 50.0).round()
			if not dents.has(at):
				dents[at] = rng.randf_range(0.80, 1.0)
			st.set_color(tone)
			st.add_vertex(v * float(dents[at]) * radius)
	st.generate_normals()
	var stone := MeshInstance3D.new()
	stone.name = "Boulder"
	stone.mesh = st.commit()
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true
	mat.roughness = 1.0
	stone.material_override = mat
	stone.position = Vector3(0, radius * 0.92, 0)
	node.add_child(stone)
	_boulders.append([stone, radius, Vector3.INF])


## Boulders turn as far as they've gone: they roll, they don't spin.
func _roll() -> void:
	for b in _boulders.duplicate():
		if not is_instance_valid(b[0]) or not b[0].is_inside_tree():
			_boulders.erase(b)
			continue
		var p: Vector3 = b[0].global_position
		if b[2] != Vector3.INF:
			b[0].rotate_object_local(b[0].basis.inverse() * Vector3(0, 0, 1), -p.distance_to(b[2]) / b[1])
		b[2] = p


## A missile, each frame: what it does when it turns, splits or breaks on a wall. True if this is
## a shot flying on (it wasn't released by a hand just now).
func missile(m: Dictionary) -> bool:
	var leg := int(m.get("leg", 0))
	var champ: String = m.get("champion", "")
	var at := _ground(m.pos, 0.6)
	if leg > 0 and int(_shots.get(m.key, 0)) != leg:
		_turned(m, champ, at, leg)
	_shots[m.key] = leg
	if m.get("wall", false):
		main._vfx_play(champ, m.action, "wall", at, Vector3(m.dir.x, 0, m.dir.y), 0.0, "wall%d_%s" % [m.owner, m.action])
	return leg > 0


func _turned(m: Dictionary, champ: String, at: Vector3, leg: int) -> void:
	# Our own turn is shown before the server's word, under another key: once is enough.
	var key := "%d %s %d" % [m.owner, m.action, leg]
	if _now() - float(_legs_at.get(key, -9.0)) < 0.35:
		return
	_legs_at[key] = _now()
	for node in _fixtures.values():
		var f: Dictionary = node.get_meta("f")
		if f.kind == "mirror" and f.owner == m.owner and f.a.distance_to(m.pos) < f.radius + 90.0:
			node.set_meta("spin", 1.0)
			main._vfx_play(f.champion, f.action, "bounce", _ground(f.a, 1.1), Vector3(m.dir.x, 0, m.dir.y))
			return
	var info: Dictionary = main.client.action_info(champ, m.action)
	main._vfx_play(champ, m.action, "split" if info.get("split", false) else "bounce", at, Vector3(m.dir.x, 0, m.dir.y))


## The missiles still out, after `missile` saw them all.
func missiles_done(seen: Dictionary) -> void:
	for key in _shots.keys():
		if not seen.has(key):
			_shots.erase(key)


## A basic attack bouncing on; true if this one did.
func bolt(b: Dictionary) -> bool:
	if int(b.get("leg", 0)) == 0:
		return false
	main._vfx_play(b.champion, "attack", "bounce", _ground(b.pos, 1.0), Vector3(b.dir.x, 0, b.dir.y))
	return true


## Somebody's shot is on its way: which stage of the ability it is, since a hit only tells the slot.
func shot(owner: int, action: String) -> void:
	_sent["%d%s" % [owner, action.left(1)]] = [action, _now()]


## Damage as it's told: strikes, walls and shots that pass through people have no end of their own
## to show a hit at, so it shows on whoever was hit.
func hit(c: Dictionary) -> void:
	var slot := int(c.get("slot", -1))
	if slot < 0 or slot > 3:
		return
	var champ := _champion_of(int(c.source))
	if champ == "":
		return
	var action: String = "qwer"[slot]
	var sent: Array = _sent.get("%d%s" % [c.source, action], ["", -9.0])
	if sent[0] != "" and _now() - float(sent[1]) < SHOT_FLIES:
		action = sent[0]
	var info: Dictionary = main.client.action_info(champ, action)
	if not (info.get("shape", "") in ["strike", "wall"] or info.get("pierce", false)):
		return
	if info.get("through", false):
		for id in [int(c.source), int(c.target)]:
			_thrown[id] = {"champion": champ, "action": action, "until": _now() + 1.2, "inside": false}
	var p = main._unit_world_pos(int(c.target))
	if p != null:
		main._vfx_play(champ, action, "impact", Vector3(p.x, 0.9, p.z), Vector3.ZERO, 0.0, "hit%d_%d" % [c.source, c.target])


## The ability whose kick is throwing `body` back, or "": the last blow it wound up, if that kicks.
func kick_of(body: Node3D) -> String:
	var at: Array = body.get_meta("kick", ["", -9.0])
	return at[0] if _now() - float(at[1]) < 1.0 else ""


## A dash that takes a wall and runs along it, told once: where its way first bends.
func _skimming(id: int, body: Node3D, p: Vector2, dashing: bool) -> void:
	var s: Dictionary = main.own_status if body == main.own_body else main.remote_info.get(id, {})
	var champ: String = s.get("champion", "")
	var wound: String = s.get("windup_action", "")
	if wound != "" and main.client.action_info(champ, wound).get("kick", false):
		body.set_meta("kick", [wound, _now()])
	if not dashing or int(body.get_meta("dash_slot", -1)) < 0:
		body.remove_meta("skim")
		return
	var action: String = "qwerdf"[int(body.get_meta("dash_slot"))]
	if not body.has_meta("skim"):
		if main.client.action_info(champ, action).get("skim", false):
			body.set_meta("skim", {"last": p, "dir": Vector2.ZERO, "said": false})
		return
	var k: Dictionary = body.get_meta("skim")
	var step: Vector2 = p - k.last
	if k.said or step.length() < 12.0:
		return
	k.last = p
	var dir := step.normalized()
	if k.dir != Vector2.ZERO and dir.dot(k.dir) < 0.97:
		k.said = true
		main._vfx_play(champ, action, "wall", _ground(p, 0.9), Vector3(dir.x, 0, dir.y))
	elif k.dir == Vector2.ZERO:
		k.dir = dir


## A cloud of mist forming or gone: every cloud has its smoke, one of them the sound.
func mist(node: Node3D, v: Dictionary, gone: bool) -> void:
	if not gone:
		var champ := _champion_of(int(v.owner))
		var action := ""
		for a in ["q", "w", "e", "r"]:
			if champ != "" and main.client.action_info(champ, a).get("shape", "") == "mist":
				action = a
		if action == "":
			return
		node.set_meta("mist", [champ, action, int(v.owner), float(v.radius) * U])
	if not node.has_meta("mist"):
		return
	var m: Array = node.get_meta("mist")
	var phase := "expire" if gone else "rise"
	var key := "mist%d%s" % [m[2], phase]
	if _now() - float(_legs_at.get(key, -9.0)) > 1.5:
		_legs_at[key] = _now()
		main._vfx_play(m[0], m[1], phase, node.global_position, Vector3.ZERO, m[3])
		return
	for e in main._effects(m[0], m[1], phase):
		if e.kit in main.PARTICLE_KITS:
			main.vfx.play(e, node.global_position, Vector3.ZERO, m[3])
