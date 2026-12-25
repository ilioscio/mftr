extends RefCounted
## Long work a little each frame: `await pace.rest()` between its pieces lets the frame go once
## it has taken `budget_ms` of it. The menu's backdrop is built this way while the menu is in use,
## and a match's world behind the loading screen (27 §3).
##
## `driven`: whoever has the work calls `step()` once a frame, so it only goes on where its owner
## wants it to in the frame, and `drop()` when the owner goes, which ends it where it stands.

signal went_on

var budget_ms := 5.0
var driven := false
var worst_ms := 0.0                      # the longest it went without a rest…
var worst_at := ""                       # …and what it was doing, as `rest` was told
var frames := 0
var progress := 0.0                      # 0 to 1, as far as the work says (`reach`)
var _since := Time.get_ticks_usec()
var _piece := Time.get_ticks_usec()      # when the piece under way began


## Between two pieces; `what` names the one just done, for finding the long ones.
func rest(what := "") -> void:
	var now := Time.get_ticks_usec()
	var piece := (now - _piece) / 1000.0
	if piece > worst_ms:
		worst_ms = piece
		worst_at = what
	_piece = now
	if (now - _since) / 1000.0 >= budget_ms:
		await wait()


## The next frame, for something done elsewhere.
func wait() -> void:
	frames += 1
	if driven:
		await went_on
	else:
		await Engine.get_main_loop().process_frame
	_since = Time.get_ticks_usec()
	_piece = _since


func step() -> void:
	went_on.emit()


func drop() -> void:
	for c in went_on.get_connections():
		went_on.disconnect(c.callable)


## The work is this far along.
func reach(part: float) -> void:
	progress = maxf(progress, part)
