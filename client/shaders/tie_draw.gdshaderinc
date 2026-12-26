// What tie.gdshader and tie_over.gdshader draw; OVER is how strongly.
uniform vec3 from_at;
uniform vec3 to_at;
uniform float width = 0.2;            // m
uniform float sag = 0.5;              // m, in the middle
uniform float taut = 0.0;             // 0 slack, 1 about to haul
uniform float friend = 0.0;           // 1: two fine cords wound round each other, between friends
uniform vec2 shown = vec2(0.0, 1.0);  // the part that's there: it's thrown, and it snaps
uniform float curl = 0.0;             // a snapped half whips back (m)
uniform float run = 0.0;              // how far the pull's beads have come (m)
uniform float lying = 0.0;            // 1: flat on the ground, not facing the camera
uniform float strength = 1.0;
uniform vec4 side_color = vec4(0.0); // whose thread it is; its alpha: how much of the chalk takes it
uniform float beat = -1.0;            // when in the second this pair pulses; -1: never

#include "cord.gdshaderinc"

varying float len;

vec3 place(float t) {
	vec3 p = mix(from_at, to_at, t);
	p.y -= sag * 4.0 * t * (1.0 - t);
	// A tight one hums.
	p.y += sin(TIME * 90.0) * 0.03 * taut * sin(t * PI);
	float loose = shown.x > 0.0 ? 1.0 - t : t;
	p.y += curl * sin(loose * 16.0 + TIME * 30.0) * loose;
	return p;
}

void vertex() {
	float t = mix(shown.x, shown.y, UV.x);
	vec3 p = place(t);
	vec3 on = normalize(place(t + 0.01) - place(t - 0.01));
	vec3 side = normalize(cross(on, lying > 0.5 ? vec3(0.0, 1.0, 0.0) : normalize(CAMERA_POSITION_WORLD - p)));
	VERTEX = p + side * (UV.y - 0.5) * width * mix(1.0, 1.35, taut);
	len = length(to_at - from_at);
	UV.x = t;
}

void fragment() {
	float v = UV.y * 2.0 - 1.0;
	float s = UV.x * len;
	float px = max(fwidth(v), 0.02);
	vec4 c;
	if (friend > 0.5) {
		float w = sin(s * 4.2) * 0.55;
		vec4 one = cord((v - w) / 0.42, s, px / 0.42, taut, side_color);
		vec4 two = cord((v + w) / 0.42, s, px / 0.42, taut, side_color);
		bool over = cos(s * 4.2) > 0.0;
		vec4 top = over ? one : two;
		vec4 under = over ? two : one;
		c = vec4(mix(under.rgb, top.rgb, top.a), max(top.a, under.a));
	} else {
		c = cord(v, s, px, taut, side_color);
		// The pull runs in from both ends as dark beads on the white.
		float in_from_end = min(UV.x, 1.0 - UV.x) * len;
		float bead = abs(fract((in_from_end - run) / 0.8) - 0.5) * 2.0 + abs(v) * 0.7;
		c.rgb = mix(c.rgb, vec3(0.02), taut * 0.75 * smoothstep(0.95, 1.05, bead) * step(abs(v), 0.76));
	}
	c.rgb += pair_pulse(beat) * 0.35 * (1.0 - taut);
	ALBEDO = c.rgb;
	ALPHA = c.a * strength * OVER;
}
