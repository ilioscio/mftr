// A ward round something (23 §8): clear in the middle so what's inside still reads, bright at the
// rim, with bands of light sliding down it. For shields, and structures that can't be hurt yet.
shader_type spatial;
render_mode unshaded, blend_mix, depth_draw_never;

uniform vec3 color : source_color = vec3(0.85, 0.92, 1.0);
uniform float strength = 1.0;
varying vec3 local;

void vertex() {
	local = VERTEX;
}

void fragment() {
	float rim = 1.0 - clamp(dot(NORMAL, VIEW), 0.0, 1.0);
	float edge = pow(rim, 4.5);
	float band = 0.5 + 0.5 * sin(local.y * 9.0 + sin(local.x * 5.0 + TIME) * 1.2 + TIME * 2.6);
	// The light falls on its upper left, as on everything.
	float glint = smoothstep(0.88, 0.97, dot(NORMAL, normalize(vec3(-0.45, 0.6, 0.65))));
	ALBEDO = mix(color, vec3(1.0), edge * 0.45 + glint * 0.6) * (1.0 + 0.35 * edge);
	ALPHA = clamp(0.015 + 0.06 * band * rim * rim + edge * 0.85 + glint * 0.35, 0.0, 0.95) * strength;
}
