## The sound player and the mix (26 §7). Decoded sounds come from `mftr-pack` as PCM: a champion's
## with its model (`MftrModel.sounds()`), the game's own banks here (`bank`). Nothing in this file
## knows the game's rules; `sounds.gd` decides what is heard.
##
## Every sound in the world is a one-shot voice whose loudness and dullness this script sets from
## its distance to what the camera looks at: full on screen, then quickly softer and darker, and
## past a point not started at all. When voices run out, or one kind of sound piles up, the least
## important one gives way.
extends Node3D

## Under Master, with their volumes in Settings.
const EFFECTS_BUS := "Effects"
const INTERFACE_BUS := "Interface"
const AMBIENCE_BUS := "Ambience"
## What ducks under what: [the bus it listens to, threshold dB, ratio]. What others do makes room
## for abilities, and those for what you do. A bus mixes after the ones added later than it, so a
## bus listens to a later one.
const DUCKS := [
	["World", "Abilities", -30.0, 3.0],
	["Attacks", "Abilities", -28.0, 2.5],
	["Abilities", "Own", -26.0, 1.8],
	[AMBIENCE_BUS, "Own", -34.0, 2.5],
	# A stun on us or our life running out: everything else steps back for it, our own blows too,
	# but by 10 dB at most: we still hear what we do and what hits us.
	["Own", "Warning", -32.0, 1.55],
	["Abilities", "Warning", -32.0, 1.8],
	["Attacks", "Warning", -32.0, 1.8],
	["World", "Warning", -32.0, 1.8],
]
## Godot's compressor turns down this many times what its ratio says (measured, and in its source).
const TWICE := 2.08136898
## Decibels each bus is trimmed by.
const TRIM := {"World": -1.5, "Attacks": -1.0, "Own": 1.0, "Warning": 1.5}

const VOICES := 32
const FLAT_VOICES := 10
const LISTENER_HEIGHT := 6.0
const NEAR := 9.0                 # meters from the look point: full loudness within
const EDGE := 15.0                # about the screen's edge
const FAR := 34.0                 # silent past this
const DULL := 24.0                # how much of the highs is gone at FAR, dB
const SAME_AT_ONCE := 4           # voices one event may hold
const SAME_GAP := 0.05            # seconds between two starts of one event near each other

## How much it matters that a sound is heard: what steals from what.
enum { STEP, MINION, WORLD, ATTACK, ABILITY, ULTIMATE, VITAL }

var _voices: Array[AudioStreamPlayer3D] = []
var _flat: Array[AudioStreamPlayer] = []
var _beds := {}                   # event -> AudioStreamPlayer: loops that fade in and out
var _listener: AudioListener3D
var _look := Vector3.ZERO
var _recent := {}                 # event key -> [the last two variants, when, where]
var _rng := RandomNumberGenerator.new()
var _clock := 0.0
const BANK_MS := 2.0              # of a frame, for taking in the banks' sounds
var _taken := 0
var _bank := {}                   # event -> [sound], the game's own
static var _kept := {}            # the same, whole, for the scenes after this one
var _waiting := false             # for the banks to decode
var logging := "--sound-log" in OS.get_cmdline_user_args()   # what plays, and why
var _records := {}                # `--sound-record FILE.wav`: bus -> AudioEffectRecord, the mix and each
                                  # bus by itself (FILE.own.wav…), saved as the game closes
var _tape: AudioStreamPlayer      # silence, for how far a recording is: the log counts in its time
var _held := []                   # the match is paused: these wait to go on
var _still := false
var _after: Array[Callable] = []   # what began in the moment it was paused, for when it goes on
var _real := 0
var started := 0
var refused := 0
var stolen := 0


