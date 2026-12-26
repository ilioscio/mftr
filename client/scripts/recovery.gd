extends RefCounted
## Work in the workshop's editors that isn't saved yet, kept beside the player's files in case the
## game stops: never over a file, and never over what another time left. It goes once the work is
## saved or let go, so one that's there when an editor opens is from a time that ended badly.
##
## Each is JSON: `of` the file being worked on ("" for a new one), its `name`, `at` (local time)
## and the work itself, `text`.

const END := ".recovery"
## Seconds from a change until it's kept: what a crash can cost.
const EVERY := 2.0

var dir := ""
var path := ""                          # ours, once something's been kept
var _due := -1.0


func _init(where: String) -> void:
	dir = ProjectSettings.globalize_path(where)


## Something changed: it's kept soon.
func soon() -> void:
	if _due < 0.0:
		_due = EVERY


## Whether now's the time to `keep`.
func tick(delta: float) -> bool:
	if _due < 0.0:
		return false
	_due -= delta
	return _due < 0.0


func keep(of: String, name: String, text: String) -> void:
	_due = -1.0
	DirAccess.make_dir_recursive_absolute(dir)
	if path == "":
		var slug := of.get_file() if of != "" else "new"
		var again := 1
		while path == "" or FileAccess.file_exists(path):
			path = dir.path_join("%s%s%s" % [slug, "" if again == 1 else "_%d" % again, END])
			again += 1
	# Whole or not at all: a crash in the middle leaves the last one.
	var f := FileAccess.open(path + ".part", FileAccess.WRITE)
	if f == null:
		return
	f.store_string(JSON.stringify({"of": of, "name": name, "at": Time.get_datetime_string_from_system(), "text": text}))
	f.close()
	DirAccess.rename_absolute(path + ".part", path)


## Saved, or let go.
func drop() -> void:
	_due = -1.0
	if path != "":
		DirAccess.remove_absolute(path)
		path = ""


## What was left in `where`, the newest first: each with its `path` beside what's in it.
static func left(where: String) -> Array:
	var out := []
	var folder := ProjectSettings.globalize_path(where)
	for f in DirAccess.get_files_at(folder) if DirAccess.dir_exists_absolute(folder) else PackedStringArray():
		if not f.ends_with(END):
			continue
		var json := JSON.new()
		if json.parse(FileAccess.get_file_as_string(folder.path_join(f))) != OK or not json.data is Dictionary:
			continue
		var d: Dictionary = json.data
		if ["of", "name", "at", "text"].all(func(k): return d.get(k) is String):
			d["path"] = folder.path_join(f)
			out.append(d)
	out.sort_custom(func(a, b): return a.at > b.at)
	return out


## "14:32" today, "24 Dec, 14:32" before.
static func when(at: String) -> String:
	var parts := at.split("T")
	if parts.size() < 2:
		return at
	var time := parts[1].substr(0, 5)
	if parts[0] == Time.get_date_string_from_system():
		return time
	var d := parts[0].split("-")
	var months := ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
	return "%d %s, %s" % [int(d[2]), months[clampi(int(d[1]) - 1, 0, 11)], time] if d.size() == 3 else at


## Asks over `over` about each of `found` in turn: `take(it)` to go on with one, or it's thrown
## away, or left for another time. `after` when none was taken.
static func ask(over: Control, found: Array, take: Callable, after := Callable()) -> void:
	if found.is_empty():
		if after.is_valid():
			after.call()
		return
	var it: Dictionary = found[0]
	var d := ConfirmationDialog.new()
	d.title = "Unsaved work"
	d.dialog_text = "You have unsaved work from %s on %s." % [when(it.at), it.name if it.name.strip_edges() != "" else "something without a name"]
	d.ok_button_text = "Go on with it"
	d.cancel_button_text = "Not now"
	d.add_button("Throw it away", false, "drop")
	d.confirmed.connect(func():
		d.queue_free()
		take.call(it))
	d.custom_action.connect(func(_a):
		d.queue_free()
		DirAccess.remove_absolute(it.path)
		ask.call_deferred(over, found.slice(1), take, after))
	d.canceled.connect(func():
		d.queue_free()
		if after.is_valid():
			after.call())
	over.add_child(d)
	over.set_meta("asking", d)               # (closing the window meanwhile doesn't ask over it)
	d.popup_centered(Vector2i(480, 0))
