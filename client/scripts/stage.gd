extends Node
## The living backdrop behind the menus (27 §3): the actual map in its season, seen from the
## ground, with a champion standing in front of it, breathing. The menus draw at once over the
## 2D backdrop; this loads behind them in steps, a frame each, and fades in when it's drawn.
##
## A world of its own in a SubViewport, so nothing of it reaches the match, drawn no more often
## than `FPS`. Where drawing the whole map that often is too much (World detail under High, or
## graphics that are integrated or turn out slow), it comes apart into layers: the map a still,
## drawn again only when the view changes, and the champion alone living in front of it.

signal shown_champion(champion: String)

## Who should be standing there: on its way, or there.
func wanted() -> String:
	return _wanted if _wanted != "" else champion



const MapView := preload("res://scripts/map_view.gd")
const Seasons := preload("res://scripts/seasons.gd")
const Atmosphere := preload("res://scripts/atmosphere.gd")
const Springs := preload("res://scripts/springs.gd")
const Pace := preload("res://scripts/pace.gd")
const FaceLife := preload("res://scripts/face_life.gd")
const SLOTS := ["skin", "cloth", "metal", "emissive", "accent", "accent_glow"]
const ALLY := Color(0.35, 0.62, 1.0)
const ENEMY := Color(0.95, 0.32, 0.26)
const FPS := 30.0
const GLIDE_S := 0.9                     # the camera's way from one page's view to the next
const TOO_SLOW_MS := 9.0                 # a whole picture's GPU time past which it's layered
const BODY_LAYER := 16                   # the champion's render layer (the map is on 1 and 2)
const REDRAW := 3                        # frames a still takes to settle (its lamps come a frame late)

## Where the camera stands for each page, in the champion's own frame: `at` its position (right,
## up, ahead of the champion, m), `aim` how high it looks (m), `side` where on the screen the
## champion stands (-1 the left edge, 1 the right), `fov` (degrees, vertical).
const VIEWS := {
	"home": {"at": Vector3(0.7, 1.25, 4.6), "aim": 1.12, "side": 0.42, "fov": 34.0},
	"play": {"at": Vector3(1.7, 1.2, 4.8), "aim": 0.86, "side": 0.0, "fov": 34.0},
	"side": {"at": Vector3(1.6, 1.5, 5.4), "aim": 1.25, "side": 0.62, "fov": 36.0},
	"wide": {"at": Vector3(2.6, 2.6, 8.5), "aim": 1.6, "side": 0.55, "fov": 40.0},
	"result": {"at": Vector3(1.4, 1.4, 5.6), "aim": 1.1, "side": 0.8, "fov": 36.0},
	"champions": {"at": Vector3(0.9, 1.2, 4.6), "aim": 1.0, "side": 0.35, "fov": 30.0},
	"lobby": {"at": Vector3(1.8, 1.15, 5.3), "aim": 0.78, "side": 0.0, "fov": 34.0},
}

var view: Control                        # what to put on screen
var alpha := 0.0                         # how far it has faded in
var champion := ""                       # who stands there, or is on the way
var layered := false                     # the map a still, the champion live over it
var load_ms := []                        # the frames loading took, and its longest piece (ms)

var _model_for: Callable                 # champion -> MftrModel
var _model_ready: Callable               # champion -> bool, without waiting for a forge
var _colors := {}
var _port: SubViewport
var _camera: Camera3D
var _near: SubViewport                   # the champion alone, when layered
var _near_camera: Camera3D
var _near_view: TextureRect
var _cost := 0.0                         # the least GPU ms of the last whole pictures
var _counted := 0
var _slow := false                       # …and that was too much here
var _env: Environment
var _sun: DirectionalLight3D
var _air: Node3D
var _spot := Transform3D()               # where the champion stands, its front +Z
var _body: Node3D
var _rig := {}
var _wanted := ""
var _view := {}                          # the camera now
var _from := {}
var _to := {}
var _glide := 1.0
var _name := "home"                      # the view we're at
var _fits := {}                          # view -> [top, bottom, the view made to fit]
var _t := 0.0
var _due := 0.0
var _dirty := REDRAW                     # frames a still has to be drawn again
var _loaded := false
var _building := false
var _leaving := false
var _quality := ""
var _rich := true
var _scale := 1.0
var _elapsed := 0.0                      # animation time owed since the last frame drawn