static func ensure_buses() -> void:
	if AudioServer.get_bus_index(EFFECTS_BUS) >= 0:
		return
	# A ceiling, so a full fight can't clip.
	var limiter := AudioEffectHardLimiter.new()
	limiter.ceiling_db = -0.8
	limiter.release = 0.12
	AudioServer.add_bus_effect(0, limiter)
	for pair in [[EFFECTS_BUS, "Master"], [INTERFACE_BUS, "Master"], [AMBIENCE_BUS, "Master"],
			["World", EFFECTS_BUS], ["Attacks", EFFECTS_BUS], ["Abilities", EFFECTS_BUS], ["Own", EFFECTS_BUS],
			["Warning", EFFECTS_BUS]]:
		AudioServer.add_bus()
		var i := AudioServer.bus_count - 1
		AudioServer.set_bus_name(i, pair[0])
		AudioServer.set_bus_send(i, pair[1])
		AudioServer.set_bus_volume_db(i, TRIM.get(pair[0], 0.0))
	for d in DUCKS:
		var c := AudioEffectCompressor.new()
		c.sidechain = d[1]
		c.threshold = d[2]
		c.ratio = 1.0 / (1.0 - (1.0 - 1.0 / d[3]) / TWICE)
		c.attack_us = 2000.0
		c.release_ms = 260.0
		AudioServer.add_bus_effect(AudioServer.get_bus_index(d[0]), c)


## Volumes in percent (0 mutes), and whether the game is muted while in the background.
static func apply_volumes(master: float, effects: float, interface: float, ambience: float, muted: bool) -> void:
	ensure_buses()
	for pair in [["Master", master], [EFFECTS_BUS, effects], [INTERFACE_BUS, interface], [AMBIENCE_BUS, ambience]]:
		var i := AudioServer.get_bus_index(pair[0])
		var v: float = pair[1] / 100.0
		AudioServer.set_bus_volume_db(i, linear_to_db(maxf(v, 0.0001)))
		AudioServer.set_bus_mute(i, v <= 0.0 or (muted and pair[0] == "Master"))


func _ready() -> void:
	_rng.randomize()
	ensure_buses()
	_listener = AudioListener3D.new()
	add_child(_listener)
	_listener.make_current()
	if "--sound-record" in OS.get_cmdline_user_args():
		_tape = AudioStreamPlayer.new()
		var silence := AudioStreamWAV.new()
		silence.mix_rate = 8000   # its position moves in steps of 128 samples
		var nothing := PackedByteArray()
		nothing.resize(8000 * 1200)   # twenty minutes
		silence.data = nothing
		_tape.stream = silence
		add_child(_tape)
		_tape.play()
		for bus in ["Master", "Warning", "Own", "Abilities", "Attacks", "World", AMBIENCE_BUS, INTERFACE_BUS]:
			_records[bus] = AudioEffectRecord.new()
			AudioServer.add_bus_effect(AudioServer.get_bus_index(bus), _records[bus])
			_records[bus].set_recording_active(true)
	for i in VOICES:
		var p := AudioStreamPlayer3D.new()
		# Loudness and dullness are ours (`_place`), so that both follow the screen, not the
		# listener's height; the engine only pans.
		p.attenuation_model = AudioStreamPlayer3D.ATTENUATION_DISABLED
		p.attenuation_filter_cutoff_hz = 1800.0
		p.panning_strength = 0.7
		add_child(p)
		_voices.append(p)
	for i in FLAT_VOICES:
		var p := AudioStreamPlayer.new()
		add_child(p)
		_flat.append(p)


## Starts decoding the game's own banks on a thread, what's heard first in front; each is silent
## until it's in. Once in they're kept: the next match or menu has them at once.
func load_banks(art: String) -> void:
	if not _kept.is_empty():
		_bank = _kept
		return
	_waiting = true
	MftrModel.bank_start(art, PackedStringArray(["game", "ambience"]))


## Another's banks (a demonstration's, in the catalog): the same sounds, once in memory.
func share(from: Node) -> void:
	_bank = from._bank


func _exit_tree() -> void:
	if logging:
		print("MFTR sound: %d started, %d refused, %d cut short" % [started, refused, stolen])
	if not _records.is_empty():
		var args := OS.get_cmdline_user_args()
		var file := args[args.find("--sound-record") + 1]
		for bus: String in _records:
			_records[bus].get_recording().save_to_wav(
				file if bus == "Master" else "%s.%s.wav" % [file.get_basename(), bus.to_lower()])


