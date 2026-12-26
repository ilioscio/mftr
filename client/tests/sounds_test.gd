extends SceneTree
## What the sound director says about facts a short match seldom shows (26 §6): gold, levels, a
## turret's warning, kills, deaths, structures. Uses the real banks, so an event without a sound
## fails too. Needs no server: godot --headless --path client --script res://tests/sounds_test.gd

const Sfx := preload("res://scripts/sfx.gd")
const Sounds := preload("res://scripts/sounds.gd")

var fails := 0
var sfx
var sounds
var own := {"level": 4, "gold": 500.0, "items": [0, 0], "ranks": [1, 1, 1, 0], "cooldowns": [0.0, 0.0, 0.0, 0.0], "recall": 0.0, "shield": 0.0}
var remotes := {}


## Stands in for the client: Lumen rides with W and calls with R.
class Kits:
	func action_info(champion: String, action: String) -> Dictionary:
		return {"shape": {"w": "ride", "r": "call"}.get(action, "line") if champion == "Lumen" else "line"}


## Stands in for the client while someone winds up an ultimate: nothing in the air yet.
class Winding:
	var walls := []
	func action_info(champion: String, _action: String) -> Dictionary:
		return {"Quill": {"shape": "beam", "radius": 0.7, "reach": 17.0}, "Marrow": {"shape": "area", "radius": 3.25, "reach": 7.0},
			"Vesper": {"shape": "support", "radius": 0.0, "reach": 0.0}}.get(champion, {})
	func fixtures() -> Array: return walls
	func missiles() -> Array: return []
	var circles := []
	func areas() -> Array: return circles
	func strikes() -> Array: return []
	func beams() -> Array: return []


func _init() -> void:
	_run.call_deferred()


func _say(ok: bool, what: String) -> void:
	fails += 0 if ok else 1
	print("%s  %s" % ["PASS" if ok else "FAIL", what])


func _rest(ms: int) -> void:
	var t := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t < ms:
		await process_frame


## Everything that makes a sound now: [player, bus, where it is].
func _sounding() -> Array:
	var out := []
	for p in sfx.find_children("*", "AudioStreamPlayer", true, false) + sfx.find_children("*", "AudioStreamPlayer3D", true, false):
		if p.playing and not p.stream_paused:
			out.append(p)
	return out


func _tone(hz: float, db: float) -> AudioStreamWAV:
	var w := AudioStreamWAV.new()
	w.format = AudioStreamWAV.FORMAT_16_BITS
	w.mix_rate = 44100
	var b := PackedByteArray()
	b.resize(44100 * 2)
	for i in 44100:
		b.encode_s16(i * 2, int(32767.0 * db_to_linear(db) * sin(TAU * hz * i / 44100.0)))
	w.data = b
	w.loop_mode = AudioStreamWAV.LOOP_FORWARD
	w.loop_end = 44100
	return w


## The bus of the voice playing `key`, which then stops.
func _voice_bus(key: String) -> String:
	for v in sfx._voices:
		if v.playing and v.get_meta("key", "") == key:
			v.stop()
			return v.bus
	return ""


## A loud warning turns what we do down, but never off (it once took 40 dB).
func _ducking() -> void:
	var at := AudioServer.get_bus_index("Own")
	var ear := AudioEffectCapture.new()
	AudioServer.add_bus_effect(at, ear)
	var players := []
	var heard := []
	for c in [["Own", 441.0, -20.0], ["Warning", 300.0, -3.0]]:
		var p := AudioStreamPlayer.new()
		p.stream = _tone(c[1], c[2])
		p.bus = c[0]
		root.add_child(p)
		p.play()
		players.append(p)
		await _rest(600)
		ear.clear_buffer()
		var top := 0.0
		for i in 60:
			await process_frame
			for v in ear.get_buffer(ear.get_frames_available()):
				top = maxf(top, absf(v.x))
			if i > 5 and top > 0.0:
				break
		heard.append(linear_to_db(maxf(top, 0.00001)))
	for p in players:
		p.queue_free()
	AudioServer.remove_bus_effect(at, AudioServer.get_bus_effect_count(at) - 1)
	var down: float = heard[0] - heard[1]
	_say(down > 6.0 and down < 13.0, "a warning turns our own sounds down %.1f dB" % down)