func setup(model_for: Callable, model_ready: Callable, colors: Dictionary) -> void:
	_model_for = model_for
	_model_ready = model_ready
	_colors = colors
	_view = VIEWS.home.duplicate()
	_to = _view
	_port = SubViewport.new()
	_port.own_world_3d = true
	_port.render_target_update_mode = SubViewport.UPDATE_DISABLED
	_port.size = Vector2i(64, 64)
	add_child(_port)
	RenderingServer.viewport_set_measure_render_time(_port.get_viewport_rid(), true)
	_near = SubViewport.new()
	_near.transparent_bg = true
	_near.render_target_update_mode = SubViewport.UPDATE_DISABLED
	_near.size = Vector2i(64, 64)
	add_child(_near)
	view = Control.new()
	view.set_anchors_preset(Control.PRESET_FULL_RECT)
	view.mouse_filter = Control.MOUSE_FILTER_IGNORE
	view.modulate.a = 0.0
	for port: SubViewport in [_port, _near]:
		var r := TextureRect.new()
		r.texture = port.get_texture()
		r.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		r.stretch_mode = TextureRect.STRETCH_SCALE
		r.set_anchors_preset(Control.PRESET_FULL_RECT)
		r.mouse_filter = Control.MOUSE_FILTER_IGNORE
		view.add_child(r)
		_near_view = r
	var over := CanvasItemMaterial.new()
	over.blend_mode = CanvasItemMaterial.BLEND_MODE_PREMULT_ALPHA
	_near_view.material = over
	_near_view.visible = false


## The Graphics settings: how much of the map lives, the render scale, the edges, the shadows.
func set_quality(rich: bool, render_scale: float, antialias: String, shadows: bool, bloom: bool) -> void:
	var key := str([rich, render_scale, antialias, shadows, bloom])
	if key == _quality:
		return
	_quality = key
	_rich = rich
	_slow = RenderingServer.get_video_adapter_type() in [RenderingDevice.DEVICE_TYPE_INTEGRATED_GPU, RenderingDevice.DEVICE_TYPE_CPU]
	_counted = 0
	_scale = clampf(render_scale / 100.0, 0.5, 1.0)
	_port.msaa_3d = {"msaa4": Viewport.MSAA_4X, "msaa2": Viewport.MSAA_2X}.get(antialias, Viewport.MSAA_DISABLED)
	_port.screen_space_aa = Viewport.SCREEN_SPACE_AA_FXAA if antialias == "fxaa" else Viewport.SCREEN_SPACE_AA_DISABLED
	_near.msaa_3d = Viewport.MSAA_4X if antialias == "msaa4" else Viewport.MSAA_2X
	if _sun != null:
		_env.glow_enabled = bloom
	set_meta("shadows", shadows)
	set_meta("bloom", bloom)
	_split()


## Whole or in layers, as the settings and this computer have it.
func _split() -> void:
	layered = _slow or not _rich
	_near_view.visible = layered
	if _rig.has("shadow"):
		_rig.shadow.visible = layered
	if _camera != null:
		# Drawn once, the map's shadows are free: without them the champion floats.
		_sun.shadow_enabled = layered or get_meta("shadows", true)
		_camera.cull_mask = 0xFFFFF & ~BODY_LAYER if layered else 0xFFFFF
	_near.render_target_update_mode = SubViewport.UPDATE_DISABLED
	_dirty = REDRAW


## The window's size in real pixels. More than 1440 lines of a soft backdrop aren't seen.
func set_size(px: Vector2) -> void:
	var k := minf(1.0, 1440.0 / maxf(px.y, 1.0))
	var want := Vector2i(maxi(2, roundi(px.x * k)), maxi(2, roundi(px.y * k)))
	if _port.size != want or not is_equal_approx(_port.scaling_3d_scale, _scale):
		_port.size = want
		_port.scaling_3d_scale = _scale
		_near.size = want
		_dirty = REDRAW


