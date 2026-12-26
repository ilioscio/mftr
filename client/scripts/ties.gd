extends Node3D
## Threads between two ends, and what's seen of them (docs/design/new-champion-troth.md): who is
## tied to whom, which thread is about to haul, and the moment one snaps.
##
## Whoever owns a thread calls `show_tie` for it every frame. One that isn't shown any more is
## coiled up quietly; `snap` breaks it instead.

const HIP := 0.8                      # where a thread holds a body (m)
const CHEST := 1.5                    # where one between friends does
const APART := 0.22                   # those two also keep this far to either side (m)
const WIDE := 0.24
const OURS := Color(0.16, 0.78, 0.74)
const THEIRS := Color(0.95, 0.24, 0.17)
const MARKS := 4                      # beads on a loop, 1 to this: as many on both of a pair
const SNAP_S := 0.42
const REACH := 9.0                  # a thread snaps at this length (m)
const THROW_S := 0.12                 # a new one runs across in this long

var _ties := {}                       # key -> its parts
var _webs := {}
var _snaps := []                      # the halves of broken ones, whipping back
static var _strip: ArrayMesh
static var _quad: PlaneMesh
static var _shaders := {}


## `a` and `b` on the ground. `about`: {friend, nail (b is a point, not a body), haul (0..1, the
## pull's warning), left (s), ours (our side's), cut (`b` is only the way it goes: nobody's seen
## there)}.
func show_tie(key, a: Vector3, b: Vector3, about := {}) -> void:
	if not _ties.has(key):
		_ties[key] = {"age": 0.0, "rope": _ribbon(), "loops": [_loop(), _loop()], "fade": 1.0, "spindle": _spindle(about.get("nail", false)), "mark": _free_mark()}
	var t: Dictionary = _ties[key]
	t.a = a
	t.b = b
	t.about = about
	t.seen = true


## The Banns: a knot on the ground, the ring nobody tied to it can leave, and a cord along the
## ground to each of `people`. There's no pair to find here: whoever stands in white is in it.
func show_web(key, at: Vector3, radius: float, people: Array, haul := 0.0, ours := true) -> void:
	if not _webs.has(key):
		var w := {"age": 0.0, "fade": 1.0, "knot": _loop(), "ring": _loop(), "ropes": {}, "feet": {}}
		_webs[key] = w
		_paint(w.knot, {"knot": 1.0})
		w.ring.scale = Vector3.ONE * (radius + 0.3)
		for p in [["size", radius + 0.3], ["radius", radius], ["width", 0.2]]:
			_paint(w.ring, {p[0]: p[1]})
		for p in [["size", 1.4], ["radius", 0.55], ["width", 0.22]]:
			_paint(w.knot, {p[0]: p[1]})
		w.knot.scale = Vector3.ONE * 1.4
		w.side = _side(ours, 0.9)
		for m in [w.knot, w.ring]:
			_paint(m, {"side_color": w.side})
	var web: Dictionary = _webs[key]
	web.at = Vector3(at.x, 0.05, at.z)
	web.people = people
	web.haul = haul
	web.seen = true


func _draw_web(w: Dictionary) -> void:
	var out := clampf(w.age / 0.5, 0.0, 1.0)     # the threads arrive half a second after the knot
	w.knot.position = w.at + Vector3(0, 0.03, 0)
	w.ring.position = w.at
	_paint(w.ring, {"turns": out, "strength": w.fade})
	_paint(w.knot, {"strength": w.fade})
	for i in w.ropes:                     # (one who got away)
		w.ropes[i].visible = i < w.people.size()
		w.feet[i].visible = false
	var taut := smoothstep(0.0, 0.25, w.haul)
	for i in w.people.size():
		if not w.ropes.has(i):
			w.ropes[i] = _ribbon()
			w.feet[i] = _loop()
		var p := Vector3(w.people[i].x, 0.05, w.people[i].z)
		_place(w.ropes[i], w.at, p, {"sag": 0.0, "lying": 1.0, "taut": taut, "run": w.haul * 3.2, "width": WIDE * 0.8, "shown": Vector2(0.0, maxf(out, 0.02)), "strength": w.fade, "side_color": Color(w.side, 0.3), "beat": 0.0})
		w.feet[i].position = p
		w.feet[i].visible = out >= 1.0
		_paint(w.feet[i], {"radius": 0.62, "width": 0.18, "taut": 1.0, "strength": w.fade, "side_color": w.side, "beat": 0.0})


func snap(key) -> void:
	if not _ties.has(key):
		return
	var t: Dictionary = _ties[key]
	burst(_hold(t, 0), _hold(t, 1), t.about.get("friend", false), t.about.get("ours", true))
	_free(t)
	_ties.erase(key)


