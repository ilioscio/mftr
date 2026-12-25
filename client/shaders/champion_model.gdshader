// Champion models (10 §2, D80): the mesh's own normals, smooth across bends and crisp at
// creases (`MftrModel`), vertex colors as albedo (alpha = baked occlusion), a soft light with a
// stylized shoulder, a highlight on metal, a soft rim, the team accent on the `accent` slot
// (05 §1.3), and the impact flash (10 §4.4). One material per surface; `slot` says which. No
// textures, but for the champion creator's paint images (D70, CR5b): palette colors over the
// vertex colors.
shader_type spatial;
render_mode specular_disabled;
#include "res://shaders/clouds.gdshaderinc"

// 0 skin, 1 cloth, 2 metal, 3 emissive, 4 accent, 5 accent_glow (the team color, glowing:
// minions' eyes and orbs) (`MftrModel.surface_slots`).
uniform int slot = 1;
uniform vec3 team_accent : source_color = vec3(0.25, 0.55, 1.0);
// How white-hot `accent_glow` burns: champions' and minions' glows have a pale core; monsters'
// glow in their camp's color (16 §2).
uniform float glow_white = 0.35;
// 1 where the team's color is a garment rather than a trim (minions' robes): the vertex shade
// paints its folds.
uniform float painted_accent = 0.0;
// Until a champion ships its own model, the shared template wears its identity color.
uniform vec3 identity : source_color = vec3(1.0);
uniform float identity_mix = 0.0;
// A forged champion's brush strokes and decals: RGBA, alpha 0 where unpainted. Palette values
// are colors as the swatches show them (sRGB), so the hint reads them back as linear, as a
// fill's vertex colors are written.
uniform sampler2D paint : source_color, filter_linear, repeat_disable;
uniform bool has_paint = false;
// How tall the body is (m): a painted gradient darkens and cools it toward the feet, so the eye
// goes to the head and the weapon and the legs settle on the ground (29 W4). 0 for none.
uniform float body_height = 1.9;
// The edge light that lifts a body off the ground behind it (29 W4), 0 for none.
uniform float edge_light = 1.0;
// 1 on the frame a hit lands, fading to 0 within ~3 frames.
uniform float flash = 0.0;
// Vertex colors are authored for a neutral studio light; the arena's sun and ambient are
// brighter, so albedo is scaled down to keep colors in range.
uniform float exposure = 0.72;
// The champion creator's face editor (21 §3.2): each preview vertex carries its face region in
// UV2.x (k / 256, 0 = none). The region under the cursor brightens; the one being dragged
// glows in `highlight`. Changing these is a uniform write, never a buffer. -1: off (the game).
uniform int hover_region = -1;
uniform int active_region = -1;
// The other side's region, which follows with symmetry on: lit a little less.
uniform int mirror_region = -1;
uniform vec3 highlight : source_color = vec3(1.0, 0.85, 0.55);
// Flat: a triangle takes one vertex's region whole (interpolating would light every region
// whose code lies between two neighbours').
varying flat int region;
// An eyeball's vertex (22 §2.1): its UV is (2 + 2·style + u, 2·code + v), (u, v) its place on
// the ball seen from the front, `style` 0 round, 1 slit, 2 glowing, 3 blank; `code` the iris's
// size (code % 10: 80% to 125%) and the sclera (code / 10: white, yellowed, dark). Its color is
// the iris, its alpha the pupil's size. -1: not an eye.
varying flat int eye_style;
varying flat int eye_code;
// A brow strip's vertex (22 §3.1): its UV is (10 + along the brow, 2 + across it), each 0-1.
varying flat int brow;
// A lip's vertex (22 §3.2): (12 + across the mouth, 3 + up), up -1 (the lower lip's border)
// through 0 (where they meet) to 1 (the upper's). Shaded smooth.
varying flat int lip;
// A hair vertex (22 §7 item 5, `mftr_blender.grooming`): (14 + along the lock, 0 at the root to 1
// at the tip, 4 + across it, in strands' units: 12 strands to one).
varying flat int hair;
// How high on the body a point is (m over its feet), for the painted-in fall of light.
varying float body_y;
// Where it rests on the body (m), whatever the pose: what paint goes by.
varying vec3 rest;

