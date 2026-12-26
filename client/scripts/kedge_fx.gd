extends Node3D
## What Kedge's abilities are drawn with (docs/design/new-champion-kedge.md): her anchor in her hands,
## in the air and in the ground, the held ground, the tide, and somebody held where they stand.
## `terrain_fx.gd` makes one and hands it the fixtures that are hers; `marks` draws on the overlay.
## The anchor itself is a stand-in until she has a model.

const SeenThrough := preload("res://scripts/seen_through.gd")
const U := 0.01
const HUE := 205.0
const ROPE := Color(0.93, 0.86, 0.70)
const FLOWS := 2.2                      # how fast the tide's foam runs (m/s)
const TURNS := 0.35                     # seconds the water takes to come round
const HELD := 0.6                       # how long a refusal is shown (s)

var main                                # main.gd
var _anchors := {}                      # owner -> where its anchor is, whose, and how high its mark hangs (`move`)
var _waters := {}                       # owner -> how far its tide has run, for the one that turns it
var _refused := []                      # [ring, age, body]
var _said := {}                         # unit -> when it was last refused
var _hauls: MeshInstance3D

static var _disc: ArrayMesh


## A flat disc of radius 1 m, UV like a quad's round it, its corners about half a meter apart on a
## tide: what's soft in the tide is worked out there (tide.gdshader).
static func disc() -> ArrayMesh:
	if _disc != null:
		return _disc
	const RINGS := 14
	const ROUND := 48
	var at := PackedVector3Array([Vector3.ZERO])
	var uv := PackedVector2Array([Vector2(0.5, 0.5)])
	var ix := PackedInt32Array()
	# A little over 1: the outermost edge is straight between its corners, the tide's is round.
	var out := 1.0 / cos(PI / ROUND)
	for k in range(1, RINGS + 1):
		for i in ROUND:
			var p := Vector2.from_angle(TAU * i / ROUND) * out * k / RINGS
			at.append(Vector3(p.x, 0, p.y))
			uv.append(p * 0.5 + Vector2(0.5, 0.5))
			var a := 1 + (k - 1) * ROUND + i
			var b := 1 + (k - 1) * ROUND + (i + 1) % ROUND
			if k == 1:
				ix.append_array([0, a, b])
			else:
				ix.append_array([a - ROUND, a, b, a - ROUND, b, b - ROUND])
	var normals := PackedVector3Array()
	normals.resize(at.size())
	normals.fill(Vector3.UP)
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = at
	arrays[Mesh.ARRAY_NORMAL] = normals
	arrays[Mesh.ARRAY_TEX_UV] = uv
	arrays[Mesh.ARRAY_INDEX] = ix
	_disc = ArrayMesh.new()
	_disc.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return _disc


## An old iron anchor: shank, wooden crossbeam, ring, two arms and their flukes. Its crown (the
## bottom) at the origin, the ring at `TALL`.
const TALL := 2.0
static func anchor() -> MeshInstance3D:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var iron := Color(0.20, 0.20, 0.22)
	var rust := Color(0.42, 0.24, 0.15)
	var wood := Color(0.45, 0.32, 0.20)
	_bar(st, Vector3(0, 0, 0), Vector3(0, TALL - 0.2, 0), 0.085, 0.065, iron)
	_bar(st, Vector3(0, TALL - 0.45, -0.72), Vector3(0, TALL - 0.45, 0.72), 0.095, 0.095, wood)
	for s in [-1.0, 1.0]:
		var was := Vector3(0, 0, 0)
		for k in range(1, 6):
			var a := deg_to_rad(16.0 * k)
			var p := Vector3(s * sin(a) * 0.82, 0.78 - cos(a) * 0.78, 0)
			_bar(st, was, p, 0.1 - 0.008 * k, 0.092 - 0.008 * k, iron)
			was = p
		# The fluke: a broad spade inside the arm's end.
		var tip := Vector3(s * 0.86, 0.98, 0)
		var root := Vector3(s * 0.66, 0.36, 0)
		var inward := Vector3(-s * 0.09, 0.03, 0)
		var ridge := root.lerp(tip, 0.35) + inward * 1.6
		for z in [-1.0, 1.0]:
			var wing := ridge + Vector3(0, 0, z * 0.27)
			# Wound so both sides of either arm's fluke face out.
			var turned: bool = z * s > 0.0
			_tri(st, tip, wing if turned else root + inward, root + inward if turned else wing, rust)
			_tri(st, tip, root if turned else wing, wing if turned else root, rust)
	var c := Vector3(0, TALL - 0.06, 0)
	var last := c + Vector3(0, 0, 0.17)
	for k in range(1, 11):
		var a := TAU * k / 10.0
		var p := c + Vector3(0, sin(a) * 0.17, cos(a) * 0.17)
		_bar(st, last, p, 0.035, 0.035, iron)
		last = p
	st.generate_normals()
	var node := MeshInstance3D.new()
	node.mesh = _hulled(st.commit())
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true
	mat.roughness = 0.75
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	node.material_override = mat
	return node