## A thread from `a` to `b` breaks in the middle: the halves whip back, the loops at both ends burst.
func burst(a: Vector3, b: Vector3, friend := false, ours := true) -> void:
	for i in 2:
		var foot := _loop()
		var at := a if i == 0 else b
		foot.position = Vector3(at.x, 0.05, at.z)
		_snaps.append({"mesh": _ribbon(), "foot": foot, "side": i, "age": 0.0, "a": a, "b": b, "friend": friend, "ours": ours})


func tick(delta: float) -> void:
	for key in _ties.keys():
		var t: Dictionary = _ties[key]
		t.age += delta
		t.fade = 1.0 if t.seen else t.fade - delta / 0.25
		if t.fade <= 0.0:
			_free(t)
			_ties.erase(key)
			continue
		_draw(t)
		t.seen = false
	for key in _webs.keys():
		var w: Dictionary = _webs[key]
		w.age += delta
		w.fade = 1.0 if w.seen else w.fade - delta / 0.25
		w.seen = false
		if w.fade > 0.0:
			_draw_web(w)
			continue
		for n in [w.knot, w.ring] + w.ropes.values() + w.feet.values():
			n.queue_free()
		_webs.erase(key)
	for s in _snaps:
		s.age += delta
		var k := clampf(s.age / SNAP_S, 0.0, 1.0)
		var back := 0.5 * (1.0 - k * k)
		_place(s.mesh, s.a, s.b, {"sag": 0.5 * k, "taut": 1.0 - k, "friend": 1.0 if s.friend else 0.0,
			"shown": Vector2(0.0, back) if s.side == 0 else Vector2(1.0 - back, 1.0), "curl": 0.55 * (1.0 - k),
			"width": WIDE, "strength": 1.0 - k * k * k, "side_color": _side(s.ours, 0.3)})
		# The loop round their feet bursts open.
		s.foot.scale = Vector3.ONE * 1.8
		for p in [["size", 1.8], ["radius", lerpf(0.5, 1.6, 1.0 - (1.0 - k) * (1.0 - k))], ["width", 0.26 * (1.0 - k) + 0.04], ["taut", 1.0], ["strength", 1.0 - k * k], ["side_color", _side(s.ours, 0.9)]]:
			_paint(s.foot, {p[0]: p[1]})
		if k >= 1.0:
			s.mesh.queue_free()
			s.foot.queue_free()
	_snaps = _snaps.filter(func(s): return s.age < SNAP_S)


func _hold(t: Dictionary, end: int) -> Vector3:
	var p: Vector3 = t.a if end == 0 else t.b
	if end == 1 and t.about.get("nail", false):
		return Vector3(p.x, 0.06, p.z)
	# A braid between friends runs higher and to one side, so a thread to an enemy beside it stays
	# another thing.
	var friend: bool = t.about.get("friend", false)
	var on := Vector3(t.b.x - t.a.x, 0.0, t.b.z - t.a.z).normalized()
	var aside := Vector3(on.z, 0.0, -on.x)
	if aside.z > 0.0:
		aside = -aside
	return Vector3(p.x, CHEST if friend else HIP, p.z) + aside * (APART if friend else -APART)


func _draw(t: Dictionary) -> void:
	var haul: float = t.about.get("haul", 0.0)
	var taut := smoothstep(0.0, 0.25, haul)
	var a := _hold(t, 0)
	var b := _hold(t, 1)
	var far := a.distance_to(b)
	var nailed: bool = t.about.get("nail", false)
	if nailed:
		t.spindle.position = Vector3(b.x, 0.0, b.z)
	# One near its length pulls straight by itself: it's about to snap.
	var slack := clampf(1.0 - far / REACH, 0.0, 1.0) * (1.0 - taut)
	_place(t.rope, a, b, {"sag": 0.0 if nailed else minf(0.9 * slack + 0.05, 0.8), "taut": taut, "friend": 1.0 if t.about.get("friend", false) else 0.0,
		"shown": Vector2(0.0, clampf(t.age / THROW_S, 0.02, 1.0)), "curl": 0.0, "run": haul * 3.2,
		"width": WIDE * (1.5 if t.about.get("friend", false) else 1.0), "strength": t.fade, "side_color": _side(t.about.get("ours", true), 0.3), "beat": float(t.mark) / MARKS})
	for i in 2:
		var loop: MeshInstance3D = t.loops[i]
		var at: Vector3 = t.a if i == 0 else t.b
		loop.position = Vector3(at.x, 0.05, at.z)
		loop.visible = i == 0 or t.age > THROW_S and not t.about.get("cut", false)
		var nail: bool = i == 1 and nailed
		var friend: bool = t.about.get("friend", false)
		# Somebody in both kinds has the friend's loop inside the other.
		_paint(loop, {"radius": 0.28 if nail else (0.46 if friend else lerpf(0.76, 0.62, taut)), "width": 0.2 if nail else (0.13 if friend else 0.17),
			"taut": taut, "strength": t.fade, "side_color": _side(t.about.get("ours", true), 0.9),
			"beat": float(t.mark) / MARKS, "marks": 0.0 if nail or nailed else float(t.mark + 1)})


