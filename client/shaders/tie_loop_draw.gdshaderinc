// What tie_loop.gdshader and tie_loop_over.gdshader draw; OVER is how strongly.
uniform float size = 1.0;             // half the quad, m
uniform float radius = 0.7;           // m
uniform float width = 0.12;           // m
uniform float taut = 0.0;
uniform float turns = 1.0;            // how much of the circle lies there
uniform float knot = 0.0;             // 1: three loops through each other, not one
uniform float strength = 1.0;
uniform vec4 side_color = vec4(0.0);  // as in tie_draw.gdshaderinc
uniform float beat = -1.0;
uniform float marks = 0.0;            // beads on the loop: the two loops of one thread have as many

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
			vec4 one = cord(w, atan(q.y, q.x) * radius, max(fwidth(w), 0.02), taut, side_color);
			sum = vec4(mix(sum.rgb, one.rgb, one.a), max(sum.a, one.a));
		}
		ALBEDO = sum.rgb;
		ALPHA = sum.a * strength * OVER;
	} else {
	float r = length(p);
	float v = (r - radius) / (width * 0.5);
	float px = max(fwidth(r) / (width * 0.5), 0.02);
	vec4 c = cord(v, a * radius, px, taut, side_color);
	float shown = c.a * step((a + PI) / TAU, turns);
	if (marks > 0.5) {
		// The nearest bead; they all go round together.
		float part = TAU / marks;
		float at = (floor((a - TIME * 0.7) / part) + 0.5) * part + TIME * 0.7;
		float d = distance(p, vec2(cos(at), sin(at)) * radius) / 0.17;
		float dp = max(fwidth(d), 0.02);
		vec3 bead = mix(vec3(1.0, 0.98, 0.92) * 1.2, vec3(0.02, 0.018, 0.025), smoothstep(0.7 - dp, 0.7 + dp, d));
		float in_bead = 1.0 - smoothstep(1.0 - dp, 1.0, d);
		c.rgb = mix(c.rgb, bead, in_bead);
		shown = max(shown, in_bead);
	}
	c.rgb += pair_pulse(beat) * 0.6;
	ALBEDO = c.rgb;
	ALPHA = shown * strength * OVER;
	}
}