global uniform sampler2D world_macro : filter_linear_mipmap, repeat_enable;

void vertex() {
	rest = CUSTOM0.xyz;
	body_y = VERTEX.y;
	region = int(round(UV2.x * 256.0)) - 1;
	bool eye = UV.x >= 1.99 && UV.x < 9.99;
	eye_style = eye ? int(floor((UV.x - 2.0) * 0.5)) : -1;
	eye_code = eye ? int(floor(UV.y * 0.5)) : 0;
	brow = UV.x >= 9.99 && UV.x < 11.99 ? 1 : 0;
	lip = UV.x >= 11.99 && UV.x < 13.99 ? 1 : 0;
	hair = UV.x >= 13.99 && UV.x < 15.99 ? 1 : 0;
}

float eye_hash(float a) {
	return fract(sin(a * 12.9898) * 43758.5453);
}

// The eye's color at a point of the ball: sclera, limbal ring, iris with radial streaks, pupil
// and a catchlight. `e` is the place on the ball seen from the front, -1 to 1.
vec3 eye_color(vec2 e, vec3 iris, float pupil, int style, int code, out float glow) {
	float d = length(e);
	float size = 0.8 + 0.05 * float(code % 10);
	float R = 0.41 * size;
	int sc = code / 10;
	vec3 sclera = sc == 1 ? vec3(0.86, 0.80, 0.60) : (sc == 2 ? vec3(0.05, 0.05, 0.06) : vec3(0.93, 0.91, 0.87));
	// The sclera darkens toward the corners, where the lids shade it.
	sclera *= mix(1.0, 0.72, smoothstep(0.55, 0.95, d));
	float a = atan(e.y, e.x);
	float streak = 0.5 + 0.5 * sin(a * 23.0 + 2.0 * sin(a * 7.0)) * (0.6 + 0.4 * eye_hash(floor(a * 9.0)));
	vec3 ir = iris * mix(0.62, 1.18, streak);
	// Lighter round the pupil, a dark limbal ring at the edge.
	ir *= mix(1.25, 1.0, smoothstep(0.0, 0.55, d / R));
	ir *= mix(1.0, 0.35, smoothstep(0.78, 1.0, d / R));
	float P = R * mix(0.22, 0.62, pupil);
	float in_pupil = style == 1
		? 1.0 - smoothstep(0.85, 1.0, length(vec2(e.x * 3.2, e.y)) / (R * 0.95))
		: 1.0 - smoothstep(0.9, 1.0, d / P);
	float in_iris = 1.0 - smoothstep(0.94, 1.0, d / R);
	glow = 0.0;
	vec3 c;
	if (style == 3) {
		// Blank: the whole eye one color, no pupil.
		c = mix(iris * 0.8, iris * 1.05, 1.0 - d);
	} else {
		c = mix(sclera, ir, in_iris);
		c = mix(c, vec3(0.015), in_pupil * in_iris);
		if (style == 2) {
			glow = in_iris * (1.0 - in_pupil * 0.6);
		}
	}
	// The catchlight: a small window of the sky, up and to one side.
	float spot = 1.0 - smoothstep(0.05, 0.085, length(e - vec2(-0.16, 0.2) * size));
	c = mix(c, vec3(1.0), spot * 0.85);
	glow += spot * 0.6;
	return c;
}