## A paused match is silent, bed and all, and goes on where it was; the menus still click.
func _pausing() -> void:
	for p in sfx._voices + sfx._flat:
		p.stop()
	for p in sfx._beds.values():
		p.queue_free()
	sfx._beds.clear()
	sfx.bed("air.day", 1.0)
	var long: Array = sfx.bank("structure.fall")
	sfx.listen(Vector3.ZERO, Basis())
	var voice = sfx.play("fall", long, Vector3.ZERO, {"bus": "World"})
	sfx.play_flat("match.begin")
	await _rest(200)
	var under_way := _sounding()
	_say(under_way.size() == 3, "a voice, a bed and one of the announcer's under way (%s)" % [under_way.map(func(p): return p.get_meta("key", "bed"))])
	Engine.time_scale = 0.0
	sfx.hold(true)
	await _rest(50)
	var at := under_way.map(func(p): return p.get_playback_position())
	_say(_sounding().is_empty(), "paused, nothing sounds")
	sfx._recent.clear()
	for i in 3:
		sfx.play_flat("ui.click")
		await _rest(80)
		var now := _sounding()
		_say(not now.is_empty() and now.all(func(p): return p.bus == Sfx.INTERFACE_BUS and p.get_meta("key") == "ui.click"), "click %d of the menu, alone" % (i + 1))
	sfx.play_flat("death.own", "Warning")
	var started: int = sfx.started
	await _rest(300)
	_say(started == sfx.started, "what happens as it stops waits")
	var held := under_way.map(func(p): return p.get_playback_position())
	_say(range(at.size()).all(func(i): return absf(held[i] - at[i]) < 0.05), "all where it was (%s, then %s)" % [at, held])
	Engine.time_scale = 1.0
	sfx.hold(false)
	_say(sfx.started == started + 1, "and is heard after")
	await _rest(200)
	var after := under_way.map(func(p): return p.get_playback_position())
	var on := range(3).all(func(i): return under_way[i].playing and not under_way[i].stream_paused and after[i] != at[i])
	_say(on, "everything goes on (%s, then %s)" % [at, after])


## Whether just `event` is noted when `what` happens.
func check(event: String, what: Callable) -> void:
	sfx._recent.clear()
	what.call()
	var heard: Array = sfx._recent.keys()
	var ok := heard == ([event] if event != "" else [])
	fails += 0 if ok else 1
	print("%s  %s (heard %s)" % ["PASS" if ok else "FAIL", event if event != "" else "silence", heard])


func _frame() -> void:
	sounds.frame(0.1, "playing", own.duplicate(true), Vector3.ZERO, remotes.duplicate(true), false)


func _us(change: Dictionary) -> void:
	own.merge(change, true)
	_frame()


func _unit(kind: String, ally := false, more := {}) -> Dictionary:
	return {"kind": kind, "ally": ally, "plates": 0, "recalling": false, "shield": 0.0, "champion": "", "minion_kind": "melee"}.merged(more, true)