## The mesh with its normals smoothed over the creases in TANGENT, as `MftrModel` keeps them.
static func _hulled(mesh: ArrayMesh) -> ArrayMesh:
	var a := mesh.surface_get_arrays(0)
	var at: PackedVector3Array = a[Mesh.ARRAY_VERTEX]
	var normals: PackedVector3Array = a[Mesh.ARRAY_NORMAL]
	var sum := {}
	for i in at.size():
		var k := Vector3i(at[i] * 500.0)
		sum[k] = sum.get(k, Vector3.ZERO) + normals[i]
	var t := PackedFloat32Array()
	for i in at.size():
		var n: Vector3 = sum[Vector3i(at[i] * 500.0)].normalized()
		t.append_array([n.x, n.y, n.z, 1.0])
	a[Mesh.ARRAY_TANGENT] = t
	var out_mesh := ArrayMesh.new()
	out_mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, a)
	return out_mesh


static func _tri(st: SurfaceTool, a: Vector3, b: Vector3, c: Vector3, col: Color) -> void:
	st.set_smooth_group(-1)
	for p in [a, b, c]:
		st.set_color(col)
		st.add_vertex(p)


static func _bar(st: SurfaceTool, a: Vector3, b: Vector3, ra: float, rb: float, col: Color) -> void:
	var y := (b - a).normalized()
	var x := y.cross(Vector3.FORWARD if absf(y.z) < 0.8 else Vector3.RIGHT).normalized()
	var z := x.cross(y)
	var ring := func(p: Vector3, r: float, k: int) -> Vector3:
		var t := TAU * (k + 0.5) / 6.0
		return p + (x * cos(t) + z * sin(t)) * r
	for k in 6:
		_tri(st, ring.call(a, ra, k), ring.call(b, rb, k + 1), ring.call(b, rb, k), col)
		_tri(st, ring.call(a, ra, k), ring.call(a, ra, k + 1), ring.call(b, rb, k + 1), col)
		_tri(st, b, ring.call(b, rb, k), ring.call(b, rb, k + 1), col)
		_tri(st, a, ring.call(a, ra, k + 1), ring.call(a, ra, k), col)


## Standing where it bit, as `how`: "sunk" upright to its flukes; "bitten", as anchors really hold,
## one fluke in the ground and the other in the air, its crescent turned to the camera (which never
## turns, so it can always face it, wherever it was thrown from).
static func planted(at: Vector3, how := "bitten", yaw := 0.0, side = null, through := true) -> Node3D:
	var n := Node3D.new()
	var a := anchor()
	if how == "sunk":
		a.position = Vector3(0, -0.42, 0)
		a.rotation = Vector3(deg_to_rad(9), 0, deg_to_rad(-13))
	else:
		a.position = Vector3(-0.35, 0.42, 0.25)
		a.rotation = Vector3(deg_to_rad(-24), deg_to_rad(12), deg_to_rad(-38))
	n.add_child(a)
	if side != null:
		# Whose it is: a ring at its foot like a champion's, and a pennant from the ring at its top,
		# over the heads of whoever is fighting round it.
		if through:
			SeenThrough.add(a, side)
		var ring := MeshInstance3D.new()
		var torus := TorusMesh.new()
		torus.outer_radius = 0.75
		torus.inner_radius = 0.69
		torus.rings = 48                     # the default 64 by 32 costs 0.9 ms on integrated graphics
		torus.ring_segments = 4
		ring.mesh = torus
		ring.position.y = 0.03
		ring.material_override = _plain(side)
		n.add_child(ring)
		var st := SurfaceTool.new()
		st.begin(Mesh.PRIMITIVE_TRIANGLES)
		var top := a.transform * Vector3(0, TALL + 0.1, 0)
		_tri(st, top, top + Vector3(0.02, -0.42, 0.1), top + Vector3(1.0, -0.12, 0.05), side)
		st.generate_normals()
		var flag := MeshInstance3D.new()
		flag.mesh = _hulled(st.commit())
		var mat: StandardMaterial3D = _plain(side)
		mat.cull_mode = BaseMaterial3D.CULL_DISABLED
		flag.material_override = mat
		n.add_child(flag)
		if through:
			SeenThrough.add(flag, side)
	n.position = Vector3(at.x, 0, at.z)
	n.rotation.y = yaw
	return n