func _log_time() -> float:
	return _tape.get_playback_position() if _tape != null else _clock


## The game's own sounds for `event`.
func bank(event: String) -> Array:
	return _bank.get(event, [])


## The match is paused, or goes on. What's under way waits where it is, loops too, and nothing of
## the match begins until then; the menus' own sounds (`ui.`) play all the while.
func hold(on: bool) -> void:
	if on == _still:
		return
	_still = on
	_real = Time.get_ticks_msec()
	if on:
		for p in _voices + _flat + _beds.values():
			if p.playing and not String(p.get_meta("key", "")).begins_with("ui."):
				p.stream_paused = true
				_held.append(p)
	else:
		for p in _held:
			if is_instance_valid(p):
				p.stream_paused = false
		_held.clear()
		for begin in _after:
			begin.call()
		_after.clear()


## A few of the banks' sounds, now that they're decoded: all at once would hold up a frame.
func _take_banks() -> void:
	for s in MftrModel.bank_take(BANK_MS):
		_taken += 1
		for event in s.events:
			if not _bank.has(event):
				_bank[event] = []
			_bank[event].append(s)
	if MftrModel.bank_done():
		_waiting = false
		_kept = _bank
		if logging:
			print("MFTR sound: banks in after %d ms, %d sounds" % [Time.get_ticks_msec(), _taken])


func _process(delta: float) -> void:
	# (Paused, `delta` is 0, and the menus' sounds still have to be told apart.)
	_clock += delta if not _still else (Time.get_ticks_msec() - _real) / 1000.0
	_real = Time.get_ticks_msec()
	if _waiting:
		_take_banks()
	for v in _voices:
		if v.playing:
			_place(v)
	for event in _beds.keys():
		var p: AudioStreamPlayer = _beds[event]
		var want: float = p.get_meta("want")
		var now: float = move_toward(p.get_meta("now"), want, delta / 2.5)
		p.set_meta("now", now)
		p.volume_db = float(p.get_meta("base")) + linear_to_db(maxf(now, 0.0001))
		if now <= 0.0 and want <= 0.0:
			p.queue_free()
			_beds.erase(event)


## Follows the camera's look point (call every frame).
func listen(look: Vector3, basis: Basis) -> void:
	_look = look
	_listener.global_transform = Transform3D(basis, look + Vector3(0, LISTENER_HEIGHT, 0))


## Where the camera looks.
func look() -> Vector3:
	return _look


## How a sound that carries `reach` times as far as most is heard from `pos`: [decibels, dB of
## highs gone]. Nothing leaks this way that the picture doesn't already show: the server only
## tells a client about what its team can see (03 §10).
func heard_from(pos: Vector3, reach := 1.0) -> Array:
	var d := Vector2(pos.x - _look.x, pos.z - _look.z).length() / maxf(reach, 0.01)
	if d >= FAR:
		return [-80.0, DULL]
	var on := clampf((d - NEAR) / (EDGE - NEAR), 0.0, 1.0)
	var off := clampf((d - EDGE) / (FAR - EDGE), 0.0, 1.0)
	return [-4.0 * on - 30.0 * off, 3.0 * on + (DULL - 3.0) * sqrt(off)]


func _place(v: AudioStreamPlayer3D) -> void:
	var at := heard_from(v.global_position, v.get_meta("reach"))
	var db: float = float(v.get_meta("db")) + float(at[0])
	v.volume_db = db
	# The engine's shelf takes (1 − loudness) of `attenuation_filter_db`: ask for more to get ours.
	v.attenuation_filter_db = -minf(80.0, float(at[1]) / maxf(0.05, 1.0 - minf(1.0, db_to_linear(db))))


