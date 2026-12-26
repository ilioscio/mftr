extends Node
## What could sink Kedge, looked at before she has a model (docs/design/new-champion-kedge.md):
## `--kedge-lab MODE,FROM,SHOTS[,HUE] --champion-file ARMED --champion-file BARE --shot OUT_DIR`.
## The two files are a rough blockout of her, carrying and bare-handed; the anchor is built here.
##   fight    from FROM seconds on, puts her in the thick of a real fight, her anchor planted beside
##            her or in her hands, the tide round it running in, then out, for either side in turn
##   lone     the same with nothing but the planted anchor, somewhere on the screen, not in its middle:
##            does a stranger find it?
##   river    the same at rest in the river, with Bastion and Quill beside her
##   hidden   the anchor behind three to five big bodies, drawn through them and not
##   cost     what each piece costs the graphics card (ms), switched on and off in turn for SHOTS
##            rounds within one run: two runs differ by more than any of them costs
##   outline  every pose at the game's height, black on white: told apart by shape alone?

const KedgeFx := preload("res://scripts/kedge_fx.gd")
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
	if mode in ["fight", "lone"]:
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


func planted(at: Vector3, how := "bitten", yaw := 0.0, side = null) -> Node3D:
	return KedgeFx.planted(at, how, yaw, side, through)


func tide(at: Vector3, side: Color, hue_deg: float) -> MeshInstance3D:
	var q := KedgeFx.tide(at, side, main.vfx.snowy, hue_deg)
	KedgeFx.size(q, 800.0)
	_tide = q.material_override
	return q


func holding(at: Vector3, side: Color) -> MeshInstance3D:
	var q := KedgeFx.holding(at, side, main.vfx.snowy)
	KedgeFx.size(q, 350.0)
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
		var y := KedgeFx.anchor()
		y.rotation = Vector3(deg_to_rad(90), 0, deg_to_rad(90))
		y.position = Vector3(1.05, 0.34, -0.2)
		back.add_child(y)
	elif armed:
		var hold := BoneAttachment3D.new()
		hold.bone_name = "prop_r"
		rig.skeleton.add_child(hold)
		var a := KedgeFx.anchor()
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
	main.terrain_fx.kedge._anchors.erase(-1)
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
		var armed := false
		if mode == "fight":
			_set.add_child(tide(mid, side, hue))
		if mode == "lone":
			_set.add_child(planted(mid, "bitten", 0.0, side))
		elif armed:
			kedge(mid, true, side, "yoke")
		else:
			_set.add_child(planted(mid, "bitten", 0.0, side))
			_set.add_child(holding(mid, side))
			kedge(mid + Vector3(1.9, 0, 1.2), false, side)
		var off := Vector2.ZERO if mode == "fight" else Vector2([420, -520, 150, -330, 560, -60][_n % 6], [140, -90, -260, 230, -160, 60][_n % 6])
		main._shot_look = Vector2(mid.x, mid.z) * 100.0 + off
		main.terrain_fx.kedge._anchors[-1] = {"stands": true, "spot": Vector3(mid.x, 0, mid.z), "side": side, "y": 0.0, "hauled": false}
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
	pieces["mark"] = []                              # over everybody's heads, on the overlay
	pieces["all"] = pieces["tide"] + pieces["hold"] + pieces["anchor through"]
	for k in pieces:
		for n in pieces[k]:
			if n.get_parent() == null:
				_set.add_child(n)
	var each := {}
	for k in pieces:
		each[k] = PackedFloat32Array()
	for r in rounds:
		var of := {}
		var order := pieces.keys()
		order.shuffle()                              # in one order, what comes first looks dearer
		for k in order:
			for n in _set.get_children():
				n.visible = n in pieces[k]
			main.terrain_fx.kedge._anchors.erase(-1)
			if k in ["mark", "all"]:
				main.terrain_fx.kedge._anchors[-1] = {"stands": true, "spot": c, "side": main.ENEMY_COLOR, "y": 0.0, "age": 1.0, "hauled": false}
			for f in 5:
				await get_tree().process_frame       # the measure is a few frames late
			var sum := 0.0
			for f in 10:
				await get_tree().process_frame
				sum += RenderingServer.viewport_get_measured_render_time_gpu(rid) / 10.0
			of[k] = sum
		for k in of:
			each[k].append(of[k] - (0.0 if k == "nothing" else of["nothing"]))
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