func _run() -> void:
	sfx = Sfx.new()
	root.add_child(sfx)
	sfx.load_banks(ProjectSettings.globalize_path("res://").path_join("../art"))
	for i in 1200:
		if not sfx._waiting:   # all of them: they come in a few a frame
			break
		await process_frame
	sounds = Sounds.new()
	root.add_child(sounds)
	sounds.setup(sfx, null, {"weather": "clear"}, func(id): return Vector3(id, 0, 0))
	remotes = {3: _unit("turret"), 4: _unit("champion"), 5: _unit("champion", true), 6: _unit("minion"),
		7: _unit("minion", false, {"minion_kind": "siege"}), 8: _unit("turret", true)}
	_frame()
	_frame()
	check("", _frame)
	check("level.up", _us.bind({"level": 5}))
	check("ability.rank", _us.bind({"ranks": [2, 1, 1, 0]}))
	check("unit.low", _us.bind({"health": 250.0, "max_health": 1000.0}))
	check("", _us.bind({"health": 200.0, "max_health": 1000.0}))
	check("", _us.bind({"health": 350.0, "max_health": 1000.0}))
	check("", _us.bind({"health": 250.0, "max_health": 1000.0}))
	check("", _us.bind({"health": 900.0, "max_health": 1000.0}))
	check("unit.low", _us.bind({"health": 250.0, "max_health": 1000.0}))
	check("", _us.bind({"health": 900.0, "max_health": 1000.0}))
	# A stun is heard whatever it came from, and once if the shot that did it has already told.
	check("cc.hard", func():
		_us({"stunned": true})
		sounds._t += 0.2
		_us({}))
	check("", _us.bind({"stunned": false}))
	sfx.play("Rook/cc.hard", sfx.bank("cc.hard"), Vector3(1, 0, 0))
	_us({"rooted": true})
	sounds._t += 0.2
	_us({})
	var twice: bool = sfx._recent.has("cc.hard")
	fails += 0 if not twice else 1
	print("%s  a stun told by its shot isn't told again" % ("FAIL" if twice else "PASS"))
	_us({"rooted": false})
	# Under steady fire the blows on us thin out; a big one is still heard, and so is one after a rest.
	sounds._t += 60.0
	sfx._clock += 60.0
	var heard := []
	for i in 40:   # six seconds, a blow every 0.15 s
		var before: float = sounds._hurt
		sounds._hurts(0.2 if i == 30 else 0.03, Vector3.ZERO)
		heard.append(sounds._hurt != before)
		sounds._t += 0.15
		sfx._clock += 0.15
	var n: int = heard.count(true)
	sounds._t += 6.0
	var was_at: float = sounds._hurt
	sounds._hurts(0.03, Vector3.ZERO)
	var thins: bool = heard[0] and heard[30] and n >= 6 and n <= 14 and sounds._hurt != was_at and sounds._fire < 1.2
	fails += 0 if thins else 1
	print("%s  steady fire thins out (%d of 40 blows heard)" % ["PASS" if thins else "FAIL", n])
	check("shop.buy", _us.bind({"items": [7, 0], "gold": 200.0}))
	check("shop.sell", _us.bind({"items": [0, 0], "gold": 400.0}))
	check("gold.gain", sounds.notice.bind({"kind": "reward", "gold": 21.0}, 1))
	check("gold.big", sounds.notice.bind({"kind": "reward", "gold": 300.0}, 1))
	check("kill.own", sounds.notice.bind({"kind": "died", "unit": 4, "killer": 1}, 1))
	check("kill.multi", sounds.notice.bind({"kind": "died", "unit": 4, "killer": 1}, 1))
	check("kill.enemy", sounds.notice.bind({"kind": "died", "unit": 5, "killer": 4}, 1))
	check("kill.ally", sounds.notice.bind({"kind": "died", "unit": 4, "killer": 5}, 1))
	check("death.own", sounds.notice.bind({"kind": "died", "unit": 1, "killer": 4}, 1))
	check("minion.death", sounds.notice.bind({"kind": "died", "unit": 6, "killer": 1}, 1))
	check("minion.siege.death", sounds.notice.bind({"kind": "died", "unit": 7, "killer": 1}, 1))
	# The enemy turret at x = 3 shoots at us at the origin, then past us.
	sfx._recent.clear()
	sounds.bolt({"owner": 3, "dir": Vector2(0, 1)}, Vector3(3, 1, 0))
	var past: bool = sfx._recent.has("turret.warn")
	var shot_past := _voice_bus("turret.shot")
	sfx._recent.clear()
	sounds.bolt({"owner": 3, "dir": Vector2(-1, 0)}, Vector3(3, 1, 0))
	var at_us: bool = sfx._recent.has("turret.warn")
	var shot_at_us := _voice_bus("turret.shot")
	fails += 0 if at_us and not past else 1
	print("%s  turret.warn only when it is aimed at us" % ("PASS" if at_us and not past else "FAIL"))
	_say(shot_past == "World" and shot_at_us == "Own", "a turret's shot at us is ours to hear (%s, %s past us)" % [shot_at_us, shot_past])
	check("structure.fall", func():
		remotes.erase(3)
		_frame())
	# A boulder's roll is broken off when it bursts; the one farther away (another Cairn's) rolls on.
	var ours = sfx.play("Cairn/q.release", sfx.bank("structure.fall"), Vector3(1, 0, 0))
	sfx._recent.clear()
	var theirs = sfx.play("Cairn/q.release", sfx.bank("structure.fall"), Vector3(6, 0, 0))
	sounds.ending("Cairn", ["q.detonate", "*.detonate"], Vector3(2, 0, 0))
	await create_timer(0.4).timeout
	var cut: bool = ours != null and theirs != null and not ours.playing and theirs.playing
	fails += 0 if cut else 1
	print("%s  a boulder's burst ends its own roll" % ("PASS" if cut else "FAIL"))
	# So does a beam cut short, but not the echo of one that ran its time.
	var roar = sfx.play("Quill/r.release", sfx.bank("structure.fall"), Vector3(1, 0, 0))
	sfx.hush_near("Quill/r.release", Vector3(1, 0, 0), 60.0)
	await create_timer(0.3).timeout
	var stays: bool = roar != null and roar.playing
	sounds.beam_over("Quill", "r", Vector3(1, 0, 0))
	await create_timer(0.3).timeout
	fails += 0 if stays and not roar.playing else 1
	print("%s  a beam cut short takes its roar with it" % ("PASS" if stays and not roar.playing else "FAIL"))
	_aimed()
	print("sounds: %d failures" % fails)
	# A stream still playing when the engine quits is reported as leaked.
	for p in sfx.get_children():
		if p.has_method("stop"):
			p.stop()
	for i in 30:
		await process_frame
	await _pausing()
	await _ducking()
	quit(1 if fails > 0 else 0)