## Build the map `text` (map text, 12) dressed for `season`, a few milliseconds a frame: the menu
## is in use meanwhile.
func load_map(text: String, season: String) -> void:
	_building = true
	await _build(text, season)
	_building = false
	if _leaving:
		queue_free()


## Off the screen for good. A build on its way stops at its next pause and then goes too: the
## picture it was for is gone.
func leave() -> void:
	view.queue_free()
	_leaving = true
	set_process(false)
	_port.render_target_update_mode = SubViewport.UPDATE_DISABLED
	_near.render_target_update_mode = SubViewport.UPDATE_DISABLED
	if not _building:
		queue_free()


func _build(text: String, season: String) -> void:
	while not MapView.painted():
		await Engine.get_main_loop().process_frame
	var pace := Pace.new()
	if _leaving:
		return
	var built: Dictionary = MftrMaps.build(text)
	if not built.get("ok", false):
		return
	await pace.rest()
	if _leaving:
		return
	var s := float(built.size)
	var f: PackedVector2Array = built.fountains
	var r := float(built.get("fountain_radius", 750.0))
	var geo := {
		"walls": built.walls, "brush": built.brush, "size": Vector2(s, s), "roads": built.lanes, "river": built.river,
		"ground": built.ground, "season": season, "cliffs": built.cliffs, "structures": built.structures,
		"fountains": [{"center": f[0], "radius": r, "ally": true}, {"center": f[1], "radius": r, "ally": false}],
	}
	_light(season)
	var root := Node3D.new()
	_port.add_child(root)
	var ground := MapView.make_ground()
	root.add_child(ground)
	var world: Node3D = MapView.new()
	root.add_child(world)
	await pace.rest()
	if _leaving:
		return
	await world.build(geo, ground, ALLY, ENEMY, pace)
	for st in built.structures:
		await pace.rest()
		if _leaving:
			return
		var blue: bool = st.team == "blue"
		var node: Node3D = MapView.prop_node(st.kind, ALLY if blue else ENEMY)
		if node == null:
			continue
		var dir := _road_dir(world.road_segments, st.pos)
		if dir.dot(st.pos - f[0 if blue else 1]) < 0.0:
			dir = -dir
		node.position = Vector3(st.pos.x, 0, st.pos.y) * MapView.U
		node.rotation.y = atan2(dir.x, dir.y)
		root.add_child(node)
		world.add_glows(node, st.kind, ALLY if blue else ENEMY)
	await pace.rest()
	if _leaving:
		return                            # the match's fog and sun are its own now
	_air = Atmosphere.new()
	_port.add_child(_air)
	var look := Seasons.get_season(season)
	_air.setup(Vector2(s, s) / 2.0 * MapView.U, look.get("motes", "pollen"), look.get("clouds", 0.4))
	_spot = _pick_spot(built, f)
	# Outside a match nothing is fogged.
	RenderingServer.global_shader_parameter_set("fog_on", 0.0)
	_aim_sun()
	_loaded = true
	_dirty = REDRAW
	_place_body()
	load_ms = [pace.frames, snappedf(pace.worst_ms, 0.1)]


