extends RefCounted
## Seasons (15 §9): everything about the map's look that changes with the season, as data. The
## light (sun, sky fill, grade, haze), the ground's palette (its shader's uniforms), the cliffs',
## the scenery's tint and substitutions (a prop id swapped for its seasonal variant when that
## exists), the snow on the props' upward facets, the life that appears and the ambient
## particles. The match, the map editor's Actual
## view and the minimap all apply the same season, so what a map maker sees is what's played.

const NAMES := ["summer", "autumn", "winter"]

const SUMMER := {
	"sun_color": Color(1.0, 0.89, 0.72),
	"sun_energy": 1.62,
	"sky_fill": Color(0.44, 0.54, 0.76),
	"sky_fill_energy": 0.74,
	"exposure": 1.08,
	"contrast": 1.12,
	"saturation": 1.02,
	"grade": [Color(0.0, 0.012, 0.035), Color(1.0, 0.985, 0.94)],
	"haze": Color(0.55, 0.63, 0.75),
	"ground": {
		"grass_dark": Color(0.14, 0.235, 0.15), "grass_mid": Color(0.245, 0.34, 0.165), "grass_light": Color(0.435, 0.47, 0.21),
		"grass_gloom": Color(0.11, 0.20, 0.185), "dirt": Color(0.47, 0.39, 0.295), "dirt_dark": Color(0.30, 0.235, 0.18),
		"paving": Color(0.42, 0.45, 0.47), "paving_dark": Color(0.27, 0.30, 0.33),
		"water_shallow": Color(0.24, 0.45, 0.42), "water_deep": Color(0.10, 0.27, 0.33), "foam": Color(0.62, 0.74, 0.70),
		"mud": Color(0.24, 0.21, 0.15),
		"flower_a": Color(0.40, 0.24, 0.55), "flower_b": Color(0.30, 0.42, 0.68), "flower_c": Color(0.70, 0.62, 0.22),
	},
	"cliff": {
		"rock": Color(0.31, 0.32, 0.35), "rock_dark": Color(0.17, 0.18, 0.21), "moss": Color(0.24, 0.34, 0.18),
	},
	"tint": Color(1.0, 1.0, 1.0),
	"substitute": {},
	"life": ["flowers", "butterflies", "lily_pads", "frogs", "fireflies"],
	"motes": "pollen",
	"clouds": 0.35,  # cloud cover (atmosphere.gd): fair-weather cumulus, sun between
}

const AUTUMN := {
	"sun_color": Color(1.0, 0.82, 0.62),
	"sun_energy": 1.4,
	"sky_fill": Color(0.5, 0.52, 0.66),
	"sky_fill_energy": 0.64,
	"exposure": 1.05,
	"contrast": 1.12,
	"saturation": 1.0,
	"grade": [Color(0.012, 0.004, 0.035), Color(1.0, 0.97, 0.9)],
	"haze": Color(0.62, 0.58, 0.58),
	"ground": {
		"grass_dark": Color(0.20, 0.23, 0.11), "grass_mid": Color(0.28, 0.28, 0.13), "grass_light": Color(0.42, 0.33, 0.15),
		"grass_gloom": Color(0.15, 0.16, 0.12), "dirt": Color(0.415, 0.35, 0.275), "dirt_dark": Color(0.28, 0.235, 0.19),
		"paving": Color(0.43, 0.43, 0.43), "paving_dark": Color(0.28, 0.28, 0.30),
		"water_shallow": Color(0.26, 0.40, 0.38), "water_deep": Color(0.12, 0.24, 0.28), "foam": Color(0.62, 0.68, 0.64),
		"mud": Color(0.25, 0.20, 0.14), "litter": Color(0.46, 0.27, 0.11), "litter_cover": 0.7,
		"flower_a": Color(0.62, 0.22, 0.10), "flower_b": Color(0.72, 0.42, 0.10), "flower_c": Color(0.55, 0.16, 0.12),
	},
	"cliff": {
		"rock": Color(0.29, 0.28, 0.28), "rock_dark": Color(0.16, 0.15, 0.16), "moss": Color(0.32, 0.30, 0.15),
	},
	"tint": Color(1.08, 0.94, 0.78),
	# The broadleaves and shrubs turn, each tree toward a color of its own; the pines don't.
	"substitute": {"tree_1": "tree_1_autumn", "bush_1": "bush_1_autumn"},
	"turns": {
		"tree_1": [Color(1.0, 0.55, 0.7), Color(1.0, 0.9, 1.0), Color(1.0, 1.0, 1.0), Color(1.0, 1.75, 1.2), Color(0.95, 2.1, 1.5)],
		"bush_1": [Color(1.0, 0.7, 0.8), Color(1.0, 1.0, 1.0), Color(0.8, 1.9, 1.2), Color(0.45, 1.7, 1.1)],
	},
	"life": ["lily_pads", "fireflies"],
	"motes": "leaves",
	"clouds": 0.5,  # cloud cover (atmosphere.gd): more cloud than sun
}