## What an enemy sends at us (we stand at the origin) is told from what passes.
func _aimed() -> void:
	var at := {"side": "enemy", "champion": "Rook", "action": "q2"}
	var shot := at.merged({"pos": Vector2(800, 40), "dir": Vector2(-1, 0), "radius": 60.0})
	var area := at.merged({"center": Vector2(200, 0), "radius": 220.0})
	var cone := at.merged({"at": Vector2(300, 0), "dir": Vector2(-1, 0), "shape": "cone", "radius": 400.0, "angle": 1.0})
	var far := Vector3(8, 0, 0)
	for c in [
		["a shot at us", true, [shot], [], []],
		["one that passes", false, [shot.merged({"pos": Vector2(800, 400)}, true)], [], []],
		["one that flies away", false, [shot.merged({"dir": Vector2(1, 0)}, true)], [], []],
		["an ally's", false, [shot.merged({"side": "ally"}, true)], [], []],
		["another ability's", false, [shot.merged({"action": "w"}, true)], [], []],
		["an area over us", true, [], [area], []],
		["an area beside us", false, [], [area.merged({"center": Vector2(900, 0)}, true)], []],
		["a blow wound up at us", true, [], [], [cone]],
		["a blow wound up the other way", false, [], [], [cone.merged({"dir": Vector2(1, 0)}, true)]],
	]:
		var ok: bool = sounds.aimed("Rook", "q2.release", far, c[2], c[3], c[4], []) == c[1]
		fails += 0 if ok else 1
		print("%s  aimed at us: %s" % ["PASS" if ok else "FAIL", c[0]])
	var later: Dictionary = sounds.place("r2.release", false, "Rook", far)
	var ult: bool = later.rank >= Sfx.ULTIMATE and later.has("reach")
	fails += 0 if ult else 1
	print("%s  an ultimate's later stage carries like its first" % ("PASS" if ult else "FAIL"))
	# Another Marrow at x = 8: what she does is hers, what we do is ours.
	remotes[9] = _unit("champion", false, {"champion": "Marrow", "pos": Vector2(800, 0)})
	_frame()
	# A dash held ground refuses (Kedge) is a warning to whoever it happens to, whosever ground it is.
	var refused: Array = [sounds.place("e.held", false, "Kedge", Vector3(0.5, 0, 0)).bus, sounds.place("e.held", true, "Kedge", Vector3(0.5, 0, 0)).bus,
		sounds.place("e.held", false, "Kedge", far).bus]
	var told: bool = refused == ["Warning", "Warning", "Own"]
	fails += 0 if told else 1
	print("%s  a refusal is told to whom it happens (%s)" % ["PASS" if told else "FAIL", refused])
	var mine: String = sounds.place("q.cast", true, "Marrow", Vector3(0.5, 0, 0)).bus
	var hers: String = sounds.place("e.expire", true, "Marrow", far).bus
	fails += 0 if mine == "Own" and hers == "Abilities" else 1
	print("%s  the other Marrow's sounds aren't ours" % ("PASS" if mine == "Own" and hers == "Abilities" else "FAIL"))
	var hit: bool = sounds.aimed("Rook", "q.impact", Vector3(0.5, 1, 0), [], [], [], [])
	var miss: bool = sounds.aimed("Rook", "q.impact", far, [shot], [], [], [])
	fails += 0 if hit and not miss else 1
	print("%s  a hit on us, not one beside us" % ("PASS" if hit and not miss else "FAIL"))
	_winding()
	# A friend inside us, or calling and throwing us, is ours to hear; what they do elsewhere is theirs.
	sounds.client = Kits.new()
	var here := Vector3(0.5, 1, 0)
	var held := true
	for c in [["Lumen", "w.enter", here, "Own"], ["Lumen", "r.start", here, "Own"], ["Lumen", "r2.fire", here, "Own"],
			["Lumen", "w.start", far, "Abilities"], ["Lumen", "q.release", here, "Abilities"], ["Cairn", "w.start", here, "Abilities"]]:
		held = held and sounds.place(c[1], false, c[0], c[2]).bus == c[3]
	sounds.client = null
	fails += 0 if held else 1
	print("%s  being ridden, called and thrown are ours to hear" % ("PASS" if held else "FAIL"))


