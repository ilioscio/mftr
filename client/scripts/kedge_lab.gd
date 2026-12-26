extends Node
## What could sink Kedge, looked at before she has a model (docs/design/new-champion-kedge.md):
## `--kedge-lab MODE,FROM,SHOTS[,HUE] --champion-file ARMED --champion-file BARE --shot OUT_DIR`.
## The two files are a rough blockout of her, carrying and bare-handed; the anchor is built here.
##   fight    from FROM seconds on, puts her in the thick of a real fight, her anchor planted beside
##            her or in her hands, the tide round it running in, then out, for either side in turn
##   river    the same at rest in the river, with Bastion and Quill beside her
##   hidden   the anchor behind three to five big bodies, drawn through them and not
##   cost     what each piece costs the graphics card (ms), switched on and off in turn for SHOTS
##            rounds within one run: two runs differ by more than any of them costs
##   outline  every pose at the game's height, black on white: told apart by shape alone?

const SeenThrough := preload("res://scripts/seen_through.gd")
const GAP := 0.45                       # between a fight's pictures (s)
const TOWARD := 2                       # pictures while the water runs in, before it turns

var main
var mode := "fight"
var from := 60.0
var left := 3
var hue := 205.0
var through := true
var out := ""
var _set: Node3D
var _tide: ShaderMaterial
var _run := 1.0
var _carried := 0.0
var _age := -1.0
var _rest := 0.0
var _shot := 0
var _n := 0
var _pictures := []
var _bodies := {}
var _asked := false
var _ready_to_show := false


func setup(m, arg: String, dir: String) -> void:
	main = m
	var p := arg.split(",")
	mode = p[0]
	from = float(p[1]) if p.size() > 1 else from
	left = int(p[2]) if p.size() > 2 else left
	hue = float(p[3]) if p.size() > 3 else hue
	out = dir
	DirAccess.make_dir_recursive_absolute(out)


func _process(delta: float) -> void:
	if main.client == null or main.client.phase() != "playing" or main.client.match_seconds() < from:
		return
	if _tide != null:
		_carried += delta * 2.2 * absf(_run)
		_tide.set_shader_parameter("carried", _carried)
		_tide.set_shader_parameter("run", _run)
	_pose(delta)
	if not _ready_to_show:
		if not _asked:
			_asked = true
			_models()
		return
	if mode == "fight":
		_fight(delta)
	elif _age < 0.0:
		_age = 0.0
		if mode == "river":
			_river()
		elif mode == "hidden":
			_hidden()
		elif mode == "cost":
			_cost(left)
		else:
			_outline()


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
func planted(at: Vector3, how := "bitten", yaw := 0.0, side = null) -> Node3D:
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
		ring.material_override = main._unshaded(side)
		n.add_child(ring)
		var st := SurfaceTool.new()
		st.begin(Mesh.PRIMITIVE_TRIANGLES)
		var top := a.transform * Vector3(0, TALL + 0.1, 0)
		_tri(st, top, top + Vector3(0.02, -0.42, 0.1), top + Vector3(1.0, -0.12, 0.05), side)
		var flag := MeshInstance3D.new()
		flag.mesh = st.commit()
		var mat: StandardMaterial3D = main._unshaded(side)
		mat.cull_mode = BaseMaterial3D.CULL_DISABLED
		flag.material_override = mat
		n.add_child(flag)
		if through:
			SeenThrough.add(flag, side, false)
	n.position = Vector3(at.x, 0, at.z)
	n.rotation.y = yaw
	return n


func tide(at: Vector3, side: Color, hue_deg: float) -> MeshInstance3D:
	var q := MeshInstance3D.new()
	var plane := PlaneMesh.new()
	plane.size = Vector2(16, 16)
	q.mesh = plane
	_tide = ShaderMaterial.new()
	_tide.shader = preload("res://shaders/tide.gdshader")
	_tide.set_shader_parameter("deep", Color.from_hsv((hue_deg - 10.0) / 360.0, 1.0, 0.40))
	_tide.set_shader_parameter("foam", Color.from_hsv(hue_deg / 360.0, 0.06, 1.0))
	_tide.set_shader_parameter("edge_color", side)
	_tide.set_shader_parameter("snowy", 1.0 if main.vfx.snowy else 0.0)
	q.material_override = _tide
	q.position = Vector3(at.x, 0.045, at.z)
	return q


