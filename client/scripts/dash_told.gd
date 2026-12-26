## Which dash a moving body is told as (10 §3): the start, trail and landing of an ability belong to
## somebody who dashed, not to whoever was thrown, dragged or carried, whose own kit may have a dash too.
## The client says which it is (`own_dash`, from the match's events); `main.gd _animate` plays the answer.

const SLOTS := ["q", "w", "e", "r", "d", "f"]
## Two ends this close (sub-ticks, a tenth of a second) are one dash: ours is foreseen, then told.
const SAME := 192


## What begins and ends on `body` this frame: [[action, phase]], phase "start" (a dash of its own),
## "kicked" (thrown back by a blow of its own, whose start was told with the press) or "land".
## `ends`: when a dash of its own ends, which is also its name (0: unknown).
## `dash_action`: the kit's dash, if nobody noted which. `kick_of`: the kick that throws it, or "".
static func turns(body: Object, dashing: bool, own: bool, ends: int, dash_action: Callable, kick_of: Callable) -> Array:
	var was: bool = body.get_meta("was_dashing", false)
	var was_own: bool = body.get_meta("dash_own", false)
	var before := int(body.get_meta("dash_ends", 0))
	if own and ends > 0:
		body.set_meta("dash_ends", ends)
	var out := _missed(body, dashing and own, dash_action)
	# One dash straight into the next, with no still moment seen between them.
	var next := dashing and own and was and was_own and ends > 0 and before > 0 and absi(ends - before) >= SAME
	if dashing == was and (not dashing or own == was_own) and not next:
		return out
	body.set_meta("was_dashing", dashing)
	var told: String = body.get_meta("dash_told", "")
	if (not dashing or next) and told != "":
		out.append([told, "land"])
	# Caught in the middle of a dash: it never lands, and what throws them isn't it.
	body.set_meta("dash_own", dashing and own)
	var action := ""
	if dashing and own:
		action = _named(body, dash_action)
		if action != "":
			out.append([action, "start"])
	elif dashing:
		body.set_meta("dash_slot", -1)   # nor do they play its clip
		body.set_meta("dash_says", "")
		if not was:
			action = kick_of.call()
			body.remove_meta("kick")   # one blow kicks once
			if action != "":
				out.append([action, "kicked"])
	body.set_meta("dash_told", action)
	return out


## A dash of its own is known by its cast before it's seen: `ends`, as the cast tells it.
static func cast(body: Object, ends: int) -> void:
	if ends > 0:
		body.set_meta("dash_due", ends)


## A dash that was over before anybody saw it, up against its target or between two slow frames:
## it starts and lands at once.
static func _missed(body: Object, dashing: bool, dash_action: Callable) -> Array:
	var due := int(body.get_meta("dash_due", 0))
	if due == 0:
		return []
	body.set_meta("dash_due", 0)
	if dashing or absi(due - int(body.get_meta("dash_ends", 0))) < SAME:
		return []
	body.set_meta("dash_ends", due)
	var action := _named(body, dash_action)
	return [[action, "start"], [action, "land"]] if action != "" else []


static func _named(body: Object, dash_action: Callable) -> String:
	if body.get_meta("dash_says", "") != "":
		return body.get_meta("dash_says")
	var slot := int(body.get_meta("dash_slot", -1))
	return SLOTS[slot] if slot >= 0 else String(dash_action.call())
