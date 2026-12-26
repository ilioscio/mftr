## Contact sheets of animation clips as the game draws them (10 §8.5): the forged champion, its
## clothes and weapon, under the game's light. For reviewing motion without a match.
##
##     godot --fixed-fps 60 --path client --resolution 1200x520 -- --clip-review "rook:attack_1,rook:q" --shot OUT_DIR
##
## Each clip is posed frame by frame (30 fps) on three copies of the champion (three-quarter,
## side and the gameplay camera's far side) and tiled into `OUT_DIR/<champion>_<clip>.png`, its
## frame number and markers on every tile. `--clip-review-step N` takes every Nth frame.
## `--clip-review-game` uses the gameplay camera instead of the close one.
class_name ClipReview
extends Node

const KedgeFx := preload("res://scripts/kedge_fx.gd")
const YAWS := [35.0, 90.0, -145.0]
const SPACING := 2.7
const FPS := 30.0
const COLUMNS := 4
const CENTER := Vector3(20.0, 0.0, 20.0)

var _host: Node
var _entries: PackedStringArray
var _out := ""
var _step := 1
var _game_camera := false
var _bodies := {}                          # champion id -> [bodies]
var _entry := 0
var _frame := 0
var _tiles: Array[Image] = []
var _label := Label.new()
var _wait := 0


func start(host: Node, entries: PackedStringArray, out: String, step: int, game_camera: bool) -> void:
	_host = host
	_entries = entries
	_out = out
	_step = maxi(step, 1)
	_game_camera = game_camera
	DirAccess.make_dir_recursive_absolute(out)
	var layer := CanvasLayer.new()
	layer.layer = 100
	add_child(layer)
	_label.position = Vector2(10, 4)
	_label.add_theme_font_size_override("font_size", 30)
	_label.add_theme_color_override("font_outline_color", Color.BLACK)
	_label.add_theme_constant_override("outline_size", 8)
	layer.add_child(_label)
	# Every champion forged first (the forging screen covers the view meanwhile).
	while not get_tree().get_nodes_in_group("forge_screen").is_empty():
		await get_tree().process_frame
	# A champion file's forge may still be running: its stand-in has the wrong clips.
	for entry in _entries:
		var name := _name_of(entry.strip_edges().get_slice(":", 0))
		while not MftrModel.forge_ready(_host._art_root(), name):
			await get_tree().process_frame
	_run()


## The champion `id` names, whatever its case.
func _name_of(id: String) -> String:
	for n in _host.client.champion_names():
		if String(n).to_lower() == id.to_lower():
			return n
	return id


func _place_camera() -> void:
	var cam: Camera3D = _host.camera
	if _game_camera:
		_host._place_camera(CENTER)
		return
	cam.projection = Camera3D.PROJECTION_PERSPECTIVE
	cam.fov = 20.0
	var look := CENTER + Vector3(0, 1.05, 0)
	cam.position = look + Vector3(0, 2.6, 9.6)
	cam.look_at(look, Vector3.UP)


func _champion(id: String) -> Array:
	if _bodies.has(id):
		return _bodies[id]
	var name := _name_of(id)
	var made := []
	for i in YAWS.size():
		var body: Node3D = _host._make_champion(_host.ALLY_COLOR, name)
		body.position = CENTER + Vector3((i - 1) * SPACING, 0.85, 0)
		_host.add_child(body)
		if body.has_meta("rig"):
			body.get_meta("rig").model.rotation.y = deg_to_rad(YAWS[i])
			_carry(body, name)
		made.append(body)
	_bodies[id] = made
	return made


## What `name` carries besides their clothes, in the hand (kedge_fx.gd).
func _carry(body: Node3D, name: String) -> void:
	if _host.client.action_of(name, "moor") == "":
		return
	var hold := BoneAttachment3D.new()
	hold.bone_name = "prop_r"
	body.get_meta("rig").skeleton.add_child(hold)
	hold.add_child(KedgeFx.in_hand())
	body.set_meta("carries", hold)


func _run() -> void:
	for entry in _entries:
		var id := entry.strip_edges().get_slice(":", 0)
		var clip := entry.strip_edges().get_slice(":", 1)
		var bodies := _champion(id)
		for k in _bodies:
			for b in _bodies[k]:
				b.visible = k == id
		if not bodies[0].has_meta("rig"):
			push_error("clip review: %s has no model" % id)
			continue
		var animator = bodies[0].get_meta("rig").animator
		var length: float = animator.clip_length(clip)
		if length < 0.0:
			push_error("clip review: %s has no clip %s" % [id, clip])
			continue
		for b in bodies:
			if b.has_meta("carries"):
				b.get_meta("carries").visible = not clip.ends_with("_bare")
		_tiles.clear()
		var frames := int(round(length * FPS))
		var fire := int(round(animator.clip_marker(clip, "fire") * FPS))
		# Hair and cloth swing by the rendered frame: with `--fixed-fps 60` (what the review is
		# run with) two of them to a clip's frame, whether it's shown or not, is their true speed.
		for f in range(0, frames + 1):
			for half in ([0.5, 0.0] if f > 0 else [0.0]):
				for b in bodies:
					var rig: Dictionary = b.get_meta("rig")
					rig.animator.pose_clip(rig.skeleton, clip, (f - half) / FPS)
				if half > 0.0:
					await get_tree().process_frame
			if f % _step != 0 and f != fire and f != frames:
				await get_tree().process_frame
				continue
			_label.text = "%s %s  f%d%s" % [id, clip, f, "   FIRE" if f == fire else ""]
			_label.modulate = Color(1, 0.45, 0.35) if f == fire else Color.WHITE
			_place_camera()
			await get_tree().process_frame
			await RenderingServer.frame_post_draw
			var img := get_viewport().get_texture().get_image()
			img.convert(Image.FORMAT_RGB8)
			img.resize(img.get_width() / 2, img.get_height() / 2, Image.INTERPOLATE_BILINEAR)
			_tiles.append(img)
		_save("%s_%s.png" % [id, clip])
	print("MFTR: clip review saved to ", _out)
	get_tree().quit()


func _save(name: String) -> void:
	var w := _tiles[0].get_width()
	var h := _tiles[0].get_height()
	var cols := mini(COLUMNS, _tiles.size())
	var rows := ceili(float(_tiles.size()) / cols)
	var sheet := Image.create(w * cols, h * rows, false, Image.FORMAT_RGB8)
	for i in _tiles.size():
		sheet.blit_rect(_tiles[i], Rect2i(0, 0, w, h), Vector2i((i % cols) * w, (i / cols) * h))
	sheet.save_png(_out.path_join(name))
