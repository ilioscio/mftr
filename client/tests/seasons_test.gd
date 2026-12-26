extends SceneTree
## Checks the season by the calendar (15 §9, K slice 5): each month in each hemisphere, and how
## the Season setting resolves:
## godot --headless --path client --script res://tests/seasons_test.gd
const Seasons = preload("res://scripts/seasons.gd")
var fails := 0

func check(ok: bool, what: String) -> void:
	if not ok:
		print("FAIL  " + what)
		fails += 1

func _init() -> void:
	var north := ["winter", "winter", "summer", "summer", "summer", "summer", "summer", "summer", "autumn", "autumn", "autumn", "winter"]
	var south := ["summer", "summer", "autumn", "autumn", "autumn", "winter", "winter", "winter", "summer", "summer", "summer", "summer"]
	for m in 12:
		var date := {"year": 2026, "month": m + 1, "day": 15}
		check(Seasons.for_date(date, "north") == north[m], "month %d in the north is %s" % [m + 1, north[m]])
		check(Seasons.for_date(date, "south") == south[m], "month %d in the south is %s" % [m + 1, south[m]])
	var nov := {"year": 2026, "month": 11, "day": 4}
	check(Seasons.resolve("calendar", "summer", nov, "north") == "autumn", "the calendar: November is autumn in the north")
	check(Seasons.resolve("calendar", "summer", nov, "south") == "summer", "the calendar: November is summer in the south")
	check(Seasons.resolve("map", "winter", nov, "north") == "winter", "the map's own")
	check(Seasons.resolve("map", "", nov, "north") == "summer", "a map without a season is summer")
	check(Seasons.resolve("autumn", "winter", nov, "south") == "autumn", "a season picked")
	check(Seasons.default_hemisphere() in ["north", "south"], "the locale gives a hemisphere")
	_taken_over()
	print("seasons: %s" % ("ok" if fails == 0 else "%d failed" % fails))
	quit(1 if fails > 0 else 0)


## A season's change in a match builds the map anew: what fell stays fallen, and the lamps of what
## isn't the map's own (the structures, the shops) come along, each once.
func _taken_over() -> void:
	var view := preload("res://scripts/map_view.gd")
	var old := view.new()
	var next := view.new()
	var at := [Vector2(1000, 1000), Vector2(3000, 3000)]
	for v in [old, next]:
		v._shade_size = Vector2(40, 40)
		v._shade_control = Image.create_empty(64, 64, false, Image.FORMAT_RGBA8)
		for p in at:
			v._structures[p] = true
	old.structure_stands(at[0] * view.U, false)
	var own := OmniLight3D.new()       # the old map's: goes with it
	old.add_child(own)
	var tower := OmniLight3D.new()     # a structure's
	var gone := OmniLight3D.new()      # one that's gone
	old._lamps = [[own], [tower], [gone]]
	gone.free()
	var fresh := OmniLight3D.new()
	next.add_child(fresh)
	next._lamps = [[fresh]]
	next.take_over(old)
	check(next._structures == {at[0]: false, at[1]: true}, "a fallen structure is still down after a season's change")
	check(next._lamps.map(func(l): return l[0]) == [fresh, tower], "the structures' lamps come along, the old map's own don't")
	next.structure_stands(at[0] * view.U, true)
	check(next._structures[at[0]] and not old._structures[at[0]], "…and it can rise again there")
	for v in [old, next]:
		v._exit_tree()
		v.free()
	tower.free()