## The season's own light, the sun lower and warmer, and a sky: from the ground, unlike from the
## match's camera, the horizon is in the picture.
func _light(season: String) -> void:
	var node := WorldEnvironment.new()
	_env = Environment.new()
	_env.tonemap_mode = Environment.TONE_MAPPER_FILMIC
	_env.tonemap_white = 4.0
	_env.adjustment_enabled = true
	_sun = DirectionalLight3D.new()
	_sun.layers = 0xFFFFF  # for the champion's own camera too
	_sun.shadow_enabled = get_meta("shadows", true)
	_sun.shadow_opacity = 0.85
	_sun.shadow_blur = 1.6
	_sun.shadow_bias = 0.04
	_sun.shadow_normal_bias = 1.2
	_sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS
	_sun.directional_shadow_max_distance = 40.0
	_sun.directional_shadow_split_1 = 0.22
	# The end of the day: a low, warm sun against the season's cool shade, and the picture darker
	# than the match's, so the menus' text reads over it.
	var look := Seasons.get_season(season).duplicate()
	look.sun_color = look.sun_color.lerp(Color(1.0, 0.62, 0.34), 0.62)
	look.sun_energy = look.sun_energy * 0.92
	look.sky_fill = look.sky_fill.lerp(Color(0.24, 0.32, 0.56), 0.55)
	look.sky_fill_energy = look.sky_fill_energy * 0.66
	look.haze = look.haze.lerp(Color(0.62, 0.40, 0.34), 0.5).darkened(0.25)
	look.exposure = look.exposure * 0.9
	Seasons.apply_light(look, _env, _sun)
	_env.background_mode = Environment.BG_SKY
	_env.glow_enabled = get_meta("bloom", true)
	_env.glow_intensity = 0.5
	_env.glow_hdr_threshold = 0.95
	_env.glow_blend_mode = Environment.GLOW_BLEND_MODE_SOFTLIGHT
	_env.fog_enabled = true
	_env.fog_mode = Environment.FOG_MODE_DEPTH
	_env.fog_density = 0.9
	_env.fog_depth_begin = 12.0
	_env.fog_depth_end = 75.0
	_env.fog_depth_curve = 0.8
	_env.fog_sky_affect = 0.0
	node.environment = _env
	_port.add_child(node)
	_port.add_child(_sun)
	_studio()
	_camera = Camera3D.new()
	_camera.keep_aspect = Camera3D.KEEP_HEIGHT
	_camera.far = 260.0
	_port.add_child(_camera)
	_camera.make_current()
	# The champion's own camera: nothing behind it, the same light.
	_near.world_3d = _port.find_world_3d()
	_near_camera = Camera3D.new()
	_near_camera.keep_aspect = Camera3D.KEEP_HEIGHT
	_near_camera.cull_mask = BODY_LAYER
	var bare: Environment = _env.duplicate()
	bare.background_mode = Environment.BG_CLEAR_COLOR
	bare.glow_enabled = false
	bare.fog_enabled = false
	_near_camera.environment = bare
	_near.add_child(_near_camera)
	_near_camera.make_current()
	_split()


## The sun over the camera's shoulder, a little to the side: the champion's face is lit and its
## shadow falls back into the picture.
func _aim_sun() -> void:
	var yaw := _spot.basis.get_euler().y
	_sun.rotation = Vector3(deg_to_rad(-24.0), yaw + deg_to_rad(-58.0), 0.0)
	_key.rotation = Vector3(deg_to_rad(-32.0), yaw + deg_to_rad(38.0), 0.0)
	_rim.rotation = Vector3(deg_to_rad(-28.0), yaw + deg_to_rad(200.0), 0.0)


## On the lane before blue's outer turret, facing the enemy: the turret, and the base past it,
## stand behind the champion.
func _pick_spot(built: Dictionary, f: PackedVector2Array) -> Transform3D:
	var outer := {}
	for st in built.structures:
		if st.team == "blue" and st.kind == "turret" and (outer.is_empty() or st.pos.distance_to(f[1]) < outer.pos.distance_to(f[1])):
			outer = st
	var p: Vector2 = outer.get("pos", f[0].lerp(f[1], 0.3))
	var lane: PackedVector2Array = built.lanes[clampi(int(outer.get("lane", 0)), 0, built.lanes.size() - 1)]
	# The lane's nearest point to the turret, then 9 m on along it.
	var best := 0
	for i in lane.size():
		if lane[i].distance_to(p) < lane[best].distance_to(p):
			best = i
	var q := _along(lane, p, 9.0 / MapView.U, f[0])
	var ahead := _along(lane, p, 11.0 / MapView.U, f[0])
	var dir := (ahead - q).normalized()
	var at := Vector3(q.x, 0.0, q.y) * MapView.U
	return Transform3D(Basis(Vector3.UP, atan2(dir.x, dir.y)), at)


