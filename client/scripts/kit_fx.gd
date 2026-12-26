extends Node3D
## The kits' state in the world (25): doubles rising, bursting and trading places, a guard's bell
## around whoever holds one and its answer, a weapon grown by a form, the rings Rook leaves on
## people, and the circle that closes on his feet at the beat. `main.gd` makes one, calls `tick`
## every frame after the bodies are placed, and passes it the kit's notices.
##
## What an enemy must not be told never gets here: the server sends a double as the champion it
## looks like (25 §4.7). Only our own side's doubles say what they are.

const MatchClock := preload("res://scripts/match_clock.gd")
const KitHud := preload("res://scripts/kit_hud.gd")
const KitFire := preload("res://scripts/kit_fire.gd")
const BellToll := preload("res://scripts/bell_toll.gd")
const KitIcons := preload("res://scripts/kit_icons.gd")
const BRONZE := Color(1.0, 0.72, 0.38)
const DOUBLE_FADE := 0.32
const GROW := 0.34

var main                                # main.gd, for bodies, effects and colors
var _last := {}                         # unit id -> [position, champion, seen this frame]
var _blinks := {}                       # unit id -> when it last blinked (s)
var _beat: MeshInstance3D
var _bell_mesh: ArrayMesh
var _acted := -9.0                      # when we last showed ourselves in our own cloud (s)
var _cloak := 0.0                       # 0..1, eased toward unseen or not
var _shown := 0.0                       # the flash when we're seen again, 1 down to 0
var _was_unseen := false
var _cloth: ShaderMaterial              # laid over our body while nobody sees it


func _now() -> float:
	return MatchClock.ms() / 1000.0


func tick(delta: float) -> void:
	for id in _last:
		_last[id][2] = false
	if main.own_body != null and main.own_body.visible:
		_unit(main.client.own_unit_id(), main.own_body, main.own_status, _own_view(), delta)
	for id in main.remote_info:
		if main.remote_bodies.has(id):
			var u: Dictionary = main.remote_info[id]
			if u.champion != "":
				_unit(id, main.remote_bodies[id], u, u, delta)
	for id in _last.keys():
		if not _last[id][2] and _now() - _last[id][3] > 1.0:
			_last.erase(id)
	_show_beat()


## Whether the enemy can't see our champion: a kit's stealth, or our own cloud (`inside`) unless
## we've just acted from it (`veil::REVEAL`).
func unseen(inside: bool) -> bool:
	var s: Dictionary = main.own_status
	if s.get("dead", false):
		return false
	if String(s.get("anim_action", "")) in ["attack", "cast"] and String(s.get("anim_phase", "")) == "windup":
		_acted = _now()
	return float(s.get("stealth", 0.0)) > 0.0 or (inside and _now() - _acted > 0.75)


## Our own body while it's unseen: a dark, violet-edged outline of itself. The screen's edge glows
## the same, and the moment we can be seen again it flares and is gone.
func draw_edges(on: bool, dt: float) -> void:
	if _was_unseen and not on:
		_shown = 1.0
	_was_unseen = on
	_cloak = move_toward(_cloak, 1.0 if on else 0.0, dt * (6.0 if on else 9.0))
	_shown = move_toward(_shown, 0.0, dt * 2.6)
	if _cloak > 0.0:
		main._draw_edge(Color(0.50, 0.26, 1.0, (0.34 + 0.06 * sin(_now() * 3.0)) * _cloak))
	if _shown > 0.0:
		main._draw_edge(Color(1.0, 0.93, 0.80, 0.40 * _shown))
	var body = main.own_body
	if body == null or not body.has_meta("rig"):
		return
	var mesh = body.get_meta("rig").model.get_node_or_null("Skeleton/Mesh")
	if mesh == null:
		return
	if _cloak > 0.0:
		if _cloth == null:
			_cloth = ShaderMaterial.new()
			_cloth.shader = load("res://shaders/kit_ghost.gdshader")
			_cloth.set_shader_parameter("tint", Color(0.42, 0.22, 1.0))
			_cloth.set_shader_parameter("flow", 0.5)
		_cloth.set_shader_parameter("body", 0.75 * _cloak)
		_cloth.set_shader_parameter("rim", 1.5 * _cloak)
		mesh.material_overlay = _cloth
	elif mesh.material_overlay == _cloth:
		mesh.material_overlay = null


