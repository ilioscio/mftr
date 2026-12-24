## What the place sounds like (26 §8): beds that swell with where the camera looks (river, trees,
## a gorge, a fountain), the season's air under them, the weather over them, and now and then a
## small sound somewhere near. Every bed drifts slowly and its length differs from the others', so
## the whole never comes round again. Nothing here depends on what players do, and none of the
## small sounds could be taken for somebody: hearing one tells nothing about the match.
extends Node

const Sfx := preload("res://scripts/sfx.gd")
const U := 0.01                   # metres a unit

const RIVER_NEAR := 1.0           # metres from its bank: as loud as it gets
const RIVER_FAR := 20.0
const FOUNTAIN_FAR := 20.0
const WOODS_FAR := 16.0           # metres from a wall, where the trees stand
const DETAIL_EVERY := [7.0, 19.0] # seconds between small sounds, at random
const DRIFT := 0.35               # how much of a bed comes and goes by itself

var sfx                           # scripts/sfx.gd
var _geo := {}
var _season := "summer"
var _gorge := false               # one lane between cliffs: The Bridge
var _near := {}                   # place -> 0 to 1 at the look point
var _check := 0.0
var _t := 0.0
var _next := 6.0
var _last := ""
var _rng := RandomNumberGenerator.new()


func setup(sfx_) -> void:
	sfx = sfx_
	_rng.randomize()
	_t = _rng.randf() * 100.0


## The map as it's dressed (map_view's `geo`): again when the season changes.
func dress(geo: Dictionary) -> void:
	_geo = geo
	_season = geo.get("season", "summer")
	_gorge = geo.get("river", PackedVector2Array()).is_empty() and geo.get("roads", []).size() == 1
	_check = 0.0


func update(delta: float, playing: bool, weather: String, look: Vector3) -> void:
	_t += delta
	_check -= delta
	if _check <= 0.0:
		_check = 0.25
		_near = _around(Vector2(look.x, look.z) / U) if playing else {}
	var night := weather in ["night", "storm"]
	var rain := weather in ["rain", "storm"]
	var winter := _season == "winter"
	var beds := {
		"air.day": 0.0 if night or winter else 1.0,
		"air.winter": 0.0 if night or not winter else 1.0,
		"air.night": 1.0 if night else 0.0,
		"weather.rain": 1.0 if rain else 0.0,
		"place.river": _near.get("river", 0.0) * (0.35 if winter else 1.0),   # half under ice
		"place.forest": _near.get("forest", 0.0) * (0.0 if winter else 1.0),  # bare branches
		"place.gorge": 1.0 if _gorge else 0.0,
		"place.fountain": _near.get("fountain", 0.0),
	}
	var i := 0
	for event in beds:
		var want: float = beds[event] if playing else 0.0
		if event != "weather.rain":
			# Two slow waves that never line up, each bed with its own.
			var wave := 0.5 + 0.25 * sin(_t * TAU / (23.0 + 7.3 * i)) + 0.25 * sin(_t * TAU / (41.0 + 11.9 * i) + i)
			want *= 1.0 - DRIFT * wave
		sfx.bed(event, want)
		i += 1
	if not playing or rain:
		return   # rain covers the small sounds
	_next -= delta
	if _next <= 0.0:
		_next = _rng.randf_range(DETAIL_EVERY[0], DETAIL_EVERY[1])
		_detail(look, night)


## How near each kind of place is to `p` (units), 0 to 1.
func _around(p: Vector2) -> Dictionary:
	var out := {}
	var river: PackedVector2Array = _geo.get("river", PackedVector2Array())
	var d := INF
	if Geometry2D.is_point_in_polygon(p, river):   # its outline
		d = 0.0
	else:
		for i in river.size():
			d = minf(d, p.distance_to(Geometry2D.get_closest_point_to_segment(p, river[i - 1], river[i])))
	out["river"] = _fade(d * U, RIVER_NEAR, RIVER_FAR)
	d = INF
	for f in _geo.get("fountains", []):
		d = minf(d, p.distance_to(f.center))
	out["fountain"] = _fade(d * U, 4.0, FOUNTAIN_FAR)
	d = INF
	for wall: PackedVector2Array in _geo.get("walls", []):
		for i in wall.size():
			d = minf(d, p.distance_to(Geometry2D.get_closest_point_to_segment(p, wall[i - 1], wall[i])))
	out["forest"] = _fade(d * U, 2.0, WOODS_FAR) * (0.5 if _gorge else 1.0)
	return out


static func _fade(d: float, near: float, far: float) -> float:
	var k := clampf((far - d) / (far - near), 0.0, 1.0)
	return k * k


## The small sounds that belong here and now.
func details(night: bool) -> Array:
	var out := []
	var winter := _season == "winter"
	if _near.get("forest", 0.0) > 0.2:
		out.append("detail.creak")
		out.append("detail.snow" if winter else ("detail.dry_leaves" if _season == "autumn" else "detail.leaves"))
	if _near.get("river", 0.0) > 0.3 and not winter:
		out.append("detail.water")
	if _gorge or (winter and not night):
		out.append("detail.pebbles")
	return out


func _detail(look: Vector3, night: bool) -> void:
	var can := details(night)
	if can.size() > 1:
		can.erase(_last)   # never the same thing twice running
	if can.is_empty():
		return
	_last = can[_rng.randi() % can.size()]
	var at := look + Vector3(_rng.randf_range(8.0, 15.0), 0.0, 0.0).rotated(Vector3.UP, _rng.randf() * TAU)
	sfx.play(_last, sfx.bank(_last), at, {"bus": Sfx.AMBIENCE_BUS, "rank": 0})