## The point of `lane` `dist` units past the one nearest `from`, going away from `home`.
static func _along(lane: PackedVector2Array, from: Vector2, dist: float, home: Vector2) -> Vector2:
	var pts := lane.duplicate()
	if pts[0].distance_to(home) > pts[-1].distance_to(home):
		pts.reverse()
	var at := 0.0
	var best := INF
	var walked := 0.0
	for i in range(1, pts.size()):
		var c := Geometry2D.get_closest_point_to_segment(from, pts[i - 1], pts[i])
		if c.distance_to(from) < best:
			best = c.distance_to(from)
			at = walked + pts[i - 1].distance_to(c)
		walked += pts[i - 1].distance_to(pts[i])
	at += dist
	walked = 0.0
	for i in range(1, pts.size()):
		var d := pts[i - 1].distance_to(pts[i])
		if walked + d >= at:
			return pts[i - 1].lerp(pts[i], (at - walked) / maxf(d, 0.001))
		walked += d
	return pts[-1]


static func _road_dir(segs: PackedVector4Array, p: Vector2) -> Vector2:
	var m := p * MapView.U
	var best := INF
	var dir := Vector2(1, 0)
	for sg in segs:
		var a := Vector2(sg.x, sg.y)
		var b := Vector2(sg.z, sg.w)
		var d := m.distance_to(Geometry2D.get_closest_point_to_segment(m, a, b))
		if d < best and a != b:
			best = d
			dir = (b - a).normalized()
	return dir


## ---- The champion ------------------------------------------------------------------------------

## Put `who` there (a champion's name): it takes the last one's place once its model is ready.
func show_champion(who: String) -> void:
	_wanted = who


func _stand(who: String) -> void:
	if _body != null:
		_body.queue_free()
		_body = null
	_rig = {}
	champion = who
	var source: MftrModel = _model_for.call(who)
	if source == null:
		return
	_body = Node3D.new()
	var model: Node3D = source.instantiate()
	_body.add_child(model)
	var mesh: MeshInstance3D = model.get_node("Skeleton/Mesh")
	mesh.layers = BODY_LAYER
	var slots := source.surface_slots()
	for i in slots.size():
		var m := ShaderMaterial.new()
		m.shader = load("res://shaders/champion_model.gdshader")
		m.set_shader_parameter("slot", SLOTS.find(slots[i]))
		m.set_shader_parameter("team_accent", ALLY)
		m.set_shader_parameter("identity", _colors.get(who, Color(0.5, 0.5, 0.5)))
		m.set_shader_parameter("body_height", clampf(mesh.mesh.get_aabb().end.y, 0.4, 2.6))
		m.set_shader_parameter("cloud_receive", 0.0)
		var paint: ImageTexture = source.surface_paint(i)
		if paint != null:
			m.set_shader_parameter("paint", paint)
			m.set_shader_parameter("has_paint", true)
		mesh.set_surface_override_material(i, m)
	# Its shadow on the map's still, where the map's camera doesn't see the champion.
	var shadow: MeshInstance3D = mesh.duplicate()
	shadow.layers = 1
	shadow.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_SHADOWS_ONLY
	shadow.visible = layered
	mesh.get_parent().add_child(shadow)
	var skeleton: Skeleton3D = model.get_node("Skeleton")
	var life := FaceLife.new()
	_rig = {"skeleton": skeleton, "animator": source.new_animator(), "springs": Springs.attach(model, source),
		"life": life if life.setup(skeleton) else null, "shadow": shadow, "tall": mesh.mesh.get_aabb().end.y, "face": _face_of(skeleton), "wide": mesh.mesh.get_aabb().size.x}
	_place_body()
	for i in 12:
		_rig.animator.drive(skeleton, {"bare": true}, 0.0, 0.1)
	for v in _fits.keys():
		fit(v, _fits[v][0], _fits[v][1], _fits[v][3])
	shown_champion.emit(who)


## How high its face is (m), whatever it wears on its head.
static func _face_of(skeleton: Skeleton3D) -> float:
	var head := skeleton.find_bone("head")
	return skeleton.get_bone_global_rest(head).origin.y + 0.12 if head >= 0 else 1.6


func _here(on: bool) -> void:
	if _body != null and _body.visible != on:
		_body.visible = on
		_dirty = REDRAW


func _place_body() -> void:
	if _body == null or not _loaded:
		return
	if _body.get_parent() == null:
		_port.add_child(_body)
	_turn_to = 0.0
	_turned = 0.0
	_near_to = 0.0
	_body.transform = _spot
	_dirty = REDRAW