## One of `variants`, never one of the last two while there's another.
func _pick(key: String, variants: Array) -> Dictionary:
	var last: Array = _recent[key][0] if _recent.has(key) else []
	var out: Array = last.slice(0, mini(last.size(), variants.size() - 1))
	var options := variants.filter(func(v): return not v.name in out)
	return options[_rng.randi() % options.size()]


func _note(key: String, name_: String, pos: Vector3) -> void:
	var last: Array = _recent[key][0] if _recent.has(key) else []
	_recent[key] = [[name_] + last.slice(0, 1), _clock, pos]


## Whether an event ending in `what` (anybody's) began within `seconds`, as near as `within` metres.
func lately(what: String, seconds: float, pos: Vector3, within: float) -> bool:
	for key: String in _recent:
		if key.ends_with(what) and _clock - float(_recent[key][1]) < seconds and pos.distance_to(_recent[key][2]) < within:
			return true
	return false


## Plays one of `variants` (`MftrModel.sounds()` entries bound to one event) at `pos`; `key` names
## the event for limits and variation. `how`: `bus`, `rank` (what it may steal from), `gain` dB,
## `reach` (how far it carries, 1 as most), `semis` (pitch, semitones). Returns the voice, or null
## if it wasn't worth one.
func play(key: String, variants: Array, pos: Vector3, how := {}) -> AudioStreamPlayer3D:
	if variants.is_empty():
		return null
	if _still:
		if _after.size() < VOICES:
			_after.append(play.bind(key, variants, pos, how))
		return null
	var reach: float = how.get("reach", 1.0)
	var at := heard_from(pos, reach)
	if float(at[0]) <= -60.0:
		return null
	# The same event again at the same moment and place is one event told twice.
	if _recent.has(key) and _clock - float(_recent[key][1]) < SAME_GAP and pos.distance_to(_recent[key][2]) < 3.0:
		refused += 1
		return null
	var rank: int = how.get("rank", ABILITY)
	var v := _free_voice(key, rank, float(at[0]))
	if v == null:
		refused += 1
		if logging:
			print("MFTR sound: %6.2f no voice for %s (rank %d) at %.0f dB" % [_log_time(), key, rank, at[0]])
		return null
	var pick := _pick(key, variants)
	_note(key, pick.name, pos)
	v.stream = pick.stream
	var spread: float = pick.pitch
	v.pitch_scale = (1.0 + _rng.randf_range(-spread, spread)) * pow(2.0, float(how.get("semis", 0.0)) / 12.0)
	v.bus = how.get("bus", "Abilities")
	v.set_meta("key", key)
	v.set_meta("rank", rank)
	v.set_meta("reach", reach)
	v.set_meta("db", linear_to_db(maxf(float(pick.volume), 0.001)) + float(how.get("gain", 0.0)) + _rng.randf_range(-1.0, 0.5))
	v.global_position = pos
	_place(v)
	v.play()
	started += 1
	if logging:
		print("MFTR sound: %6.2f %s (%s) on %s at %.0f dB" % [_log_time(), key, pick.name, v.bus, v.volume_db])
	return v


## Plays one of the banks' sounds for `event`, not placed in the world.
func play_flat(event: String, bus := INTERFACE_BUS, gain := 0.0) -> void:
	var variants := bank(event)
	if variants.is_empty():
		return
	if _still and not event.begins_with("ui."):
		if _after.size() < VOICES:
			_after.append(play_flat.bind(event, bus, gain))
		return
	if _recent.has(event) and _clock - float(_recent[event][1]) < SAME_GAP:
		return
	var pick := _pick(event, variants)
	_note(event, pick.name, Vector3.INF)
	var free := _flat.filter(func(p): return p not in _held)
	if free.is_empty():
		var one := AudioStreamPlayer.new()
		add_child(one)
		_flat.append(one)
		free = [one]
	var v: AudioStreamPlayer = free[0]
	for p in free:
		if not p.playing:
			v = p
			break
		if p.get_playback_position() > v.get_playback_position():
			v = p
	v.stream = pick.stream
	var spread: float = pick.pitch
	v.pitch_scale = 1.0 + _rng.randf_range(-spread, spread)
	v.volume_db = linear_to_db(maxf(float(pick.volume), 0.001)) + gain
	v.bus = bus
	v.set_meta("key", event)
	v.play()
	started += 1
	if logging:
		print("MFTR sound: %6.2f %s (%s) flat on %s at %.0f dB" % [_log_time(), event, pick.name, bus, v.volume_db])


