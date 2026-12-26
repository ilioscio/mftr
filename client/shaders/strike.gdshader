// The ground telegraph of a shape in front of whoever makes it (25 §4.3): a strike's rectangle,
// cone or circle, or the capsule a wall is about to rise from. The grammar is the areas' (05 §1):
// a crisp outline at the true edge in the team's color, gold for hard CC, and an inside in the
// champion's color that fills until the moment it lands. A sweet spot is hatched in gold.
//
// Drawn on a flat quad whose UV spans `bounds` (x ahead from `x` to `y`, `z` to each side), in units.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never;

uniform vec3 color : source_color = vec3(0.95, 0.35, 0.25);
uniform vec3 edge_color : source_color = vec3(0.95, 0.35, 0.25);
uniform vec3 bounds = vec3(0.0, 100.0, 50.0);
uniform int shape = 0;                // 0 rectangle, 1 cone, 2 circle, 3 capsule, 4 arc
uniform vec3 dims = vec3(0.0, 100.0, 50.0);
uniform int sweet = -1;               // the same, or -1: none
uniform vec3 sweet_dims = vec3(0.0);
uniform float progress = 0.0;
uniform float hard_cc = 0.0;
uniform float strength = 1.0;
uniform float snowy = 0.0;            // 1 on snow: the edge is drawn broader and darker, or it drowns
uniform vec3 core : source_color = vec3(1.0, 0.95, 0.85);
uniform int motif = 0;                // the champion's, as areas have (`motifs.gdshaderinc`)

#include "motifs.gdshaderinc"

const vec3 GOLD = vec3(1.0, 0.78, 0.22);

// Signed distance to a shape's edge, in units: negative inside.
float edge(int s, vec3 d, vec2 p) {
	if (s == 0) {
		vec2 q = abs(p - vec2((d.x + d.y) * 0.5, 0.0)) - vec2((d.y - d.x) * 0.5, d.z);
		return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0);
	}
	if (s == 1) {
		// d: radius, half the angle.
		return max(length(p) - d.x, abs(p.y) * cos(d.y) - p.x * sin(d.y));
	}
	if (s == 4) {
		// d: radius, half the angle, where it begins.
		return max(max(length(p) - d.x, d.z - length(p)), abs(p.y) * cos(d.y) - p.x * sin(d.y));
	}
	if (s == 2) {
		return length(p - vec2(d.x, 0.0)) - d.y;
	}
	// d: length, radius.
	return length(p - vec2(clamp(p.x, 0.0, d.x), 0.0)) - d.y;
}

// How far along its landing a point is: strikes sweep outward, a wall fills from its spine.
float along(vec2 p) {
	if (shape == 0) {
		return (p.x - dims.x) / max(dims.y - dims.x, 1.0);
	}
	if (shape == 1 || shape == 4) {
		return length(p) / dims.x;
	}
	if (shape == 2) {
		return length(p - vec2(dims.x, 0.0)) / dims.y;
	}
	return length(p - vec2(clamp(p.x, 0.0, dims.x), 0.0)) / dims.y;
}

void fragment() {
	vec2 p = vec2(mix(bounds.x, bounds.y, UV.x), (UV.y * 2.0 - 1.0) * bounds.z);
	float px = max(fwidth(p.x) + fwidth(p.y), 1.0);
	float d = edge(shape, dims, p);
	if (d > 0.0) {
		discard;
	}
	float wide = 3.5 + 2.5 * snowy + 3.0 * hard_cc;
	float line = 1.0 - smoothstep(wide, wide + px, -d);
	float t = along(p);
	float fill = 1.0 - smoothstep(progress - 0.03, progress, t);
	float front = fill * smoothstep(progress - 0.14, progress, t);
	float a = 0.12 + 0.20 * fill + 0.45 * front;
	vec3 c = color;
	if (motif > 0) {
		// 1.6 m to the motif's unit, laid from the middle of a circle, else from who strikes.
		vec2 q = (shape == 2 ? p - vec2(dims.x, 0.0) : p) / 160.0;
		float m = mark(motif, progress, q, length(q), atan(q.y, q.x)) * (0.35 + 0.65 * fill);
		c = mix(c, core, m * 0.8);
		a = max(a, 0.62 * m);
	}
	if (sweet >= 0) {
		float sd = edge(sweet, sweet_dims, p);
		float inside = 1.0 - smoothstep(-px, 0.0, sd);
		float hatch = smoothstep(0.35, 0.5, abs(fract((p.x + p.y) / 26.0) - 0.5) * 2.0 - 0.1);
		float rim = 1.0 - smoothstep(2.0, 2.0 + px, abs(sd));
		c = mix(c, GOLD, inside * 0.75);
		a = max(a + inside * hatch * 0.18, rim * 0.7);
		c = mix(c, GOLD, rim);
	}
	// Gold says it holds whoever it catches; the side's own color still runs round the outside.
	float inner = smoothstep(wide * 0.45, wide * 0.45 + px * 0.6, -d);
	vec3 rim_color = mix(mix(edge_color, vec3(1.0), 0.12 - 0.12 * snowy), GOLD, hard_cc * 0.9 * inner) * (1.0 - 0.25 * snowy);
	ALBEDO = mix(c, rim_color, line);
	ALPHA = clamp(max(a, 0.9 * line), 0.0, 1.0) * strength;
}