## ---- The camera ----------------------------------------------------------------------------------

## Frame `view` so that the champion stands between `top` and `bottom` of the picture (0-1).
## …at `side` of it, if given.
func fit(view: String, top: float, bottom: float, side := INF) -> void:
	var tall: float = maxf(2.0, _rig.get("tall", 2.0))
	var base: Dictionary = VIEWS[view]
	var lens := 2.0 * tan(deg_to_rad(base.fov) / 2.0)
	var far := tall / (maxf(bottom - top, 0.2) * lens)
	var aim := tall / 2.0 + ((top + bottom) / 2.0 - 0.5) * lens * far
	var flat := Vector2(base.at.x, base.at.z).normalized() * far
	var made := {"at": Vector3(flat.x, aim + 0.3, flat.y), "aim": aim, "side": base.side if side == INF else side, "fov": base.fov}
	_fits[view] = [top, bottom, made, side]
	if _name == view and made != _to:
		_head_for(made)


## Glide to a page's view.
func look(view: String) -> void:
	_name = view if VIEWS.has(view) else "home"
	var to: Dictionary = _fits[_name][2] if _fits.has(_name) else VIEWS[_name]
	if to != _to:
		_head_for(to)


func _head_for(to: Dictionary) -> void:
	_from = _view.duplicate()
	_to = to
	_glide = 0.0
	if layered:
		_glide = 1.0
		_view = _to.duplicate()
		_dirty = REDRAW


## ---- A closer look (the champion catalog, 28) ----------------------------------------------------

## Turn the champion by `angle` (radians), and come closer by `step` (0 the whole champion, 1 the
## face). Both ease in, and are undone when the page or the champion changes.
func turn(angle: float) -> void:
	_turn_to += angle


func closer(step: float) -> void:
	_near_to = clampf(_near_to + step, 0.0, 1.0)


## One of its moves, a different one each time.
func move() -> void:
	if _rig.is_empty():
		return
	_move = (_move + 1) % 5
	_rig.animator.pulse(_move - 1, 0)


var _turn_to := 0.0
var _turned := 0.0
var _near_to := 0.0
var _nearness := 0.0
var _move := -1


func _ease_look(delta: float) -> void:
	if _name != "champions":
		_turn_to = 0.0 if absf(_turned) < PI else _turn_to
		_near_to = 0.0
	var k := 1.0 - exp(-delta * 12.0)
	if absf(_turn_to - _turned) > 0.002:
		_turned = lerpf(_turned, _turn_to, k)
		if _body != null:
			_body.transform = _spot * Transform3D(Basis(Vector3.UP, _turned), Vector3.ZERO)
		if absf(_turn_to - _turned) <= 0.002:
			_dirty = REDRAW              # its shadow on the still
	if absf(_near_to - _nearness) > 0.002:
		_nearness = lerpf(_nearness, _near_to, k)
		if layered:
			_dirty = maxi(_dirty, 1)
	# Lit for the page: a warm key from the camera's side and a cool rim from behind, on the
	# champion alone. The other pages have less of both.
	var lit := 1.0 if _name == "champions" else 0.4
	if _key != null and not is_equal_approx(_key.light_energy, KEY_ENERGY * lit):
		_key.light_energy = move_toward(_key.light_energy, KEY_ENERGY * lit, delta * 2.0)
		_rim.light_energy = _key.light_energy / KEY_ENERGY * RIM_ENERGY


const KEY_ENERGY := 0.8
const RIM_ENERGY := 1.3
var _key: DirectionalLight3D
var _rim: DirectionalLight3D


func _studio() -> void:
	_key = DirectionalLight3D.new()
	_key.light_color = Color(1.0, 0.93, 0.84)
	_rim = DirectionalLight3D.new()
	_rim.light_color = Color(0.62, 0.78, 1.0)
	for l: DirectionalLight3D in [_key, _rim]:
		l.layers = 0xFFFFF
		l.light_cull_mask = BODY_LAYER
		l.light_energy = 0.0
		l.shadow_enabled = false
		l.sky_mode = DirectionalLight3D.SKY_MODE_LIGHT_ONLY
		_port.add_child(l)


