// A guard that swallows the next ability (Rook's Counter-Toll, 29 §4.12): a bell round whoever
// holds it, drawn only where glass would be seen, at its outline and its two cast bands. What's
// inside stays clear, and it ends above the ground, where only areas are drawn.
shader_type spatial;
render_mode unshaded, blend_mix, cull_back, depth_draw_never, shadows_disabled;

uniform vec3 color : source_color = vec3(0.72, 0.40, 0.14);
uniform vec3 light : source_color = vec3(1.0, 0.82, 0.48);
uniform float strength = 1.0;

varying float band;
varying vec3 at;

void vertex() {
	band = COLOR.a;
	at = VERTEX;
}

void fragment() {
	float edge = pow(1.0 - clamp(dot(normalize(NORMAL), normalize(VIEW)), 0.0, 1.0), 2.6);
	// A gleam goes round it, so it's seen to be up.
	float gleam = pow(0.5 + 0.5 * sin(atan(at.z, at.x) + TIME * 3.0 + at.y * 0.8), 24.0);
	float cast_band = smoothstep(0.35, 0.8, band);
	ALBEDO = mix(color, light, clamp(gleam * 0.8 + edge * 0.35, 0.0, 1.0));
	ALPHA = clamp(edge * 0.95 + cast_band * 0.62 + gleam * 0.22, 0.0, 0.95) * strength;
}
