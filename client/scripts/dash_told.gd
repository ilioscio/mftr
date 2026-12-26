## Which dash a moving body is told as (10 §3): the start, trail and landing of an ability belong to
## somebody who dashed, not to whoever was thrown, dragged or carried, whose own kit may have a dash too.
## The client says which it is (`own_dash`, from the match's events); `main.gd _animate` plays the answer.

const SLOTS := ["q", "w", "e", "r", "d", "f"]


## What begins and ends on `body` this frame: [[action, phase]], phase "start" (a dash of its own),
## "kicked" (thrown back by a blow of its own, whose start was told with the press) or "land".
## `dash_action`: the kit's dash, if nobody noted which. `kick_of`: the kick that throws it, or "".
static func turns(body: Object, dashing: bool, own: bool, dash_action: Callable, kick_of: Callable) -> Array:
	var was: bool = body.get_meta("was_dashing", false)
	var was_own: bool = body.get_meta("dash_own", false)
	if dashing == was and (not dashing or own == was_own):
		return []
	body.set_meta("was_dashing", dashing)
	var out := []
	var told: String = body.get_meta("dash_told", "")
	if not dashing:
		body.set_meta("dash_own", false)
		body.set_meta("dash_told", "")
		return [[told, "land"]] if told != "" else []
	# Caught in the middle of a dash: it never lands, and what throws them isn't it.
	body.set_meta("dash_own", own)
	var action := ""
	if own:
		var slot := int(body.get_meta("dash_slot", -1))
		action = SLOTS[slot] if slot >= 0 else String(dash_action.call())
		if body.get_meta("dash_says", "") != "":
			action = body.get_meta("dash_says")
		if action != "":
			out.append([action, "start"])
	else:
		body.set_meta("dash_slot", -1)   # nor do they play its clip
		body.set_meta("dash_says", "")
		if not was:
			action = kick_of.call()
			body.remove_meta("kick")   # one blow kicks once
			if action != "":
				out.append([action, "kicked"])
	body.set_meta("dash_told", action)
	return out
