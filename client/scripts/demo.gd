extends Node
## Demonstrations of the champions' abilities (28 §3), for the catalog: a practice server that
## plays scripted scenes with the real rules (`demo.rs`), watched by a second main in a viewport
## of its own. `play` one, and put `view` on screen: it fades out where a scene ends and starts
## over. Everything is there after `start`, a second of work spread over some frames.

const FADE_S := 0.22                     # the dark before and after the cut between two scenes
const MARGIN_U := 300.0                  # room around what happens, in game units

var view: TextureRect                    # what to put on screen
var ready_ := false                      # the stage is there (a first scene may still be coming)
var problem := ""                        # why there's nothing to see
var on := {}                             # the scene on: MftrPractice.showing

var _practice: MftrPractice
var _port: SubViewport
var _game: Node                          # the watching main
var _asked := []
var _look := Vector2.INF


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
	ready_ = _game._map_built
	var there: bool = ready_ and int(on.slot) == int(_asked[1]) and _game.remote_info.size() > 0
	if there:
		_frame()
	# Dark at both ends of a scene: the cut between them is never seen.
	var lit := there and float(on.t) > 0.12 and float(on.t) < float(on.seconds) - FADE_S - 0.05
	view.self_modulate.a = move_toward(view.self_modulate.a, 1.0 if lit else 0.0, delta / FADE_S)


## Everything that happens in the scene fits the picture.
func _frame() -> void:
	if on.look == _look:
		return
	_look = on.look
	_game._shot_look = on.look
	var aspect := view.size.x / maxf(view.size.y, 1.0)
	var half: float = _game.CAMERA_DISTANCE_U * tan(deg_to_rad(_game.CAMERA_VFOV_DEG) / 2.0) * aspect
	_game.camera_zoom = clampf(half / (float(on.reach) + MARGIN_U), 1.0, 2.2)
	for id in _game.remote_info:
		var u: Dictionary = _game.remote_info[id]
		if u.ally and u.champion == _asked[0]:
			_game.spectate_target = id