void fragment() {
	cloud_sun = cloud_shade((INV_VIEW_MATRIX * vec4(VERTEX, 1.0)).xyz);
	if (eye_style >= 0) {
		vec2 e = vec2(UV.x - 2.0 - 2.0 * float(eye_style), UV.y - 2.0 * float(eye_code)) * 2.0 - 1.0;
		float glow;
		vec3 ec = eye_color(e, COLOR.rgb, COLOR.a, eye_style, eye_code, glow);
		ALBEDO = ec * exposure;
		ROUGHNESS = 0.4;
		RIM = 0.0;
		EMISSION = ec * glow * (eye_style == 2 ? 1.6 : 0.35) + vec3(flash);
		if (region >= 0 && region == active_region) {
			EMISSION += highlight * 0.32;
		} else if (region >= 0 && (region == hover_region || region == mirror_region)) {
			EMISSION += highlight * 0.13;
		}
	} else {
	vec3 c = COLOR.rgb;
	if (brow == 1) {
		// Hairs: fine strokes slanting up from the brow's start and lying flatter toward its tip,
		// darker at the roots along its lower edge, the ends lighter.
		float u = UV.x - 10.0;
		float v = clamp(UV.y - 2.0, 0.0, 1.0);
		float lean = mix(1.15, 0.3, u);
		float along = u * 30.0 * cos(lean) + v * 3.2 * sin(lean) * (1.0 - 0.5 * u);
		float stroke = 0.5 + 0.5 * sin((along + eye_hash(floor(along)) * 0.6) * 6.2832);
		c *= mix(0.78, 1.18, stroke) * mix(0.82, 1.0, smoothstep(0.0, 0.45, v)) * mix(1.0, 1.12, smoothstep(0.6, 1.0, u));
	} else if (lip == 1) {
		// Darker where the lips meet, fullest in each lip's middle, a soft sheen on the lower.
		float up = clamp(UV.y - 3.0, -1.0, 1.0);
		float across = abs(UV.x - 12.5) * 2.0;
		float a = abs(up);
		c *= mix(0.55, 1.0, smoothstep(0.0, 0.35, a)) * mix(1.0, 0.9, smoothstep(0.75, 1.0, a));
		c *= mix(1.0, 0.85, smoothstep(0.6, 1.0, across));
		if (up < 0.0) {
			c *= 1.0 + 0.14 * (1.0 - smoothstep(0.0, 0.5, abs(a - 0.5))) * (1.0 - smoothstep(0.0, 0.6, across));
		}
	} else if (hair == 1) {
		// Strands along the lock, wavering a little, each a shade of its own; darker at the
		// roots, lighter toward the tips.
		float along = clamp(UV.x - 14.0, 0.0, 1.0);
		float across = UV.y - 4.0;
		float s = across * 12.0 + 0.3 * sin(along * 7.0 + across * 5.0);
		float stroke = smoothstep(0.15, 0.85, 0.5 + 0.5 * sin(s * 6.2832));
		float shade = eye_hash(floor(s + 0.5));
		c *= mix(0.86, 1.08, stroke) * mix(0.84, 1.1, shade);
		c *= mix(0.78, 1.0, smoothstep(0.0, 0.3, along)) * mix(1.0, 1.12, smoothstep(0.6, 1.0, along));
	} else if (has_paint && slot <= 2) {
		// Filtered, with unpainted texels clear (0): the color is the sample over its alpha,
		// and the alpha's middle is the stroke's edge, smooth instead of stair-stepped (D80).
		vec4 p = texture(paint, UV);
		c = mix(c, p.rgb / max(p.a, 0.001), smoothstep(0.3, 0.7, p.a));
	}
	if (slot == 4) {
		float tone = dot(COLOR.rgb, vec3(0.3333));
		c = team_accent * (0.75 + 0.25 * tone);
		if (painted_accent > 0.0) {
			// Dyed cloth: folds go deep and cool, crests fade toward the light (29 §4.7).
			vec3 pure = max(mix(vec3(dot(team_accent, vec3(0.3333))), team_accent, 1.22), vec3(0.0));
			vec3 dyed = pure * mix(vec3(0.16, 0.17, 0.26), vec3(0.95), smoothstep(0.1, 0.95, tone));
			c = mix(c, dyed, painted_accent);
		}
	} else if (slot == 5) {
		c = mix(team_accent, vec3(1.0), glow_white);
		if (painted_accent > 0.0) {
			c = max(mix(vec3(dot(team_accent, vec3(0.3333))), team_accent, 1.6), vec3(0.0)) * 0.7;  // eyes and orbs keep their team's hue instead of burning white
		}
	} else if (slot == 1) {
		c = mix(c, identity * (0.55 + dot(COLOR.rgb, vec3(0.3333))), identity_mix);
	}
	if (hair == 0 && (slot == 1 || slot == 2 || (slot == 4 && painted_accent > 0.0))) {
		// The painter's hand (29 §4.8): cloth streaked with folds as it hangs, metal dappled, and
		// both drifting in tone over a hand's breadth.
		vec2 at = vec2(rest.x + rest.z * 0.8, rest.y - rest.z * 0.25);
		vec4 brush = texture(world_macro, at * 0.42);
		if (slot == 2) {
			c *= 0.62 + 0.76 * smoothstep(0.3, 0.7, brush.r * 0.55 + brush.b * 0.45);
		} else {
			float hang = texture(world_macro, vec2(at.x * 1.15 + at.y * 0.05, at.y * 0.16)).g;
			c *= 0.66 + 0.56 * smoothstep(0.32, 0.66, hang * 0.72 + brush.r * 0.28);
			c *= mix(vec3(0.95, 0.98, 1.06), vec3(1.05, 1.01, 0.94), smoothstep(0.35, 0.65, brush.a));
		}
	}
	if (slot == 1 || slot == 2) {
		// Whites and pales held back and colors a little richer, so there's room above them for the
		// light: a white robe shades like cloth instead of burning out.
		float l = dot(c, vec3(0.3, 0.55, 0.15));
		c = max(mix(vec3(l), c, 1.18), vec3(0.0)) * (1.0 - 0.42 * smoothstep(0.08, 0.8, l));
	}
	// Occlusion tinted, not greyed: the creases of skin go warm, of cloth and metal cool.
	vec3 crease = slot == 0 ? vec3(0.66, 0.5, 0.46) : vec3(0.52, 0.52, 0.6);
	ALBEDO = c * mix(crease, vec3(1.0), COLOR.a) * exposure;
	if (body_height > 0.0 && slot != 3 && slot != 5) {
		ALBEDO *= mix(vec3(0.5, 0.53, 0.66), vec3(1.16, 1.13, 1.08), smoothstep(0.0, 0.85, body_y / body_height));
	}
	ROUGHNESS = 1.0;
	RIM = 0.15;
	RIM_TINT = 0.5;
	vec3 sheen = vec3(0.0);
	if (slot == 2) {
		// Metal mirrors a painted sky: bright over a hard horizon, dark earth under it.
		ALBEDO *= 0.5;
		vec3 up = (INV_VIEW_MATRIX * vec4(reflect(-VIEW, NORMAL), 0.0)).xyz;
		float sky = smoothstep(-0.08, 0.12, up.y);
		vec3 mirror = mix(vec3(0.1, 0.08, 0.07), mix(vec3(0.95, 0.92, 0.84), vec3(0.34, 0.44, 0.6), smoothstep(0.05, 0.85, up.y)), sky);
		sheen = mirror * mix(c, vec3(dot(c, vec3(0.3333))), 0.25) * 0.5 * mix(0.25, 1.0, COLOR.a);
	}
	EMISSION = sheen * cloud_sun + (slot == 3 ? c * 0.9 : (slot == 5 ? c * 1.4 : vec3(0.0))) + vec3(flash);
	if (region >= 0 && region == active_region) {
		EMISSION += highlight * 0.32;
	} else if (region >= 0 && region == mirror_region && active_region >= 0) {
		EMISSION += highlight * 0.2;
	} else if (region >= 0 && (region == hover_region || region == mirror_region)) {
		EMISSION += highlight * 0.13;
		RIM = 0.7;
	}
	}
}