func holding(at: Vector3, side: Color) -> MeshInstance3D:
	var q := MeshInstance3D.new()
	var plane := PlaneMesh.new()
	plane.size = Vector2(7, 7)
	q.mesh = plane
	var m := ShaderMaterial.new()
	m.shader = preload("res://shaders/holding.gdshader")
	m.set_shader_parameter("edge_color", side)
	m.set_shader_parameter("snowy", 1.0 if main.vfx.snowy else 0.0)
	q.material_override = m
	q.position = Vector3(at.x, 0.05, at.z)
	return q


## Her blockout: `armed` with the anchor for the weapon in her stance's hands.
func kedge(at: Vector3, armed: bool, side: Color, clip := "idle", yaw := 0.6) -> Node3D:
	return figure("Kedge Armed" if armed else "Kedge Bare", at, side, clip, yaw, armed)


func figure(who: String, at: Vector3, side: Color, clip := "idle", yaw := 0.6, armed := false) -> Node3D:
	var body: Node3D = main._make_champion(side, who)
	body.position = Vector3(at.x, 0.85, at.z)
	_set.add_child(body)
	var rig: Dictionary = body.get_meta("rig") if body.has_meta("rig") else {}
	if rig.is_empty():
		push_error("kedge lab: %s has no model" % who)
		return body
	rig.model.rotation.y = yaw
	_bodies[body] = [clip, randf()]
	if armed and clip == "yoke":
		# Across the shoulders behind the neck, as a docker carries: ring out on one side, flukes on
		# the other. The arms aren't posed for it yet.
		_bodies[body][0] = "run"
		var back := BoneAttachment3D.new()
		back.bone_name = "chest"
		rig.skeleton.add_child(back)
		var y := anchor()
		y.rotation = Vector3(deg_to_rad(90), 0, deg_to_rad(90))
		y.position = Vector3(1.05, 0.34, -0.2)
		back.add_child(y)
	elif armed:
		var hold := BoneAttachment3D.new()
		hold.bone_name = "prop_r"
		rig.skeleton.add_child(hold)
		var a := anchor()
		# The fist closes on the shank under the crossbeam; the flukes go where a maul's head does.
		a.rotation.x = 0.0
		a.position = Vector3(0, 1.35, 0)
		a.rotation.z = PI
		hold.add_child(a)
		a.name = "Anchor"
	return body


func _pose(delta: float) -> void:
	for b in _bodies:
		if is_instance_valid(b) and b.has_meta("rig"):
			var rig: Dictionary = b.get_meta("rig")
			var v: Array = _bodies[b]
			var long: float = rig.animator.clip_length(v[0])
			v[1] = fmod(v[1] + delta, maxf(long, 0.1))
			rig.animator.pose_clip(rig.skeleton, v[0], v[1])


func _clear() -> void:
	if _set != null:
		_set.queue_free()
	_bodies.clear()
	_set = Node3D.new()
	main.add_child(_set)


func _alive() -> Array:
	var all := []
	for id in main.remote_info:
		var u: Dictionary = main.remote_info[id]
		if u.champion != "" and not u.get("dead", false) and main.remote_bodies.has(id) and main.remote_bodies[id].visible:
			all.append([main.remote_bodies[id].position, u.ally, u.champion])
	return all


