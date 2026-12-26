extends Node3D
## The map's dressing (art/props): forest on and beyond the walls, rocks at their edges, tall
## grass filling the brush and tufts along the lane, so the playable space sits in a world
## rather than on a slab. Purely visual: it never blocks, hides or reveals anything the
## simulation doesn't (walls, brush and vision come from the map's polygons).
##
## Everything is batched (one MultiMeshInstance3D per prop and stretch of map), placed from a fixed seed, and each
## instance gets its own turn, size and a slight tint. On the side nearest the camera, only low
## props stand close to the lane, so trees never hide the fight.

const U := 0.01                           # game units to meters
const OUTSIDE_U := 1700.0                 # how far the forest reaches past the map's edges
## The cliffs' height (the client extrudes walls this tall); scenery on them stands on top, and
## the land past the map is raised to it too.
const CLIFF_M := 1.4
const CHUNK_M := 26.0                     # the side of a batch's stretch of map

var _walls: Array = []
## Which walls are outcrops: boulders in the field, drawn as rock clusters (from the built cliffs).
var _outcrop := {}
var _boxes: Array = []                    # each wall's bounding box
## Wall edges that face open ground (not seams inside rock), bucketed by EDGE_CELL.
const EDGE_CELL := 600.0
const NEAR := 900.0                       # how far edge searches look (scenery cares about less)
var _edge_cells := {}                     # Vector2i -> Array of [a, b]
var _size := Vector2.ZERO
# A lane map's axis (from blue's fountain to red's), and the unit vector across it pointing
# toward the camera (screen down, +y).
var _lane_mid := Vector2.ZERO
var _across := Vector2.ZERO

var _probe_camera_side := false
## What was placed, as `_batches` (kept for the baked shade, 15 §7).
var placed := {}
var _batches := {}                        # prop id -> [Transform3D, Color]
var _rng := RandomNumberGenerator.new()
## The season (15 §9): a tint over every prop, and props swapped for their seasonal variants.
var _tint := Color.WHITE
var _substitute := {}
var _turns := {}                          # autumn: prop id -> the colors its instances lean to


## `geo` is `map_geometry()`; `materials_for(id)` returns [mesh, materials] for a prop, or null.
## The shops' alcoves (units) and how far from each the scenery keeps.
var _alcoves: Array = []
## The ground past the map's edge, where its rock stands back (`cliffs::bays`).
var _bays: Array = []
const ALCOVE_CLEAR_U := preload("res://scripts/shopkeepers.gd").ALCOVE_R_U + 250.0


