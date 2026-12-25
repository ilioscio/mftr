// The ground (15 §3, measured in R06 §1): one shader over four painted materials, grass, dirt,
// paving and water, chosen by the map's ground control map (baked per map from its own data,
// `mftr_client::ground`), so every map the editor makes is painted like an official one. Every
// boundary is broken with noise: grass tongues over the dirt, loose slabs off the paving, ragged
// banks. A soft fine grain gives it texture up close (D80); low contrast keeps gameplay on
// top (05 §1). The season (15 §9) sets every color. The materials are paintings made at load
// (15 §3.1, D91): nothing here is worked out per pixel that a texture can hold.
//
// It's the costliest shader on screen (it covers most of it), so it skips what can't show:
// the land under deep water, the grass under full dirt, the dirt where there's none, the
// lamps' flicker out of their reach (05 §9).
shader_type spatial;
// Not specular_disabled: puddles (D82) glint in the lights (`light()`); SPECULAR stays 0, so no
// ambient reflection anywhere.
render_mode diffuse_lambert;
#include "res://shaders/clouds.gdshaderinc"
#include "res://shaders/world.gdshaderinc"
#include "res://shaders/grass.gdshaderinc"

// The ground control map: R dirt, G paving, B water, A signed wall distance (0.5 at a wall's
// edge, 1 at 10 m out from one, 0 at 10 m inside one).
uniform sampler2D control : filter_linear, repeat_disable;
uniform bool control_on = false;
uniform vec2 map_size = vec2(100.0);     // meters, what the control map covers

// The season's palette.
uniform vec3 dirt : source_color = vec3(0.42, 0.32, 0.22);
uniform vec3 dirt_dark : source_color = vec3(0.31, 0.23, 0.16);
uniform vec3 paving : source_color = vec3(0.42, 0.45, 0.47);
uniform vec3 paving_dark : source_color = vec3(0.27, 0.30, 0.33);
uniform vec3 water_shallow : source_color = vec3(0.24, 0.45, 0.42);
uniform vec3 water_deep : source_color = vec3(0.10, 0.27, 0.33);
uniform vec3 foam : source_color = vec3(0.62, 0.74, 0.70);
uniform vec3 mud : source_color = vec3(0.24, 0.21, 0.15);
// Leaves fallen under the trees: their color, and how thickly they lie.
uniform vec3 litter : source_color = vec3(0.26, 0.17, 0.09);
uniform float litter_cover = 0.35;

// Local lights (15 §7, `map_view.gd`): the nearest lamps as (x, z, reach, strength) in meters,
// and (r, g, b, flicker phase); fires flicker, crystals hardly.
uniform vec4 lamps[16];
uniform vec4 lamp_colors[16];
uniform int lamp_count = 0;
// Contact shadows (D80, `map_view.gd`): units on the ground as (x, z, radius, strength) in meters.
// A soft disc of occlusion under each, deepest at its feet, so what stands reads as standing.
uniform vec4 occluders[32];
uniform int occluder_count = 0;

// Sandboxes without a control map: 0, a diagonal lane (the M1 arena) and a 1 m grid.
uniform float lane_mode = 0.0;
uniform float lane_width = 9.0;

varying vec3 world_pos;
// How much of a puddle this point is (D82), for the light's glint off it.
varying float puddle;

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

// Contact shadows drawn at low world detail: the nearest few (`map_view.gd` sends them nearest
// the camera's look point first).
const int OCCLUDERS_LOW = 12;

// The trodden earth: pale and worn down the middle of a path, darker toward its edge.
vec3 dirt_color(vec4 d, vec4 broad, vec4 fine, float worn) {
	float tone = d.r + (broad.b - 0.5) * 0.35 + (fine.r - 0.5) * 0.16 + (worn - 0.5) * 0.3;
	vec3 c = mix(dirt_dark, dirt, smoothstep(0.1, 0.8, tone));
	c *= 0.82 + 0.4 * smoothstep(0.55, 1.1, tone);
	// Stones bedded in it, in the paving's grey warmed by the dust.
	vec3 stone = mix(paving, dirt, 0.5) * (0.42 + 0.86 * d.r);
	c = mix(c, stone, d.g * 0.85);
	return c * (0.78 + 0.22 * d.b);
}

