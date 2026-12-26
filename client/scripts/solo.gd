extends Node
## Play vs bots (13 §9): what to play, and the hidden server this game starts for it. The
## server (`mftr-server --local`, shipped beside the game) is a process of our own on a loopback
## port it picks itself; it ends when we leave the match, when we quit, and when we crash.
##
## Hosting for friends (13 §10) is the same with `--home`: a port the home network can reach, and
## champion select for everyone instead of a match at once.

signal ready_to_join(address: String)
signal lost(why: String)

const PATH := "user://play.cfg"
static var saved := PATH                # tests have their own
## The first match is played with somebody easy, unless another is picked; after that it's random.
const FIRST := "Vesper"
const FIRST_WHY := "Good to begin with: she shoots from afar, and has a dash and mist to get away"
const LOG := "user://match-server.log"
## The modes, by the server's name for each. `kind` is the kind of map it's played on.
const MODES := [
	{"id": "aram", "name": "ARAM", "map": "The Bridge", "kind": "aram", "text": "One lane, five against five. All fight."},
	{"id": "mayhem", "name": "Mayhem", "map": "The Bridge", "kind": "aram", "text": "ARAM, with powers to pick as you level."},
	{"id": "hyper", "name": "Hyper", "map": "The Bridge", "kind": "aram", "text": "Mayhem, with abilities ready almost always."},
	{"id": "classic", "name": "Classic", "map": "Crossroads", "kind": "classic", "text": "Three lanes and a jungle. The long game."},
	{"id": "horde", "name": "Horde", "map": "The Bridge", "kind": "aram", "text": "Your team against 20 waves of minions."},
]
const TIERS := ["Recruit", "Veteran", "Elite", "Nightmare"]
const TIER_HINTS := [
	"Slow to react and often misses. Start here.",
	"Holds the lanes, groups up, takes objectives.",
	"Tracks cooldowns, kites, ganks and wards.",
	"As fast as a sharp player, as one team.",
]
## A server that says nothing for this long isn't going to.
const START_S := 20.0
## Champion select that doesn't take our choice for this long is shown to the player instead.
const CHOOSE_S := 8.0

# Static: leaving a match reloads the scene, and the server must outlive nothing by accident.
static var server: MftrLocal = null
static var hosting := false            # …and it's for friends
static var port: int = MftrLan.port()  # where friends reach it; another once this one was taken
static var listen := "0.0.0.0"         # tests keep to this computer
static var key := "user://host.key"    # friends' games remember it (tests have their own)

var mode := "aram"
var map := ""                          # a map file, or "" for the mode's own
var tier := 0
var versus := false                    # hosting: friends against each other, not all against bots
var champion := ""                     # "" = random; a name, or a champion file's path
var suggested := false                 # it's `FIRST`, for somebody who has never played

var _waited := 0.0
var _joined := false
var _choosing := 0.0                   # seconds of champion select so far
var _asked := 0.0


func _ready() -> void:
	load_choices()


func load_choices() -> void:
	var cfg := ConfigFile.new()
	suggested = cfg.load(saved) != OK
	if suggested:
		champion = FIRST
		return
	mode = cfg.get_value("solo", "mode", mode)
	map = cfg.get_value("solo", "map", map)
	tier = clampi(cfg.get_value("solo", "tier", tier), 0, TIERS.size() - 1)
	champion = cfg.get_value("solo", "champion", champion)
	versus = cfg.get_value("solo", "versus", versus)
	if mode_info(mode).is_empty():
		mode = "aram"
	if map != "" and not maps(mode).any(func(m): return m.path == map and m.problem == ""):
		map = ""
	if is_file(champion) and not FileAccess.file_exists(champion):
		champion = ""


func save_choices() -> void:
	var cfg := ConfigFile.new()
	cfg.set_value("solo", "mode", mode)
	cfg.set_value("solo", "map", map)
	cfg.set_value("solo", "tier", tier)
	cfg.set_value("solo", "champion", "" if suggested and champion == FIRST else champion)
	cfg.set_value("solo", "versus", versus)
	cfg.save(saved)


static func mode_info(id: String) -> Dictionary:
	for m in MODES:
		if m.id == id:
			return m
	return {}


static func is_file(what: String) -> bool:
	return what.ends_with(".champion.ron")


## The maps `for_mode` can be played on: its own, then the player's (the map editor's) of its
## kind, each `{ path, name, problem }`; one with a problem can't be played yet.
static func maps(for_mode: String) -> Array:
	var info := mode_info(for_mode)
	var out := [{"path": "", "name": info.map, "problem": ""}]
	var dir := "user://maps"
	for f in DirAccess.get_files_at(dir) if DirAccess.dir_exists_absolute(dir) else PackedStringArray():
		if not f.ends_with(".mftrmap"):
			continue
		var path := ProjectSettings.globalize_path(dir.path_join(f))
		var text := FileAccess.get_file_as_string(path)
		var spec: Dictionary = MftrMaps.parse(text)
		if not spec.ok or spec.kind != info.kind:
			continue
		var wrong: PackedStringArray = MftrMaps.problems(text)
		out.append({"path": path, "name": spec.name, "problem": "" if wrong.is_empty() else wrong[0]})
	return out


