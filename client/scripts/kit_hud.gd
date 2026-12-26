extends RefCounted
## The kits' state on the ability bar (25): recasts with the time left to press them, the beat
## to strike on, empowered abilities, and what's running (unseen, a guard, a form) as pills above
## the bar's left half. `main.gd` calls `box` for every ability it draws and `pills` once.

const MatchClock := preload("res://scripts/match_clock.gd")
const Hud := preload("res://scripts/hud.gd")
const KitIcons := preload("res://scripts/kit_icons.gd")
const READY := Color(1.0, 0.86, 0.42)
const BEAT := Color(1.0, 0.97, 0.8)
const STEPS := ["", "2", "3", "4"]

var _windows := [0.0, 0.0, 0.0, 0.0]    # each open recast's window, for its share left
var _full := {}                         # pill -> its longest time seen


## The stage `slot` casts next: 0, or an open recast's.
static func stage(status: Dictionary, slot: int) -> int:
	var stages: Array = status.get("stages", [])
	return int(stages[slot]) if slot < stages.size() else 0


## What the ability in `slot` is called now (`w`, `w2`; the empowered `q4`).
static func action(status: Dictionary, slot: int) -> String:
	if slot > 3:
		return ["d", "f"][slot - 4]
	var s := stage(status, slot)
	if s == 0 and slot < 3 and status.get("hot", false):
		s = 3
	return "qwer"[slot] + STEPS[s]


## The icon for `slot` now.
static func icon_key(status: Dictionary, slot: int, kind: String) -> String:
	# (A stolen ultimate shows its owner's icon, spent or not, until it's forgotten.)
	var loot: String = status.get("loot", "") if slot == 3 else ""
	return KitIcons.key(loot if loot != "" else String(status.get("champion", "")), action(status, slot), kind)


## Draws over an ability's box what its kit has going: a recast's window running out around the
## edge, dim until it opens; the beat's square closing in on the box, gold while it's time.
func box(ci: CanvasItem, status: Dictionary, slot: int, rect: Rect2, k: float) -> void:
	if slot > 3:
		return
	# Nobody on the strings: there's nothing to pull.
	if status.get("needs_puppets", -1) == slot and int(status.get("puppets", 0)) == 0:
		ci.draw_rect(rect, Color(0.02, 0.02, 0.05, 0.62))
	if stage(status, slot) == 0:
		_windows[slot] = 0.0
		if slot < 3 and status.get("hot", false):
			# White-hot is the next cast only; an anchor may lie out there for a minute.
			var brief := int(status.get("heat_max", 0)) > 0
			var glow := 0.6 + 0.4 * sin(MatchClock.ms() / 90.0) if brief else 0.75
			ci.draw_rect(rect.grow(2.0 * k), Color(1.0, 0.75, 0.35, glow), false, (3.0 if brief else 2.0) * k)
		return
	var left := float(status.stage_left[slot])
	_windows[slot] = maxf(_windows[slot], left)
	var opens := float(status.stage_opens[slot])
	if opens > 0.0:
		ci.draw_rect(rect, Color(0, 0, 0, 0.45))
	_edge(ci, rect.grow(2.5 * k), left / maxf(_windows[slot], 0.01), READY if opens <= 0.0 else Color(READY, 0.4), 4.0 * k)
	var beat: Dictionary = status.beats[slot]
	if beat.is_empty():
		return
	var from: float = beat.from
	var to: float = beat.to
	if from > 0.0:
		var grow := clampf(from / 0.6, 0.0, 1.0) * 26.0 * k
		ci.draw_rect(rect.grow(3.0 * k + grow), Color(BEAT, 0.9 - 0.5 * clampf(from / 0.6, 0.0, 1.0)), false, 2.0 * k)
	elif to > 0.0:
		ci.draw_rect(rect, Color(1.0, 0.85, 0.4, 0.28))
		ci.draw_rect(rect.grow(3.0 * k), BEAT, false, 4.0 * k)