## Our own champion's kit, as remote units have theirs.
func _own_view() -> Dictionary:
	var s: Dictionary = main.own_status
	return {"guarding": float(s.get("guard", 0.0)) > 0.0, "formed": float(s.get("form", 0.0)) > 0.0, "rings": s.get("rings", 0), "doomed": float(s.get("doomed", 0.0)) > 0.0}


func _unit(id: int, body: Node3D, info: Dictionary, view: Dictionary, delta: float) -> void:
	var champ := KitFire.whose(info)
	var double: bool = info.get("summon", "") == "effigy"
	if double and not body.has_meta("double"):
		body.set_meta("double", true)
		_tint_double(body)
		# (Those of a ring arrive with their own effect.)
		if _now() - float(_blinks.get(id, -9.0)) > 0.5:
			main._vfx_play(champ, main.client.action_of(champ, "effigy"), "rise", body.global_position)
	_last[id] = [body.global_position, champ, true, _now()]
	_show_bell(body, view.get("guarding", false), champ, delta)
	_show_rings(body, int(view.get("rings", 0)))
	_show_doom(body, view.get("doomed", false))
	_grow_weapon(body, view.get("formed", false), delta)


## A kit's notice (`MatchClient.take_notices`); true if it was one.
func notice(n: Dictionary) -> bool:
	match String(n.kind):
		"faded":
			var l = _last.get(int(n.unit))
			if l != null and n.get("summon", "") == "effigy":
				main._vfx_play(l[1], main.client.action_of(l[1], "effigy"), "expire", l[0])  # its burst is an area, drawn as one
			return true
		"blocked":
			var body = main._body_of(int(n.unit))
			if body != null and main._models_shown(body):
				# Its guard's answer, whatever slot the guard is on.
				var guard: String = main.client.action_of(_champion_of(int(n.unit)), "guard")
				if guard != "":
					body.get_meta("rig").animator.pulse("qwer".find(guard[0]), 1)
			return true
		"traded":
			# Told to our own side only.
			for id in [int(n.unit), int(n.with)]:
				var l = _last.get(id)
				if l != null:
					main._vfx_play(l[1], main.client.action_of(l[1], "trade"), "swap", l[0])
			return true
		"blinked":
			var champ := _champion_of(int(n.unit))
			_blinks[int(n.unit)] = _now()
			if champ == "" or main.client.action_info(champ, "r").get("shape", "") != "effigy":
				return false
			# Into a double's place: a trade, which has its own effect ("traded").
			for id in _last:
				if String(main.remote_info.get(id, {}).get("summon", "")) == "effigy" and _last[id][0].distance_to(main._to_world(n.to)) < 1.2:
					return true
			# One of a ring of doubles, or the one who isn't: from here nobody can tell.
			main._vfx_play(champ, "r", "rise", main._to_world(n.to))
			main._vfx_play(champ, "r", "start", main._to_world(n.from), Vector3.ZERO, 0.0, "ring%d_%d" % [roundi(n.from.x), roundi(n.from.y)])
			return true
	return false


## A passive's blow landed: from the dark, or with every ring spent at once.
func hit(c: Dictionary) -> void:
	if not c.get("passive", false):
		return
	var champ := _champion_of(int(c.source))
	var p = main._unit_world_pos(int(c.target))
	var body = main._body_of(int(c.target))
	if body != null and p != null and body.has_meta("rung") and _now() - float(body.get_meta("rung")[1]) < 0.5:
		# The rings they carried, all at once.
		var from = main._unit_world_pos(int(c.source))
		var toll := BellToll.new()
		add_child(toll)
		toll.strike(body, body.get_meta("rung")[0], from if from != null else p, main.vfx)
		body.remove_meta("rung")
		# The blow's own number, already up over their head, moves out from behind the bell.
		for f in main.floaters:
			if f.age < 0.3 and (f.pos as Vector3).distance_to(p) < 0.8:
				f["aside"] = -1.2
		body.set_meta("belled", MatchClock.ms() + int((BellToll.HOLD + BellToll.GO) * 1000.0))
	if champ != "" and p != null:
		main._vfx_play(champ, "passive", "impact", Vector3(p.x, 1.0, p.z), Vector3.ZERO, 0.0, "pas%d_%d" % [c.source, c.target])


