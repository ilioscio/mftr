extends SceneTree
## Hosting for friends (13 §10), with the real server, kept to this computer: the page, a friend in
## champion select, the start, the match, and that nothing is left when it ends. Run with
## `godot --headless --path client --script res://tests/hosting_test.gd -- --no-update-check`.

const Solo := preload("res://scripts/solo.gd")
const Hosting := preload("res://scripts/hosting.gd")
## Only a hang takes this long (s): a busy machine is slow, not wrong.
const HANG := 120.0

# Our own, so that two copies can run side by side.
var port := _free_port()
var mine := "user://hosting_test_%d" % OS.get_process_id()

var fails := 0


func check(ok: bool, what: String) -> void:
	if not ok:
		fails += 1
		print("FAIL  %s" % what)


## A port nobody has now.
static func _free_port() -> int:
	var p := PacketPeerUDP.new()
	p.bind(0, "127.0.0.1")
	var n := p.get_local_port()
	p.close()
	return n


## Waits until `done` holds; false if it never does.
func _until(done: Callable) -> bool:
	var end := Time.get_ticks_msec() + HANG * 1000.0
	while not done.call():
		if Time.get_ticks_msec() > end:
			return false
		await process_frame
	return true


func _menu_is(page: String) -> bool:
	return current_scene != null and current_scene.get("menu_panel") != null and current_scene.menu_panel.page == page


func _says(node: Node, text: String) -> bool:
	return node.find_children("*", "Label", true, false).any(func(l): return text in l.text and l.is_visible_in_tree())


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var Main: GDScript = load("res://scripts/main.gd")
	Main._back_to_menu = true
	Main.servers_path = mine + "_servers.cfg"
	Solo.key = mine + ".key"
	Solo.listen = "127.0.0.1"
	Solo.port = port
	change_scene_to_file("res://scenes/main.tscn")
	await _until(func(): return _menu_is("home") and Array(current_scene.roster).all(current_scene._model_ready))

	# What to give friends: home addresses only, the likeliest first.
	for a in Hosting.addresses():
		check(MftrLan.worth_giving(a.ip) and not a.ip.begins_with("127."), "%s is an address for friends" % a.ip)
	if MftrLan.main_address() != "":
		check(Hosting.to_give() == "%s:%d" % [MftrLan.main_address(), port], "the main adapter's comes first: %s" % Hosting.to_give())
	check(MftrLan.is_home("192.168.1.5:7777") and MftrLan.is_home("10.0.0.1:1#abc") and not MftrLan.is_home("203.0.113.7:7777") and not MftrLan.is_home("play.example.net:7777"), "home addresses are told apart")

	# The port is taken: said, and another offered.
	var other := PacketPeerUDP.new()
	other.bind(port, "127.0.0.1")
	current_scene.menu_panel.go("host")
	current_scene._start_solo(true)
	check(await _until(func(): return _menu_is("host") and _says(current_scene.menu_panel._now, "in use by another program")), "a taken port is said on the page")
	check(Solo.port != port, "and another is next")
	other.close()
	Solo.port = port

	# Hosting: we're in champion select, and it waits.
	var solo = current_scene.solo
	solo.mode = "aram"
	solo.map = ""
	solo.tier = 0
	solo.versus = false
	current_scene._start_solo(true)
	check(await _until(func(): return current_scene.client.phase() == "lobby" and current_scene._hosting_card != null), "the host is in champion select")
	var main = current_scene
	var pid: int = Solo.server.pid()
	check(Solo.is_hosting() and not Solo.active(), "it's hosting, not a match by ourselves")
	check(await _until(func(): return main.client.lobby_state().get("starts_in", 0.0) > 1e6 and _says(main.lobby_panel, "ONCE YOU'RE READY")), "nothing counts down before the host is ready")
	check(_says(main._hosting_card, "HOSTING FOR FRIENDS") and _says(main._hosting_card, Hosting.to_give()), "the screen says so, with the address")

	# A friend: another client of the same game.
	var friend := MatchClient.new()
	root.add_child(friend)
	friend.connect_to_server(Solo.server.address())
	check(await _until(func(): return friend.phase() == "lobby"), "a friend joins champion select (%s)" % friend.last_error())
	check(await _until(func(): return _says(main._hosting_card, "1 friend is here")), "and the host sees it")
	friend.lobby_ready(true)
	await create_timer(4.0).timeout
	check(main.client.phase() == "lobby", "a friend's ready doesn't start it")
	main.client.lobby_ready(true)
	check(await _until(func(): return main.client.phase() == "playing" and friend.phase() == "playing"), "everyone ready: the match")
	check(await _until(func(): return main._hosting_badge != null), "it says so during the match too")
	check(not main._remembered, "our own address isn't a server to remember")

	# Stop hosting: the friend is told, and nothing is left.
	main._leave()
	check(await _until(func(): return friend.server_closed()), "the friend is told")
	check("host stopped" in friend.last_error(), "why: %s" % friend.last_error())
	check(await _until(func(): return _menu_is("host")), "back on the page")
	check(not Solo.running() and not OS.is_process_running(pid), "no server left")
	var again := PacketPeerUDP.new()
	check(again.bind(port, "127.0.0.1") == OK, "and its port is free")
	again.close()
	friend.queue_free()

	# Friends against each other: no bots' tier to vote on, as there's no team of bots.
	current_scene.solo.mode = "aram"
	current_scene.solo.map = ""
	current_scene.solo.versus = true

	# Killed, it says so instead of leaving us with nothing.
	current_scene._start_solo(true)
	check(await _until(func(): return current_scene.client.phase() == "lobby"), "hosting again")
	check(await _until(func(): return not current_scene.client.lobby_state().is_empty()) and current_scene.client.lobby_state().get("bots", {}).is_empty(), "on both teams")
	OS.kill(Solo.server.pid())
	check(await _until(func(): return _menu_is("host") and _says(current_scene.menu_panel._now, "stopped working")), "a server that died is said")
	Solo.server = null
	for f in [Main.servers_path, Solo.key]:
		DirAccess.remove_absolute(ProjectSettings.globalize_path(f))
	print("hosting: %d failures" % fails)
	quit(1 if fails > 0 else 0)