const WINTER := {
	"sun_color": Color(0.92, 0.94, 1.0),
	"sun_energy": 1.35,
	"sky_fill": Color(0.5, 0.58, 0.76),
	"sky_fill_energy": 0.6,
	"exposure": 1.0,
	"contrast": 1.08,
	"saturation": 0.95,
	"grade": [Color(0.0, 0.012, 0.045), Color(1.0, 0.985, 0.955)],
	"haze": Color(0.7, 0.75, 0.84),
	"ground": {
		"grass_dark": Color(0.62, 0.66, 0.72), "grass_mid": Color(0.72, 0.76, 0.82), "grass_light": Color(0.82, 0.85, 0.9),
		"grass_gloom": Color(0.48, 0.53, 0.62), "dirt": Color(0.40, 0.36, 0.33), "dirt_dark": Color(0.30, 0.27, 0.26),
		"paving": Color(0.50, 0.52, 0.56), "paving_dark": Color(0.33, 0.35, 0.40),
		"water_shallow": Color(0.62, 0.74, 0.82), "water_deep": Color(0.38, 0.52, 0.64), "foam": Color(0.9, 0.93, 0.96),
		"mud": Color(0.34, 0.33, 0.33), "litter_cover": -1.0,
		"flower_a": Color(0.75, 0.8, 0.88), "flower_b": Color(0.7, 0.76, 0.86), "flower_c": Color(0.8, 0.84, 0.9),
	},
	"cliff": {
		"rock": Color(0.28, 0.30, 0.35), "rock_dark": Color(0.15, 0.16, 0.21), "moss": Color(0.74, 0.78, 0.84),
	},
	"tint": Color(0.86, 0.92, 1.04),
	# Snow-laden pines, bare broadleaves among them, dry grass, bare shrubs in drifts.
	"substitute": {
		"pine_1": "pine_1_snow", "pine_2": "pine_2_snow", "tree_1": "tree_bare_1",
		"grass_1": "grass_winter", "bush_1": "bush_winter",
	},
	"snow": 1.0,
	"life": [],
	"motes": "snow",
	"clouds": 0.55,  # cloud cover (atmosphere.gd): a grey sky, broken
}


## The season it is on `date` (`Time.get_date_dict_from_system()`) in `hemisphere` ("north" or
## "south"), meteorologically: winter is December to February in the north, June to August in
## the south; autumn the three months before it; spring, which the maps don't have, is summer.
static func for_date(date: Dictionary, hemisphere: String) -> String:
	var month := int(date.get("month", 1))
	if hemisphere == "south":
		month = (month + 5) % 12 + 1
	if month == 12 or month <= 2:
		return "winter"
	if month >= 9:
		return "autumn"
	return "summer"


## The half of the world the system's locale says we're in: south for the countries mostly below
## the equator, else north.
static func default_hemisphere() -> String:
	var country := OS.get_locale().get_slice("_", 1).left(2).to_upper()
	return "south" if country in ["AU", "NZ", "ZA", "AR", "CL", "UY", "PY", "BR", "BO", "PE", "LS", "SZ", "NA", "BW", "ZW", "MZ", "MG", "MW", "ZM", "AO", "FJ", "PG"] else "north"