static func _plain(color: Color) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	m.albedo_color = color
	return m


static func tide(at: Vector3, side: Color, snowy: bool, hue := HUE) -> MeshInstance3D:
	var m := ShaderMaterial.new()
	m.shader = preload("res://shaders/tide.gdshader")
	m.set_shader_parameter("deep", Color.from_hsv((hue - 10.0) / 360.0, 1.0, 0.40))
	m.set_shader_parameter("foam", Color.from_hsv(hue / 360.0, 0.06, 1.0))
	return _flat(disc(), m, Vector3(at.x, 0.045, at.z), side, snowy)


static func holding(at: Vector3, side: Color, snowy: bool) -> MeshInstance3D:
	var plane := PlaneMesh.new()
	plane.size = Vector2(2, 2)
	var m := ShaderMaterial.new()
	m.shader = preload("res://shaders/holding.gdshader")
	return _flat(plane, m, Vector3(at.x, 0.05, at.z), side, snowy)


## `mesh` is 1 m from its middle to its edge; `size` sets how far it reaches.
static func _flat(mesh: Mesh, m: ShaderMaterial, at: Vector3, side: Color, snowy: bool) -> MeshInstance3D:
	var q := MeshInstance3D.new()
	q.mesh = mesh
	q.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	m.set_shader_parameter("edge_color", side)
	m.set_shader_parameter("snowy", 1.0 if snowy else 0.0)
	q.material_override = m
	q.position = at
	return q


static func size(q: MeshInstance3D, radius: float) -> void:
	q.scale = Vector3(radius * U, 1, radius * U)
	(q.material_override as ShaderMaterial).set_shader_parameter("radius", radius)


# ---- In a match ----------------------------------------------------------------------------


## What stands for the fixture `f` (`client.fixtures()`: "anchor", "hold" or "tide").
func make(f: Dictionary) -> Node3D:
	var side: Color = main._side_color("own" if f.own else ("ally" if f.ours else "enemy"))
	var at := Vector3(f.a.x * U, 0, f.a.y * U)
	var root := Node3D.new()
	root.set_meta("lead", maxf(f.until_up, 0.05))
	match f.kind:
		"anchor":
			var stands := planted(at, "bitten", 0.0, side)
			stands.name = "Stands"
			root.add_child(stands)
			if f.until_up > 0.0:
				var flies := anchor()
				flies.name = "Flies"
				root.add_child(flies)
				var body = main._body_of(int(f.owner))
				root.set_meta("from", (body.global_position if body != null else at) + Vector3(0, 0.6, 0))
		"hold":
			var q := holding(at, side, main.vfx.snowy)
			q.name = "Ground"
			size(q, f.radius)
			root.add_child(q)
		"tide":
			var q := tide(at, side, main.vfx.snowy)
			q.name = "Water"
			size(q, f.radius)
			root.add_child(q)
			root.set_meta("run", 0.0 if f.out else 1.0)
			root.set_meta("carried", _waters.get(f.owner, 0.0) if f.out else 0.0)
	return root