## A looping bed at `want` of its level (0 off, 1 full), getting there over a few seconds. Ask
## every frame.
func bed(event: String, want: float) -> void:
	if _still:
		return
	if want <= 0.001:
		if _beds.has(event):
			_beds[event].set_meta("want", 0.0)
		return
	if not _beds.has(event):
		var variants := bank(event)
		if variants.is_empty():
			return   # not decoded yet
		var p := AudioStreamPlayer.new()
		p.stream = variants[0].stream
		p.bus = AMBIENCE_BUS
		p.volume_db = -80.0
		p.set_meta("base", linear_to_db(maxf(float(variants[0].volume), 0.001)))
		p.set_meta("now", 0.0)
		add_child(p)
		p.play(_rng.randf() * p.stream.get_length())   # not from the start each time
		_beds[event] = p
	_beds[event].set_meta("want", want)


## Fades a voice out, if it still plays what it was started for (a channel that was broken off).
func hush(v: AudioStreamPlayer3D, key: String) -> void:
	if v == null or not v.playing or v.get_meta("key", "") != key:
		return
	var from: float = v.get_meta("db")
	var t := create_tween()
	t.tween_method(func(k: float):
		if v.get_meta("key", "") == key:
			v.set_meta("db", from - k), 0.0, 40.0, 0.18)
	t.tween_callback(func():
		if v.get_meta("key", "") == key:
			v.stop())


## Moves a sound that's playing to another bus and rank; false once it's over.
func move(v: AudioStreamPlayer3D, key: String, bus: String, rank: int) -> bool:
	if not still(v, key):
		return false
	v.bus = bus
	v.set_meta("rank", rank)
	if logging:
		print("MFTR sound: %6.2f moved %s to %s" % [_log_time(), key, bus])
	return true


## Whether `v` is still playing `key`.
func still(v: AudioStreamPlayer3D, key: String) -> bool:
	return v != null and v.playing and v.get_meta("key", "") == key


## Fades the voice playing `key` that is nearest to `pos` (two of a champion can be in a match).
func hush_near(key: String, pos: Vector3, tail := 0.0) -> void:
	var best: AudioStreamPlayer3D = null
	for v in _voices:
		if v.playing and v.get_meta("key", "") == key and v.stream.get_length() - v.get_playback_position() > tail:
			if best == null or v.global_position.distance_to(pos) < best.global_position.distance_to(pos):
				best = v
	hush(best, key)


## A silent voice; else the least worthwhile one, if this sound is worth more. An event that
## already holds its share gives up its own oldest.
func _free_voice(key: String, rank: int, db: float) -> AudioStreamPlayer3D:
	var free: AudioStreamPlayer3D = null
	var worst: AudioStreamPlayer3D = null
	var worst_score := INF
	var oldest: AudioStreamPlayer3D = null
	var same := 0
	for v in _voices:
		if not v.playing:
			free = v
			continue
		var at := v.get_playback_position()
		if v.get_meta("key") == key:
			same += 1
			if oldest == null or at > oldest.get_playback_position():
				oldest = v
		var left := maxf(0.0, v.stream.get_length() - at)
		var score: float = float(v.get_meta("rank")) * 12.0 + v.volume_db - float(v.get_meta("db")) + minf(left, 1.0) * 6.0
		if score < worst_score:
			worst_score = score
			worst = v
	if same >= SAME_AT_ONCE:
		stolen += 1
		return oldest
	if free != null:
		return free
	if rank * 12.0 + db + 6.0 <= worst_score:
		return null
	stolen += 1
	return worst