void light() {
	// A soft light with a stylized shoulder: the shadowed side never goes black (0.32), and the
	// lit side fills a little early, so forms read at the gameplay camera.
	float ndl = clamp(dot(NORMAL, LIGHT), 0.0, 1.0);
	float band = 0.32 + 0.68 * smoothstep(0.0, 0.9, ndl);
	if (eye_style >= 0) {
		// An eye: soft and bright (a shadow across an iris reads as a lid).
		band = 0.7 + 0.3 * ndl;
	}
	float sun = LIGHT_IS_DIRECTIONAL ? cloud_sun : 1.0;
	vec3 lit = vec3(band);
	if (slot == 0 && eye_style < 0) {
		// Skin: light bleeds red through the edge of the shadow.
		lit += vec3(0.16, 0.03, 0.0) * smoothstep(0.0, 0.25, ndl) * (1.0 - smoothstep(0.25, 0.7, ndl));
	}
	DIFFUSE_LIGHT += lit * ATTENUATION * LIGHT_COLOR / PI * sun;
	float nv = clamp(dot(NORMAL, VIEW), 0.0, 1.0);
	if (LIGHT_IS_DIRECTIONAL && eye_style < 0) {
		// The edge light: along the silhouette's upper side as the camera sees it, in the light's
		// own color (the moon's at night). It keeps most of itself in shadow: it's there to be read.
		float side = smoothstep(-0.15, 0.75, NORMAL.y * 0.8 + NORMAL.x * 0.35);
		float edge = smoothstep(0.3, 0.8, 1.0 - nv) * side * edge_light;
		// Not on the feet: from a standing eye's height a boot's whole top lies at a slant, and it turned pale.
		edge *= mix(0.12, 1.0, smoothstep(0.06, 0.3, body_y / max(body_height, 0.1)));
		SPECULAR_LIGHT += (ALBEDO * 1.1 + 0.09) * edge * LIGHT_COLOR * mix(0.55, 1.0, ATTENUATION * sun);
		if (slot == 1) {
			// Cloth: a soft nap that catches light at a slant.
			SPECULAR_LIGHT += ALBEDO * pow(1.0 - nv, 2.0) * 0.16 * band * LIGHT_COLOR * sun;
		}
	}
	if (slot <= 1 && hair == 0 && eye_style < 0) {
		// A broad soft highlight: polish on leather, warmth on a cheek.
		float nh = clamp(dot(NORMAL, normalize(LIGHT + VIEW)), 0.0, 1.0);
		SPECULAR_LIGHT += (ALBEDO * 0.8 + 0.04) * pow(nh, 14.0) * 0.16 * ndl * ATTENUATION * LIGHT_COLOR * sun;
	} else if (hair == 1) {
		// Hair: a band of light across the locks.
		float nh = clamp(dot(NORMAL, normalize(LIGHT + VIEW)), 0.0, 1.0);
		SPECULAR_LIGHT += (ALBEDO + 0.05) * smoothstep(0.55, 0.95, pow(nh, 9.0)) * 0.35 * ATTENUATION * LIGHT_COLOR * sun;
	}
	if (slot == 2 && eye_style < 0) {
		// Metal's highlight: a crisp hot spot in a broad glow, tinted by the metal's color.
		vec3 h = normalize(LIGHT + VIEW);
		float nh = clamp(dot(NORMAL, h), 0.0, 1.0);
		float hi = smoothstep(0.5, 0.8, pow(nh, 40.0)) * 0.85 + pow(nh, 6.0) * 0.16;
		SPECULAR_LIGHT += hi * mix(vec3(1.0), ALBEDO / max(max(ALBEDO.r, ALBEDO.g), max(ALBEDO.b, 0.05)), 0.45) * ATTENUATION * LIGHT_COLOR * 0.55 * sun * step(0.0, dot(NORMAL, LIGHT))
			* mix(0.3, 1.0, smoothstep(0.03, 0.4, dot(ALBEDO, vec3(0.3333))));  // iron is duller than silver
	}
}
