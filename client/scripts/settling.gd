extends RefCounted
## The second half of a basic attack, for those who have a sound for it (`attack.settle`, 26 §6): a
## maul hauled back up, a sleeve falling into place. It starts with the hit, its own silence before it
## included, and stops as the follow-through does: when they walk off, or wind up the next blow.

const Sfx := preload("res://scripts/sfx.gd")

var host: Node
var _on := {}                            # body -> [voice, key]


## `body`'s `action` (`attack`, or `attack4` with empty hands) has hit.
func struck(body: Node3D, champion: String, action: String) -> void:
	stop(body)
	var event := action + ".settle"
	var own: Array = host._sfx_table(champion).get(event, [])
	if own.is_empty() or not action.begins_with("attack"):
		return
	var pos := body.global_position + Vector3(0, 1.0, 0)
	var how: Dictionary = host.sounds.place(event, champion == host.own_champion, champion, pos)
	how.rank = Sfx.STEP   # the first to give way
	var key := champion + "/" + event
	var voice: AudioStreamPlayer3D = host.sfx.play(key, own, pos, how)
	if voice != null:
		_on[body] = [voice, key]


## Every frame: `showing`, whether the blow still is.
func tick(body: Node3D, showing: bool) -> void:
	if not showing and _on.has(body):
		stop(body)


func stop(body: Node3D) -> void:
	if _on.has(body):
		host.sfx.hush(_on[body][0], _on[body][1])
		_on.erase(body)
