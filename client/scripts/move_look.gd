extends Node
## A look at a move before it's taken (20 §8.2): the champion on the creator's stage plays it, over
## and over, while it's pointed at. The move is forged on the champion's own bones by a worker
## (`MftrCreator.look_at_move`, some 70 ms), so pointing never holds the screen up; until it's
## there the champion stands as it was. An attack brings its stance and its weapons, so a figure of
## its own stands in for the champion's.
##
## Not a match: the timing, reach and effects are the move's own, on a stage a few steps wide.

const Vfx := preload("res://scripts/vfx.gd")
const KITS := ["flare", "burst", "ring", "dust", "slash", "flash", "crack", "pillar", "shock", "rocks", "rain",
	"vortex", "embers", "shards", "smoke", "motes", "fire", "lightning", "ice", "fangs", "slabs"]
const METERS := 0.01
const ACTIONS := {"q": 0, "w": 1, "e": 2, "r": 3}
## How bright effects are here, of the match's: the camera is far closer, and glows would fill it.
const LIGHT := 0.45
## The stage's reach ahead (m): shots end here, areas land here at most.
const REACH := 2.1
const LEAP := 1.1       # and dashes (both shorter on a narrow stage)
const LEAD := 0.3      # standing before the first beat (s)
const REST := 0.9      # and after the last

var screen: Control                  # the creator's
var fx: Node3D
var _want := ["", ""]                # slot, move ("" for none)
var _on := ["", ""]                  # what's playing
var _anim = null
var _skeleton: Skeleton3D = null
var _figure: Node3D = null           # an attack's
var _doubles: Array[Dictionary] = []
var _table := {}
var _beats: Array[Dictionary] = []
var _beat := 0
var _t := 0.0
var _fired := false
var _landed := false
var _later: Array[Dictionary] = []   # {in, do}
var _shot := {}                      # {node, from, to, t, time, done}
var _ahead := 0.0                    # how far a dash has carried the champion (m)
var _color := Color.WHITE


## Play move `id` as `slot`'s; "" stops.
func point(slot: String, id: String) -> void:
	_want = [slot, id] if id != "" else ["", ""]


## What's playing ("" for nothing), for the tests.
func playing() -> String:
	return _on[1]


## The champion was rebuilt: its bones are new.
func reset() -> void:
	_stop()


## Pose the champion for this frame. False if it's not ours to pose.
func tick(dt: float) -> bool:
	if _want != _on:
		if _want[1] == "":
			_stop()
		elif screen.creator.look_at_move(_want[0], _want[1]):
			_start()
	if _anim == null:
		return false
	_play(dt)
	return true


func _start() -> void:
	_stop()
	_on = _want.duplicate()
	var model: MftrModel = screen.creator.move_look(_on[0], _on[1])
	if model == null or screen._skeleton == null:
		return
	_skeleton = screen._skeleton
	if _on[0] == "attack":
		_figure = screen.dress(model)
		_figure.rotation = screen._model_node.rotation
		screen._pivot.add_child(_figure)
		screen._model_node.visible = false
		_skeleton = _figure.get_node("Skeleton")
	_anim = model.new_animator()
	ready_effects()
	_color = screen.creator.signature_color()
	_table.clear()
	for e in model.vfx():
		if not _table.has(e.event):
			_table[e.event] = []
		_table[e.event].append(e)
	_beats.clear()
	if _on[0] == "attack":
		for v in 2:
			_beats.append({"kind": "attack", "stage": v, "action": "attack", "windup": 0.32, "melee": not _table.has("attack.projectile")})
	else:
		var info: Dictionary = screen.creator.move_info(_on[0], _on[1])
		_add_beat(info, 0)
		for i in info.get("steps", []).size():
			_add_beat(info.steps[i], i + 1)
		# White-hot only where it would be: with the passive that heats it, or none to choose yet.
		if info.has("hot") and screen.creator.passive() in ["", "furnace"]:
			_add_beat(info.hot, 3)
	_beat = 0
	_begin(-LEAD)


## The effects' player, made with the step rather than at the first look (its shaders take a
## moment).
func ready_effects() -> void:
	if fx == null or not is_instance_valid(fx):
		fx = Vfx.new()
		fx.light = LIGHT
		screen._viewport.add_child(fx)      # its particles are the world's
		fx.warm()


func _add_beat(e: Dictionary, stage: int) -> void:
	var b := e.duplicate()
	b.stage = stage
	b.action = _on[0] + ("" if stage == 0 else str(stage + 1))
	b.windup = float(e.get("windup", 0.0))
	_beats.append(b)


func _begin(t: float) -> void:
	_t = t
	_fired = false
	_landed = false