func _place_camera() -> void:
	var k := _glide * _glide * (3.0 - 2.0 * _glide)
	if _glide < 1.0:
		for key in _to:
			_view[key] = lerp(_from[key], _to[key], k)
	elif _view != _to:
		_view = _to.duplicate()
	# The champion's front is +Z; seen from there its left is +X, the screen's left is -X.
	var sway := Vector3(sin(_t * 0.21) * 0.1, sin(_t * 0.16 + 1.0) * 0.04, 0.0) if not layered else Vector3.ZERO
	var at: Vector3 = _view.at
	var aim_y: float = _view.aim
	if _nearness > 0.0:
		var face: float = _rig.get("face", 1.6)
		var close := Vector3(at.x, 0.0, at.z).normalized() * maxf(1.5, float(_rig.get("wide", 1.0)) * 0.95)
		at = at.lerp(Vector3(close.x, face + 0.08, close.z), _nearness)
		aim_y = lerpf(aim_y, face - 0.12, _nearness)
	var eye := _spot * (at + sway)
	var aim := _spot * Vector3(0.0, aim_y, 0.0)
	_camera.fov = _view.fov
	_camera.look_at_from_position(eye, aim, Vector3.UP)
	# Turn until the champion stands at `side` of the screen.
	var aspect := float(_port.size.x) / maxf(_port.size.y, 1.0)
	var half := atan(tan(deg_to_rad(_view.fov) / 2.0) * aspect)
	_camera.rotate_object_local(Vector3.UP, atan(tan(half) * float(_view.side)))
	_near_camera.fov = _camera.fov
	_near_camera.transform = _camera.transform


## ---- Each frame ------------------------------------------------------------------------------------

## Stop drawing and keep the last picture.
var frozen := false:
	set(on):
		if on and not frozen:
			_port.render_target_update_mode = SubViewport.UPDATE_DISABLED
			_near.render_target_update_mode = SubViewport.UPDATE_DISABLED
		frozen = on


func _process(delta: float) -> void:
	if frozen or not _loaded:
		return
	_t += delta
	if _wanted != champion and _wanted != "":
		if _model_ready.call(_wanted):
			_stand(_wanted)
		else:
			_here(false)                  # still being built: nobody stands in for it
	elif _wanted != "":
		_here(true)
	if _glide < 1.0:
		_glide = minf(1.0, _glide + delta / GLIDE_S)
	if _dirty <= 0 or not layered:
		alpha = minf(1.0, alpha + delta / 0.8)
	_ease_look(delta)
	_due -= delta
	_elapsed += delta
	if _dirty <= 0 and _due > 0.0:
		return
	# Never faster than FPS, except while the camera glides: a pan at 30 judders.
	_due = maxf(_due + 1.0 / FPS, 0.0) if _glide >= 1.0 else 0.0
	_place_camera()
	if not _rig.is_empty():
		_rig.animator.drive(_rig.skeleton, {"bare": true}, 0.0, _elapsed)
		if _rig.life != null:
			_rig.life.tick(_rig.skeleton, _elapsed)
	if _air != null:
		# The motes stay past the champion: one a hand from the lens is a grey disc.
		_air.update(_elapsed, _spot * Vector3(0.0, 0.0, -24.0))
	_elapsed = 0.0
	_port.render_target_update_mode = SubViewport.UPDATE_ONCE if _dirty > 0 or not layered else SubViewport.UPDATE_DISABLED
	if layered:
		_near.render_target_update_mode = SubViewport.UPDATE_ONCE
	else:
		_watch_cost()
	_dirty = maxi(0, _dirty - 1)


## A whole picture that takes this computer too long comes apart into layers.
func _watch_cost() -> void:
	var ms := RenderingServer.viewport_get_measured_render_time_gpu(_port.get_viewport_rid())
	if ms <= 0.0 or alpha < 0.3:
		return
	# The quickest of a second's pictures: another program's work, or a shader's first use,
	# makes some of them slow anywhere.
	_cost = minf(_cost, ms) if _counted > 0 else ms
	_counted += 1
	if _counted >= 25:
		_counted = 0
		if _cost > TOO_SLOW_MS:
			_slow = true
			_split()
