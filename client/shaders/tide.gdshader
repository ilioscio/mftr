// Kedge's Tide Race on the ground (docs/design/new-champion-kedge.md): a ring of running water in
// which walking one way is quick and the other slow. What it must say, in this order: whose it is
// (the edge, in the side's color), how far it reaches (the edge again), and which way it runs.
//
// The way is said by shape, not by motion alone, so a still picture tells it too: the foam comes in
// separate chevrons that point the way the water goes, sharp in front and torn out behind. They are
// brightest near the edge, where somebody decides to step in; the middle, where the fight is, stays
// quiet, for the tide lies there for eight seconds.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never;

const float ROW = 1.5;             // meters from one row of foam to the next

uniform vec3 deep : source_color = vec3(0.05, 0.13, 0.36);
uniform vec3 foam : source_color = vec3(0.93, 0.98, 1.0);
uniform vec3 edge_color : source_color = vec3(0.3, 0.85, 0.8);
uniform float radius = 800.0;
uniform float run = 1.0;          // 1 toward the middle, -1 away from it, between them slack
uniform float carried = 0.0;      // how far the water has run (m), so a turn never jumps
uniform float shown = 1.0;        // 0..1, spreads from the middle and fades with it
uniform float snowy = 0.0;

#include "motifs.gdshaderinc"

void fragment() {
	vec2 q = (UV - 0.5) * 2.0;
	float r = length(q);
	if (r > 1.0) {
		discard;
	}
	float m = r * radius * 0.01;                      // meters from the middle
	float ang = atan(q.y, q.x) / 6.2831853;
	float way = run < 0.0 ? -1.0 : 1.0;
	// Rings of chevrons, more of them farther out so one keeps about the same breadth, every other
	// row set between those before it.
	float wob = (noise(q * 9.0) - 0.5) * 0.18;
	float along = (m * way + carried + wob) / ROW;
	float row = floor(along);
	// How many is the whole row's to say, or its chevrons would be cut where the number changes; it
	// changes while the row can't be seen.
	float at = (row * ROW - carried) * way;
	float n = at > 5.6 ? 16.0 : (at > 3.2 ? 10.0 : 6.0);
	float seen = smoothstep(0.0, 0.3, min(abs(at - 5.6), abs(at - 3.2)));
	float side = abs(fract(ang * n + 0.5 * mod(row, 2.0)) - 0.5) * 2.0;      // 0 at the middle of one
	float f = (fract(along) * ROW - side * 0.75);                             // m behind its front
	float front = smoothstep(0.0, 0.04, f) * (1.0 - smoothstep(0.10, 0.22, f));
	float torn = step(0.0, f) * (1.0 - smoothstep(0.1, 0.75, f)) * smoothstep(0.5, 0.75, noise(vec2(ang * 90.0, m * 1.6 + carried * way)));
	float line = max(front, torn * 0.45) * (1.0 - smoothstep(0.42, 0.55, side)) * abs(run) * seen;
	line *= smoothstep(1.2, 2.2, m) * (1.0 - smoothstep(0.94, 0.98, r)) * mix(0.35, 0.9, smoothstep(0.45, 0.85, r));
	float px = 2.0 / radius;
	float wide = 9.0 + 3.0 * snowy;
	float outline = smoothstep(1.0 - wide * px, 1.0 - (wide - 3.0) * px, r) * (1.0 - smoothstep(1.0 - px, 1.0, r));
	float body = (0.27 + 0.08 * snowy) * (0.7 + 0.6 * noise(q * 5.0 + carried * 0.05)) * mix(0.35, 1.35, smoothstep(0.3, 0.95, r));
	vec3 c = mix(deep, foam, line);
	float a = max(body, line * 0.92);
	ALBEDO = mix(c, edge_color * (1.0 - 0.2 * snowy), outline);
	ALPHA = clamp(max(a, 0.9 * outline), 0.0, 1.0) * smoothstep(0.0, 0.15, shown - r + 0.15 * shown) * min(shown * 1.5, 1.0);
}
