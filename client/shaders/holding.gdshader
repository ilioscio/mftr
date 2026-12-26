// Kedge's Holding Ground (docs/design/new-champion-kedge.md): the ring round her anchor in which
// nobody dashes, blinks, or is pushed or pulled. The side's color says whose; inside it runs a
// mooring rope pulled taut and pegged down: nothing here leaves the ground. It stands still, where
// the tide runs, so the two are never taken for each other when they lie together.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never;

uniform vec3 deep : source_color = vec3(0.02, 0.2, 0.34);
uniform vec3 rope : source_color = vec3(0.93, 0.86, 0.70);
uniform vec3 edge_color : source_color = vec3(0.3, 0.85, 0.8);
uniform float radius = 350.0;
uniform float shown = 1.0;        // 0..1: the rope is drawn round while it's only shown, not yet held
uniform float snowy = 0.0;

void fragment() {
	vec2 q = (UV - 0.5) * 2.0;
	float r = length(q);
	if (r > 1.0) {
		discard;
	}
	float d = (1.0 - r) * radius;                     // units in from the edge
	float turn = atan(q.x, q.y) / 6.2831853 + 0.5;
	float outline = 1.0 - smoothstep(5.0 + 2.0 * snowy, 8.0 + 2.0 * snowy, d);
	float on = step(turn, shown);
	float band = smoothstep(11.0, 13.0, d) * (1.0 - smoothstep(25.0, 27.0, d)) * on;
	float twist = abs(fract(turn * 72.0 + d * 0.045) - 0.5) * 2.0;
	float k = turn * 8.0;
	float peg_x = abs(fract(k) - 0.5) * 2.0 * 3.1415927 * r * radius / 8.0;   // units along the ring
	float peg = (1.0 - smoothstep(9.0, 11.0, peg_x)) * smoothstep(4.0, 6.0, d) * (1.0 - smoothstep(44.0, 47.0, d)) * step(floor(k) / 8.0 + 0.0625, shown);
	vec3 c = mix(deep, mix(rope * 0.35, rope, smoothstep(0.15, 0.5, twist)), band);
	c = mix(c, rope * 0.22, peg);
	c = mix(c, edge_color * (1.0 - 0.2 * snowy), outline * (1.0 - peg));
	ALBEDO = c;
	ALPHA = max(max((0.16 + 0.1 * snowy) * smoothstep(0.2, 1.0, r), 0.92 * max(band, peg)), 0.9 * outline);
}