func move(node: Node3D, f: Dictionary, delta: float) -> void:
	var up := clampf(1.0 - f.until_up / float(node.get_meta("lead")), 0.0, 1.0)
	match f.kind:
		"anchor":
			var stands: Node3D = node.get_node("Stands")
			stands.visible = f.until_up <= 0.0
			# Swung round where it stands: late and fast, as the strike lands (its ring fills until then).
			var swing := 0.0
			for s in main.client.strikes():
				if s.unit == f.owner and String(s.action).ends_with("4"):
					swing = pow(s.progress, 3.0)
			stands.rotation.y = TAU * swing
			stands.position.y = 0.55 * sin(PI * swing)
			var at := stands.position
			var flies = node.get_node_or_null("Flies")
			if flies != null:
				# Over everybody's heads, turning over twice, and down flukes first.
				at = (node.get_meta("from") as Vector3).lerp(at, up) + Vector3(0, 3.4 * 4.0 * up * (1.0 - up), 0)
				var way: Vector3 = stands.position - node.get_meta("from")
				flies.basis = Basis(Vector3.UP.cross(way).normalized() if Vector2(way.x, way.z).length() > 0.1 else Vector3.RIGHT, TAU * 2.0 * up)
				flies.position = at
				if f.until_up <= 0.0:
					flies.queue_free()
					flies.name = "Gone"
			var was: Dictionary = _anchors.get(f.owner, {})
			_anchors[f.owner] = {"action": f.action, "team": "own" if f.own else ("ally" if f.ours else "enemy"), "hauled": was.get("hauled", false), "age": was.get("age", 0.0), "at": at, "stands": f.until_up <= 0.0, "spot": Vector3(f.a.x * U, 0, f.a.y * U), "side": main._side_color("own" if f.own else ("ally" if f.ours else "enemy")), "y": was.get("y", 0.0)}
		"hold":
			# The rope is laid round, holds, and runs back when it lets go.
			_tell(node.get_node("Ground"), "shown", minf(up, clampf(f.left / 0.2, 0.0, 1.0)))
		"tide":
			var q: MeshInstance3D = node.get_node("Water")
			var shown := minf(up, clampf(f.left / 0.5, 0.0, 1.0))
			if f.out:
				# The turned tide lies where the slack one still shows, until it runs.
				q.visible = f.until_up <= 0.0
				shown = clampf(f.left / 0.5, 0.0, 1.0)
			var to := -1.0 if f.out else (0.0 if f.slack else 1.0)
			var run := move_toward(float(node.get_meta("run")), to if not f.out or f.until_up <= 0.0 else 0.0, delta / TURNS)
			var carried: float = node.get_meta("carried") + delta * FLOWS * absf(run)
			if f.out and f.until_up > 0.0:
				carried = _waters.get(f.owner, carried)
			else:
				_waters[f.owner] = carried
			node.set_meta("run", run)
			node.set_meta("carried", carried)
			_tell(q, "shown", shown)
			_tell(q, "run", run)
			_tell(q, "carried", carried)


func _tell(q: MeshInstance3D, what: String, value: float) -> void:
	(q.material_override as ShaderMaterial).set_shader_parameter(what, value)


## Which of its events a fixture has come to, for `terrain_fx.gd` to play once: `start` as it's cast,
## `rise` as it lands, holds or runs, `slack` and `turn` for a tide that comes round.
static func phases(f: Dictionary) -> Array:
	var out := []
	if f.kind == "tide" and f.out:
		return ["turn"] if f.until_up <= 0.0 else []
	if f.until_up > 0.0:
		out.append("start")
	else:
		out.append("rise")
	if f.get("slack", false):
		out.append("slack")
	return out


## Every frame, after the fixtures: the anchor in the hands of everybody whose it is and who hasn't
## planted it, the rope she hauls herself in by, and refusals.
func tick(delta: float, fixtures: Array) -> void:
	var out := {}
	for f in fixtures:
		if f.kind == "anchor":
			out[f.owner] = true
	for id in _anchors.keys():
		if not out.has(id) and id >= 0:      # (under 0: the lab's)
			_anchors.erase(id)
	if main.own_body != null:
		_carry(main.client.own_unit_id(), main.own_body, main.own_status.get("champion", ""))
	for id in main.remote_bodies:
		_carry(id, main.remote_bodies[id], main.remote_info.get(id, {}).get("champion", ""))
	_haul()
	for r in _refused.duplicate():
		r[1] += delta
		var t: float = r[1] / HELD
		if t >= 1.0 or not is_instance_valid(r[2]):
			r[0].queue_free()
			_refused.erase(r)
			continue
		# It snaps tight round them at once, strains, and is gone.
		var k := 1.0 + 0.9 * exp(-t * 14.0) + 0.05 * sin(t * 60.0) * (1.0 - t)
		r[0].global_position = Vector3(r[2].global_position.x, 0.12, r[2].global_position.z)
		r[0].scale = Vector3(k, 1, k)
		r[0].transparency = clampf((t - 0.6) / 0.4, 0.0, 1.0)


