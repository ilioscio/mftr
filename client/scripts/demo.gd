extends Node
## Demonstrations of the champions' abilities (28 §3), for the catalog: a practice server that
## plays scripted scenes with the real rules (`demo.rs`), watched by a second main in a viewport
## of its own. `play` one, and put `view` on screen: it fades out where a scene ends and starts
## over. Everything is there after `start`, a second of work spread over some frames.

const FADE_S := 0.22                     # the dark before and after the cut between two scenes
const MARGIN_U := 250.0                  # room around what happens, in game units

var view: TextureRect                    # what to put on screen
var ready_ := false                      # the stage is there (a first scene may still be coming)
var problem := ""                        # why there's nothing to see
var on := {}                             # the scene on: MftrPractice.showing

var _practice: MftrPractice
var _port: SubViewport
var _game: Node                          # the watching main
var _asked := []
var _frame_now := Rect2()                 # what the camera holds, in game units
var _scene := []                         # the scene it was cut to


func setup(host: Node) -> void:
	_port = SubViewport.new()
	_port.own_world_3d = true
	_port.audio_listener_enable_3d = true
	_port.size = Vector2i(64, 64)
	_port.size_2d_override_stretch = true
	_port.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(_port)
	view = TextureRect.new()
	view.texture = _port.get_texture()
	view.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	view.stretch_mode = TextureRect.STRETCH_SCALE
	view.mouse_filter = Control.MOUSE_FILTER_IGNORE
	view.self_modulate.a = 0.0
	_practice = MftrPractice.create()
	_game = load("res://scenes/main.tscn").instantiate()
	_game.demo_of = host


## Set the stage, with the champions in `files` beside ours.
func start(files: PackedStringArray) -> void:
	var address := _practice.show(files)
	if address == "":
		problem = _practice.error()
		return
	_port.add_child(_game)
	if not _game.client.connect_to_server(address):
		problem = _game.client.last_error()


## Show `champion`'s ability `slot` (0 the passive, 1 to 4 Q W E R) from its start.
func play(champion: String, slot: int) -> void:
	_asked = [champion, slot]
	on = {}
	view.self_modulate.a = 0.0           # a cut
	if not _practice.show_ability(champion, slot):
		problem = "Nobody called %s is here" % champion


func _exit_tree() -> void:
	_practice.stop()
	if _game != null and not _game.is_inside_tree():
		_game.free()


func _process(delta: float) -> void:
	if problem != "" or _asked.is_empty() or not _game.is_inside_tree():
		return
	var shown := view.is_visible_in_tree()
	# On screen it's as big as its place there; the 2D over it is laid out like the window's.
	var logical := view.size
	var scale := view.get_global_transform_with_canvas().get_scale() * get_window().content_scale_factor
	var px := Vector2i(maxi(64, roundi(logical.x * scale.x)), maxi(64, roundi(logical.y * scale.y)))
	if shown and _port.size != px:
		_port.size = px
		_port.size_2d_override = Vector2i(logical.max(Vector2(64, 64)))
	_port.render_target_update_mode = SubViewport.UPDATE_ALWAYS if shown else SubViewport.UPDATE_DISABLED
	on = _practice.showing()
	ready_ = _game._map_built and _game._settled
	var there: bool = ready_ and int(on.slot) == int(_asked[1]) and _game.remote_info.size() > 0
	if there:
		_frame(delta)
	# Dark at both ends of a scene: the cut between them is never seen.
	var lit := there and float(on.t) > 0.12 and float(on.t) < float(on.seconds) - FADE_S - 0.05
	view.self_modulate.a = move_toward(view.self_modulate.a, 1.0 if lit else 0.0, delta / FADE_S)


## The camera holds the scene, and follows whoever is carried out of it.
func _frame(delta: float) -> void:
	var want: Rect2 = on.area
	for id in _game.remote_info:
		var u: Dictionary = _game.remote_info[id]
		if u.champion == "":
			continue
		if u.ally and u.champion == _asked[0]:
			_game.spectate_target = id
		# A match's spawns are far off, for the moment before the scene is set.
		if not u.get("dead", false) and want.grow(1600.0).has_point(u.pos):
			want = want.expand(u.pos)
	var scene := [_asked, on.area]
	if scene != _scene or view.self_modulate.a <= 0.0:
		_scene = scene
		_frame_now = want
	else:
		var k := 1.0 - exp(-delta * 5.0)
		_frame_now = Rect2(_frame_now.position.lerp(want.position, k), _frame_now.size.lerp(want.size, k))
	_game._shot_look = _frame_now.get_center()
	var half: float = _game.CAMERA_DISTANCE_U * tan(deg_to_rad(_game.CAMERA_VFOV_DEG) / 2.0)
	var aspect := view.size.x / maxf(view.size.y, 1.0)
	# The ground is seen at a slant: a little more of it fits up and down.
	var zoom := minf(half * aspect / (_frame_now.size.x / 2.0 + MARGIN_U), half * 1.2 / (_frame_now.size.y / 2.0 + MARGIN_U))
	_game.camera_zoom = clampf(zoom, 0.75, 2.1)