func build(geo: Dictionary, materials_for: Callable, pace = null) -> void:
	for s in geo.get("shop_spots", []):
		if s.get("notch", false):
			_alcoves.append(s.center)
	_rng.seed = 1971
	var season: Dictionary = preload("res://scripts/seasons.gd").get_season(geo.get("season", "summer"))
	_tint = season.get("tint", Color.WHITE)
	_substitute = season.get("substitute", {})
	_turns = season.get("turns", {})
	var size: Vector2 = geo.size
	var walls: Array = geo.walls
	_walls = walls
	for i in (geo.get("cliffs", {}) as Dictionary).get("outcrops", PackedInt32Array()):
		_outcrop[i] = true
	_bays = (geo.get("cliffs", {}) as Dictionary).get("bays", [])
	await _index_walls(walls, size, pace)
	_size = size
	var brush: Array = geo.brush
	# The ground control map (15 §3), when there is one: nothing small stands in the river.
	var ctl = geo.get("ground")
	var wet := func(p: Vector2) -> bool:
		if not (ctl is Image):
			return false
		var x := clampi(int(p.x / 25.0), 0, ctl.get_width() - 1)
		var y := clampi(int(p.y / 25.0), 0, ctl.get_height() - 1)
		return ctl.get_pixel(x, y).b > 0.1
	var fountains: Array = geo.get("fountains", [])
	var lane_map := not fountains.is_empty()
	# Several lanes (Crossroads), or one fountain to take an axis from (Horde): whether a spot is
	# on the camera's side of the ground it borders is probed per spot, not taken from one lane's
	# axis.
	_probe_camera_side = lane_map and (geo.get("roads", []).size() > 1 or fountains.size() < 2)
	var roads: Array = geo.get("roads", [])
	if lane_map and (fountains.size() == 2 or not roads.is_empty()):
		# The axis from blue's fountain to red's, or along the first road (Horde).
		var road: PackedVector2Array = roads[0] if fountains.size() < 2 else PackedVector2Array()
		var a: Vector2 = fountains[0].center if road.is_empty() else road[0]
		var b: Vector2 = fountains[1].center if road.is_empty() else road[road.size() - 1]
		_lane_mid = (a + b) / 2.0
		var dir := (b - a).normalized()
		_across = Vector2(-dir.y, dir.x)
		if _across.y < 0.0:
			_across = -_across
	else:
		_lane_mid = size / 2.0
		_across = Vector2(0, 1)

	# Forest: a jittered grid over everything that isn't walkable ground, out past the map.
	var step := 260.0
	var margin := OUTSIDE_U if lane_map else 900.0
	var y := -margin
	while y < size.y + margin:
		if pace != null:
			await pace.rest("forest")
			pace.reach(0.1 + 0.3 * (y + margin) / (size.y + 2.0 * margin))
		var x := -margin
		while x < size.x + margin:
			var p := Vector2(x + _rng.randf_range(-110, 110), y + _rng.randf_range(-110, 110))
			var edge := _edge_distance(p, walls, size)
			if edge > 0.0:
				_forest_at(p, edge, _near_camera(p, edge), lane_map)
			x += step
		y += step
	# Outcrops (small walls on their own, in the lane) are drawn as rock clusters.
	for wi in walls.size():
		if pace != null:
			await pace.rest("edges")
		var poly: PackedVector2Array = walls[wi]
		if _outcrop.has(wi):
			var r := _bounds(poly)
			var c := r.get_center()
			var rad := maxf(r.size.x, r.size.y) / 2.0
			_add("rock_1", c, rad / 105.0)
			for k in 3:
				var a := _rng.randf_range(0.0, TAU)
				_add(["rock_2", "bush_1", "rock_1"][k], c + Vector2.from_angle(a) * rad * 0.9, rad / 190.0)
	# Boulders at the foot of the cliffs (15 §4, R06 §3): on the ground, their centers pushed into
	# the wall so they lean against its face and rise up it; never on the cliff's edge, where
	# half a rock would hang over the drop. Only along edges that face open ground.
	for wi in walls.size():
		if pace != null:
			await pace.rest("edges")
		var poly: PackedVector2Array = walls[wi]
		if _outcrop.has(wi):
			continue
		var n: int = poly.size()
		for i in n:
			var a: Vector2 = poly[i]
			var b: Vector2 = poly[(i + 1) % n]
			var len := a.distance_to(b)
			var t := _rng.randf_range(0.0, 500.0)
			while t < len:
				var q := a.lerp(b, t / len)
				t += _rng.randf_range(420.0, 900.0)
				if q.x <= 0 or q.x >= size.x or q.y <= 0 or q.y >= size.y:
					continue
				var normal := (b - a).orthogonal().normalized()
				var into := normal if _inside_wall(q + normal * 30.0) else -normal
				if _inside_wall(q - into * 30.0):
					continue  # a seam between two pieces of rock, not a cliff face
				var id: String = ["rock_4", "rock_1", "rock_4", "rock_3", "bush_1"][_rng.randi() % 5]
				var scale := _rng.randf_range(1.1, 1.6)
				var reach := 0.5 * 95.0 * scale      # half the rock's half-width (u): it leans on the face
				_add_at(id, q + into * reach, scale, 0.0)
	# The cliffs' tops along their edges: tufts of grass near the lip, a bush set back from it,
	# so the edge reads as a meadow's rim rather than a cut (each set back past its own radius).
	for wi in walls.size():
		if pace != null:
			await pace.rest("edges")
		var poly: PackedVector2Array = walls[wi]
		if _outcrop.has(wi):
			continue
		var n: int = poly.size()
		for i in n:
			var a: Vector2 = poly[i]
			var b: Vector2 = poly[(i + 1) % n]
			var len := a.distance_to(b)
			var t := _rng.randf_range(0.0, 300.0)
			while t < len:
				var q := a.lerp(b, t / len)
				t += _rng.randf_range(160.0, 380.0)
				if q.x <= 0 or q.x >= size.x or q.y <= 0 or q.y >= size.y:
					continue
				var normal := (b - a).orthogonal().normalized()
				var into := normal if _inside_wall(q + normal * 30.0) else -normal
				if _inside_wall(q - into * 30.0):
					continue
				if _rng.randf() < 0.7:
					var g := q + into * _rng.randf_range(55.0, 140.0)
					if _edge_distance(g, walls, size) > 50.0:
						_add("grass_1", g, _rng.randf_range(1.0, 1.5))
				else:
					var scale := _rng.randf_range(0.7, 1.0)
					var g := q + into * (105.0 * scale + _rng.randf_range(30.0, 90.0))
					if _edge_distance(g, walls, size) > 105.0 * scale:
						_add("bush_1", g, scale)
	# Tall grass filling the brush.
	for poly in brush:
		if pace != null:
			await pace.rest("edges")
		var r := _bounds(poly)
		var gy := r.position.y
		while gy < r.end.y:
			var gx := r.position.x
			while gx < r.end.x:
				var p := Vector2(gx + _rng.randf_range(-25, 25), gy + _rng.randf_range(-25, 25))
				if Geometry2D.is_point_in_polygon(p, poly):
					_add("grass_1", p, _rng.randf_range(1.3, 1.9))
				gx += 55.0
			gy += 55.0
	_dress_bays(size)
	# Small stones in the grass near the walls (ankle high: they never read as blocking).
	for i in int(size.x * size.y / 900000.0):
		if pace != null and i % 64 == 0:
			await pace.rest("stones")
		var p := Vector2(_rng.randf_range(0, size.x), _rng.randf_range(0, size.y))
		var e := _wall_near(p, 260.0)
		if e and not _inside_wall(p) and not wet.call(p):
			_add("stones_1", p, _rng.randf_range(0.7, 1.2))
	# Tufts scattered over the walkable grass, sparse in the middle of the lane.
	for i in int(size.x * size.y / 90000.0):
		if pace != null and i % 64 == 0:
			await pace.rest("tufts")
		var p := Vector2(_rng.randf_range(0, size.x), _rng.randf_range(0, size.y))
		if _edge_distance(p, walls, size) > 0.0 or wet.call(p):
			continue
		var from_mid := clampf(absf((p - _lane_mid).dot(_across)) / 1500.0, 0.0, 1.0) if lane_map else 1.0
		if _rng.randf() < from_mid * 0.9:
			_add("grass_1", p, _rng.randf_range(0.7, 1.2))
	if pace != null:
		pace.reach(0.6)
	await _flush(materials_for, pace)