## The first `frac` of a rectangle's edge, clockwise from the top's middle.
func _edge(ci: CanvasItem, r: Rect2, frac: float, color: Color, w: float) -> void:
	var c := r.get_center()
	var around := [Vector2(c.x, r.position.y), Vector2(r.end.x, r.position.y), r.end, Vector2(r.position.x, r.end.y), r.position, Vector2(c.x, r.position.y)]
	var left := clampf(frac, 0.0, 1.0) * (r.size.x + r.size.y) * 2.0
	for i in 5:
		var a: Vector2 = around[i]
		var b: Vector2 = around[i + 1]
		var d := a.distance_to(b)
		if left <= 0.0:
			return
		ci.draw_line(a, a.lerp(b, minf(1.0, left / d)), color, w)
		left -= d


## What's running, as pills from `at` (their bottom left) rightward to `right`, then in another row
## above: a name, its time as the pill's fill. Returns the top of the highest, `at.y` with none.
func pills(ci: CanvasItem, font: Font, status: Dictionary, at: Vector2, k: float, right := INF) -> float:
	var rows := []
	for p in [["stealth", "Unseen", Color(0.62, 0.45, 0.95)], ["dark", String(status.get("passive_name", "Empowered")), Color(0.8, 0.5, 1.0)],
			["guard", "Guarding", Color(1.0, 0.8, 0.4)], ["brace", "Braced", Color(0.55, 0.85, 1.0)], ["flying", "Flying", Color(0.4, 0.95, 0.85)], ["form", String(status.get("form_name", "Form")), Color(0.95, 0.35, 0.3)],
			["riding", "Carried: Stop to step out" if status.get("held", false) else "Riding", Color(1.0, 0.86, 0.45)], ["doomed", "Doomed", Color(0.7, 0.9, 0.6)], ["heat_left", "", Color(1.0, 0.55, 0.2)],
			["loaded", String(status.get("stolen", "")), Color(1.0, 0.62, 0.25)],
			["insight", "Insight", Color(0.45, 0.68, 1.0)], ["cinder", "Cinder", Color(1.0, 0.5, 0.25)]]:
		var left := float(status.get(p[0], 0.0))
		if left <= 0.0:
			_full.erase(p[0])
			continue
		_full[p[0]] = maxf(_full.get(p[0], 0.0), left)
		var label: String = p[1]
		if p[0] == "form" and float(status.get("bank", 0.0)) >= 1.0:
			label += "  +%d" % roundi(status.bank)
		if p[0] == "brace" and float(status.get("stored", 0.0)) >= 1.0:
			label += "  +%d" % roundi(status.stored)
		if p[0] == "heat_left":
			label = "White-hot" if status.get("hot", false) else "Heat %d / %d" % [status.heat, status.heat_max]
		rows.append([label, left, p[2], _full[p[0]]])
	for p in [["puppets", "Puppets", Color(1.0, 0.36, 0.78)], ["bones", "Bones", Color(0.85, 0.8, 0.66)]]:
		if int(status.get(p[0], 0)) > 0:
			rows.append(["%s %d" % [p[1], status[p[0]]], 0.0, p[2], 1.0])
	if int(status.get("light", 0)) > 0:
		rows.append(["Light +%d" % status.light, 0.0, Color(1.0, 0.9, 0.55), 1.0])
	if rows.is_empty():
		return at.y
	var x := at.x
	var y := at.y
	var fs := roundi(13.0 * k)
	for r in rows:
		var text := String(r[0])
		if r[1] >= 60.0:
			text += "  %d:%02d" % [int(r[1]) / 60, int(r[1]) % 60]
		elif r[1] > 0.0:
			text += "  %.1f" % r[1]
		var w := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, fs).x + 16.0 * k
		if x > at.x and x + w > right:
			x = at.x
			y -= 24.0 * k
		var box := Rect2(x, y - 20.0 * k, w, 20.0 * k)
		Hud.panel(ci, box, k, Color(0.05, 0.05, 0.08, 0.92), Color(r[2], 0.9))
		ci.draw_rect(Rect2(box.position + Vector2(2, 2), Vector2((w - 4.0) * clampf(r[1] / r[3], 0.0, 1.0), box.size.y - 4.0)), Color(r[2], 0.35))
		Hud.text(ci, font, box.position + Vector2(8.0 * k, 14.5 * k), text, fs, Color.WHITE)
		x += w + 5.0 * k
	return y - 24.0 * k