func _champion_of(id: int) -> String:
	if id == main.client.own_unit_id():
		return KitFire.whose(main.own_status)
	if main.remote_info.has(id):
		return KitFire.whose(main.remote_info[id])
	return _last[id][1] if _last.has(id) else ""


## Our side sees through its own doubles, a little.
func _tint_double(body: Node3D) -> void:
	var stack: Array = [body]
	while not stack.is_empty():
		var n: Node = stack.pop_back()
		if n is GeometryInstance3D:
			(n as GeometryInstance3D).transparency = DOUBLE_FADE
		stack.append_array(n.get_children())


## A guard: a bell round whoever holds it, seen at its outline and its bands (guard.gdshader).
func _show_bell(body: Node3D, on: bool, champion: String, delta: float) -> void:
	var bell: MeshInstance3D = body.get_node_or_null("GuardBell")
	if bell == null:
		if not on:
			return
		bell = MeshInstance3D.new()
		bell.name = "GuardBell"
		bell.mesh = _bell()
		bell.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		var m := ShaderMaterial.new()
		m.shader = load("res://shaders/guard.gdshader")
		m.set_shader_parameter("color", Color(0.72, 0.40, 0.14).lerp(main.CHAMPION_COLORS.get(champion, BRONZE), 0.12))
		bell.material_override = m
		bell.set_meta("up", 0.0)
		body.add_child(bell)
	var a := move_toward(float(bell.get_meta("up")), 1.0 if on else 0.0, delta * (9.0 if on else 5.0))
	bell.set_meta("up", a)
	bell.visible = a > 0.01
	if not bell.visible:
		return
	(bell.material_override as ShaderMaterial).set_shader_parameter("strength", a)
	bell.position = Vector3(0, -body.global_position.y, 0)
	bell.scale = Vector3.ONE * (1.0 + 0.25 * (1.0 - a))
	bell.rotation = Vector3(0.05 * sin(_now() * 5.0), 0, 0.05 * cos(_now() * 4.0))


## The bell's outline turned round; alpha marks its cast bands.
func _bell() -> ArrayMesh:
	if _bell_mesh != null:
		return _bell_mesh
	var profile := [[0.0, 2.62, 0.0], [0.24, 2.58, 0.0], [0.42, 2.44, 0.0], [0.52, 2.2, 0.0], [0.545, 2.1, 0.0], [0.565, 2.06, 1.0], [0.575, 1.98, 1.0], [0.575, 1.94, 0.0],
		[0.64, 1.45, 0.0], [0.72, 1.0, 0.0], [0.80, 0.72, 0.0], [0.86, 0.60, 0.6], [0.90, 0.50, 1.0], [0.91, 0.42, 1.0]]
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	const SIDES := 32
	for i in profile.size() - 1:
		for s in SIDES:
			var q := []
			for c in [[i, s], [i + 1, s], [i + 1, s + 1], [i, s + 1]]:
				var ring: Array = profile[c[0]]
				var ang: float = TAU * (c[1] % SIDES) / SIDES
				q.append([Vector3(cos(ang) * ring[0], ring[1], sin(ang) * ring[0]), Color(1, 1, 1, ring[2])])
			for j in [0, 1, 2, 0, 2, 3]:
				st.set_color(q[j][1])
				st.add_vertex(q[j][0])
	st.index()
	st.generate_normals()
	_bell_mesh = st.commit()
	return _bell_mesh


## The metal of his bell. (They were flat orange light, and looked like the ring of gold that says
## something is about to hold you.)
static var _hoop_mat: StandardMaterial3D

static func _bronze() -> StandardMaterial3D:
	if _hoop_mat == null:
		_hoop_mat = StandardMaterial3D.new()
		_hoop_mat.albedo_color = Color(0.62, 0.32, 0.12)
		_hoop_mat.metallic = 0.35
		_hoop_mat.roughness = 0.35
		_hoop_mat.emission_enabled = true
		_hoop_mat.emission = Color(0.13, 0.055, 0.015)
	return _hoop_mat