func _fight(delta: float) -> void:
	if _age < 0.0:
		_rest -= delta
		if _rest > 0.0:
			return
		var all := _alive()
		var best := []
		var mid := Vector3.ZERO
		for a in all:
			var near := all.filter(func(b): return a[0].distance_to(b[0]) < 7.5)
			var sides := near.map(func(b): return b[1])
			# Bastion and Quill are the two whose colors are nearest hers.
			var worth := near.size() + near.filter(func(b): return b[2] in ["Bastion", "Quill"]).size() * 2
			if sides.has(true) and sides.has(false) and near.size() >= 5 and worth > best.size():
				best = near
				mid = Vector3.ZERO
				for b in near:
					mid += b[0] / near.size()
		if best.is_empty():
			return
		_clear()
		_run = 1.0
		var side: Color = main.ENEMY_COLOR if _n % 2 == 0 else main.ALLY_COLOR
		var armed := _n % 3 == 2
		_set.add_child(tide(mid, side, hue))
		if armed:
			kedge(mid, true, side, "yoke")
		else:
			_set.add_child(planted(mid, "bitten", 0.0, side))
			_set.add_child(holding(mid, side))
			kedge(mid + Vector3(1.9, 0, 1.2), false, side)
		main._shot_look = Vector2(mid.x, mid.z) * 100.0
		print("MFTR kedge lab %d: %s, %s, with %s" % [_n, "armed" if armed else "planted", "enemy" if _n % 2 == 0 else "ally", ", ".join(best.map(func(b): return b[2]))])
		_age = 0.0
		_shot = 0
		return
	_age += delta
	if _age > GAP * (TOWARD + 0.3):
		_run = move_toward(_run, -1.0, delta * 6.0)
	if _shot < TOWARD * 2 and _age >= 0.25 + GAP * _shot:
		_pictures.append(["%d-%d" % [_n, _shot], main.get_viewport().get_texture().get_image()])
		_shot += 1
	if _shot >= TOWARD * 2:
		_age = -1.0
		_rest = 4.0
		_n += 1
		_clear()
		if _n >= left:
			_finish()


func _finish() -> void:
	for p in _pictures:
		p[1].save_png("%s/%s.png" % [out, p[0]])
	print("MFTR: kedge lab done, %d pictures" % _pictures.size())
	main.get_tree().quit()


func _snap(name: String) -> void:
	for k in 12:
		await get_tree().process_frame
	await RenderingServer.frame_post_draw
	_pictures.append([name, main.get_viewport().get_texture().get_image()])


func _models() -> void:
	for who in ["Kedge Armed", "Kedge Bare", "Bastion", "Quill", "Rook", "Cairn"]:
		while not MftrModel.forge_ready(main._art_root(), who):
			MftrModel.forge_first(PackedStringArray([who]))
			await get_tree().process_frame
	_ready_to_show = true


func _river() -> void:
	var spot: Vector2 = main._shot_look
	var c := Vector3(spot.x * 0.01, 0, spot.y * 0.01)
	for ally in [false, true]:
		var side: Color = main.ALLY_COLOR if ally else main.ENEMY_COLOR
		for way in [1.0, -1.0]:
			_clear()
			_run = way
			_set.add_child(tide(c, side, hue))
			_set.add_child(planted(c, "bitten", 0.0, side))
			if way > 0.0:
				_set.add_child(holding(c, side))
			kedge(c + Vector3(2.2, 0, 1.0), false, side)
			kedge(c + Vector3(-3.4, 0, 2.6), true, side, "yoke")
			figure("Bastion", c + Vector3(-2.6, 0, -2.4), main.ENEMY_COLOR)
			figure("Quill", c + Vector3(3.2, 0, -2.2), main.ALLY_COLOR)
			await _snap("river-%s-%s" % ["ally" if ally else "enemy", "in" if way > 0.0 else "out"])
	_finish()


func _hidden() -> void:
	var spot: Vector2 = main._shot_look
	var c := Vector3(spot.x * 0.01, 0, spot.y * 0.01)
	for ally in [false, true]:
		var side: Color = main.ALLY_COLOR if ally else main.ENEMY_COLOR
		for on in [false, true]:
			_clear()
			through = on
			_set.add_child(tide(c, side, hue))
			_set.add_child(planted(c, "bitten", 0.0, side))
			figure("Rook", c + Vector3(-0.75, 0, 0.35), main.ALLY_COLOR)
			figure("Bastion", c + Vector3(0.75, 0, 0.3), main.ENEMY_COLOR)
			figure("Cairn", c + Vector3(0.0, 0, 1.0), main.ALLY_COLOR)
			kedge(c + Vector3(-2.0, 0, 0.2), false, side)
			figure("Quill", c + Vector3(1.9, 0, -0.2), main.ENEMY_COLOR)
			await _snap("hidden-%s-%s" % ["ally" if ally else "enemy", "through" if on else "plain"])
	_finish()