## Trees where there's room, low props near the lane on the camera's side.
func _forest_at(p: Vector2, edge: float, near_camera: bool, lane_map: bool) -> void:
	if near_camera and edge < 520.0:
		var scale := _rng.randf_range(0.9, 1.5)
		# Set back from the edge by at least its own radius: nothing hangs over the drop.
		if _rng.randf() < 0.55 and edge > 105.0 * scale:
			_add(["bush_1", "bush_1", "rock_1", "rock_2"][_rng.randi() % 4], p, scale)
		return
	if edge < 160.0:
		return  # the cliff's edge: nothing that could hang over the drop
	if _rng.randf() < 0.9:
		var id: String = ["pine_1", "tree_1", "pine_2", "tree_1", "pine_1"][_rng.randi() % 5]
		_add(id, p, _rng.randf_range(0.85, 1.35))
	elif _rng.randf() < 0.5 and edge > 260.0:
		_add(["rock_1", "rock_2", "rock_2"][_rng.randi() % 3], p, _rng.randf_range(1.0, 1.8))


## Whether `p` (unwalkable, `edge` from walkable ground) stands between the camera and the
## ground it borders: that ground lies up-screen of it (the camera looks up the screen). The
## probe reaches 1.5 × `edge` up, so ground beyond a diagonal edge (√2 × `edge`) counts.
func _near_camera(p: Vector2, edge: float) -> bool:
	if not _probe_camera_side:
		return (p - _lane_mid).dot(_across) > 0.0
	if edge >= 520.0:
		return false
	return _edge_distance(p + Vector2(0, -(edge * 1.5 + 80.0)), _walls, _size) == 0.0