func _carry(id: int, body: Node3D, champion: String) -> void:
	var held = body.get_meta("anchor") if body.has_meta("anchor") else null
	if held != null and is_instance_valid(held):
		held.visible = not _anchors.has(id)
		return
	if champion == "" or main.client.action_of(champion, "moor") == "" or not body.has_meta("rig"):
		return
	var rig: Dictionary = body.get_meta("rig")
	if rig.is_empty() or not rig.has("skeleton") or rig.skeleton == null:
		return
	var hold := BoneAttachment3D.new()
	hold.bone_name = "prop_r"
	rig.skeleton.add_child(hold)
	held = anchor()
	# The fist closes on the shank under the crossbeam; the flukes go where a maul's head does.
	held.position = Vector3(0, 1.35, 0)
	held.rotation.z = PI
	hold.add_child(held)
	body.set_meta("anchor", held)


## The hawser, only while she hauls herself in along it. That's no dash (`own_dash`): it says so itself.
func _haul() -> void:
	var hauling := false
	for id in _anchors:
		var a: Dictionary = _anchors[id]
		var body = main._body_of(id)
		var info: Dictionary = main.own_status if id == main.client.own_unit_id() else main.remote_info.get(id, {})
		if body == null or not a.stands or not info.get("hauling", false):
			a.hauled = false
			continue
		if not a.hauled:
			a.hauled = true
			main._vfx_play(info.champion, String(a.action) + "4", "start", body.global_position)
		if _hauls == null:
			_hauls = MeshInstance3D.new()
			var c := CylinderMesh.new()
			c.top_radius = 0.045
			c.bottom_radius = 0.045
			c.height = 1.0
			c.radial_segments = 6
			c.rings = 0
			_hauls.mesh = c
			_hauls.material_override = _plain(ROPE)
			add_child(_hauls)
		var from: Vector3 = body.global_position + Vector3(0, 0.35, 0)
		var to: Vector3 = a.spot + Vector3(-0.9, 1.6, 0.0)
		var way := to - from
		if way.length() < 0.3:
			continue
		var y := way.normalized()
		var x := y.cross(Vector3.FORWARD if absf(y.z) < 0.8 else Vector3.RIGHT).normalized()
		_hauls.global_transform = Transform3D(Basis(x, way, x.cross(y)), (from + to) * 0.5)
		hauling = true
	if _hauls != null:
		_hauls.visible = hauling


## Where what `body` does as `action` goes off: at its planted anchor, if that's where it comes from.
func origin(body: Node3D, action: String, at: Vector3) -> Vector3:
	if not _anchors.is_empty() and action.left(1) in ["q", "e", "r"]:
		for id in _anchors:
			if _anchors[id].stands and main._body_of(id) == body:
				return _anchors[id].spot
	return at


## Held ground kept somebody where they stand: a dash that didn't start, or a push that didn't move
## them. True if `n` was that.
func notice(n: Dictionary) -> bool:
	if n.kind != "held":
		return false
	var id := int(n.unit)
	var body = main._body_of(id)
	var now := Time.get_ticks_msec() / 1000.0
	# (A pull says so again every tick it pulls.)
	if body == null or now - float(_said.get(id, -9.0)) < 0.3:
		return true
	_said[id] = now
	var ring := MeshInstance3D.new()
	ring.mesh = _snare()
	ring.material_override = _plain(ROPE)
	ring.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(ring)
	ring.global_position = Vector3(body.global_position.x, 0.12, body.global_position.z)
	_refused.append([ring, 0.0, body])
	var mine: bool = id == main.client.own_unit_id()
	main.floaters.append({"pos": body.position, "text": "HELD", "color": ROPE, "age": 0.0, "size": 27.0 if mine else 20.0, "aside": 0.0, "life": 0.9})
	var champion := ""
	var action := ""
	for f in main.client.fixtures():
		if f.kind == "hold" and f.owner == n.by:
			champion = f.champion
			action = f.action
	if champion != "":
		main._vfx_play(champion, action, "held", body.global_position)
	return true


static var _rope: ArrayMesh

