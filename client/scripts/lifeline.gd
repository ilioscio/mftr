extends Node
## When nothing comes from the server any more (13 §4): say so, try again, and either get back into
## the match or go home saying why. The server lets go of a player it hasn't heard from for 10 s,
## without a word; a bot plays the champion until the player is back with the match's token.
##
## Trying again is a fresh scene that connects at once, so nothing of the old session is left. What
## it needs is static, as the reload takes the rest.

const LOST_S := 3.0                      # this long without a packet: tell the player
const RETRY_S := 5.0                     # …and this long: connect again
static var give_up_s := 25.0             # trying again for this long: home (tests shorten it)
## The session we're trying to get back into: { address, token, queue, spectate, champion, since },
## or empty.
static var again := {}

var host                                 # main.gd
var _panel: PanelContainer
var _label: Label


static func token_for(address: String) -> String:
	return again.token if not again.is_empty() and again.address == address else ""


## Every frame, with the connection's phase.
func update(phase: String) -> void:
	if not again.is_empty():
		if phase in ["queues", "lobby", "joining", "playing"]:
			print("MFTR: connected again")
			again = {}
			_hide()
			return
		if Time.get_ticks_msec() / 1000.0 - float(again.since) > give_up_s:
			_give_up()
			return
		_say("It isn't answering yet." if host.client.last_error() == "" else host.client.last_error())
		return
	var silent: float = host.client.silent_for() if phase in ["lobby", "joining", "playing"] else 0.0
	if silent < LOST_S:
		_hide()
		return
	_say("Nothing has come from the server for %d seconds." % int(silent))
	if silent >= RETRY_S:
		_retry()


func _retry() -> void:
	print("MFTR: nothing from the server, connecting again")
	again = {"address": host._server_address, "token": host.client.session_token(), "queue": host._picked_queue,
		"spectate": host.client.is_spectator(), "champion": host._menu_champion, "since": Time.get_ticks_msec() / 1000.0}
	host.client.drop_connection()        # without a goodbye: that would give up our seat
	host.get_tree().reload_current_scene()


## The fresh scene, instead of its menu. (Against bots, solo.gd finds its server still there and
## says when to join it.)
func resume() -> void:
	host.client.set_spectate(again.spectate)
	host.client.set_champion(again.champion)
	host._picked_queue = again.queue
	host._auto_queue_key = again.queue
	if not host.Solo.running():
		host._connect(again.address)


func _give_up() -> void:
	var own: bool = host.Solo.running() or (host.practice != null and host.practice.running())
	var why: String = host.client.last_error()
	var text := "The connection to the match was lost and couldn't be made again." if own else \
		"The connection to %s was lost, and it isn't answering. If your match is still on, joining again gives you your champion back." % again.address
	host._menu_return = "" if own else "join"
	host._leave_with(text + ("" if why == "" else "\n" + why))


func _say(text: String) -> void:
	if _panel == null:
		var made: Array = host._panel(460)
		_panel = made[0]
		_panel.name = "ConnectionLost"
		var v: VBoxContainer = made[1]
		var title := Label.new()
		title.text = "Connection lost, trying again…"
		title.theme_type_variation = "HeaderLabel"
		v.add_child(title)
		_label = Label.new()
		_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		_label.theme_type_variation = "HintLabel"
		v.add_child(_label)
		var leave := Button.new()
		leave.text = "Leave"
		leave.pressed.connect(host._leave)
		v.add_child(leave)
	_label.text = text
	host._center(_panel)


func _hide() -> void:
	if _panel != null:
		_panel.queue_free()
		_panel = null


## Whether the player is being told.
func shown() -> bool:
	return _panel != null