// Big worn slabs; `amount` is the paving's control value: toward its edge the outer slabs come
// loose and the grass takes the joints.
vec3 paving_color(vec4 s, vec4 broad, vec4 fine, float amount, vec3 under) {
	float id = s.g;
	float edge = 1.0 - smoothstep(0.3, 1.0, amount);
	float keep = step(edge * 0.95, id * 0.9 + 0.1);
	float slab = smoothstep(0.12, 0.34, s.a);
	vec3 c = mix(paving_dark, paving, smoothstep(0.1, 0.85, s.r + (broad.r - 0.5) * 0.25));
	c *= 0.72 + 0.55 * s.r;
	// Each slab leans a little warm or cool.
	c *= mix(vec3(1.05, 1.0, 0.94), vec3(0.94, 1.0, 1.07), id);
	// Moss and grime, creeping in from the joints.
	float mossy = smoothstep(0.55, 0.8, fine.g + (1.0 - s.a) * 0.35 - 0.12) * 0.5;
	c = mix(c, grass_dark * 1.25, mossy);
	vec3 joint = mix(paving_dark * 0.5, mix(grass_dark, grass_mid, s.r), smoothstep(0.35, 0.75, edge + fine.b * 0.5));
	c = mix(joint, c, slab);
	return mix(under, c, keep);
}

// Water over its bed: the stones show through the shallows, bent by the ripples and netted with
// light; the deeps take the sky. `b` is the water's reach (0.36 at the bank, 1 in the middle).
vec3 water_color(vec2 p, float footprint, vec4 broad, vec4 fine, float b) {
	float t = TIME;
	vec2 flow = vec2(0.22, 0.17) * t;
	float depth = smoothstep(0.36, 0.85, b + (broad.g - 0.5) * 0.12);
	// Small and lively at the banks; out in the middle, where they fight, long and calm.
	vec4 r1 = w_paint(p * 0.8 - flow, W_WATER, footprint - 0.3 + 1.6 * depth);
	vec2 slope = r1.ba - 0.5;
	if (world_detail >= 1) {
		slope = slope * mix(1.0, 0.7, depth) + (w_paint(p.yx * 0.55 + flow.yx * 0.8 + 2.7, W_WATER, footprint - 0.4).ab - 0.5) * 0.9;
	}
	vec3 c = mix(water_shallow, water_deep, depth);
	if (world_detail >= 1 && depth < 0.98) {
		vec4 bed = w_paint(p + slope * 0.5, W_DIRT, footprint + 0.5);
		vec3 ground = mix(mud, mix(water_shallow, paving, 0.45), 0.35 + 0.65 * bed.g) * (0.55 + 0.9 * bed.r);
		float net = w_paint(p * 0.9 + slope * 0.7 + flow * 0.35, W_WATER, footprint).g;
		ground += water_shallow * net * 0.55;
		c = mix(ground * (water_shallow * 1.9 + 0.12), c, 0.3 + 0.7 * smoothstep(0.0, 0.62, depth));
	}
	// The ripples: a face turned to the light is brighter, one turned from it takes the deeps.
	float facing = dot(slope, vec2(-0.75, 0.65));
	c *= 1.0 + clamp(facing, -0.4, 0.5) * 0.38;
	// Broad cat's-paws of wind over the deeps.
	c = mix(c, water_shallow, smoothstep(0.52, 0.72, fine.r * 0.4 + broad.a * 0.6) * 0.22);
	// Glints on the steepest ripples.
	c += foam * smoothstep(0.5, 0.8, facing) * smoothstep(0.5, 0.75, broad.b) * 0.16;
	// Foam: a lace that breaks up away from the bank, and laps.
	float lap = 0.5 + 0.5 * sin(t * 0.9 + broad.r * 14.0 + fine.g * 4.0);
	float shore = 1.0 - smoothstep(0.37, 0.47 + 0.05 * lap, b);
	float lace = r1.r * 0.75 + fine.b * 0.25;
	c = mix(c, foam, smoothstep(1.0 - shore * 0.75, 1.35 - shore * 0.75, lace + shore * 0.3) * (0.35 + 0.45 * shore));
	return c;
}