func _stop() -> void:
	_on = ["", ""]
	_anim = null
	_later.clear()
	if not _shot.is_empty():
		_shot.node.queue_free()
		_shot = {}
	for d in _doubles:
		d.node.queue_free()
	_doubles.clear()
	if _figure != null:
		_figure.queue_free()
		_figure = null
	if is_instance_valid(screen._model_node):
		screen._model_node.visible = true
		screen._model_node.position.z = 0.0
	_ahead = 0.0


func _exit_tree() -> void:
	_later.clear()


func _play(dt: float) -> void:
	_t += dt
	var b: Dictionary = _beats[_beat]
	var slot: int = ACTIONS.get(_on[0], -1)
	var unit := {}
	var windup: float = b.windup
	var dash := _dash_time(b)
	if _t >= 0.0 and _t < windup:
		unit = _unit(b, "windup")
		unit.anim_progress = _t / windup
	elif _t >= windup:
		if not _fired:
			_fired = true
			_fire(b)
			if windup <= 0.0 and dash <= 0.0:
				_anim.pulse(slot, b.stage)
		var since := _t - windup
		if since < dash:
			unit = {"dashing": true, "dash_slot": slot}
			_ahead = lerpf(0.0, minf(float(b.get("range", 0.0)) * METERS, LEAP * _room()), since / dash)
		else:
			if dash > 0.0 and not _landed:
				_landed = true
				_effect(b.action, "land", Vector3(0, 0, _ahead))
				if b.kind == "lunge":
					_anim.pulse(slot, b.stage)
					_effect(b.action, "impact", Vector3(0, 0.9, _ahead + 0.7))
			if windup > 0.0 and since < _tail(b):
				unit = _unit(b, "follow")
		if since > dash + _tail(b):
			var last := _beat == _beats.size() - 1
			_beat = 0 if last else _beat + 1
			_begin(-REST if last else -0.12)
	# Back to their mark, once the last beat is over.
	if _t < 0.0 and _beat == 0:
		_ahead = move_toward(_ahead, 0.0, dt * 2.5)
		if _t > -REST + 0.35:
			for d in _doubles:
				d.node.queue_free()
			_doubles.clear()
	var node: Node3D = _figure if _figure != null else screen._model_node
	node.position.z = _ahead
	_anim.drive(_skeleton, unit, 0.0, dt)
	for d in _doubles:
		d.anim.drive(d.node.get_node("Skeleton"), {}, 0.0, dt)
	_step(dt)


## How much of the stage there is ahead: all of it, or less in a narrow window.
func _room() -> float:
	var s: Vector2 = screen._viewport.size
	return clampf(s.x / maxf(s.y, 1.0) - 0.05, 0.35, 1.0)


func _unit(b: Dictionary, phase: String) -> Dictionary:
	if b.kind == "attack":
		return {"anim_action": "attack", "anim_variant": b.stage + 1, "anim_phase": phase}
	return {"anim_action": "cast", "anim_slot": ACTIONS[_on[0]], "anim_stage": b.stage, "anim_phase": phase}


func _dash_time(b: Dictionary) -> float:
	if b.kind == "dash" or b.kind == "lunge":
		return clampf(float(b.get("range", 0.0)) / maxf(float(b.get("speed", 1000.0)), 1.0), 0.12, 0.7)
	return 0.0


## How long a beat goes on once it has fired (s): its clip to the end, a beam's channel.
func _tail(b: Dictionary) -> float:
	var clip: String = ["attack_1", "attack_2"][b.stage] if b.kind == "attack" else b.action
	var length: float = _anim.clip_length(clip)
	if length < 0.0:
		clip = _on[0]
		length = _anim.clip_length(clip)
	var rest := 0.45
	if length > 0.0:
		rest = clampf(length - maxf(_anim.clip_marker(clip, "fire"), 0.0), 0.35, 1.4)
	return maxf(rest, float(b.get("channel", 0.0)))