func _cost(rounds: int) -> void:
	var spot: Vector2 = main._shot_look
	var c := Vector3(spot.x * 0.01, 0, spot.y * 0.01)
	var rid: RID = main.get_viewport().get_viewport_rid()
	RenderingServer.viewport_set_measure_render_time(rid, true)
	_clear()
	through = false
	var pieces := {"nothing": [], "tide": [tide(c, main.ENEMY_COLOR, hue)], "hold": [holding(c, main.ENEMY_COLOR)], "anchor": [planted(c, "bitten", 0.0, main.ENEMY_COLOR)]}
	through = true
	pieces["anchor through"] = [planted(c, "bitten", 0.0, main.ENEMY_COLOR)]
	pieces["all"] = pieces["tide"] + pieces["hold"] + pieces["anchor through"]
	for k in 3:
		var part := planted(c, "bitten", 0.0, main.ENEMY_COLOR)
		for i in 3:
			part.get_child(i).visible = i == k
		pieces[["iron", "ring", "pennant"][k]] = [part]
	for how in ["no shadow", "coarse", "coarse, no shadow"]:
		var part := planted(c, "bitten", 0.0, main.ENEMY_COLOR)
		part.get_child(0).visible = false
		part.get_child(2).visible = false
		var ring: MeshInstance3D = part.get_child(1)
		if how.contains("no shadow"):
			ring.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		if how.contains("coarse"):
			ring.mesh.rings = 48
			ring.mesh.ring_segments = 4
		pieces["ring, " + how] = [part]
	for k in pieces:
		for n in pieces[k]:
			if n.get_parent() == null:
				_set.add_child(n)
	var each := {}
	for k in pieces:
		each[k] = PackedFloat32Array()
	for r in rounds:
		var of := []
		for k in pieces:
			for n in _set.get_children():
				n.visible = n in pieces[k]
			for f in 5:
				await get_tree().process_frame       # the measure is a few frames late
			var sum := 0.0
			for f in 10:
				await get_tree().process_frame
				sum += RenderingServer.viewport_get_measured_render_time_gpu(rid) / 10.0
			of.append(sum)
		for i in of.size():
			each[pieces.keys()[i]].append(of[i] - (0.0 if i == 0 else of[0]))
	for k in each:
		var v: PackedFloat32Array = each[k]
		v.sort()
		var n := v.size()
		print("MFTR kedge lab cost %-23s %s%.2f ms (middle half %.2f to %.2f)" % [k, "" if k == "nothing" else "+", v[n / 2], v[n / 4], v[n * 3 / 4]])
	main.get_tree().quit()


## Everybody in black on white, from the game's camera, one row a yaw.
func _outline() -> void:
	var spot: Vector2 = main._shot_look
	var c := Vector3(spot.x * 0.01, 0, spot.y * 0.01)
	_clear()
	var white := MeshInstance3D.new()
	var plane := PlaneMesh.new()
	plane.size = Vector2(80, 80)
	white.mesh = plane
	white.material_override = main._unshaded(Color.WHITE)
	white.position = c + Vector3(0, 0.3, 0)
	_set.add_child(white)
	var black: Material = main._unshaded(Color.BLACK)
	var row := 0
	for yaw in [0.6, -1.4, 3.4]:
		var x := -8.0
		for f in [["Kedge Armed", "idle", true], ["Kedge Armed", "run", true], ["Kedge Armed", "yoke", true], ["Kedge Bare", "idle", false], ["Kedge Bare", "run", false], ["bitten"], ["sunk"], ["Rook", "idle", false], ["Bastion", "idle", false]]:
			var at := c + Vector3(x, 0, (row - 1) * 4.2)
			if f.size() == 1:
				var a := planted(at, f[0], [0.0, 0.5, -0.5][row] if f[0] == "bitten" else yaw)
				a.position.y = 0.3
				_set.add_child(a)
			else:
				var b := figure(f[0], at, main.ENEMY_COLOR, f[1], yaw, f[2])
				b.position.y = 1.15
			x += 2.3
		row += 1
	await _snap("outline-colors")
	for n in _set.find_children("*", "MeshInstance3D", true, false):
		if n != white:
			n.material_override = black
			n.material_overlay = null
			for k in n.get_surface_override_material_count():
				n.set_surface_override_material(k, black)
			var top: Node = n.get_parent()
			if n.mesh is TorusMesh and top != null:
				n.visible = false                 # the ring at the feet
	await _snap("outline")
	_finish()
