// A tunnel's mouth (25 §4.1): a dark well on the ground with a swirl drawn into it at the way in
// and pushed out of it at the way out, chevrons pointing along the tunnel, and a rim in the
// color of whoever opened it. Drawn on a flat quad of 2R x 2R whose +x points down the tunnel.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never;

uniform vec3 color : source_color = vec3(0.75, 0.6, 0.4);
uniform vec3 edge_color : source_color = vec3(0.3, 0.6, 1.0);
uniform float open = 0.0;      // 0 shut to 1 open
uniform float inward = 1.0;    // 1 the way in, -1 the way out

void fragment() {
	vec2 q = (UV - 0.5) * 2.0;
	float r = length(q);
	float size = mix(0.15, 1.0, open);
	if (r > size) {
		discard;
	}
	float e = r / size;
	float ang = atan(q.y, q.x);
	float swirl = sin(ang * 3.0 + inward * (e * 9.0 + TIME * 5.0));
	float arms = smoothstep(0.35, 0.95, swirl) * smoothstep(0.12, 0.5, e) * (1.0 - smoothstep(0.75, 0.95, e));
	vec3 c = mix(vec3(0.015, 0.012, 0.02), color * 0.45, smoothstep(0.35, 0.9, e));
	c = mix(c, color * 1.25, arms * 0.7);
	// Chevrons down the middle, only at the way in.
	float x = q.x * 2.2 - TIME * 1.4 - abs(q.y) * -1.6;
	float chevron = step(0.0, inward) * step(abs(q.y), 0.34 * size) * smoothstep(0.62, 0.72, fract(x)) * (1.0 - smoothstep(0.8, 0.95, e));
	c = mix(c, vec3(1.0, 0.95, 0.8), chevron * 0.85);
	float rim = smoothstep(0.86, 0.90, e);
	ALBEDO = mix(c, mix(edge_color, vec3(1.0), 0.08), rim);
	ALPHA = clamp(0.92 * open + rim, 0.0, 1.0) * smoothstep(0.0, 0.15, open);
}