## What leaves the hands as beat `b` fires, on the stage's few steps.
func _fire(b: Dictionary) -> void:
	var spot := Vector3(0, 0, _ahead + minf(float(b.get("range", 0.0)) * METERS, REACH * _room()))
	var chest := Vector3(0, 1.1, _ahead + 0.35)
	var radius := minf(float(b.get("radius", 60.0)) * METERS, 1.5)
	match b.kind:
		"attack", "line":
			_effect(b.action, "fire", chest)
			_effect(b.action, "release", chest)
			if b.kind == "attack" and b.melee:
				_effect(b.action, "impact", Vector3(0, 0.9, 0.9))
			else:
				_shoot(b.action, chest, clampf(float(b.get("speed", 1600.0)) * METERS, 2.5, 9.0), radius)
		"beam":
			_effect(b.action, "fire", chest)
			_effect(b.action, "release", chest)
			for i in 5:
				_in(float(b.get("channel", 1.0)) * i / 5.0, func(): _effect(b.action, "impact", Vector3(0, 0.9, REACH * _room())))
		"area", "nova":
			var at := spot if b.kind == "area" else Vector3(0, 0, _ahead)
			_effect(b.action, "fire", chest)
			_effect(b.action, "release", chest)
			_effect(b.action, "telegraph", at, radius)
			_in(float(b.get("delay", 0.0)), func(): _effect(b.action, "detonate", at, radius))
		"strike":
			var out := Vector3(0, 0.1, _ahead + clampf(float(b.get("range", 200.0)) * METERS - radius, 0.0, 1.6))
			_effect(b.action, "fire", out, radius)
			_effect(b.action, "slam", out, radius)
			_effect(b.action, "impact", out + Vector3(0, 0.8, 0.3))
		"wall", "tunnel", "mirror", "mist":
			_effect(b.action, "fire", chest)
			_in(float(b.get("delay", 0.0)), func(): _effect(b.action, "rise", spot, 0.9))
			_effect(b.action, "enter", Vector3(0, 0, _ahead + 0.6), radius)
			_in(0.4, func(): _effect(b.action, "exit", spot, radius))
		"dash", "lunge":
			_effect(b.action, "fire", Vector3(0, 0.1, _ahead))
			_effect(b.action, "start", Vector3(0, 0.1, _ahead))
		"blink", "trade":
			_effect(b.action, "fire", Vector3(0, 0.9, _ahead))
			_effect(b.action, "swap", Vector3(0, 0.9, _ahead))
			_ahead = 0.0 if _ahead > 0.3 else 0.9 * _room()
			_effect(b.action, "land", Vector3(0, 0.1, _ahead))
		"effigy":
			_effect(b.action, "fire", Vector3(0, 0.9, 0))
			var count := int(b.get("count", 1))
			for i in mini(count, 3):
				_double([Vector3(0.85, 0, 0.35), Vector3(-0.85, 0, 0.35), Vector3(0, 0, -0.9)][i])
		_:
			_effect(b.action, "fire", Vector3(0, 0.9, _ahead), radius)
			_effect(b.action, "empower", Vector3(0, 0.9, _ahead), radius)
			_effect(b.action, "start", Vector3(0, 0.1, _ahead), radius)


## A likeness of the champion at `at`, standing.
func _double(at: Vector3) -> void:
	if screen._model == null or _doubles.size() >= 3:
		return
	var node: Node3D = screen.dress(screen._model)
	node.position = at
	screen._pivot.add_child(node)
	_doubles.append({"node": node, "anim": screen._model.new_animator()})
	_effect(_on[0], "rise", at)


func _effect(action: String, phase: String, at: Vector3, radius := 0.0) -> void:
	for key in [action + "." + phase, action.left(1) + "." + phase if action != "attack" else "", "*." + phase]:
		if _table.has(key):
			for e in _table[key]:
				if e.kit in KITS:
					fx.play(e, screen._pivot.global_transform * at, screen._pivot.global_basis.z, radius)
			return


func _shoot(action: String, from: Vector3, speed: float, radius: float) -> void:
	if not _shot.is_empty():
		_shot.node.queue_free()
	var node := Node3D.new()
	node.position = from
	node.rotation.y = -PI / 2.0      # a missile's front is +X, the champion's +Z
	screen._pivot.add_child(node)
	var ball := MeshInstance3D.new()
	var sphere := SphereMesh.new()
	sphere.radius = clampf(radius * 0.35, 0.05, 0.16)
	sphere.height = sphere.radius * 2.0
	ball.mesh = sphere
	var ramp: PackedColorArray = [_color.lightened(0.4), _color, _color.darkened(0.4)]
	var own := false
	for key in [action + ".projectile", action.left(1) + ".projectile", "attack.projectile" if action == "attack" else ""]:
		if _table.has(key):
			for e in _table[key]:
				fx.decorate(node, e, radius, 0.0)
				ramp = e.ramp
			own = true
			break
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.albedo_color = ramp[mini(1, ramp.size() - 1)]
	ball.material_override = mat
	node.add_child(ball)
	ball.visible = not own or not action.begins_with("attack")
	var to := Vector3(from.x, from.y, from.z + REACH * _room())
	_shot = {"node": node, "from": from, "to": to, "t": 0.0, "time": REACH * _room() / speed, "action": action}


func _in(seconds: float, do: Callable) -> void:
	if seconds <= 0.0:
		do.call()
	else:
		_later.append({"in": seconds, "do": do})


func _step(dt: float) -> void:
	for l in _later.duplicate():
		l["in"] -= dt
		if l["in"] <= 0.0:
			_later.erase(l)
			l["do"].call()
	if not _shot.is_empty():
		_shot.t += dt
		_shot.node.position = _shot.from.lerp(_shot.to, minf(_shot.t / _shot.time, 1.0))
		if _shot.t >= _shot.time:
			_effect(_shot.action, "impact", _shot.to)
			_shot.node.queue_free()
			_shot = {}