## An ultimate wound up at us is a warning before anything flies; a stolen one is the thief's.
func _winding() -> void:
	var w := Winding.new()
	sounds.client = w
	var there := Vector3(8, 1.2, 0)
	var turned := {"champion": "Quill", "pos": Vector2(800, 0), "windup_dir": Vector2(-1, 0), "windup_slot": 3}
	for c in [
		["wound up at us", "Quill", turned, "Warning"],
		["wound up past us", "Quill", turned.merged({"windup_dir": Vector2(-0.8, 0.6)}, true), "Abilities"],
		["wound up by a friend", "Quill", turned.merged({"ally": true}, true), "Abilities"],
		["another ability wound up at us", "Quill", turned.merged({"windup_slot": 0}, true), "Abilities"],
		["one that may land on us", "Marrow", turned.merged({"champion": "Marrow"}, true), "Warning"],
		["one that lands on nobody", "Vesper", turned.merged({"champion": "Vesper"}, true), "Abilities"],
		["one stolen from a friend's champion", "Quill", turned.merged({"champion": "Ember", "lent": true}, true), "Warning"],
	]:
		remotes = {9: _unit("champion", false, c[2])}
		_frame()
		var bus: String = sounds.place("r.cast", false, c[1], there).bus
		fails += 0 if bus == c[3] else 1
		print("%s  an ultimate %s (%s)" % ["PASS" if bus == c[3] else "FAIL", c[0], bus])
	# Our own, stolen from us and turned on us, isn't ours.
	var bus: String = sounds.place("r.cast", true, "Quill", there).bus
	fails += 0 if bus == "Warning" else 1
	print("%s  our own ultimate, stolen (%s)" % ["PASS" if bus == "Warning" else "FAIL", bus])
	remotes = {9: _unit("champion", false, {"champion": "Cairn", "pos": Vector2(800, 0)})}
	_frame()
	var wall := {"ours": false, "kind": "wall", "champion": "Cairn", "action": "r", "a": Vector2(800, 0), "b": Vector2(-600, 50), "radius": 60.0, "until_up": 0.4}
	for c in [["under us", wall, "Warning"], ["elsewhere", wall.merged({"b": Vector2(800, 1400)}, true), "Abilities"]]:
		w.walls = [c[1]]
		bus = sounds.place("r.fire", false, "Cairn", there).bus
		fails += 0 if bus == c[2] else 1
		print("%s  a wall coming up %s (%s)" % ["PASS" if bus == c[2] else "FAIL", c[0], bus])
	# A circle beside us that we're thrown into goes on as a warning.
	remotes = {9: _unit("champion", false, {"champion": "Marrow", "pos": Vector2(800, 0)})}
	_frame()
	var circle := {"side": "enemy", "champion": "Marrow", "action": "r", "center": Vector2(900, 0), "radius": 325.0}
	w.circles = [circle]
	var how: Dictionary = sounds.place("r.release", false, "Marrow", there)
	var voice = sfx.play("Marrow/r.release", sfx.bank("structure.fall"), there, how)
	sounds.follow(voice, "Marrow", "r.release", there, how)
	_frame()
	var first: String = voice.bus
	w.circles = [circle.merged({"center": Vector2(200, 0)}, true)]
	_frame()
	var moved: bool = first == "Abilities" and voice.bus == "Warning"
	fails += 0 if moved else 1
	print("%s  a circle we end up in becomes a warning (%s, then %s)" % ["PASS" if moved else "FAIL", first, voice.bus])