## Index the walls: bounding boxes, and their edges that face open ground (both sides of a seam
## between two traced pieces are rock) in buckets, so queries look only nearby.
func _index_walls(walls: Array, size: Vector2, pace) -> void:
	_boxes.clear()
	_edge_cells.clear()
	for poly in walls:
		_boxes.append(_bounds(poly).grow(1.0))
	for poly in walls:
		if pace != null:
			await pace.rest("wall edges")
		var n: int = poly.size()
		for i in n:
			var a: Vector2 = poly[i]
			var b: Vector2 = poly[(i + 1) % n]
			var mid := (a + b) / 2.0
			if mid.x <= 1.0 or mid.y <= 1.0 or mid.x >= size.x - 1.0 or mid.y >= size.y - 1.0:
				continue  # along the map's edge
			var normal := (b - a).orthogonal().normalized() * 20.0
			if _inside_wall(mid + normal) and _inside_wall(mid - normal):
				continue  # a seam inside rock
			_index_edge(a, b)
	for e in _bay_edges(size):
		_index_edge(e[0], e[1])


func _index_edge(a: Vector2, b: Vector2) -> void:
	var lo := Vector2i(floori(minf(a.x, b.x) / EDGE_CELL), floori(minf(a.y, b.y) / EDGE_CELL))
	var hi := Vector2i(floori(maxf(a.x, b.x) / EDGE_CELL), floori(maxf(a.y, b.y) / EDGE_CELL))
	for cy in range(lo.y, hi.y + 1):
		for cx in range(lo.x, hi.x + 1):
			var key := Vector2i(cx, cy)
			if not _edge_cells.has(key):
				_edge_cells[key] = []
			_edge_cells[key].append([a, b])


## Whether a wall edge facing open ground lies within `reach` of `p`.
func _wall_near(p: Vector2, reach: float) -> bool:
	var c := Vector2i(floori(p.x / EDGE_CELL), floori(p.y / EDGE_CELL))
	for cy in range(c.y - 1, c.y + 2):
		for cx in range(c.x - 1, c.x + 2):
			for e in _edge_cells.get(Vector2i(cx, cy), []):
				if p.distance_to(Geometry2D.get_closest_point_to_segment(p, e[0], e[1])) < reach:
					return true
	return false


func _inside_wall(p: Vector2) -> bool:
	for i in _walls.size():
		var box: Rect2 = _boxes[i]
		if box.has_point(p) and Geometry2D.is_point_in_polygon(p, _walls[i]):
			return true
	return false


## How far `p` is inside unwalkable ground (in a wall, or off the map), or 0 if it's walkable.
## Looks for open ground within NEAR; farther counts as deep inside (9999).
func _edge_distance(p: Vector2, _walls_unused: Array, size: Vector2) -> float:
	var outside := p.x < 0 or p.y < 0 or p.x > size.x or p.y > size.y
	if _in_bay(p) if outside else not _inside_wall(p):
		return 0.0
	var best := INF
	var lo := Vector2i(floori((p.x - NEAR) / EDGE_CELL), floori((p.y - NEAR) / EDGE_CELL))
	var hi := Vector2i(floori((p.x + NEAR) / EDGE_CELL), floori((p.y + NEAR) / EDGE_CELL))
	for cy in range(lo.y, hi.y + 1):
		for cx in range(lo.x, hi.x + 1):
			for e in _edge_cells.get(Vector2i(cx, cy), []):
				var c := Geometry2D.get_closest_point_to_segment(p, e[0], e[1])
				best = minf(best, p.distance_to(c))
	return best if best <= NEAR else 9999.0


func _in_bay(p: Vector2) -> bool:
	return _bays.any(func(b): return Geometry2D.is_point_in_polygon(p, b))


## The segments of the bays' rock lines, those along the map's edge left out.
func _bay_edges(size: Vector2) -> Array:
	var out := []
	for b: PackedVector2Array in _bays:
		for i in b.size():
			var one := b[i]
			var two := b[(i + 1) % b.size()]
			var mid := (one + two) / 2.0
			if mid.x < -1.0 or mid.y < -1.0 or mid.x > size.x + 1.0 or mid.y > size.y + 1.0:
				out.append([one, two])
	return out