func map_name() -> String:
	if map == "":
		return mode_info(mode).map
	for m in maps(mode):
		if m.path == map:
			return m.name
	return mode_info(mode).map


static func champion_label(what: String) -> String:
	if what == "":
		return "Random champion"
	return what.get_file().trim_suffix(".champion.ron").replace("_", " ").capitalize() if is_file(what) else what


## What Play starts, in a line.
func summary() -> String:
	return "%s  ·  %s  ·  %s bots  ·  %s" % [mode_info(mode).name, map_name(), TIERS[tier], "Random" if champion == "" else champion_label(champion)]


## ---- The server ----------------------------------------------------------------------------

## Our own server is up, for us or for friends.
static func running() -> bool:
	return server != null and server.status() != ""


## …for a match against bots, by ourselves.
static func active() -> bool:
	return running() and not hosting


## …for friends.
static func is_hosting() -> bool:
	return running() and hosting


## Whether everyone plays together, against bots.
func together() -> bool:
	return not versus or mode == "horde"


## The match server's program, beside the game; "" when it's missing.
static func program() -> String:
	return MftrLocal.find(OS.get_executable_path().get_base_dir(),
		ProjectSettings.globalize_path("res://..") if OS.has_feature("editor") else "")


## Starts the server for the choices, for friends too if `for_friends`; `ready_to_join` or `lost`
## follows. What's wrong, or "".
func start(for_friends := false) -> String:
	var exe := program()
	if exe == "":
		return "The match server that belongs beside the game is missing. Install MFTR again to play vs bots."
	var args := PackedStringArray(["--modes", mode + "-coop", "--bot-tier", TIERS[tier].to_lower(), "--pick",
		"--max-matches", "1", "--workers", "1", "--player-champions", "on", "--champion-budget", "off"])
	if for_friends:
		args = PackedStringArray(["--home", "--bind", "%s:%d" % [listen, port], "--key", ProjectSettings.globalize_path(key),
			"--modes", mode + ("-coop" if together() else "-versus"), "--bot-tier", TIERS[tier].to_lower(), "--pick",
			"--max-matches", "1", "--workers", "1", "--player-champions", "on"])
	if map != "":
		args.append_array(["--map", map])
	hosting = for_friends
	if server == null:
		server = MftrLocal.create()
	_waited = 0.0
	_joined = false
	_choosing = 0.0
	_asked = 0.0
	if not server.start(exe, args, ProjectSettings.globalize_path(LOG)):
		return "The match server didn't start: %s" % server.error()
	if suggested and not for_friends:
		save_choices()                         # the next one isn't the first
	print("MFTR: match server %d started: %s" % [server.pid(), " ".join(args)])
	return ""


func stop() -> void:
	if running():
		print("MFTR: match server %d stopped" % server.pid())
		server.stop()
	hosting = false


func _process(delta: float) -> void:
	if server == null:
		return
	match String(server.status()):
		"starting":
			_waited += delta
			if _waited > START_S:
				server.stop()
				lost.emit("it didn't answer")
		"ready":
			if not _joined:
				_joined = true
				ready_to_join.emit(server.address())
		"lost":
			var why: String = server.error()
			server.stop()
			lost.emit(why)


## ---- Champion select -------------------------------------------------------------------------

## Whether the server has given us the champion chosen, in champion select `l`.
func settled(l: Dictionary) -> bool:
	for slot in l.get("slots", []):
		if slot.you and slot.champion != "":
			return l.get("bring", {}).get("taken", false) if is_file(champion) else champion in ["", slot.champion]
	return false


## The player has chosen already: take the champion and say ready, without showing it. Returns
## whether that's under way; if the server won't take the choice, champion select is shown.
## With `hold`, ready isn't said yet.

func choosing(client: MatchClient, delta: float, hold := false) -> bool:
	if not active() or _choosing >= CHOOSE_S:
		return false
	if hold:
		return true
	_choosing += delta
	_asked -= delta
	var l: Dictionary = client.lobby_state()
	if l.is_empty():
		return true
	var me := {}
	for slot in l.slots:
		if slot.you:
			me = slot
	if me.is_empty() or me.ready or _asked > 0.0:
		return true
	_asked = 0.15
	if is_file(champion):
		var brought: Dictionary = l.get("bring", {})
		if brought.is_empty():
			if client.lobby_bring(champion) != "":
				_choosing = CHOOSE_S
			return true
		if String(brought.refusal) != "":
			_choosing = CHOOSE_S  # champion select says why
			return true
		if not brought.taken or me.champion == "":
			return true
	elif champion != "" and me.champion != champion:
		client.lobby_take(champion)
		return true
	client.lobby_ready(true)
	return true