void fragment() {
	cloud_sun = cloud_shade(world_pos);
	vec2 p = world_pos.xz;
	float footprint = w_footprint(p);
	vec4 broad = w_macro(p, 6.5, footprint);
	vec4 fine = w_macro(p + 11.0, 1.4, footprint);
	vec3 ground = vec3(0.0);
	float on_water = 0.0;
	if (control_on) {
		// Sample the control map with a warped lookup, so its edges wander like a painter's.
		vec2 warp = (broad.gb - 0.5) * 1.1 + (fine.rg - 0.5) * 0.5;
		vec4 c = texture(control, (p + warp) / map_size);
		vec4 c0 = texture(control, p / map_size);
		float wall = clamp(c0.a * 2.0 - 1.0, 0.0, 1.0);   // 0 at (and in) a wall, 1 at 10 m from one
		float gloom = (1.0 - smoothstep(0.03, 0.34, wall + (broad.a - 0.5) * 0.12)) * 0.6;
		// The water's reach first: under deep water, the land isn't drawn.
		float wb = c.b + (broad.a - 0.5) * 0.12 + (fine.a - 0.5) * 0.06;
		float water = smoothstep(0.34, 0.37, wb);
		on_water = water;
		if (water < 1.0) {
			// The dirt under tufts of grass: whichever stands higher at the edge shows, so blades
			// lean out over the path and stones hold out in the verge.
			float reach = c.r + (fine.g - 0.5) * 0.3 + (broad.g - 0.5) * 0.2;
			float height = 0.0;
			if (reach < 0.8) {
				ground = grass_color(p, footprint, broad, fine, gloom, height);
			}
			if (reach > 0.2) {
				vec4 d = w_paint(p, W_DIRT, footprint);
				float over = reach - 0.5 + (d.a - height) * 0.24;
				float dirt_m = smoothstep(-0.03, 0.05, over);
				// The verge: grass worn thin and dusty, then the shade its last tufts throw.
				ground = mix(ground, ground * 0.55 + dirt * 0.32, smoothstep(-0.32, 0.0, over) * 0.55);
				vec3 earth = dirt_color(d, broad, fine, c.r) * (0.72 + 0.28 * smoothstep(0.0, 0.16, over));
				// Near the water it never dries.
				earth *= mix(vec3(1.0), vec3(0.62, 0.64, 0.68), smoothstep(0.0, 0.22, c.b));
				ground = mix(ground, earth, dirt_m);
			}
			// Leaf litter drifted under the trees and against the cliffs' feet.
			float drift = litter_cover * (1.0 - smoothstep(0.03, 0.42, wall)) + (fine.b - 0.5) * 0.5 + (broad.r - 0.5) * 0.5 - 0.2;
			if (drift > 0.0 && wall < 0.42 && world_detail >= 1) {
				vec4 leaf = w_paint(p.yx * 0.75 + 3.1, W_LEAVES, footprint - 0.41);
				float lies = smoothstep(0.7 - 0.25 * drift, 0.76 - 0.25 * drift, leaf.r);
				ground = mix(ground, litter * (0.35 + 1.1 * leaf.r) * (0.7 + 0.6 * fine.r), lies * 0.85);
			}
			// Paving: slabs, coming loose toward the edge.
			float pave = c0.g + (fine.r - 0.5) * 0.25;
			if (pave > 0.12) {
				vec3 slabs = paving_color(w_paint(p, W_PAVING, footprint), broad, fine, pave, ground);
				ground = mix(ground, slabs, smoothstep(0.12, 0.3, pave));
			}
		}
		if (wb > 0.0) {
			if (water < 1.0) {
				// A muddy wet bank.
				float wet = smoothstep(0.02, 0.32, wb);
				ground = mix(ground, mud * (0.6 + 0.8 * fine.b), wet * (1.0 - water) * 0.85);
			}
			if (water > 0.0) {
				ground = mix(ground, water_color(p, footprint, broad, fine, wb), water);
			}
		}
		// The foot of every wall: a soft dark band of occlusion.
		float foot = 1.0 - smoothstep(0.0, 0.13, wall);
		ground *= 1.0 - foot * 0.42;
		// What stands still keeps off the sky (and, without shadows, the sun).
		vec2 shade = w_shade(p);
		ground *= mix(vec3(0.5, 0.56, 0.66), vec3(1.0), mix(shade.r, 1.0, on_water * 0.6));
		cloud_sun *= mix(1.0, 0.3 + 0.7 * shade.g, baked_sun);
	} else {
		float height;
		ground = grass_color(p, footprint, broad, fine, 0.0, height);
		// The sandbox's diagonal lane.
		float d = abs(p.x - p.y) / sqrt(2.0);
		float edge = lane_width * 0.5 + (broad.a - 0.5) * 2.0;
		float lane = (1.0 - smoothstep(edge - 0.35, edge + 0.35, d)) * (1.0 - lane_mode);
		if (lane > 0.0) {
			ground = mix(ground, dirt_color(w_paint(p, W_DIRT, footprint), broad, fine, lane), lane);
		}
		// Subtle 1 m grid to help judge distances.
		vec2 g = abs(fract(p) - 0.5);
		float grid = 1.0 - smoothstep(0.47, 0.5, max(g.x, g.y));
		ground *= 1.0 - 0.06 * (1.0 - grid);
	}
	// Rain (D82): the land soaked darker, and puddles where the ground dips (a broad noise),
	// mirrors of the sky that ring with the drops while it rains.
	puddle = 0.0;
	float ring = 0.0;
	if (wetness > 0.0) {
		float land = 1.0 - on_water;
		ground = mix(ground, w_soak(ground, wetness), land);
		puddle = smoothstep(0.71, 0.76, broad.g * 0.62 + fine.a * 0.38) * wetness * land;
		if (puddle > 0.0) {
			ground = mix(ground, ground * 0.28, puddle);
			if (rain > 0.0) {
				// One drop a cell, landing at its own time: a ring spreading and fading.
				vec2 rc = p * 2.4;
				vec2 ci = floor(rc);
				float h = w_hash(ci + 7.0);
				vec2 at = ci + 0.3 + 0.4 * vec2(h, fract(h * 13.7));
				float t = fract(TIME * 1.3 + h * 5.0);
				float d = distance(rc, at);
				ring = (1.0 - smoothstep(0.0, 0.06, abs(d - t * 0.4))) * (1.0 - t) * rain * puddle;
				ground = mix(ground, vec3(0.5), ring * 0.22);
			}
		}
	}
	float open = 1.0;
	int occluders_n = world_detail >= 1 ? occluder_count : min(occluder_count, OCCLUDERS_LOW);
	for (int i = 0; i < occluders_n; i++) {
		vec4 o = occluders[i];
		float d = distance(p, o.xy) / max(o.z, 0.05);
		open *= 1.0 - 0.42 * o.w * (1.0 - smoothstep(0.15, 1.25, d));
	}
	ground *= open;
	ALBEDO = w_fogged(ground, world_pos);
	ROUGHNESS = 1.0;
	SPECULAR = 0.0;
	// The lamps' pools: light falling off with the square of the distance's share of the reach.
	vec3 lit = vec3(0.0);
	for (int i = 0; i < lamp_count; i++) {
		vec4 l = lamps[i];
		float f = 1.0 - clamp(distance(p, l.xy) / max(l.z, 0.01), 0.0, 1.0);
		if (f > 0.0) {
			float ph = lamp_colors[i].a;
			float flicker = 0.88 + 0.12 * sin(TIME * 11.0 + ph) * sin(TIME * 6.7 + ph * 2.3);
			lit += lamp_colors[i].rgb * (f * f * l.w * flicker);
		}
	}
	EMISSION = ALBEDO * lit * 2.0;
	// A puddle mirrors the sky (as it'd look from the camera's pitch), broken where a drop rings.
	// Its rim is only the soaked dark; the water's sheen is in its middle.
	if (puddle > 0.0) {
		// The mirrored sky isn't one flat grey: broad clouds in it, and the wind's shiver.
		float sky = 0.4 + 0.5 * fine.r + (w_paint(p * 1.6 + TIME * 0.12, W_WATER, footprint).b - 0.5) * 0.18;
		EMISSION += sky_mirror * smoothstep(0.35, 1.0, puddle) * (1.0 - ring * 0.6) * 0.6 * sky;
	}
}

void light() {
	WORLD_LIGHT
	// A puddle catches a brazier's light as a glint. The sun or moon only faintly: from this
	// camera, the whole ground lies near the angle that mirrors it, and it's behind the clouds.
	if (puddle > 0.0) {
		vec3 h = normalize(VIEW + LIGHT);
		float nh = max(dot(NORMAL, h), 0.0);
		SPECULAR_LIGHT += pow(nh, 120.0) * 2.5 * puddle * ATTENUATION * LIGHT_COLOR * (LIGHT_IS_DIRECTIONAL ? 0.1 * cloud_sun : 1.0);
	}
}
