extends RefCounted
## The names of what the player has made, and new ones that aren't taken yet.

const Recovery := preload("res://scripts/recovery.gd")

static var _read := {}                   # file -> [when it was written and how long it is, the name in it]
static var _champion_line: RegEx
static var _map_line: RegEx


## The name in a champion or map file; its file's own without one.
static func of(path: String) -> String:
	var f := FileAccess.open(path, FileAccess.READ)
	var at := [FileAccess.get_modified_time(path), f.get_length() if f != null else 0]
	if _read.has(path) and _read[path][0] == at:
		return _read[path][1]
	if _champion_line == null:
		_champion_line = RegEx.create_from_string("(?m)^    name: \"((?:[^\"\\\\]|\\\\.)*)\"")
		_map_line = RegEx.create_from_string("(?m)^name[ \\t]+(.+?)\\s*$")
	var map := path.ends_with(".mftrmap")
	var found := (_map_line if map else _champion_line).search(f.get_as_text() if f != null else "")
	var name := found.get_string(1) if found != null else ""
	if not map:
		name = name.c_unescape()
	if name.strip_edges() == "":
		name = path.get_file().trim_suffix(".champion.ron").trim_suffix(".mftrmap").replace("_", " ").capitalize()
	_read[path] = [at, name]
	return name


## `base`, or "`base` 2" and so on: the first that nothing in `where` (files ending in `ending`,
## and what a crash left unsaved) is called.
static func unused(base: String, where: String, ending: String) -> String:
	var taken := Recovery.left(where).map(func(r): return r.name.strip_edges().to_lower())
	var folder := ProjectSettings.globalize_path(where)
	for f in DirAccess.get_files_at(folder) if DirAccess.dir_exists_absolute(folder) else PackedStringArray():
		if f.ends_with(ending):
			taken.append(of(folder.path_join(f)).strip_edges().to_lower())
	var name := base
	var n := 1
	while name.to_lower() in taken:
		n += 1
		name = "%s %d" % [base, n]
	return name