## The season to dress a map in: the player's `choice` (a settings value: "calendar", "map" or a
## season's name), the map's own `map_season`, the `date` and `hemisphere`.
static func resolve(choice: String, map_season: String, date: Dictionary, hemisphere: String) -> String:
	if choice in NAMES:
		return choice
	if choice == "map":
		return map_season if map_season in NAMES else "summer"
	return for_date(date, hemisphere if hemisphere in ["north", "south"] else default_hemisphere())


## The sky's fill (its colors are brighter than the old flat fill's average) scaled to match.
const SKY_FILL_SCALE := 1.35


static func get_season(name: String) -> Dictionary:
	match name:
		"autumn":
			return AUTUMN
		"winter":
			return WINTER
	return SUMMER


## The light: the sun, the sky fill, the grade and the haze.
static func apply_light(s: Dictionary, e: Environment, sun: DirectionalLight3D) -> void:
	# The fill comes from a sky (D80): the sky's blue from above, the haze at the horizon, and
	# the ground's own color bounced up from below, so a face turned up reads cooler than one
	# turned down, as outdoors. The background stays the plain color (no sky is ever seen).
	var pal: Dictionary = s.get("ground", {})
	var grass: Color = pal.get("grass_mid", Color(0.2, 0.3, 0.15))
	var dirt: Color = pal.get("dirt", Color(0.4, 0.3, 0.2))
	var bounce: Color = grass.lerp(dirt, 0.35).lerp(s.sun_color, 0.15)
	if s.get("snow", 0.0) > 0.5:
		bounce = Color(0.7, 0.74, 0.8)
	var mat := ProceduralSkyMaterial.new()
	mat.sky_top_color = s.sky_fill
	mat.sky_horizon_color = s.haze
	mat.sky_curve = 0.12
	mat.ground_horizon_color = s.haze.lerp(bounce, 0.5)
	mat.ground_bottom_color = bounce
	mat.ground_curve = 0.06
	mat.sun_angle_max = 0.0
	mat.use_debanding = false
	var sky := Sky.new()
	sky.sky_material = mat
	sky.radiance_size = Sky.RADIANCE_SIZE_32
	e.sky = sky
	e.ambient_light_source = Environment.AMBIENT_SOURCE_SKY
	e.ambient_light_sky_contribution = 1.0
	e.ambient_light_color = s.sky_fill
	e.ambient_light_energy = s.sky_fill_energy * SKY_FILL_SCALE
	e.tonemap_exposure = s.exposure
	e.adjustment_contrast = s.contrast
	e.adjustment_saturation = s.saturation
	e.adjustment_color_correction = _grade(s.get("grade", []))
	e.fog_light_color = s.haze
	if sun != null:
		sun.light_color = s.sun_color
		sun.light_energy = s.sun_energy


## The color script (29 W5): the darkest tones lifted toward the first color, the lightest pulled
## toward the second, so shade and sun belong to the season's two hues. One small lookup in the
## tonemap pass, which every preset runs already.
static func _grade(ends: Array) -> GradientTexture1D:
	if ends.size() < 2:
		return null
	var lo: Color = ends[0]
	var hi: Color = ends[1]
	var g := Gradient.new()
	g.offsets = PackedFloat32Array([0.0, 0.25, 0.75, 1.0])
	g.colors = PackedColorArray([lo, Color(0.25, 0.25, 0.25) + lo * 0.6, Color(0.75, 0.75, 0.75) * Color(1, 1, 1).lerp(hi, 0.5), hi])
	var t := GradientTexture1D.new()
	t.gradient = g
	t.width = 256
	return t


## A material's uniforms from one of the season's palettes ("ground", "cliff").
static func apply_palette(s: Dictionary, part: String, m: ShaderMaterial) -> void:
	var pal: Dictionary = s.get(part, {})
	for k in pal:
		m.set_shader_parameter(k, pal[k])