## A loop of rope round somebody's feet, with four lines from it pegged to the ground.
static func _snare() -> ArrayMesh:
	if _rope != null:
		return _rope
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	const N := 18
	for turn in 2:
		var r := 0.62 + 0.07 * turn
		var y := 0.1 * turn
		for k in N:
			var a := TAU * k / N
			var b := TAU * (k + 1) / N
			_bar(st, Vector3(cos(a) * r, y, sin(a) * r), Vector3(cos(b) * r, y, sin(b) * r), 0.045, 0.045, Color.WHITE)
	for k in 4:
		var a := TAU * (k + 0.5) / 4.0
		var d := Vector3(cos(a), 0, sin(a))
		_bar(st, d * 0.62, d * 1.25 + Vector3(0, -0.08, 0), 0.04, 0.04, Color.WHITE)
		_bar(st, d * 1.25 + Vector3(0, 0.22, 0), d * 1.25 + Vector3(0, -0.12, 0), 0.07, 0.05, Color.WHITE)
	st.generate_normals()
	_rope = st.commit()
	return _rope


# ---- On the overlay --------------------------------------------------------------------------


## Where each anchor is, above everybody and their health bars: a disc in its side's color with an
## anchor in it, on a line down to the spot. A bar is long and flat and moves with its unit; this is
## round, and stands still.
func marks(ci: CanvasItem, k: float) -> void:
	for id in _anchors:
		draw_mark(ci, _anchors[id], k)


## The planted anchors that aren't in view on a screen of `size`, as icons for the minimap (minimap.gd).
func far_marks(size: Vector2) -> Array:
	var out := []
	for id in _anchors:
		var a: Dictionary = _anchors[id]
		if not a.stands or not a.has("team"):
			continue
		var foot = main._screen(a.spot)
		if foot == null or not Rect2(Vector2.ZERO, size).has_point(foot):
			out.append({"pos": Vector2(a.spot.x, a.spot.z) / U, "kind": "anchor", "team": a.team})
	return out


func draw_mark(ci: CanvasItem, a: Dictionary, k: float) -> void:
	if not a.stands:
		return
	var foot = main._screen(a.spot)
	if foot == null:
		return
	# It pops up large as it lands, so the eye that wasn't there comes along.
	a.age = float(a.get("age", 0.0)) + ci.get_process_delta_time()
	var r := (21.0 + 16.0 * pow(clampf(1.0 - a.age / 0.35, 0.0, 1.0), 2.0)) * k
	# Above the bars of whoever stands round it, but no higher than it must be.
	var y: float = main._screen(a.spot + Vector3(0, 2.6, 0)).y
	for step in 6:
		var over := false
		for bar in main.bar_rects:
			if bar.grow(3.0 * k).intersects(Rect2(foot.x - r, y - r, r * 2.0, r * 2.0)):
				y = bar.position.y - r - 4.0 * k
				over = true
		if not over:
			break
	y = maxf(y, r + 4.0)
	# (It glides there, or it would jump with every bar that comes and goes.)
	a.y = y - foot.y if a.y == 0.0 else lerpf(a.y, y - foot.y, 0.25)
	var c: Vector2 = foot + Vector2(0, a.y)
	var side: Color = a.side
	var dark := Color(0.03, 0.05, 0.08, 0.95)
	var from := c + Vector2(0, r)
	if foot.y > from.y:
		ci.draw_line(from, foot, Color(dark, 0.8), 5.0 * k)
		ci.draw_line(from, foot, side, 2.5 * k)
	ci.draw_circle(c, r + 2.5 * k, dark)
	ci.draw_circle(c, r, side)
	_glyph(ci, c, r * 0.66, dark, 7.0 * k)
	_glyph(ci, c, r * 0.66, Color.WHITE, 3.4 * k)


static func _glyph(ci: CanvasItem, c: Vector2, r: float, color: Color, w: float) -> void:
	ci.draw_arc(c + Vector2(0, -r * 0.82), r * 0.24, 0.0, TAU, 12, color, w * 0.7)
	ci.draw_line(c + Vector2(0, -r * 0.58), c + Vector2(0, r), color, w)
	ci.draw_line(c + Vector2(-r * 0.5, -r * 0.3), c + Vector2(r * 0.5, -r * 0.3), color, w)
	ci.draw_arc(c + Vector2(0, r * 0.05), r * 0.9, PI * 0.08, PI * 0.92, 16, color, w)
	for s in [-1.0, 1.0]:
		var tip := c + Vector2(s * r * 0.95, -r * 0.02)
		ci.draw_colored_polygon(PackedVector2Array([tip + Vector2(0, -w * 0.8), tip + Vector2(-s * w * 1.9, w * 1.1), tip + Vector2(s * w * 0.6, w * 1.2)]), color)