## Rook's rings on somebody: up to three thin hoops hanging round them, one above the other.
func _show_rings(body: Node3D, count: int) -> void:
	if count > 0:
		body.set_meta("rung", [count, _now()])  # (for `hit`: the blow that spends them comes after)
	var hoops: Node3D = body.get_node_or_null("Hoops")
	if hoops == null:
		if count == 0:
			return
		hoops = Node3D.new()
		hoops.name = "Hoops"
		for i in 3:
			var hoop := MeshInstance3D.new()
			var torus := TorusMesh.new()
			torus.inner_radius = 0.46 + 0.05 * i
			torus.outer_radius = torus.inner_radius + 0.055
			torus.rings = 32
			torus.ring_segments = 5
			hoop.mesh = torus
			hoop.material_override = _bronze()
			hoops.add_child(hoop)
		body.add_child(hoops)
	var foot := -body.global_position.y
	for i in 3:
		var hoop: Node3D = hoops.get_child(i)
		hoop.visible = i < count
		hoop.position = Vector3(0, foot + 0.45 + 0.42 * i, 0)
		hoop.rotation = Vector3(0.10 * sin(_now() * 6.0 + i * 2.1), 0, 0.10 * cos(_now() * 6.0 + i * 2.1))


## Marked by Curtain Call: a skull hangs over them on its string. Die now, and get up for her.
func _show_doom(body: Node3D, on: bool) -> void:
	var mark: Node3D = body.get_node_or_null("Doom")
	if mark == null:
		if not on:
			return
		mark = Node3D.new()
		mark.name = "Doom"
		var face := Sprite3D.new()
		var img := Image.new()
		img.load_svg_from_string('<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">' + KitIcons.GLYPHS["marrow.q"].replace("#fff", "#ff8ad2").replace("#000", "#2a0618") + "</svg>", 2.0)
		face.texture = ImageTexture.create_from_image(img)
		face.pixel_size = 0.0050
		face.billboard = BaseMaterial3D.BILLBOARD_ENABLED
		face.no_depth_test = true
		mark.add_child(face)
		body.add_child(mark)
	mark.visible = on
	mark.position = Vector3(0, 2.75 - body.global_position.y + 0.06 * sin(_now() * 3.0), 0)
	mark.rotation.z = 0.18 * sin(_now() * 2.1)


## A form's weapon: the hand that holds it grows with it, after the clips have posed it.
func _grow_weapon(body: Node3D, on: bool, delta: float) -> void:
	var g := move_toward(float(body.get_meta("grown", 0.0)), 1.0 if on else 0.0, delta * 5.0)
	if g == float(body.get_meta("grown", 0.0)):
		return
	body.set_meta("grown", g)
	if not body.has_meta("rig"):
		return
	var skel: Skeleton3D = body.get_meta("rig").skeleton
	var grow = skel.get_node_or_null("GrowBone")
	if grow == null:
		grow = GrowBone.new()
		grow.name = "GrowBone"
		skel.add_child(grow)
	grow.amount = 1.0 + GROW * g


class GrowBone extends SkeletonModifier3D:
	var amount := 1.0

	func _process_modification() -> void:
		var skel := get_skeleton()
		if skel == null or amount == 1.0:
			return
		var i := skel.find_bone("hand_r")
		if i >= 0:
			skel.set_bone_pose_scale(i, Vector3.ONE * amount)


## The beat, where the player is looking: a circle closing on our champion's feet that turns gold
## and stays there while it's time to strike.
func _show_beat() -> void:
	var beat := {}
	for b in main.own_status.get("beats", []):
		if not b.is_empty() and float(b.to) > 0.0:
			beat = b
	if beat.is_empty() or main.own_body == null:
		if _beat != null:
			_beat.visible = false
		return
	if _beat == null:
		_beat = MeshInstance3D.new()
		var torus := TorusMesh.new()
		torus.inner_radius = 0.93
		torus.outer_radius = 1.0
		torus.rings = 48
		torus.ring_segments = 4
		_beat.mesh = torus
		_beat.material_override = main._unshaded(Color.WHITE, 0.9)
		add_child(_beat)
	_beat.visible = true
	var p: Vector3 = main.own_body.global_position
	var early := clampf(float(beat.from) / 0.6, 0.0, 1.0)
	var on: bool = float(beat.from) <= 0.0
	var r := 0.85 + 1.5 * early
	_beat.global_position = Vector3(p.x, 0.06, p.z)
	_beat.scale = Vector3(r, 1.0, r)
	(_beat.material_override as StandardMaterial3D).albedo_color = Color(1.0, 0.82, 0.3, 1.0) if on else Color(1.0, 0.95, 0.9, 0.75 - 0.4 * early)
