extends Node3D
## M1 Duel Sandbox client. Builds the scene in code, forwards input to the Rust MatchClient,
## and draws what it reports. No gameplay decisions are made here (04 §1).
##
## Without a server address the client opens its start menu: pick a server (remembered ones are
## listed with their game type), how to join (play, spectate or the blind playtest) and a champion.
## User args (after `--`) skip the menu: a server address (`host:port#fingerprint` pins the
## server's key, otherwise it is trusted on first use), `--champion NAME`,
## `--spectate` to watch (N cycles champions), `--shot-lobby` for a champion-select capture,
## `--shot <file.png>` / `--shot-at <seconds>` / `--shot-shop` for scripted screenshots (`--zoom <factor>` brings the camera closer, `--look X,Y` aims it at a map point; `--shot-menu`
## captures the start menu, `--hover-slot N` shows an ability's tooltip, `--keep-points` leaves
## the starting points unspent, `--shot-charge` fights in mid, `--shot-numbers` shows sample
## damage numbers), and the blind playtest
## options `--blind [seed]`, `--blind-rounds N`, `--blind-seconds S`, `--blind-auto`. `--solo [MODE[:TIER[:CHAMPION]]]`
## plays vs bots at once, `--play-screen` opens its choices. `--menu-join`
## (scripted checks) opens the menu and joins the first remembered server through it.
## `--sound-log` prints every sound as it starts and `--sound-record FILE.wav` keeps the mix (26 §9).

const Seasons = preload("res://scripts/seasons.gd")
const Splashes = preload("res://scripts/splashes.gd")
const MatchClock := preload("res://scripts/match_clock.gd")
const Springs := preload("res://scripts/springs.gd")
const PerfReport := preload("res://scripts/perf_report.gd")

const UNITS_TO_METERS := 0.01           # 1 game unit = 1 cm
const CAMERA_PITCH_DEG := 56.0          # D13 / R01 §1
const CAMERA_VFOV_DEG := 45.0
## The HUD never shrinks with a window under 1080 lines (its text would get too small to read);
## the HUD scale setting can still take it down to 75 %.
const HUD_SCREEN_MIN := 1.0
const CAMERA_DISTANCE_U := 1900.0
const ARENA_U := 4000.0
const CHAMPION_RADIUS_U := 65.0         # gameplay radius
const OWN_COLOR := Color(0.25, 0.55, 1.0)
const ENEMY_COLOR := Color(0.95, 0.35, 0.25)
const MINION_BLUE := Color(0.35, 0.45, 0.75)
const MINION_RED := Color(0.7, 0.35, 0.35)
const ALLY_COLOR := Color(0.3, 0.85, 0.8)
const HARD_CC_COLOR := Color(1.0, 0.85, 0.25)
const SLOT_KEYS := ["Q", "W", "E", "R", "D", "F"]
const SLOT_ACTIONS := ["cast_q", "cast_w", "cast_e", "cast_r", "cast_d", "cast_f"]
const LEVEL_ACTIONS := ["level_q", "level_w", "level_e", "level_r"]

var client: MatchClient
var camera: Camera3D
var ground: MeshInstance3D
var own_body: Node3D
var own_champion := ""
var remote_bodies := {}                 # unit_id -> Node3D
var click_marker: MeshInstance3D
var click_marker_age := 1.0
var net_label: Label
var overlay: Control
var world_env: Environment
var portraits                             # champion portraits from their models (portraits.gd)
var sun: DirectionalLight3D
var vignette: ColorRect                  # shown while a match is on (15 §7)
var atmosphere                            # cloud shadows and motes (atmosphere.gd), per map
var weather                               # rain, night and storms over the season (weather.gd, D82)
var _look_point := Vector3.ZERO           # where the camera looks, on the ground
var _graphics_applied := []
var _fixed_window := false              # scripted captures keep their window (`_apply_display`)
var _audio_applied := []
var _focused := true
var backdrop: CanvasLayer
var ability_tip
# The ability bar's boxes and level-up buttons this frame (overlay coordinates), for hover and
# clicks; the whole bar's panel swallows clicks so they don't move the champion.
var _bar_rect := Rect2()
var _ability_boxes: Array[Rect2] = []
var _level_buttons := {}                  # slot -> Rect2, while the slot can rank up
var _cd_total := [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]  # each cooldown's length, for the sweep
var _ability_kinds := {}                  # slot -> icon kind
var _ability_kinds_at := 0
var _chips := {}                          # unit -> lagging health (the bars' damage chip)
var _hud_dt := 0.0
var _bold: FontVariation
const Hud := preload("res://scripts/hud.gd")
const KitHud := preload("res://scripts/kit_hud.gd")
var hints := preload("res://scripts/hints.gd").new()  # what a first match has to be told
var _hud_top := 0.0                       # where the next line over the ability bar can go
var kit_hud := KitHud.new()               # recasts, beats and forms on the ability bar (25)
var aim_preview                           # what a held ability would do (aim_preview.gd)
var tie_fx                                # threads between people (tie_fx.gd)
var terrain_fx                            # strikes, raised stone, tunnels, flight (terrain_fx.gd)
const KitFire := preload("res://scripts/kit_fire.gd")
var settling := preload("res://scripts/settling.gd").new()   # the quiet second half of a blow
const KitUnits := preload("res://scripts/kit_units.gd")
var kit_units                             # bones, puppets, souls and motes (kit_units.gd)
var kit_fire                              # white-hot hands, stolen ultimates (kit_fire.gd)
var kit_light                             # people as light: riding, called, thrown (kit_light.gd)
var kit_fx                                # doubles, guards and rings in the world (kit_fx.gd)
const AbilityTooltip := preload("res://scripts/ability_tooltip.gd")
const Solo := preload("res://scripts/solo.gd")
const Hosting := preload("res://scripts/hosting.gd")
const Windows := preload("res://scripts/windows.gd")
const GameCursor := preload("res://scripts/cursor.gd")
const AugmentIcons := preload("res://scripts/augment_icons.gd")
var _item_boxes: Array[Rect2] = []        # the HUD's inventory slots this frame
var _item_drag := -1                      # the inventory slot being dragged (-1: none)
var _augment_rows := []                   # [Rect2, augment] above the HUD, for hover
var show_net_graph := false             # F1: the full network graph (the HUD shows fps and ping)
var proxies_enabled := true
var attack_move_armed := false
var own_status := {}
var floaters := []                      # damage numbers: { pos: Vector3, text, color, age }
var match_banner := ""                  # "VICTORY" / "DEFEAT" when a Base falls
var match_banner_age := 0.0
var match_banner_subtitle := "A new match starts shortly"
var horde_status := {}
var notices := []                       # kill feed: { text, age }
var pings := []                         # team pings (17 §8): { kind, at (units), target, text, age }
var _ping_gesture := {}                 # Alt held on the ground: { start (screen), at (units) }
# A3 (10 §6): champion models from content packs. Until champions ship their own, they all wear
# the shared template (tinted with their identity color). F3 toggles the placeholder shapes.
var champion_model: MftrModel = null     # the shared template
var champion_models := {}                # champion name -> its own MftrModel (or the template)
var minion_models := {}                  # A5: minion kind -> its MftrModel (or null)
# A5: minions that just died, playing their death where they fell: { body, t }.
var corpses := []
const MINION_LIFT := -0.45               # minion bodies sit at y 0.45 (the capsule's center)
const MINION_SLOTS := ["skin", "cloth", "metal", "emissive", "accent", "accent_glow"]
const MapView := preload("res://scripts/map_view.gd")
const FaceLife := preload("res://scripts/face_life.gd")
var use_models := true
var hovered_body: Node3D = null
const Veil := preload("res://scripts/veil.gd")
const FACES_M := 12.0                    # nearer than this, eyes move and blink
const TURN_RATE := deg_to_rad(4500.0)    # 10 §3: a 180° turn in ~40 ms
const FLASH_TIME := 0.05                 # 10 §4.4: 2-3 frames of white on the target
const OUTLINE_WIDTH := 0.025
const MODEL_LIFT := -0.85                # bodies sit at y 0.85 (the placeholder's center)
# A4b: the VFX kit and each champion's effects by event (`<action>.<phase>`), from its pack's
# `<id>.vfx.ron`, falling back to the shared library's.
var vfx: Node3D
var _vfx_tables := {}                    # champion name -> { event: [effect] }
var _vfx_recent := {}                    # dedupe key -> time (a prediction and its confirmation)
const PARTICLE_KITS := ["flare", "burst", "ring", "dust", "slash", "flash", "crack", "pillar", "shock", "rocks", "rain",
		"vortex", "embers", "shards", "smoke", "motes", "fire", "lightning", "ice", "fangs", "slabs"]
# The sound player, what decides what's heard, and each champion's sounds by event, from its
# pack's `<id>.sfx.ron`, falling back to the game's bank (26).
var sfx: Node3D
var sounds: Node
var _sfx_tables := {}                    # champion name -> { event: [sound] }
# Player settings (Esc → Settings): camera, minimap, keybinds. The camera rig scrolls the view.
var settings = preload("res://scripts/settings.gd").new()
var cam = preload("res://scripts/camera_rig.gd").new()
var settings_panel: Control
var minimap: Control
var _was_dead := false


func _ready() -> void:
	match_pause.host = self
	if demo_of != null:
		_ready_demo()
		return
	# The UI theme goes into the engine's default theme: our panels live under CanvasLayers,
	# which a theme set on the window wouldn't reach.
	ThemeDB.get_default_theme().merge_with(preload("res://scripts/ui_theme.gd").build())
	MapView.art_root = _art_root()
	_build_world()
	_build_backdrop()
	_load_champion_model()
	portraits = preload("res://scripts/portraits.gd").new()
	add_child(portraits)
	portraits.setup(func(c: String): return _portrait_model(c), champion_model, CHAMPION_COLORS)
	portraits.ready_for = _model_ready
	portraits.rendered.connect(_on_portrait)
	portraits.rendered.connect(ItemIcons.on_rendered)
	ItemIcons.renderer = portraits
	_build_effects()
	sfx.load_banks(_art_root())
	client = MatchClient.new()
	sounds = preload("res://scripts/sounds.gd").new()
	add_child(sounds)
	sounds.setup(sfx, client, settings, _unit_world_pos)
	settling.host = self
	preload("res://scripts/tie_sounds.gd").new().setup(self)
	add_child(client)
	if roster.is_empty():
		roster = client.champion_names()  # before any champion file joins them
	_build_shop()
	solo = Solo.new()
	add_child(solo)
	solo.ready_to_join.connect(_join_solo)
	solo.lost.connect(_on_solo_lost)
	lifeline = Lifeline.new()
	lifeline.host = self
	add_child(lifeline)
	# The champions forged from their recipes take seconds each: they're built on worker threads
	# behind the menu, and kept in the player's data folder between launches (D78). The one to
	# be played or looked at goes first, and a match waits for its own (`_unbuilt`).
	MftrModel.set_forge_cache(OS.get_user_data_dir().path_join(forge_cache))
	if solo.champion != "" and not Solo.is_file(solo.champion):
		MftrModel.forge_first(PackedStringArray([solo.champion]))
	for n in client.champion_names():
		if not FileAccess.file_exists(_champion_pack(n)):
			MftrModel.forge_start(_art_root(), n)
	updates = preload("res://scripts/updates.gd").new()
	add_child(updates)
	updates.checked.connect(func(_info):
		_fill_update_notice()
		if _update_at_once and _self_update():
			_update_now(PackedStringArray()))
	updates.progress.connect(_on_update_progress)
	var address := ""
	_load_menu_choices()  # command-line flags below override them
	var args := OS.get_cmdline_user_args()
	var i := 0
	while i < args.size():
		if args[i] == "--shot-at" and i + 1 < args.size():
			_shot_at = float(args[i + 1])
			i += 1
		elif args[i] == "--shot-trust":
			_shot_trust = true
		elif args[i] == "--shot-seq" and i + 1 < args.size():
			_shot_seq = int(args[i + 1])
			i += 1
		elif args[i] == "--shot" and i + 1 < args.size():
			_shot_path = args[i + 1]
			i += 1
		elif args[i] == "--bring" and i + 1 < args.size():
			# Bring this champion file to champion select (D83), as the menu there does.
			_bring_path = args[i + 1]
			i += 1
		elif args[i] == "--blind":
			blind_enabled = true
			if i + 1 < args.size() and args[i + 1].is_valid_int():
				blind_seed = int(args[i + 1])
				i += 1
		elif args[i] == "--blind-rounds" and i + 1 < args.size():
			blind_rounds = int(args[i + 1])
			i += 1
		elif args[i] == "--blind-seconds" and i + 1 < args.size():
			blind_seconds = float(args[i + 1])
			i += 1
		elif args[i] == "--dump-terrain" and i + 1 < args.size():
			_dump_terrain = args[i + 1]
			i += 1
		elif args[i] == "--shot-season" and i + 1 < args.size():
			_shot_season = args[i + 1]
			i += 1
		elif args[i] == "--shopkeeper-tour":
			_shopkeeper_tour = true
		elif args[i] == "--shopkeepers" and i + 1 < args.size():
			for k in args[i + 1].split(","):
				if k in ["goldwick", "rosette", "slink", "folio"]:
					_forced_shopkeepers.append(k)
				else:
					push_warning("--shopkeepers: no keeper `%s` (goldwick, rosette, slink, folio)" % k)
			i += 1
		elif args[i] == "--antialias" and i + 1 < args.size():
			# For captures: this run's anti-aliasing (msaa4, msaa2, fxaa, off), not saved.
			settings.antialias = settings.one_of(args[i + 1], settings.ANTIALIAS, settings.antialias)
			i += 1
		elif args[i] == "--render-scale" and i + 1 < args.size():
			# For captures: this run's render scale (%), not saved.
			settings.render_scale = clampf(float(args[i + 1]), settings.RENDER_SCALE_MIN, settings.RENDER_SCALE_MAX)
			i += 1
		elif args[i] == "--graphics" and i + 1 < args.size():
			# For captures and measurements: this run's graphics preset (ultra, high, medium,
			# low), not saved. Flags after it (--render-scale, --world-detail…) adjust it.
			if settings.PRESETS.has(args[i + 1]):
				settings.apply_preset(args[i + 1])
			else:
				push_warning("--graphics: no preset `%s` (ultra, high, medium, low)" % args[i + 1])
			i += 1
		elif args[i] == "--world-detail" and i + 1 < args.size():
			# For captures: this run's world detail (high, medium, low), not saved.
			settings.world_detail = settings.one_of(args[i + 1], settings.WORLD_DETAILS, settings.world_detail)
			i += 1
		elif args[i] == "--shadow-quality" and i + 1 < args.size():
			# For captures: this run's shadow quality (ultra, high, medium, low, off), not saved.
			settings.shadow_quality = settings.one_of(args[i + 1], settings.SHADOW_QUALITIES, settings.shadow_quality)
			i += 1
		elif args[i] == "--perf-report" and i + 1 < args.size():
			# Measure frame times for this many seconds of play, print a summary, quit (05 §9).
			perf_report = PerfReport.new(float(args[i + 1]))
			i += 1
		elif args[i] == "--hud-scale" and i + 1 < args.size():
			# For captures: this run's HUD scale (%), not saved.
			settings.hud_scale = clampf(float(args[i + 1]), settings.HUD_SCALE_MIN, settings.HUD_SCALE_MAX)
			i += 1
		elif args[i] == "--zoom" and i + 1 < args.size():
			camera_zoom = maxf(0.05, float(args[i + 1]))
			i += 1
		elif args[i] == "--shot-seq-every" and i + 1 < args.size():
			_shot_seq_every = float(args[i + 1])
			i += 1
		elif args[i] == "--shot-goto-fight":
			_shot_goto_fight = true
		elif args[i] == "--shot-collapse":
			_shot_collapse = true
			if i + 1 < args.size() and args[i + 1] in ["turret", "gatehouse", "base"]:
				_shot_collapse_kind = args[i + 1]
				i += 1
		elif args[i] == "--shot-tour" and i + 1 < args.size():
			for xy in args[i + 1].split(";"):
				var v := xy.split(",")
				_shot_tour.append(Vector2(float(v[0]), float(v[1])))
			i += 1
		elif args[i] == "--look" and i + 1 < args.size():
			var xy := args[i + 1].split(",")
			_shot_look = Vector2(float(xy[0]), float(xy[1]))
			i += 1
		elif args[i] == "--shot-shop":
			_shot_shop = true
		elif args[i] == "--dump-portraits" and i + 1 < args.size():
			_dump_portraits(args[i + 1])
			return
		elif args[i] == "--dump-item-icons" and i + 1 < args.size():
			_dump_item_icons(args[i + 1])
			return
		elif args[i] == "--shop-pick" and i + 1 < args.size():
			_shot_shop_pick = int(args[i + 1])
			i += 1
		elif args[i] == "--shop-pretend" and i + 1 < args.size():
			_shot_shop_pretend = args[i + 1]
			i += 1
		elif args[i] == "--shot-settings" and i + 1 < args.size():
			_shot_settings = int(args[i + 1])
			i += 1
		elif args[i] == "--shot-tab":
			_shot_tab = true
		elif args[i] == "--kit-lab" and i + 1 < args.size():
			_kit_lab = args[i + 1]  # scripted casts and pictures of them (kit_lab.gd)
			_start_kit_lab.call_deferred()
			i += 1
		elif args[i] == "--kedge-lab" and i + 1 < args.size():
			_kit_lab = args[i + 1]  # a champion still to be made, over a fight (kedge_lab.gd)
			_start_kit_lab.call_deferred("kedge_lab")
			i += 1
		elif args[i] == "--tie-lab" and i + 1 < args.size():
			_kit_lab = args[i + 1]  # threads drawn over a fight (tie_lab.gd)
			_start_kit_lab.call_deferred("tie_lab")
			i += 1
		elif args[i] == "--practice" and i + 1 < args.size():
			# The creator's Test without the creator (screenshots): a practice duel for this file.
			_practice_start = args[i + 1]
			i += 1
		elif args[i] == "--practice-leave" and i + 1 < args.size():
			# …and leave it after this many seconds, as Esc → Leave would (the creator reopens).
			_practice_leave = float(args[i + 1])
			i += 1
		elif args[i] == "--solo":
			# Play vs bots at once, as last chosen, or `--solo MODE[:TIER[:CHAMPION]]` (not saved).
			_solo_start = not _solo_started
			if i + 1 < args.size() and not args[i + 1].begins_with("--"):
				var parts := args[i + 1].split(":", true, 2)
				solo.mode = parts[0]
				solo.map = ""
				if parts.size() > 1:
					solo.tier = maxi(0, Solo.TIERS.map(func(t): return t.to_lower()).find(parts[1]))
				if parts.size() > 2:
					solo.champion = parts[2]
				i += 1
		elif args[i] == "--play-screen":
			_menu_page = "play"
		elif args[i] == "--menu-page" and i + 1 < args.size():
			# Open the menu on this page (front.gd PAGES), for captures.
			_menu_page = args[i + 1]
			i += 1
		elif args[i] == "--creator":
			_start_creator = true
		elif args[i] == "--creator-load" and i + 1 < args.size():
			_start_creator = true
			_creator_load = args[i + 1]
			i += 1
		elif args[i] == "--creator-step" and i + 1 < args.size():
			_creator_step = args[i + 1]
		elif args[i] == "--creator-scroll" and i + 1 < args.size():
			# …its side panel scrolled this far (screenshots of the lower panels).
			_creator_scroll = int(args[i + 1])
			i += 1
		elif args[i] == "--creator-zoom" and i + 1 < args.size():
			# …and zoomed this much (past the wheel's 3, for close-ups of the eyes).
			_creator_zoom = float(args[i + 1])
			i += 1
		elif args[i] == "--creator-yaw" and i + 1 < args.size():
			# …turned this far (radians; screenshots from the side).
			_creator_yaw = float(args[i + 1])
			i += 1
		elif args[i] == "--creator-brush" and i + 1 < args.size():
			# A brush or decal stroke at a point of the stage (fractions of its size), to check
			# painting in screenshots (CR5b): `decal:0.5,0.45:0` (a palette color last), `brush:0.5,0.6`.
			_creator_brush = args[i + 1]
		elif args[i] == "--creator-sculpt" and i + 1 < args.size():
			# A few sculpt strokes at a point of the stage (CR9): `inflate:0.5,0.2`.
			_creator_sculpt = args[i + 1]
			i += 1
		elif args[i] == "--creator-random-face" and i + 1 < args.size():
			# A random face from the shapes (FR5), seeded: captures of what Randomize gives.
			_creator_random_face = int(args[i + 1])
			i += 1
		elif args[i] == "--creator-life" and i + 1 < args.size():
			# The eyes held for a capture (22 §2.4): `BLINK,YAW,PITCH` (0–1, radians).
			_creator_life = args[i + 1]
			i += 1
		elif args[i] == "--creator-body" and i + 1 < args.size():
			# A part of the body dragged on the stage (FR6), as `--creator-feature`:
			# `size:0.5,0.4:0.5,0.3` grows what's under the first point; `move:…`; `:hold`.
			_creator_body = args[i + 1]
			i += 1
		elif args[i] == "--creator-feature" and i + 1 < args.size():
			# A face feature dragged on the stage (FR4): `move:0.5,0.5:0.5,0.42` (from, to as
			# fractions of the stage), `turn:…`, `size:…`; `:hold` keeps the drag open, glowing.
			_creator_feature = args[i + 1]
			i += 1
		elif args[i] == "--champion-file" and i + 1 < args.size():
			# A champion made in the creator (CR2): registered here, its model forged.
			var loaded := MftrModel.load_champion_file(args[i + 1])
			if loaded != "":
				print("MFTR: loaded champion ", loaded)
			i += 1
		elif args[i] == "--lineup" and i + 1 < args.size():
			_lineup = args[i + 1]
			i += 1
		elif args[i] == "--vfx-gallery" and i + 1 < args.size():
			_gallery = args[i + 1]
			if _lineup == "":
				_lineup = "none"
			i += 1
		elif args[i] == "--vfx-gap" and i + 1 < args.size():
			_gallery_gap = float(args[i + 1])
			i += 1
		elif args[i] == "--vfx-every" and i + 1 < args.size():
			_gallery_every = float(args[i + 1])
			i += 1
		elif args[i] == "--lineup-turn" and i + 1 < args.size():
			_lineup_turn = float(args[i + 1])
			i += 1
		elif args[i] == "--lineup-move" and i + 1 < args.size():
			# The row runs ahead at this many m/s, the camera with it: hair and cloth swing
			# from the motion (22 §4.5).
			_lineup_move = float(args[i + 1])
			i += 1
		elif args[i] == "--clip-review" and i + 1 < args.size():
			_clip_review = args[i + 1].split(",", false)
			if _lineup == "":
				_lineup = "none"
			i += 1
		elif args[i] == "--clip-review-step" and i + 1 < args.size():
			_clip_review_step = int(args[i + 1])
			i += 1
		elif args[i] == "--clip-review-game":
			_clip_review_game = true
		elif args[i] == "--lineup-black":
			_lineup_black = true
		elif args[i] == "--weather" and i + 1 < args.size():
			settings.weather = args[i + 1]  # for this run (not saved): clear, rain, night, storm (D82)
			i += 1
		elif args[i] == "--strikes" and i + 1 < args.size():
			weather.strike_every = float(args[i + 1])  # captures: lightning every this many seconds
			i += 1
		elif args[i] == "--season" and i + 1 < args.size():
			settings.season = args[i + 1]  # for this run (not saved): captures of each season
			i += 1
		elif args[i] == "--tab-hover" and i + 1 < args.size():
			_shot_tab_hover = args[i + 1]
			i += 1
		elif args[i] == "--dump-augment-icons" and i + 1 < args.size():
			# Every glyph in every tier, one row per tier: a sheet for review.
			var glyphs: Array = AugmentIcons.GLYPHS.keys() + AugmentIcons.STATS
			var sheet := Image.create(glyphs.size() * 68, 3 * 68, false, Image.FORMAT_RGBA8)
			sheet.fill(Color(0.1, 0.11, 0.13))
			for row in 3:
				for col in glyphs.size():
					var img := AugmentIcons.icon({"glyph": glyphs[col], "tier": ["Silver", "Gold", "Prismatic"][row]}).get_image()
					img.decompress()
					img.clear_mipmaps()
					img.resize(64, 64, Image.INTERPOLATE_LANCZOS)
					img.convert(Image.FORMAT_RGBA8)
					sheet.blend_rect(img, Rect2i(0, 0, 64, 64), Vector2i(col * 68 + 2, row * 68 + 2))
			sheet.save_png(args[i + 1])
			print("MFTR: augment icons saved to ", args[i + 1])
			get_tree().quit()
			return
		elif args[i] == "--dump-cursors" and i + 1 < args.size():
			for state in GameCursor.STATES:
				GameCursor._make(state)[0].save_png("%s/cursor_%s.png" % [args[i + 1], state])
			print("MFTR: cursors saved to ", args[i + 1])
			get_tree().quit()
			return
		elif args[i] == "--shot-numbers":
			_shot_numbers = true
		elif args[i] == "--shot-inspect" and i + 1 < args.size():
			_shot_inspect = args[i + 1]
			i += 1
		elif args[i] == "--shot-charge":
			_shot_charge = true
		elif args[i] == "--shot-veil":
			_shot_veil = true
		elif args[i] == "--shot-recall":
			_shot_recall = true
		elif args[i] == "--shot-claim":
			_shot_claim = true
		elif args[i] == "--map-editor":
			_start_editor = true
		elif args[i] == "--editor-actual":
			_editor_actual = true
		elif args[i] == "--editor-angle":
			_editor_actual = true
			_editor_angle = true
		elif args[i] == "--editor-map" and i + 1 < args.size():
			_editor_map = args[i + 1]
			i += 1
		elif args[i] == "--dev-overlay" and i + 1 < args.size():
			_dev_overlay = args[i + 1]
			i += 1
		elif args[i] == "--shot-ward":
			_shot_ward = true
		elif args[i] == "--shot-ping":
			_shot_ping = true
		elif args[i] == "--shot-goto" and i + 1 < args.size():
			var xy := args[i + 1].split(",")
			_shot_goto = Vector2(float(xy[0]), float(xy[1]))
			i += 1
		elif args[i] == "--shot-menu":
			_shot_menu = true
		elif args[i] == "--shot-queues":
			_shot_queues = true
		elif args[i] == "--keep-points":
			_shot_keep_points = true
		elif args[i] == "--hover-slot" and i + 1 < args.size():
			_shot_hover = int(args[i + 1])
			i += 1
		elif args[i] == "--shot-lobby":
			_shot_lobby = true
		elif args[i] == "--shot-loading":
			_shot_loading = true
		elif args[i] == "--menu-join":
			_menu_auto_join = true
		elif args[i] == "--queue" and i + 1 < args.size():
			_auto_queue = int(args[i + 1])
			i += 1
		elif args[i] == "--spectate":
			_menu_mode = 1
			client.set_spectate(true)
		elif args[i] == "--blind-auto":
			blind_auto = true
		elif args[i] == "--update-manifest" and i + 1 < args.size():
			updates.manifest_url = args[i + 1]
			i += 1
		elif args[i] == "--update-now":
			_update_at_once = true
		elif args[i] == "--update-install-dir" and i + 1 < args.size():
			updates.set_install_dir(args[i + 1])
			i += 1
		elif args[i] == "--no-update-check":
			_update_check = false
		elif args[i] == "--sound-log":
			pass  # sfx.gd reads these two
		elif args[i] == "--sound-record" and i + 1 < args.size():
			i += 1
		elif args[i] == "--link" and i + 1 < args.size():
			# Play as if over such a connection (03 §14): `typical`, `mid`, `rough`…
			if not client.simulate_link(args[i + 1]):
				push_error("MFTR: unknown link %s" % args[i + 1])
			i += 1
		elif args[i] == "--champion" and i + 1 < args.size():
			if not client.set_champion(args[i + 1]):
				push_error("MFTR: unknown champion %s" % args[i + 1])
			_menu_champion = args[i + 1]
			i += 1
		else:
			address = args[i]
		i += 1
	if blind_enabled:
		_menu_mode = 2
	# Is a newer release out? Not for scripted captures and headless runs, unless they name a
	# manifest to check.
	var scripted := _shot_path != "" or _lineup != "" or DisplayServer.get_name() == "headless"
	_fixed_window = scripted
	if _update_check and (not scripted or updates.manifest_url != MftrRelease.manifest_url()):
		updates.start()
	if _lineup != "":
		_start_lineup.call_deferred()
	elif not Lifeline.again.is_empty():
		lifeline.resume()
	elif _start_editor:
		_open_map_editor.call_deferred()
	elif _start_creator:
		_open_creator.call_deferred()
	elif _practice_start != "" and not _practice_started:
		# Once: leaving the match reloads the scene, and the creator takes over from there.
		_practice_started = true
		_start_practice.call_deferred(_practice_start, MftrModel.load_champion_file(_practice_start))
	elif _solo_start:
		_solo_started = true
		_start_solo.call_deferred()
	elif address == "" or _back_to_menu:
		_back_to_menu = false
		_show_menu("", _menu_return)
		_menu_return = ""
	else:
		_connect(address)


## ---- Lineups (16 §6, 14 §6) -----------------------------------------------------------------
## `--lineup "rook,melee,warden:attack_1@0.6,hound:run"`: champions, minions and monsters in a
## row on the ground under the game's light, seen from the gameplay camera, for reviews. An entry
## is an id (a champion's name, a minion kind or a monster key), optionally `:clip` (played on
## a loop) and `@seconds` (held at that moment); without a clip it idles. `--lineup-black` draws
## them as black silhouettes on white. `--shot`, `--shot-at` and `--shot-seq`/`--shot-seq-every`
## capture it.
var _lineup := ""
var _lineup_black := false
var _clip_review := PackedStringArray()   # `--clip-review "rook:attack_1,…"`: contact sheets (ClipReview)
var _clip_review_step := 1
var _clip_review_game := false
var _lineup_turn := -25.0                 # `--lineup-turn DEG`: how far each model turns from the camera
var _lineup_move := 0.0                   # `--lineup-move M/S`: the row runs ahead, the camera with it
var _lineup_center := Vector3.ZERO
var _lineup_rows := []                    # [{body, clip, at, t}]
var _lineup_t := 0.0
var _lineup_frame := 0
const LINEUP_RADII := {"melee": 48.0, "caster": 48.0, "siege": 65.0, "super": 65.0}


func _start_lineup() -> void:
	backdrop.visible = false
	Seasons.apply_light(Seasons.SUMMER, world_env, sun)
	var gm: ShaderMaterial = ground.material_override
	gm.set_shader_parameter("lane_mode", 1.0)
	if _lineup_black:
		ground.material_override = _unshaded(Color.WHITE)
	var names := {}
	for n in client.champion_names():
		names[String(n).to_lower()] = n
	var x := 0.0
	var center := Vector3(20.0, 0.0, 20.0)
	var entries := _lineup.split(",")
	for e in entries:
		var who: String = names.get(e.strip_edges().get_slice("@", 0).get_slice(":", 0).to_lower(), "")
		while who != "" and not _model_ready(who):
			await get_tree().process_frame
	for e in entries:
		var spec := e.strip_edges()
		if spec == "none":
			continue
		var at := -1.0
		if "@" in spec:
			at = float(spec.get_slice("@", 1))
			spec = spec.get_slice("@", 0)
		var clip := spec.get_slice(":", 1) if ":" in spec else ""
		var id := spec.get_slice(":", 0)
		var body: Node3D
		var radius: float = LINEUP_RADII.get(id, MONSTER_RADII.get(id, 45.0))
		if names.has(id.to_lower()):
			body = _make_champion(ALLY_COLOR, names[id.to_lower()])
			body.position.y = 0.85
		elif id in ["melee", "caster", "siege", "super"]:
			body = _make_minion(MINION_BLUE, radius, id)
			body.position.y = 0.45
		else:
			body = _make_monster(id, radius)
		add_child(body)
		x += radius * UNITS_TO_METERS + 0.35
		body.position.x = center.x + x
		body.position.z = center.z
		x += radius * UNITS_TO_METERS + 0.35
		if body.has_meta("rig"):
			body.get_meta("rig").model.rotation.y = deg_to_rad(_lineup_turn)
		if _lineup_black:
			for m in body.find_children("*", "MeshInstance3D", true, false):
				(m as MeshInstance3D).material_override = _unshaded(Color.BLACK)
				for i in (m as MeshInstance3D).get_surface_override_material_count():
					(m as MeshInstance3D).set_surface_override_material(i, null)
		_lineup_rows.append({"body": body, "clip": clip, "at": at})
	# Center the row in view.
	for r in _lineup_rows:
		r.body.position.x -= x / 2.0
	_lineup_center = center
	_place_camera(center)
	if _gallery != "":
		_start_gallery(center)
	if not _clip_review.is_empty():
		var review := ClipReview.new()
		add_child(review)
		review.start(self, _clip_review, _shot_path, _clip_review_step, _clip_review_game)


func _update_lineup(delta: float) -> void:
	_lineup_t += delta
	if _gallery != "":
		_update_gallery()
	if _lineup_move > 0.0:
		var ahead := Vector3(sin(deg_to_rad(_lineup_turn)), 0.0, cos(deg_to_rad(_lineup_turn))) * _lineup_move * delta
		for r in _lineup_rows:
			r.body.position += ahead
			if r.body.has_meta("rig"):
				Springs.wind(r.body.get_meta("rig").springs, ahead / delta)
		_lineup_center += ahead
		_place_camera(_lineup_center)
	for r in _lineup_rows:
		var body: Node3D = r.body
		if not body.has_meta("rig"):
			continue
		var rig: Dictionary = body.get_meta("rig")
		if r.clip != "":
			rig.animator.pose_clip(rig.skeleton, r.clip, r.at if r.at >= 0.0 else _lineup_t)
		else:
			rig.animator.drive(rig.skeleton, {}, 0.0, delta)
	if _shot_path == "" or not _clip_review.is_empty():
		return
	if _lineup_t < maxf(_shot_at, 1.0):
		return
	if _shot_seq <= 0:
		get_viewport().get_texture().get_image().save_png(_shot_path)
		print("MFTR: saved screenshot to ", _shot_path)
		get_tree().quit()
		return
	if _lineup_t - _shot_seq_last < _shot_seq_every and _lineup_frame > 0:
		return
	_shot_seq_last = _lineup_t
	get_viewport().get_texture().get_image().save_png("%s_%03d.png" % [_shot_path.get_basename(), _lineup_frame])
	_lineup_frame += 1
	if _lineup_frame >= _shot_seq:
		print("MFTR: saved %d frames" % _shot_seq)
		get_tree().quit()


## ---- The effects gallery (23 §7) ---------------------------------------------------------
## `--vfx-gallery "ember:w.detonate@1.6,lumen:e.projectile,kit:lightning#210@1.2"`: effects
## played over and over in a row of stations on the ground, under the game's light and camera
## (a lineup's, so `--lineup` can stand champions beside them and `--shot…` captures it). An entry
## is a champion's event (`champion:action.phase`: its particle effects there, or for
## `projectile` its missile flying across the station) or a kit (`kit:<name>`, in the ramp of a
## hue, `#degrees`); `@metres` is the area's radius. Every station fires together, every
## `--vfx-every` seconds (2.5), `--vfx-gap` metres apart (4.6).
var _gallery := ""
var _gallery_every := 2.5
var _gallery_stations := []               # [{at, src, radius, flights: [{node, t}]}]
var _gallery_next := 0.3
var _gallery_gap := 4.6                  # `--vfx-gap M`: between stations


func _start_gallery(center: Vector3) -> void:
	var entries := _gallery.split(",")
	var x0 := -_gallery_gap * float(entries.size() - 1) / 2.0
	for k in entries.size():
		var e := entries[k].strip_edges()
		var radius := 1.6
		if "@" in e:
			radius = float(e.get_slice("@", 1))
			e = e.get_slice("@", 0)
		_gallery_stations.append({"at": center + Vector3(x0 + _gallery_gap * k, 0, 0.6), "src": e, "radius": radius, "flights": []})


func _gallery_ramp(hue: float) -> PackedColorArray:
	var c := Color.from_hsv(hue / 360.0, 0.85, 1.0)
	return PackedColorArray([Color(1, 1, 0.95).lerp(c, 0.15), c.lightened(0.15), c, c.darkened(0.55)])


func _update_gallery() -> void:
	var now := _lineup_t
	for st in _gallery_stations:
		for fl in st.flights.duplicate():
			var t: float = now - float(fl.t)
			var node: Node3D = fl.node
			node.position = st.at + Vector3(-2.6 + t * 9.0, 0, 0)
			if node.position.x > st.at.x + 2.0:
				var parts: PackedStringArray = st.src.split(":")
				var ev: PackedStringArray = parts[1].split(".")
				_vfx_play(parts[0], ev[0], "impact", node.position + Vector3(0, 0.4, 0), Vector3.RIGHT, float(st.radius), "")
				node.queue_free()
				st.flights.erase(fl)
	if now < _gallery_next:
		return
	_gallery_next = now + _gallery_every
	var pk: Dictionary = vfx.peak() if vfx.has_method("peak") else {"particles": 0, "ribbons": 0, "ms": 0.0}
	print("MFTR vfx: peak %d particles, %d ribbons, %.2f ms a frame, %d fps" % [pk.particles, pk.ribbons, pk.ms, Engine.get_frames_per_second()])
	for st in _gallery_stations:
		var src: String = st.src
		var at: Vector3 = st.at
		var r: float = st.radius
		if src.begins_with("kit:"):
			var kit := src.substr(4)
			var hue := 25.0
			if "#" in kit:
				hue = float(kit.get_slice("#", 1))
				kit = kit.get_slice("#", 0)
			var lift := 0.9 if kit in ["flare", "burst", "flash", "shards", "vortex"] else 0.0
			vfx.play({"kit": kit, "ramp": _gallery_ramp(hue)}, at + Vector3(0, lift, 0), Vector3.RIGHT, r)
			continue
		var parts := src.split(":")
		if parts.size() < 2:
			continue
		var ev := parts[1].split(".")
		var champ: String = parts[0]
		var action: String = ev[0]
		var phase: String = ev[1] if ev.size() > 1 else "fire"
		if phase == "projectile":
			var node := _make_missile("ally", r * 100.0 if r < 1.6 else 60.0, false, champ, action)
			add_child(node)
			node.position = at + Vector3(-2.6, 0, 0)
			_vfx_play(champ, action, "release", node.position + Vector3(0, 0.9, 0), Vector3.RIGHT, 0.0, "")
			for e in _effects(champ, action, "projectile"):
				vfx.decorate(node, e, (r * 100.0 if r < 1.6 else 60.0) * UNITS_TO_METERS)
			st.flights.append({"node": node, "t": now})
			continue
		var lift := 0.0 if phase in ["detonate", "land", "start", "telegraph"] else 0.9
		_vfx_play(champ, action, phase, at + Vector3(0, lift, 0), Vector3.RIGHT, r, "")


## The shared template from `art/` (A3), validated by `mftr-pack` on load (11 §4). Missing or
## refused: champions keep their placeholder shapes.
func _load_champion_model() -> void:
	var path := _art_path("library/biped/export/biped_library.glb")
	if FileAccess.file_exists(path):
		champion_model = MftrModel.load(path)
	if champion_model == null:
		use_models = false
		print("MFTR: no champion model (%s): placeholder shapes" % path)
	else:
		print("MFTR: packs from ", _art_root())


var _art_base := ""


## Where the packs are: `art/` next to the executable in a release (the app bundle's
## `Contents/Resources/art` on macOS; scripts/package-client.sh puts them there), else the repo's
## `art/` beside the project (editor and dev runs). They are plain files read by `mftr-pack`,
## never Godot resources (11 §4).
func _art_root() -> String:
	if _art_base == "":
		var exe := OS.get_executable_path().get_base_dir()
		_art_base = ProjectSettings.globalize_path("res://").path_join("../art").simplify_path()
		for dir in [exe.path_join("art"), exe.path_join("../Resources/art").simplify_path()]:
			if DirAccess.dir_exists_absolute(dir):
				_art_base = dir
				break
	return _art_base


func _art_path(rel: String) -> String:
	return _art_root().path_join(rel).simplify_path()


## A champion's own pack (`art/champions/<id>/export/<id>.glb`, A4) if it ships one and it
## validates (Bastion), else its model forged from its looks (the creator, CR2): a custom
## champion's file, or an official champion's recipe (the redesigns, doc 22), else the template. Built once per champion.
## Where a champion's exported model would be (Bastion's); the rest are forged.
## Only a plain one-word name makes a path: a custom champion's name comes from its maker, and
## one like `../x` must not reach the file system (11 §2, D83).
func _champion_pack(champion: String) -> String:
	var id := champion.to_lower()
	if not id.is_valid_ascii_identifier():
		return ""
	return _art_path("champions/%s/export/%s.glb" % [id, id])


## Whether `_model_for(champion)` has the champion's own model; the forge starts if it hasn't.
func _model_ready(key: String) -> bool:
	if key.contains(":") or champion_models.has(_model_key(key)) or FileAccess.file_exists(_champion_pack(key)):
		return true
	return MftrModel.forge_ready(_art_root(), key)


## A champion's model, cached by name and by the champion file it's drawn from: a champion
## brought again with new looks keeps its name (D83).
func _model_key(champion: String) -> String:
	return champion + "|" + MftrModel.champion_file_key(champion)


## One that isn't built here yet (somebody just brought it, D83) is the template for now, and
## nothing waits: `_stand_ins` has the bodies that change once it's there.
func _model_for(champion: String) -> MftrModel:
	if not _model_ready(champion):
		return champion_model
	var key := _model_key(champion)
	if not champion_models.has(key):
		var path := _champion_pack(champion)
		var own: MftrModel = MftrModel.load(path) if FileAccess.file_exists(path) else null
		if own == null:
			own = MftrModel.forge(_art_root(), champion)
		champion_models[key] = own if own != null else champion_model
	return champion_models[key]


## The model a portrait shows: a champion's, or another unit's for the inspect window
## ("minion:<kind>:…", "monster:<key>:…", "prop:<id>:…").
func _portrait_model(key: String) -> MftrModel:
	var parts := key.split(":")
	if parts.size() < 2:
		return _model_for(key)
	match parts[0]:
		"minion":
			return _minion_model(parts[1])
		"monster":
			return _monster_model(parts[1])
		"prop":
			return _prop_model(parts[1])
		"item":
			return _item_model(parts[1])
	return null


var item_models := {}                    # item key -> MftrModel (or null without a pack)


## An item's model (`art/items/<key>/export/<key>.glb`, 18 §8), loaded once; null without one.
func _item_model(key: String) -> MftrModel:
	if not item_models.has(key):
		var path := _art_path("items/%s/export/%s.glb" % [key, key])
		item_models[key] = MftrModel.load(path) if FileAccess.file_exists(path) else null
	return item_models[key]


## A lane minion's pack (`art/minions/<kind>/export/<kind>.glb`, A5), loaded once per kind;
## null without one (the capsule stays).
func _minion_model(kind: String) -> MftrModel:
	if kind == "":
		return null
	if not minion_models.has(kind):
		var path := _art_path("minions/%s/export/%s.glb" % [kind, kind])
		minion_models[kind] = MftrModel.load(path) if FileAccess.file_exists(path) else null
	return minion_models[kind]


const Pace := preload("res://scripts/pace.gd")
const KedgeSounds := preload("res://scripts/kedge_sounds.gd")
const DashTold := preload("res://scripts/dash_told.gd")
const Lifeline := preload("res://scripts/lifeline.gd")
const ForgeScreen := preload("res://scripts/forge_screen.gd")
var lifeline                            # lifeline.gd: a server gone silent
static var forge_cache := "forged"      # in the player's data folder (a test has its own)


## The champions of the match being set up (`l`, champion select's state) in the order they're
## needed: ours, our team's, theirs.
func _match_champions(l: Dictionary) -> PackedStringArray:
	var out := PackedStringArray()
	for want in [func(s): return s.you, func(s): return s.ally, func(_s): return true]:
		for s in l.get("slots", []):
			if s.champion != "" and want.call(s) and not out.has(s.champion):
				out.append(s.champion)
	return out


## Those of `names` that aren't built here yet, put first in line.
func _unbuilt(names: PackedStringArray) -> PackedStringArray:
	var out := PackedStringArray()
	for n in names:
		if not _model_ready(n):
			out.append(n)
	if not out.is_empty():
		MftrModel.forge_first(out)
	return out


## "Vesper, Rook and Lumen".
static func _and_list(names: PackedStringArray) -> String:
	if names.size() < 2:
		return "".join(names)
	return "%s and %s" % [", ".join(names.slice(0, -1)), names[-1]]


## Join `address` (as set up: spectating, champion, blind playtest).
func _connect(address: String) -> void:
	_server_address = address
	_remembered = false
	# Reconnect: a match on this server we dropped out of holds our seat (a bot plays it
	# meanwhile, 13 §4) and gives the champion back. A token the server no longer holds is
	# ignored, so trying costs nothing.
	var saved := _load_session()
	var recent: bool = Time.get_unix_time_from_system() - float(saved.get("at", 0.0)) < 7200.0
	client.set_resume_token(saved.get("token", "") if saved.get("address", "") == address and recent else "")
	if not Lifeline.again.is_empty():
		client.set_resume_token(Lifeline.token_for(address))
	if not client.connect_to_server(address):
		Lifeline.again = {}
		_show_menu("Could not connect to %s: %s" % [address, client.last_error()], "join")


## `--shot <file.png>`: scripted capture for automated visual checks. Waits until playing,
## casts an area and a skillshot, issues one move order, saves a screenshot and quits.
var _shot_path := ""
var perf_report = null                  # `--perf-report SECONDS` (perf_report.gd)
var _shot_timer := 0.0
var _shot_moved := false
var _shot_at := 1.05                     # `--shot-at <seconds>` after joining
var _shot_seq := 0                        # `--shot-seq <frames>`: that many frames from --shot-at
var _shot_trust := false                  # `--shot-trust`: press "Trust the new key" when it shows
var _shot_seq_i := 0
var _shot_shop := false                  # `--shot-shop`: buy from the fountain, show the shop
var _shot_shop_pretend := ""             # `--shop-pretend GOLD[:ID,ID…]`: …with this gold and inventory
var _shot_shop_pick := 0                 # `--shop-pick ID[,TAB]`: …with this item chosen
var _shot_lobby := false                 # `--shot-lobby`: reroll in champion select, capture it
var _bring_path := ""                     # `--bring FILE`: bring it to champion select (D83)
var _bring_sent := false
var _shot_loading := false                # `--shot-loading`: ready up, capture the loading screen
var _menu_auto_join := false             # `--menu-join`: join the first remembered server from the menu
var camera_zoom := 1.0                    # `--zoom <factor>`: closer camera for reviewing models
var _shot_look = null                     # `--look X,Y`: scripted captures look at this map point
var _shot_tour: Array = []                # `--shot-tour "X,Y;X,Y;..."`: one shot at each point
var _shot_seq_every := 0.0               # `--shot-seq-every S`: a sequence's frames S seconds apart
var _shot_seq_last := -1.0
var _shot_collapse := false
var _shot_collapse_body = null               # `--shot-collapse [kind]`: bring down the structure nearest the look point
var _shot_collapse_kind := "turret"
var _shot_tour_i := 0
var _shot_tour_at := 0.0
var _shot_hover := -1                     # `--hover-slot N`: show that ability's tooltip
var _shot_settings := -1                  # `--shot-settings N`: open Settings on tab N
var _shot_ping := false                    # `--shot-ping`: ping, then hold the wheel open for the capture
var _shot_inspect := ""                   # `--shot-inspect self|ally|enemy|minion|monster|turret`: open the inspect window on one
var _shot_tab_hover := ""                 # `--tab-hover augment|item`: show one's tooltip in it
var _shot_tab := false                    # `--shot-tab`: hold the match breakdown open
var _shot_numbers := false                # `--shot-numbers`: sample damage numbers, for review
var _shot_charge := false                 # `--shot-charge`: attack-move to mid, camera locked on us
var _shot_veil := false                   # `--shot-veil`: cast E (Shade's Veil Step) instead of Q, and stay in it
var _shot_recall := false                 # `--shot-recall`: walk out, then recall 3 s before the shot
var _shot_claim := false                 # `--shot-claim`: take Claim in F at the start
var _start_editor := false               # `--map-editor`: open the map editor at start
var _editor_actual := false              # `--editor-actual`: …in its Actual view (captures)
var _editor_angle := false               # `--editor-angle`: …from the game's camera angle
# The creator's Test: a practice server in this process, for this champion file. Static: leaving
# the match reloads the scene, and the menu then reopens the creator on the file.
static var practice: MftrPractice = null
static var _practice_file := ""
static var _drawn := ""                 # the map being played out of the map editor
static var _practice_bench := {}         # the creator as it was left (`creator.bench`): {} without one
var _practice_start := ""               # `--practice FILE`: start a practice duel for it
static var _practice_started := false    # …started already (it survives the leave's reload)
var _practice_leave := -1.0             # `--practice-leave S`: …and leave it after S seconds
var _start_creator := false              # `--creator`: open the champion creator (20) at start
var _creator_load := ""                  # `--creator-load FILE`: …with this champion file
var _creator_yaw := INF                 # `--creator-yaw R`: …turned this far (screenshots)
var _creator_scroll := 0                 # `--creator-scroll PX`: …its panel scrolled (screenshots)
var _creator_zoom := 0.0                # `--creator-zoom Z`: …zoomed this much (screenshots)
var _creator_step := ""                  # `--creator-step NAME`: …on this step (screenshots)
var _creator_brush := ""                 # `--creator-brush TOOL:X,Y`: …and paint once there (screenshots)
var _creator_sculpt := ""                # `--creator-sculpt BRUSH:X,Y`: …or sculpt there (screenshots)
var _creator_random_face := -1           # `--creator-random-face SEED`: …with a random face
var _creator_feature := ""               # `--creator-feature MODE:X,Y:X,Y[:hold]`: …or drag a face feature
var _creator_life := ""                  # `--creator-life BLINK,YAW,PITCH`: …with the eyes held
var _creator_body := ""                  # `--creator-body MODE:X,Y:X,Y[:hold]`: …or a part of the body
var _editor_map := ""                    # `--editor-map bridge|crossroads|FILE`: …on that map
var _dev_overlay := ""                   # `--dev-overlay FILE`: the editor's reference image
var _kit_lab := ""                        # `--kit-lab STEPS`: scripted play (kit_lab.gd)
var _shot_ward := false                  # `--shot-ward`: place a stealth ward ahead at 2.5 s
var _shot_goto = null                     # `--shot-goto X,Y`: walk there (game units) from 2 s on
var _shot_goto_fight := false             # `--shot-goto-fight`: and from 1:32 (the camps are up) fight there
var _shot_menu := false                   # `--shot-menu`: capture the start menu
var _shot_queues := false                 # `--shot-queues`: capture the server's queue list
var _shot_keep_points := false            # `--keep-points`: don't spend the starting points
var _forced_shopkeepers: Array = []       # `--shopkeepers A[,B]`: our base's keeper (and theirs), 19 §4
var _shopkeeper_tour := false             # `--shopkeeper-tour`: the keepers play every clip in turn
var _shot_season := ""                    # `--shot-season NAME`: switch to it 1.5 s before the shot (not saved)
var shopkeepers: Node3D                   # the shops beside the fountains (shopkeepers.gd)


func _start_kit_lab(which := "kit_lab") -> void:
	var lab: Node = load("res://scripts/%s.gd" % which).new()
	lab.setup(self, _kit_lab, _shot_path)
	add_child(lab)


func _update_shot(delta: float) -> void:
	if _kit_lab != "":
		return
	if _shot_path != "" and _shot_menu:
		_shot_timer += delta
		if _shot_timer > maxf(1.2, _shot_at):  # later with --shot-at (the forge screen, say)
			get_viewport().get_texture().get_image().save_png(_shot_path)
			print("MFTR: saved screenshot to ", _shot_path)
			get_tree().quit()
		return
	if _shot_path != "" and _shot_queues:
		if client.phase() == "queues":
			_shot_timer += delta
		if _shot_timer > 1.2:
			get_viewport().get_texture().get_image().save_png(_shot_path)
			print("MFTR: saved screenshot to ", _shot_path)
			get_tree().quit()
		return
	if _shot_path != "" and _shot_loading:
		_shot_timer += delta
		if client.phase() == "lobby" and _shot_timer > 2.0 and not _lobby_ready:
			client.lobby_ready(true)
			_lobby_ready = true
		if loading_panel != null and _loading_age > 1.2:
			get_viewport().get_texture().get_image().save_png(_shot_path)
			print("MFTR: saved screenshot to ", _shot_path)
			get_tree().quit()
		return
	if _shot_path != "" and _shot_lobby and client.phase() == "lobby":
		_shot_timer += delta
		if _shot_timer > 0.6 and _shot_timer - delta <= 0.6:
			# (a reroll would give up a champion brought)
			if _bring_path == "":
				client.lobby_reroll()
			client.lobby_bots(2)
		elif _shot_timer > 3.0:
			get_viewport().get_texture().get_image().save_png(_shot_path)
			print("MFTR: saved screenshot to ", _shot_path)
			get_tree().quit()
		return
	if _shot_path == "" or client.phase() != "playing" or not _map_built:
		return
	_shot_timer += delta
	if _shot_inspect != "" and _inspect_id < 0 and _shot_timer > _shot_at - 1.5:
		_shot_open_inspect()
	if _shot_season != "" and _shot_timer > _shot_at - 1.5:
		settings.season = _shot_season  # as if picked in Settings mid-match
		_shot_season = ""
	if _shot_ping and _shot_timer > _shot_at - 2.0 and _shot_timer - delta <= _shot_at - 2.0:
		var c := client.own_position()
		client.ping("group", c + (_map_geo.size / 2.0 - c).normalized() * 600.0, -1)
		_ping_gesture = {"start": overlay.size / 2.0 + Vector2(220, -60), "at": c}
	# Everything aims toward the arena's center, whichever side we spawned on.
	var own := client.own_position()
	var size: Vector2 = _map_geo.size
	var inward := (size / 2.0 - own).normalized()
	var side := Vector2(-inward.y, inward.x)
	if not _shot_moved and _shot_timer > 1.0:
		for slot in 0 if _shot_keep_points else 3:
			client.level_up(slot)  # ranked modes start with points to spend
		if _shot_claim:
			client.choose_spell(1)
		if _shot_shop:
			if _shot_shop_pretend != "":
				var parts := _shot_shop_pretend.split(":")
				var ids := PackedInt32Array()
				for id in (parts[1].split(",") if parts.size() > 1 else PackedStringArray()):
					ids.append(int(id))
				client.shop_pretend(ids, int(parts[0]))
				shop.pretend = {"gold": int(parts[0]), "items": Array(ids), "charges": [], "can_undo": true}
			for item in ([] if _shot_shop_pretend != "" else [7, 1, 3]):  # Boots, Long Knife, Vital Crystal
				client.buy(item)
				if shopkeepers != null:
					shopkeepers.purchase()
			_toggle_shop()
			if _shot_shop_pick != 0:
				shop.choose(_shot_shop_pick)
				shop._open_tab(1)
		client.cast(1, own + inward * 700.0 + side * 200.0)
		_shot_moved = true
	elif _shot_moved and _shot_timer > 1.4 and _shot_timer - delta <= 1.4:
		client.cast(2 if _shot_veil else 0, own + inward * 800.0 - side * 250.0)
		if not _shot_veil:  # a veil's capture stays in the cloud (the stealth tint)
			client.move_to(own + inward * 600.0 - side * 500.0)
			_show_click_marker(_to_world(own + inward * 600.0 - side * 500.0), OWN_COLOR)
	elif _shot_moved and not _shot_veil and _shot_timer > 1.7 and _shot_timer - delta <= 1.7:
		client.cast(4, own + side * 400.0)
	elif _shot_ward and _shot_moved and _shot_timer > 2.5 and _shot_timer - delta <= 2.5:
		client.use_trinket(own + inward * 450.0)
	elif _shot_goto != null and _shot_moved and _shot_timer > 2.0 and fmod(_shot_timer, 2.0) < delta:
		if _shot_goto_fight and _shot_timer > 92.0:
			client.attack_move(_shot_goto)
		else:
			client.move_to(_shot_goto)
	elif _shot_recall and _shot_moved and _shot_timer > _shot_at - 3.0 and _shot_timer - delta <= _shot_at - 3.0:
		client.recall()
	elif _shot_charge and _shot_moved and _shot_timer > 2.0 and _shot_timer <= _shot_at:
		# Into the fight: keep attack-moving to mid, casting at whatever's ahead.
		settings.camera_locked = true
		if fmod(_shot_timer, 1.0) < delta:
			client.attack_move(own + inward * 9000.0)  # into the enemy's side, where the fight is
			var aim := own + inward * 600.0
			client.cast(int(_shot_timer) % 3, aim)
	elif _shot_numbers and _shot_moved and _shot_timer <= _shot_at and fmod(_shot_timer, 0.18) < delta and own_body != null:
		var samples := [["physical", 64.0, false, false], ["magic", 212.0, false, false], ["true", 40.0, false, false], ["physical", 118.0, false, true], ["magic", 90.0, true, false]]
		var x: Array = samples[int(_shot_timer / 0.18) % samples.size()]
		var color: Color = {"physical": Color(1.0, 0.62, 0.24), "magic": Color(0.45, 0.68, 1.0), "true": Color(1, 1, 1)}[x[0]]
		var text := "%d" % roundi(x[1])
		if x[2]:
			color = Color(0.42, 0.95, 0.5)
			text = "+" + text
		elif x[3]:
			color = Color(1.0, 0.3, 0.28)
			text = "-" + text
		floaters.append({ "pos": own_body.position + Vector3(2.0, 0, 0), "text": text, "color": color, "age": 0.0, "size": clampf(19.0 + x[1] / 28.0, 19.0, 34.0), "drift": randf_range(-0.6, 0.6), "life": 1.0 })
	elif _shot_settings >= 0 and _shot_moved and settings_panel == null:
		_open_settings()
		settings_panel.tabs.current_tab = _shot_settings
	elif _shot_collapse and _shot_moved and _shot_timer > _shot_at - 2.0 and _shot_timer - delta <= _shot_at - 2.0:
		# Structure collapse review (15 §5): look at the structure nearest the look point...
		var look: Vector2 = _shot_look if _shot_look != null else client.own_position()
		var best = null
		for id in remote_bodies:
			var b: Node3D = remote_bodies[id]
			if b.get_meta("prop", "") == _shot_collapse_kind and (best == null or Vector2(b.position.x, b.position.z).distance_to(look * UNITS_TO_METERS) < Vector2(best.position.x, best.position.z).distance_to(look * UNITS_TO_METERS)):
				best = b
		if best != null:
			_shot_look = Vector2(best.position.x, best.position.z) / UNITS_TO_METERS
			_shot_collapse_body = best
	elif _shot_collapse and _shot_moved and _shot_timer > _shot_at - 0.2 and _shot_timer - delta <= _shot_at - 0.2:
		# ...and bring it down (client only).
		if _shot_collapse_body != null:
			_collapse(_shot_collapse_body)
	elif _shot_moved and _shot_timer > _shot_at and _shot_seq > 0 and _shot_timer - _shot_seq_last < _shot_seq_every:
		pass
	elif _shot_moved and _shot_timer > _shot_at and _shot_seq > 0:
		# A frame sequence (14 §6 reviews): <path>_000.png, _001, ...
		_shot_seq_last = _shot_timer
		get_viewport().get_texture().get_image().save_png(_shot_path.get_basename() + "_%03d.png" % _shot_seq_i)
		_shot_seq_i += 1
		if _shot_seq_i >= _shot_seq:
			print("MFTR: saved %d frames to " % _shot_seq, _shot_path.get_basename(), "_*.png")
			get_tree().quit()
	elif _shot_moved and _shot_timer > _shot_at and not _shot_tour.is_empty():
		# A tour (map art reviews): look at each point, let the camera settle, save
		# <path>_<i>.png.
		if _shot_tour_at == 0.0:
			_shot_look = _shot_tour[0]
			_shot_tour_at = _shot_timer
		elif _shot_timer - _shot_tour_at > 1.2:
			get_viewport().get_texture().get_image().save_png(_shot_path.get_basename() + "_%d.png" % _shot_tour_i)
			_shot_tour_i += 1
			if _shot_tour_i >= _shot_tour.size():
				print("MFTR: saved %d tour shots to " % _shot_tour.size(), _shot_path.get_basename(), "_*.png")
				get_tree().quit()
			else:
				_shot_look = _shot_tour[_shot_tour_i]
				_shot_tour_at = _shot_timer
	elif _shot_moved and _shot_timer > _shot_at:
		get_viewport().get_texture().get_image().save_png(_shot_path)
		print("MFTR: saved screenshot to ", _shot_path)
		get_tree().quit()


func _build_world() -> void:
	MapView.paint_world()
	# Light (05 §5): a warm late-afternoon sun with soft shadows, a cool sky fill so shade reads
	# blue rather than grey, a filmic tonemap, bloom on what glows (crystals, braziers,
	# missiles), a light haze with depth, and a gentle grade.
	var env := WorldEnvironment.new()
	var e := Environment.new()
	e.background_mode = Environment.BG_COLOR
	e.background_color = Color(0.08, 0.09, 0.1)
	e.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	e.ambient_light_color = Color(0.56, 0.66, 0.82)
	e.ambient_light_energy = 0.62
	e.tonemap_mode = Environment.TONE_MAPPER_FILMIC
	e.tonemap_exposure = 1.25
	e.tonemap_white = 4.0
	e.glow_enabled = true
	e.glow_intensity = 0.55
	e.glow_strength = 1.0
	e.glow_bloom = 0.0
	e.glow_hdr_threshold = 0.9
	e.glow_hdr_scale = 2.0
	e.glow_blend_mode = Environment.GLOW_BLEND_MODE_SOFTLIGHT
	for i in 7:
		e.set_glow_level(i, 1.0 if i in [1, 2, 3] else 0.0)
	# Haze only toward the top of the screen (farther from the camera), none near the action.
	e.fog_enabled = true
	e.fog_mode = Environment.FOG_MODE_DEPTH
	e.fog_light_color = Color(0.6, 0.68, 0.78)
	e.fog_light_energy = 1.0
	e.fog_density = 0.35
	e.fog_depth_begin = 24.0
	e.fog_depth_end = 60.0
	e.fog_depth_curve = 1.6
	e.fog_sky_affect = 0.0
	e.adjustment_enabled = true
	e.adjustment_contrast = 1.08
	e.adjustment_saturation = 1.18
	env.environment = e
	world_env = e
	add_child(env)

	sun = DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-52, -38, 0)
	sun.light_color = Color(1.0, 0.94, 0.84)
	sun.light_energy = 1.25
	sun.shadow_enabled = true
	sun.shadow_opacity = 0.72
	sun.shadow_blur = 1.6
	sun.shadow_bias = 0.04
	sun.shadow_normal_bias = 1.2
	sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS
	sun.directional_shadow_max_distance = 45.0
	sun.directional_shadow_split_1 = 0.4
	add_child(sun)
	Seasons.apply_light(Seasons.SUMMER, e, sun)
	sun.shadow_opacity = 0.9
	weather = preload("res://scripts/weather.gd").new()
	weather.name = "Weather"
	add_child(weather)
	weather.setup(e, sun)
	weather.thunder.connect(func(event: String, gain: float): sfx.play_flat(event, "Ambience", gain))

	# A soft vignette over the view (15 §7): the corners darker, the fight brighter.
	var vig_layer := CanvasLayer.new()
	vig_layer.layer = 0
	add_child(vig_layer)
	vignette = ColorRect.new()
	vignette.set_anchors_preset(Control.PRESET_FULL_RECT)
	vignette.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var vm := ShaderMaterial.new()
	vm.shader = load("res://shaders/vignette.gdshader")
	vignette.material = vm
	vignette.visible = false
	vig_layer.add_child(vignette)

	ground = MeshInstance3D.new()
	_size_ground(Vector2(ARENA_U, ARENA_U))
	var mat := ShaderMaterial.new()
	mat.shader = load("res://shaders/ground.gdshader")
	ground.material_override = mat
	add_child(ground)

	camera = Camera3D.new()
	camera.fov = CAMERA_VFOV_DEG
	camera.keep_aspect = Camera3D.KEEP_HEIGHT
	camera.far = 200.0
	add_child(camera)
	camera.make_current()

	click_marker = MeshInstance3D.new()
	var torus := _hoop(0.75, 0.9)
	click_marker.mesh = torus
	click_marker.material_override = _unshaded(Color(0.45, 0.75, 1.0))
	click_marker.visible = false
	add_child(click_marker)

	var hud := CanvasLayer.new()
	add_child(hud)
	overlay = Control.new()
	overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	overlay.mouse_filter = Control.MOUSE_FILTER_IGNORE
	overlay.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	overlay.draw.connect(_draw_overlay)
	hud.add_child(overlay)
	ability_tip = preload("res://scripts/ability_tooltip.gd").new()
	# Tooltips over everything, the windows included.
	var tips := CanvasLayer.new()
	tips.layer = 10
	add_child(tips)
	tips.add_child(ability_tip)
	net_label = Label.new()
	net_label.position = Vector2(16, 16)
	net_label.add_theme_font_size_override("font_size", 16)
	net_label.add_theme_color_override("font_shadow_color", Color.BLACK)
	hud.add_child(net_label)


func _build_effects() -> void:
	kit_fx = preload("res://scripts/kit_fx.gd").new()
	kit_fx.main = self
	kit_light = preload("res://scripts/kit_light.gd").new()
	kit_light.main = self
	add_child(kit_light)
	kit_fire = KitFire.new()
	kit_fire.main = self
	add_child(kit_fire)
	add_child(kit_fx)
	kit_units = KitUnits.new()
	kit_units.main = self
	add_child(kit_units)
	aim_preview = preload("res://scripts/aim_preview.gd").new()
	aim_preview.main = self
	add_child(aim_preview)
	terrain_fx = preload("res://scripts/terrain_fx.gd").new()
	terrain_fx.main = self
	add_child(terrain_fx)
	tie_fx = preload("res://scripts/tie_fx.gd").new()
	tie_fx.main = self
	add_child(tie_fx)
	vfx = preload("res://scripts/vfx.gd").new()
	add_child(vfx)
	sfx = preload("res://scripts/sfx.gd").new()
	add_child(sfx)


## `--dump-portraits DIR`: render every champion's portraits to DIR as PNGs, then quit (review).
func _dump_portraits(dir: String) -> void:
	var names: PackedStringArray = client.champion_names()
	portraits.prepare(Array(names))
	for n in names:
		while not portraits.is_done(n):
			portraits.portrait(n)
			await portraits.rendered
		for kind in ["bust", "round", "small", "full"]:
			var t: Texture2D = portraits.portrait(n, kind)
			if t != null:
				t.get_image().save_png("%s/%s_%s.png" % [dir, n.to_lower(), kind])
	print("MFTR: portraits saved to ", dir)
	get_tree().quit()


## Every item's icon as the game draws it (18 §8): rendered from its model, on its tier's
## backdrop, in a sheet of 10 columns, catalog order.
func _dump_item_icons(path: String) -> void:
	ItemIcons.art_root = _art_root()
	var all: Array = client.item_list()
	var keys := all.map(func(it): return "item:" + ItemIcons.key_of(it.name))
	portraits.prepare(keys)
	for k in keys:
		while not portraits.is_done(k):
			portraits.portrait(k)
			await portraits.rendered
	var cols := 10
	var cell := 132
	var sheet := Image.create(cols * cell, ((all.size() + cols - 1) / cols) * cell, false, Image.FORMAT_RGBA8)
	sheet.fill(Color(0.05, 0.06, 0.08))
	for i in all.size():
		var img: Image = ItemIcons.icon(all[i]).get_image()
		img.clear_mipmaps()
		img.convert(Image.FORMAT_RGBA8)
		sheet.blend_rect(img, Rect2i(0, 0, img.get_width(), img.get_height()), Vector2i((i % cols) * cell + 2, (i / cols) * cell + 2))
	sheet.save_png(path)
	print("MFTR: item icons saved to ", path)
	get_tree().quit()


## The Audio settings, applied when they change (or the window gains or loses focus).
func _apply_audio() -> void:
	var muted: bool = settings.mute_in_background and not _focused
	var want := [settings.master_volume, settings.effects_volume, settings.interface_volume, settings.ambience_volume, muted]
	if want == _audio_applied:
		return
	_audio_applied = want
	sfx.apply_volumes(settings.master_volume, settings.effects_volume, settings.interface_volume, settings.ambience_volume, muted)


func _notification(what: int) -> void:
	if what == NOTIFICATION_APPLICATION_FOCUS_OUT:
		_focused = false
		if aim_preview != null:
			aim_preview.drop()
	elif what == NOTIFICATION_APPLICATION_FOCUS_IN:
		_focused = true


## The HUD scale (Settings → Interface): every 2D layer (the HUD, windows, menus, tooltips) is
## scaled by the window's height over 1080 (the HUD is laid out for 1080p) times the player's
## share. The 3D view is untouched: it renders at the window's full resolution. Mouse positions,
## `project_ray_*` and `unproject_position` are all in the scaled 2D space, so they still agree.
func _apply_hud_scale() -> void:
	var win := get_window()
	var screen := clampf(win.size.y / 1080.0, HUD_SCREEN_MIN, 4.0)
	var k: float = screen * settings.hud_scale / 100.0
	if absf(win.content_scale_factor - k) > 1e-3:
		win.content_scale_factor = k
	# Custom cursors are drawn in screen pixels: the cursor grows with the HUD.
	GameCursor.set_scale(k)


## The Graphics settings, applied when they change: the window, anti-aliasing and render scale
## (05 §6), the frame rate, the shadows, the world's detail and the effects.
func _apply_graphics() -> void:
	var want := [settings.shadow_quality, settings.world_detail, settings.bloom, settings.atmosphere, atmosphere != null,
		settings.window_mode, settings.antialias, settings.render_scale, settings.fps_limit, settings.vsync]
	if want == _graphics_applied:
		return
	_graphics_applied = want
	_apply_display()
	_apply_shadows()
	RenderingServer.global_shader_parameter_set("world_detail", WORLD_DETAIL_LEVELS[settings.world_detail])
	weather.set_detail(settings.world_detail)
	if has_node("MapView"):
		get_node("MapView").bend_grass = settings.world_detail != "low"
	world_env.glow_enabled = settings.bloom
	if atmosphere != null:
		atmosphere.set_enabled(settings.atmosphere, settings.atmosphere)


## The `world_detail` shader global for each World detail setting (`world.gdshaderinc`).
const WORLD_DETAIL_LEVELS := {"low": 0, "medium": 1, "high": 2}
## Shadow quality (05 §6): the shadow map's size (shared by both splits), its edges' filter
## (`RenderingServer.ShadowQuality`) and how many splits the view's depth is cut into. High is
## the design's (05 §5); Low gives the whole view one split, coarser near the camera.
const SHADOW_LEVELS := {
	"ultra": [8192, RenderingServer.SHADOW_QUALITY_SOFT_HIGH, 2],
	"high": [4096, RenderingServer.SHADOW_QUALITY_SOFT_LOW, 2],
	"medium": [2048, RenderingServer.SHADOW_QUALITY_SOFT_LOW, 2],
	"low": [2048, RenderingServer.SHADOW_QUALITY_SOFT_VERY_LOW, 1],
}


func _apply_shadows() -> void:
	var level: Array = SHADOW_LEVELS.get(settings.shadow_quality, [])
	sun.shadow_enabled = not level.is_empty()
	# Without shadows, the still world's baked ones stand in (15 §7).
	RenderingServer.global_shader_parameter_set("baked_sun", 1.0 if level.is_empty() else 0.0)
	if level.is_empty():
		return
	RenderingServer.directional_shadow_atlas_set_size(level[0], true)
	RenderingServer.directional_soft_shadow_filter_set_quality(level[1])
	sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS if level[2] == 2 else DirectionalLight3D.SHADOW_ORTHOGONAL


## The window mode, anti-aliasing and the world's render scale. Scripted captures keep the window
## they were started with, so every capture is the same size.
func _apply_display() -> void:
	var vp := get_viewport()
	var aa: String = settings.antialias
	# A demonstration is a second world on screen: on integrated graphics, 2x is a fifth faster and
	# hard to tell from 4x at that size.
	if demo_of != null and aa == "msaa4" and RenderingServer.get_video_adapter_type() == RenderingDevice.DEVICE_TYPE_INTEGRATED_GPU:
		aa = "msaa2"
	vp.msaa_3d = {"msaa4": Viewport.MSAA_4X, "msaa2": Viewport.MSAA_2X}.get(aa, Viewport.MSAA_DISABLED)
	vp.screen_space_aa = Viewport.SCREEN_SPACE_AA_FXAA if aa == "fxaa" else Viewport.SCREEN_SPACE_AA_DISABLED
	var scale: float = settings.render_scale / 100.0
	# Bilinear: under 1 it upscales, over 1 it's a supersample. (FSR needs the Forward+ renderer;
	# we use Mobile.)
	vp.scaling_3d_mode = Viewport.SCALING_3D_MODE_BILINEAR
	vp.scaling_3d_scale = scale
	if demo_of != null:
		return
	Engine.max_fps = settings.fps_limit
	if _fixed_window or DisplayServer.get_name() == "headless":
		return
	var mode: Window.Mode = {"borderless": Window.MODE_FULLSCREEN, "fullscreen": Window.MODE_EXCLUSIVE_FULLSCREEN}.get(settings.window_mode, Window.MODE_WINDOWED)
	var win := get_window()
	if win.mode != mode and not (mode == Window.MODE_WINDOWED and win.mode == Window.MODE_MAXIMIZED):
		win.mode = mode
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_ENABLED if settings.vsync else DisplayServer.VSYNC_DISABLED)


## ---- Demonstrations (28 §3) ----------------------------------------------------------------------
## The champion catalog watches a practice server through a second main, inside its own viewport:
## the same world, bodies, effects and sounds as a match, without the menus, the HUD or any say
## over the window, the settings or the saved servers. `demo.gd` owns it.

var demo_of = null                       # the main whose menu shows us (null: we're the game)


func _ready_demo() -> void:
	settings = demo_of.settings
	portraits = demo_of.portraits
	champion_model = demo_of.champion_model
	champion_models = demo_of.champion_models
	minion_models = demo_of.minion_models
	_build_world()
	_build_effects()
	sfx.share(demo_of.sfx)
	client = MatchClient.new()
	sounds = preload("res://scripts/sounds.gd").new()
	add_child(sounds)
	sounds.setup(sfx, client, settings, _unit_world_pos)
	settling.host = self
	preload("res://scripts/tie_sounds.gd").new().setup(self)
	sounds.always = "clear"
	add_child(client)
	client.set_spectate(true)


## The arena on a summer's day whatever the season and the weather, so that everything reads, with
## a lane map's ground in place of the test arena's grid.
func _dress_for_demo(geo: Dictionary, pace: Pace) -> void:
	_season = "summer"
	geo["season"] = _season
	var snow := MapView.snow
	await _dress_map(geo, pace)
	MapView.snow = snow
	var gm: ShaderMaterial = ground.material_override
	gm.set_shader_parameter("control", ImageTexture.create_from_image(geo.ground))
	gm.set_shader_parameter("control_on", true)
	gm.set_shader_parameter("map_size", geo.size * UNITS_TO_METERS)
	gm.set_shader_parameter("lane_mode", 1.0)


func _process_demo(delta: float) -> void:
	var playing := client.phase() == "playing"
	if playing and not _map_started:
		_build_map()
	elif _pace != null:
		_pace.step()
	if not _map_built:
		return
	_place_camera(_to_world(_shot_look if _shot_look != null else _map_geo.size / 2.0))
	_process_world(delta)
	sounds.frame(delta, client.phase(), {}, null, remote_info, false)
	_update_fx(delta)
	if atmosphere != null:
		atmosphere.update(delta, _look_point)
	weather.update(delta, _look_point, get_node_or_null("MapView"), null)
	_apply_graphics()
	_hud_dt = delta
	overlay.queue_redraw()


## The menus' backdrop, behind every screen that isn't the match itself.
func _build_backdrop() -> void:
	backdrop = CanvasLayer.new()
	backdrop.layer = -1
	add_child(backdrop)
	var bg := ColorRect.new()
	bg.set_anchors_preset(Control.PRESET_FULL_RECT)
	bg.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/backdrop.gdshader")
	bg.material = m
	backdrop.add_child(bg)
	if DisplayServer.get_name() == "headless":
		return
	stage = Stage.new()
	backdrop.add_child(stage)
	stage.setup(_model_for, _model_ready, CHAMPION_COLORS)
	backdrop.add_child(stage.view)
	# Behind the panels of joining and champion select: the picture a little darker.
	stage_dim = ColorRect.new()
	stage_dim.color = Color(0.02, 0.026, 0.045)
	stage_dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	stage_dim.mouse_filter = Control.MOUSE_FILTER_IGNORE
	stage_dim.modulate.a = 0.0
	backdrop.add_child(stage_dim)


const Stage := preload("res://scripts/stage.gd")
var stage: Node                          # stage.gd: the living backdrop (null when headless)
var stage_dim: ColorRect
var _stage_loading := false
var _stage_wait := 0.0


## The backdrop covers every screen that isn't the match. The 2D one is there from the first
## frame; the stage loads once the menu is up, and is gone when the match is on screen.
func _update_backdrop(phase: String, delta: float) -> void:
	backdrop.visible = phase != "playing" or loading_panel != null
	# Nothing of the match's world is on screen behind it: don't draw it.
	get_viewport().disable_3d = backdrop.visible and phase != "playing"
	var bg: ColorRect = backdrop.get_child(0)
	(bg.material as ShaderMaterial).set_shader_parameter("aspect", overlay.size.x / maxf(overlay.size.y, 1.0))
	if stage == null:
		return
	if not backdrop.visible:
		stage.leave()
		stage = null
		return
	if not _stage_loading:
		# Not in the menu's first moments, while it slides in, nor when a match is on its way.
		_stage_wait += delta
		if _stage_wait > 0.5 and not Solo.running() and phase not in ["joining", "playing"]:
			_stage_loading = true
			_load_stage()
		return
	stage.set_quality(settings.world_detail == "high", settings.render_scale, settings.antialias, settings.shadow_quality != "off", settings.bloom)
	stage.set_size(Vector2(get_window().size))
	# An editor over everything, or a match loading: the last picture stays, and costs nothing.
	stage.frozen = loading_panel != null or phase in ["joining", "playing"] or get_tree().get_nodes_in_group("editors").size() > 0 or (menu_panel != null and menu_panel.covers_stage())
	if menu_panel == null:
		stage.look("lobby" if lobby_panel != null else "side")
	if lobby_panel != null:
		if _lobby_space != null and is_instance_valid(_lobby_space) and _lobby_space.size.y > 60.0:
			var room := _lobby_space.get_global_rect()
			stage.fit("lobby", room.position.y / overlay.size.y, room.end.y / overlay.size.y)
			_lobby_space.modulate.a = 1.0 - stage.alpha
		for slot in _last_lobby.get("slots", []):
			if slot.you and slot.champion != "":
				stage.show_champion(slot.champion)
	stage.view.modulate.a = stage.alpha
	bg.visible = stage.alpha < 1.0
	var dim := 0.0 if menu_panel != null else (0.72 if loading_panel != null else 0.35)
	stage_dim.modulate.a = lerpf(stage_dim.modulate.a, dim, minf(1.0, delta * 6.0))


func _load_stage() -> void:
	stage.set_quality(settings.world_detail == "high", settings.render_scale, settings.antialias, settings.shadow_quality != "off", settings.bloom)
	stage.set_size(Vector2(get_window().size))
	var text := ""
	if solo.map != "":
		text = FileAccess.get_file_as_string(solo.map)
	if text == "":
		text = MftrMaps.crossroads() if Solo.mode_info(solo.mode).kind == "classic" else MftrMaps.bridge()
	_map_season = str(MftrMaps.parse(text).get("season", "summer"))
	await stage.load_map(text, _wanted_season())
	if stage != null:
		print("MFTR: backdrop built over %s frames, %s ms at most at a time" % stage.load_ms)


## A flat-looking ring, as under every unit. Godot's own torus has 4096 triangles, and every
## minion stands on one: in a fight they cost integrated graphics 0.9 of 13.4 ms, and as coarse as
## this nothing that can be measured. Those of a size are shared.
var _hoops := {}
func _hoop(inner: float, outer: float) -> TorusMesh:
	var key := Vector2(inner, outer)
	if not _hoops.has(key):
		var torus := TorusMesh.new()
		torus.inner_radius = inner
		torus.outer_radius = outer
		torus.rings = 48
		torus.ring_segments = 4
		_hoops[key] = torus
	return _hoops[key]


func _unshaded(color: Color, alpha := 1.0) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	m.albedo_color = Color(color.r, color.g, color.b, alpha)
	if alpha < 1.0:
		m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	return m


## Placeholder champions with distinct silhouettes (05 §1): Ember is a capsule with a floating
## orb, Vesper a slimmer column with a pointed hood. The ground ring is the gameplay radius,
## the honest hitbox.
## Placeholder silhouettes: each champion gets an identity color and a shape that reads at
## gameplay zoom (05 §2: silhouette first). Real models come later.
const CHAMPION_COLORS := {
	"Ember": Color(0.62, 0.36, 0.22),
	"Vesper": Color(0.34, 0.42, 0.36),
	"Bastion": Color(0.45, 0.5, 0.58),
	"Rook": Color(0.55, 0.3, 0.27),
	"Lumen": Color(0.86, 0.82, 0.62),
	"Shade": Color(0.32, 0.24, 0.42),
	"Quill": Color(0.2, 0.5, 0.55),
	"Cairn": Color(0.45, 0.5, 0.3),
	"Marrow": Color(0.62, 0.58, 0.5),
	"Wren": Color(0.6, 0.3, 0.5),
	"Troth": Color(0.27, 0.3, 0.42),
	"Kedge": Color(0.78, 0.58, 0.16),
}


func _part(parent: Node3D, mesh: Mesh, pos: Vector3, mat: Material, rot := Vector3.ZERO) -> MeshInstance3D:
	var n := MeshInstance3D.new()
	n.set_meta("placeholder", true)
	n.mesh = mesh
	n.position = pos
	n.rotation_degrees = rot
	n.material_override = mat
	parent.add_child(n)
	return n


func _make_champion(color: Color, champion: String) -> Node3D:
	var body := MeshInstance3D.new()
	# Identity color per champion; the team accent is a band at the feet plus the ring.
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/champion.gdshader")
	m.set_shader_parameter("base_color", CHAMPION_COLORS.get(champion, Color(0.5, 0.5, 0.5)))
	m.set_shader_parameter("team_accent", color)
	match champion:
		"Vesper":
			var cyl := CylinderMesh.new()
			cyl.top_radius = 0.22
			cyl.bottom_radius = 0.3
			cyl.height = 1.5
			body.mesh = cyl
			var cone := CylinderMesh.new()
			cone.top_radius = 0.0
			cone.bottom_radius = 0.28
			cone.height = 0.45
			_part(body, cone, Vector3(0, 0.95, 0), m)
		"Bastion":
			# Broad and blocky, with shoulder slabs: the tank reads as a wall.
			var box := BoxMesh.new()
			box.size = Vector3(0.95, 1.45, 0.7)
			body.mesh = box
			var slab := BoxMesh.new()
			slab.size = Vector3(0.4, 0.22, 0.8)
			_part(body, slab, Vector3(-0.62, 0.62, 0), m)
			_part(body, slab, Vector3(0.62, 0.62, 0), m)
		"Rook":
			# Stocky capsule with a big hammer head over the shoulder.
			var cap := CapsuleMesh.new()
			cap.radius = 0.46
			cap.height = 1.55
			body.mesh = cap
			var haft := CylinderMesh.new()
			haft.top_radius = 0.04
			haft.bottom_radius = 0.04
			haft.height = 1.3
			_part(body, haft, Vector3(0.5, 0.35, 0), _unshaded(Color(0.35, 0.25, 0.18)), Vector3(0, 0, -25))
			var head := BoxMesh.new()
			head.size = Vector3(0.42, 0.28, 0.28)
			_part(body, head, Vector3(0.78, 0.92, 0), m, Vector3(0, 0, -25))
		"Lumen":
			# Slender, with a glowing halo.
			var cyl := CylinderMesh.new()
			cyl.top_radius = 0.16
			cyl.bottom_radius = 0.34
			cyl.height = 1.55
			body.mesh = cyl
			var halo := _hoop(0.22, 0.28)
			_part(body, halo, Vector3(0, 1.0, 0), _unshaded(Color(1.0, 0.95, 0.65)))
		"Shade":
			# A sharp three-sided blade of a body with two forward blades.
			var prism := CylinderMesh.new()
			prism.top_radius = 0.05
			prism.bottom_radius = 0.38
			prism.height = 1.65
			prism.radial_segments = 3
			body.mesh = prism
			var blade := BoxMesh.new()
			blade.size = Vector3(0.06, 0.06, 0.6)
			var steel := _unshaded(Color(0.8, 0.82, 0.9))
			_part(body, blade, Vector3(0.32, 0.0, 0.25), steel, Vector3(0, -15, 0))
			_part(body, blade, Vector3(-0.32, 0.0, 0.25), steel, Vector3(0, 15, 0))
		"Quill":
			# Tall and thin, with a long glowing quill raised over the shoulder: artillery.
			var cyl := CylinderMesh.new()
			cyl.top_radius = 0.14
			cyl.bottom_radius = 0.3
			cyl.height = 1.6
			body.mesh = cyl
			var spine := CylinderMesh.new()
			spine.top_radius = 0.0
			spine.bottom_radius = 0.06
			spine.height = 1.2
			_part(body, spine, Vector3(0.3, 0.9, 0), _unshaded(Color(0.6, 0.95, 1.0)), Vector3(0, 0, -30))
		"Cairn":
			# Stacked stones, widest at the base: the warden holds ground.
			var base := BoxMesh.new()
			base.size = Vector3(1.0, 0.7, 0.8)
			body.mesh = base
			var mid := BoxMesh.new()
			mid.size = Vector3(0.75, 0.5, 0.6)
			_part(body, mid, Vector3(0, 0.6, 0), m, Vector3(0, 20, 0))
			var top := BoxMesh.new()
			top.size = Vector3(0.45, 0.35, 0.4)
			_part(body, top, Vector3(0, 1.02, 0), m, Vector3(0, -15, 0))
		"Marrow":
			# Hunched capsule with two dark horns.
			var cap := CapsuleMesh.new()
			cap.radius = 0.38
			cap.height = 1.45
			body.mesh = cap
			var horn := CylinderMesh.new()
			horn.top_radius = 0.0
			horn.bottom_radius = 0.07
			horn.height = 0.45
			var dark := _unshaded(Color(0.2, 0.16, 0.2))
			_part(body, horn, Vector3(0.2, 0.8, 0), dark, Vector3(0, 0, -25))
			_part(body, horn, Vector3(-0.2, 0.8, 0), dark, Vector3(0, 0, 25))
		"Wren":
			# Small and light, with swept-back wings.
			var cone := CylinderMesh.new()
			cone.top_radius = 0.1
			cone.bottom_radius = 0.3
			cone.height = 1.35
			body.mesh = cone
			var wing := BoxMesh.new()
			wing.size = Vector3(0.55, 0.05, 0.28)
			_part(body, wing, Vector3(0.36, 0.35, -0.1), m, Vector3(0, 25, 20))
			_part(body, wing, Vector3(-0.36, 0.35, -0.1), m, Vector3(0, -25, -20))
		_:
			var capsule := CapsuleMesh.new()
			capsule.radius = CHAMPION_RADIUS_U * UNITS_TO_METERS * 0.6
			capsule.height = 1.7
			body.mesh = capsule
			var sphere := SphereMesh.new()
			sphere.radius = 0.14
			sphere.height = 0.28
			sphere.radial_segments = 24
			sphere.rings = 12
			_part(body, sphere, Vector3(0.45, 0.55, 0), _unshaded(Color(1.0, 0.7, 0.3)))
	body.material_override = m
	var outline := _outline_material(color)
	outline.set_shader_parameter("hull_in_tangent", false)
	m.next_pass = outline
	body.set_meta("outline", outline)
	body.set_meta("flash_mats", [m])
	body.set_meta("placeholder_mesh", body.mesh)
	var ring := MeshInstance3D.new()
	var torus := _hoop(CHAMPION_RADIUS_U * UNITS_TO_METERS - 0.05, CHAMPION_RADIUS_U * UNITS_TO_METERS)
	ring.mesh = torus
	ring.position = Vector3(0, -0.84, 0)
	ring.material_override = _unshaded(color)
	body.add_child(ring)
	body.add_child(_make_shield_bubble())
	body.add_child(_make_stun_indicator())
	body.add_child(_make_root_indicator())
	body.add_child(_make_slow_indicator())
	if champion_model != null:
		# Asked before it's drawn: a forge done meanwhile must still take the stand-in's place.
		var ready := _model_ready(champion)
		_attach_model(body, color, champion)
		if not ready:
			MftrModel.forge_first(PackedStringArray([champion]))
			_stand_ins.append({"body": body, "color": color, "champion": champion})
	_apply_model_mode(body)
	return body


var _stand_ins := []                    # { body, color, champion }: drawn as the template until forged


## The champions forged since take their stand-ins' places.
func _swap_stand_ins() -> void:
	for s in _stand_ins.duplicate():
		if not is_instance_valid(s.body):
			_stand_ins.erase(s)
		elif _model_ready(s.champion):
			_stand_ins.erase(s)
			var body: MeshInstance3D = s.body
			body.get_meta("rig").model.queue_free()
			body.set_meta("flash_mats", body.get_meta("flash_mats").slice(0, 1))  # the placeholder's
			_attach_model(body, s.color, s.champion)
			_apply_model_mode(body)


func _outline_material(team: Color) -> ShaderMaterial:
	var o := ShaderMaterial.new()
	o.shader = load("res://shaders/outline.gdshader")
	o.set_shader_parameter("color", ENEMY_COLOR if team == ENEMY_COLOR else team.lerp(Color.WHITE, 0.3))
	return o


## The template model under `body`: one material per surface by slot, the team accent, the
## champion's identity color on cloth, the outline as a second pass, and its animator.
func _attach_model(body: MeshInstance3D, team: Color, champion: String, pack: MftrModel = null, lift := MODEL_LIFT) -> void:
	var source := pack if pack != null else _model_for(champion)
	var template := source == champion_model
	var model: Node3D = source.instantiate()
	model.position = Vector3(0, lift, 0)
	body.add_child(model)
	# Hanging hair and cloth swing on spring bones (22 §4.5).
	var springs := Springs.attach(model, source)
	var mesh: MeshInstance3D = model.get_node("Skeleton/Mesh")
	var outline: ShaderMaterial = body.get_meta("outline")
	var mats := []
	var slots := source.surface_slots()
	for i in slots.size():
		var m := ShaderMaterial.new()
		m.shader = load("res://shaders/champion_model.gdshader")
		m.set_shader_parameter("slot", MINION_SLOTS.find(slots[i]))
		m.set_shader_parameter("team_accent", team)
		m.set_shader_parameter("identity", CHAMPION_COLORS.get(champion, Color(0.5, 0.5, 0.5)))
		m.set_shader_parameter("identity_mix", 0.6 if template else 0.0)
		m.set_shader_parameter("body_height", _body_height(source))
		# A champion made in the creator: its brush strokes and decals (CR5b).
		var paint: ImageTexture = source.surface_paint(i)
		if paint != null:
			m.set_shader_parameter("paint", paint)
			m.set_shader_parameter("has_paint", true)
		m.next_pass = outline
		mesh.set_surface_override_material(i, m)
		mats.append(m)
	body.set_meta("flash_mats", body.get_meta("flash_mats", []) + mats)
	body.set_meta("rig", {
		"model": model,
		"skeleton": model.get_node("Skeleton"),
		"animator": source.new_animator(),
		"yaw": NAN,
		"last": Vector3.INF,
		"speed": 0.0,
		"life": _face_life(model.get_node("Skeleton")),
		"springs": springs,
	})


## How tall a model stands (m), for the painted fall of light down it (29 W4).
var _body_heights := {}
func _body_height(source: MftrModel) -> float:
	if not _body_heights.has(source):
		var node: Node3D = source.instantiate()
		var mesh: MeshInstance3D = node.get_node("Skeleton/Mesh")
		_body_heights[source] = clampf(mesh.mesh.get_aabb().end.y, 0.4, 2.6)
		node.free()
	return _body_heights[source]


## A forged champion's eyes look about and blink (22 §2.4); null for a model without eye bones.
func _face_life(skeleton: Skeleton3D) -> FaceLife:
	var life := FaceLife.new()
	return life if life.setup(skeleton) else null


## Model or placeholder shapes (F3).
func _apply_model_mode(body: MeshInstance3D) -> void:
	var on := use_models and body.has_meta("rig")
	body.mesh = null if on else body.get_meta("placeholder_mesh", body.mesh)
	for c in body.get_children():
		if c.has_meta("placeholder"):
			c.visible = not on
	if body.has_meta("rig"):
		body.get_meta("rig").model.visible = on


func _models_shown(body: Node3D) -> bool:
	return use_models and body != null and body.has_meta("rig")


## Facing, locomotion speed, the animator and the impact flash, every frame (10 §3, §6).
## `info` is the unit's `own_status()` or `remote_units()` entry.
func _animate(body: Node3D, info: Dictionary, delta: float) -> void:
	if body == null:
		return
	var flash := maxf(0.0, float(body.get_meta("flash", 0.0)) - delta / FLASH_TIME)
	body.set_meta("flash", flash)
	for m in body.get_meta("flash_mats", []):
		m.set_shader_parameter("flash", flash)
	var dead: bool = info.get("dead", false)
	if dead != bool(body.get_meta("was_dead", false)):
		body.set_meta("was_dead", dead)
		_sfx_play(info.get("champion", ""), ["unit.death" if dead else "unit.respawn"], body.global_position)
	# The step into a blow (25 §4.5) moves like a dash but belongs to the blow's clip.
	var dashing: bool = info.get("dashing", false)
	if not dashing:
		body.set_meta("stepping", false)
	elif not body.get_meta("was_dashing", false) and client.action_info(KitFire.whose(info) if String(info.get("windup_action", "")).begins_with("r") else info.get("champion", ""), info.get("windup_action", "")).get("shape", "") == "strike":
		body.set_meta("stepping", true)
	dashing = dashing and not body.get_meta("stepping", false)
	info["dashing"] = dashing
	var mover: String = info.get("champion", "")
	for told in DashTold.turns(body, dashing, info.get("own_dash", true), int(info.get("dash_ends", 0)), client.dash_action.bind(mover), terrain_fx.kick_of.bind(body)):
		if told[1] != "kicked":
			_vfx_play(mover, told[0], told[1], body.global_position)
		if told[1] != "land":
			for e in _effects(mover, told[0], "travel"):
				vfx.follow(body, e)
	if not _models_shown(body) or delta <= 0.0:
		return
	var rig: Dictionary = body.get_meta("rig")
	# Displayed ground speed in u/s, lightly smoothed (positions arrive interpolated).
	var p := body.global_position
	if rig.last != Vector3.INF:
		var flat := Vector2(p.x - rig.last.x, p.z - rig.last.z)
		var v := flat.length() / delta / UNITS_TO_METERS
		rig.speed = lerpf(rig.speed, v, clampf(delta / 0.05, 0.0, 1.0))
		# A blink or a respawn isn't a run: no headwind from a jump in place.
		if flat.length() < 0.5:
			Springs.wind(rig.springs, Vector3(flat.x, 0.0, flat.y) / delta)
	rig.last = p
	Springs.detail(rig.springs, camera, p)
	# Facing: the model's front (+Z) turns toward the sim's facing at TURN_RATE.
	if info.has("facing"):
		var target: float = PI / 2.0 - float(info.facing)
		if is_nan(rig.yaw):
			rig.yaw = target
		var diff := wrapf(target - rig.yaw, -PI, PI)
		var turned := clampf(diff, -TURN_RATE * delta, TURN_RATE * delta)
		rig.yaw += turned
		info["turn"] = turned / delta
		rig.model.rotation.y = rig.yaw
	info["hit"] = body.get_meta("hit", false)
	info["dash_slot"] = int(body.get_meta("dash_slot", -1))
	body.set_meta("hit", false)
	# Carried by something other than a dash of their own (a wall's crest, a kick, a throw): the
	# ability's own clip shows it, not running legs.
	var carried: bool = dashing and int(info.dash_slot) < 0
	if carried:
		info["dashing"] = false
	info["unseen"] = not _in_view(p)
	info["bare"] = terrain_fx.kedge.bare(body)
	KitFire.borrow(body, info)
	for played in rig.animator.drive(rig.skeleton, info, 0.0 if carried else rig.speed, delta):
		var act := KitFire.event(body, info, played)
		var champ: String = act[0]
		var e: String = act[1]
		if e == "foot":
			_sfx_play(champ, ["unit.foot"], p)
		elif e.begins_with("beat:"):
			_fire_effects(champ, e.substr(5), terrain_fx.kedge.origin(body, e.substr(5), p), rig.yaw, "beat")
		elif e.begins_with("fire:"):
			vfx.side = _side_color("own" if body == own_body else "ally" if info.get("ally", false) else "enemy")
			_fire_effects(champ, e.substr(5), terrain_fx.kedge.origin(body, e.substr(5), p), rig.yaw)
			settling.struck(body, champ, e.substr(5))
			vfx.side.a = 0.0
		else:
			body.set_meta("wound_" + e, MatchClock.ms())
			settling.stop(body)
			_sfx_play(champ, _action_keys(e, "cast"), p + Vector3(0, 1.2, 0))
	settling.tick(body, rig.animator.acting())
	info["dashing"] = dashing
	# (Eyes and blinks only where they can be seen: from the match's camera they can't.)
	if rig.get("life") != null and not info.get("dead", false) and camera.global_position.distance_to(p) < FACES_M:
		rig.life.tick(rig.skeleton, delta)


## Whether any of a body standing at `p` can be on screen, its shadow and what it swings included.
func _in_view(p: Vector3) -> bool:
	if camera.is_position_in_frustum(p) or camera.global_position.distance_to(p) < FACES_M:
		return true
	return camera.is_position_in_frustum(p + (_look_point - p).limit_length(5.0))


func _flash(id: int) -> void:
	var body = own_body if id == client.own_unit_id() else remote_bodies.get(id)
	if body != null:
		body.set_meta("flash", 1.0)
		body.set_meta("hit", true)   # minions flinch (10 §5.4)


## Which of a kit's dashes a body is doing (A10): the animator picks that slot's clips, and the
## dash effects that slot's. True if `slot` is a dash or lunge.
func _note_dash(body: Node3D, champion: String, slot: int, variant := 0) -> bool:
	if body == null or champion == "" or slot >= SLOT_ACTIONS.size():
		return false
	var action: String = ["q", "w", "e", "r", "d", "f"][slot]
	if variant > 0 and client.action_info(champion, "%s%d" % [action, variant + 1]).get("shape", "") == "dash":
		# A dash as a later stage (a shot, then a step): it has that stage's effects and sounds,
		# not those of the kit's other dash.
		body.set_meta("dash_says", "%s%d" % [action, variant + 1])
	if client.action_info(champion, action).get("shape", "") != "dash":
		if not body.get_meta("was_dashing", false):
			body.set_meta("dash_slot", -1)   # moved by this one, they play its clip, not the last dash's
		return false
	if variant == 0:
		body.set_meta("dash_says", "")
	body.set_meta("dash_slot", slot)
	return true


## `<action>.fire` (A6): an animation passed its `fire` marker, the moment a melee blow lands, a
## slam hits, a nova sweeps or a heal pulses. Where it plays comes from the kit: centered and
## sized for novas, at reach in front for melee blows and slams, at the chest for the rest.
var _action_info := {}


func _fire_effects(champion: String, action: String, at: Vector3, yaw: float, phase := "fire") -> void:
	if champion == "":
		return
	var key := champion + "/" + action
	if not _action_info.has(key):
		_action_info[key] = client.action_info(champion, "attack" if action == "attack4" else action)
	var info: Dictionary = _action_info[key]
	var ground := Vector3(at.x, 0.0, at.z)
	var fwd := Vector3(sin(yaw), 0.0, cos(yaw)) if not is_nan(yaw) else Vector3.ZERO
	match info.get("shape", ""):
		"nova":
			_vfx_play(champion, action, phase, ground, Vector3.ZERO, float(info.radius))
		"strike":
			# Under the weapon: a circle's middle, a ram's far end, around the body for a sweep.
			var out := clampf(float(info.reach) - float(info.radius), 0.0, 1.9)
			if float(info.get("angle", 360.0)) < 120.0:
				out = 0.7   # a narrow cone goes off at the weapon and opens outward
			_vfx_play(champion, action, phase, ground + fwd * out + Vector3(0, 0.1, 0), fwd)
		"melee", "line", "area", "wall", "tunnel":
			_vfx_play(champion, action, phase, ground + fwd * minf(float(info.reach), 1.6) * 0.8 + Vector3(0, 0.1, 0), fwd)
		_:
			_vfx_play(champion, action, phase, ground + Vector3(0, 1.3, 0), Vector3.UP)


## The effects for a champion's `<action>.<phase>`: its own, its own `*.<phase>`, then the
## shared library's (A4b, 11 §3).
func _effects(champion: String, action: String, phase: String) -> Array:
	var tables := [_vfx_table(champion)]
	if champion_model != null:
		tables.append(_vfx_table(""))
	for t in tables:
		for key in _action_keys(action, phase):
			if t.has(key):
				return t[key]
	return []


## The names a champion's `<action>.<phase>` goes by, best first: its own; for a later stage of an
## ability (`q2`, `q3`, the empowered `q4`, 25) the ability's; and every action's.
func _action_keys(action: String, phase: String) -> Array:
	var keys := [action + "." + phase]
	if action.length() == 2 and action[1] in "234":
		keys.append(action[0] + "." + phase)
	elif action == "attack4":        # a blow with empty hands: without its own, the armed one's
		keys.append("attack." + phase)
	keys.append("*." + phase)
	return keys


func _vfx_table(champion: String) -> Dictionary:
	if not _vfx_tables.has(champion):
		if champion != "" and not _model_ready(champion):
			return {}   # a stand-in's: not to be kept
		var model: MftrModel = champion_model if champion == "" else _model_for(champion)
		var table := {}
		if model != null and (champion == "" or model != champion_model):
			for e in model.vfx():
				if not table.has(e.event):
					table[e.event] = []
				table[e.event].append(e)
		_vfx_tables[champion] = table
	return _vfx_tables[champion]


## Plays a champion's particle effects for `<action>.<phase>` at `pos`, once per `dedupe` key
## within a short window (an own prediction and its confirmation are two different keys).
func _vfx_play(champion: String, action: String, phase: String, pos: Vector3, dir := Vector3.ZERO, radius := 0.0, dedupe := "") -> void:
	if champion == "" or action == "":
		return
	var now := MatchClock.ms() / 1000.0
	if dedupe != "":
		if now - float(_vfx_recent.get(dedupe, -10.0)) < 0.4:
			return
		_vfx_recent[dedupe] = now
	for e in _effects(champion, action, phase):
		if e.kit in PARTICLE_KITS:
			vfx.play(e, pos, dir, radius)
	_sfx_play(champion, _action_keys(action, phase), pos)


## Plays a champion's sound for the first of `keys` it (or else the game's bank) binds, at `pos`
## (26 §6).
func _sfx_play(champion: String, keys: Array, pos: Vector3) -> void:
	if champion == "":
		return   # minions and monsters: `sounds.gd` speaks for them
	sounds.ending(champion, keys, pos)
	var how: Dictionary = sounds.place(keys[0], champion == own_champion, champion, pos)
	var t := _sfx_table(champion)
	for key in keys:
		if t.has(key):
			sounds.follow(sfx.play(champion + "/" + key, t[key], pos, how), champion, keys[0], pos, how)
			return
	for key in keys:
		var shared: Array = sfx.bank(key)
		if not shared.is_empty():
			sounds.follow(sfx.play(champion + "/" + key, shared, pos, how), champion, keys[0], pos, how)
			return


func _sfx_table(champion: String) -> Dictionary:
	if not _sfx_tables.has(champion):
		if champion != "" and not _model_ready(champion):
			return {}
		var model: MftrModel = null if champion == "" else _model_for(champion)
		var table := {}
		if model != null and model != champion_model:
			for s in model.sounds():
				for event in s.events:
					if not table.has(event):
						table[event] = []
					table[event].append(s)
			KedgeSounds.lay_over(table, client, champion, _art_root())
		_sfx_tables[champion] = table
	return _sfx_tables[champion]


func _body_of(id: int):
	if id == client.own_unit_id():
		return own_body
	return remote_bodies.get(id)


## A bone's world position (sockets: where projectiles leave from), or the body's.
func _socket_world(body: Node3D, bone: String) -> Vector3:
	if _models_shown(body):
		var skel: Skeleton3D = body.get_meta("rig").skeleton
		var i := skel.find_bone(bone)
		if i >= 0:
			return skel.global_transform * skel.get_bone_global_pose(i).origin
	return body.position


## The attackable target under the cursor gets an outline (red for enemies, R04 §2).
func _update_hover() -> void:
	var target: Node3D = null
	var p = _cursor_ground() if client.phase() == "playing" else null
	if p != null:
		var id: int = client.pick_enemy(p, 30.0)
		if id >= 0 and remote_bodies.has(id):
			target = remote_bodies[id]
	if target == hovered_body:
		return
	for b in [hovered_body, target]:
		if b != null and is_instance_valid(b) and b.has_meta("outline"):
			b.get_meta("outline").set_shader_parameter("width", OUTLINE_WIDTH if b == target else 0.0)
	hovered_body = target


## An item active's effect (18 §4), in its own colors: rings for what reaches around the user
## (Reaping Arc steel, Bloodletting crimson, Quake earth, Embrace gold), a flash and the amber
## shell for Encase (kept up by `_show_item_effects`), stone for Petrify, wind for Fleet, a
## strike for Plunge, a flare for Surge, a column of light on Absolve's ally.
func _play_item_use(use: Dictionary) -> void:
	var body = _body_of(int(use.unit))
	if body == null or not _models_shown(body):
		return
	var pos: Vector3 = body.global_position
	var aim: Vector3 = _to_world(use.point)
	var m := UNITS_TO_METERS
	var ramp := func(cols: Array) -> PackedColorArray: return PackedColorArray(cols)
	match String(use.name):
		"Reaping Arc":
			vfx.play({"kit": "shock", "ramp": ramp.call([Color(1, 0.95, 0.9), Color(0.85, 0.3, 0.25), Color(0.35, 0.1, 0.08)]), "lifetime": 0.3, "size": 1.2}, pos, Vector3.ZERO, 350.0 * m)
			vfx.play({"kit": "burst", "ramp": ramp.call([Color(1, 0.9, 0.85), Color(0.7, 0.72, 0.78), Color(0.3, 0.3, 0.34)]), "count": 18, "speed": 5.0, "size": 0.9}, pos + Vector3(0, 0.8, 0))
		"Bloodletting":
			vfx.play({"kit": "shock", "ramp": ramp.call([Color(1, 0.55, 0.5), Color(0.75, 0.08, 0.12), Color(0.3, 0.02, 0.05)]), "lifetime": 0.4, "size": 1.4}, pos, Vector3.ZERO, 450.0 * m)
			vfx.play({"kit": "burst", "ramp": ramp.call([Color(1, 0.4, 0.4), Color(0.6, 0.05, 0.1), Color(0.25, 0.0, 0.03)]), "count": 26, "speed": 4.0, "size": 1.0}, pos + Vector3(0, 0.9, 0))
		"Quake":
			vfx.play({"kit": "shock", "ramp": ramp.call([Color(0.9, 0.8, 0.6), Color(0.55, 0.42, 0.28), Color(0.25, 0.2, 0.14)]), "lifetime": 0.6, "size": 1.6}, pos, Vector3.ZERO, 500.0 * m)
			vfx.play({"kit": "crack", "ramp": ramp.call([Color(0.35, 0.3, 0.25), Color(0.22, 0.19, 0.16), Color(0.14, 0.12, 0.1)]), "count": 7, "size": 1.4, "lifetime": 1.6}, pos)
		"Embrace":
			vfx.play({"kit": "shock", "ramp": ramp.call([Color(1, 0.97, 0.8), Color(0.95, 0.8, 0.4), Color(0.5, 0.4, 0.15)]), "lifetime": 0.7, "size": 1.1}, pos, Vector3.ZERO, 800.0 * m)
		"Encase":
			vfx.play({"kit": "flash", "ramp": ramp.call([Color(1, 0.95, 0.7), Color(1.0, 0.7, 0.25), Color(0.6, 0.35, 0.05)]), "count": 8, "size": 0.9}, pos + Vector3(0, 1.0, 0))
		"Petrify":
			vfx.play({"kit": "burst", "ramp": ramp.call(STONE_CHIPS), "count": 22, "size": 1.1, "speed": 3.5, "lifetime": 0.7}, pos + Vector3(0, 0.8, 0))
			vfx.play({"kit": "crack", "ramp": ramp.call([Color(0.3, 0.3, 0.32), Color(0.2, 0.2, 0.22), Color(0.14, 0.14, 0.15)]), "count": 5, "size": 1.0, "lifetime": 1.2}, pos)
		"Fleet":
			vfx.play({"kit": "dust", "ramp": ramp.call([Color(0.85, 0.9, 1.0, 0.8), Color(0.55, 0.6, 0.75, 0.5), Color(0.3, 0.32, 0.4, 0.0)]), "count": 16, "speed": 2.0, "size": 0.8}, pos)
		"Plunge":
			vfx.play({"kit": "flash", "ramp": ramp.call([Color(1, 1, 1), Color(0.75, 0.6, 1.0), Color(0.3, 0.15, 0.5)]), "count": 6, "size": 0.8}, aim + Vector3(0, 1.0, 0))
		"Surge":
			vfx.play({"kit": "flare", "ramp": ramp.call([Color(1, 0.95, 1.0), Color(0.7, 0.45, 1.0), Color(0.3, 0.1, 0.55)]), "count": 16, "speed": 4.0, "size": 0.9}, pos + Vector3(0, 0.8, 0), (aim - pos).normalized())
		"Absolve":
			vfx.play({"kit": "pillar", "ramp": ramp.call([Color(1, 1, 0.95), Color(0.9, 0.95, 0.75), Color(0.5, 0.6, 0.4, 0.0)]), "count": 40, "speed": 1.6, "size": 0.9}, aim)
		_:
			return
	_sfx_play(own_status.get("champion", "") if body == own_body else remote_info.get(int(use.unit), {}).get("champion", ""), ["item.release", "unit.release"], pos)


## Item effects on a body (18): the amber shell of stasis around it while it lasts.
func _show_item_effects(body: Node3D, encased: bool) -> void:
	var shell: MeshInstance3D = body.get_node_or_null("Encase")
	if shell == null:
		if not encased:
			return
		shell = MeshInstance3D.new()
		shell.name = "Encase"
		var gem := SphereMesh.new()
		gem.radius = 0.85
		gem.height = 2.4
		gem.radial_segments = 6
		gem.rings = 3
		shell.mesh = gem
		shell.position = Vector3(0, 1.05, 0)
		var mat := _unshaded(Color(1.0, 0.68, 0.22), 0.42)
		mat.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
		mat.cull_mode = BaseMaterial3D.CULL_DISABLED
		shell.material_override = mat
		body.add_child(shell)
	shell.visible = encased


func _make_shield_bubble() -> MeshInstance3D:
	var bubble := MeshInstance3D.new()
	bubble.name = "Shield"
	var sphere := SphereMesh.new()
	sphere.radius = 0.8
	sphere.height = 1.9
	sphere.radial_segments = 24
	sphere.rings = 12
	bubble.mesh = sphere
	bubble.material_override = Glows.bubble_material(Color(0.9, 0.94, 1.0))
	bubble.visible = false
	return bubble


func _to_world(p: Vector2) -> Vector3:
	return Vector3(p.x * UNITS_TO_METERS, 0.85, p.y * UNITS_TO_METERS)


func _show_click_marker(at: Vector3, color: Color) -> void:
	click_marker.position = Vector3(at.x, 0.02, at.z)
	(click_marker.material_override as StandardMaterial3D).albedo_color = color
	click_marker.visible = true
	click_marker_age = 0.0


func _cursor_ground():
	var hit = _ground_point(get_viewport().get_mouse_position())
	if hit == null:
		return null
	return Vector2(hit.x, hit.z) / UNITS_TO_METERS


func _unhandled_input(event: InputEvent) -> void:
	if aim_preview != null and aim_preview.takes(event):
		return
	if event is InputEventKey and event.is_pressed() and not event.is_echo() and (event as InputEventKey).keycode == KEY_ESCAPE:
		# Esc closes what's open, innermost first: settings, the shop, then the pause menu.
		if settings_panel != null and settings_panel.visible:
			settings_panel.close()
		elif shop.visible:
			shop.escape()
		elif inspect_panel != null:
			_close_inspect()
		elif solo_panel != null:
			_leave()
		elif menu_panel != null:
			menu_panel.back()
		elif connecting_panel != null or queues_panel != null:
			_leave()
		elif get_tree().get_nodes_in_group("editors").is_empty():
			_toggle_pause_menu()
		return
	if _item_drag >= 0 and event is InputEventMouseButton and (event as InputEventMouseButton).button_index == MOUSE_BUTTON_LEFT and not event.is_pressed():
		# An item dropped: on another slot, the two trade places (an empty one takes it).
		var to := _item_slot_at(overlay.get_local_mouse_position())
		if to >= 0 and to != _item_drag:
			client.swap_items(_item_drag, to)
		_item_drag = -1
		return
	if menu_panel != null or (pause_panel != null and pause_panel.visible) or match_pause.on:
		return
	if own_body == null and client.phase() == "playing" and not client.is_spectator():
		return  # behind the loading screen, with nobody there yet to command
	# Pings (17 §8, 01 §14): Alt + click pings smart (an enemy: attack it; an ally: assist;
	# the ground: look here); Alt + drag opens the wheel and the drag's direction picks one.
	if event is InputEventMouseButton and (event as InputEventMouseButton).button_index == MOUSE_BUTTON_LEFT:
		var mb := event as InputEventMouseButton
		if mb.pressed and mb.alt_pressed and client.phase() == "playing" and not client.is_spectator():
			var at = _cursor_ground()
			if at != null:
				_ping_gesture = {"start": mb.position, "at": at}
			return
		if not mb.pressed and not _ping_gesture.is_empty():
			_finish_ping(mb.position)
			return
	if event is InputEventMouseButton and (event as InputEventMouseButton).button_index == MOUSE_BUTTON_MIDDLE:
		cam.drag(event.is_pressed(), (event as InputEventMouseButton).position)
		return
	if event is InputEventMouseButton and event.is_pressed() and not client.can_shop() and shop.at_home and shop.strip_note()[1] \
			and shop.strip_rect.has_point(overlay.get_local_mouse_position()):
		if (event as InputEventMouseButton).button_index == MOUSE_BUTTON_LEFT:
			shop.toggle()   # "Open the shop"
		return
	if event is InputEventMouseButton and event.is_pressed() and client.can_shop() and shop.strip_rect.has_point(overlay.get_local_mouse_position()):
		# The quick-buy strip: buys the goal's next part. Only where we can shop: anywhere else
		# it's a note, and a click there is the fight's, like any other.
		if (event as InputEventMouseButton).button_index == MOUSE_BUTTON_LEFT:
			shop.quick_buy()
		return
	if blind_panel != null and blind_panel.visible:
		return  # rating between rounds: the game ignores input
	if event is InputEventMouseButton and event.is_pressed() and _bar_rect.has_point(overlay.get_local_mouse_position()):
		# Clicks on the ability bar are the bar's: a "+" levels its ability, an item can be
		# dragged to another slot, the rest do nothing (they mustn't walk the champion under the HUD).
		if (event as InputEventMouseButton).button_index == MOUSE_BUTTON_LEFT:
			var m := overlay.get_local_mouse_position()
			for slot in _level_buttons:
				if _level_buttons[slot].has_point(m):
					client.level_up(slot)
			var from := _item_slot_at(m)
			var inv: Array = own_status.get("items", [])
			if from >= 0 and from < inv.size() and inv[from] != 0 and not client.is_spectator():
				_item_drag = from
		return
	# Shift + right click (by default): attack-move at the cursor. Matched exactly and before
	# "move", which a right click with Shift held matches too.
	if event.is_action_pressed("attack_move_click", false, true):
		attack_move_armed = false
		var p = _cursor_ground()
		if p != null:
			client.attack_move(p)
			_show_click_marker(_to_world(p), ENEMY_COLOR)
		return
	if event.is_action_pressed("move"):
		attack_move_armed = false
		var p = _cursor_ground()
		if p == null:
			return
		var target: int = client.pick_enemy(p, 30.0)
		if target >= 0:
			client.attack_unit(target)
			_show_click_marker(_to_world(p), ENEMY_COLOR)
		else:
			client.move_to(p)
			_show_click_marker(_to_world(p), Color(0.45, 0.75, 1.0))
		return
	if event.is_action_pressed("select") and attack_move_armed:
		attack_move_armed = false
		var p = _cursor_ground()
		if p != null:
			client.attack_move(p)
			_show_click_marker(_to_world(p), ENEMY_COLOR)
		return
	if event.is_action_pressed("select") and shopkeepers != null:
		# A shop under the cursor (19 §4): ours opens the shop, theirs has a word for us.
		var hit = _ground_point(get_viewport().get_mouse_position())
		var s = shopkeepers.shop_at(hit) if hit != null else null
		if s != null and _pick_unit(_cursor_ground()) < 0:
			if s.ally and not client.is_spectator():
				if not shop.visible:
					_toggle_shop()
			else:
				notices.append({ "text": shopkeepers.banter(s), "age": 0.0 })
			return
	if event.is_action_pressed("select"):
		# A unit under the cursor: inspect it (01 §13).
		var p = _cursor_ground()
		var id := _pick_unit(p) if p != null else -1
		if id >= 0:
			_open_inspect(id)
		return
	# Items 1–6: their actives (a potion).
	for slot in 6:
		if event.is_action_pressed("item_%d" % (slot + 1), false, true):
			var inv: Array = own_status.get("items", [])
			var id: int = inv[slot] if slot < inv.size() else 0
			if _catalog.get(id, {}).get("placeable", false):
				# A control ward: at the cursor.
				var at = _cursor_ground()
				if at != null:
					client.use_item_at(slot, at)
			else:
				client.use_item(slot)
			return
	if event.is_action_pressed("trinket") and own_status.get("wards", false):
		var at = _cursor_ground()
		if at != null:
			client.use_trinket(at)
		return
	# Level-ups (default Alt + Q/W/E/R, 01 §13) before casts: both match exactly, modifiers
	# included, so Alt+Q never also casts Q.
	for slot in 4:
		if event.is_action_pressed(LEVEL_ACTIONS[slot], false, true):
			client.level_up(slot)
			return
	for slot in SLOT_ACTIONS.size():
		if event.is_action_pressed(SLOT_ACTIONS[slot], false, true):
			if not aim_preview.begin(slot, event):
				cast_at_cursor(slot)
			return
	if event.is_action_pressed("camera_lock"):
		settings.camera_locked = not settings.camera_locked
		settings.save()
	elif event.is_action_pressed("toggle_minimap"):
		settings.minimap_shown = not settings.minimap_shown
		settings.save()
	elif event.is_action_pressed("attack_move"):
		attack_move_armed = true
	elif event.is_action_pressed("stop"):
		attack_move_armed = false
		client.stop()
	elif event.is_action_pressed("recall") and not client.is_spectator():
		client.recall()
	elif event.is_action_pressed("toggle_proxies"):
		proxies_enabled = not proxies_enabled
		client.set_collision_proxies(proxies_enabled)
	elif event.is_action_pressed("toggle_shop") and not client.is_spectator():
		_toggle_shop()
	elif event.is_action_pressed("quick_buy", false, true) and not client.is_spectator():
		shop.quick_buy()
	elif event.is_action_pressed("spectate_next") and client.is_spectator():
		_spectate_next()
	elif event.is_action_pressed("toggle_net_graph") and not blind_enabled:
		show_net_graph = not show_net_graph
	elif event is InputEventKey and event.is_pressed() and not event.is_echo() and (event as InputEventKey).keycode == KEY_F3 and champion_model != null:
		use_models = not use_models
		for b in [own_body] + remote_bodies.values():
			if b != null and b.has_meta("placeholder_mesh"):
				_apply_model_mode(b)


func cast_at_cursor(slot: int) -> void:
	var aim = _cursor_ground()
	if aim == null:
		return
	sounds.tried(slot)
	client.cast(slot, aim)
	# Our own dash is predicted before its event arrives: note its slot now.
	_note_dash(own_body, own_status.get("champion", ""), slot)


## Ray-cast the mouse onto the ground plane (y = 0). Never assume a fixed px/u (R01 §1).
func _ground_point(mouse: Vector2):
	var origin := camera.project_ray_origin(mouse)
	var dir := camera.project_ray_normal(mouse)
	if absf(dir.y) < 1e-5:
		return null
	var t := -origin.y / dir.y
	if t < 0.0:
		return null
	return origin + dir * t


var _last_phase := ""


func _process(delta: float) -> void:
	if demo_of != null:
		_process_demo(delta)
		return
	if _lineup != "":
		_update_lineup(delta)
		return
	var phase := client.phase()
	if phase != _last_phase:
		print("MFTR phase: %s -> %s (unit %d, server key %s)" % [_last_phase, phase, client.own_unit_id(), client.server_fingerprint()])
		_last_phase = phase
	var playing := phase == "playing"
	match_pause.update(_match_menu_open())
	if perf_report != null and perf_report.update(delta, get_viewport(), playing, settings):
		get_tree().quit()
	horde_status = client.horde_status() if playing else {}
	_match_s = _match_s + delta if playing else 0.0
	if phase == "lobby" and _last_phase_seen in ["joining", "playing"] and Solo.active():
		_leave_with("")  # our own match is over, and its server with it
		_menu_return = "result"
		return
	if phase == "lobby" and _last_phase_seen in ["joining", "playing"]:
		_reset_match_view()  # the match ended; champion select again
	if playing and _last_phase_seen != "playing" and client.champion_not_offered() != "":
		var missing := "This server doesn't offer %s, so it picked %s for you" % [client.champion_not_offered(), client.own_status().get("champion", "another")]
		print("MFTR: %s" % missing)
		notices.append({ "text": missing, "age": -6.0 })  # longer than a kill's line
	_last_phase_seen = phase
	if phase in ["lobby", "joining", "playing"]:
		_remember_server()
	if client.server_closed() and not Solo.running():
		_menu_return = "join"
		_leave_with(client.last_error())
		return
	_update_hosting(phase)
	lifeline.update(phase)
	if not is_inside_tree():
		return   # it started over
	_update_connecting(phase)
	_update_queues(phase)
	_update_backdrop(phase, delta)
	if playing and not _map_started:
		_build_map()
	elif _pace != null:
		_pace.step()
	if _map_built:
		_season_check -= delta
		if _season_check <= 0.0:
			_season_check = 0.5
			var want := _wanted_season()
			if want != _season and _pace == null:
				_redress_season(want)
			elif settings.weather != weather.current:
				_reweather()
	if playing:
		_update_blind()
	_update_draft(playing)
	own_status = client.own_status() if playing else {}
	if playing and shopkeepers != null:
		shopkeepers.update(delta, Callable(client, "scoreboard"), own_body.position if own_body != null else null,
			shop.visible)
	shop.update(delta, own_status)
	_update_lobby(delta, phase)
	_update_loading(delta)
	_update_anvil(playing)
	_update_scoreboard(delta, playing)
	_update_recap(playing)
	_update_inspect(delta, playing)
	_update_cursor(playing)
	_save_session(delta, playing)
	var spectating: bool = playing and client.is_spectator()
	if spectating and _map_built:
		_update_spectator_camera()
	if playing and _map_built and own_body == null and not spectating:
		own_champion = own_status.get("champion", "")
		own_body = _make_champion(OWN_COLOR, own_champion)
		_made_own = Engine.get_process_frames()
		own_body.set_meta("occlude_r", CHAMPION_RADIUS_U * UNITS_TO_METERS)
		add_child(own_body)
	if own_body != null:
		var dead: bool = own_status.get("dead", false)
		own_body.visible = playing and (not dead or _models_shown(own_body))
		var own: Vector3 = kit_light.ridden(_to_world(client.own_position()))
		own_body.position = own
		# Titan and Pebble: the model grows and shrinks with the hitbox (honest hitboxes).
		own_body.scale = Vector3.ONE * (float(own_status.get("hitbox", CHAMPION_RADIUS_U)) / CHAMPION_RADIUS_U)
		_update_camera(delta, dead)
		_show_statuses(own_body, own_status.get("stunned", false) and not own_status.get("encased", false), own_status.get("rooted", false), own_status.get("shield", 0.0), own_status.get("slowed", false))
		_show_item_effects(own_body, own_status.get("encased", false) and float(own_status.get("riding", 0.0)) <= 0.0)
		_show_recall(own_body, own_status.get("recall", 0.0) > 0.0, ALLY_COLOR, own_status.get("champion", ""))
		_animate(own_body, own_status, delta)
	if _map_built:
		_process_world(delta)
	else:
		# Nothing stands on the map yet: what happens there meanwhile isn't kept for later.
		client.take_item_uses()
		client.take_instant_casts()
		_update_combat_text(delta)
	sounds.frame(delta, phase, own_status, own_body.position if own_body != null else null, remote_info, shop.visible)
	_update_fx(delta)
	_update_click_marker(delta)
	_update_net_graph()
	_update_minimap(delta, playing)
	_update_shot(delta)
	if atmosphere != null:
		atmosphere.update(delta, _look_point)
	if _map_built:
		weather.update(delta, _look_point, get_node_or_null("MapView"), own_body)
	_apply_graphics()
	_apply_audio()
	_apply_hud_scale()
	_update_ability_tip()
	_hud_dt = delta
	overlay.queue_redraw()


## The units and everything they do, as the last updates have it.
func _process_world(delta: float) -> void:
	if not _stand_ins.is_empty():
		_swap_stand_ins()
	# Item actives (18 §4): each one's effect where it happened, for everyone.
	for use in client.take_item_uses():
		_play_item_use(use)
	# Casts without a windup (A6): the drive never shows them, so play them on the event.
	for c in client.take_instant_casts():
		var caster = _body_of(int(c.unit))
		if caster == null or not _models_shown(caster):
			continue
		var who: String = own_status.get("champion", "") if caster == own_body else remote_info.get(int(c.unit), {}).get("champion", "")
		# Dashes and lunges have their own start / travel / land clips: note which (A10).
		if c.lender != "":
			# A stolen ultimate: its owner's effects, the thief's own clip for it.
			caster.set_meta("borrowed", int(c.variant))
			caster.get_meta("rig").animator.pulse(3, 3)
		elif not _note_dash(caster, who, int(c.slot), int(c.variant) & 3):
			caster.get_meta("rig").animator.pulse(int(c.slot), int(c.variant))
		DashTold.cast(caster, int(c.dash_ends))
	_update_remotes(delta)
	kit_fx.tick(delta)
	kit_units.tick(delta)
	terrain_fx.tick(delta)
	tie_fx.tick(delta)
	kit_light.tick(delta)
	kit_fire.tick(delta)
	_update_life()
	_update_occluders()
	if demo_of == null:
		_update_hover()
	_update_missiles()
	_update_areas()
	_update_veils()
	_update_beams()
	_update_bolts()
	_update_combat_text(delta)


## Small life reacts to the units we can see: butterflies scatter from them (15 §8).
func _update_life() -> void:
	if _life == null or not is_instance_valid(_life):
		var view := get_node_or_null("MapView")
		if view == null:
			return
		_life = view.get_node_or_null("Life")
		if _life == null:
			return
	var points := PackedVector3Array()
	if own_body != null and own_body.visible:
		points.append(own_body.position)
	for id in remote_bodies:
		var b: Node3D = remote_bodies[id]
		if b.visible and not b.has_meta("prop"):
			points.append(b.position)
	_life.disturb(points)


## The units standing on the ground, for its contact shadows (`MapView.occluders`, D80).
func _update_occluders() -> void:
	var view := get_node_or_null("MapView")
	if view == null:
		return
	var out := PackedVector4Array()
	for b in [own_body] + remote_bodies.values():
		if b != null and is_instance_valid(b) and b.visible and b.has_meta("occlude_r"):
			var p: Vector3 = b.global_position
			out.append(Vector4(p.x, p.z, b.get_meta("occlude_r"), 1.0))
	view.occluders = out


## The rig moves the look point (edge, keys, drag, lock, Space); the camera frames it (D13).
func _update_camera(delta: float, dead: bool) -> void:
	if _was_dead and not dead:
		cam.center(client.own_position())  # back from the dead: look at the champion
	_was_dead = dead
	var free: bool = menu_panel == null and (pause_panel == null or not pause_panel.visible) and (settings_panel == null or not settings_panel.visible) and loading_panel == null and not shop.typing()
	if _shot_path != "":
		# Scripted captures follow the champion, or look where `--look` says.
		cam.center(client.own_position() if _shot_look == null else _shot_look)
	var units_per_px := CAMERA_DISTANCE_U / camera_zoom * 2.0 * tan(deg_to_rad(CAMERA_VFOV_DEG) / 2.0) / maxf(1.0, get_viewport().get_visible_rect().size.y)
	cam.update(delta, settings, client.own_position(), _map_geo.size, get_viewport(), units_per_px, free)
	_place_camera(_to_world(cam.focus))
	var confine: bool = settings.confine_cursor and free and _shot_path == ""
	Input.mouse_mode = Input.MOUSE_MODE_CONFINED if confine else Input.MOUSE_MODE_VISIBLE


func _place_camera(target: Vector3) -> void:
	var pitch := deg_to_rad(CAMERA_PITCH_DEG)
	var dist := CAMERA_DISTANCE_U * UNITS_TO_METERS / camera_zoom
	var look := Vector3(target.x, 0.0, target.z)
	_look_point = look
	camera.position = look + Vector3(0, sin(pitch) * dist, cos(pitch) * dist)
	camera.look_at(look, Vector3.UP)
	if sfx != null:
		sfx.listen(look, camera.basis)


func _show_statuses(body: Node3D, stunned: bool, rooted: bool, shield: float, slowed := false) -> void:
	body.get_node("Stun").visible = stunned
	body.get_node("Root").visible = rooted
	body.get_node("Shield").visible = shield > 0.0
	body.get_node("Slow").visible = slowed


## A recalling champion stands in a column of light in its team's color, a ring at its feet;
## `sounds.gd` plays the channel.
func _show_recall(body: Node3D, on: bool, color: Color, champion: String) -> void:
	var beam: Node3D = body.get_node_or_null("Recall")
	if beam == null:
		if not on:
			return
		beam = Node3D.new()
		beam.name = "Recall"
		var column := MeshInstance3D.new()
		var cyl := CylinderMesh.new()
		cyl.top_radius = 0.42
		cyl.bottom_radius = 0.55
		cyl.height = 3.2
		cyl.radial_segments = 8
		cyl.cap_top = false
		cyl.cap_bottom = false
		column.mesh = cyl
		column.position = Vector3(0, 0.8, 0)
		var mat := _unshaded(color.lerp(Color.WHITE, 0.35), 0.22)
		mat.blend_mode = BaseMaterial3D.BLEND_MODE_ADD
		mat.cull_mode = BaseMaterial3D.CULL_DISABLED
		column.material_override = mat
		beam.add_child(column)
		var ring := MeshInstance3D.new()
		var torus := TorusMesh.new()
		torus.inner_radius = 0.6
		torus.outer_radius = 0.7
		torus.rings = 8
		torus.ring_segments = 4
		ring.mesh = torus
		ring.position = Vector3(0, -0.75, 0)
		ring.material_override = _unshaded(color.lerp(Color.WHITE, 0.5), 0.85)
		beam.add_child(ring)
		body.add_child(beam)
	beam.visible = on
	if on:
		beam.rotation.y = MatchClock.ms() / 600.0


var remote_info := {}                   # unit_id -> latest dictionary (for bars and numbers)


func _update_remotes(delta: float) -> void:
	var seen := {}
	remote_info.clear()
	var settling := not _settled
	var began := Time.get_ticks_usec()
	var made := 1 if _made_own == Engine.get_process_frames() else 0
	_bodies_left = 0
	for u in client.remote_units():
		var id: int = u.id
		seen[id] = true
		if settling and not remote_bodies.has(id):
			if made > 0 and (Time.get_ticks_usec() - began) / 1000.0 > ((BUILD_MS if demo_of == null else IN_USE_MS) if _made_own != Engine.get_process_frames() else 0.0):
				_bodies_left += 1
				continue
			made += 1
		remote_info[id] = u
		if not remote_bodies.has(id):
			if u.turret or u.kind in ["gatehouse", "base"]:
				_clear_ruins(_to_world(u.pos))
			var b: Node3D
			var team_color := ALLY_COLOR if u.ally else ENEMY_COLOR
			if u.kind == "gatehouse":
				b = _make_gatehouse(team_color)
			elif u.kind == "base":
				b = _make_base(team_color)
			elif u.kind == "relic":
				b = _make_relic()
			elif u.turret:
				b = _make_turret(team_color, u.radius)
			elif u.minion:
				b = _make_minion(MINION_BLUE if u.ally else MINION_RED, u.radius, u.get("minion_kind", ""))
			elif u.kind == "monster":
				# Neutral in the jungle; a horde's boss fights for a team and wears its ring.
				b = _make_monster(u.get("monster", ""), u.radius, NEUTRAL_COLOR if u.get("neutral", true) else team_color)
			elif u.kind == "ward":
				b = _make_ward(u.get("ward", "stealth"), ALLY_COLOR if u.ally else ENEMY_COLOR)
			elif u.get("summon", "") in KitUnits.SMALL:
				b = kit_units.make(u, team_color)
			else:
				b = _make_champion(ALLY_COLOR if u.ally else ENEMY_COLOR, u.champion)
			b.add_child(_make_windup_indicator())
			if not b.has_node("Stun"):
				b.add_child(_make_stun_indicator())
				b.add_child(_make_root_indicator())
				b.add_child(_make_shield_bubble())
			if not b.has_node("Slow"):
				b.add_child(_make_slow_indicator())
			add_child(b)
			remote_bodies[id] = b
			# What stands on the ground darkens it a little under itself (contact shadow, D80).
			if u.kind in ["champion", "monster"] or u.minion:
				b.set_meta("occlude_r", float(u.radius) * UNITS_TO_METERS)
		var body: Node3D = remote_bodies[id]
		var p := _to_world(u.pos)
		if u.kind == "relic":
			_relic_pad(u.pos)
		if body.has_meta("prop"):
			p.y = 0.0
			if not body.has_meta("faced"):
				_face_lane(body, u.pos, u.ally)
				body.set_meta("faced", true)
		elif u.minion:
			p.y = 0.45
		elif u.turret:
			p.y = 1.2
		elif u.kind in ["gatehouse", "base", "relic", "monster", "ward"] or u.get("summon", "") in KitUnits.SMALL:
			p.y = 0.0
		body.position = p
		if u.champion != "":
			body.scale = Vector3.ONE * (float(u.gameplay_radius) / CHAMPION_RADIUS_U)
		if body.has_node("Protected"):
			body.get_node("Protected").visible = u.protected
			if body.has_node("Model") and (not body.has_meta("shown_protected") or body.get_meta("shown_protected") != u.protected):
				body.set_meta("shown_protected", u.protected)
				for m in body.get_node("Model").get_meta("prop_mats", []):
					m.set_shader_parameter("protected_glow", 1.0 if u.protected else 0.0)
		var aim_len := 6.0
		var aim_width := 0.08
		if u.champion != "" and u.has("windup_slot"):
			# A beam's aim shows its whole length and width: that is all the warning it gives.
			var info: Dictionary = client.action_info(KitFire.whose(u) if String(u.windup_action).begins_with("r") else u.champion, u.windup_action)
			if info.get("shape", "") == "beam":
				aim_len = float(info.reach)
				aim_width = float(info.radius) * 2.0
			elif info.get("shape", "") == "strike":
				aim_len = 0.0  # its shape on the ground says it all (terrain_fx.gd)
		_show_windup(body, u.get("windup", -1.0), u.get("windup_dir", Vector2.ZERO), aim_len, aim_width,
				"ally" if u.ally else "enemy", u.champion, u.get("windup_action", ""))
		var encased: bool = u.get("encased", false) and not u.get("riding", false)
		_show_statuses(body, u.stunned and not encased, u.rooted, u.shield, u.get("slowed", false))
		_show_item_effects(body, encased)
		if u.champion != "":
			_show_recall(body, u.get("recalling", false), ALLY_COLOR if u.ally else ENEMY_COLOR, u.champion)
		if u.champion != "" or ((u.minion or u.kind == "monster") and body.has_meta("rig")):
			_animate(body, u, delta)
		if u.minion or u.kind == "monster":
			body.set_meta("last_health", float(u.get("health", 1.0)))
	if settling and _bodies_left == 0 and (own_body != null or client.is_spectator()) and client.phase() == "playing":
		_settled = true
		_settled_s = 0.0
		_ruins_in = 1.0
	if _ruins_in > 0.0 and _settled:
		_ruins_in -= get_process_delta_time()
		if _ruins_in <= 0.0:
			_old_ruins()
	for id in remote_bodies.keys():
		if not seen.has(id):
			var gone: Node3D = remote_bodies[id]
			remote_bodies.erase(id)
			# Structures are always visible: one that's gone fell. It collapses (15 §5): the
			# plinth and the stump stay, under rubble.
			if gone.has_meta("prop"):
				if remote_bodies.values().any(func(b): return b.has_meta("prop") and _same_spot(b.position, gone.position)):
					gone.queue_free()    # the next match's stands there already
					continue
				_fallen[id] = gone
				_collapse(gone)
				continue
			# A minion or monster last seen at 0 health died (rather than leaving our vision): it
			# plays its death where it fell, then sinks away (A5, 16).
			if _models_shown(gone) and float(gone.get_meta("last_health", 1.0)) <= 0.0:
				for c in gone.get_children():
					c.visible = c == gone.get_meta("rig").model
				corpses.append({ "body": gone, "t": 0.0 })
			else:
				gone.queue_free()
	_update_collapses(delta)
	for c in corpses.duplicate():
		c.t += delta
		var rig: Dictionary = c.body.get_meta("rig")
		rig.animator.drive(rig.skeleton, { "dead": true }, 0.0, delta)
		if c.t > 1.4:
			c.body.position.y -= delta * 0.6
		if c.t > 2.4:
			c.body.queue_free()
			corpses.erase(c)


## Minions: their pack's model (A5) in the team color, else a short capsule; either way the
## ground ring is the *collision* radius, so minion block is visible exactly as the simulation
## sees it (D11).
## A ward (01 §8): a stake with a glowing eye in its team's color (a stealth ward a little
## see-through, as its own team sees it), and a pink crystal on a control ward.
func _make_ward(kind: String, color: Color) -> Node3D:
	var root := Node3D.new()
	var stake := MeshInstance3D.new()
	var cyl := CylinderMesh.new()
	cyl.top_radius = 0.04
	cyl.bottom_radius = 0.07
	cyl.height = 0.9
	cyl.radial_segments = 5
	stake.mesh = cyl
	stake.position = Vector3(0, 0.45, 0)
	var wood := StandardMaterial3D.new()
	wood.albedo_color = Color(0.36, 0.26, 0.17)
	stake.material_override = wood
	root.add_child(stake)
	var eye := MeshInstance3D.new()
	var gem := SphereMesh.new()
	gem.radius = 0.16 if kind == "stealth" else 0.2
	gem.height = gem.radius * (2.0 if kind == "stealth" else 3.0)
	gem.radial_segments = 6
	gem.rings = 3
	eye.mesh = gem
	eye.position = Vector3(0, 1.0, 0)
	var glow := color.lerp(Color.WHITE, 0.3) if kind == "stealth" else Color(0.95, 0.35, 0.65)
	eye.material_override = _unshaded(glow, 0.7 if kind == "stealth" else 1.0)
	root.add_child(eye)
	var ring := MeshInstance3D.new()
	var torus := _hoop(0.31, 0.35)
	ring.mesh = torus
	ring.position = Vector3(0, 0.02, 0)
	ring.material_override = _unshaded(color, 0.8)
	root.add_child(ring)
	return root


## Jungle monsters' colors (01 §7): the buff camps in their buff's color, the others in the
## jungle's own browns, greens and greys.
const MONSTER_COLORS := {
	"warden": Color(0.32, 0.5, 0.85), "brute": Color(0.82, 0.32, 0.14),
	"hound_alpha": Color(0.42, 0.38, 0.34), "hound": Color(0.5, 0.46, 0.4),
	"toad": Color(0.34, 0.52, 0.24), "raven_alpha": Color(0.32, 0.24, 0.4), "raven": Color(0.38, 0.3, 0.46),
	"crawler_elder": Color(0.5, 0.5, 0.48), "crawler": Color(0.58, 0.57, 0.53),
}
const NEUTRAL_COLOR := Color(0.95, 0.75, 0.25)


## Each camp's signature glow (16 §2): what its packs' `accent` and `accent_glow` slots are
## painted in, instead of a team's color.
const MONSTER_GLOW := {
	"warden": Color(0.25, 0.62, 1.0), "brute": Color(1.0, 0.24, 0.04),
	"hound_alpha": Color(0.55, 0.95, 0.3), "hound": Color(0.55, 0.95, 0.3),
	"toad": Color(0.2, 0.9, 0.75), "raven_alpha": Color(0.72, 0.4, 1.0), "raven": Color(0.72, 0.4, 1.0),
	"crawler_elder": Color(1.0, 0.5, 0.06), "crawler": Color(1.0, 0.5, 0.06),
}
var monster_models := {}                  # key -> MftrModel (or null without a pack)
## Each monster's collision radius as its camp has it (jungle.rs): a bigger one (a horde boss)
## draws its model bigger by as much.
const MONSTER_RADII := {
	"warden": 90.0, "brute": 90.0, "hound_alpha": 60.0, "hound": 40.0, "toad": 80.0,
	"raven_alpha": 50.0, "raven": 30.0, "crawler_elder": 75.0, "crawler": 45.0,
}


func _monster_model(key: String) -> MftrModel:
	if key == "":
		return null
	if not monster_models.has(key):
		var path := _art_path("monsters/%s/export/%s.glb" % [key, key])
		monster_models[key] = MftrModel.load(path) if FileAccess.file_exists(path) else null
	return monster_models[key]


## A jungle monster (16): its pack's model (glowing in its camp's color), else the placeholder
## (a faceted body sized to its hitbox, a head, horns on the buff camps' guardians and ears on
## the hounds). Either way a gold ring at its feet: neutral, so any team reads it as "not a
## champion".
func _make_monster(key: String, collision_radius_u: float, ring_color := NEUTRAL_COLOR) -> Node3D:
	var color: Color = MONSTER_COLORS.get(key, Color(0.5, 0.45, 0.4))
	var r := collision_radius_u * UNITS_TO_METERS
	var root := MeshInstance3D.new()
	var mat := StandardMaterial3D.new()
	mat.albedo_color = color
	mat.roughness = 0.9
	var body := MeshInstance3D.new()
	var sphere := SphereMesh.new()
	sphere.radius = r
	sphere.height = r * 1.5
	sphere.radial_segments = 7
	sphere.rings = 4
	body.mesh = sphere
	body.position = Vector3(0, r * 0.75, 0)
	body.material_override = mat
	body.set_meta("placeholder", true)
	root.add_child(body)
	var head := MeshInstance3D.new()
	var hs := SphereMesh.new()
	hs.radius = r * 0.45
	hs.height = r * 0.8
	hs.radial_segments = 6
	hs.rings = 3
	head.mesh = hs
	head.position = Vector3(0, r * 1.15, r * 0.8)
	head.material_override = mat
	head.set_meta("placeholder", true)
	root.add_child(head)
	if key in ["warden", "brute", "crawler_elder", "hound_alpha", "hound"]:
		for side in [-1.0, 1.0]:
			var horn := MeshInstance3D.new()
			var cone := CylinderMesh.new()
			cone.top_radius = 0.0
			cone.bottom_radius = r * 0.12
			cone.height = r * (0.7 if key in ["warden", "brute"] else 0.4)
			cone.radial_segments = 4
			horn.mesh = cone
			horn.position = head.position + Vector3(side * r * 0.3, r * 0.4, -r * 0.05)
			horn.rotation_degrees = Vector3(-20, 0, side * -25)
			horn.material_override = _unshaded(color.lightened(0.45))
			horn.set_meta("placeholder", true)
			root.add_child(horn)
	var ring := MeshInstance3D.new()
	var torus := _hoop(r - 0.03, r)
	ring.mesh = torus
	ring.position = Vector3(0, 0.02, 0)
	ring.material_override = _unshaded(ring_color)
	root.add_child(ring)
	root.set_meta("monster", key)
	var pack := _monster_model(key)
	if pack != null:
		var glow: Color = MONSTER_GLOW.get(key, NEUTRAL_COLOR)
		root.set_meta("outline", _outline_material(color.darkened(0.6)))
		_attach_model(root, glow, "", pack, 0.0)
		for m in root.get_meta("flash_mats", []):
			m.set_shader_parameter("glow_white", 0.06)
		var base: float = MONSTER_RADII.get(key, collision_radius_u)
		root.get_meta("rig").model.scale = Vector3.ONE * clampf(collision_radius_u / base, 0.5, 3.0)
		_apply_model_mode(root)
	return root


func _make_minion(color: Color, collision_radius_u: float, kind := "") -> MeshInstance3D:
	var body := MeshInstance3D.new()
	var capsule := CapsuleMesh.new()
	capsule.radius = collision_radius_u * UNITS_TO_METERS * 0.8
	capsule.height = 0.9
	body.mesh = capsule
	var m := StandardMaterial3D.new()
	m.albedo_color = color
	body.material_override = m
	var ring := MeshInstance3D.new()
	var torus := _hoop(collision_radius_u * UNITS_TO_METERS - 0.03, collision_radius_u * UNITS_TO_METERS)
	ring.mesh = torus
	ring.position = Vector3(0, -0.44, 0)
	ring.material_override = _unshaded(color.lightened(0.3))
	body.add_child(ring)
	var pack := _minion_model(kind)
	if pack != null:
		var outline := _outline_material(color)
		body.set_meta("outline", outline)
		body.set_meta("placeholder_mesh", body.mesh)
		_attach_model(body, color, "", pack, MINION_LIFT)
		# The team's color is their whole robe: its folds are painted (29 §4.7).
		for mat: ShaderMaterial in body.get_meta("flash_mats"):
			mat.set_shader_parameter("painted_accent", 1.0)
		_apply_model_mode(body)
	return body


## Walls (extruded, vision-blocking) and brush (low translucent tufts) from the map the server
## announced. The same polygons drive collision, pathing and vision in the simulation.
## Built a little each frame behind the loading screen, so that the server hears from us all along
## (it gives a silent player up after 10 s) and the screen shows how far it is (27 §3).
var _map_started := false
var _map_built := false
var _spots_job := -1                      # …and its search for the shops' places, on a thread
var _pace: Pace                           # the building under way, null without one
const BUILD_MS := 16.0                    # of each frame, for the building
const IN_USE_MS := 4.0                    # …when what's on screen is in use meanwhile
## Then everybody who is on it, a few a frame too: `_settled` once they've all been given bodies.
var _settled := false
var _settled_s := 0.0                     # for how long, up to the loading screen's end
var _bodies_left := 0
var _made_own := -1                       # the frame our own body was made in: enough for that one
var _lane_axis := []                      # a lane map's [blue fountain, unit direction to red's]
var _life: Node3D                         # the map's small life (MapView/Life), once it's built
var _road_segments := PackedVector4Array()  # its roads (blue to red) as segments, in meters


## The ground covers the map and the scenery around it (`margin_u` past every edge).
func _size_ground(size_u: Vector2, margin_u := 0.0) -> void:
	var plane := PlaneMesh.new()
	plane.size = (size_u + Vector2(margin_u, margin_u) * 2.0) * UNITS_TO_METERS
	ground.mesh = plane
	ground.position = Vector3(size_u.x, 0, size_u.y) * (UNITS_TO_METERS / 2.0)


## The season the map is dressed in now, and the map's own (15 §9, K slice 5).
var _season := ""
var _map_season := ""
var _map_geo: Dictionary = {}
var _season_check := 0.0


func _exit_tree() -> void:
	match_pause.end()
	if _pace != null:
		_pace.drop()  # left while the map was going up
	if _spots_job >= 0:
		WorkerThreadPool.wait_for_task_completion(_spots_job)


## The season the settings ask for: the calendar's (the default), the map's own, or one picked.
func _wanted_season() -> String:
	return Seasons.resolve(settings.season, _map_season, Time.get_date_dict_from_system(), settings.hemisphere)


func _build_map() -> void:
	_map_started = true
	var pace := Pace.new()
	pace.driven = true
	pace.budget_ms = BUILD_MS if demo_of == null else IN_USE_MS
	_pace = pace
	var geo: Dictionary = client.map_geometry()
	await pace.rest("geometry")
	geo["ground"] = client.map_ground()
	await pace.rest("ground")
	geo["cliffs"] = client.map_cliffs()
	await pace.rest("cliffs")
	_map_geo = geo
	# The shops' spots first: their alcoves are cut out of the cliffs (19 §4). Outcrops stay as
	# the uncut map has them (an alcove never reaches a boulder in the field).
	var shops_script := preload("res://scripts/shopkeepers.gd")
	if demo_of != null:
		geo["shop_spots"] = []
		await _read_match(pace)
	else:
		# (A quarter of a second's search on the big map, and nothing but arithmetic.)
		var found := []
		_spots_job = WorkerThreadPool.add_task(func(): found.append(shops_script.spots(geo)))
		await _read_match(pace)
		while not WorkerThreadPool.is_task_completed(_spots_job):
			await pace.wait()
		WorkerThreadPool.wait_for_task_completion(_spots_job)
		_spots_job = -1
		geo["shop_spots"] = found[0]
	if geo.shop_spots.any(func(s): return s.get("notch", false)):
		var cut: Array = shops_script.cut_pieces(client.map_cliff_pieces(), geo.shop_spots)
		await pace.rest("alcoves")
		geo.cliffs["groups"] = client.map_cliffs_from(cut).groups
		await pace.rest("cut cliffs")
	_map_season = str(geo.get("season", "summer"))
	_season = _wanted_season()
	geo["season"] = _season
	vignette.visible = demo_of == null
	var size: Vector2 = geo.size
	if demo_of == null:
		_build_minimap(geo)
	if demo_of != null:
		await _dress_for_demo(geo, pace)
		_map_built = true
		_pace = null
		return
	await pace.rest("minimap")
	await _dress_map(geo, pace)
	await pace.rest("sky")
	# The shops beside the fountains (19 §4).
	shopkeepers = preload("res://scripts/shopkeepers.gd").new()
	shopkeepers.name = "Shopkeepers"
	shopkeepers.art_root = _art_root()
	shopkeepers.forced = _forced_shopkeepers
	shopkeepers.tour = _shopkeeper_tour
	add_child(shopkeepers)
	await pace.rest("shopkeepers")
	shopkeepers.place(geo, _season, ALLY_COLOR, ENEMY_COLOR)
	if geo.fountains.size() == 2:
		var a: Vector2 = geo.fountains[0].center
		var b: Vector2 = geo.fountains[1].center
		_lane_axis = [a, (b - a).normalized()]
	await pace.wait()
	_render_minimap_terrain()
	await pace.wait()
	_map_built = true
	_pace = null
	print("MFTR: map built over %d frames, %d ms at most at a time (%s)" % [pace.frames, pace.worst_ms, pace.worst_at])


## The champions' models, what they cast looks and sounds like, and the shaders all of it is drawn
## with: read now, not as they're met or at the first cast.
func _read_match(pace: Pace) -> void:
	var rows: Array = client.scoreboard()
	while rows.is_empty() and pace.frames < 30:
		await pace.wait()  # the first update is still on its way
		rows = client.scoreboard()
	for i in rows.size():
		var who: String = rows[i].champion
		if _model_ready(who):
			_model_for(who)
			await pace.rest("model of " + who)
			_vfx_table(who)
			await pace.rest("effects of " + who)
			_sfx_table(who)
			await pace.rest("sounds of " + who)
		pace.reach(0.1 * (i + 1) / rows.size())
	for file in ["champion", "outline", "champion_model", "prop", "wall", "ground"]:
		_drawn_with.append(load("res://shaders/%s.gdshader" % file))
		await pace.rest("shader " + file)
	await vfx.warm(pace)


var _drawn_with: Array[Shader] = []


## The season's look: the light, the motes in the air, and the world (ground, cliffs, scenery,
## life, fountains), shared with the map editor's Actual view.
func _dress_map(geo: Dictionary, pace: Pace = null) -> void:
	var old := get_node_or_null("MapView")
	var view: Node3D = MapView.new()
	view.name = "MapView" if old == null else "NextMapView"
	view.visible = old == null
	view.set_process(old == null)
	add_child(view)
	await view.build(geo, ground, ALLY_COLOR, ENEMY_COLOR, pace)
	if old != null:
		view.take_over(old)
		remove_child(old)
		old.queue_free()
		_life = null
		view.name = "MapView"
		view.visible = true
		view.set_process(true)
	_road_segments = view.road_segments
	sounds.ambience.dress(geo)
	_dress_sky(geo)


## The season's light and air under the weather (D82): the sun or moon, the fill, the clouds and
## motes, the rain and the lamps' lights. Again when the weather changes.
func _dress_sky(geo: Dictionary) -> void:
	weather.current = settings.weather if settings.weather in weather.NAMES and demo_of == null else "clear"
	var look: Dictionary = weather.dress(Seasons.get_season(geo.season))
	Seasons.apply_light(look, world_env, sun)
	vfx.snowy = Seasons.get_season(geo.season).get("snow", 0.0) > 0.3
	if atmosphere != null:
		atmosphere.queue_free()
	atmosphere = preload("res://scripts/atmosphere.gd").new()
	add_child(atmosphere)
	atmosphere.setup(geo.size / 2.0 * UNITS_TO_METERS, look.get("motes", "pollen"), look.get("clouds", 0.4),
		weather.cloud_strength(atmosphere.CLOUD_STRENGTH))
	weather.apply(get_node_or_null("MapView"))


## The weather changed in Settings: the sky again, mid-match too (the map stays).
func _reweather() -> void:
	var geo := _map_geo.duplicate()
	geo["season"] = _season
	_dress_sky(geo)
	_graphics_applied = []  # the new atmosphere takes the Graphics settings


## The season changed (the settings, or the calendar turned): redress the map, mid-match too, a
## little each frame beside the old one, which stays until the new one is whole. Structures and
## shops keep their nodes and take the new snow; the scenery and life are rebuilt, since a season
## swaps their props.
func _redress_season(name: String) -> void:
	_season = name
	MapView.set_snow(Seasons.get_season(name).get("snow", 0.0))
	var geo := _map_geo.duplicate()
	geo["season"] = name
	_pace = Pace.new()
	_pace.driven = true
	_pace.budget_ms = IN_USE_MS
	await _dress_map(geo, _pace)
	print("MFTR: %s over %d frames, %d ms at most at a time (%s)" % [name, _pace.frames, _pace.worst_ms, _pace.worst_at])
	_pace = null
	_graphics_applied = []  # the new atmosphere takes the Graphics settings
	if shopkeepers != null:
		shopkeepers.set_season(name)
	_render_minimap_terrain()


## ---- Map props (art/props: structures, trees, rocks) ------------------------------------------
## Static models from packs, validated like the champions (11 §4), drawn with the prop shader.

func _prop_model(id: String) -> MftrModel:
	return MapView.prop_model(id)


func _prop_materials(model: MftrModel, team: Color, tinted := false) -> Array:
	return MapView.prop_materials(model, team, tinted)


## One prop as a node (null without its pack).
func _prop_node(id: String, team: Color) -> MeshInstance3D:
	return MapView.prop_node(id, team)


## A structure from its prop (turned to face down the lane when placed); null without one.
func _structure_prop(id: String, color: Color, dome_radius: float, dome_lift: float) -> Node3D:
	var source := _prop_model(id)
	if source == null:
		return null
	# Skinned (not a static copy): its part bones fall when it's destroyed (15 §5).
	var model: Node3D = source.instantiate()
	var mesh: MeshInstance3D = model.get_node("Skeleton/Mesh")
	var mats := _prop_materials(source, color)
	for i in mats.size():
		mesh.set_surface_override_material(i, mats[i])
	model.set_meta("prop_mats", mats)
	var root := Node3D.new()
	model.name = "Model"
	root.add_child(model)
	root.set_meta("team_color", color)
	var view := get_node_or_null("MapView")
	if view != null:
		view.add_glows(model, id, color)
	# Protected (an earlier structure in its lane stands): a pale ward ring on the ground and a
	# cold sheen on the stone, instead of a dome hiding the model.
	var ward := MeshInstance3D.new()
	ward.name = "Protected"
	var ring := TorusMesh.new()
	ring.inner_radius = dome_radius - 0.08
	ring.outer_radius = dome_radius
	ring.rings = 48
	ring.ring_segments = 4
	ward.mesh = ring
	ward.position.y = 0.04
	ward.scale = Vector3(1.0, 0.15, 1.0)
	ward.material_override = _unshaded(Color(0.75, 0.88, 1.0), 0.35)
	ward.visible = false
	root.add_child(ward)
	root.set_meta("prop", id)
	return root


var _relic_pads := {}                     # rounded position -> the pad under a relic


## A relic's pad stays where the relic floats, also while it's taken.
func _relic_pad(at: Vector2) -> void:
	var key := Vector2i(roundi(at.x), roundi(at.y))
	if _relic_pads.has(key):
		return
	var pad := _prop_node("relic_pad", Color.WHITE)
	_relic_pads[key] = pad
	if pad != null:
		pad.position = _to_world(at)
		add_child(pad)


## ---- Structures falling (15 §5) --------------------------------------------------------------
## A destroyed structure comes down in stages, heavy: its crystal shatters first, then each part
## above the stump, top first, shudders, tips about its foot and drops with gravity onto the
## plinth, throwing up dust and stone chips where it lands, and sinks into its own rubble. A part
## standing on the ground (a gate's portcullis) sinks into it instead. The plinth and the stump
## stay. The motion is computed here from the model's part bones
## (`part_*`, each pivoting at its foot), so every structure that has them falls the same way.

var collapses := []
var _fallen := {}                         # unit id -> what's left of a structure that fell
const COLLAPSE_SECONDS := 3.4
const STONE_CHIPS := [Color(0.58, 0.6, 0.63), Color(0.42, 0.44, 0.47), Color(0.28, 0.29, 0.32)]


func _collapse(body: Node3D) -> void:
	if body.has_node("Protected"):
		body.get_node("Protected").visible = false
	# The crystal's light goes out with it.
	for lamp in body.find_children("Lamp_crystal*", "", true, false):
		lamp.visible = false
	var skel: Skeleton3D = body.get_node_or_null("Model/Skeleton")
	if skel == null:
		_leave_rubble(body)
		return
	# Which way it falls: away from its own side, a little to one side, from where it stands.
	var rng := RandomNumberGenerator.new()
	rng.seed = hash(Vector2i(roundi(body.position.x * 10.0), roundi(body.position.z * 10.0)))
	var parts := []
	for b in skel.get_bone_count():
		var bone_name := skel.get_bone_name(b)
		if not bone_name.begins_with("part_"):
			continue
		var foot: float = skel.get_bone_rest(b).origin.y
		parts.append({"bone": b, "name": bone_name, "foot": foot})
	# The crystal first, wherever it sits, then from the top down.
	parts.sort_custom(func(a, b):
		var ca: bool = a.name.begins_with("part_crystal")
		var cb: bool = b.name.begins_with("part_crystal")
		return ca if ca != cb else a.foot > b.foot)
	var lean := Vector3(rng.randf_range(-1.0, 1.0), 0.0, rng.randf_range(-1.0, 1.0)).normalized()
	for i in parts.size():
		var pt: Dictionary = parts[i]
		pt.delay = 0.12 + 0.3 * i
		# Higher parts tip further and slide out; lower ones mostly drop where they stand.
		var height_share: float = clampf(pt.foot / 5.0, 0.2, 1.0)
		pt.tilt = deg_to_rad(rng.randf_range(35.0, 80.0) * height_share)
		pt.axis = lean.cross(Vector3.UP).rotated(Vector3.UP, rng.randf_range(-0.5, 0.5)).normalized()
		pt.slide = lean * pt.foot * rng.randf_range(0.35, 0.6) * height_share
		pt.drop = pt.foot * 0.92
		pt.landed = false
		if pt.foot < 0.1:
			pt.tilt = 0.0
			pt.slide = Vector3.ZERO
	collapses.append({"body": body, "skel": skel, "parts": parts, "t": 0.0, "rubble": false})


func _update_collapses(delta: float) -> void:
	const G := 9.8
	for c in collapses.duplicate():
		c.t += delta
		var skel = c.skel   # untyped: a reset match frees fallen structures
		if not is_instance_valid(skel):
			collapses.erase(c)
			continue
		for pt in c.parts:
			var t: float = c.t - pt.delay
			if t < 0.0:
				continue
			var b: int = pt.bone
			if pt.name.begins_with("part_crystal"):
				# The eye cracks, flares and bursts into shards.
				if t < 0.35:
					skel.set_bone_pose_scale(b, Vector3.ONE * (1.0 + 0.06 * sin(t * 90.0)))
				elif not pt.landed:
					pt.landed = true
					var at: Vector3 = skel.global_transform * skel.get_bone_global_pose(b).origin + Vector3(0, 0.4, 0)
					var color: Color = c.body.get_meta("team_color", Color.WHITE)
					vfx.play({"kit": "flash", "ramp": PackedColorArray([color.lightened(0.6), color.lightened(0.3), color]), "count": 10, "size": 0.7}, at)
					vfx.play({"kit": "burst", "ramp": PackedColorArray([color.lightened(0.5), color, color.darkened(0.4)]), "count": 36, "speed": 5.5, "lifetime": 0.9, "size": 1.4}, at)
					skel.set_bone_pose_scale(b, Vector3.ZERO)
				continue
			var rest: Transform3D = skel.get_bone_rest(b)
			var shake := 0.28
			if t < shake:
				# A shudder before it goes.
				var j := sin(t * 70.0 + float(b)) * 0.02 * (t / shake)
				skel.set_bone_pose_rotation(b, rest.basis.get_rotation_quaternion() * Quaternion(pt.axis, j))
				continue
			var tf: float = maxf(sqrt(2.0 * pt.drop / G), 0.05)
			var s := clampf((t - shake) / tf, 0.0, 1.0)
			var tip: float = pt.tilt * pow(s, 1.6)
			var fall: Vector3 = Vector3(0, -pt.drop * s * s, 0) + pt.slide * s * s
			if s >= 1.0:
				if not pt.landed:
					pt.landed = true
					var at: Vector3 = skel.global_transform * (rest.origin + fall)
					_stone_impact(at, clampf(pt.drop / 2.0, 0.6, 1.6))
				# Settling into the rubble: sinks slowly. One on the ground sinks out of sight.
				var sink: float = minf((t - shake - tf) * 0.35, 0.9) if pt.foot >= 0.1 else minf((t - shake) * 1.1, 2.2)
				fall.y -= sink
			skel.set_bone_pose_rotation(b, Quaternion(pt.axis, tip) * rest.basis.get_rotation_quaternion())
			skel.set_bone_pose_position(b, rest.origin + fall)
		if not c.rubble and c.t > COLLAPSE_SECONDS - 0.9:
			c.rubble = true
			_leave_rubble(c.body)
		if c.t > COLLAPSE_SECONDS:
			for pt in c.parts:
				skel.set_bone_pose_scale(pt.bone, Vector3.ZERO)
			collapses.erase(c)


## A heavy cloud of stone dust (15 §5): soft billows, lit like the world, thrown out low and fast,
## then slowing, swelling and settling as they fade. `size` 1 for a falling part.
func _dust_cloud(at: Vector3, size: float) -> void:
	if _dust_mat == null:
		_dust_mat = ParticleProcessMaterial.new()
		_dust_mat.emission_shape = ParticleProcessMaterial.EMISSION_SHAPE_SPHERE
		_dust_mat.emission_sphere_radius = 0.4
		_dust_mat.direction = Vector3(0, 0.3, 0)
		_dust_mat.spread = 180.0
		_dust_mat.flatness = 0.65
		_dust_mat.initial_velocity_min = 1.0
		_dust_mat.initial_velocity_max = 2.6
		_dust_mat.damping_min = 1.8
		_dust_mat.damping_max = 2.8
		_dust_mat.gravity = Vector3(0, 0.15, 0)
		_dust_mat.angle_min = -180.0
		_dust_mat.angle_max = 180.0
		_dust_mat.angular_velocity_min = -25.0
		_dust_mat.angular_velocity_max = 25.0
		_dust_mat.scale_min = 0.8
		_dust_mat.scale_max = 1.4
		var grow := Curve.new()
		grow.add_point(Vector2(0, 0.35))
		grow.add_point(Vector2(0.3, 0.85))
		grow.add_point(Vector2(1, 1.0))
		var gt := CurveTexture.new()
		gt.curve = grow
		_dust_mat.scale_curve = gt
		var g := Gradient.new()
		g.colors = PackedColorArray([Color(0.5, 0.49, 0.47, 0.0), Color(0.5, 0.49, 0.47, 0.62), Color(0.46, 0.45, 0.44, 0.4), Color(0.44, 0.43, 0.42, 0.0)])
		g.offsets = PackedFloat32Array([0.0, 0.08, 0.5, 1.0])
		var ct := GradientTexture1D.new()
		ct.gradient = g
		_dust_mat.color_ramp = ct
		_dust_mesh = QuadMesh.new()
		_dust_mesh.size = Vector2(1.5, 1.5)
		var m := StandardMaterial3D.new()
		m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		m.billboard_mode = BaseMaterial3D.BILLBOARD_PARTICLES
		m.vertex_color_use_as_albedo = true
		m.albedo_texture = MapView.soft_dot()
		m.roughness = 1.0
		m.disable_receive_shadows = true
		_dust_mesh.material = m
	var p := GPUParticles3D.new()
	p.one_shot = true
	p.explosiveness = 0.9
	p.amount = int(16 * size)
	p.lifetime = 2.6
	p.speed_scale = 1.0
	p.local_coords = false
	p.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	p.visibility_aabb = AABB(Vector3(-8, -1, -8), Vector3(16, 6, 16))
	p.process_material = _dust_mat
	p.draw_pass_1 = _dust_mesh
	p.scale = Vector3.ONE * size
	add_child(p)
	p.global_position = at + Vector3(0, 0.3 * size, 0)
	p.emitting = true
	get_tree().create_timer(p.lifetime + 0.5).timeout.connect(p.queue_free)


var _dust_mat: ParticleProcessMaterial
var _dust_mesh: QuadMesh


## Where a falling part hits: a cloud of stone dust, chips flying, cracks in the ground.
func _stone_impact(at: Vector3, size: float) -> void:
	var ground := Vector3(at.x, 0.05, at.z)
	_dust_cloud(ground, size)
	vfx.play({"kit": "burst", "ramp": PackedColorArray(STONE_CHIPS), "count": int(22 * size), "size": 1.3, "speed": 4.5 * size, "lifetime": 0.7}, ground + Vector3(0, 0.3, 0))
	vfx.play({"kit": "crack", "ramp": PackedColorArray([Color(0.3, 0.3, 0.32), Color(0.2, 0.2, 0.22), Color(0.14, 0.14, 0.15)]), "count": 5, "size": size, "lifetime": 1.5}, ground)


func _leave_rubble(gone: Node3D, dust := true) -> void:
	_structure_stands(gone, false)
	var kind: String = gone.get_meta("prop")
	var pile := _prop_node("rubble", Color.WHITE)
	if pile != null:
		pile.position = Vector3(gone.position.x, 0.0, gone.position.z)
		pile.rotation.y = gone.rotation.y
		pile.scale = Vector3.ONE * {"turret": 1.0, "gatehouse": 1.5, "base": 2.0}.get(kind, 1.0)
		add_child(pile)
		gone.set_meta("rubble", pile)
	# A cloud of stone dust where it fell.
	if dust:
		_dust_cloud(Vector3(gone.position.x, 0.05, gone.position.z), 1.8)


## Face a structure down its lane, toward the enemy's side of the map.
func _face_lane(body: Node3D, at: Vector2, ally: bool) -> void:
	var dir := Vector2(1, 0)
	if _road_segments.size() > 1:
		# Several lanes: along the nearest road, away from its own fountain.
		dir = _road_direction(at)
		for f in _map_geo.fountains:
			if f.ally == ally and dir.dot(at - f.center) < 0.0:
				dir = -dir
	elif _lane_axis.size() == 2:
		dir = _lane_axis[1]
		var half: float = (_map_geo.size / 2.0 - _lane_axis[0]).dot(dir)
		if (at - _lane_axis[0]).dot(dir) > half:
			dir = -dir
	body.rotation.y = atan2(dir.x, dir.y)


## Structures that had fallen before we came (joining, coming back, watching): the map says where
## they stood, and nobody stands there. They lie there as the others see them, without the fall.
var _ruins_in := 0.0                      # seconds until we look: by then everyone standing is in

func _old_ruins() -> void:
	var there := remote_bodies.values().filter(func(b): return b.has_meta("prop")) + _fallen.values().filter(is_instance_valid)
	for st in client.structures_at_first():
		var at := _to_world(st.pos)
		if there.is_empty() or there.any(func(b): return _same_spot(b.position, at)):
			continue
		var color: Color = ALLY_COLOR if st.ally else ENEMY_COLOR
		var body := _make_gatehouse(color) if st.kind == "gatehouse" else (_make_base(color) if st.kind == "base" else _make_turret(color, 80.0))
		if not body.has_meta("prop"):
			body.free()                       # no models: nothing is left of one either
			return
		add_child(body)
		body.position = at
		_face_lane(body, st.pos, st.ally)
		if body.has_node("Protected"):
			body.get_node("Protected").visible = false
		for lamp in body.find_children("Lamp_crystal*", "", true, false):
			lamp.visible = false
		var skel: Skeleton3D = body.get_node_or_null("Model/Skeleton")
		if skel != null:
			for b in skel.get_bone_count():
				if skel.get_bone_name(b).begins_with("part_"):
					skel.set_bone_pose_scale(b, Vector3.ZERO)
		_fallen["ruin %s" % st.pos] = body
		_leave_rubble(body, false)


static func _same_spot(a: Vector3, b: Vector3) -> bool:
	return Vector2(a.x - b.x, a.z - b.z).length() < 1.0


## A structure stands at `at` again (a Gatehouse that rose, or the next match's): what was left of
## the one that fell there goes.
func _clear_ruins(at: Vector3) -> void:
	for id in _fallen.keys():
		var ruin = _fallen[id]
		if not is_instance_valid(ruin):
			_fallen.erase(id)
		elif _same_spot(ruin.position, at):
			_fallen.erase(id)
			_structure_stands(ruin, true)
			var pile = ruin.get_meta("rubble") if ruin.has_meta("rubble") else null
			if pile != null and is_instance_valid(pile):
				pile.queue_free()
			ruin.queue_free()


## The map's baked shade follows what stands (29 W2).
func _structure_stands(body: Node3D, stands: bool) -> void:
	var view := get_node_or_null("MapView")
	if view != null:
		view.structure_stands(Vector2(body.position.x, body.position.z), stands)


func _make_turret(color: Color, collision_radius_u: float) -> Node3D:
	var built := _structure_prop("turret", color, 1.5, 1.6)
	if built != null:
		return built
	return _make_turret_shape(color, collision_radius_u)


func _make_turret_shape(color: Color, collision_radius_u: float) -> MeshInstance3D:
	var body := MeshInstance3D.new()
	var cyl := CylinderMesh.new()
	cyl.top_radius = collision_radius_u * UNITS_TO_METERS * 0.6
	cyl.bottom_radius = collision_radius_u * UNITS_TO_METERS
	cyl.height = 2.4
	body.mesh = cyl
	body.material_override = _structure_material(color)
	var crown := MeshInstance3D.new()
	var sphere := SphereMesh.new()
	sphere.radius = 0.28
	sphere.height = 0.56
	sphere.radial_segments = 24
	sphere.rings = 12
	crown.mesh = sphere
	crown.position = Vector3(0, 1.4, 0)
	crown.material_override = _unshaded(color.lightened(0.3))
	body.add_child(crown)
	body.add_child(_make_protected_dome(1.1, 2.0))
	return body


## Structures share the wall rock with a team-colored accent (05 §1 team color language).
func _structure_material(color: Color) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/champion.gdshader")
	m.set_shader_parameter("base_color", Color(0.36, 0.35, 0.4))
	m.set_shader_parameter("team_accent", color)
	m.set_shader_parameter("accent_height", -0.7)
	return m


## A faint dome over a structure that can't be hurt yet (an earlier one in its lane stands).
func _make_protected_dome(radius_m: float, lift: float) -> MeshInstance3D:
	var dome := MeshInstance3D.new()
	dome.name = "Protected"
	var sphere := SphereMesh.new()
	sphere.radius = radius_m
	sphere.height = radius_m * 2.0
	sphere.radial_segments = 24
	sphere.rings = 12
	dome.mesh = sphere
	dome.position = Vector3(0, lift - 1.2, 0)
	dome.material_override = Glows.bubble_material(Color(0.85, 0.9, 1.0), 0.5)
	dome.visible = false
	return dome


func _make_gatehouse(color: Color) -> Node3D:
	var built := _structure_prop("gatehouse", color, 2.0, 0.0)
	if built != null:
		return built
	var root := Node3D.new()
	for side in [-1.0, 1.0]:
		var pillar := MeshInstance3D.new()
		var box := BoxMesh.new()
		box.size = Vector3(0.8, 2.2, 0.8)
		pillar.mesh = box
		pillar.position = Vector3(0, 1.1, side * 0.9)
		pillar.material_override = _structure_material(color)
		root.add_child(pillar)
	var lintel := MeshInstance3D.new()
	var top := BoxMesh.new()
	top.size = Vector3(0.9, 0.5, 2.6)
	lintel.mesh = top
	lintel.position = Vector3(0, 2.4, 0)
	lintel.material_override = _structure_material(color)
	root.add_child(lintel)
	var core := MeshInstance3D.new()
	var orb := SphereMesh.new()
	orb.radius = 0.35
	orb.height = 0.7
	orb.radial_segments = 24
	orb.rings = 12
	core.mesh = orb
	core.position = Vector3(0, 1.3, 0)
	core.material_override = _unshaded(color.lightened(0.4))
	root.add_child(core)
	var dome := _make_protected_dome(1.6, 2.4)
	root.add_child(dome)
	return root


func _make_base(color: Color) -> Node3D:
	var built := _structure_prop("base", color, 2.6, 0.0)
	if built != null:
		return built
	var root := Node3D.new()
	var plinth := MeshInstance3D.new()
	var cyl := CylinderMesh.new()
	cyl.top_radius = 1.6
	cyl.bottom_radius = 2.0
	cyl.height = 0.6
	plinth.mesh = cyl
	plinth.position = Vector3(0, 0.3, 0)
	plinth.material_override = _structure_material(color)
	root.add_child(plinth)
	var crystal := MeshInstance3D.new()
	var prism := CylinderMesh.new()
	prism.top_radius = 0.0
	prism.bottom_radius = 0.9
	prism.height = 3.2
	prism.radial_segments = 6
	crystal.mesh = prism
	crystal.position = Vector3(0, 2.2, 0)
	crystal.material_override = _unshaded(color.lightened(0.2), 0.9)
	root.add_child(crystal)
	root.add_child(_make_protected_dome(2.4, 2.4))
	return root


func _make_relic() -> Node3D:
	var orb := MeshInstance3D.new()
	var sphere := SphereMesh.new()
	sphere.radius = 0.3
	sphere.height = 0.6
	sphere.radial_segments = 24
	sphere.rings = 12
	orb.mesh = sphere
	orb.material_override = _unshaded(Color(0.45, 1.0, 0.55), 0.85)
	var glow := MeshInstance3D.new()
	var ring := _hoop(0.4, 0.5)
	glow.mesh = ring
	glow.position = Vector3(0, -0.55, 0)
	glow.material_override = _unshaded(Color(0.45, 1.0, 0.55), 0.6)
	orb.add_child(glow)
	var holder := Node3D.new()
	orb.position = Vector3(0, 0.6, 0)
	holder.add_child(orb)
	return holder


## Cast windup: a thin aim line that brightens toward the moment the cast fires. Enemy
## windups are already on the input timeline (03a §7), so they line up with their missiles.
func _make_windup_indicator() -> MeshInstance3D:
	var line := MeshInstance3D.new()
	line.name = "Windup"
	var box := BoxMesh.new()
	box.size = Vector3(6.0, 0.02, 0.08)
	line.mesh = box
	line.material_override = _unshaded(Color(1.0, 0.45, 0.3), 0.0)
	line.visible = false
	return line


func _show_windup(body: Node3D, progress: float, dir: Vector2, length := 6.0, width := 0.08, side := "enemy", champion := "", action := "") -> void:
	var line: MeshInstance3D = body.get_node("Windup")
	line.visible = progress >= 0.0
	var wide := line.visible and width > 0.2
	terrain_fx.beam_aim(body, progress if wide else -1.0, dir, length, width, side, champion, action)
	line.visible = line.visible and not wide
	if not line.visible:
		return
	var angle := atan2(dir.y, dir.x)
	# The body is scaled to its hitbox; the line keeps world sizes.
	var s := maxf(body.scale.x, 0.01)
	line.scale = Vector3(length / 6.0, 1.0, width / 0.08) / s
	line.global_rotation = Vector3(0, -angle, 0)
	line.global_position = Vector3(body.global_position.x, 0.05, body.global_position.z) + Vector3(dir.x, 0, dir.y) * length * 0.5
	(line.material_override as StandardMaterial3D).albedo_color = Color(_side_color(side), 0.15 + 0.6 * progress)


func _make_stun_indicator() -> MeshInstance3D:
	var ring := MeshInstance3D.new()
	ring.name = "Stun"
	var torus := _hoop(0.25, 0.35)
	ring.mesh = torus
	ring.position = Vector3(0, 1.3, 0)
	ring.material_override = _unshaded(HARD_CC_COLOR)
	ring.visible = false
	return ring


## Root: a tight ring at the feet in the hard-CC accent color.
## Slowed: a cold blue ring of chevrons at the feet (not hard CC, so not gold).
func _make_slow_indicator() -> MeshInstance3D:
	var ring := MeshInstance3D.new()
	ring.name = "Slow"
	var torus := TorusMesh.new()
	torus.inner_radius = 0.5
	torus.outer_radius = 0.56
	torus.rings = 6
	torus.ring_segments = 6
	ring.mesh = torus
	ring.position = Vector3(0, -0.78, 0)
	ring.material_override = _unshaded(Color(0.45, 0.75, 1.0), 0.8)
	ring.visible = false
	return ring


func _make_root_indicator() -> MeshInstance3D:
	var ring := MeshInstance3D.new()
	ring.name = "Root"
	var torus := _hoop(0.42, 0.52)
	ring.mesh = torus
	ring.position = Vector3(0, -0.8, 0)
	ring.material_override = _unshaded(HARD_CC_COLOR)
	ring.visible = false
	return ring


func _side_color(side: String) -> Color:
	if side == "enemy":
		return ENEMY_COLOR
	return OWN_COLOR if side == "own" else ALLY_COLOR


## Missiles (D14): a slim bright core with a faint, always-visible sheath at the *true*
## hitbox width, so what you see is what can hit you. Hard CC adds a ring accent (05 §1).
const HideBones := preload("res://scripts/hide_bones.gd")
var missile_nodes := {}                 # key -> Node3D
var _flown := {}                        # key -> [when a shot was last drawn, whether it has hit]

# The champion's style for a projectile's body and an area's inside (14 §4.4): the first
# `<action>.projectile` / `<action>.telegraph` effect that names one. The edges stay the team's.
const MISSILE_MOTIFS := {"orb": 0, "net": 0, "grab": 0, "wave": 1, "shard": 2, "beam": 3, "bones": 4, "flame": 5, "bolt": 6, "arrow": 6, "boulder": 2}
const TELEGRAPH_MOTIFS := {"plain": 0, "cracks": 1, "rocks": 2, "frost": 3, "flames": 4, "bones": 5, "stars": 6, "arrows": 7, "sigil": 8, "shadow": 9}


## {motif, color, core} for a champion's `<action>.<phase>` from `table` (empty: the default look).
func _style(champion: String, action: String, phase: String, table: Dictionary) -> Dictionary:
	if champion == "" or action == "":
		return {}
	for e in _effects(champion, action, phase):
		if table.has(e.kit):
			var ramp: PackedColorArray = e.ramp
			return {"motif": table[e.kit], "core": ramp[0], "color": ramp[1] if ramp.size() > 1 else ramp[0]}
	return {}


## A monster's shot (16): in its camp's glow; a toad's glob, a ravenhawk's quill.
const MONSTER_SHOTS := {"toad": "orb", "raven_alpha": "shard", "raven": "shard"}


func _make_missile(side: String, radius_u: float, hard_cc: bool, champion := "", action := "", monster := "") -> Node3D:
	var root := Node3D.new()
	var color := _side_color(side)
	var style := _style(champion, action, "projectile", MISSILE_MOTIFS)
	if monster != "":
		var glow: Color = MONSTER_GLOW.get(monster, NEUTRAL_COLOR)
		style = {"motif": MISSILE_MOTIFS[MONSTER_SHOTS.get(monster, "orb")], "color": glow, "core": glow.lightened(0.5)}
	var trail_u := clampf(radius_u * 4.0, 100.0, 260.0)
	if style.get("motif", 0) == 3:
		trail_u = clampf(radius_u * 12.0, 400.0, 900.0)  # a beam: long behind its head
	var body := MeshInstance3D.new()
	body.name = "Body"
	var plane := PlaneMesh.new()
	plane.size = Vector2((radius_u + trail_u) * UNITS_TO_METERS, radius_u * 2.0 * UNITS_TO_METERS)
	plane.center_offset = Vector3((radius_u - trail_u) * 0.5 * UNITS_TO_METERS, 0, 0)
	body.mesh = plane
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/missile.gdshader")
	m.set_shader_parameter("color", style.get("color", color))
	m.set_shader_parameter("edge_color", color)
	if style.has("core"):
		m.set_shader_parameter("core_color", style.core)
	m.set_shader_parameter("motif", style.get("motif", 0))
	m.set_shader_parameter("accent", HARD_CC_COLOR)
	m.set_shader_parameter("radius", radius_u)
	m.set_shader_parameter("trail", trail_u)
	m.set_shader_parameter("hard_cc", 1.0 if hard_cc else 0.0)
	body.material_override = m
	body.position = Vector3(0, 0.08, 0)
	root.add_child(body)
	root.set_meta("flash", [style.get("color", color), style.get("core", color.lightened(0.7)), radius_u * 5.0 * UNITS_TO_METERS])
	return root


func _update_missiles() -> void:
	var seen := {}
	for m in client.missiles():
		var key: int = m.key
		seen[key] = true
		var world := Vector3(m.pos.x * UNITS_TO_METERS, 0.0, m.pos.y * UNITS_TO_METERS)
		var flying_on: bool = terrain_fx.missile(m)
		if not missile_nodes.has(key):
			var shooter = remote_bodies.get(m.owner)
			var monster: String = shooter.get_meta("monster", "") if shooter != null else ""
			var node := _make_missile(m.side, m.radius, m.hard_cc, m.get("champion", ""), m.get("action", ""), monster)
			add_child(node)
			missile_nodes[key] = node
			if _flown.has(key) and _flown[key][1]:
				# Whatever we're told later, one shot hits once.
				node.set_meta("impacted", true)
				node.remove_meta("flash")
			# Spawn streak (03a §7): enemy missiles are on T_input, their caster on T_interp; a
			# brief smear from the caster's hand (its projectile socket, 10 §4.4) to the missile
			# ties the two together. Our own leave from our socket the same way.
			if flying_on or _flown.has(key):
				pass
			elif m.side == "enemy" and remote_bodies.has(m.owner):
				_spawn_streak(_socket_world(remote_bodies[m.owner], "socket_projectile"), world + Vector3(0, 0.3, 0), ENEMY_COLOR)
			elif m.side == "own" and _models_shown(own_body):
				_spawn_streak(_socket_world(own_body, "socket_projectile"), world + Vector3(0, 0.3, 0), OWN_COLOR)
			var champ: String = m.get("champion", "")
			var action: String = m.get("action", "")
			if champ != "" and action != "":
				var owner = _body_of(m.owner)
				var src: Vector3 = _socket_world(owner, "socket_projectile") if owner != null else world
				var dir3 := Vector3(m.dir.x, 0, m.dir.y)
				# (One that ran out of sight before we were told it hit has left the hand already.)
				if not flying_on and not _flown.has(key):
					_vfx_play(champ, action, "release", src, dir3, 0.0, "rel%d_%s" % [m.owner, action])
				for e in _effects(champ, action, "projectile"):
					vfx.decorate(node, e, float(m.radius) * UNITS_TO_METERS)
					if e.kit == "boulder":
						terrain_fx.boulder(node, e.ramp, float(m.radius) * UNITS_TO_METERS)
					if e.kit == "grab" and owner != null:
						# The caster's arm stretched out to the flying hand, restrung every frame; their
						# own hand hidden while it's out (14 §4.4).
						var arm: Node3D = vfx.grab_arm(e, vfx.grab_size(float(m.radius) * UNITS_TO_METERS))
						node.add_child(arm)
						node.set_meta("chain_owner", owner)
						_hold_hand(owner, true)
				node.set_meta("vfx", [champ, action])
				terrain_fx.shot(int(m.get("owner", -1)), action)
		var node: Node3D = missile_nodes[key]
		var dir: Vector2 = m.dir
		node.position = world
		node.rotation = Vector3(0, -atan2(dir.y, dir.x), 0)
		if node.has_meta("chain_owner"):
			var owner_node = node.get_meta("chain_owner")
			var arm: Node3D = node.get_node_or_null("Arm")
			if arm != null and is_instance_valid(owner_node):
				arm.visible = true
				vfx.string_arm(arm, _grab_root(owner_node), _grab_wrist(node), MatchClock.ms() * 0.001)
		node.get_node("Body").visible = not m.impact
		if m.impact and node.has_meta("flash"):
			var f: Array = node.get_meta("flash")
			node.remove_meta("flash")
			Glows.flash(self, world + Vector3(0, 0.6, 0), f[0], f[1], clampf(f[2], 1.1, 3.5))
		for c in node.get_children():
			if c.name != "Body" and c.name != "Arm" and c.name != "Grab":
				c.visible = not m.impact
		if m.impact and node.has_meta("vfx") and not node.has_meta("impacted"):
			node.set_meta("impacted", true)
			var v: Array = node.get_meta("vfx")
			_vfx_play(v[0], v[1], "impact", world + Vector3(0, 0.6, 0), Vector3.ZERO, 0.0, "imp%d" % key)
			if m.get("hard_cc", false):
				_sfx_play(v[0], ["cc.hard"], world)
		# Predicted to hit someone else first (03a §7): keep it visible, dimmed, until confirmed.
		var mat: ShaderMaterial = node.get_node("Body").material_override
		mat.set_shader_parameter("dim", 0.35 if m.unconfirmed else 1.0)
	terrain_fx.missiles_done(seen)
	for key in missile_nodes.keys():
		if not seen.has(key):
			var gone: Node3D = missile_nodes[key]
			if gone.has_meta("chain_owner"):
				if gone.has_meta("impacted") or not _grabbing(gone.get_meta("chain_owner"), gone):
					_reel_in(gone)
				else:
					# A prediction its confirmation replaced: the confirmed one carries on.
					_hold_hand(gone.get_meta("chain_owner"), false)
			gone.queue_free()
			missile_nodes.erase(key)
			_flown[key] = [MatchClock.ms(), gone.has_meta("impacted")]
	for key in _flown.keys():
		if MatchClock.ms() - int(_flown[key][0]) > 2000:
			_flown.erase(key)
	_update_reels()


## Whether `owner` has a grapple out other than `except`.
func _grabbing(owner, except: Node3D) -> bool:
	for n in missile_nodes.values():
		if n != except and n.has_meta("chain_owner") and n.get_meta("chain_owner") == owner and not n.is_queued_for_deletion():
			return true
	return false


## Where a grappler's stretched arm leaves them: the wrist, the hidden hand's root.
func _grab_root(owner) -> Vector3:
	return _socket_world(owner, "hand_r")


## Where the grapple's flying hand meets its arm: the back of the hand, in world space.
func _grab_wrist(node: Node3D) -> Vector3:
	var hand: Node3D = node.get_node_or_null("Grab")
	if hand == null:
		return node.global_position + Vector3(0, 0.35, 0)
	var wrist: Node3D = hand.get_node_or_null("Wrist")
	return wrist.global_position if wrist != null else hand.global_position


## Hides (`on`) or shows again a grappler's own right hand while its stand-in flies.
func _hold_hand(body, on: bool) -> void:
	if body == null or not is_instance_valid(body) or not body.has_meta("rig"):
		return
	var skel: Skeleton3D = body.get_meta("rig").skeleton
	if skel == null:
		return
	var h = HideBones.on(skel)
	if on:
		h.hold("hand_r")
	else:
		h.release("hand_r")


var _reels := []                        # grapples pulling back in: {arm, hand, owner, from, t}
const REEL_SECONDS := 0.22


## A grapple that's done: its arm and hand pull back in to the caster's wrist, then the real
## hand shows again.
func _reel_in(node: Node3D) -> void:
	var owner_node = node.get_meta("chain_owner")
	var arm: Node3D = node.get_node_or_null("Arm")
	var hand: Node3D = node.get_node_or_null("Grab")
	if arm == null or hand == null or not is_instance_valid(owner_node):
		_hold_hand(owner_node, false)
		return
	var at := hand.global_transform
	var wrist := _grab_wrist(node)
	node.remove_child(arm)
	node.remove_child(hand)
	add_child(arm)
	add_child(hand)
	hand.global_transform = at
	hand.visible = true
	arm.visible = true
	_reels.append({"arm": arm, "hand": hand, "owner": owner_node, "from": at.origin, "wrist": wrist - at.origin, "t": 0.0})


func _update_reels() -> void:
	for r in _reels.duplicate():
		r.t += get_process_delta_time()
		var owner_node = r.owner
		if r.t >= REEL_SECONDS or not is_instance_valid(owner_node):
			r.arm.queue_free()
			r.hand.queue_free()
			_hold_hand(owner_node, false)
			_reels.erase(r)
			continue
		var a := _grab_root(owner_node)
		var f: float = r.t / REEL_SECONDS
		var p: Vector3 = r.from.lerp(a - r.wrist, f * f)
		r.hand.global_position = p
		vfx.string_arm(r.arm, a, p + r.wrist, MatchClock.ms() * 0.001)


## Delayed ground AoE telegraph (05 §1): the outline appears at cast and the inside fills
## toward detonation, so you can read how long you have. Drawn at the true radius.
var beam_nodes := {}                    # key -> Node3D


## A channeled beam (Starfall Lance): one shaft of light from the caster's staff head to where
## it stops, and under it a faint footprint of its gameplay width in the missile style (motif
## `beam`: the champion's color inside, the team's on the edge, 14 §4.4). The footprint stays
## faint: drawn bright, it read as a second beam beside the raised shaft whenever the beam ran
## across the screen. Each strike flares where it lands.
func _update_beams() -> void:
	var seen := {}
	for b in client.beams():
		var key: int = b.key
		seen[key] = true
		var champ: String = b.get("champion", "")
		var action: String = b.get("action", "")
		var dir := Vector3(b.dir.x, 0, b.dir.y).normalized()
		var length_u: float = b.length
		var radius_u: float = b.radius
		var start := Vector3(b.origin.x * UNITS_TO_METERS, 0.0, b.origin.y * UNITS_TO_METERS)
		var end := start + dir * length_u * UNITS_TO_METERS
		var node: Node3D = beam_nodes.get(key)
		if node == null:
			node = Node3D.new()
			node.top_level = true
			var ground := _make_missile(b.side, radius_u, false, champ, action)
			ground.name = "Ground"
			(ground.get_node("Body").material_override as ShaderMaterial).set_shader_parameter("dim", 0.18)
			node.add_child(ground)
			var style := _style(champ, action, "projectile", MISSILE_MOTIFS)
			var core_color: Color = style.get("core", Color(1, 1, 0.9))
			var glow_color: Color = style.get("color", _side_color(b.side))
			for part in [["Glow", glow_color, 0.34, 0.55], ["Core", core_color, 0.14, 1.0]]:
				var shaft := MeshInstance3D.new()
				shaft.name = part[0]
				var box := BoxMesh.new()
				box.size = Vector3(1, part[2], part[2])
				shaft.mesh = box
				shaft.material_override = _unshaded(part[1], part[3])
				shaft.top_level = true
				node.add_child(shaft)
			add_child(node)
			beam_nodes[key] = node
			node.set_meta("strikes", 0)
			var owner_body = _body_of(b.owner)
			var from: Vector3 = _socket_world(owner_body, "socket_projectile") if owner_body != null else start + Vector3(0, 1.2, 0)
			node.set_meta("of", [champ, action, from])
			_vfx_play(champ, action, "release", from, dir)
		# The ground strip: a missile body whose head sits at the stop point and whose trail runs
		# back to the caster.
		var ground: Node3D = node.get_node("Ground")
		ground.position = end
		ground.rotation = Vector3(0, -atan2(dir.z, dir.x), 0)
		var body: MeshInstance3D = ground.get_node("Body")
		var trail_u := maxf(length_u - radius_u, 1.0)
		var plane: PlaneMesh = body.mesh
		plane.size = Vector2((radius_u + trail_u) * UNITS_TO_METERS, radius_u * 2.0 * UNITS_TO_METERS)
		plane.center_offset = Vector3((radius_u - trail_u) * 0.5 * UNITS_TO_METERS, 0, 0)
		(body.material_override as ShaderMaterial).set_shader_parameter("trail", trail_u)
		# The shaft, from the staff head to the stop point at chest height, flickering.
		var owner_body = _body_of(b.owner)
		var a3: Vector3 = _socket_world(owner_body, "socket_projectile") if owner_body != null else start + Vector3(0, 1.2, 0)
		var b3 := end + Vector3(0, 1.0, 0)
		var span := b3 - a3
		var flick := 1.0 + 0.18 * sin(MatchClock.ms() * 0.04)
		for name in ["Glow", "Core"]:
			var shaft: MeshInstance3D = node.get_node(name)
			shaft.global_position = (a3 + b3) * 0.5
			shaft.scale = Vector3(maxf(span.length(), 0.01), flick, flick)
			shaft.global_rotation = Vector3(0, -atan2(span.z, span.x), atan2(span.y, Vector2(span.x, span.z).length()))
		# A strike: the champion's impact effect where the beam stops.
		var strikes: int = b.strikes
		if strikes > int(node.get_meta("strikes")):
			node.set_meta("strikes", strikes)
			_vfx_play(champ, action, "impact", b3 - Vector3(0, 0.7, 0), dir)
	for key in beam_nodes.keys():
		if not seen.has(key):
			sounds.beam_over.callv(beam_nodes[key].get_meta("of"))
			beam_nodes[key].queue_free()
			beam_nodes.erase(key)


var area_nodes := {}                    # key -> Node3D


func _make_area(side: String, radius_u: float, hard_cc: bool, champion := "", action := "") -> Node3D:
	var node := MeshInstance3D.new()
	var plane := PlaneMesh.new()
	var d := radius_u * 2.0 * UNITS_TO_METERS
	plane.size = Vector2(d, d)
	node.mesh = plane
	var m := ShaderMaterial.new()
	m.shader = load("res://shaders/area.gdshader")
	var style := _style(champion, action, "telegraph", TELEGRAPH_MOTIFS)
	m.set_shader_parameter("color", style.get("color", _side_color(side)))
	m.set_shader_parameter("edge_color", _side_color(side))
	if style.has("core"):
		m.set_shader_parameter("core", style.core)
	m.set_shader_parameter("motif", style.get("motif", 0))
	m.set_shader_parameter("radius", radius_u)
	m.set_shader_parameter("snowy", 1.0 if vfx.snowy else 0.0)
	m.set_shader_parameter("rim_color", HARD_CC_COLOR)
	m.set_shader_parameter("hard_cc", 1.0 if hard_cc else 0.0)
	node.material_override = m
	return node


func _update_areas() -> void:
	var seen := {}
	for a in client.areas():
		var key: int = a.key
		seen[key] = true
		var center := Vector3(a.center.x * UNITS_TO_METERS, 0.03, a.center.y * UNITS_TO_METERS)
		var champ: String = a.get("champion", "")
		var action: String = a.get("action", "")
		var tag := "area%d_%d_%d" % [a.get("owner", 0), roundi(a.center.x), roundi(a.center.y)]
		if not area_nodes.has(key):
			var node := _make_area(a.side, a.radius, a.get("hard_cc", false), champ, action)
			add_child(node)
			area_nodes[key] = node
			var now := MatchClock.ms() / 1000.0
			if champ != "" and now - float(_vfx_recent.get(tag, -10.0)) > 1.5:
				_vfx_recent[tag] = now
				var owner = _body_of(a.get("owner", -1))
				for e in _effects(champ, action, "projectile"):
					if e.kit == "lob" and owner != null:
						vfx.lob(tag.hash(), e, _socket_world(owner, "socket_projectile"), center, 0.45)
				# A thrown area's release (a nova around the caster has its cast sound, and what a
				# bolt or a boulder bursts into was never thrown).
				var opens: String = client.action_info(champ, action).get("shape", "")
				var from: Vector3 = owner.global_position if owner != null else center   # cast from out of sight
				if opens == "area" and _sfx_table(champ).has(action + ".start"):
					# Its mark on the ground, for whoever stands there to hear; the throw is its `fire`.
					_sfx_play(champ, [action + ".start"], center)
				elif opens == "area":
					_sfx_play(champ, _action_keys(action, "release"), from)
				elif opens == "nova" and owner != null and _sfx_table(champ).has(action + ".cast") \
						and MatchClock.ms() - int(owner.get_meta("wound_" + action, -9999)) > 1000:
					# It gathers around the caster from the press, with no windup to be heard in.
					_sfx_play(champ, [action + ".cast"], center)
		if a.detonated and not area_nodes[key].has_meta("detonated"):
			area_nodes[key].set_meta("detonated", true)
			vfx.land(tag.hash())
			vfx.side = _side_color(a.side)
			_vfx_play(champ, action, "detonate", center, Vector3.ZERO, float(a.radius) * UNITS_TO_METERS, "det" + tag)
			vfx.side.a = 0.0
			if a.get("hard_cc", false):
				_sfx_play(champ, ["cc.hard"], center)
		var node: MeshInstance3D = area_nodes[key]
		# Ground that goes on burning is heard each time it hurts.
		if int(a.pulses) > int(node.get_meta("pulses", 0)):
			node.set_meta("pulses", int(a.pulses))
			if _sfx_table(champ).has(action + ".beat"):
				_sfx_play(champ, [action + ".beat"], center)
		node.position = center
		var mat: ShaderMaterial = node.material_override
		mat.set_shader_parameter("progress", a.progress)
		mat.set_shader_parameter("detonated", 0.0 if not a.detonated else 1.0 if _effects(champ, action, "detonate").is_empty() else 0.35)
	for key in area_nodes.keys():
		if not seen.has(key):
			area_nodes[key].queue_free()
			area_nodes.erase(key)


## Veils (Shade's Veil Step, 01 §9): a cloud of smoke where the dash lands, seen by everyone.
## Its caster, hidden in it from the enemy, shows faded to its own team.
var veil_nodes := {}                    # "owner x y" -> MeshInstance3D (a mist has several clouds)
const VEIL_SMOKE := Color(0.22, 0.2, 0.3)


func _update_veils() -> void:
	var live := {}
	for v in client.veils():
		var owner := "%d %d %d" % [v.owner, roundi(v.center.x), roundi(v.center.y)]
		live[owner] = v
		var center := Vector3(v.center.x * UNITS_TO_METERS, 0.0, v.center.y * UNITS_TO_METERS)
		var r: float = float(v.radius) * UNITS_TO_METERS
		var node: MeshInstance3D = veil_nodes.get(owner)
		if node == null:
			node = Veil.new()
			var whose: String = "own" if int(v.owner) == client.own_unit_id() else ("ally" if remote_info.get(int(v.owner), {}).get("ally", false) else "enemy")
			node.setup(r, _side_color(whose), CHAMPION_COLORS.get(terrain_fx._champion_of(int(v.owner)), VEIL_SMOKE), owner.hash(), vfx.snowy)
			add_child(node)
			node.position = center
			veil_nodes[owner] = node
			terrain_fx.mist(node, v, false)
			var ramp: PackedColorArray = node.puffs()
			node.set_meta("smoke", ramp)
			vfx.play({"kit": "dust", "ramp": ramp, "count": 12, "speed": 2.5, "size": 1.4, "lifetime": 1.2}, center)
		# Mist in layers over the ground (29 §4.12): billows in, holds, thins out at the end, with smoke drifting
		# off it.
		var p: float = float(v.progress)
		var fade: float = clampf(p / 0.06, 0.0, 1.0) * clampf((1.0 - p) / 0.2, 0.0, 1.0)
		node.position = center
		node.show_at(fade)
		var next: float = float(node.get_meta("puff_at", 0.0))
		var now_s := MatchClock.ms() / 1000.0
		if now_s >= next and fade > 0.3:
			node.set_meta("puff_at", now_s + 0.7)
			var a := randf() * TAU
			var at := center + Vector3(cos(a), 0, sin(a)) * r * randf_range(0.2, 0.85)
			var smoke: PackedColorArray = node.get_meta("smoke")
			vfx.play({"kit": "dust", "ramp": smoke, "count": 3, "speed": 0.8, "size": 1.5, "lifetime": 1.6}, at)
	for owner in live:
		# One cloud of several draws no edge inside another: together they show one outline.
		var others: Array[Vector3] = []
		for other in live:
			if other != owner and live[other].owner == live[owner].owner:
				var to: Vector2 = (live[other].center - live[owner].center) / float(live[owner].radius)
				if to.length() < 1.0 + float(live[other].radius) / float(live[owner].radius):
					others.append(Vector3(to.x, to.y, float(live[other].radius) / float(live[owner].radius)))
		veil_nodes[owner].beside(others)
	for owner in veil_nodes.keys():
		if not live.has(owner):
			terrain_fx.mist(veil_nodes[owner], {}, true)
			veil_nodes[owner].queue_free()
			veil_nodes.erase(owner)
	# Allies hidden in their veils show faded: remotes by the server's flag, our own champion
	# while it stands in its own cloud.
	var own_id: int = client.own_unit_id()
	if own_body != null:
		var here := Vector2(own_body.position.x, own_body.position.z) / UNITS_TO_METERS
		var inside := false
		for v in live.values():
			inside = inside or (int(v.owner) == own_id and here.distance_to(v.center) <= float(v.radius))
		_own_veiled = kit_fx.unseen(inside)
		_set_faded(own_body, _own_veiled)
	for id in remote_bodies:
		_set_faded(remote_bodies[id], bool(remote_info.get(id, {}).get("veiled", false)))


## Fade a body (an ally hidden in its veil) or bring it back.
func _set_faded(body: Node3D, faded: bool) -> void:
	if bool(body.get_meta("faded", false)) == faded:
		return
	body.set_meta("faded", faded)
	var stack: Array = [body]
	while not stack.is_empty():
		var n: Node = stack.pop_back()
		if n is GeometryInstance3D:
			(n as GeometryInstance3D).transparency = 0.6 if faded else 0.0
		stack.append_array(n.get_children())


var bolt_nodes := {}                    # key -> MeshInstance3D


func _update_bolts() -> void:
	var seen := {}
	for b in client.bolts():
		var key: int = b.key
		seen[key] = true
		if not bolt_nodes.has(key):
			var node := Glows.bolt(_side_color(b.side), 0.3)
			add_child(node)
			bolt_nodes[key] = node
			var champ: String = b.get("champion", "")
			if champ != "":
				var owner = _body_of(b.owner)
				var src: Vector3 = _socket_world(owner, "socket_projectile") if owner != null else node.position
				if not terrain_fx.bolt(b):
					_vfx_play(champ, "attack", "release", src, Vector3(b.dir.x, 0, b.dir.y), 0.0, "atk%d" % b.owner)
				for e in _effects(champ, "attack", "projectile"):
					vfx.decorate(node, e, 0.09, 0.0)
					# The bolt itself in the champion's color (14 §4.4).
					var ramp: PackedColorArray = e.ramp
					node.material_override = Glows.bolt_material(ramp[0])
				node.set_meta("vfx", champ)
			else:
				sounds.bolt(b, Vector3(b.pos.x * UNITS_TO_METERS, 1.0, b.pos.y * UNITS_TO_METERS))
		var bolt: Node3D = bolt_nodes[key]
		bolt.position = Vector3(b.pos.x * UNITS_TO_METERS, 1.0, b.pos.y * UNITS_TO_METERS)
		bolt.rotation = Vector3(0, -atan2(b.dir.y, b.dir.x), 0)
	for key in bolt_nodes.keys():
		if not seen.has(key):
			var bolt: Node3D = bolt_nodes[key]
			if bolt.has_meta("vfx"):
				_vfx_play(bolt.get_meta("vfx"), "attack", "impact", bolt.position, Vector3.ZERO, 0.0, "atkhit%d" % key)
			else:
				var hue: Color = bolt.material_override.get_shader_parameter("color")
				Glows.flash(self, bolt.position, hue, hue.lightened(0.75), 0.6)
			bolt.queue_free()
			bolt_nodes.erase(key)


func _unit_world_pos(id: int):
	if id == client.own_unit_id():
		return own_body.position if own_body != null else null
	if remote_bodies.has(id):
		return remote_bodies[id].position
	return null


const PING_COLORS := {
	"alert": Color(1.0, 0.85, 0.3), "danger": Color(1.0, 0.3, 0.25), "on_my_way": Color(0.4, 0.75, 1.0),
	"assist": Color(1.0, 0.62, 0.2), "missing": Color(1.0, 0.85, 0.3), "attack": Color(1.0, 0.42, 0.3),
	"defend": Color(0.45, 0.7, 1.0), "group": Color(0.35, 0.95, 0.8),
}
const PING_SHORT := {
	"alert": "!", "danger": "DANGER", "on_my_way": "ON MY WAY", "assist": "ASSIST", "missing": "?",
	"attack": "ATTACK", "defend": "DEFEND", "group": "GROUP",
}
## The wheel, clockwise from the top.
const PING_WHEEL := ["group", "on_my_way", "assist", "attack", "danger", "missing", "defend", "alert"]
const PING_LIFE := 3.5


## The wheel's choice for a drag from `start` to `pos` (none for a click).
func _ping_choice(start: Vector2, pos: Vector2) -> String:
	var d := pos - start
	if d.length() < 24.0:
		return ""
	var i := int(round(fposmod(d.angle() + PI / 2.0, TAU) / (TAU / 8.0))) % 8
	return PING_WHEEL[i]


## Alt released: ping what the gesture chose.
func _finish_ping(pos: Vector2) -> void:
	var g := _ping_gesture
	_ping_gesture = {}
	var kind := _ping_choice(g.start, pos)
	var id := _pick_unit(g.at)
	var unit := id >= 0 and id != client.own_unit_id() and remote_info.has(id)
	var target := -1
	if kind == "":
		if unit:
			target = id
			kind = "assist" if remote_info[id].ally else "attack"
		else:
			kind = "alert"
	elif unit and kind in ["attack", "defend", "assist"]:
		target = id
	client.ping(kind, g.at, target)


## A ping arrived: on the ground and the minimap for a few seconds, in the feed.
func _add_ping(n: Dictionary) -> void:
	pings.append({"kind": n.ping, "at": n.at, "target": n.target, "age": 0.0})
	if pings.size() > 8:
		pings.pop_front()
	var who := _name_of(n.from) if n.from >= 0 else "Someone"
	var text: String = n.text
	if n.target >= 0 and remote_info.has(n.target) and n.ping in ["attack", "defend", "assist"]:
		text += " " + _name_of(n.target)
	notices.append({"text": "%s: %s" % [who, text], "age": 0.0})


## Pings on the ground: a ring that pulses then fades, the call above it; and the wheel while
## Alt is held.
func _draw_pings(font: Font) -> void:
	var k := _hud_k()
	var bold := _bold_font()
	var labels: Array[Vector2] = []
	# Newest first: answers to one call land on one spot and share its label.
	for j in range(pings.size() - 1, -1, -1):
		var p: Dictionary = pings[j]
		var at: Vector2 = p.at
		if p.target >= 0 and remote_info.has(p.target):
			at = remote_info[p.target].pos
		var s = _screen(_to_world(at))
		if s == null:
			continue
		var c: Color = PING_COLORS.get(p.kind, Color.WHITE)
		var fade := clampf((PING_LIFE - p.age) / 0.6, 0.0, 1.0)
		var pulse := fmod(p.age, 1.0)
		overlay.draw_arc(s, (14.0 + 34.0 * pulse) * k, 0.0, TAU, 40, Color(c, (1.0 - pulse) * fade), 3.0 * k)
		overlay.draw_arc(s, 12.0 * k, 0.0, TAU, 32, Color(c, fade), 4.0 * k)
		overlay.draw_circle(s, 5.0 * k, Color(c, fade))
		var label: String = PING_SHORT.get(p.kind, "!")
		var fs := roundi(15.0 * k)
		var top: Vector2 = s - Vector2(0, 26.0 * k)
		if labels.any(func(q: Vector2): return q.distance_to(top) < 40.0 * k):
			continue
		labels.append(top)
		overlay.draw_string_outline(bold, top - Vector2(80, 0), label, HORIZONTAL_ALIGNMENT_CENTER, 160, fs, maxi(3, fs / 4), Color(0, 0, 0, 0.85 * fade))
		overlay.draw_string(bold, top - Vector2(80, 0), label, HORIZONTAL_ALIGNMENT_CENTER, 160, fs, Color(c, fade))
	if _ping_gesture.is_empty():
		return
	var center: Vector2 = _ping_gesture.start
	var chosen := _ping_choice(center, overlay.get_local_mouse_position())
	overlay.draw_circle(center, 96.0 * k, Color(0.03, 0.04, 0.06, 0.55))
	overlay.draw_arc(center, 96.0 * k, 0.0, TAU, 48, Color(Hud.GOLD, 0.6), 1.5 * k)
	for i in PING_WHEEL.size():
		var kind: String = PING_WHEEL[i]
		var dir := Vector2.from_angle(-PI / 2.0 + TAU * i / 8.0)
		var pos := center + dir * 64.0 * k
		var c: Color = PING_COLORS[kind]
		var on := kind == chosen
		overlay.draw_circle(pos, (17.0 if on else 13.0) * k, Color(c, 0.95 if on else 0.6))
		var fs := roundi((13.0 if on else 11.0) * k)
		var text: String = PING_SHORT[kind]
		overlay.draw_string_outline(bold, pos + Vector2(-60, -20.0 * k), text, HORIZONTAL_ALIGNMENT_CENTER, 120, fs, 3, Color(0, 0, 0, 0.9))
		overlay.draw_string(bold, pos + Vector2(-60, -20.0 * k), text, HORIZONTAL_ALIGNMENT_CENTER, 120, fs, Color.WHITE if on else Color(1, 1, 1, 0.8))
	overlay.draw_circle(center, 4.0 * k, Color.WHITE)
	var hint := "release to ping" if chosen != "" else "drag to choose · release here: smart ping"
	overlay.draw_string(font, center + Vector2(-120, 118.0 * k), hint, HORIZONTAL_ALIGNMENT_CENTER, 240, roundi(12.0 * k), Hud.DIM)


func _name_of(id: int) -> String:
	if id == client.own_unit_id():
		return "You"
	if remote_info.has(id):
		var c: String = remote_info[id].champion
		if c != "":
			return c
		return "Minion" if remote_info[id].minion else "Turret"
	# Out of our sight, or gone already: the scoreboard knows the champions.
	for r in client.scoreboard():
		if r.unit == id:
			return r.champion
	return "Something unseen"


## Confirmed damage only (03a §7): numbers float up from the unit that took it. Only what
## concerns us shows (what we deal, take and heal; a spectator, the champion they follow), so
## a teamfight isn't buried in minions' numbers. Colored by damage type like the tooltips,
## bigger for bigger hits; damage we take is red.
func _update_combat_text(delta: float) -> void:
	var me := client.own_unit_id() if not client.is_spectator() else spectate_target
	for c in client.take_combat_text():
		sounds.combat(c, me)
		if not c.heal:
			_flash(c.target)
			terrain_fx.hit(c)
			kit_fx.hit(c)
		if c.source != me and c.target != me and demo_of == null:
			continue
		var p = _unit_world_pos(c.target)
		if p == null:
			continue
		var total: float = c.amount + c.absorbed
		var aside := 0.0
		if MatchClock.ms() < int((_body_of(int(c.target)) as Node3D).get_meta("belled", 0) if _body_of(int(c.target)) != null else 0):
			aside = 1.3     # (Rook's bell hangs over them: the number goes beside it)
		if total < 0.5:
			continue
		var color: Color = {"physical": Color(1.0, 0.62, 0.24), "magic": Color(0.45, 0.68, 1.0), "true": Color(1, 1, 1)}.get(c.kind, Color(1.0, 0.62, 0.24))
		var text := "%d" % roundi(total)
		var crit: bool = c.get("crit", false)
		if c.heal:
			color = Color(0.42, 0.95, 0.5)
			text = "+" + text
		elif c.target == me:
			color = Color(1.0, 0.3, 0.28)
			text = "-" + text
		elif crit:
			# A critical strike (18 §3.1): hotter, bigger, with a mark.
			color = Color(1.0, 0.78, 0.2)
		if crit and not c.heal:
			text += "!"
		var size := clampf(19.0 + total / 28.0, 19.0, 34.0) * (1.3 if crit else 1.0)
		floaters.append({ "pos": p, "text": text, "color": color, "age": 0.0, "size": size, "drift": randf_range(-0.6, 0.6) * (1.0 if aside == 0.0 else 0.3), "aside": aside, "life": 1.0 })
	for n in client.take_notices():
		sounds.notice(n, me)
		if kit_fx.notice(n) or terrain_fx.notice(n) or tie_fx.notice(n):
			continue
		var text := ""
		if n.kind == "died":
			if not remote_info.has(n.unit) and n.unit != client.own_unit_id():
				continue
			var victim := _name_of(n.unit)
			if remote_info.has(n.unit) and remote_info[n.unit].minion:
				continue
			text = "%s killed %s" % [_name_of(n.killer), "you" if victim == "You" else victim]
		elif n.kind == "reward":
			if n.gold >= 1.0 and own_body != null:
				floaters.append({ "pos": own_body.position + Vector3(0.6, 0, 0), "text": "+%dg" % roundi(n.gold), "color": Color(1.0, 0.85, 0.3), "age": 0.0 })
			continue
		elif n.kind == "horde_won":
			match_banner = "VICTORY"
			match_banner_subtitle = "20 waves cleared! Endless survival begins."
			match_banner_age = 0.0
			continue
		elif n.kind == "match_ended":
			if shopkeepers != null:
				shopkeepers.match_ended(n.won)
			match_banner = "VICTORY" if n.won else "DEFEAT"
			if client.is_spectator():
				match_banner = "BLUE WINS" if n.won else "RED WINS"
			match_banner_subtitle = "A new match starts shortly"
			if not horde_status.is_empty():
				if horde_status.get("won", false):
					match_banner = "SURVIVAL ENDED"
					match_banner_subtitle = "Victory secured · %d waves cleared. A new match starts shortly." % horde_status.get("cleared", 0)
				else:
					match_banner_subtitle = "Base destroyed on wave %d. A new match starts shortly." % horde_status.get("wave", 0)
			if Solo.active():
				match_banner_subtitle = match_banner_subtitle.replace("A new match starts shortly", "The result in a moment")
				var won: bool = n.won or horde_status.get("won", false)
				_keep_last_match(won)
			match_banner_age = 0.0
			continue
		elif n.kind == "blinked":
			_blink_marks(_to_world(n.from), _to_world(n.to))
			continue
		elif n.kind == "ping":
			_add_ping(n)
			continue
		elif n.unit == client.own_unit_id():
			text = "You respawned"
		if text != "":
			notices.append({ "text": text, "age": 0.0 })
	for f in floaters:
		f.age += delta
	floaters = floaters.filter(func(f): return f.age < f.get("life", 0.9))
	match_banner_age += delta
	if match_banner != "" and match_banner_age > 10.0:
		match_banner = ""
	for n in notices:
		n.age += delta
	notices = notices.filter(func(n): return n.age < 4.0)
	for p in pings:
		p.age += delta
	pings = pings.filter(func(p): return p.age < PING_LIFE)


## Click indicator: a ring that collapses over ~0.1 s (familiar feel, R01 §6).
func _update_click_marker(delta: float) -> void:
	if not click_marker.visible:
		return
	click_marker_age += delta
	var t := clampf(click_marker_age / 0.12, 0.0, 1.0)
	var s := lerpf(1.0, 0.25, t)
	click_marker.scale = Vector3(s, 1.0, s)
	if t >= 1.0:
		click_marker.visible = false


func _screen(p: Vector3):
	if camera.is_position_behind(p):
		return null
	return camera.unproject_position(p)


## Health bars, damage numbers, the ability bar and the kill feed (2D, over the 3D view).
## Bar sizes follow the familiarity targets of R01 §6.
func _draw_overlay() -> void:
	if loading_panel != null and loading_panel.modulate.a > 0.5:
		return  # the loading screen covers the match until it fades
	_draw_screen_edges()
	var font := ThemeDB.fallback_font
	if client.phase() == "playing" and client.is_spectator() and demo_of == null:
		var who: String = remote_info[spectate_target].champion if remote_info.has(spectate_target) else "the map"
		overlay.draw_string(font, Vector2(0, overlay.size.y - 40), "Spectating %s   —   N: next champion   ·   Tab: match breakdown" % who, HORIZONTAL_ALIGNMENT_CENTER, overlay.size.x, 22, Color.WHITE)
	if own_body != null and own_body.visible:
		var hp: float = own_status.get("health", 0.0)
		var mx: float = own_status.get("max_health", 1.0)
		var own_up: float = own_body.get_meta("lift", 0.0)  # flying, or up on a wall
		_draw_bar(own_body.position + Vector3(0, 1.25 + own_up, 0), Vector2(110, 12), hp, mx, own_status.get("shield", 0.0), Color(0.3, 0.82, 0.32), "own", own_status.get("level", 0), 100.0)
		_draw_unit_label(font, own_body.position + Vector3(0, 1.25 + own_up, 0), Vector2(110, 12), "", true, own_status)
		_draw_augment_pips(font, own_body.position + Vector3(0, 1.25 + own_up, 0), own_status.get("augments", []))
	for id in remote_info:
		var u: Dictionary = remote_info[id]
		if u.kind == "relic" or not remote_bodies.has(id) or u.get("riding", false) or u.get("summon", "") in KitUnits.LYING:
			continue
		var champ: bool = u.champion != ""
		var structure: bool = u.kind in ["turret", "gatehouse", "base"]
		var color := Color(0.3, 0.7, 0.95) if u.ally else Color(0.9, 0.25, 0.2)
		var size := Vector2(110, 12) if champ else (Vector2(150, 10) if structure else Vector2(62, 6))
		var small: bool = u.get("summon", "") in KitUnits.SMALL
		var lift: float = 1.25 + float(remote_bodies[id].get_meta("lift", 0.0)) if champ else (2.6 if structure else (1.75 if small else 0.6))
		if u.kind == "ward":
			size = Vector2(36, 5)
			lift = 1.4
		if u.get("neutral", false):
			color = NEUTRAL_COLOR
			size = Vector2(110, 9) if u.get("big", false) else Vector2(62, 6)
			lift = float(u.radius) * UNITS_TO_METERS * 1.9 + 0.3
		if u.get("boss", false):
			size = Vector2(160, 12)
			lift = float(u.radius) * UNITS_TO_METERS * 1.9 + 0.3
		if remote_bodies[id].has_meta("prop"):
			lift = {"turret": 7.0, "gatehouse": 5.4, "base": 6.2}.get(u.kind, 3.0)
		_draw_bar(remote_bodies[id].position + Vector3(0, lift, 0), size, u.health, u.max_health, u.shield, color, id, u.level if champ else 0, 100.0 if champ else 0.0)
		if u.get("plates", 0) > 0:
			_draw_plates(remote_bodies[id].position + Vector3(0, lift, 0), size, u.plates)
		if champ:
			_draw_augment_pips(font, remote_bodies[id].position + Vector3(0, lift, 0), u.get("augments", []))
			_draw_unit_label(font, remote_bodies[id].position + Vector3(0, lift, 0), size, KitUnits.title(u), u.ally, u)
		elif u.get("boss", false):
			_draw_unit_label(font, remote_bodies[id].position + Vector3(0, lift, 0), size, u.get("monster_name", "Boss"), false, u)
	var k := _hud_k()
	for f in floaters:
		# Pops in large, settles, rises along a slight arc to one side, fades.
		var life: float = f.get("life", 0.9)
		var t: float = f.age / life
		var rise := 1.6 + 1.1 * (1.0 - pow(1.0 - t, 2.0))
		var s = _screen(f.pos + Vector3(f.get("aside", 0.0) + f.get("drift", 0.0) * t, rise, 0))
		if s == null:
			continue
		var c: Color = f.color
		c.a = clampf((1.0 - t) * 3.0, 0.0, 1.0)
		var pop := 1.0 + 0.45 * clampf(1.0 - f.age / 0.12, 0.0, 1.0)
		var fs := roundi(f.get("size", 20.0) * pop * k)
		var bold := _bold_font()
		overlay.draw_string_outline(bold, s + Vector2(-80, 0), f.text, HORIZONTAL_ALIGNMENT_CENTER, 160, fs, maxi(4, fs / 5), Color(0, 0, 0, 0.85 * c.a))
		overlay.draw_string(bold, s + Vector2(-80, 0), f.text, HORIZONTAL_ALIGNMENT_CENTER, 160, fs, c)
	terrain_fx.kedge.marks(overlay, k)       # over the damage numbers: nothing hides an anchor
	bar_rects.clear()
	if demo_of != null:
		return
	_draw_pings(font)
	_draw_ability_bar(font)
	_draw_top_right(font)
	if _chips.size() > remote_info.size() + 32:
		for key in _chips.keys():
			if key is int and not remote_info.has(key):
				_chips.erase(key)


## Over a champion's bar: its name (enemies and allies; not our own), and an icon for each
## status it's under (stasis, stunned, rooted, slowed, Wounds, burning) to the bar's right, the
## icons the tooltips use.
func _draw_unit_label(font: Font, world: Vector3, size: Vector2, name: String, ally: bool, u: Dictionary) -> void:
	var s = _screen(world)
	if s == null:
		return
	var k := _hud_k()
	var w := size * k
	if name != "" and u.get("augments", []).is_empty():
		var c := Color(0.75, 0.88, 1.0) if ally else Color(1.0, 0.72, 0.66)
		Hud.text(overlay, font, s + Vector2(-w.x / 2.0, -w.y - 4.0 * k), name, roundi(13.0 * k), c, HORIZONTAL_ALIGNMENT_CENTER, w.x)
	var x: float = s.x + w.x / 2.0 + 4.0 * k
	var ic := 16.0 * k
	var encased: bool = u.get("encased", false)
	for status in ["encased", "stunned", "rooted", "slowed", "wounded", "burning"]:
		# Stasis holds a champion still too: show only the stasis.
		if u.get(status, false) and not (encased and status == "stunned"):
			var kind: String = {"encased": "stasis", "stunned": "stun", "rooted": "root", "slowed": "slow", "wounded": "wounds", "burning": "burn"}[status]
			overlay.draw_texture_rect(AbilityTooltip.icon(kind), Rect2(Vector2(x, s.y - w.y - (ic - w.y) / 2.0), Vector2(ic, ic)), false)
			x += ic + 2.0 * k


## Augment indicators (06 §3: no invisible power): one tier-colored diamond per held augment,
## marked with its initial, in a row above a champion's health bar.
func _draw_augment_pips(font: Font, world: Vector3, held: Array) -> void:
	if held.is_empty():
		return
	var s = _screen(world)
	if s == null or not Rect2(Vector2.ZERO, overlay.size).grow(100.0).has_point(s):
		return  # (far off the screen a diamond is too small for its coordinates to draw)
	var step := 18.0
	var x0: float = s.x - step * (held.size() - 1) / 2.0
	for i in held.size():
		var a: Dictionary = held[i]
		var c := Vector2(x0 + step * i, s.y - 20)
		var r := 8.0
		var pts := PackedVector2Array([c + Vector2(0, -r), c + Vector2(r, 0), c + Vector2(0, r), c + Vector2(-r, 0)])
		overlay.draw_colored_polygon(pts, _tier_color(a.get("tier", "")).darkened(0.35))
		pts.append(pts[0])
		overlay.draw_polyline(pts, _tier_color(a.get("tier", "")), 1.5)
		var initial: String = String(a.get("name", "?")).left(1)
		overlay.draw_string(font, c + Vector2(-6, 4), initial, HORIZONTAL_ALIGNMENT_CENTER, 12, 10, Color.WHITE)


var bar_rects: Array[Rect2] = []         # where this frame's champions' bars are (kedge_fx.gd's marks go above them)


## A health bar over a unit: a dark frame, health with a lighter top, shield in white, recent
## damage as a draining pale chip, ticks every 100 health for champions, and a level box.
func _draw_bar(world: Vector3, size: Vector2, hp: float, max_hp: float, shield: float, color: Color, id = null, level := 0, tick := 0.0) -> void:
	var s = _screen(world)
	if s == null or max_hp <= 0.0:
		return
	var k := _hud_k()
	size *= k
	var origin: Vector2 = s - Vector2(size.x / 2.0, size.y)
	var chip := _chip_of(id, hp, max_hp) if id != null else hp
	if tick > 0.0:
		bar_rects.append(Rect2(origin - Vector2(size.y + 9.0 * k, 0), size + Vector2(size.y + 9.0 * k, 0)))   # with its level
	Hud.bar(overlay, Rect2(origin, size), hp, max_hp, color, shield, Color(0.95, 0.95, 0.95), tick, chip)
	if level > 0:
		var lb := Rect2(origin - Vector2(size.y + 9.0 * k, 3.0 * k), Vector2(size.y + 7.0 * k, size.y + 6.0 * k))
		overlay.draw_rect(lb, Color(0.04, 0.05, 0.07, 0.95))
		overlay.draw_rect(lb, Hud.GOLD_DIM, false, 1.0)
		overlay.draw_string(ThemeDB.fallback_font, lb.position + Vector2(0, lb.size.y - 4.0 * k), "%d" % level, HORIZONTAL_ALIGNMENT_CENTER, lb.size.x, roundi(12.0 * k), Color.WHITE)


## ---- The screen's edges -------------------------------------------------------------------
## Hidden from the enemy (in our veil, or in brush no enemy we see stands in), the screen darkens
## a little toward its edges, as the reference game does for stealth; it clears when an enemy
## walks into the brush. Hurt, the edges flash red (more for a bigger hit), stay redder the
## lower our health, and throb like a heartbeat when we're nearly dead (`settings.hurt_edges`).

var _own_veiled := false
var _stealth_shade := 0.0                 # 0..1, eased toward hidden or not
var _hurt_flash := 0.0                    # 0..1, a hit's flash, fading
var _hurt_last_health := -1.0
var _edges_ms := 0
var _edge_texture: GradientTexture2D


func _draw_screen_edges() -> void:
	var now := MatchClock.ms()
	var dt := clampf((now - _edges_ms) / 1000.0, 0.0, 0.1)
	_edges_ms = now
	var playing: bool = client.phase() == "playing" and not client.is_spectator() and not own_status.is_empty()
	var alive: bool = playing and not own_status.get("dead", false)
	# Stealth.
	var hidden: bool = alive and (_own_veiled or own_status.get("in_brush", false))
	_stealth_shade = move_toward(_stealth_shade, 1.0 if hidden else 0.0, dt * (4.0 if hidden else 6.0))
	if _stealth_shade > 0.0:
		overlay.draw_rect(Rect2(Vector2.ZERO, overlay.size), Color(0.05, 0.03, 0.1, 0.16 * _stealth_shade))
		_draw_edge(Color(0.06, 0.03, 0.14, 0.6 * _stealth_shade))
	# Unseen by our own doing: the edge glows violet, and flares once when it's over (25 §3.6).
	kit_fx.draw_edges(_own_veiled and alive, dt)
	# Hurt.
	var hp: float = own_status.get("health", 0.0)
	var mx: float = maxf(own_status.get("max_health", 1.0), 1.0)
	if not alive:
		_hurt_last_health = -1.0
		_hurt_flash = 0.0
		return
	if _hurt_last_health >= 0.0 and hp < _hurt_last_health - 0.5:
		# A hit: a flash by its share of our health, never too faint to notice.
		_hurt_flash = minf(1.0, maxf(_hurt_flash, 0.35 + 3.0 * (_hurt_last_health - hp) / mx))
	_hurt_last_health = hp
	_hurt_flash = move_toward(_hurt_flash, 0.0, dt * 1.8)
	if not settings.hurt_edges:
		return
	var frac := hp / mx
	var low := clampf((0.45 - frac) / 0.45, 0.0, 1.0)  # from under 45 % health, deepening
	var a := 0.4 * low * low + 0.45 * _hurt_flash
	if frac < 0.2:
		# Nearly dead: a heartbeat, two beats a second and a rest.
		var beat := fmod(now / 1000.0, 0.9) / 0.9
		var throb := maxf(exp(-pow((beat - 0.1) / 0.06, 2.0)), 0.7 * exp(-pow((beat - 0.32) / 0.06, 2.0)))
		a += 0.35 * throb * (1.0 - frac / 0.2 * 0.5)
	if a > 0.005:
		_draw_edge(Color(0.75, 0.04, 0.03, minf(a, 0.9)))


## A soft band around the screen's edges in `color` (its alpha at the very edge).
func _draw_edge(color: Color) -> void:
	if _edge_texture == null:
		var g := Gradient.new()
		g.offsets = PackedFloat32Array([0.0, 0.55, 0.85, 1.0])
		g.colors = PackedColorArray([Color(1, 1, 1, 0), Color(1, 1, 1, 0.08), Color(1, 1, 1, 0.55), Color(1, 1, 1, 1)])
		_edge_texture = GradientTexture2D.new()
		_edge_texture.gradient = g
		_edge_texture.fill = GradientTexture2D.FILL_RADIAL
		_edge_texture.fill_from = Vector2(0.5, 0.5)
		_edge_texture.fill_to = Vector2(1.08, 0.5)
		_edge_texture.width = 256
		_edge_texture.height = 256
	overlay.draw_texture_rect(_edge_texture, Rect2(Vector2.ZERO, overlay.size), false, color)


## A plated turret's plates (01 §3): a gold pip under its bar for each one left, a dim one for
## each broken, and a notch on the bar where each next plate breaks.
func _draw_plates(world: Vector3, size: Vector2, plates: int) -> void:
	var s = _screen(world)
	if s == null:
		return
	var k := _hud_k()
	size *= k
	var origin: Vector2 = s - Vector2(size.x / 2.0, size.y)
	for i in range(1, 5):
		var x := origin.x + size.x * i / 5.0
		overlay.draw_line(Vector2(x, origin.y), Vector2(x, origin.y + size.y), Color(0.05, 0.05, 0.07, 0.9), maxf(1.0, k))
	var pip := Vector2(size.x / 5.0 - 3.0 * k, 4.0 * k)
	for i in 5:
		var r := Rect2(Vector2(origin.x + size.x * i / 5.0 + 1.5 * k, origin.y + size.y + 2.0 * k), pip)
		overlay.draw_rect(r, Hud.GOLD if i < plates else Color(0.2, 0.18, 0.12, 0.8))


func _draw_ability_bar(font: Font) -> void:
	_bar_rect = Rect2()
	_ability_boxes.clear()
	_level_buttons.clear()
	if not own_status.is_empty() and own_status.has("cooldowns"):
		_draw_bottom_hud(font)
	_draw_hud_messages(font)


## The bottom panel (05 §6): stats, the portrait with level and XP, the abilities with their
## cooldowns, ranks and level-up buttons, health, then items and gold. Centered, shifted left of
## the minimap when they'd meet; scaled with the window (`_hud_k`, `_apply_hud_scale`).
func _draw_bottom_hud(font: Font) -> void:
	var k := _hud_k()
	var bold := _bold_font()
	var ranked: bool = own_status.get("ranked", false)
	var cds: Array = own_status.cooldowns
	var mouse := overlay.get_local_mouse_position()
	var A := 66.0 * k                     # ability icon
	var S := 50.0 * k                     # spell icon
	var G := 7.0 * k                      # gap
	var I := Vector2(43.0, 43.0) * k      # item box
	var pad := 12.0 * k
	var stats_w := 156.0 * k if ranked else 0.0
	var port := 100.0 * k
	var abil_w := 4.0 * A + 3.0 * G + 14.0 * k + 2.0 * S + G
	var items_w := 3.0 * I.x + 2.0 * 5.0 * k if ranked else 0.0
	if ranked and own_status.get("wards", false):
		items_w += I.x + 4.0 * k  # the trinket's column
	var w := pad + (stats_w + pad if ranked else 0.0) + port + pad + abil_w + (pad + items_w if ranked else 0.0) + pad
	var h := 136.0 * k
	var limit: float = minimap.position.x - 10.0 * k if minimap != null and minimap.visible else overlay.size.x
	var x0 := minf(overlay.size.x / 2.0 - w / 2.0, limit - w)
	x0 = maxf(x0, 6.0)
	var y0 := overlay.size.y - h - 6.0 * k
	_bar_rect = Rect2(x0, y0, w, h)
	Hud.panel(overlay, _bar_rect, k)
	var x := x0 + pad

	# Stats: attack damage, ability power, armor, magic resist, attack speed, haste, move speed.
	if ranked:
		var sr := Rect2(x, y0 + pad, stats_w, h - pad * 2.0)
		Hud.panel(overlay, sr, k, Hud.INK_2, Color(0, 0, 0, 0))
		var rows := [
			["ad", "%d" % roundi(own_status.attack_damage)], ["ap", "%d" % roundi(own_status.ability_power)],
			["armor", "%d" % roundi(own_status.armor)], ["mr", "%d" % roundi(own_status.magic_resist)],
			["as", "%.2f" % own_status.attack_speed], ["haste", "%d" % roundi(own_status.ability_haste)],
			["ms", "%d" % roundi(own_status.move_speed)],
		]
		var cw := stats_w / 2.0
		var rh := (sr.size.y - 8.0 * k) / 4.0
		for i in rows.size():
			var at := sr.position + Vector2(6.0 * k + (i % 2) * cw, 4.0 * k + (i / 2) * rh)
			var ic := 16.0 * k
			overlay.draw_texture_rect(Hud.stat_icon(rows[i][0]), Rect2(at + Vector2(0, (rh - ic) / 2.0), Vector2(ic, ic)), false)
			overlay.draw_string(font, at + Vector2(ic + 5.0 * k, rh / 2.0 + 5.0 * k), rows[i][1], HORIZONTAL_ALIGNMENT_LEFT, -1, roundi(14.0 * k), Hud.TEXT)
		x += stats_w + pad

	# Portrait: the champion's color and initial, the XP ring, the level badge.
	var champ: String = own_status.champion
	var pc := Vector2(x + port / 2.0, y0 + h / 2.0 - 4.0 * k)
	var pr := port / 2.0 - 6.0 * k
	var tint: Color = CHAMPION_COLORS.get(champ, Color(0.5, 0.5, 0.55))
	overlay.draw_circle(pc, pr + 5.0 * k, Color(0, 0, 0, 0.9))
	var face: Texture2D = portraits.portrait(champ, "round")
	if face != null:
		overlay.draw_texture_rect(face, Rect2(pc - Vector2(pr, pr), Vector2(pr, pr) * 2.0), false)
	else:
		overlay.draw_circle(pc, pr, tint.darkened(0.35))
		overlay.draw_circle(pc + Vector2(-pr * 0.25, -pr * 0.3), pr * 0.62, tint.lightened(0.05))
		Hud.text(overlay, bold, pc + Vector2(-pr, pr * 0.36), champ.left(1), roundi(pr * 1.05), Color(1, 1, 1, 0.92), HORIZONTAL_ALIGNMENT_CENTER, pr * 2.0)
	overlay.draw_arc(pc, pr + 2.5 * k, 0.0, TAU, 64, Hud.GOLD_DIM, 3.5 * k, true)
	if ranked:
		var xp_frac := float(own_status.xp) / maxf(float(own_status.xp_next), 1.0)
		if xp_frac > 0.0:
			overlay.draw_arc(pc, pr + 2.5 * k, -PI / 2.0, -PI / 2.0 + TAU * clampf(xp_frac, 0.0, 1.0), 64, Color(0.68, 0.5, 1.0), 3.5 * k, true)
		var lc := pc + Vector2(0, pr + 2.0 * k)
		overlay.draw_circle(lc, 13.0 * k, Color(0.05, 0.06, 0.08))
		overlay.draw_arc(lc, 13.0 * k, 0.0, TAU, 32, Hud.GOLD, 1.5 * k, true)
		Hud.text(overlay, bold, lc + Vector2(-13.0 * k, 5.5 * k), "%d" % own_status.level, roundi(15.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, 26.0 * k)
	x += port + pad

	# Abilities: Q W E R, then the D and F spells a little smaller.
	_refresh_ability_kinds()
	var names: Array = own_status.abilities
	var top := y0 + 22.0 * k
	for slot in 6:
		var size := A if slot < 4 else S
		var bx := x + slot * (A + G) if slot < 4 else x + 4.0 * A + 3.0 * G + 14.0 * k + (slot - 4) * (S + G)
		var box := Rect2(bx, top + (A - size), size, size)
		_ability_boxes.append(box)
		# (While it can be cast again, that matters and the cooldown doesn't.)
		var cd: float = cds[slot] if KitHud.stage(own_status, slot) == 0 else 0.0
		if cd <= 0.0:
			_cd_total[slot] = 0.0
		elif cd > _cd_total[slot]:
			_cd_total[slot] = cd
		var rank: int = own_status.ranks[slot] if slot < 4 and ranked else 1
		var kind: String = _ability_kinds.get(slot, "line")
		overlay.draw_rect(box.grow(2.0 * k), Color(0, 0, 0, 0.9))
		overlay.draw_texture_rect(Hud.ability_icon(KitHud.icon_key(own_status, slot, kind), tint if slot < 4 else Color(0.36, 0.42, 0.5)), box, false, Color(1, 1, 1) if rank > 0 else Color(0.4, 0.4, 0.42))
		if rank == 0:
			overlay.draw_rect(box, Color(0, 0, 0, 0.5))
		elif cd > 0.0:
			Hud.cooldown_sweep(overlay, box, cd / maxf(_cd_total[slot], 0.01))
			var label := "%.1f" % cd if cd < 1.0 else "%d" % ceili(cd)
			Hud.text(overlay, bold, box.position + Vector2(0, size / 2.0 + 8.0 * k), label, roundi(22.0 * k if slot < 4 else 18.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, size)
		var hot := box.has_point(mouse)
		var rim := Hud.GOLD if cd <= 0.0 and rank > 0 else Hud.GOLD_DIM
		if hot:
			rim = Color(1.0, 0.92, 0.65)
		overlay.draw_rect(box, rim, false, 1.5 * k)
		# The key, in a little tab at the bottom-left corner.
		var key: String = settings.primary_binding(SLOT_ACTIONS[slot])
		var kf := roundi(11.0 * k)
		var kw := font.get_string_size(key, HORIZONTAL_ALIGNMENT_LEFT, -1, kf).x + 8.0 * k
		var kr := Rect2(box.position + Vector2(0, size - 15.0 * k), Vector2(kw, 15.0 * k))
		overlay.draw_rect(kr, Color(0.03, 0.04, 0.05, 0.92))
		overlay.draw_string(font, kr.position + Vector2(4.0 * k, 11.5 * k), key, HORIZONTAL_ALIGNMENT_LEFT, -1, kf, Hud.TEXT)
		if slot < 4 and ranked:
			# Rank pips under the icon; a level-up tab above it while a point can go here.
			var pips := 3 if slot == 3 else 5
			var pw := (size - (pips - 1) * 3.0 * k) / pips
			for i in pips:
				var c := Color(1.0, 0.82, 0.35) if i < rank else Color(0.2, 0.22, 0.26)
				overlay.draw_rect(Rect2(box.position.x + i * (pw + 3.0 * k), box.end.y + 4.0 * k, pw, 4.0 * k), c)
			if own_status.can_rank[slot]:
				var btn := Rect2(box.position.x + size / 2.0 - 15.0 * k, y0 - 9.0 * k, 30.0 * k, 22.0 * k)
				_level_buttons[slot] = btn
				var on := btn.has_point(mouse)
				var tri := PackedVector2Array([btn.position + Vector2(btn.size.x / 2.0, 3.0 * k), Vector2(btn.end.x - 4.0 * k, btn.end.y - 4.0 * k), Vector2(btn.position.x + 4.0 * k, btn.end.y - 4.0 * k)])
				Hud.panel(overlay, btn, k, Color(0.3, 0.22, 0.05, 0.95) if not on else Color(0.5, 0.38, 0.1, 0.98), Hud.GOLD)
				var pulse := 0.75 + 0.25 * sin(MatchClock.ms() / 180.0)
				overlay.draw_colored_polygon(tri, Color(1.0, 0.86, 0.4, pulse))
		kit_hud.box(overlay, own_status, slot, box, k)
		if slot == 5 and names[5] != "Barrier" and names[5] != "":
			# An augment's spell in F's place: a gold corner mark.
			overlay.draw_colored_polygon(PackedVector2Array([box.position + Vector2(size - 12.0 * k, 0), box.position + Vector2(size, 0), box.position + Vector2(size, 12.0 * k)]), Hud.GOLD)

	# Over the bar, one above the other: a recall, what the kit has running, then the hint line.
	_hud_top = y0 - 14.0 * k
	var recall: float = own_status.get("recall", 0.0)
	if recall > 0.0:
		_hud_top -= 26.0 * k
	var room: float = shop.strip_rect.position.x - 8.0 * k if shop.strip_rect.has_area() else _bar_rect.end.x
	_hud_top = kit_hud.pills(overlay, font, own_status, Vector2(x, _hud_top), k, room)

	# Health across the abilities' width, numbers on it.
	var hp: float = own_status.health
	var mx: float = own_status.max_health
	var shield: float = own_status.shield
	var hb := Rect2(x, top + A + 16.0 * k, abil_w, 19.0 * k)
	Hud.bar(overlay, hb, hp, mx, Color(0.22, 0.72, 0.28), shield, Color(0.92, 0.94, 0.97), 100.0, _chip_of("own", hp, mx))
	var hp_text := "%d / %d" % [roundi(hp), roundi(mx)]
	if shield > 0.0:
		hp_text += "  +%d" % roundi(shield)
	var potion: float = own_status.get("potion", 0.0)
	if potion > 0.0:
		# A potion working: its icon and the seconds left, at the bar's left end.
		var pi := hb.size.y + 4.0 * k
		var pot: Dictionary = _catalog.get(27, {})
		if not pot.is_empty():
			overlay.draw_texture_rect(ItemIcons.icon(pot), Rect2(hb.position + Vector2(2.0 * k, -2.0 * k), Vector2(pi, pi)), false)
		Hud.text(overlay, font, hb.position + Vector2(pi + 6.0 * k, hb.size.y / 2.0 + 5.0 * k), "%d s" % ceili(potion), roundi(12.0 * k), Color(0.6, 1.0, 0.65))
	Hud.text(overlay, bold, hb.position + Vector2(0, hb.size.y / 2.0 + 5.0 * k), hp_text, roundi(14.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, hb.size.x)
	# The resource (01 §9): a thin bar under the health, in its color (health costs have none).
	var rkind: String = own_status.get("resource_kind", "")
	if rkind != "" and rkind != "health":
		var rcolor: Color = {"mana": Color(0.3, 0.55, 1.0), "energy": Color(1.0, 0.86, 0.3), "rage": Color(0.92, 0.25, 0.2)}[rkind]
		var rb := Rect2(hb.position.x, hb.end.y + 2.0 * k, hb.size.x, 7.0 * k)
		Hud.bar(overlay, rb, own_status.get("resource", 0.0), maxf(own_status.get("resource_max", 1.0), 1.0), rcolor, 0.0, Color.WHITE, 0.0, 0.0)
	if recall > 0.0:
		# Recalling: a channel bar above the panel, filling as home gets closer.
		var total: float = own_status.get("recall_total", 8.0)
		var rb := Rect2(x + 3.0 * k, y0 - 36.0 * k, minf(260.0 * k, room - x - 6.0 * k), 16.0 * k)
		Hud.panel(overlay, rb.grow(3.0 * k), k, Color(0.04, 0.05, 0.08, 0.92), Hud.GOLD_DIM)
		overlay.draw_rect(Rect2(rb.position, Vector2(rb.size.x * clampf(1.0 - recall / total, 0.0, 1.0), rb.size.y)), Color(0.35, 0.72, 0.95))
		Hud.text(overlay, bold, rb.position + Vector2(0, rb.size.y / 2.0 + 5.0 * k), "Recall  %.1f" % recall, roundi(13.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, rb.size.x)
	x += abil_w + pad

	# Items in two rows of three, gold beneath; the held augments above.
	if ranked and own_status.has("items"):
		_draw_inventory(font, Vector2(x, y0 + pad), k)
		# Above the held augments' row, when there is one.
		shop.draw_strip(overlay, _bar_rect, 36.0 * k if not own_status.get("augments", []).is_empty() else 0.0, k, font)


## A unit's lagging health for the bar's damage chip: it holds, then drains toward the health.
func _chip_of(id, hp: float, max_hp: float) -> float:
	var c: float = _chips.get(id, hp)
	c = hp if hp >= c else maxf(hp, c - max_hp * 0.9 * _hud_dt)
	_chips[id] = c
	return c


## The bottom panel's own scale, under the window's (`_apply_hud_scale`, which grows it with
## bigger screens and the HUD scale setting): 1.0, shrinking to 0.7 in a window under 1080 lines.
func _hud_k() -> float:
	return clampf(get_window().size.y / 1080.0, 0.7, 1.0)


func _bold_font() -> Font:
	if _bold == null:
		_bold = FontVariation.new()
		_bold.base_font = ThemeDB.fallback_font
		_bold.variation_embolden = 0.7
	return _bold


## Each ability's kind (line, area, dash…) for its icon, refreshed now and then: an augment can
## replace F, and the champion can change between matches.
func _refresh_ability_kinds() -> void:
	var now := MatchClock.ms()
	if now < _ability_kinds_at:
		return
	_ability_kinds_at = now + 500
	for slot in 6:
		var info: Dictionary = client.ability_info(slot)
		var kind: String = info.get("kind", "line")
		if kind == "support":
			kind = "heal" if info.has("heal") else "shield_ally"
		_ability_kinds[slot] = kind


var _goal_now := ""                      # what the match is about, in somebody's first (hints.gd)


## Messages over the world: the hint line above the bar, the match banner, the death screen, the
## blind round's timer.
func _draw_hud_messages(font: Font) -> void:
	var k := _hud_k()
	var bold := _bold_font()
	var hint := ""
	var hint_color := Color(1.0, 0.85, 0.3)
	if attack_move_armed:
		hint = "Attack-move: left-click a point"
		hint_color = ENEMY_COLOR
	elif own_status.get("points", 0) > 0:
		var keys: Array = LEVEL_ACTIONS.map(func(a): return settings.primary_binding(a))
		var joined := " / ".join(keys)
		var mod: String = keys[0].left(keys[0].rfind("+") + 1)
		if mod != "" and keys.all(func(t): return t.begins_with(mod) and t.length() == mod.length() + 1):
			joined = mod + "/".join(keys.map(func(t): return t.right(1)))  # "Alt+Q/W/E/R"
		hint = "%d ability point%s — %s or click ▲" % [own_status.points, "" if own_status.points == 1 else "s", joined]
	elif _goal_now != "":
		hint = _goal_now
	elif own_status.get("ranked", false) and client.can_shop():
		hint = "[%s] shop" % settings.primary_binding("toggle_shop")
	if own_body != null and demo_of == null and not own_status.get("dead", false):
		var seen: bool = not camera.is_position_behind(own_body.position) and overlay.get_viewport_rect().has_point(camera.unproject_position(own_body.position))
		var told: String = hints.line(settings, seen, _hud_dt)
		if told != "" and not attack_move_armed:
			hint = told
	_goal_now = "" if own_body == null or demo_of != null or own_status.get("dead", false) or client.is_spectator() \
		else hints.horde_line(horde_status) if not horde_status.is_empty() else hints.goal(remote_info.values(), client.own_position(), match_banner == "VICTORY", _hud_dt)
	if hint != "" and _bar_rect.size.x > 0.0 and own_status.get("recall", 0.0) <= 0.0:  # (the recall bar is there)
		# Centered on the bar; beside the shop's strip when it would run into it.
		var wide := _bar_rect.size.x
		var half := font.get_string_size(hint, HORIZONTAL_ALIGNMENT_LEFT, -1, roundi(15.0 * k)).x / 2.0
		if shop.strip_rect.has_area() and _bar_rect.get_center().x + half > shop.strip_rect.position.x - 10.0 * k:
			wide = shop.strip_rect.position.x - _bar_rect.position.x
		var plate := Rect2(_bar_rect.position.x + wide / 2.0 - half - 8.0 * k, _hud_top - 19.0 * k, half * 2.0 + 16.0 * k, 21.0 * k)
		overlay.draw_rect(plate, Color(0.02, 0.03, 0.05, 0.62))  # it has to read over snow too
		Hud.text(overlay, font, Vector2(_bar_rect.position.x, _hud_top - 4.0 * k), hint, roundi(15.0 * k), hint_color, HORIZONTAL_ALIGNMENT_CENTER, wide)
	if own_status.get("dead", false):
		overlay.draw_rect(Rect2(Vector2.ZERO, overlay.size), Color(0.05, 0.06, 0.08, 0.45))
		# Just above the HUD, out of the way of the fight we're watching.
		var top: float = _bar_rect.position.y if _bar_rect.size.y > 0.0 else overlay.size.y
		var r := Rect2(overlay.size.x / 2.0 - 140.0 * k, minf(top - 50.0 * k, _hud_top - 28.0 * k) - 78.0 * k, 280.0 * k, 78.0 * k)
		if draft_panel != null and draft_panel.visible and draft_panel.get_global_rect().intersects(r):
			r.position.y = draft_panel.position.y - r.size.y - 12.0 * k
		Hud.panel(overlay, r, k)
		Hud.text(overlay, font, r.position + Vector2(0, 26.0 * k), "RESPAWNING IN", roundi(14.0 * k), Hud.DIM, HORIZONTAL_ALIGNMENT_CENTER, r.size.x)
		Hud.text(overlay, bold, r.position + Vector2(0, 64.0 * k), "%d" % ceili(own_status.respawn_in), roundi(36.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, r.size.x)
	if match_banner != "":
		var won := match_banner in ["VICTORY", "BLUE WINS"]
		var c := Color(0.5, 0.82, 1.0) if won else Color(1.0, 0.42, 0.36)
		var band := Rect2(0, overlay.size.y * 0.26, overlay.size.x, 132.0 * k)
		overlay.draw_rect(band, Color(0.02, 0.03, 0.05, 0.72))
		overlay.draw_rect(Rect2(band.position, Vector2(band.size.x, 2.0 * k)), c.darkened(0.2))
		overlay.draw_rect(Rect2(band.position + Vector2(0, band.size.y - 2.0 * k), Vector2(band.size.x, 2.0 * k)), c.darkened(0.2))
		Hud.text(overlay, bold, band.position + Vector2(0, 80.0 * k), match_banner, roundi((52.0 if match_banner == "SURVIVAL ENDED" else 72.0) * k), c, HORIZONTAL_ALIGNMENT_CENTER, overlay.size.x)
		Hud.text(overlay, font, band.position + Vector2(0, 116.0 * k), match_banner_subtitle, roundi(18.0 * k), Hud.TEXT, HORIZONTAL_ALIGNMENT_CENTER, overlay.size.x)
	_draw_horde_status(font)
	if blind_state == "playing":
		var left := maxf(blind_seconds - client.blind_elapsed(), 0.0)
		var txt := "Blind round %d / %d   %d:%02d" % [client.blind_round() + 1, client.blind_rounds(), int(left) / 60, int(left) % 60]
		overlay.draw_string(font, Vector2(16, 34), txt, HORIZONTAL_ALIGNMENT_LEFT, -1, 22, Color.WHITE)


## The top-right corner: kills and deaths, the match clock, frame rate and ping.
func _draw_horde_status(font: Font) -> void:
	if horde_status.is_empty():
		return
	var k := _hud_k()
	var h := horde_status
	var boss: bool = h.has("boss_health")
	var r := Rect2(overlay.size.x / 2.0 - 240.0 * k, 10.0 * k, 480.0 * k, (140.0 if boss else 102.0) * k)
	Hud.panel(overlay, r, k)
	var wave: int = h.get("wave", 0)
	var preparing: bool = h.get("preparing", false)
	var shown := wave + 1 if preparing else maxi(wave, 1)
	var title := "Wave %d / 20" % shown if shown <= 20 else "Endless survival · Wave %d" % shown
	if h.get("ended", false):
		title = "%d waves cleared" % h.get("cleared", 0)
	elif h.get("won", false):
		title += " · Victory secured"
	Hud.text(overlay, _bold_font(), r.position + Vector2(0, 24.0 * k), title, roundi(18.0 * k), Hud.GOLD, HORIZONTAL_ALIGNMENT_CENTER, r.size.x)
	var detail := "%d enemies left · %d incoming" % [h.get("enemies", 0), h.get("incoming", 0)]
	if preparing:
		detail = "Starts in %ds · [%s] recall · heal and shop at home" % [ceili(h.get("next_in", 0.0)), settings.primary_binding("recall")]
		if shown in [1, 6, 11, 16] and not own_status.get("offer", []).is_empty():
			detail = "Choose an augment · " + detail
		elif shown % 10 == 0:
			detail = ("Boss wave · " if shown % 20 == 0 else "Miniboss wave · ") + detail
	if h.get("ended", false):
		detail = "Base destroyed · " + ("The result in a moment" if Solo.active() else "A new match starts shortly")
	Hud.text(overlay, font, r.position + Vector2(0, 45.0 * k), detail, roundi(13.0 * k), Hud.TEXT, HORIZONTAL_ALIGNMENT_CENTER, r.size.x)
	var bar := Rect2(r.position + Vector2(12.0, 80.0) * k, Vector2(r.size.x - 24.0 * k, 12.0 * k))
	Hud.bar(overlay, bar, h.get("base_health", 0), h.get("base_max_health", 1), OWN_COLOR)
	Hud.text(overlay, _bold_font(), bar.position - Vector2(0, 9.0 * k), ("Your Base · %d / %d" if h.get("ended", false) else "Defend your Base · %d / %d") % [h.get("base_health", 0), h.get("base_max_health", 0)], roundi(17.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, bar.size.x)
	if boss:
		Hud.text(overlay, font, r.position + Vector2(0, 113.0 * k), "%s · %d / %d" % [h.get("boss_name", "Boss"), h.boss_health, h.boss_max_health], roundi(13.0 * k), Hud.TEXT, HORIZONTAL_ALIGNMENT_CENTER, r.size.x)
		Hud.bar(overlay, Rect2(r.position + Vector2(12.0, 121.0) * k, Vector2(r.size.x - 24.0 * k, 10.0 * k)), h.boss_health, h.boss_max_health, ENEMY_COLOR)


var _watched_kills := [0, 0]
var _watched_due := 0.0

func _draw_top_right(font: Font) -> void:
	if client.phase() != "playing":
		return
	var k := _hud_k()
	var bold := _bold_font()
	var stats: Dictionary = client.net_stats()
	var t := client.match_seconds()
	var r := Rect2(overlay.size.x - 250.0 * k - 10.0 * k, 10.0 * k, 250.0 * k, 34.0 * k)
	Hud.panel(overlay, r, k)
	var y := r.position.y + 23.0 * k
	var kd := "%d / %d" % [stats.kills, stats.deaths]
	if client.is_spectator():
		# Nobody's own kills: both teams'.
		_watched_due -= _hud_dt
		if _watched_due <= 0.0:
			_watched_due = 0.5
			_watched_kills = [0, 0]
			for row in client.scoreboard():
				_watched_kills[0 if row.ally else 1] += int(row.kills)
		var x := r.position.x + 12.0 * k
		for part in [[str(_watched_kills[0]), ALLY_COLOR], [":", Hud.DIM], [str(_watched_kills[1]), ENEMY_COLOR]]:
			Hud.text(overlay, bold, Vector2(x, y), part[0], roundi(15.0 * k), part[1])
			x += bold.get_string_size(part[0], HORIZONTAL_ALIGNMENT_LEFT, -1, roundi(15.0 * k)).x + 6.0 * k
	else:
		Hud.text(overlay, font, Vector2(r.position.x + 12.0 * k, y), "K/D", roundi(12.0 * k), Hud.DIM)
		Hud.text(overlay, bold, Vector2(r.position.x + 40.0 * k, y), kd, roundi(15.0 * k), Color.WHITE)
	Hud.text(overlay, bold, Vector2(r.position.x, y), "%d:%02d" % [int(t) / 60, int(t) % 60], roundi(16.0 * k), Color(1.0, 0.92, 0.7), HORIZONTAL_ALIGNMENT_CENTER, r.size.x)
	var perf := "%d fps  %d ms" % [Engine.get_frames_per_second(), roundi(stats.rtt_ms)]
	Hud.text(overlay, font, Vector2(r.position.x, y), perf, roundi(12.0 * k), Hud.DIM, HORIZONTAL_ALIGNMENT_RIGHT, r.size.x - 12.0 * k)
	# The kill feed under it, newest last, each line on its own dark strip.
	var fy := r.end.y + 8.0 * k
	for n in notices:
		var a := clampf(4.0 - n.age, 0.0, 1.0)
		var fs := roundi(14.0 * k)
		var tw := font.get_string_size(n.text, HORIZONTAL_ALIGNMENT_LEFT, -1, fs).x + 20.0 * k
		var strip := Rect2(overlay.size.x - 10.0 * k - tw, fy, tw, 24.0 * k)
		overlay.draw_rect(strip, Color(0.03, 0.04, 0.06, 0.7 * a))
		overlay.draw_rect(Rect2(strip.position, Vector2(3.0 * k, strip.size.y)), Color(Hud.GOLD, a))
		overlay.draw_string(font, strip.position + Vector2(10.0 * k, 17.0 * k), n.text, HORIZONTAL_ALIGNMENT_LEFT, -1, fs, Color(1, 1, 1, a))
		fy += 28.0 * k


## The hovered ability's tooltip (or `--hover-slot`'s, for scripted captures).
func _update_ability_tip() -> void:
	var slot := -1
	if not own_status.is_empty() and overlay.visible:
		var m := overlay.get_local_mouse_position()
		for i in _ability_boxes.size():
			if _ability_boxes[i].has_point(m):
				slot = i
		if slot < 0 and _shot_hover >= 0 and _shot_hover < mini(6, _ability_boxes.size()):
			slot = _shot_hover
	if not _inspect_hover.is_empty() and inspect_panel != null and is_instance_valid(_inspect_hover[2]):
		var data: Dictionary = _inspect_hover[1]
		var rect: Rect2 = (_inspect_hover[2] as Control).get_global_rect()
		if _inspect_hover[0] == "item":
			ability_tip.show_custom("inspect:item:%d" % data.id, func(t: RichTextLabel): _item_tooltip(t, data, 0, ""), rect, overlay.size)
		else:
			ability_tip.show_custom("inspect:aug:%s" % data.name, func(t: RichTextLabel): _augment_tooltip(t, data), rect, overlay.size)
		return
	if not _tab_hover.is_empty() and score_panel != null and score_panel.visible:
		var c: Control = _tab_hover[2]
		if is_instance_valid(c):
			var data: Dictionary = _tab_hover[1]
			var rect := c.get_global_rect()
			if _tab_hover[0] == "item":
				ability_tip.show_custom("tab:item:%d" % data.id, func(t: RichTextLabel): _item_tooltip(t, data, 0, ""), rect, overlay.size)
			else:
				ability_tip.show_custom("tab:aug:%s" % data.name, func(t: RichTextLabel): _augment_tooltip(t, data), rect, overlay.size)
			return
	if shop.visible and shop.hovered != null and not shop.hovered.item.is_empty():
		var data: Dictionary = shop.hovered.item
		ability_tip.show_custom("shop:item:%d" % data.id, func(t: RichTextLabel): _item_tooltip(t, data, 0, ""), shop.hovered.get_global_rect(), overlay.size)
		return
	if slot < 0 and not own_status.is_empty() and overlay.visible and _item_drag < 0:
		var m := overlay.get_local_mouse_position()
		for i in _item_boxes.size():
			var id: int = own_status.items[i] if i < own_status.items.size() else 0
			if (_item_boxes[i].has_point(m) or _shot_hover == 6 + i) and id != 0 and _catalog.has(id):
				var it: Dictionary = _catalog[id]
				var n: int = own_status.get("charges", [])[i] if i < own_status.get("charges", []).size() else 0
				var key := "item:%d:%d" % [id, n]
				ability_tip.show_custom(key, func(t: RichTextLabel): _item_tooltip(t, it, n, settings.primary_binding("item_%d" % (i + 1))), _item_boxes[i], overlay.size)
				return
		for row in _augment_rows:
			if row[0].has_point(m):
				var a: Dictionary = row[1]
				ability_tip.show_custom("aug:%s:%s" % [a.name, a.get("progress", "")], func(t: RichTextLabel): _augment_tooltip(t, a), row[0], overlay.size)
				return
	if slot < 0:
		ability_tip.hide()
		return
	var level_key: String = settings.primary_binding(LEVEL_ACTIONS[slot]) if slot < 4 else ""
	ability_tip.show_for(client.ability_info(slot), settings.primary_binding(SLOT_ACTIONS[slot]), level_key, _ability_boxes[slot], overlay.size)


## Item stat colors, the way the genre colors them.
const STAT_COLORS := {
	"ad": "ff9a3c", "ap": "8f9cff", "hp": "5fe08a", "armor": "e8b04f", "mr": "6fb6ff",
	"as": "ffd24a", "haste": "d6dbe2", "ms": "d6dbe2", "lifesteal": "ff6f7a", "passive": "c9a24a",
	"active": "7ee07e",
}


## An item's tooltip: icon and name, its cost, its stats colored by stat, its passive and active.
func _item_tooltip(t: RichTextLabel, it: Dictionary, charges: int, key: String) -> void:
	t.add_image(ItemIcons.icon(it), 36, 36)
	t.append_text("  [font_size=19][b][color=#%s]%s[/color][/b][/font_size]" % [ItemIcons.name_color(int(it.tier)), it.name])
	t.append_text("\n[color=#ffd56b]%d gold[/color][color=#8a93a0]   ·   %s[/color]" % [it.cost, it.get("group", "")])
	if it.get("consumable", false) and key != "":
		t.append_text("[color=#8a93a0]   ·   %d charge%s   ·   [%s][/color]" % [charges, "" if charges == 1 else "s", key])
	elif it.has("active") and key != "":
		t.append_text("[color=#8a93a0]   ·   [%s][/color]" % key)
	var progress := _item_progress(it)
	if progress != "":
		t.append_text("\n[color=#c9a24a]%s[/color]" % progress)
	t.append_text("\n")
	for line in it.get("lines", []):
		var c: String = STAT_COLORS.get(line.kind, "d6dbe2")
		t.append_text("\n[color=#%s]%s[/color]" % [c, line.text])


## What an item has built up, in words: Tally stacks, the quest's gold, a hatchling's food.
func _item_progress(it: Dictionary) -> String:
	match it.get("name", ""):
		"Tally Charm":
			return "Tally: %d stacks" % int(own_status.get("tally", 0))
		"Pilgrim's Ledger":
			return "Quest: %d / %d gold" % [int(own_status.get("quest", 0)), int(own_status.get("quest_stage", 500))]
		"Pilgrim's Astrolabe":
			var done: int = own_status.get("quest_done", 1500)
			var q: int = own_status.get("quest", 0)
			return "Quest: done, upgrade it in the shop" if q >= done else "Quest: %d / %d gold" % [q, done]
		"Windling", "Barkling", "Flintling":
			var food: int = own_status.get("food", 0)
			var grown: int = own_status.get("grown_at", 20)
			return "Grown up" if food >= grown else "Fed: %d / %d" % [food, grown]
	return ""


## An augment's tooltip: its name in its tier's color, the tier, what it does, its progress.
func _augment_tooltip(t: RichTextLabel, a: Dictionary) -> void:
	var c: String = _tier_color(a.tier).to_html(false)
	t.add_image(AugmentIcons.icon(a), 36, 36)
	t.append_text("  [font_size=19][b][color=#%s]%s[/color][/b][/font_size]" % [c, a.name])
	t.append_text("\n[color=#8a93a0]%s augment[/color]\n\n%s" % [a.tier, a.get("text", "")])
	if a.has("progress"):
		t.append_text("\n\n[color=#7ee07e]Progress: %s[/color]" % a.progress)


## ---- The match breakdown (hold Tab) ----------------------------------------------------------
## Laid out like the reference game's: our team on the left, theirs on the right, mirrored, the
## score and turrets destroyed in the middle on top. Each row: the augments (outer edge), the D
## and F spells, the portrait with the level and, while dead, the respawn timer, minions
## killed, K/D/A, the items. Hovering an item or an augment shows its tooltip, the enemy's too.
## Movable like the other windows.

var score_panel: PanelContainer
var _score_sig := ""
var _score_refresh := 0.0
var _score_timers := {}                    # unit -> its respawn Label
var _tab_hover := []                       # [kind, data, Control] under the mouse in the breakdown
var _tab_hoverables := []                  # every hoverable in it (scripted captures pick one)


func _update_scoreboard(delta: float, playing: bool) -> void:
	var show := playing and (Input.is_action_pressed("scoreboard") or _shot_tab) and (menu_panel == null)
	if not show:
		if score_panel != null:
			score_panel.visible = false
		_tab_hover = []
		return
	if score_panel == null:
		score_panel = PanelContainer.new()
		var margin := MarginContainer.new()
		for side in ["left", "right", "top", "bottom"]:
			margin.add_theme_constant_override("margin_" + side, 12)
		score_panel.add_child(margin)
		var box := VBoxContainer.new()
		box.add_theme_constant_override("separation", 8)
		margin.add_child(box)
		score_panel.set_meta("box", box)
		overlay.get_parent().add_child(score_panel)
		Windows.make_movable(score_panel, "scoreboard", settings)
	if not score_panel.visible:
		score_panel.move_to_front()  # held open, it's on top of the other windows
	score_panel.visible = true
	_score_refresh -= delta
	if _score_refresh <= 0.0:
		_score_refresh = 0.25
		_fill_scoreboard()
	Windows.place(score_panel, "scoreboard", settings, Vector2((overlay.size.x - score_panel.size.x) / 2.0, overlay.size.y * 0.2), overlay.size)


func _fill_scoreboard() -> void:
	var rows: Array = client.scoreboard()
	var box: VBoxContainer = score_panel.get_meta("box")
	portraits.prepare(rows.map(func(r): return r.champion))
	var towers: PackedInt32Array = client.towers()
	# Rebuilt only when something but the timers changed (a tooltip under the mouse stays).
	var sig := str(rows.map(func(r): return [r.kills, r.deaths, r.assists, r.cs, r.level, r.items, r.augments.size(), r.respawn > 0.0, r.spell_f])) + str(_portraits_seen) + str(towers)
	if sig != _score_sig:
		_score_sig = sig
		_score_timers.clear()
		_tab_hover = []
		_tab_hoverables = []
		for c in box.get_children():
			c.queue_free()
		var kills := [0, 0]
		for r in rows:
			kills[0 if r.ally else 1] += int(r.kills)
		# The middle: turrets, kills against kills, turrets.
		var head := HBoxContainer.new()
		head.alignment = BoxContainer.ALIGNMENT_CENTER
		head.add_theme_constant_override("separation", 26)
		var ally_c := OWN_COLOR.lightened(0.25)
		var enemy_c := ENEMY_COLOR.lightened(0.1)
		head.add_child(_tab_label("♜ %d" % (towers[0] if towers.size() > 0 else 0), 18, ally_c))
		head.add_child(_tab_label("%d" % kills[0], 28, ally_c))
		head.add_child(_tab_label("⚔", 22, Color(0.85, 0.75, 0.5)))
		head.add_child(_tab_label("%d" % kills[1], 28, enemy_c))
		head.add_child(_tab_label("♜ %d" % (towers[1] if towers.size() > 1 else 0), 18, enemy_c))
		box.add_child(head)
		var cols := HBoxContainer.new()
		cols.add_theme_constant_override("separation", 6)
		box.add_child(cols)
		for ally in [true, false]:
			var col := VBoxContainer.new()
			col.add_theme_constant_override("separation", 4)
			for r in rows:
				if r.ally == ally:
					col.add_child(_score_row(r, not ally))
			cols.add_child(col)
	if _shot_tab_hover != "" and _tab_hover.is_empty():
		# `--tab-hover augment|item`: the last one of that kind (the enemy's side is built last).
		for hv in _tab_hoverables:
			if hv[0] == _shot_tab_hover:
				_tab_hover = hv
	for r in rows:
		var l: Label = _score_timers.get(r.unit)
		if l != null and is_instance_valid(l):
			l.text = "%d" % ceili(r.respawn) if r.respawn > 0.0 else ""


func _tab_label(text: String, size: int, color: Color) -> Label:
	var l := Label.new()
	l.text = text
	l.add_theme_font_override("font", _bold_font())
	l.add_theme_font_size_override("font_size", size)
	l.add_theme_color_override("font_color", color)
	l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	return l


## One row. `mirrored` (the enemy's side) runs right to left: items, score, portrait, spells,
## augments on the outer edge.
## On the result page (`most`: the match's highest damage), with the champion's name and the damage
## it dealt to champions, and without its spells.
func _score_row(r: Dictionary, mirrored: bool, most := 0) -> Control:
	var dead: bool = r.respawn > 0.0 and most == 0
	var row := PanelContainer.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color(0.32, 0.06, 0.06, 0.85) if dead else (Color(0.13, 0.11, 0.06, 0.9) if r.you else Color(0.05, 0.065, 0.085, 0.85))
	sb.border_color = Color(0.78, 0.65, 0.38) if r.you else Color(0.14, 0.16, 0.2)
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	sb.set_content_margin_all(5)
	row.add_theme_stylebox_override("panel", sb)
	var h := HBoxContainer.new()
	h.add_theme_constant_override("separation", 10)
	row.add_child(h)
	var parts: Array[Control] = []

	# Augments: a 2 × 2 grid.
	var augs := GridContainer.new()
	augs.columns = 2
	augs.add_theme_constant_override("h_separation", 3)
	augs.add_theme_constant_override("v_separation", 3)
	for i in 4:
		var cell := TextureRect.new()
		cell.custom_minimum_size = Vector2(24, 24)
		cell.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		if i < r.augments.size():
			var a: Dictionary = r.augments[i]
			cell.texture = AugmentIcons.icon(a)
			_tab_hoverable(cell, "augment", a)
		else:
			cell.texture = _empty_slot()
		augs.add_child(cell)
	parts.append(augs)

	# D and F.
	var spells := VBoxContainer.new()
	spells.add_theme_constant_override("separation", 2)
	var tint: Color = CHAMPION_COLORS.get(r.champion, Color(0.5, 0.5, 0.55))
	for kind in ["blink", r.spell_f]:
		var sp := TextureRect.new()
		sp.custom_minimum_size = Vector2(22, 22)
		sp.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		sp.texture = Hud.ability_icon(kind, Color(0.36, 0.42, 0.5))
		spells.add_child(sp)
	if most == 0:
		parts.append(spells)
	else:
		spells.free()

	# The portrait: level in the corner, the respawn timer over it while dead.
	var face := Control.new()
	face.custom_minimum_size = Vector2(48, 48)
	var pic := TextureRect.new()
	pic.texture = portraits.portrait(r.champion, "round")
	pic.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	pic.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	pic.modulate = Color(0.4, 0.4, 0.45) if dead else Color.WHITE
	face.add_child(pic)
	face.tooltip_text = "%s%s" % [r.champion, "  (you)" if r.you else ("  ·  bot" if r.bot else "")]
	var level := Label.new()
	level.text = "%d" % r.level
	level.add_theme_font_override("font", _bold_font())
	level.add_theme_font_size_override("font_size", 12)
	var lsb := StyleBoxFlat.new()
	lsb.bg_color = Color(0.04, 0.05, 0.07)
	lsb.set_corner_radius_all(8)
	lsb.set_content_margin_all(2)
	level.add_theme_stylebox_override("normal", lsb)
	level.position = Vector2(30, 30)
	face.add_child(level)
	var timer := Label.new()
	timer.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	timer.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	timer.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	timer.add_theme_font_override("font", _bold_font())
	timer.add_theme_font_size_override("font_size", 20)
	timer.add_theme_color_override("font_color", Color(1.0, 0.3, 0.25))
	timer.add_theme_color_override("font_outline_color", Color.BLACK)
	timer.add_theme_constant_override("outline_size", 4)
	face.add_child(timer)
	_score_timers[r.unit] = timer
	parts.append(face)

	# Minions killed, then K/D/A.
	var cs := _tab_label("%d" % r.cs, 16, Color(1.0, 0.86, 0.5))
	cs.custom_minimum_size = Vector2(34, 0)
	cs.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	cs.tooltip_text = "Minions killed"
	cs.mouse_filter = Control.MOUSE_FILTER_PASS
	parts.append(cs)
	var kda := _tab_label("%d / %d / %d" % [r.kills, r.deaths, r.assists], 16, Color(0.92, 0.94, 0.96))
	kda.custom_minimum_size = Vector2(86, 0)
	kda.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	if most == 0:
		parts.append(kda)
	else:
		parts.insert(parts.size() - 1, _result_name(r, kda, mirrored))
		parts.append(_result_damage(r, most, mirrored))

	# Items.
	var items := HBoxContainer.new()
	items.add_theme_constant_override("separation", 2)
	for id in r.items:
		var cell := TextureRect.new()
		cell.custom_minimum_size = Vector2(30, 30)
		cell.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		if id != 0 and _catalog.has(id):
			cell.texture = ItemIcons.icon(_catalog[id])
			_tab_hoverable(cell, "item", _catalog[id])
		else:
			cell.texture = _empty_slot()
		items.add_child(cell)
	parts.append(items)

	if mirrored:
		parts.reverse()
	for c in parts:
		c.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		h.add_child(c)
	return row


## Its name over its kills, deaths and assists.
func _result_name(r: Dictionary, kda: Label, mirrored: bool) -> Control:
	var v := VBoxContainer.new()
	v.custom_minimum_size = Vector2(104, 0)
	v.add_theme_constant_override("separation", -3)
	var side := HORIZONTAL_ALIGNMENT_RIGHT if mirrored else HORIZONTAL_ALIGNMENT_LEFT
	var name := _tab_label(r.champion, 15, Color(0.95, 0.88, 0.7) if r.you else Color(0.86, 0.88, 0.91))
	name.clip_text = true
	name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	name.tooltip_text = "You" if r.you else ("A bot" if r.bot else "")
	name.mouse_filter = Control.MOUSE_FILTER_PASS
	kda.custom_minimum_size = Vector2.ZERO
	kda.add_theme_font_size_override("font_size", 14)
	kda.tooltip_text = "Kills / deaths / assists"
	if not _last_match.get("horde", {}).is_empty():
		# Nobody to kill there but minions, which have a column.
		kda.text = "%d death%s" % [r.deaths, "" if r.deaths == 1 else "s"]
		kda.tooltip_text = ""
	kda.mouse_filter = Control.MOUSE_FILTER_PASS
	for l: Label in [name, kda]:
		l.horizontal_alignment = side
		v.add_child(l)
	return v


## The damage it dealt to champions (in Horde to anything), and how that compares to the most anyone did.
func _result_damage(r: Dictionary, most: int, mirrored: bool) -> Control:
	var v := VBoxContainer.new()
	v.custom_minimum_size = Vector2(76, 0)
	v.add_theme_constant_override("separation", 2)
	v.tooltip_text = "Damage dealt to champions" if _last_match.get("horde", {}).is_empty() else "Damage dealt"
	var n := _tab_label(_thousands(r.damage), 16, Color(1.0, 0.62, 0.3))
	n.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT if mirrored else HORIZONTAL_ALIGNMENT_LEFT
	v.add_child(n)
	var bar := ProgressBar.new()
	bar.show_percentage = false
	bar.custom_minimum_size = Vector2(0, 5)
	bar.max_value = maxi(most, 1)
	bar.value = r.damage
	bar.fill_mode = ProgressBar.FILL_END_TO_BEGIN if mirrored else ProgressBar.FILL_BEGIN_TO_END
	bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	for pair in [["background", Color(0, 0, 0, 0.5)], ["fill", Color(0.92, 0.45, 0.18)]]:
		var b := StyleBoxFlat.new()
		b.bg_color = pair[1]
		b.set_corner_radius_all(2)
		bar.add_theme_stylebox_override(pair[0], b)
	v.add_child(bar)
	return v


static func _thousands(n: int) -> String:
	return "%d,%03d" % [n / 1000, n % 1000] if n >= 1000 else str(n)


## Hovering this shows its tooltip (an item's or an augment's), from the breakdown too.
func _tab_hoverable(c: Control, kind: String, data: Dictionary) -> void:
	_tab_hoverables.append([kind, data, c])
	c.mouse_filter = Control.MOUSE_FILTER_PASS
	c.mouse_entered.connect(func(): _tab_hover = [kind, data, c])
	c.mouse_exited.connect(func():
		if not _tab_hover.is_empty() and _tab_hover[2] == c:
			_tab_hover = [])


static var _empty: ImageTexture


static func _empty_slot() -> Texture2D:
	if _empty == null:
		var img := Image.create(8, 8, false, Image.FORMAT_RGBA8)
		img.fill(Color(0.07, 0.08, 0.1))
		_empty = ImageTexture.create_from_image(img)
	return _empty


## ---- The inspect window (01 §13) ---------------------------------------------------------------
## Left-click any unit we can see (the cursor turns teal over an ally: the invitation) for the
## reference game's selected-unit panel, and a little more: its portrait, level, health and
## shield; its live stats, with what its armor, magic resist and haste are worth; its items,
## augments and Stat Anvils; what's on it right now, with the time left; and for anything but a
## champion, what it is and does. The server answers while our team sees the unit (inspect.rs);
## out of sight, the window keeps the last answer, dimmed. Movable; Esc or × closes it.

var inspect_panel: PanelContainer
var _inspect_id := -1
var _inspect_ask := 0.0
var _inspect_sig := ""
var _inspect_hover := []                  # [kind, data, Control] under the mouse in the window
var _inspect_info := {}                   # the latest answer (kept while out of sight)
var _inspect_unit_last := {}              # the unit as last seen
var _inspect_score := {}                  # its scoreboard row (champions)
var _inspect_timers := []                 # [Label, effect index]: their seconds, every frame
const INSPECT_ASK_EVERY := 0.2
const INSPECT_WIDTH := 380.0
const MINION_NAMES := {"melee": "Melee minion", "caster": "Caster minion", "siege": "Siege minion", "super": "Super minion"}
const MOOD_COLORS := {"good": Color(0.49, 0.88, 0.49), "bad": Color(1.0, 0.45, 0.4), "": Color(0.95, 0.82, 0.45)}


## `--shot-inspect`: the nearest visible unit of that sort to the camera's look point.
func _shot_open_inspect() -> void:
	if _shot_inspect == "self":
		_open_inspect(client.own_unit_id())
		return
	var best := -1
	var best_d := INF
	for id in remote_info:
		var u: Dictionary = remote_info[id]
		var b = remote_bodies.get(id)
		if b == null or not b.visible:
			continue
		var ok: bool = {
			"ally": u.kind == "champion" and u.ally, "enemy": u.kind == "champion" and not u.ally,
			"minion": u.kind == "minion", "monster": u.kind == "monster", "turret": u.kind == "turret",
		}.get(_shot_inspect, false)
		var d: float = u.pos.distance_to(Vector2(_look_point.x, _look_point.z) / UNITS_TO_METERS)
		if ok and d < best_d:
			best = id
			best_d = d
	if best >= 0:
		_open_inspect(best)


## The unit under `p` (game units): the nearest whose hitbox, plus a little, holds it, our own
## champion included; -1 for none.
func _pick_unit(p: Vector2) -> int:
	var best := -1
	var best_d := 40.0
	if own_body != null and own_body.visible:
		var d := client.own_position().distance_to(p) - float(own_status.get("hitbox", CHAMPION_RADIUS_U))
		if d < best_d:
			best = client.own_unit_id()
			best_d = d
	for id in remote_info:
		var b = remote_bodies.get(id)
		if b == null or not is_instance_valid(b) or not b.visible or remote_info[id].get("summon", "") in KitUnits.LYING:
			continue
		var u: Dictionary = remote_info[id]
		var d: float = u.pos.distance_to(p) - maxf(float(u.get("gameplay_radius", 0.0)), float(u.get("radius", 0.0)))
		if d < best_d:
			best = id
			best_d = d
	return best


## What we know of unit `id` this frame (empty when we can't see it). Our own champion is
## described from our own status.
func _inspect_unit(id: int) -> Dictionary:
	if own_body != null and id == client.own_unit_id():
		return {"kind": "champion", "champion": own_status.get("champion", ""), "level": own_status.get("level", 1),
			"health": own_status.get("health", 0.0), "max_health": own_status.get("max_health", 1.0),
			"shield": own_status.get("shield", 0.0), "ally": true, "you": true}
	var b = remote_bodies.get(id)
	if remote_info.has(id) and b != null and is_instance_valid(b) and b.visible:
		return remote_info[id]
	return {}


func _open_inspect(id: int) -> void:
	if id != _inspect_id:
		_inspect_info = {}
		_inspect_score = {}
		_inspect_sig = ""
	_inspect_id = id
	_inspect_ask = 0.0
	if inspect_panel == null:
		var made := _panel(INSPECT_WIDTH)
		inspect_panel = made[0]
		inspect_panel.set_meta("box", made[1])
		(made[1] as VBoxContainer).add_theme_constant_override("separation", 8)
		Windows.make_movable(inspect_panel, "inspect", settings)
	inspect_panel.move_to_front()


func _close_inspect() -> void:
	if inspect_panel != null:
		inspect_panel.queue_free()
		inspect_panel = null
	_inspect_id = -1
	_inspect_hover = []
	_inspect_timers = []
	_inspect_unit_last = {}


func _update_inspect(delta: float, playing: bool) -> void:
	if _inspect_id < 0:
		return
	if not playing:
		_close_inspect()
		return
	var u := _inspect_unit(_inspect_id)
	var seen := not u.is_empty()
	if seen:
		_inspect_unit_last = u
	elif _inspect_unit_last.is_empty():
		_close_inspect()
		return
	_inspect_ask -= delta
	if seen and _inspect_ask <= 0.0:
		_inspect_ask = INSPECT_ASK_EVERY
		client.inspect(_inspect_id)
		_inspect_score = {}
		for r in client.scoreboard():
			if int(r.unit) == _inspect_id:
				_inspect_score = r
	var info: Dictionary = client.inspect_info(_inspect_id)
	if not info.is_empty():
		_inspect_info = info
	var unit := _inspect_unit_last
	# Rebuilt when anything but the timers and the health changed (a tooltip stays put).
	var effects: Array = _inspect_info.get("effects", []).map(func(e): return [e.key, e.value])
	var stripped := _inspect_info.duplicate()
	stripped.erase("effects")
	var score := [_inspect_score.get("kills"), _inspect_score.get("deaths"), _inspect_score.get("assists"), _inspect_score.get("cs")]
	var sig := str([unit.get("kind"), unit.get("champion"), unit.get("level"), unit.get("minion_kind"), unit.get("monster"), unit.get("ally"), seen]) + str(stripped) + str(effects) + str(score) + str(_portraits_seen)
	var box: VBoxContainer = inspect_panel.get_meta("box")
	if sig != _inspect_sig:
		_inspect_sig = sig
		_fill_inspect(box, unit, _inspect_info, seen)
	# The timers count down between answers.
	var now_effects: Array = _inspect_info.get("effects", [])
	for t in _inspect_timers:
		if t[1] < now_effects.size() and is_instance_valid(t[0]):
			(t[0] as Label).text = _seconds_text(float(now_effects[t[1]].seconds))
	var bar = box.get_node_or_null("Health")
	if bar != null:
		bar.queue_redraw()
	Windows.place(inspect_panel, "inspect", settings, Vector2(20.0, overlay.size.y * 0.16), overlay.size)


static func _seconds_text(s: float) -> String:
	if s <= 0.0:
		return ""
	if s < 10.0:
		return "%.1f s" % s
	return "%d:%02d" % [int(s) / 60, int(s) % 60] if s >= 60.0 else "%d s" % ceili(s)


## [name, what it is · whose, a line on what it does (not for champions)].
func _inspect_title(u: Dictionary) -> Array:
	var side := "You" if u.get("you", false) else ("Neutral" if u.get("neutral", false) else ("Ally" if u.get("ally", false) else "Enemy"))
	match u.get("kind", ""):
		"champion":
			return [u.get("champion", ""), "Level %d champion  ·  %s" % [int(u.get("level", 1)), side], ""]
		"minion":
			var kind: String = u.get("minion_kind", "")
			var what := "Horde minion" if not horde_status.is_empty() else "Lane minion"
			var does: String = {
				"melee": "Walks its lane and fights what it meets, up close.",
				"caster": "Walks its lane and fights from range.",
				"siege": "Its cannon outranges the others and hits structures hard.",
				"super": "Marches while an enemy Gatehouse is down: tanky, and hits hard.",
			}.get(kind, "")
			return [MINION_NAMES.get(kind, "Minion"), "%s  ·  %s" % [what, side], does]
		"monster":
			var key: String = u.get("monster", "")
			var what := "Horde boss" if u.get("boss", false) else ("Camp leader" if u.get("big", false) else "Jungle monster")
			var does: String = "This wave's boss: defeat it to clear the wave." if u.get("boss", false) else {
				"warden": "Take it for Insight: +20 ability haste for 2 minutes.",
				"brute": "Take it for Cinder: basic attacks burn and slow, for 2 minutes.",
			}.get(key, "Fights back when attacked, and gives up past its leash.")
			return [u.get("monster_name", "Monster"), "%s  ·  %s" % [what, side], does]
		"turret":
			return ["Turret", "Lane structure  ·  %s" % side, "Shoots enemies in range: first a champion who attacks its allies, else the nearest minion."]
		"gatehouse":
			return ["Gatehouse", "Lane structure  ·  %s" % side, "When it falls, the enemy's waves in its lane bring a super minion until it rises again (5:00)."]
		"base":
			return ["Base", "Objective  ·  %s" % side, "Destroy the enemy's to win. It can be hit once a Gatehouse and both base turrets have fallen."]
		"relic":
			return ["Health relic", "Pickup", "Walk over it to restore health. It comes back a while after it's taken."]
		"ward":
			var control: bool = u.get("ward", "") == "control"
			return ["Control ward" if control else "Stealth ward", "Ward  ·  %s" % side,
				"Visible; grants vision and reveals stealth wards around it." if control else "Hidden from enemies; grants vision around it."]
	return ["Unit", side, ""]


## The portrait: a champion's, else the unit's own model in its team's (or camp's) colors.
func _inspect_portrait(u: Dictionary) -> Texture2D:
	var kind: String = u.get("kind", "")
	if kind == "champion":
		return portraits.portrait(u.get("champion", ""), "round")
	var neutral: bool = u.get("neutral", false)
	var ally: bool = u.get("ally", false)
	var side := "n" if neutral else ("a" if ally else "e")
	var team := NEUTRAL_COLOR if neutral else (ALLY_COLOR if ally else ENEMY_COLOR)
	var key := ""
	var accent := team
	match kind:
		"minion":
			key = "minion:%s:%s" % [u.get("minion_kind", ""), side]
			accent = MINION_BLUE if ally else MINION_RED
		"monster":
			key = "monster:%s:%s" % [u.get("monster", ""), side]
			team = MONSTER_COLORS.get(u.get("monster", ""), team) if neutral else team
			accent = team
		"turret", "gatehouse", "base":
			key = "prop:%s:%s" % [kind, side]
		"relic":
			key = "prop:relic_pad:n"
	if key == "":
		return null
	portraits.tints[key] = team.darkened(0.15)
	portraits.accents[key] = accent
	return portraits.portrait(key, "round")


## The stats worth showing: [icon, name, value, what it means].
func _inspect_stats(u: Dictionary, info: Dictionary) -> Array:
	var champ: bool = u.get("kind", "") == "champion"
	var out := []
	var cut := func(r: float) -> int: return roundi(100.0 - 100.0 * 100.0 / (100.0 + r)) if r >= 0.0 else -roundi(100.0 * 100.0 / (100.0 - r) - 100.0)
	out.append(["ad", "Attack damage", str(info.attack_damage), "Each basic attack's damage, before armor."])
	if champ or info.ability_power > 0:
		out.append(["ap", "Ability power", str(info.ability_power), "Scales the damage, healing and shields of abilities."])
	var worth := func(r: int) -> String: return "%d  (−%d%%)" % [r, cut.call(float(r))] if r > 0 else str(r)
	out.append(["armor", "Armor", worth.call(info.armor), "Takes %d%% less physical damage." % cut.call(float(info.armor))])
	out.append(["mr", "Magic resist", worth.call(info.magic_resist), "Takes %d%% less magic damage." % cut.call(float(info.magic_resist))])
	if info.attack_speed > 0.0:
		out.append(["as", "Attack speed", "%.2f" % info.attack_speed, "Basic attacks a second."])
	if champ or info.ability_haste > 0:
		var h: int = info.ability_haste
		out.append(["haste", "Ability haste", "%d" % h + ("  (−%d%%)" % roundi(100.0 * h / (100.0 + h)) if h > 0 else ""), "Cooldowns are %d%% shorter." % roundi(100.0 * h / (100.0 + h))])
	if info.move_speed > 0:
		out.append(["ms", "Move speed", str(info.move_speed), "Units a second."])
	if info.attack_range > 0:
		out.append(["range", "Attack range", str(info.attack_range), "How far its basic attacks reach, from its center to the target's edge."])
	if champ or info.life_steal > 0:
		out.append(["ls", "Life steal", "%d%%" % info.life_steal, "Heals for this share of its basic attacks' damage."])
	if info.health_regen > 0.0:
		out.append(["regen", "Health regen", "%.1f /s" % info.health_regen, "Health restored every second."])
	return out


func _inspect_hoverable(c: Control, kind: String, data: Dictionary) -> void:
	c.mouse_filter = Control.MOUSE_FILTER_PASS
	c.mouse_entered.connect(func(): _inspect_hover = [kind, data, c])
	c.mouse_exited.connect(func():
		if not _inspect_hover.is_empty() and _inspect_hover[2] == c:
			_inspect_hover = [])


func _inspect_heading(box: VBoxContainer, text: String) -> void:
	var l := Label.new()
	l.text = text.to_upper()
	l.add_theme_font_override("font", _bold_font())
	l.add_theme_font_size_override("font_size", 13)
	l.add_theme_color_override("font_color", Hud.GOLD)
	box.add_child(l)


func _fill_inspect(box: VBoxContainer, u: Dictionary, info: Dictionary, seen: bool) -> void:
	for c in box.get_children():
		c.queue_free()
	_inspect_hover = []
	_inspect_timers = []
	var title := _inspect_title(u)
	var dim := Color(0.62, 0.66, 0.72)
	# The header: portrait, name, what it is, the score; the close button.
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 12)
	var face := TextureRect.new()
	face.custom_minimum_size = Vector2(80, 80)
	face.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	face.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	face.texture = _inspect_portrait(u)
	head.add_child(face)
	var names := VBoxContainer.new()
	names.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	names.alignment = BoxContainer.ALIGNMENT_CENTER
	names.add_theme_constant_override("separation", 2)
	var name := Label.new()
	name.text = title[0]
	name.theme_type_variation = "TitleLabel"
	name.add_theme_font_size_override("font_size", 22)
	names.add_child(name)
	var sub := Label.new()
	sub.text = title[1]
	sub.add_theme_color_override("font_color", dim)
	names.add_child(sub)
	if not _inspect_score.is_empty():
		var score := Label.new()
		score.text = "%d / %d / %d    ·    %d CS" % [_inspect_score.kills, _inspect_score.deaths, _inspect_score.assists, _inspect_score.cs]
		score.add_theme_font_override("font", _bold_font())
		names.add_child(score)
	head.add_child(names)
	var close := Button.new()
	close.text = "✕"
	close.flat = true
	close.tooltip_text = "Close (Esc)"
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	close.pressed.connect(_close_inspect)
	head.add_child(close)
	box.add_child(head)
	if title[2] != "":
		var does := Label.new()
		does.text = title[2]
		does.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		does.custom_minimum_size = Vector2(INSPECT_WIDTH - 40.0, 0)
		does.add_theme_color_override("font_color", dim)
		does.add_theme_font_size_override("font_size", 14)
		box.add_child(does)
	# Health and shield, live.
	var bar := Control.new()
	bar.name = "Health"
	bar.custom_minimum_size = Vector2(0, 22)
	bar.draw.connect(func(): _draw_inspect_health(bar))
	box.add_child(bar)
	if not seen:
		var gone := Label.new()
		gone.text = "Out of sight: as last seen."
		gone.add_theme_color_override("font_color", Color(1.0, 0.82, 0.45))
		box.add_child(gone)
	if info.is_empty():
		var wait := Label.new()
		wait.text = "Asking the server…"
		wait.add_theme_color_override("font_color", dim)
		box.add_child(wait)
		return
	# Stats, two columns; each says what it's worth on hover.
	_inspect_heading(box, "Stats")
	var grid := GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 16)
	grid.add_theme_constant_override("v_separation", 4)
	for s in _inspect_stats(u, info):
		var cell := HBoxContainer.new()
		cell.add_theme_constant_override("separation", 6)
		cell.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cell.tooltip_text = "%s: %s" % [s[1], s[3]]
		cell.mouse_filter = Control.MOUSE_FILTER_PASS
		var icon := TextureRect.new()
		icon.custom_minimum_size = Vector2(18, 18)
		icon.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		icon.texture = Hud.stat_icon(s[0])
		icon.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		icon.mouse_filter = Control.MOUSE_FILTER_PASS
		cell.add_child(icon)
		var v := Label.new()
		v.text = s[2]
		v.add_theme_font_override("font", _bold_font())
		cell.add_child(v)
		grid.add_child(cell)
	box.add_child(grid)
	# Items (champions).
	var items: PackedInt32Array = info.get("items", PackedInt32Array())
	if u.get("kind", "") == "champion":
		_inspect_heading(box, "Items")
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 4)
		for id in items:
			var cell := TextureRect.new()
			cell.custom_minimum_size = Vector2(44, 44)
			cell.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
			if id != 0 and _catalog.has(id):
				cell.texture = ItemIcons.icon(_catalog[id])
				_inspect_hoverable(cell, "item", _catalog[id])
			else:
				cell.texture = _empty_slot()
			row.add_child(cell)
		box.add_child(row)
	# Augments and Stat Anvils (Mayhem).
	var augs: Array = info.get("augments", [])
	if not augs.is_empty():
		_inspect_heading(box, "Augments")
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 10)
		for a in augs:
			var cell := HBoxContainer.new()
			cell.add_theme_constant_override("separation", 4)
			var icon := TextureRect.new()
			icon.custom_minimum_size = Vector2(32, 32)
			icon.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
			icon.texture = AugmentIcons.icon(a)
			cell.add_child(icon)
			_inspect_hoverable(icon, "augment", a)
			row.add_child(cell)
		box.add_child(row)
	var anvils: Array = info.get("anvils", [])
	if not anvils.is_empty():
		var l := Label.new()
		l.text = "Stat Anvils:  " + ",  ".join(anvils)
		l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		l.custom_minimum_size = Vector2(INSPECT_WIDTH - 40.0, 0)
		l.add_theme_font_size_override("font_size", 14)
		box.add_child(l)
	# What's on it right now: buffs, crowd control, shields, the structure's state.
	_inspect_heading(box, "Effects")
	var effects: Array = info.get("effects", [])
	if effects.is_empty():
		var none := Label.new()
		none.text = "Nothing on it right now."
		none.add_theme_color_override("font_color", dim)
		box.add_child(none)
	for i in effects.size():
		var e: Dictionary = effects[i]
		var line := HBoxContainer.new()
		line.add_theme_constant_override("separation", 8)
		line.tooltip_text = e.text
		line.mouse_filter = Control.MOUSE_FILTER_PASS
		var chip := ColorRect.new()
		chip.custom_minimum_size = Vector2(4, 0)
		chip.color = MOOD_COLORS.get(e.mood, MOOD_COLORS[""])
		line.add_child(chip)
		var text := VBoxContainer.new()
		text.add_theme_constant_override("separation", 0)
		text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var n := Label.new()
		n.text = e.name
		n.add_theme_font_override("font", _bold_font())
		n.add_theme_color_override("font_color", MOOD_COLORS.get(e.mood, MOOD_COLORS[""]))
		text.add_child(n)
		var d := Label.new()
		d.text = e.text
		d.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		d.custom_minimum_size = Vector2(INSPECT_WIDTH - 110.0, 0)
		d.add_theme_font_size_override("font_size", 13)
		d.add_theme_color_override("font_color", dim)
		text.add_child(d)
		line.add_child(text)
		var t := Label.new()
		t.text = _seconds_text(float(e.seconds))
		t.custom_minimum_size = Vector2(48, 0)
		t.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
		t.add_theme_font_override("font", _bold_font())
		line.add_child(t)
		_inspect_timers.append([t, i])
		box.add_child(line)
	var hint := Label.new()
	hint.text = "Left-click another unit to inspect it  ·  drag to move"
	hint.add_theme_font_size_override("font_size", 12)
	hint.add_theme_color_override("font_color", Color(0.5, 0.54, 0.6))
	box.add_child(hint)


func _draw_inspect_health(c: Control) -> void:
	var live := _inspect_unit(_inspect_id)
	var u := live if not live.is_empty() else _inspect_unit_last
	var hp: float = u.get("health", 0.0)
	var mx: float = maxf(float(u.get("max_health", 1.0)), 1.0)
	var shield: float = u.get("shield", 0.0)
	var color := Color(0.34, 0.78, 0.36) if u.get("ally", false) else (Color(0.95, 0.75, 0.25) if u.get("neutral", false) else Color(0.86, 0.27, 0.22))
	var rect := Rect2(Vector2.ZERO, c.size)
	Hud.bar(c, rect, hp, mx, color, shield)
	var font := _bold_font()
	var s := "%d / %d" % [roundi(hp), roundi(mx)] + ("  (+%d)" % roundi(shield) if shield > 0.0 else "")
	Hud.text(c, font, Vector2(0, c.size.y * 0.5 + 6.0), s, 15, Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, c.size.x)
	var regen: float = _inspect_info.get("health_regen", 0.0)
	if regen > 0.0 and hp < mx:
		Hud.text(c, font, Vector2(0, c.size.y * 0.5 + 6.0), "+%.1f/s " % regen, 13, Color(0.75, 1.0, 0.75), HORIZONTAL_ALIGNMENT_RIGHT, c.size.x - 4.0)


## ---- The death recap ---------------------------------------------------------------------------
## While dead: exactly what killed us. Every hit of the fight, from the server's own damage
## events (recap.rs): the total and how long it took, by damage type, by source, and by attack,
## ability or effect, with the crowd control we were under. Movable.

var recap_panel: PanelContainer
var _recap_shown := ""
const KIND_COLORS := {"physical": "ff9a3c", "magic": "6fb6ff", "true": "ffffff"}


func _update_recap(playing: bool) -> void:
	var dead: bool = playing and own_status.get("dead", false)
	var r: Dictionary = client.death_recap() if dead else {}
	if r.is_empty():
		if recap_panel != null:
			recap_panel.queue_free()
			recap_panel = null
		_recap_shown = ""
		return
	if recap_panel == null:
		var made := _panel(440)
		recap_panel = made[0]
		recap_panel.set_meta("box", made[1])
		Windows.make_movable(recap_panel, "recap", settings)
	var key := "%s|%s|%s" % [r.killer, r.total, r.seconds]
	if key != _recap_shown:
		_recap_shown = key
		_fill_recap(recap_panel.get_meta("box"), r)
	# As tall as what it says (its texts ask for more while they're narrow), and clear of the clock
	# and the minimap, which matter most to someone waiting to come back.
	recap_panel.visible = not shop.visible    # it waits behind the shop, which covers it
	recap_panel.size = recap_panel.get_combined_minimum_size()
	var default := Vector2(overlay.size.x - recap_panel.size.x - 20.0, (overlay.size.y - recap_panel.size.y) / 2.0)
	if minimap != null and minimap.visible:
		default.y = maxf(minf(default.y, minimap.position.y - recap_panel.size.y - 10.0), 54.0)
	Windows.place(recap_panel, "recap", settings, default, overlay.size)


## The recap's sources with a wave's minions told as one, where the biggest of them stood: a dozen
## of "Minion, 21" would push what mattered out of sight.
static func _minions_as_one(sources: Array) -> Array:
	var out := []
	var wave := {}
	var many := 0
	for src in sources:
		if src.name != "Minion":
			out.append(src)
			continue
		many += 1
		if wave.is_empty():
			wave = src.duplicate(true)
			out.append(wave)
			continue
		wave.total += src.total
		wave.killer = wave.killer or src.killer
		for line in src.lines:
			var same: Array = wave.lines.filter(func(l): return l.what == line.what and l.kind == line.kind)
			if same.is_empty():
				wave.lines.append(line.duplicate())
			else:
				same[0].total += line.total
				same[0].hits += line.hits
	if many > 1:
		wave.name = "%d minions" % many
	out.sort_custom(func(a, b): return a.total > b.total)
	return out


func _fill_recap(box: VBoxContainer, r: Dictionary) -> void:
	for c in box.get_children():
		c.queue_free()
	var title := Label.new()
	title.text = "Killed by %s" % r.killer
	title.theme_type_variation = "TitleLabel"
	box.add_child(title)
	if r.killer == "Turret":
		# The first thing that kills a newcomer, and nothing on the map says why.
		var why := Label.new()
		why.text = "A turret shoots minions first: go in behind yours, and don't hit an enemy champion next to it."
		why.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		why.custom_minimum_size = Vector2(400, 0)
		why.theme_type_variation = "HintLabel"
		box.add_child(why)
	var sum := RichTextLabel.new()
	sum.bbcode_enabled = true
	sum.fit_content = true
	sum.scroll_active = false
	sum.custom_minimum_size = Vector2(400, 0)
	sum.append_text("[b]%d[/b] damage in [b]%.1f s[/b]" % [roundi(r.total), r.seconds])
	if r.absorbed > 0.0:
		sum.append_text("[color=#8a93a0]   (%d of it on shields)[/color]" % roundi(r.absorbed))
	box.add_child(sum)
	# Physical, magic and true, as one bar.
	var bar := Control.new()
	bar.custom_minimum_size = Vector2(400, 14)
	var parts := [[r.physical, Color("ff9a3c")], [r.magic, Color("6fb6ff")], [r["true"], Color("f2f4f7")]]
	var total: float = maxf(r.total, 1.0)
	bar.draw.connect(func():
		var x := 0.0
		for p in parts:
			var w: float = bar.size.x * p[0] / total
			bar.draw_rect(Rect2(x, 0, w, bar.size.y), p[1])
			x += w)
	box.add_child(bar)
	var legend := RichTextLabel.new()
	legend.bbcode_enabled = true
	legend.fit_content = true
	legend.scroll_active = false
	legend.append_text("[color=#ff9a3c]%d physical[/color]   [color=#6fb6ff]%d magic[/color]   [color=#f2f4f7]%d true[/color]" % [roundi(r.physical), roundi(r.magic), roundi(r["true"])])
	box.add_child(legend)
	var cc := []
	for pair in [["stunned", "Stunned"], ["rooted", "Rooted"], ["slowed", "Slowed"]]:
		if r[pair[0]] > 0.05:
			cc.append("%s %.1f s" % [pair[1], r[pair[0]]])
	if not cc.is_empty():
		var ccl := Label.new()
		ccl.text = "   ·   ".join(cc)
		ccl.add_theme_color_override("font_color", Color(1.0, 0.82, 0.29))
		box.add_child(ccl)
	box.add_child(HSeparator.new())
	# The sources scroll when there are more than fit (a long fight, many enemies); the
	# summary above stays in view.
	var scroll := ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(list)
	box.add_child(scroll)
	var rows := 0
	var sources := _minions_as_one(r.sources)
	for src in sources:
		rows += 1 + src.lines.size()
	scroll.custom_minimum_size = Vector2(410, minf(rows * 30.0 + 8.0, overlay.size.y * 0.45))
	for src in sources:
		var head := HBoxContainer.new()
		head.add_theme_constant_override("separation", 8)
		var face := TextureRect.new()
		face.custom_minimum_size = Vector2(30, 30)
		face.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		face.texture = portraits.portrait(src.champion, "round") if src.champion != "" else null
		head.add_child(face)
		var name := Label.new()
		name.text = src.name + ("   (killing blow)" if src.killer else "")
		name.add_theme_font_override("font", _bold_font())
		name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		head.add_child(name)
		var amount := Label.new()
		amount.text = "%d" % roundi(src.total)
		amount.add_theme_font_override("font", _bold_font())
		head.add_child(amount)
		list.add_child(head)
		for line in src.lines:
			var l := RichTextLabel.new()
			l.bbcode_enabled = true
			l.fit_content = true
			l.scroll_active = false

			var key: String = ("[%s] " % line.key) if line.key != "" else ""
			var c: String = KIND_COLORS.get(line.kind, "d6dbe2")
			l.append_text("      %s%s   [color=#%s]%d %s[/color]   [color=#8a93a0]%d hit%s[/color]" % [key, line.what, c, roundi(line.total), line.kind, line.hits, "" if line.hits == 1 else "s"])
			list.add_child(l)


## ---- The cursor --------------------------------------------------------------------------------

func _update_cursor(playing: bool) -> void:
	var state := "default"
	if playing and get_viewport().gui_get_hovered_control() == null:
		if attack_move_armed:
			state = "attack"
		elif hovered_body != null:
			state = "enemy"
		elif _over_own_shop():
			state = "shop"
		else:
			# Teal over anything of ours: click to inspect it (01 §13).
			var p = _cursor_ground()
			if p != null:
				var id := _pick_unit(p)
				if id >= 0 and _inspect_unit(id).get("ally", false):
					state = "ally"
	GameCursor.set_state(state)


func _over_own_shop() -> bool:
	if shopkeepers == null or client.is_spectator():
		return false
	var hit = _ground_point(get_viewport().get_mouse_position())
	var s = shopkeepers.shop_at(hit) if hit != null else null
	return s != null and s.ally


func _update_net_graph() -> void:
	var phase := client.phase()
	# The start menu and the connecting panel say it all.
	net_label.visible = show_net_graph and phase not in ["", "connecting"]
	if not net_label.visible:
		return
	if phase != "playing":
		net_label.text = "MFTR — %s…  %s" % [phase if phase != "" else "disconnected", client.last_error()]
		return
	var s: Dictionary = client.net_stats()
	net_label.text = "FPS %d   RTT %.0f ms   margin %.1f ms   interp %.0f ms\ncommands %d   late %d   corrections %d (last %.1f u)   on-screen correction %.1f u\nup %.1f KB   down %.1f KB   collision proxies %s\nenemy missiles %d   near-misses %d   ghost hits %d   phantom hits %d   K/D %d/%d\n%s" % [
		Engine.get_frames_per_second(), s.rtt_ms, s.margin_ms, s.interp_ms,
		s.commands, s.late, s.corrections, s.last_correction, s.visible_correction,
		s.kb_up, s.kb_down, "ON" if proxies_enabled else "OFF",
		s.enemy_missiles, s.near_misses, s.ghost_hits, s.phantom_hits, s.kills, s.deaths, _key_hints(),
	]


## The controls line under the net graph, from the current bindings.
func _key_hints() -> String:
	var b := func(a: String) -> String: return settings.primary_binding(a).replace("Mouse ", "M-")
	return "[%s] move / attack  [%s] attack-move  [%s %s %s %s] abilities  [%s] Blink  [%s] Barrier  [%s] stop  [%s] shop  [%s] camera lock  [Esc] settings" % [
		b.call("move"), b.call("attack_move"), b.call("cast_q"), b.call("cast_w"), b.call("cast_e"), b.call("cast_r"),
		b.call("cast_d"), b.call("cast_f"), b.call("stop"), b.call("toggle_shop"), b.call("camera_lock"),
	]


## ---- Blind playtest (03 §14) ----------------------------------------------------------------
## Rounds under hidden network conditions and A/B switches, rated by the tester. The net graph
## stays hidden; the condition is only written to the results file (`mftr-tools blind-report`).

var blind_enabled := false
var blind_seed := -1
var blind_rounds := 10
var blind_seconds := 60.0
var blind_auto := false
var blind_state := ""                   # "intro", "playing", "rating", "done"
var blind_panel: PanelContainer
var blind_title: Label
var blind_body: VBoxContainer
var blind_fair := -1
var blind_resp := 0
var blind_notes: LineEdit


func _blind_path() -> String:
	return OS.get_user_data_dir().path_join("blind_results.tsv")


func _update_blind() -> void:
	if not blind_enabled:
		return
	if blind_state == "":
		show_net_graph = false
		if blind_seed < 0:
			blind_seed = int(Time.get_unix_time_from_system()) % 1000000
		client.blind_begin(blind_seed, blind_rounds)
		_build_blind_panel()
		_blind_show("intro")
	elif blind_state == "playing" and client.blind_elapsed() >= blind_seconds:
		_blind_show("rating")
	if blind_auto and blind_state == "intro":
		_blind_start()
	elif blind_auto and blind_state == "rating":
		blind_fair = randi() % 2
		blind_resp = 1 + randi() % 5
		blind_notes.text = "auto"
		_blind_submit()


func _build_blind_panel() -> void:
	blind_panel = PanelContainer.new()
	blind_panel.set_anchors_and_offsets_preset(Control.PRESET_CENTER)
	blind_panel.custom_minimum_size = Vector2(560, 0)
	var margin := MarginContainer.new()
	for side in ["left", "right", "top", "bottom"]:
		margin.add_theme_constant_override("margin_" + side, 20)
	blind_panel.add_child(margin)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 12)
	margin.add_child(v)
	blind_title = Label.new()
	blind_title.add_theme_font_size_override("font_size", 24)
	v.add_child(blind_title)
	blind_body = VBoxContainer.new()
	blind_body.add_theme_constant_override("separation", 10)
	v.add_child(blind_body)
	overlay.get_parent().add_child(blind_panel)


func _clear_blind_body() -> void:
	for c in blind_body.get_children():
		c.queue_free()


func _label(text: String) -> Label:
	var l := Label.new()
	l.text = text
	l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	l.custom_minimum_size = Vector2(520, 0)
	return l


func _choice_row(options: Array, on_pick: Callable) -> HBoxContainer:
	var row := HBoxContainer.new()
	var group := ButtonGroup.new()
	for i in options.size():
		var b := Button.new()
		b.text = options[i]
		b.toggle_mode = true
		b.button_group = group
		b.custom_minimum_size = Vector2(80, 36)
		b.pressed.connect(on_pick.bind(i))
		row.add_child(b)
	return row


func _blind_show(state: String) -> void:
	blind_state = state
	var round: int = client.blind_round()
	var total: int = client.blind_rounds()
	_clear_blind_body()
	blind_panel.visible = state != "playing"
	if state == "intro":
		blind_title.text = "Blind playtest — %d rounds of %d s" % [total, int(blind_seconds)]
		blind_body.add_child(_label("Each round plays under a hidden network condition. Play normally: fight, and dodge every skillshot you can. After each round, say whether dodging felt fair and how responsive your champion felt. There are no right answers."))
		var start := Button.new()
		start.text = "Start round 1"
		start.pressed.connect(_blind_start)
		blind_body.add_child(start)
	elif state == "rating":
		blind_fair = -1
		blind_resp = 0
		blind_title.text = "Round %d of %d" % [round + 1, total]
		blind_body.add_child(_label("When you dodged (or failed to dodge), did the outcome feel fair?"))
		blind_body.add_child(_choice_row(["Fair", "Unfair"], func(i): blind_fair = 1 - i))
		blind_body.add_child(_label("How responsive did your champion feel? (1 = sluggish, 5 = instant)"))
		blind_body.add_child(_choice_row(["1", "2", "3", "4", "5"], func(i): blind_resp = i + 1))
		blind_notes = LineEdit.new()
		blind_notes.placeholder_text = "Anything you noticed (optional)"
		blind_body.add_child(blind_notes)
		var submit := Button.new()
		submit.text = "Submit"
		submit.pressed.connect(_blind_submit)
		blind_body.add_child(submit)
	elif state == "done":
		blind_title.text = "Thank you!"
		blind_body.add_child(_label("All rounds rated. Results were appended to:\n%s\nSend that file to the developers (it records the hidden conditions)." % _blind_path()))
		print("MFTR: blind playtest finished, results in ", _blind_path())


func _blind_start() -> void:
	client.blind_start_round()
	_blind_show("playing")


func _blind_submit() -> void:
	if blind_fair < 0 or blind_resp == 0:
		return  # both answers are required
	if not client.blind_rate(blind_fair == 1, blind_resp, blind_notes.text, _blind_path()):
		push_error("MFTR: %s" % client.last_error())
	if client.blind_round() < 0:
		_blind_show("done")
		if blind_auto:
			get_tree().quit()
	else:
		_blind_start()


## ---- Short-lived effects ----------------------------------------------------------------------
## Spawn streaks and Blink marks. Blink leaves a golden mark at its origin for ~1.5 s, so "where
## did they blink from" stays readable (R01 §5), and a brief burst where it lands.

var fx := []                            # { node: Node3D, age, life, grow }


func _add_fx(node: Node3D, life: float, grow: float) -> void:
	add_child(node)
	fx.append({ "node": node, "age": 0.0, "life": life, "grow": grow })


func _spawn_streak(from: Vector3, to: Vector3, color: Color) -> void:
	var v := to - from
	var length := Vector2(v.x, v.z).length()
	if length < 0.05:
		return
	var streak := MeshInstance3D.new()
	var box := BoxMesh.new()
	box.size = Vector3(length, 0.04, 0.12)
	streak.mesh = box
	streak.material_override = _unshaded(color.lightened(0.4), 0.7)
	streak.position = (from + to) * 0.5
	streak.rotation = Vector3(0, -atan2(v.z, v.x), 0)
	_add_fx(streak, 0.1, 0.0)


func _blink_marks(from: Vector3, to: Vector3) -> void:
	var origin := MeshInstance3D.new()
	var ring := _hoop(0.35, 0.5)
	origin.mesh = ring
	origin.material_override = _unshaded(Color(1.0, 0.85, 0.35), 0.9)
	origin.position = Vector3(from.x, 0.05, from.z)
	_add_fx(origin, 1.5, 0.0)
	Glows.flash(self, Vector3(to.x, 0.8, to.z), Color(1.0, 0.82, 0.35), Color(1.0, 0.97, 0.85), 2.4)


func _update_fx(delta: float) -> void:
	for f in fx:
		f.age += delta
		var t: float = f.age / f.life
		var node: MeshInstance3D = f.node
		var mat: StandardMaterial3D = node.material_override
		mat.albedo_color.a = clampf(1.0 - t, 0.0, 1.0) * 0.9
		if f.grow > 0.0:
			var s: float = 1.0 + f.grow * t
			node.scale = Vector3(s, s, s)
		if f.age >= f.life:
			node.queue_free()
	fx = fx.filter(func(f): return f.age < f.life)


## ---- Shop (01 §11, 18 §8.1) ---------------------------------------------------------------------
## The window is shop.gd's; here are its hooks: opening it, the item under the mouse, the HUD's
## quick-buy strip.

const Glows := preload("res://scripts/glows.gd")
const ItemIcons := preload("res://scripts/item_icons.gd")

var shop                                 # shop.gd's window
var _trinket_box := Rect2()
var item_names := {}                    # item id -> name
var _catalog := {}                      # item id -> catalog entry


func _build_shop() -> void:
	ItemIcons.art_root = _art_root()
	shop = preload("res://scripts/shop.gd").new()
	shop.setup(client, settings, _bold_font(), STAT_COLORS)
	shop.bought.connect(func():
		if shopkeepers != null:
			shopkeepers.purchase())
	# Over the HUD and the minimap, under the tooltips.
	var layer := CanvasLayer.new()
	layer.layer = 2
	add_child(layer)
	layer.add_child(shop)


func _toggle_shop() -> void:
	if not own_status.is_empty():
		shop.toggle()


## The inventory slot (0–5) under `at` on the HUD, or -1.
func _item_slot_at(at: Vector2) -> int:
	for i in _item_boxes.size():
		if _item_boxes[i].has_point(at):
			return i
	return -1


func _draw_inventory(font: Font, origin: Vector2, k: float) -> void:
	if item_names.is_empty():
		ItemIcons.art_root = _art_root()
		for it in client.shop_catalog():
			item_names[it.id] = it.name
			_catalog[it.id] = it
	var inv: Array = own_status.items
	var charges: Array = own_status.get("charges", [])
	var I := Vector2(43.0, 43.0) * k
	var gap := 5.0 * k
	var mouse := overlay.get_local_mouse_position()
	if _item_drag >= 0 and (not Input.is_mouse_button_pressed(MOUSE_BUTTON_LEFT) or inv[_item_drag] == 0):
		_item_drag = -1  # released where the game never heard it (over a window), or the item is gone
	_item_boxes.clear()
	for slot in 6:
		var p := origin + Vector2((slot % 3) * (I.x + gap), (slot / 3) * (I.y + gap))
		var box := Rect2(p, I)
		var id: int = inv[slot]
		overlay.draw_rect(box, Color(0.075, 0.085, 0.105))
		if id != 0 and _catalog.has(id):
			# The item's icon, square, centered in the slot (faded while it's being dragged).
			var side := minf(box.size.x, box.size.y)
			var fade := Color(1, 1, 1, 0.3) if slot == _item_drag else Color.WHITE
			overlay.draw_texture_rect(ItemIcons.icon(_catalog[id]), Rect2(box.get_center() - Vector2(side, side) / 2.0, Vector2(side, side)), false, fade)
		elif id != 0:
			overlay.draw_multiline_string(font, p + Vector2(4.0 * k, 15.0 * k), item_names.get(id, "?"), HORIZONTAL_ALIGNMENT_CENTER, I.x - 8.0 * k, roundi(11.0 * k), 2, Hud.TEXT)
		overlay.draw_rect(box, Hud.GOLD if id != 0 else Color(0.25, 0.27, 0.31), false, 1.0 * k)
		if _item_drag >= 0 and slot != _item_drag and box.has_point(mouse):
			overlay.draw_rect(box.grow(1.0 * k), Color(1.0, 0.92, 0.65), false, 2.0 * k)  # the drop target
		_item_boxes.append(box)
		# Its key in the corner, and a stack's or a flask's charges.
		var key: String = settings.primary_binding("item_%d" % (slot + 1))
		overlay.draw_string(font, box.position + Vector2(3.0 * k, box.size.y - 3.0 * k), key, HORIZONTAL_ALIGNMENT_LEFT, -1, roundi(10.0 * k), Color(0.85, 0.87, 0.9, 0.8))
		var n: int = charges[slot] if slot < charges.size() else 0
		if id != 0 and _catalog.get(id, {}).get("consumable", false):
			Hud.text(overlay, _bold_font(), Vector2(box.position.x, box.end.y - 3.0 * k), "%d" % n, roundi(14.0 * k), Color.WHITE if n > 0 else Color(1, 0.4, 0.35), HORIZONTAL_ALIGNMENT_RIGHT, box.size.x - 3.0 * k)
		# An active on cooldown (18 §4): the sweep and the seconds left, as on abilities.
		var cds: Array = own_status.get("item_cooldowns", [])
		var cd: float = cds[slot] if slot < cds.size() else 0.0
		if id != 0 and cd > 0.0:
			var total: float = _catalog.get(id, {}).get("active_cooldown", cd)
			Hud.cooldown_sweep(overlay, box, cd / maxf(total, 0.01))
			Hud.text(overlay, _bold_font(), box.position + Vector2(0, box.size.y / 2.0 + 6.0 * k), "%d" % ceili(cd), roundi(15.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, box.size.x)
		# What an item builds up: Tally stacks, a hatchling's food.
		var counter := ""
		match item_names.get(id, ""):
			"Tally Charm":
				counter = "%d" % int(own_status.get("tally", 0))
			"Windling", "Barkling", "Flintling":
				var food: int = own_status.get("food", 0)
				counter = "★" if food >= int(own_status.get("grown_at", 20)) else "%d" % food
		if counter != "":
			Hud.text(overlay, _bold_font(), Vector2(box.position.x, box.end.y - 3.0 * k), counter, roundi(13.0 * k), Color(1.0, 0.85, 0.45), HORIZONTAL_ALIGNMENT_RIGHT, box.size.x - 3.0 * k)
	# The trinket (maps with wards): a seventh box right of the items.
	if own_status.get("wards", false):
		var tb := Rect2(origin + Vector2(3.0 * (I.x + gap) + 4.0 * k, (I.y + gap) / 2.0), I)
		var lens: bool = own_status.get("trinket", 0) == 1
		var charges_left: int = own_status.get("trinket_charges", 0)
		var ready_in: float = own_status.get("trinket_ready", 0.0)
		var usable := (ready_in <= 0.0) if lens else charges_left > 0
		overlay.draw_rect(tb, Color(0.075, 0.085, 0.105))
		var icon := Hud.ability_icon("lens" if lens else "ward", Color(0.75, 0.6, 0.25))
		overlay.draw_texture_rect(icon, tb.grow(-2.0 * k), false, Color(1, 1, 1, 1.0 if usable else 0.35))
		overlay.draw_rect(tb, Hud.GOLD if usable else Color(0.25, 0.27, 0.31), false, 1.0 * k)
		overlay.draw_string(font, tb.position + Vector2(3.0 * k, tb.size.y - 3.0 * k), settings.primary_binding("trinket"), HORIZONTAL_ALIGNMENT_LEFT, -1, roundi(10.0 * k), Color(0.85, 0.87, 0.9, 0.8))
		if not lens:
			Hud.text(overlay, _bold_font(), Vector2(tb.position.x, tb.end.y - 3.0 * k), "%d" % charges_left, roundi(14.0 * k), Color.WHITE if charges_left > 0 else Color(1, 0.4, 0.35), HORIZONTAL_ALIGNMENT_RIGHT, tb.size.x - 3.0 * k)
		if ready_in > 0.0 and (lens or charges_left == 0):
			Hud.text(overlay, _bold_font(), tb.position + Vector2(0, tb.size.y / 2.0 + 6.0 * k), "%d" % ceili(ready_in), roundi(15.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_CENTER, tb.size.x)
		_trinket_box = tb
	# Gold under the items.
	var gy := origin.y + 2.0 * (I.y + gap) + 2.0 * k
	var ic := 16.0 * k
	overlay.draw_texture_rect(Hud.stat_icon("gold"), Rect2(Vector2(origin.x, gy), Vector2(ic, ic)), false)
	Hud.text(overlay, _bold_font(), Vector2(origin.x + ic + 6.0 * k, gy + 13.0 * k), "%d" % own_status.gold, roundi(15.0 * k), Color(1.0, 0.84, 0.4))
	# ARAM: Mayhem: the augments held, above the panel.
	var held: Array = own_status.get("augments", [])
	_augment_rows.clear()
	var side := 30.0 * k
	for i in held.size():
		var a: Dictionary = held[i]
		var r := Rect2(Vector2(origin.x + i * (side + 4.0 * k), _bar_rect.position.y - side - 6.0 * k), Vector2(side, side))
		overlay.draw_texture_rect(AugmentIcons.icon(a), r, false)
		if a.has("progress"):
			Hud.text(overlay, font, Vector2(r.position.x, r.end.y - 2.0 * k), a.progress, roundi(10.0 * k), Color.WHITE, HORIZONTAL_ALIGNMENT_RIGHT, r.size.x - 2.0 * k)
		_augment_rows.append([r, a])
	# The dragged item, under the cursor, over everything else.
	if _item_drag >= 0 and _catalog.has(inv[_item_drag]):
		overlay.draw_texture_rect(ItemIcons.icon(_catalog[inv[_item_drag]]), Rect2(mouse - I / 2.0, I), false, Color(1, 1, 1, 0.85))


## ---- Session, champion select and spectating (M2 slice 5) --------------------------------------

var _server_address := ""
var _session_save := 0.0


func _session_path() -> String:
	return "user://session.cfg"


func _load_session() -> Dictionary:
	var cfg := ConfigFile.new()
	if cfg.load(_session_path()) != OK:
		return {}
	return {"address": cfg.get_value("session", "address", ""), "token": cfg.get_value("session", "token", ""), "at": cfg.get_value("session", "at", 0.0)}


## While playing, remember the token (and when) so a restarted client can take its champion back.
func _save_session(delta: float, playing: bool) -> void:
	_session_save -= delta
	if not playing or client.is_spectator() or _session_save > 0.0 or Solo.running():
		return
	_session_save = 2.0
	var token: String = client.session_token()
	if token == "":
		return
	var cfg := ConfigFile.new()
	cfg.set_value("session", "address", _server_address)
	cfg.set_value("session", "token", token)
	cfg.set_value("session", "at", Time.get_unix_time_from_system())
	cfg.save(_session_path())


var lobby_panel: Control
var _hosting_room := 0.0                 # height of the hosting card, at its top right
var lobby_box: VBoxContainer
var _lobby_space: Control                 # where our champion shows
var _lobby_refresh := 0.0
var _lobby_ready := false
var _lobby_sig := ""                      # the lobby as last drawn (rebuilt when it changes)
var _lobby_timer: Label
var _last_lobby := {}                     # the lobby as last seen, for the loading screen
var _bring_error := ""                    # why the file to bring couldn't be read here (D83)
var _portraits_seen := 0                  # portraits rendered so far (rebuilds the scoreboard and the inspect window)


const BOT_TIERS := Solo.TIERS
const BOT_TIER_HINTS := Solo.TIER_HINTS


## The bots' tier in co-op champion select: a button per tier with its votes, the winning one
## lit, ours marked.
func _lobby_bots_row(bots: Dictionary, horde: bool) -> Control:
	var row := HBoxContainer.new()
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_theme_constant_override("separation", 8)
	var label := Label.new()
	label.text = "ALLY BOTS" if horde else "BOTS"
	label.theme_type_variation = "HeaderLabel"
	row.add_child(label)
	var votes: PackedInt32Array = bots.get("votes", PackedInt32Array())
	for i in BOT_TIERS.size():
		var b := Button.new()
		var n: int = votes[i] if i < votes.size() else 0
		b.text = BOT_TIERS[i] + ("  ·  %d" % n if n > 0 else "")
		b.toggle_mode = true
		b.button_pressed = bots.get("mine", -1) == i
		b.theme_type_variation = "PrimaryButton" if bots.get("tier", 1) == i else "Button"
		b.custom_minimum_size = Vector2(118, 36)
		b.focus_mode = Control.FOCUS_NONE
		b.tooltip_text = BOT_TIER_HINTS[i] + "\nEvery tier gets the same gold and stats: only how well it plays changes."
		var tier := i
		b.pressed.connect(func(): client.lobby_bots(tier); _lobby_refresh = 0.0)
		row.add_child(b)
	return row


func _update_lobby(delta: float, phase: String) -> void:
	if phase == "lobby" and _bring_path != "" and not _bring_sent:
		_lobby_bring(_bring_path)
		_bring_sent = true
	if phase == "lobby" and lobby_panel == null and solo.choosing(client, delta, _wait_for_forge()):
		_last_lobby = client.lobby_state()
		portraits.prepare(_match_champions(_last_lobby))
		return
	_end_forge_wait()
	if phase != "lobby":
		if lobby_panel != null or (Solo.active() and not _last_lobby.is_empty()):
			if lobby_panel != null:
				lobby_panel.queue_free()
			lobby_panel = null
			_lobby_sig = ""
			# Into the match: the loading screen reveals both teams.
			if phase in ["joining", "playing"] and not _last_lobby.is_empty():
				_show_loading(_last_lobby)
		_last_lobby = {}
		return
	if lobby_panel == null:
		lobby_panel = Control.new()
		lobby_panel.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		var margin := MarginContainer.new()
		margin.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		for side in ["left", "right", "top", "bottom"]:
			margin.add_theme_constant_override("margin_" + side, 28)
		lobby_panel.add_child(margin)
		lobby_box = VBoxContainer.new()
		lobby_box.add_theme_constant_override("separation", 14)
		margin.add_child(lobby_box)
		overlay.get_parent().add_child(lobby_panel)
	_lobby_refresh -= delta
	if _lobby_refresh > 0.0:
		return
	_lobby_refresh = 0.2
	var l: Dictionary = client.lobby_state()
	if l.is_empty():
		return
	_last_lobby = l
	var all_names: Array = Array(client.champion_names()) if l.get("pick", false) else []
	# Champions others brought are theirs (D83): not in the pick.
	var theirs_brought: Array = Array(l.get("brought_names", PackedStringArray()))
	all_names = all_names.filter(func(n): return not theirs_brought.has(n))
	portraits.prepare(Array(_match_champions(l)) + (Array(l.bench) + all_names).filter(func(n): return n != ""))
	# Ready is said once the match's champions are built here: nobody walks in half drawn.
	var left := _unbuilt(_match_champions(l))
	if _ready_held and left.is_empty():
		_ready_held = false
		client.lobby_ready(true)
	if _lobby_left != null and is_instance_valid(_lobby_left):
		_lobby_left.text = _lobby_left_text(left)
	# Hosted by a friend (or by us), nothing starts before the host is ready.
	var waits: bool = l.starts_in > 1e6
	if _lobby_timer != null and is_instance_valid(_lobby_timer):
		_lobby_timer.text = "" if waits else "%d" % ceili(l.starts_in)
	# Rebuild only when something but the countdown changed, so buttons keep their hover and
	# a click isn't lost to a rebuild.
	var sig := str(l.slots) + str(l.bench) + str(_ready_held) + str(l.get("bots", {})) \
		+ str(l.get("bring", {})) + str(l.get("bring_allowed", false)) + str(l.get("roster_error", "")) + _bring_error \
		+ str(waits) + str(_hosting_room)
	if sig == _lobby_sig:
		return
	_lobby_sig = sig
	for c in lobby_box.get_children():
		c.queue_free()
	var me := {}
	for slot in l.slots:
		if slot.you:
			me = slot

	# Top: the mode on the left, the countdown in the middle.
	var top := HBoxContainer.new()
	var titles := VBoxContainer.new()
	titles.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	titles.size_flags_stretch_ratio = 1.0
	var midgame: bool = l.get("midgame", false)
	var pick: bool = l.get("pick", false)
	var title := Label.new()
	title.text = "Join the match" if midgame else "Champion select"
	title.theme_type_variation = "TitleLabel"
	titles.add_child(title)
	var sub := Label.new()
	sub.text = "%s  ·  %s  ·  %s" % [String(l.get("mode", "")).to_upper(), "PICK" if pick else "ALL RANDOM", l.get("map", "")]
	sub.theme_type_variation = "HeaderLabel"
	titles.add_child(sub)
	top.add_child(titles)
	var clock := VBoxContainer.new()
	clock.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	clock.alignment = BoxContainer.ALIGNMENT_CENTER
	_lobby_timer = Label.new()
	_lobby_timer.text = "" if waits else "%d" % ceili(l.starts_in)
	_lobby_timer.visible = not waits
	_lobby_timer.theme_type_variation = "TitleLabel"
	_lobby_timer.add_theme_font_size_override("font_size", 46)
	_lobby_timer.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	clock.add_child(_lobby_timer)
	var until := Label.new()
	until.text = "IN PROGRESS  ·  YOU TAKE OVER A BOT'S SEAT WHEN READY" if midgame else "THE MATCH STARTS WHEN EVERYONE IS READY"
	if waits:
		until.text = "THE MATCH STARTS ONCE YOU'RE READY" if Solo.is_hosting() else "WAITING FOR THE HOST TO BE READY"
	until.theme_type_variation = "HintLabel"
	until.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	clock.add_child(until)
	top.add_child(clock)
	var right := Control.new()
	right.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right.custom_minimum_size.y = _hosting_room
	top.add_child(right)
	lobby_box.add_child(top)

	# A pick (Classic): every champion, those a teammate holds greyed out (a bot teammate's
	# can be taken in champion select: the bot gets ours).
	if pick:
		var picks := HFlowContainer.new()
		picks.alignment = FlowContainer.ALIGNMENT_CENTER
		picks.add_theme_constant_override("h_separation", 8)
		var held := {}
		for slot in l.slots:
			if slot.ally and not slot.you and (midgame or not slot.bot):
				held[slot.champion] = true
		for name in all_names:
			var b := Button.new()
			b.custom_minimum_size = Vector2(56, 56)
			b.focus_mode = Control.FOCUS_NONE
			_face_on(b, name)
			b.disabled = held.has(name) or name == me.get("champion", "")
			b.tooltip_text = ("A teammate plays %s" % name) if held.has(name) else ("Play %s" % name)
			b.pressed.connect(func(): client.lobby_take(name); _lobby_refresh = 0.0)
			picks.add_child(b)
		lobby_box.add_child(picks)
	# The bench, across the top: champions anyone on the team can swap theirs for.
	var bench := HBoxContainer.new()
	bench.visible = not pick and not midgame
	bench.alignment = BoxContainer.ALIGNMENT_CENTER
	bench.add_theme_constant_override("separation", 10)
	var bench_label := Label.new()
	bench_label.text = "BENCH" if l.bench.size() > 0 else "BENCH  ·  rerolled champions land here for the team to take"
	bench_label.theme_type_variation = "HeaderLabel"
	bench.add_child(bench_label)
	for name in l.bench:
		var b := Button.new()
		b.custom_minimum_size = Vector2(64, 64)
		b.focus_mode = Control.FOCUS_NONE
		b.tooltip_text = "Swap your champion for %s" % name
		_face_on(b, name)
		b.pressed.connect(func(): client.lobby_take(name); _lobby_refresh = 0.0)
		bench.add_child(b)
	lobby_box.add_child(bench)

	# The middle: our team, our champion large, the enemy hidden.
	var mid := HBoxContainer.new()
	mid.size_flags_vertical = Control.SIZE_EXPAND_FILL
	mid.add_theme_constant_override("separation", 24)
	lobby_box.add_child(mid)
	var ours := VBoxContainer.new()
	ours.custom_minimum_size = Vector2(320, 0)
	ours.add_theme_constant_override("separation", 8)
	var ours_head := Label.new()
	ours_head.text = "YOUR TEAM"
	ours_head.theme_type_variation = "HeaderLabel"
	ours_head.add_theme_color_override("font_color", OWN_COLOR.lightened(0.25))
	ours.add_child(ours_head)
	var enemies := 0
	for slot in l.slots:
		if slot.ally:
			ours.add_child(_lobby_card(slot, OWN_COLOR))
		else:
			enemies += 1
	mid.add_child(ours)

	var center := VBoxContainer.new()
	center.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	center.alignment = BoxContainer.ALIGNMENT_CENTER
	var splash := TextureRect.new()
	_face_in(splash, me.get("champion", ""), "full")
	splash.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	splash.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	splash.size_flags_vertical = Control.SIZE_EXPAND_FILL
	splash.custom_minimum_size = Vector2(0, 240)
	# Feathered into the backdrop: no hard rectangle around the champion.
	var feather := ShaderMaterial.new()
	feather.shader = _feather_shader()
	splash.material = feather
	# The champion stands there itself once the stage is up (`_update_backdrop`).
	_lobby_space = splash
	if stage != null:
		splash.modulate.a = 1.0 - stage.alpha
	center.add_child(splash)
	var name_label := Label.new()
	name_label.text = String(me.get("champion", "")).to_upper()
	name_label.theme_type_variation = "TitleLabel"
	name_label.add_theme_font_size_override("font_size", 40)
	name_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	center.add_child(name_label)
	var actions := HBoxContainer.new()
	actions.alignment = BoxContainer.ALIGNMENT_CENTER
	actions.add_theme_constant_override("separation", 14)
	var reroll := Button.new()
	reroll.visible = not pick
	reroll.text = "⟳  Reroll (%d)" % me.get("rerolls", 0)
	reroll.disabled = me.get("rerolls", 0) == 0
	reroll.focus_mode = Control.FOCUS_NONE
	reroll.custom_minimum_size = Vector2(150, 44)
	reroll.tooltip_text = "Trade your champion for a random one; yours goes to the bench."
	reroll.pressed.connect(func(): client.lobby_reroll(); _lobby_refresh = 0.0)
	actions.add_child(reroll)
	var ready := Button.new()
	_lobby_ready = me.get("ready", false)
	var said := _lobby_ready or _ready_held
	ready.text = "Not ready" if said else "Ready"
	ready.theme_type_variation = "Button" if said else "PrimaryButton"
	ready.custom_minimum_size = Vector2(200, 44)
	ready.focus_mode = Control.FOCUS_NONE
	ready.pressed.connect(func():
		if _lobby_ready or _ready_held:
			_ready_held = false
			client.lobby_ready(false)
		elif _unbuilt(_match_champions(client.lobby_state())).is_empty():
			client.lobby_ready(true)
		else:
			_ready_held = true
		_lobby_refresh = 0.0)
	actions.add_child(ready)
	center.add_child(actions)
	# What this computer is still building for the match. Its line is always there: nothing moves
	# when the last is done.
	_lobby_left = Label.new()
	_lobby_left.theme_type_variation = "HintLabel"
	_lobby_left.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_lobby_left.text = _lobby_left_text(left)
	center.add_child(_lobby_left)
	# Your own champion (D83), on servers that take them.
	if l.get("bring_allowed", false) and not midgame:
		center.add_child(_lobby_bring_row(l))
	if client.champion_not_offered() != "":
		var missing := Label.new()
		missing.text = "This server doesn't offer %s." % client.champion_not_offered()
		missing.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		missing.add_theme_color_override("font_color", Color(1.0, 0.78, 0.4))
		center.add_child(missing)
	if l.has("roster_error"):
		var bad := Label.new()
		bad.text = "A champion someone brought can't be loaded here, so you can't play this match:\n" + String(l.roster_error)
		bad.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		bad.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		bad.add_theme_color_override("font_color", Color(1.0, 0.45, 0.4))
		center.add_child(bad)
	# Co-op: how well the bots play (17 §9), voted; the most votes wins, a tie the easier.
	var bots: Dictionary = l.get("bots", {})
	if not bots.is_empty():
		center.add_child(_lobby_bots_row(bots, l.get("mode", "") == "Mayhem: Horde"))
	mid.add_child(center)

	var theirs := VBoxContainer.new()
	theirs.custom_minimum_size = Vector2(320, 0)
	theirs.add_theme_constant_override("separation", 8)
	var theirs_head := Label.new()
	theirs_head.text = "ENEMY TEAM"
	if l.get("mode", "") == "Mayhem: Horde":
		theirs_head.text = "THE HORDE"
	theirs_head.theme_type_variation = "HeaderLabel"
	theirs_head.add_theme_color_override("font_color", ENEMY_COLOR.lightened(0.15))
	theirs_head.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	theirs.add_child(theirs_head)
	for i in enemies:
		theirs.add_child(_lobby_card({}, ENEMY_COLOR))
	if l.get("mode", "") == "Mayhem: Horde":
		var horde_hint := Label.new()
		horde_hint.text = "Defend your Base.\n\n20 waves to win\nWave 10: Azure Warden\nWave 20: Ember Brute\nThen endless survival\n\nAugments before waves\n1, 6, 11 and 16.\nGold and XP are shared."
		horde_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		horde_hint.theme_type_variation = "HintLabel"
		theirs.add_child(horde_hint)
	mid.add_child(theirs)


static var _feather: Shader


static func _feather_shader() -> Shader:
	if _feather == null:
		_feather = Shader.new()
		_feather.code = """
shader_type canvas_item;
void fragment() {
	vec4 c = texture(TEXTURE, UV);
	vec2 d = (UV - vec2(0.5, 0.48)) * vec2(2.0, 1.85);
	c.a *= 1.0 - smoothstep(0.62, 1.0, length(d));
	COLOR = c;
}
"""
	return _feather


## Bring your own champion (D83): a menu of the champions saved in the creator (and any other
## file), and what the server made of the one brought.
func _lobby_bring_row(l: Dictionary) -> Control:
	var box := VBoxContainer.new()
	box.alignment = BoxContainer.ALIGNMENT_CENTER
	box.add_theme_constant_override("separation", 4)
	var row := HBoxContainer.new()
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_theme_constant_override("separation", 10)
	var menu := MenuButton.new()
	menu.text = "Bring your champion…"
	menu.flat = false
	menu.focus_mode = Control.FOCUS_NONE
	menu.custom_minimum_size = Vector2(220, 40)
	menu.tooltip_text = "Play a champion you made in the creator. The server checks it, and everyone in the match gets it."
	var files := _saved_champions()
	var popup := menu.get_popup()
	for i in files.size():
		popup.add_item(files[i].get_file().get_basename().get_basename().replace("_", " ").capitalize(), i)
	if not files.is_empty():
		popup.add_separator()
	popup.add_item("Another file…", files.size())
	popup.id_pressed.connect(func(id: int):
		if id < files.size():
			_lobby_bring(files[id])
		else:
			_lobby_bring_dialog())
	row.add_child(menu)
	var st: Dictionary = l.get("bring", {})
	if not st.is_empty():
		var stop := Button.new()
		stop.text = "Stop"
		stop.focus_mode = Control.FOCUS_NONE
		stop.custom_minimum_size = Vector2(70, 40)
		stop.tooltip_text = "Don't bring it in the next champion selects (reroll to give it up in this one)."
		stop.pressed.connect(func(): _lobby_bring(""))
		row.add_child(stop)
	box.add_child(row)
	var note := Label.new()
	note.theme_type_variation = "HintLabel"
	note.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	note.custom_minimum_size = Vector2(380, 0)
	if _bring_error != "":
		note.text = "Couldn't read that file: " + _bring_error
		note.add_theme_color_override("font_color", Color(1.0, 0.45, 0.4))
	elif st.is_empty():
		note.text = "Champions you save in the creator can play here."
	elif String(st.refusal) != "":
		note.text = "The server refused it: " + String(st.refusal)
		note.add_theme_color_override("font_color", Color(1.0, 0.45, 0.4))
	elif st.taken:
		note.text = "Playing your own champion. You bring it again in the next champion select."
		note.add_theme_color_override("font_color", Color(0.45, 0.85, 0.5))
	elif float(st.have) >= 1.0:
		note.text = "The server is checking it…"
	else:
		note.text = "Sending it to the server… %d%%" % roundi(float(st.have) * 100.0)
	box.add_child(note)
	return box


## The champion files saved in the creator (`user://champions`), newest first.
func _saved_champions() -> Array:
	var dir := "user://champions"
	var out := []
	if not DirAccess.dir_exists_absolute(dir):
		return out
	for f in DirAccess.get_files_at(dir):
		if f.ends_with(".champion.ron"):
			out.append(ProjectSettings.globalize_path(dir.path_join(f)))
	out.sort_custom(func(a, b): return FileAccess.get_modified_time(a) > FileAccess.get_modified_time(b))
	return out


func _lobby_bring(path: String) -> void:
	_bring_error = client.lobby_bring(path)
	_lobby_refresh = 0.0


func _lobby_bring_dialog() -> void:
	var d := FileDialog.new()
	d.file_mode = FileDialog.FILE_MODE_OPEN_FILE
	d.access = FileDialog.ACCESS_FILESYSTEM
	d.current_dir = ProjectSettings.globalize_path("user://champions")
	d.filters = PackedStringArray(["*.champion.ron ; Champion files"])
	d.file_selected.connect(func(p: String): _lobby_bring(p); d.queue_free())
	d.canceled.connect(d.queue_free)
	lobby_panel.add_child(d)
	d.popup_centered(Vector2i(800, 520))


var _ready_held := false                  # Ready pressed, and said once the champions are built
var _lobby_left: Label                    # which aren't


## Our team's by name; the others' champions are hidden until the match.
func _lobby_left_text(left: PackedStringArray) -> String:
	if left.is_empty():
		return ""
	var ours := PackedStringArray()
	for slot in _last_lobby.get("slots", []):
		if slot.ally and left.has(slot.champion) and not ours.has(slot.champion):
			ours.append(slot.champion)
	if ours.size() < left.size():
		ours.append("the other team's champions")
	return ("Ready as soon as this computer has built %s" if _ready_held else "This computer is building %s") % _and_list(ours)


var _forge_wait: CanvasLayer              # forge_screen.gd over a match against bots being set up
var _forge_skip := false                  # …and the player would rather start without the rest


## In a match against bots nobody else waits, so it starts once its champions are built, behind
## the forge screen: whether it has to wait. We stay in champion select meanwhile, connected; the
## server starts by itself after a minute there, and the loading screen waits on.
func _wait_for_forge() -> bool:
	var l: Dictionary = client.lobby_state()
	if _forge_skip or not solo.settled(l):
		return false
	var names := _match_champions(l)
	var left := _unbuilt(names)
	if _forge_wait == null:
		if left.is_empty():
			return false
		_forge_wait = CanvasLayer.new()
		_forge_wait.layer = 90
		add_child(_forge_wait)
		var screen = ForgeScreen.new()
		screen.add_to_group("forge_screen")
		screen.art_root = _art_root()
		screen.ready_for = _model_ready
		screen.portraits = portraits
		screen.colors = CHAMPION_COLORS
		screen.skipped.connect(func():
			_forge_skip = true
			_end_forge_wait())
		screen.cancelled.connect(_leave)
		_forge_wait.add_child(screen)
		screen.watch(names)
	return not left.is_empty()


func _end_forge_wait() -> void:
	if _forge_wait != null:
		_forge_wait.get_child(0).leave()
		_forge_wait = null


## A champion's portrait of `kind` in `face`: now, or in its place once it's drawn (`_on_portrait`).
func _face_in(face: TextureRect, champion: String, kind: String) -> void:
	face.texture = portraits.portrait(champion, kind)
	if face.texture == null and champion != "":
		face.set_meta("face", [champion, kind])
		face.add_to_group("awaited_faces")


## …and on a button, two letters of the name until then.
func _face_on(b: Button, champion: String) -> void:
	b.expand_icon = true
	b.icon = portraits.portrait(champion, "bust")
	b.text = "" if b.icon != null else champion.left(2)
	if b.icon == null:
		b.set_meta("face", [champion, "bust"])
		b.add_to_group("awaited_faces")


## A portrait arrived: it goes in its place wherever it's awaited, and nothing else moves.
func _on_portrait(champion: String) -> void:
	_portraits_seen += 1
	for face in get_tree().get_nodes_in_group("awaited_faces"):
		var what: Array = face.get_meta("face")
		if what[0] != champion:
			continue
		face.remove_from_group("awaited_faces")
		var shot: Texture2D = portraits.portrait(champion, what[1])
		if face is Button:
			face.icon = shot
			face.text = "" if shot != null else face.text
		else:
			face.texture = shot


## One champion-select slot: the champion's portrait, its name, who plays it, and whether
## they're ready; ours has a gold rim. An empty slot is a hidden enemy.
func _lobby_card(slot: Dictionary, team: Color) -> Control:
	var hidden := slot.is_empty()
	var you: bool = slot.get("you", false)
	var card := PanelContainer.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color(0.12, 0.1, 0.06, 0.92) if you else Color(0.05, 0.065, 0.085, 0.88)
	sb.border_color = Color(0.78, 0.65, 0.38) if you else Color(0.16, 0.18, 0.22)
	sb.set_border_width_all(1)
	if hidden:
		sb.border_width_right = 4
	else:
		sb.border_width_left = 4
	sb.set_corner_radius_all(4)
	sb.set_content_margin_all(6)
	card.add_theme_stylebox_override("panel", sb)
	if not you:
		sb.border_color = team.darkened(0.35)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	card.add_child(row)
	var face := TextureRect.new()
	face.custom_minimum_size = Vector2(64, 64)
	face.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	face.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	if not hidden:
		_face_in(face, slot.champion, "bust")
	if face.texture == null:
		# A hidden enemy (or a portrait still rendering, over it): a dark silhouette with a mark.
		var shade := ColorRect.new()
		shade.color = Color(0.09, 0.1, 0.13)
		shade.custom_minimum_size = Vector2(64, 64)
		var q := Label.new()
		q.text = "?" if hidden else String(slot.champion).left(1)
		q.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		q.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		q.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		q.add_theme_font_size_override("font_size", 26)
		q.add_theme_color_override("font_color", Color(0.4, 0.43, 0.5))
		shade.add_child(q)
		face.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		shade.add_child(face)
		row.add_child(shade)
	else:
		row.add_child(face)
	var names := VBoxContainer.new()
	names.alignment = BoxContainer.ALIGNMENT_CENTER
	names.add_theme_constant_override("separation", -2)
	names.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var champ := Label.new()
	champ.text = "Hidden" if hidden else (slot.champion if slot.champion != "" else "Loading…")
	champ.add_theme_font_override("font", _bold_font())
	champ.add_theme_font_size_override("font_size", 17)
	if you:
		champ.add_theme_color_override("font_color", Color(1.0, 0.88, 0.6))
	elif hidden:
		champ.add_theme_color_override("font_color", Color(0.45, 0.48, 0.54))
	names.add_child(champ)
	var who := Label.new()
	if hidden:
		who.text = "Picking…"
	else:
		who.text = "You" if you else ("Bot" if slot.bot else "Player %d" % slot.player)
		if slot.get("brought", false):
			who.text += "   ·   their own" if not you else "   ·   your own"
		if you and not _last_lobby.get("pick", false):
			who.text += "   ·   %d reroll%s" % [slot.rerolls, "" if slot.rerolls == 1 else "s"]
	who.theme_type_variation = "HintLabel"
	names.add_child(who)
	row.add_child(names)
	if not hidden and slot.ready:
		var check := Label.new()
		check.text = "READY"
		check.theme_type_variation = "HeaderLabel"
		check.add_theme_color_override("font_color", Color(0.45, 0.85, 0.5))
		row.add_child(check)
	return card


## ---- The loading screen -----------------------------------------------------------------------
## Between champion select and the match: both teams' champions as tall cards, ours on top,
## until the map is built (a few seconds at most), then it fades.

var loading_panel: Control
var _loading_age := 0.0
const LOADING_MIN_S := 3.0
const LOADING_REST_S := 12.0              # …that long for the other champions still being built
const LOADING_OWN_S := 45.0               # …and that long for ours; then a stand-in plays
var _loading_names := PackedStringArray() # the match's champions
var _loading_tip: Label
var _loading_bar: ProgressBar


## How far the match behind the loading screen is: the map, those on it, the last touches.
func _loading_part() -> float:
	if not _map_built:
		return 0.75 * _pace.progress if _pace != null else 0.0
	if not _settled:
		var there := remote_bodies.size()
		return 0.75 + 0.2 * there / maxf(there + _bodies_left, 1.0)
	return 0.95 if shopkeepers != null and shopkeepers.setting_up() else 1.0


## Everything there, and drawn a few times behind the screen: what the graphics card has to
## prepare for it is done before anyone looks.
func _loading_done(delta: float) -> bool:
	if not _settled:
		return false
	_settled_s += delta
	return _settled_s >= 0.3 and (_loading_part() >= 1.0 or _loading_age >= LOADING_REST_S)


func _show_loading(l: Dictionary) -> void:
	if loading_panel != null:
		loading_panel.queue_free()
	_loading_age = 0.0
	_loading_names = _match_champions(l)
	_ready_held = false
	_loading_late = false
	loading_panel = Control.new()
	loading_panel.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	loading_panel.mouse_filter = Control.MOUSE_FILTER_STOP
	var v := VBoxContainer.new()
	v.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	v.alignment = BoxContainer.ALIGNMENT_CENTER
	v.add_theme_constant_override("separation", 18)
	loading_panel.add_child(v)
	var title := Label.new()
	title.text = "  ·  ".join([String(l.get("map", "")).to_upper(), String(l.get("mode", "")).to_upper()].filter(func(t): return t != ""))
	title.theme_type_variation = "TitleLabel"
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	v.add_child(title)
	for ally in [true, false]:
		var row := HBoxContainer.new()
		row.alignment = BoxContainer.ALIGNMENT_CENTER
		row.add_theme_constant_override("separation", 14)
		for slot in l.slots:
			if slot.ally == ally:
				row.add_child(_loading_card(slot, OWN_COLOR if ally else ENEMY_COLOR))
		v.add_child(row)
	var tip := Label.new()
	tip.text = "Loading the map…"
	tip.theme_type_variation = "HintLabel"
	tip.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_loading_tip = tip
	v.add_child(tip)
	_loading_bar = ProgressBar.new()
	_loading_bar.max_value = 1.0
	_loading_bar.step = 0.0
	_loading_bar.show_percentage = false
	_loading_bar.custom_minimum_size = Vector2(420, 6)
	_loading_bar.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	for look in [["background", Color(1, 1, 1, 0.13)], ["fill", Color(0.78, 0.65, 0.38)]]:
		var sb := StyleBoxFlat.new()
		sb.bg_color = look[1]
		sb.set_corner_radius_all(3)
		_loading_bar.add_theme_stylebox_override(look[0], sb)
	v.add_child(_loading_bar)
	if not client.is_spectator():
		v.add_child(hints.keys_row(settings))
		var goals: PackedStringArray = hints.goal_lines(l.get("mode", ""))
		var modes: PackedStringArray = hints.mode_lines(l.get("mode", ""), client.draft_points("Horde" in l.get("mode", "")))
		if not goals.is_empty() and not modes.is_empty():
			goals = ["Walk with your minions, break the turrets in order, then the Base. When it falls, you win."]
		var steps := goals.size() if modes.is_empty() else 0
		goals.append_array(modes)
		if not goals.is_empty():
			var says := VBoxContainer.new()
			says.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
			says.add_theme_constant_override("separation", 4)
			for i in goals.size():
				var one := Label.new()
				one.text = "%d.  %s" % [i + 1, goals[i]] if i < steps else goals[i]
				one.add_theme_font_size_override("font_size", 17)
				one.add_theme_color_override("font_color", Color(1.0, 0.88, 0.6))
				says.add_child(one)
			v.add_child(says)
	overlay.get_parent().add_child(loading_panel)


## A match that's joined as it runs (coming back to one, watching one, a practice duel) had no
## champion select before it: the screen shows who's in it once the server has said so.
var _loading_late := false

func _load_late() -> void:
	var rows: Array = client.scoreboard()
	if loading_panel != null and (rows.is_empty() or not _loading_names.is_empty()):
		return
	var slots := []
	for r in rows:
		slots.append({"champion": r.champion, "ally": r.ally, "you": r.you and not client.is_spectator(), "bot": r.bot, "player": slots.size() + 1})
	var age := _loading_age if loading_panel != null else 0.0
	_show_loading({"mode": client.game_type(), "slots": slots})
	_loading_age = age
	_loading_late = true


func _loading_card(slot: Dictionary, team: Color) -> Control:
	var card := PanelContainer.new()
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color(0.04, 0.05, 0.07, 0.95)
	sb.border_color = Color(0.78, 0.65, 0.38) if slot.you else team.darkened(0.25)
	sb.set_border_width_all(2 if slot.you else 1)
	sb.border_width_bottom = 4
	sb.set_corner_radius_all(4)
	card.add_theme_stylebox_override("panel", sb)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 2)
	card.add_child(v)
	var face := TextureRect.new()
	# Two rows of five fill the window, whatever its size.
	var tall := clampf(minf((overlay.size.y - 310.0) / 2.0 - 50.0, (overlay.size.x - 200.0) / 5.0 * 1.4), 150.0, 420.0)
	face.custom_minimum_size = Vector2(tall / 1.4, tall)
	face.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	face.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	_face_in(face, slot.champion, "full")
	v.add_child(face)
	var champ := Label.new()
	champ.text = slot.champion
	champ.add_theme_font_override("font", _bold_font())
	champ.add_theme_font_size_override("font_size", 16)
	champ.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	if slot.you:
		champ.add_theme_color_override("font_color", Color(1.0, 0.88, 0.6))
	v.add_child(champ)
	var who := Label.new()
	who.text = "You" if slot.you else ("Bot" if slot.bot else "Player %d" % slot.player)
	who.theme_type_variation = "HintLabel"
	who.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	v.add_child(who)
	return card


func _update_loading(delta: float) -> void:
	if client.phase() == "playing" and (not _map_built if loading_panel == null else _loading_late):
		_load_late()
	# The HUD waits behind the loading screen, and comes up as it fades.
	overlay.modulate.a = 1.0 if loading_panel == null else 1.0 - loading_panel.modulate.a
	if loading_panel == null:
		return
	_loading_age += delta
	# (A player coming back is let in at once; a watcher has the time to see who's in it.)
	var least := 0.0 if _loading_late and not client.is_spectator() else LOADING_MIN_S
	var done := _loading_done(delta) and _loading_age >= least
	# (The bar isn't full while the screen still has a moment to stay.)
	_loading_bar.value = move_toward(_loading_bar.value, minf(_loading_part(), _loading_age / maxf(least, 0.1)), delta * 2.0)
	# The champions not built yet are waited for, ours the longest; the rest are stand-ins until
	# they are (`_swap_stand_ins`).
	var left := _unbuilt(_loading_names) if loading_panel.modulate.a >= 1.0 else PackedStringArray()
	if not left.is_empty():
		var ours := left[0] == _loading_names[0]
		if not _forge_skip or ours:
			done = done and _loading_age >= (LOADING_OWN_S if ours else LOADING_REST_S)
	if not _map_built:
		_loading_tip.text = "Loading the map…"
	elif not left.is_empty():
		_loading_tip.text = "Building %s…" % _and_list(left)
	else:
		_loading_tip.text = "Ready" if _settled and _loading_bar.value >= 1.0 else "Bringing everyone in…"
	if done:
		loading_panel.modulate.a -= delta / 0.4
		if loading_panel.modulate.a <= 0.0:
			loading_panel.queue_free()
			loading_panel = null


var spectate_target := -1


func _spectate_next() -> void:
	var ids := []
	for id in remote_info:
		if remote_info[id].champion != "" and remote_info[id].kind == "champion":
			ids.append(id)
	ids.sort()
	if ids.is_empty():
		return
	var i := ids.find(spectate_target)
	spectate_target = ids[(i + 1) % ids.size()]


## Spectators follow a champion (N: the next one), or look at the middle of the map.
func _update_spectator_camera() -> void:
	if not remote_info.has(spectate_target):
		spectate_target = -1
		_spectate_next()
	var target: Vector2 = _map_geo.size / 2.0
	if remote_info.has(spectate_target):
		target = remote_info[spectate_target].pos
	if _shot_look != null:
		target = _shot_look
	_place_camera(_to_world(target))


## ---- Start menu, pause menu, remembered servers --------------------------------------------------
## The start menu picks a server and how to join it. Servers that were joined are remembered in
## `user://servers.cfg` with their game type, most recent first, so playing again is one click.
## Esc opens a small menu to leave the server (back to the start menu) at any time.

static var servers_path := "user://servers.cfg"
const MAX_SERVERS := 10
const JOIN_MODES := ["Play", "Spectate", "Blind playtest"]

static var _back_to_menu := false       # leaving a server reloads the scene into the menu
var menu_panel: Control                 # front.gd, while a menu page is up
var menu_address: LineEdit
var _menu_mode := 0                     # index into JOIN_MODES
var _menu_champion := ""                # "" = the server picks
var _remembered := false                # this connection's server is saved in the list
var _last_phase_seen := ""
var pause_panel: PanelContainer
var _pause_says: Label
var _back_to_pause := false             # the settings were opened from it, in a match that pauses
var match_pause := preload("res://scripts/match_pause.gd").new()
var connecting_panel: PanelContainer
var connecting_label: Label
var connecting_trust: Button
var connecting_get: Button              # "Get MFTR x": a server on a newer version turned us away
var updates: Node                       # updates.gd: is a newer release out?
var _update_check := true               # `--no-update-check`: don't ask GitHub
var menu_update: VBoxContainer          # the start menu's "newer release" notice
var menu_update_label: Label
var _update_status := ""                # what the update is doing (Windows), or why it stopped
var _update_failed := false             # then the buttons offer the download instead
var _update_at_once := false            # `--update-now`: press Update as soon as it's offered (testing)


func _load_servers() -> Array:
	var cfg := ConfigFile.new()
	if cfg.load(servers_path) != OK:
		return []
	return cfg.get_value("servers", "list", [])


func _load_menu_choices() -> void:
	var cfg := ConfigFile.new()
	if cfg.load(servers_path) == OK:
		_menu_mode = cfg.get_value("menu", "mode", 0)
		_menu_champion = cfg.get_value("menu", "champion", "")


## The list, and with `choices` the menu's join mode and champion too.
func _save_servers(list: Array, choices := false) -> void:
	var cfg := ConfigFile.new()
	cfg.load(servers_path)
	cfg.set_value("servers", "list", list.slice(0, MAX_SERVERS))
	if choices:
		cfg.set_value("menu", "mode", _menu_mode)
		cfg.set_value("menu", "champion", _menu_champion)
	cfg.save(servers_path)


## Once a server answers (champion select or a welcome), put it first in the list.
func _remember_server() -> void:
	if _remembered or Solo.running() or (practice != null and practice.running()):
		return
	var game: String = client.game_type()
	if game == "":
		return
	_remembered = true
	var list := _load_servers().filter(func(e): return e.get("address", "") != _server_address)
	list.push_front({"address": _server_address, "game": game, "queue": _picked_queue, "at": Time.get_unix_time_from_system()})
	_save_servers(list)


func _forget_server(address: String) -> void:
	_save_servers(_load_servers().filter(func(e): return e.get("address", "") != address))


func _ago(at: float) -> String:
	var s := Time.get_unix_time_from_system() - at
	if s < 120.0:
		return "just now"
	if s < 7200.0:
		return "%d min ago" % int(s / 60.0)
	if s < 172800.0:
		return "%d h ago" % int(s / 3600.0)
	return "%d days ago" % int(s / 86400.0)


func _panel(width: float) -> Array:
	var panel := PanelContainer.new()
	panel.custom_minimum_size = Vector2(width, 0)
	var margin := MarginContainer.new()
	for side in ["left", "right", "top", "bottom"]:
		margin.add_theme_constant_override("margin_" + side, 20)
	panel.add_child(margin)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	margin.add_child(v)
	overlay.get_parent().add_child(panel)
	return [panel, v]


func _center(panel: Control) -> void:
	panel.position = ((overlay.size - panel.size) / 2.0).max(Vector2.ZERO)


## Down the left like the menu's pages: the champion stands on the right.
func _place_left(panel: Control) -> void:
	panel.position = Vector2(minf(clampf(overlay.size.x * 0.055, 48.0, 150.0), maxf(0.0, overlay.size.x - panel.size.x)), maxf(0.0, (overlay.size.y - panel.size.y) / 2.0))


## The front end (front.gd), on its home page or on `page`, saying `error` if there's one.
func _show_menu(error: String, page := "") -> void:
	# Back from the creator's Test: stop the practice server and reopen the creator on it.
	if practice != null and practice.running():
		practice.stop()
		if _practice_bench.is_empty():
			_creator_load = _practice_file
		_open_creator.call_deferred()
		return
	solo.stop()
	var drawn := _drawn
	_drawn = ""
	if drawn != "" and page == "" and error == "":
		# Back from playing a map out of the map editor: to it again.
		_editor_map = drawn
		_open_map_editor.call_deferred()
		return
	print("MFTR: start menu")
	if menu_panel != null:
		menu_panel.queue_free()
	menu_panel = preload("res://scripts/front.gd").new()
	menu_panel.setup(self, stage)
	menu_panel.error = error
	if page == "" and _menu_page != "":
		page = _menu_page
		_menu_page = ""
	if page != "" and (page != "result" or not _last_match.is_empty()):
		menu_panel.first = page
	overlay.get_parent().add_child(menu_panel)
	if _menu_auto_join and _load_servers().size() > 0:
		_menu_auto_join = false
		var last: Dictionary = _load_servers()[0]
		_auto_queue_key = last.get("queue", "")
		await get_tree().create_timer(1.0).timeout
		_menu_join(last.get("address", ""))


func _close_menu() -> void:
	if menu_panel != null:
		menu_panel.queue_free()
		menu_panel = null


## A newer release is out (updates.gd): say so at the top of the start menu. On Windows with an
## Update button (the game installs it and restarts); on macOS with its download (the browser
## fetches the archive); Linux players update through their package manager or the flake, so they
## get its release page. Filled when the menu opens, and again when the check answers.
func _fill_update_notice() -> void:
	if menu_update == null or not is_instance_valid(menu_update):
		return
	for c in menu_update.get_children():
		c.queue_free()
	var version: String = updates.newer_version()
	if version == "":
		return
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	var text := Label.new()
	text.text = "MFTR %s is out (you have %s)." % [version, MftrRelease.current()]
	if not MftrRelease.offers_download():
		text.text += " Update it through your package manager or the flake."
	if _update_status != "":
		text.text += "\n" + _update_status
	text.theme_type_variation = "HeaderLabel"
	text.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(text)
	menu_update_label = text
	var get := Button.new()
	get.theme_type_variation = "PrimaryButton"
	if _self_update():
		get.text = "Update"
		get.tooltip_text = "Download MFTR %s, install it over this one and restart (your settings stay)" % version
		get.pressed.connect(func():
			get.disabled = true
			_update_now(PackedStringArray()))
	else:
		var url: String = updates.info["download"] if MftrRelease.offers_download() else updates.info["page"]
		get.text = "Download" if MftrRelease.offers_download() else "Release Page"
		get.tooltip_text = url
		get.pressed.connect(func(): OS.shell_open(url))
	row.add_child(get)
	menu_update.add_child(row)
	menu_update.add_child(HSeparator.new())


## Whether the newer release installs itself here (Windows), and the last try didn't fail.
func _self_update() -> bool:
	return updates.can_update_itself() and not _update_failed


## Install the newer release and restart into it with `args` (the server to join again).
func _update_now(args: PackedStringArray) -> void:
	_update_status = ""
	var err: String = await updates.update_now(args)
	if err != "":
		_update_failed = true
		_fill_update_notice()


func _on_update_progress(text: String) -> void:
	_update_status = text
	if menu_update_label != null and is_instance_valid(menu_update_label):
		var version: String = updates.newer_version()
		menu_update_label.text = "MFTR %s is out (you have %s).\n%s" % [version, MftrRelease.current(), text]


## Whether `version` (the one a server turned us away for) installs itself here: the newest
## release, on Windows. A server on an older one than the newest gets the download instead.
func _installs_itself(version: String) -> bool:
	return version != "" and version == updates.newer_version() and _self_update()


func _on_connecting_get() -> void:
	var newer := _release_to_get()
	if _installs_itself(newer):
		_update_now(PackedStringArray([_server_address]))
	else:
		OS.shell_open(_link_to(newer))


## Where to get `version`: its download on Windows and macOS, its release page on Linux.
func _link_to(version: String) -> String:
	return MftrRelease.download_link(version) if MftrRelease.offers_download() else MftrRelease.release_page(version)


## The release to get to play on the server that just turned us away for our version: the one it
## runs when that's newer (servers from 0.17 on say), else the newest release when it's newer
## than ours. Empty when there's none (the server is the one behind).
func _release_to_get() -> String:
	if not client.version_mismatch():
		return ""
	var theirs: String = client.server_release()
	if theirs != "":
		return theirs if MftrRelease.is_newer(theirs) else ""
	return updates.newer_version()


## The champion creator (20, CR3), over everything; closing it brings the menu back. A champion
## it saves is registered here, so it can be picked and its model forged.
func _open_creator(file := "", by_hand := false) -> void:
	if file == "":
		file = _creator_load
	_creator_load = ""                       # once: the next new champion starts from nothing
	_close_menu()
	var screen: Control = preload("res://scripts/creator.gd").new()
	screen.add_to_group("editors")
	screen.setup(_art_root())
	if _creator_yaw != INF:
		screen._yaw = _creator_yaw
	if _creator_zoom > 0.0:
		screen._zoom = _creator_zoom
	overlay.get_parent().add_child(screen)
	if file != "":
		screen.call_deferred("load_file", file)
	if by_hand:
		screen.call_deferred("offer", file)
	if not _practice_bench.is_empty() and file == "":
		screen.call_deferred("go_on", _practice_bench)
	_practice_bench = {}
	if _creator_step != "":
		screen.call_deferred("_show_step", _creator_step)
	_creator_step = ""
	if _creator_brush != "":
		await get_tree().create_timer(1.0).timeout
		var parts := _creator_brush.split(":")
		var xy := parts[1].split(",")
		screen.paint_at_fraction(parts[0], Vector2(float(xy[0]), float(xy[1])), int(parts[2]) if parts.size() > 2 else -1)
	if _creator_sculpt != "":
		await get_tree().create_timer(1.0).timeout
		var sp := _creator_sculpt.split(":")
		var sxy := sp[1].split(",")
		screen.sculpt_at_fraction(sp[0], Vector2(float(sxy[0]), float(sxy[1])))
	if _creator_random_face >= 0:
		await get_tree().create_timer(0.5).timeout
		screen.random_face(_creator_random_face)
	if _creator_feature != "":
		await get_tree().create_timer(1.0).timeout
		var fp := _creator_feature.split(":")
		var a := fp[1].split(",")
		var b := fp[2].split(",")
		screen.feature_at_fraction(fp[0], Vector2(float(a[0]), float(a[1])), Vector2(float(b[0]), float(b[1])), 8, fp.size() > 3 and fp[3] == "hold")
	if _creator_scroll > 0:
		await get_tree().create_timer(0.8).timeout
		screen.scroll_panel(_creator_scroll)
	if _creator_life != "":
		var lp := _creator_life.split(",")
		screen.hold_eyes(Vector3(float(lp[0]), float(lp[1]) if lp.size() > 1 else 0.0, float(lp[2]) if lp.size() > 2 else 0.0))
	if _creator_body != "":
		await get_tree().create_timer(1.0).timeout
		# Several drags, one after another: `size:…;move:…`.
		for drag in _creator_body.split(";"):
			var bp := drag.split(":")
			var ba := bp[1].split(",")
			var bb := bp[2].split(",")
			screen.feature_at_fraction(bp[0], Vector2(float(ba[0]), float(ba[1])), Vector2(float(bb[0]), float(bb[1])), 8, bp.size() > 3 and bp[3] == "hold", "body")
	screen.saved.connect(func(_path): champion_models.clear())
	screen.test.connect(func(path: String, champion: String):
		_practice_bench = screen.bench()
		_start_practice(path, champion))
	screen.closed.connect(func(): _show_menu("", "workshop"))
	if _shot_path != "":
		await get_tree().create_timer(maxf(_shot_at, 1.5)).timeout
		get_viewport().get_texture().get_image().save_png(_shot_path)
		print("MFTR: saved screenshot to ", _shot_path)
		get_tree().quit()


## The creator's Test (20 §10): a practice duel for `champion` on a server in this process.
func _start_practice(path: String, champion: String) -> void:
	if practice == null:
		practice = MftrPractice.create()
	var address: String = practice.start(path)
	if address == "":
		if _practice_bench.is_empty():
			_creator_load = path
		_open_creator()
		return
	_practice_file = path
	_menu_champion = champion
	client.set_spectate(false)
	client.set_champion(champion)
	MftrModel.forge_first(PackedStringArray([champion]))
	_connect(address)
	if _practice_leave > 0.0:
		get_tree().create_timer(_practice_leave).timeout.connect(_leave)


## ---- Play vs bots (13 §9) -----------------------------------------------------------------------

var solo                                # solo.gd: the choices and the match server
var solo_panel: PanelContainer          # "Setting up your match…", until the loading screen
static var _menu_return := ""           # the page the menu comes back on after a match
var _solo_start := false                # `--solo [MODE[:TIER[:CHAMPION]]]`
static var _solo_started := false       # …done already (it survives the leave's reload)
var _menu_page := ""                    # `--menu-page NAME`, `--play-screen`: the page the menu opens on
static var _last_match := {}            # how our last match went, for the menu's result page
var _match_s := 0.0                     # how long we've been playing it


## The menu shows it after this scene is gone, items and all.
func _keep_last_match(won: bool) -> void:
	_last_match = {"won": won, "title": "VICTORY" if won else "DEFEAT", "rows": client.scoreboard(), "items": _catalog.duplicate(),
		"what": solo.summary(), "seconds": _match_s, "champion": own_champion,
		"horde": horde_status.duplicate()}
static var roster := PackedStringArray()  # the game's own champions (files add to the client's)
static var splash := Splashes.roll()    # what MFTR stands for today
static var _menu_notice := ""           # what the menu says when we're back in it
static var _menu_notice_log := false    # …about a match server that died: offer its log


func _start_solo(for_friends := false) -> void:
	_close_menu()
	var err: String = solo.start(for_friends)
	if err != "":
		_show_menu(err, "host" if for_friends else "")
		return
	var made := _panel(420)
	solo_panel = made[0]
	var v: VBoxContainer = made[1]
	var title := Label.new()
	title.text = "Opening your game to friends…" if for_friends else "Setting up your match…"
	title.theme_type_variation = "TitleLabel"
	v.add_child(title)
	var what := Label.new()
	what.text = solo.summary()
	what.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	what.theme_type_variation = "HintLabel"
	v.add_child(what)
	var cancel := Button.new()
	cancel.text = "Cancel"
	cancel.pressed.connect(_leave)
	v.add_child(cancel)
	await get_tree().process_frame
	if solo_panel != null:
		_place_left(solo_panel)


var _hosting_card                        # hosting.gd, in champion select
var _pause_card                          # …and in the match's menu
var _hosting_badge: Label


## While we host for friends, the screen says so: champion select with the address and how to
## stop, the match with a line, and its menu with both.
func _update_hosting(phase: String) -> void:
	var on: bool = Solo.is_hosting()
	var badge: bool = on and phase in ["joining", "playing"]
	if badge and _hosting_badge == null:
		_hosting_badge = Hosting.badge()
		overlay.get_parent().add_child(_hosting_badge)
	elif not badge and _hosting_badge != null:
		_hosting_badge.queue_free()
		_hosting_badge = null
	if not on or lobby_panel == null:
		_hosting_card = null             # it goes with the panel
		return
	if _hosting_card == null or not is_instance_valid(_hosting_card):
		_hosting_card = Hosting.new()
		_hosting_card.setup(self)
		_hosting_card.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT)
		_hosting_card.grow_horizontal = Control.GROW_DIRECTION_BEGIN
		lobby_panel.add_child(_hosting_card)
	_hosting_card.offset_right = -28
	_hosting_card.offset_top = 20
	_hosting_card.offset_left = -28 - clampf(lobby_panel.size.x * 0.3, 320.0, 430.0)
	var here: int = _last_lobby.get("slots", []).filter(func(x): return not x.bot).size()
	_hosting_card.friends(maxi(0, here - 1))
	# Champion select makes room for it above the other team.
	_hosting_room = _hosting_card.size.y


## Our match server listens: join it, as ourselves.
func _join_solo(address: String) -> void:
	client.set_spectate(false)
	client.set_champion("")
	blind_enabled = false
	_connect(address)


## Our match server ended without being told to.
func _on_solo_lost(why: String) -> void:
	push_warning("MFTR: the match server ended: %s" % why)
	if Solo.hosting and "is taken" in why:
		# Another port is as good, and the Join page asks on this many.
		var taken := Solo.port
		Solo.port = MftrLan.port() + (Solo.port - MftrLan.port() + 1) % MftrLan.ports()
		_menu_return = "host"
		_leave_with("Port %d is in use by another program on this computer, perhaps another server. Press Host again to use port %d instead." % [taken, Solo.port])
		return
	if Solo.hosting:
		_menu_return = "host"
	_leave_with("The match is over: the part of the game that runs it stopped working (%s). You can start another right away." % why)
	_menu_notice_log = true


## The map editor (12), over everything; closing it brings the menu back.
func _open_map_editor(file := "", by_hand := false) -> void:
	if file == "":
		file = _editor_map
	_editor_map = ""
	_close_menu()
	var editor: Control = preload("res://scripts/map_editor.gd").new()
	editor.add_to_group("editors")
	editor.season_choice = settings.season
	editor.hemisphere = settings.hemisphere
	overlay.get_parent().add_child(editor)
	if _dev_overlay != "":
		editor.call_deferred("set_overlay_file", _dev_overlay)
	if _editor_actual:
		editor.call_deferred("show_actual_view", _editor_angle)
	if file != "":
		editor.call_deferred("open_map", file)
	if by_hand:
		editor.call_deferred("offer", file)
	editor.closed.connect(func(): _show_menu("", "workshop"))
	editor.play.connect(func(path: String, kind: String):
		if solo.map != path:
			if Solo.mode_info(solo.mode).kind != kind:
				solo.mode = kind
			solo.map = path
		_drawn = path
		_start_solo())


func _menu_join(address: String) -> void:
	address = address.strip_edges()
	if address == "":
		return
	client.set_spectate(_menu_mode == 1)
	blind_enabled = _menu_mode == 2
	client.set_champion(_menu_champion)
	_save_servers(_load_servers(), true)
	_close_menu()
	_connect(address)


## While the server hasn't answered: where we're connecting, why it fails, and a way back.
func _update_connecting(phase: String) -> void:
	if solo_panel != null and (phase in ["joining", "playing"] or lobby_panel != null):
		solo_panel.queue_free()
		solo_panel = null
	if Solo.running():
		return  # `solo_panel` says what's going on
	if phase != "connecting" or lifeline.shown():
		_connecting_s = 0.0
		if connecting_panel != null:
			connecting_panel.queue_free()
			connecting_panel = null
		return
	if connecting_panel == null:
		var made := _panel(520)
		connecting_panel = made[0]
		var v: VBoxContainer = made[1]
		connecting_label = Label.new()
		connecting_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		v.add_child(connecting_label)
		# A server whose key changed (07): say so plainly and let the player decide, in game.
		connecting_trust = Button.new()
		connecting_trust.text = "Trust the new key and connect"
		connecting_trust.theme_type_variation = "DangerButton"
		connecting_trust.tooltip_text = "Saves this server's new key in place of the old one. Do this only if you expected it to change."
		connecting_trust.visible = false
		connecting_trust.pressed.connect(_trust_new_key)
		v.add_child(connecting_trust)
		# A server on a newer version: one click to get it (its release page on Linux).
		connecting_get = Button.new()
		connecting_get.theme_type_variation = "PrimaryButton"
		connecting_get.visible = false
		connecting_get.pressed.connect(_on_connecting_get)
		v.add_child(connecting_get)
		var cancel := Button.new()
		cancel.text = "Back"
		connecting_label.theme_type_variation = "HeaderLabel"
		cancel.pressed.connect(_leave)
		v.add_child(cancel)
	var err: String = client.last_error()
	var head := "Can't play on %s" if client.version_mismatch() else "Connecting to %s…"
	_connecting_s += get_process_delta_time()
	# A friend's address on the home network that doesn't answer: what it usually is.
	var unheard: bool = client.unheard() and _connecting_s > 4.0
	if unheard and MftrLan.is_home(_server_address):
		err = "Nothing answers at this address. If a friend is hosting there:\n" \
			+ "•  They have to be hosting right now, and the address has to be the one their game shows.\n" \
			+ "•  You both have to be on the same home network; guest Wi-Fi is often kept apart.\n" \
			+ "•  Their Windows may be blocking it: MFTR's server has to be allowed on private networks in the firewall, and their network set to Private."
	if practice != null and practice.running() and not client.version_mismatch():
		head = "Setting up the practice duel…%s"
	connecting_label.text = (head % ("" if head.begins_with("Setting") else _server_address)) + (("\n\n" + err) if err != "" else "")
	if _update_status != "":
		connecting_label.text += "\n\n" + _update_status
	connecting_trust.visible = not client.key_conflict().is_empty()
	var newer := _release_to_get()
	connecting_get.visible = newer != ""
	connecting_get.disabled = updates.updating()
	if _installs_itself(newer):
		connecting_get.text = "Update to MFTR %s" % newer
		connecting_get.tooltip_text = "Install MFTR %s over this one, restart and join %s again" % [newer, _server_address]
	else:
		connecting_get.text = ("Get MFTR %s" % newer) if MftrRelease.offers_download() else "Release Page"
		connecting_get.tooltip_text = _link_to(newer) if newer != "" else ""
	_place_left(connecting_panel)
	if _shot_trust and connecting_trust.visible:
		_shot_trust = false
		print("MFTR: trusting the new key")
		_trust_new_key()


## The player accepted a server's new key: save it, then connect again (without any pin the
## address carried, which named the old key).
func _trust_new_key() -> void:
	if client.trust_new_key():
		_connect(_server_address.split("#")[0])


## ---- Queues (13 §1): what to play on this server ---------------------------------------------
## A server offers modes on maps, each Versus (humans on both teams, bots in the empty seats) or
## Co-op vs bots (humans on blue). Picking one puts the player in a match of it (champion select,
## or a new match). The list refreshes every few seconds with how many play each.

var _connecting_s := 0.0                 # how long we've been trying
var queues_panel: PanelContainer
var _queues_sig := ""
var _auto_queue := -1                    # `--queue N`: pick queue N as soon as the list arrives
var _auto_queue_key := ""                # `--menu-join`: the queue picked last time on that server
var _picked_queue := ""                  # "mode|map|side" of the queue picked, remembered with the server


func _queue_key(q: Dictionary) -> String:
	return "%s|%s|%s" % [q.get("mode", ""), q.get("map", ""), "coop" if q.get("coop", false) else "versus"]


func _choose_queue(i: int, q: Dictionary) -> void:
	_picked_queue = _queue_key(q)
	print("MFTR: queue %s" % _picked_queue)
	client.choose_queue(i)


## The server's last pick on this address (from the remembered servers).
func _last_queue_here() -> String:
	for e in _load_servers():
		if e.get("address", "") == _server_address:
			return e.get("queue", "")
	return ""


func _update_queues(phase: String) -> void:
	if Solo.active():
		if phase == "queues" and not client.queues().is_empty():
			client.choose_queue(0)  # what we asked it for is all it offers
		return
	if phase != "queues":
		if queues_panel != null:
			queues_panel.queue_free()
			queues_panel = null
			_queues_sig = ""
		return
	var queues: Array = client.queues()
	if _auto_queue >= 0 and _auto_queue < queues.size():
		var i := _auto_queue
		_auto_queue = -1
		_choose_queue(i, queues[i])
		return
	if _auto_queue_key != "":
		var key := _auto_queue_key
		_auto_queue_key = ""
		for i in queues.size():
			if _queue_key(queues[i]) == key:
				_choose_queue(i, queues[i])
				return
	var sig := JSON.stringify(queues)
	if sig == _queues_sig and queues_panel != null:
		return
	_queues_sig = sig
	if queues_panel != null:
		queues_panel.queue_free()
	var made := _panel(640)
	queues_panel = made[0]
	var v: VBoxContainer = made[1]
	var title := Label.new()
	title.text = ("Watch on %s" if _menu_mode == 1 else "Play on %s") % _server_address.get_slice("#", 0)
	title.theme_type_variation = "TitleLabel"
	v.add_child(title)
	# One row per mode and map: Versus and Co-op side by side.
	var rows := {}
	var order: Array = []
	for i in queues.size():
		var q: Dictionary = queues[i]
		var row_key := "%s|%s" % [q.get("mode", ""), q.get("map", "")]
		if not rows.has(row_key):
			rows[row_key] = {}
			order.append(row_key)
		rows[row_key]["coop" if q.get("coop", false) else "versus"] = i
	var last := _last_queue_here()
	var grid := GridContainer.new()
	grid.columns = 3
	grid.add_theme_constant_override("h_separation", 10)
	grid.add_theme_constant_override("v_separation", 8)
	for row_key in order:
		var parts: PackedStringArray = row_key.split("|")
		var name := Label.new()
		name.text = "%s   ·   %s" % [parts[0], parts[1]]
		name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		grid.add_child(name)
		for side in ["versus", "coop"]:
			if not rows[row_key].has(side):
				grid.add_child(Control.new())
				continue
			var i: int = rows[row_key][side]
			var q: Dictionary = queues[i]
			var b := Button.new()
			var humans := int(q.get("humans", 0))
			b.text = ("Versus" if side == "versus" else "Co-op vs bots") + ("   ·   %d playing" % humans if humans > 0 else "")
			b.custom_minimum_size = Vector2(170, 0)
			b.tooltip_text = "Humans on both teams; bots fill the empty seats." if side == "versus" else "Humans together on blue, against bots."
			if q.get("mode", "") == "Mayhem: Horde":
				b.text = "Co-op Horde" + ("   ·   %d playing" % humans if humans > 0 else "")
				b.tooltip_text = "Five champions defend their Base against 20 minion hordes. Miniboss at wave 10, boss at wave 20, then endless survival. Augments before waves 1, 6, 11 and 16; gold and XP shared. Bots fill empty blue seats."
			if _queue_key(q) == last:
				b.theme_type_variation = "PrimaryButton"
			b.pressed.connect(func(): _choose_queue(i, q))
			grid.add_child(b)
	v.add_child(grid)
	var hint := Label.new()
	hint.text = "You watch the match of it with the most players." if _menu_mode == 1 \
			else "You join a match of it in champion select, or a new one when they're all full."
	hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	hint.theme_type_variation = "HintLabel"
	v.add_child(hint)
	var back := Button.new()
	back.text = "Back"
	back.pressed.connect(_leave)
	v.add_child(back)
	await get_tree().process_frame
	if queues_panel != null:
		_place_left(queues_panel)


func _match_menu_open() -> bool:
	return (pause_panel != null and pause_panel.visible) or (_back_to_pause and settings_panel != null and settings_panel.visible)


func _say_paused() -> void:
	_pause_says.text = (solo.summary() if Solo.active() else "A practice duel for %s" % _menu_champion if _practicing() else "%s   ·   %s" % [Hosting.to_give(), client.game_type()] if Solo.is_hosting() else "%s   ·   %s" % [_server_address, client.game_type()]) \
		+ ("\nThe match waits while this is open." if match_pause.can() else "\nThe match goes on while this is open.") + (" Leaving ends it." if Solo.active() else "")


func _practicing() -> bool:
	return practice != null and practice.running()


func _toggle_pause_menu() -> void:
	if pause_panel != null:
		pause_panel.visible = not pause_panel.visible
		_say_paused()
		_center(pause_panel)
		return
	var made := _panel(400 if Solo.is_hosting() else 320)
	pause_panel = made[0]
	var v: VBoxContainer = made[1]
	var title := Label.new()
	title.text = "Menu"
	title.theme_type_variation = "TitleLabel"
	v.add_child(title)
	var where := Label.new()
	_pause_says = where
	_say_paused()
	where.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	where.theme_type_variation = "HintLabel"
	v.add_child(where)
	var resume := Button.new()
	resume.text = "Back to the match"
	resume.theme_type_variation = "PrimaryButton"
	resume.pressed.connect(func(): pause_panel.visible = false)
	v.add_child(resume)
	var open_settings := Button.new()
	open_settings.text = "Settings"
	open_settings.pressed.connect(func(): pause_panel.visible = false; _open_settings(); _back_to_pause = Solo.active())
	v.add_child(open_settings)
	var leave := Button.new()
	leave.text = "Back to the creator" if _practicing() else "Back to the map editor" if _drawn != "" else "Leave match" if Solo.active() else "Leave server"
	leave.pressed.connect(_leave)
	leave.visible = not Solo.is_hosting()    # the card below has Stop hosting
	v.add_child(leave)
	if Solo.is_hosting():
		_pause_card = Hosting.new()
		_pause_card.setup(self)
		_pause_card.in_match()
		v.add_child(_pause_card)
	var quit := Button.new()
	quit.text = "Quit"
	quit.pressed.connect(func(): get_tree().quit())
	v.add_child(quit)
	await get_tree().process_frame
	_center(pause_panel)


func _open_settings() -> void:
	if settings_panel == null:
		settings_panel = preload("res://scripts/settings_panel.gd").new()
		settings_panel.setup(settings)
		# Over the menu, the page behind steps back; in a match you see what a setting does.
		var shade := ColorRect.new()
		shade.color = Color(0.01, 0.015, 0.03, 0.62)
		shade.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		shade.visible = false
		shade.gui_input.connect(func(e: InputEvent):
			if e is InputEventMouseButton and e.pressed:
				settings_panel.close())
		overlay.get_parent().add_child(shade)
		overlay.get_parent().add_child(settings_panel)
		settings_panel.visibility_changed.connect(func(): shade.visible = settings_panel.visible and menu_panel != null)
		settings_panel.visibility_changed.connect(func():
			if _back_to_pause and not settings_panel.visible and settings_panel.is_inside_tree():
				_back_to_pause = false
				if pause_panel != null and client.phase() == "playing":
					pause_panel.visible = true)  # the match still waits
		settings_panel.visible = false       # so that opening it is a change
		Windows.make_movable(settings_panel, "settings", settings)
	settings_panel.open()


## ---- Minimap and fog of war ----------------------------------------------------------------
## The minimap (minimap.gd) and the fog: our team's vision grid from the extension a few times
## a second, as a texture both the minimap and the world's shaders darken unseen ground with.

const FOG_CELL_U := 50.0
var fog_texture: ImageTexture
var _fog_refresh := 0.0
var _icon_refresh := 0.0


## Map content (ground, cliffs, scenery, platforms) is also on render layer 2: the minimap's
## one top-down render sees only that, never units or structures (those are icons).
const MAP_LAYERS := 3
var _terrain_pending := false
var _dump_terrain := ""                   # --dump-terrain FILE: save the minimap's render


## The direction (blue to red) of the road segment nearest `p` (game units).
func _road_direction(p: Vector2) -> Vector2:
	var best := INF
	var dir := Vector2(1, 0)
	var m := p * UNITS_TO_METERS
	for s in _road_segments:
		var a := Vector2(s.x, s.y)
		var b := Vector2(s.z, s.w)
		var d := m.distance_to(Geometry2D.get_closest_point_to_segment(m, a, b))
		if d < best and a != b:
			best = d
			dir = (b - a).normalized()
	return dir


## Paints the minimap's terrain: one orthographic render of the map from above, units left out.
## The fog waits until it's taken (it would darken the picture).
func _render_minimap_terrain() -> void:
	_terrain_pending = true
	RenderingServer.global_shader_parameter_set("fog_on", 0.0)
	if atmosphere != null:
		atmosphere.suspend(true)
	weather.suspend(true)
	var region: Rect2 = minimap.region
	var vp := SubViewport.new()
	vp.size = Vector2i(1024, int(1024.0 * region.size.y / region.size.x))
	vp.world_3d = get_viewport().world_3d
	vp.render_target_update_mode = SubViewport.UPDATE_ONCE
	var eye := Camera3D.new()
	eye.projection = Camera3D.PROJECTION_ORTHOGONAL
	eye.keep_aspect = Camera3D.KEEP_HEIGHT
	eye.size = region.size.y * UNITS_TO_METERS
	eye.cull_mask = 2
	eye.far = 200.0
	# A flat, clear look for the map: no haze from 80 m up, no grade, no bloom.
	var plain := Environment.new()
	plain.background_mode = Environment.BG_COLOR
	plain.background_color = Color(0.08, 0.09, 0.1)
	plain.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	plain.ambient_light_color = Color(0.55, 0.6, 0.65)
	plain.ambient_light_energy = 0.6
	eye.environment = plain
	var c := region.get_center() * UNITS_TO_METERS
	eye.position = Vector3(c.x, 80.0, c.y)
	eye.rotation_degrees = Vector3(-90, 0, 0)
	vp.add_child(eye)
	add_child(vp)
	await RenderingServer.frame_post_draw
	await RenderingServer.frame_post_draw
	var top_down := vp.get_texture().get_image()
	minimap.terrain = ImageTexture.create_from_image(top_down)
	if _dump_terrain != "":
		# Map review: the render from above, as the minimap shows it.
		top_down.save_png(_dump_terrain)
		print("MFTR: terrain saved to ", _dump_terrain)
	if atmosphere != null:
		atmosphere.suspend(false)
	weather.suspend(false)
	minimap.queue_redraw()
	vp.queue_free()
	_terrain_pending = false


func _build_minimap(geo: Dictionary) -> void:
	minimap = preload("res://scripts/minimap.gd").new()
	overlay.get_parent().add_child(minimap)
	minimap.setup(geo)
	minimap.look.connect(func(p: Vector2, held: bool): cam.peek(p, held))
	minimap.move_to.connect(func(p: Vector2):
		if not client.is_spectator():
			client.move_to(p)
			_show_click_marker(_to_world(p), Color(0.45, 0.75, 1.0)))
	minimap.ping.connect(func(p: Vector2):
		if not client.is_spectator():
			client.ping("alert", p, -1))
	RenderingServer.global_shader_parameter_set("fog_size", geo.size * UNITS_TO_METERS)


func _update_minimap(delta: float, playing: bool) -> void:
	if minimap == null:
		return
	minimap.visible = playing and settings.minimap_shown and blind_state != "rating" and loading_panel == null
	minimap.pings = pings.map(func(p): return {"pos": p.at, "color": PING_COLORS.get(p.kind, Color.WHITE), "age": p.age})
	_fog_refresh -= delta
	if playing and _fog_refresh <= 0.0 and not _terrain_pending:
		_fog_refresh = 0.15
		var g: Dictionary = client.fog_grid(FOG_CELL_U)
		var img := Image.create_from_data(int(g.cols), int(g.rows), false, Image.FORMAT_L8, g.data)
		if fog_texture == null or fog_texture.get_size() != Vector2(img.get_size()):
			fog_texture = ImageTexture.create_from_image(img)
			RenderingServer.global_shader_parameter_set("fog_map", fog_texture.get_rid())
		else:
			fog_texture.update(img)
		RenderingServer.global_shader_parameter_set("fog_on", 0.0 if client.is_spectator() else 1.0)
		minimap.fog_texture = fog_texture
	if not minimap.visible:
		return
	minimap.layout(overlay.size, settings.minimap_size)
	_icon_refresh -= delta
	if _icon_refresh <= 0.0:
		_icon_refresh = 0.05
		var icons := []
		for id in remote_info:
			var u: Dictionary = remote_info[id]
			if u.get("health", 1.0) <= 0.0 or u.get("kind", "") == "summon":
				continue
			var team := "ally" if u.get("ally", false) else ("neutral" if u.get("neutral", false) else "enemy")
			icons.append({"pos": u.pos, "kind": u.get("kind", ""), "team": team, "champion": u.get("champion", ""),
				"color": CHAMPION_COLORS.get(u.get("champion", ""), Color.GRAY),
				"face": portraits.portrait(u.get("champion", ""), "small")})
		if own_body != null and not own_status.get("dead", false):
			icons.append({"pos": client.own_position(), "kind": "champion", "team": "own", "champion": own_champion,
				"color": CHAMPION_COLORS.get(own_champion, Color.GRAY), "face": portraits.portrait(own_champion, "small")})
		# Champions above everything else.
		icons.sort_custom(func(a, b): return a.kind != "champion" and b.kind == "champion")
		minimap.icons = icons + terrain_fx.kedge.far_marks(overlay.size)
		var corners := []
		var r := get_viewport().get_visible_rect().size
		for c in [Vector2(0, 0), Vector2(r.x, 0), Vector2(r.x, r.y), Vector2(0, r.y)]:
			var hit = _ground_point(c)
			if hit != null:
				corners.append(Vector2(hit.x, hit.z) / UNITS_TO_METERS)
		minimap.view_poly = PackedVector2Array(corners) if corners.size() == 4 else PackedVector2Array()
		minimap.refresh()


## Disconnect and start over in the menu (a fresh scene: nothing of the match is left).
func _leave() -> void:
	if Solo.hosting:
		_menu_return = "host"
	elif not Solo.active() and (practice == null or not practice.running()):
		_menu_return = "join"  # that's where we came from
	_leave_with("")


## Back to the menu, which then says `notice`.
func _leave_with(notice: String) -> void:
	_menu_notice = notice
	match_pause.end()
	Lifeline.again = {}
	client.disconnect_from_server()
	solo.stop()
	_back_to_menu = true
	get_tree().reload_current_scene()


## The match ended and the server holds champion select again: drop what belonged to it.
func _reset_match_view() -> void:
	if own_body != null:
		own_body.queue_free()
		own_body = null
	own_champion = ""
	_settled = false
	shop.reset()
	_catalog.clear()
	item_names.clear()
	if shopkeepers != null:
		shopkeepers.reset()
	cam.reset()  # the next match starts on its champion, wherever this one left the camera
	match_banner = ""
	match_banner_subtitle = "A new match starts shortly"
	_close_inspect()
	horde_status = {}
	floaters.clear()
	notices.clear()
	_lobby_ready = false


## ---- Augment draft (ARAM: Mayhem, M3) -------------------------------------------------------------
## At its draft levels the champion is offered three augments of one tier: click one to keep it
## (predicted, like shopping), or reroll the offer once. Play goes on while the cards are up.

var draft_panel: PanelContainer
var draft_box: VBoxContainer
var _draft_shown := ""                  # the offer on screen (rebuilt when it changes)


func _tier_color(tier: String) -> Color:
	match tier:
		"Gold":
			return Color(1.0, 0.8, 0.3)
		"Prismatic":
			return Color(0.85, 0.55, 1.0)
	return Color(0.78, 0.82, 0.88)


func _update_draft(playing: bool) -> void:
	var offer: Array = own_status.get("offer", []) if playing else []
	if offer.is_empty():
		if draft_panel != null:
			draft_panel.queue_free()
			draft_panel = null
		_draft_shown = ""
		return
	var can_reroll: Array = own_status.get("can_reroll", [])
	var golden: int = own_status.get("golden", -1)
	var key := str(offer.map(func(c): return c.id)) + str(can_reroll) + str(golden)
	if draft_panel == null:
		var made := _panel(860)
		draft_panel = made[0]
		draft_box = made[1]
		Windows.make_movable(draft_panel, "augments", settings)
	if key != _draft_shown:
		_draft_shown = key
		for c in draft_box.get_children():
			draft_box.remove_child(c)
			c.queue_free()
		var title := Label.new()
		title.text = "Choose a %s augment" % offer[0].tier
		title.add_theme_font_size_override("font_size", 20)
		title.add_theme_color_override("font_color", _tier_color(offer[0].tier))
		draft_box.add_child(title)
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 12)
		draft_box.add_child(row)
		for i in offer.size():
			# Each choice rerolls once; a golden reroll rolls it one tier up.
			var col := VBoxContainer.new()
			col.add_theme_constant_override("separation", 6)
			col.add_child(_augment_card(offer[i], i))
			var can: bool = i < can_reroll.size() and can_reroll[i]
			var reroll := Button.new()
			var gold := i == golden
			reroll.text = ("★  Golden reroll" if gold else "⟳  Reroll") if can else "Rerolled"
			reroll.disabled = not can
			reroll.focus_mode = Control.FOCUS_NONE
			reroll.tooltip_text = "Rerolls this choice into a %s augment." % ("higher-tier" if gold else "different")
			if gold:
				reroll.theme_type_variation = "PrimaryButton"
			var choice := i
			reroll.pressed.connect(func(): client.reroll_augment(choice))
			col.add_child(reroll)
			row.add_child(col)
		var hint := Label.new()
		var horde := not horde_status.is_empty()
		hint.text = hints.draft_line(own_status.get("augments", []).size(), client.draft_points(horde), horde, golden >= 0)
		if hints.mode_is_new():
			hint.add_theme_font_size_override("font_size", 14)
			hint.add_theme_color_override("font_color", Color(1.0, 0.88, 0.6))
		else:
			hint.theme_type_variation = "HintLabel"
		draft_box.add_child(hint)
	# Its texts ask for more height while they're still narrow, and a container never shrinks by
	# itself. The shop covers the middle of the screen: the draft waits behind it.
	draft_panel.size = draft_panel.get_combined_minimum_size()
	draft_panel.visible = not shop.visible and loading_panel == null
	# Low on the screen, above the ability bar and the lines over it, so the fight stays visible (or where it was put).
	var default := Vector2((overlay.size.x - draft_panel.size.x) / 2.0, overlay.size.y - draft_panel.size.y - 234.0)
	Windows.place(draft_panel, "augments", settings, default, overlay.size)


## A Stat Anvil's three choices (Mayhem), in a movable window like the draft.
var anvil_panel: PanelContainer
var _anvil_shown := ""


func _update_anvil(playing: bool) -> void:
	var offer: Array = own_status.get("anvil_offer", []) if playing else []
	if offer.is_empty():
		if anvil_panel != null:
			anvil_panel.queue_free()
			anvil_panel = null
		_anvil_shown = ""
		return
	var key := str(offer)
	if anvil_panel == null:
		var made := _panel(700)
		anvil_panel = made[0]
		anvil_panel.set_meta("box", made[1])
		Windows.make_movable(anvil_panel, "anvil", settings)
	if key != _anvil_shown:
		_anvil_shown = key
		var box: VBoxContainer = anvil_panel.get_meta("box")
		for c in box.get_children():
			box.remove_child(c)
			c.queue_free()
		var title := Label.new()
		title.text = "%s Stat Anvil: keep one" % offer[0].tier
		title.theme_type_variation = "TitleLabel"
		title.add_theme_color_override("font_color", _tier_color(offer[0].tier))
		box.add_child(title)
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 12)
		box.add_child(row)
		for i in offer.size():
			var card := Button.new()
			card.custom_minimum_size = Vector2(210, 90)
			card.focus_mode = Control.FOCUS_NONE
			card.text = String(offer[i].text)
			card.add_theme_font_size_override("font_size", 18)
			card.add_theme_color_override("font_color", _tier_color(offer[i].tier))
			var choice := i
			card.pressed.connect(func(): client.pick_anvil(choice))
			row.add_child(card)
	anvil_panel.size = anvil_panel.get_combined_minimum_size()
	anvil_panel.visible = not shop.visible
	var default := Vector2((overlay.size.x - anvil_panel.size.x) / 2.0, overlay.size.y - anvil_panel.size.y - 196.0)
	Windows.place(anvil_panel, "anvil", settings, default, overlay.size)


## A draft choice: the augment's icon, name and description in a card that grows to fit them,
## so no description ever spills out (01 §13). Only an unusually long one gets smaller text.
func _augment_card(a: Dictionary, choice: int) -> Control:
	var card := PanelContainer.new()
	card.custom_minimum_size = Vector2(270, 170)
	card.mouse_filter = Control.MOUSE_FILTER_STOP
	card.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	var tint := _tier_color(a.tier)
	var look := func(hot: bool) -> StyleBoxFlat:
		var sb := StyleBoxFlat.new()
		sb.bg_color = Color(0.1, 0.12, 0.15) if not hot else Color(0.14, 0.16, 0.2)
		sb.border_color = tint.darkened(0.35) if not hot else tint
		sb.set_border_width_all(2 if hot else 1)
		sb.set_corner_radius_all(6)
		sb.set_content_margin_all(12)
		return sb
	card.add_theme_stylebox_override("panel", look.call(false))
	card.mouse_entered.connect(func(): card.add_theme_stylebox_override("panel", look.call(true)))
	card.mouse_exited.connect(func(): card.add_theme_stylebox_override("panel", look.call(false)))
	card.gui_input.connect(func(e: InputEvent):
		if e is InputEventMouseButton and e.pressed and e.button_index == MOUSE_BUTTON_LEFT:
			client.pick_augment(choice)
			card.accept_event())
	var v := VBoxContainer.new()
	v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_theme_constant_override("separation", 8)
	card.add_child(v)
	var head := HBoxContainer.new()
	head.mouse_filter = Control.MOUSE_FILTER_IGNORE
	head.add_theme_constant_override("separation", 10)
	var icon := TextureRect.new()
	icon.texture = AugmentIcons.icon(a)
	icon.custom_minimum_size = Vector2(48, 48)
	icon.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	icon.mouse_filter = Control.MOUSE_FILTER_IGNORE
	head.add_child(icon)
	var name := Label.new()
	name.text = a.name
	name.add_theme_font_override("font", _bold_font())
	name.add_theme_font_size_override("font_size", 18)
	name.add_theme_color_override("font_color", tint)
	name.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	name.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	name.mouse_filter = Control.MOUSE_FILTER_IGNORE
	head.add_child(name)
	v.add_child(head)
	var text := Label.new()
	text.text = a.text
	text.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	text.custom_minimum_size = Vector2(246, 0)
	var n: int = String(a.text).length()
	text.add_theme_font_size_override("font_size", 16 if n <= 150 else (14 if n <= 220 else 13))
	text.mouse_filter = Control.MOUSE_FILTER_IGNORE
	v.add_child(text)
	return card
