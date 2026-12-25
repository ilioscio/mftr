// A cloud somebody can hide in (Shade's Veil Step, 29 §4.12): drifting layers of mist lying one
// over the other, each a little smaller and higher (veil.gd builds them; UV2.x is the layer, 0 on
// the ground to 1 on top). The layer on the ground ends in a line exactly at the true radius, in
// the color of the side it belongs to; the ones above keep inside it.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, shadows_disabled;

uniform vec3 color : source_color = vec3(0.24, 0.19, 0.36);
uniform vec3 light : source_color = vec3(0.62, 0.56, 0.78);
uniform vec3 edge_color : source_color = vec3(0.3, 0.6, 1.0);
uniform float radius = 3.0;     // m
uniform float strength = 1.0;   // 0 gone, 1 there
uniform float seed = 0.0;
uniform float snowy = 0.0;      // 1 on snow: a broader, darker line
uniform vec3 others[4];         // the clouds it runs into: middle and radius, in its own radii

varying flat float v_layer;

void vertex() {
	v_layer = UV2.x;
}

float hash(vec2 p) {
	uvec2 q = uvec2(ivec2(p)) * uvec2(1597334673u, 3812015801u);
	uint n = (q.x ^ q.y) * 1597334673u;
	return float(n >> 8u) * (1.0 / 16777216.0);
}

float noise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	vec2 u = f * f * (3.0 - 2.0 * f);
	return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

void fragment() {
	vec2 q = (UV - 0.5) * 2.0;
	float r = length(q);
	if (r > 1.0) {
		discard;
	}
	// The whole cloud turns, slowly, its layers at their own pace.
	float a = TIME * (0.10 + 0.07 * v_layer) + r * 1.3;
	vec2 p = mat2(vec2(cos(a), sin(a)), vec2(-sin(a), cos(a))) * q * radius + vec2(seed * 37.0 + 60.0, v_layer * 19.0 + 60.0);
	float big = noise(p * 0.85);
	float n = big * 0.62 + noise(p * 2.1 + TIME * 0.12) * 0.38;
	// Lit from one side: thicker toward the light is brighter.
	float lit = clamp(0.45 + (big - noise(p * 0.85 + vec2(0.35, 0.25))) * 1.6 + v_layer * 0.25, 0.0, 1.0);
	float body = smoothstep(0.30 + 0.20 * v_layer, 0.72, n + (1.0 - r) * 0.28) * (1.0 - smoothstep(0.72, 1.0, r));
	float bank = smoothstep(0.55, 0.9, r) * (1.0 - smoothstep(0.93, 1.0, r)) * (0.35 + 0.65 * n);
	float alpha = v_layer < 0.01 ? max(0.30 + 0.35 * body, 0.55 * bank) : 0.52 * body;
	vec3 c = mix(color, light, lit * (0.35 + 0.4 * body));
	if (v_layer < 0.01) {
		float open = 1.0;
		for (int i = 0; i < 4; i++) {
			if (others[i].z > 0.0) {
				open *= step(others[i].z, length(q - others[i].xy));
			}
		}
		float line = open * smoothstep(1.0 - (0.055 + 0.03 * snowy) / radius, 1.0 - (0.035 + 0.03 * snowy) / radius, r);
		c = mix(c, mix(edge_color, light, 0.25 - 0.25 * snowy) * (1.0 - 0.25 * snowy), line);
		alpha = max(alpha, 0.85 * line);
	}
	ALBEDO = c;
	ALPHA = alpha * strength;
}