## Nobody walks past the map's edge, so its bays are overgrown: boulders against the rock, bushes
## and tufts in front of it, and tufts along the top.
func _dress_bays(size: Vector2) -> void:
	for e in _bay_edges(size):
		var a: Vector2 = e[0]
		var b: Vector2 = e[1]
		var len := a.distance_to(b)
		var into := (b - a).orthogonal().normalized()
		if _in_bay((a + b) / 2.0 + into * 8.0):
			into = -into
		var t := _rng.randf_range(0.0, 60.0)
		while t < len:
			var q := a.lerp(b, t / len)
			t += _rng.randf_range(40.0, 90.0)
			var roll := _rng.randf()
			if roll < 0.2:
				var scale := _rng.randf_range(1.0, 1.5)
				_add_at(["rock_4", "rock_1", "rock_3"][_rng.randi() % 3], q + into * 40.0 * scale, scale, 0.0)
			elif roll < 0.42:
				var g := q - into * _rng.randf_range(40.0, 110.0)
				if _in_bay(g):
					_add_at("bush_1", g, _rng.randf_range(0.6, 0.95), 0.0)
			elif roll < 0.75:
				var g := q - into * _rng.randf_range(20.0, 150.0)
				if _in_bay(g):
					_add_at("grass_1", g, _rng.randf_range(1.1, 1.7), 0.0)
			else:
				var g := q + into * _rng.randf_range(60.0, 140.0)
				if _edge_distance(g, _walls, size) > 50.0:
					_add_at("grass_1", g, _rng.randf_range(1.0, 1.5), CLIFF_M)


## The ground's height under `p`: cliff tops (inside a wall, not an outcrop) stand CLIFF_M high.
## The land past the map's edges is cliff too (the cliffs' frame, 15 §4).
func _height_at(p: Vector2) -> float:
	if p.x < 0.0 or p.y < 0.0 or p.x > _size.x or p.y > _size.y:
		return 0.0 if _in_bay(p) else CLIFF_M
	for i in _walls.size():
		var box: Rect2 = _boxes[i]
		if box.has_point(p) and not _outcrop.has(i) and Geometry2D.is_point_in_polygon(p, _walls[i]):
			return CLIFF_M
	return 0.0


func _bounds(poly: PackedVector2Array) -> Rect2:
	var r := Rect2(poly[0], Vector2.ZERO)
	for q in poly:
		r = r.expand(q)
	return r


func _add(id: String, p: Vector2, scale: float) -> void:
	_add_at(id, p, scale, _height_at(p))


## A prop at `p` standing at `height` (m); none in a shop's alcove (19 §4).
func _add_at(id: String, p: Vector2, scale: float, height: float) -> void:
	for c in _alcoves:
		if p.distance_to(c) < ALCOVE_CLEAR_U:
			return
	if not _batches.has(id):
		_batches[id] = []
	var basis := Basis(Vector3.UP, _rng.randf_range(0.0, TAU)).scaled(Vector3.ONE * scale)
	var t := Transform3D(basis, Vector3(p.x * U, height, p.y * U))
	var k := _rng.randf_range(0.88, 1.1) * (0.82 if id.begins_with("pine") else 1.0)
	var tint := Color(k * _rng.randf_range(0.96, 1.04) * _tint.r, k * _tint.g, k * _rng.randf_range(0.94, 1.04) * _tint.b) * 0.5
	if _turns.has(id):
		tint *= _turns[id][_rng.randi() % _turns[id].size()]
	_batches[id].append([t, tint])


func _flush(materials_for: Callable, pace) -> void:
	for id in _batches:
		if pace != null:
			await pace.rest("batches")
		# The season's variant of the prop, when it has one.
		var made = materials_for.call(_substitute[id]) if _substitute.has(id) else null
		if made == null:
			made = materials_for.call(id)
		if made == null:
			continue
		var mesh: Mesh = made[0]
		var mats: Array = made[1]
		for i in mats.size():
			mesh.surface_set_material(i, mats[i])
		# A batch per stretch of the map, so what's out of sight isn't drawn.
		var cells := {}
		for item in _batches[id]:
			var at: Vector3 = item[0].origin
			var cell := Vector2i(floori(at.x / CHUNK_M), floori(at.z / CHUNK_M))
			if not cells.has(cell):
				cells[cell] = []
			cells[cell].append(item)
		if pace != null:
			await pace.rest("sorting " + id)
		for cell: Vector2i in cells:
			if pace != null:
				await pace.rest("batch of " + id)
			var list: Array = cells[cell]
			var mm := MultiMesh.new()
			mm.transform_format = MultiMesh.TRANSFORM_3D
			mm.use_custom_data = true
			mm.mesh = mesh
			mm.instance_count = list.size()
			for i in list.size():
				mm.set_instance_transform(i, list[i][0])
				mm.set_instance_custom_data(i, list[i][1])
			var node := MultiMeshInstance3D.new()
			node.name = "%s_%d_%d" % [id, cell.x, cell.y]
			node.multimesh = mm
			add_child(node)
	for id in _batches:
		placed[_substitute.get(id, id)] = _batches[id]
	_batches = {}
