// The cord lying round somebody's feet, or the knot of the Banns (ties.gd), on a flat quad.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, shadows_disabled;

uniform float size = 1.0;             // half the quad, m
uniform float radius = 0.7;           // m
uniform float width = 0.12;           // m
uniform float taut = 0.0;
uniform float turns = 1.0;            // how much of the circle lies there
uniform float knot = 0.0;             // 1: three loops through each other, not one
uniform float strength = 1.0;

#include "cord.gdshaderinc"

void fragment() {
	vec2 p = (UV * 2.0 - 1.0) * size;
	float a = atan(p.y, p.x);
	if (knot > 0.5) {
		// The loop this third of the way round is over the next one.
		float third = TAU / 3.0;
		vec4 sum = vec4(0.0);
		for (int i = 0; i < 3; i++) {
			float at = third * float(i) + TIME * 0.15;
			vec2 q = p - vec2(cos(at), sin(at)) * radius * 0.62;
			float w = (length(q) - radius) / (width * 0.5);
			vec4 one = cord(w, atan(q.y, q.x) * radius, max(fwidth(w), 0.02), taut);
			sum = vec4(mix(sum.rgb, one.rgb, one.a), max(sum.a, one.a));
		}
		ALBEDO = sum.rgb;
		ALPHA = sum.a * strength;
	} else {
	float r = length(p);
	float v = (r - radius) / (width * 0.5);
	float px = max(fwidth(r) / (width * 0.5), 0.02);
	vec4 c = cord(v, a * radius, px, taut);
	ALBEDO = c.rgb;
	ALPHA = c.a * strength * step((a + PI) / TAU, turns);
	}
}
