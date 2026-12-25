extends RefCounted
## Long work a little each frame: `await pace.rest()` between its pieces lets the frame go once
## it has taken `budget_ms` of it. (The match builds its world in one go, behind the loading
## screen; the menu's backdrop is built this way, while the menu is in use: 27 §3.)

var budget_ms := 5.0
var worst_ms := 0.0                      # the longest it went without a rest
var frames := 0
var _since := Time.get_ticks_usec()


func rest() -> void:
	var spent := (Time.get_ticks_usec() - _since) / 1000.0
	worst_ms = maxf(worst_ms, spent)
	if spent >= budget_ms:
		await wait()


## The next frame, for something done elsewhere.
func wait() -> void:
	frames += 1
	await Engine.get_main_loop().process_frame
	_since = Time.get_ticks_usec()