func _place(mesh: MeshInstance3D, a: Vector3, b: Vector3, p: Dictionary) -> void:
	p.from_at = a
	p.to_at = b
	_paint(mesh, p)
	mesh.custom_aabb = AABB(a, Vector3.ZERO).expand(b).grow(1.2)


## Both passes of a part: in the open, and faintly over bodies.
func _paint(mesh: MeshInstance3D, p: Dictionary) -> void:
	var was: Dictionary = mesh.get_meta("painted")
	var m: ShaderMaterial = mesh.material_override
	var over: ShaderMaterial = m.next_pass
	for k in p:
		var v = p[k]
		# (Most stay as they were, and telling the renderer is what costs.)
		if was.get(k) == v:
			continue
		was[k] = v
		m.set_shader_parameter(k, v)
		over.set_shader_parameter(k, v)


static func _side(ours: bool, much: float) -> Color:
	return Color(OURS if ours else THEIRS, much)


## The mark fewest of the threads out there have.
func _free_mark() -> int:
	var used := []
	used.resize(MARKS)
	used.fill(0)
	for t in _ties.values():
		used[t.mark] += 1
	return used.find(used.min())


func _free(t: Dictionary) -> void:
	t.rope.queue_free()
	t.spindle.queue_free()
	for l in t.loops:
		l.queue_free()


func _ribbon() -> MeshInstance3D:
	if _strip == null:
		_strip = ArrayMesh.new()
		var v := PackedVector3Array()
		var uv := PackedVector2Array()
		var idx := PackedInt32Array()
		for i in 33:
			for j in 2:
				v.append(Vector3(i / 32.0, j, 0.0))
				uv.append(Vector2(i / 32.0, j))
			if i < 32:
				var n := i * 2
				idx.append_array([n, n + 1, n + 2, n + 1, n + 3, n + 2])
		var arr := []
		arr.resize(Mesh.ARRAY_MAX)
		arr[Mesh.ARRAY_VERTEX] = v
		arr[Mesh.ARRAY_TEX_UV] = uv
		arr[Mesh.ARRAY_INDEX] = idx
		_strip.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arr)
	return _make(_strip, "tie", 4)


## Her spindle, standing where it went in: a dark shaft, a bone whorl and the thread wound on it.
func _spindle(stands: bool) -> Node3D:
	var n := Node3D.new()
	add_child(n)
	if not stands:
		return n
	for part in [[0.02, 0.05, 1.05, 0.5, Color(0.20, 0.12, 0.08)], [0.10, 0.17, 0.36, 0.72, Color(0.03, 0.03, 0.035)], [0.24, 0.24, 0.07, 0.5, Color(0.90, 0.86, 0.76)]]:
		var c := CylinderMesh.new()
		c.bottom_radius = part[0]
		c.top_radius = part[1]
		c.height = part[2]
		c.radial_segments = 8
		c.rings = 1
		var m := StandardMaterial3D.new()
		m.albedo_color = part[4]
		var mi := MeshInstance3D.new()
		mi.mesh = c
		mi.material_override = m
		mi.position.y = part[3]
		n.add_child(mi)
	n.rotation = Vector3(0.22, 0.0, 0.16)
	return n


func _loop() -> MeshInstance3D:
	if _quad == null:
		_quad = PlaneMesh.new()
		_quad.size = Vector2(2.0, 2.0)
	return _make(_quad, "tie_loop", 1)


func _make(mesh: Mesh, shader: String, order: int) -> MeshInstance3D:
	for s in [shader, shader + "_over"]:
		if not _shaders.has(s):
			_shaders[s] = load("res://shaders/%s.gdshader" % s)
	var n := MeshInstance3D.new()
	n.mesh = mesh
	var m := ShaderMaterial.new()
	m.shader = _shaders[shader]
	m.render_priority = order
	var over := ShaderMaterial.new()
	over.shader = _shaders[shader + "_over"]
	over.render_priority = order
	m.next_pass = over
	n.material_override = m
	n.set_meta("painted", {})
	n.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(n)
	return n
