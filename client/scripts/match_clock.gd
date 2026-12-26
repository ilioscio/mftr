extends RefCounted
## What time it is for the match on screen, in milliseconds: the computer's clock, except that it
## stands still while the match is paused (match_pause.gd). For effects timed by a clock instead of
## by `delta`; what belongs to the menus asks `Time`.

static var _since := -1                  # when it stopped, while it stands still
static var _lost := 0


static func ms() -> int:
	return (Time.get_ticks_msec() if _since < 0 else _since) - _lost


static func hold(on: bool) -> void:
	if on and _since < 0:
		_since = Time.get_ticks_msec()
	elif not on and _since >= 0:
		_lost += Time.get_ticks_msec() - _since
		_since = -1
