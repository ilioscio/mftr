// A hit's flash (23 §8): a star of light and a ring opening round it, on a quad that faces the
// camera. `age` runs 0 to 1 over its short life; past 1 there's nothing left.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, depth_test_disabled;

uniform vec3 color : source_color = vec3(1.0, 0.8, 0.4);
uniform vec3 core_color : source_color = vec3(1.0, 0.97, 0.88);
uniform float age = 0.0;
uniform float turn = 0.0;

void vertex() {
	MODELVIEW_MATRIX = VIEW_MATRIX * mat4(
			INV_VIEW_MATRIX[0] * length(MODEL_MATRIX[0].xyz),
			INV_VIEW_MATRIX[1] * length(MODEL_MATRIX[1].xyz),
			INV_VIEW_MATRIX[2], MODEL_MATRIX[3]);
}

void fragment() {
	vec2 p = (UV - 0.5) * 2.0;
	float r = length(p);
	float a = atan(p.y, p.x) + turn;
	float left = clamp(1.0 - age, 0.0, 1.0);
	// Eight rays, every other one short, thinning as they go.
	float ray = pow(abs(cos(a * 2.0)), 14.0) + 0.55 * pow(abs(sin(a * 2.0)), 22.0);
	float star = ray * (1.0 - smoothstep(0.1, 0.35 + 0.6 * sqrt(age), r)) * left;
	float core = (1.0 - smoothstep(0.05, 0.3 * left + 0.06, r)) * left;
	float at = 0.2 + 0.7 * sqrt(age);
	float ring = (1.0 - smoothstep(0.0, 0.03 + 0.05 * left, abs(r - at))) * left * left;
	float halo = pow(clamp(1.0 - r, 0.0, 1.0), 3.0) * 0.40 * left;
	ALBEDO = mix(color * 1.25, core_color * 1.8, clamp(core + star * 0.7, 0.0, 1.0));
	ALPHA = clamp(core + star * 0.9 + ring * 0.75 + halo, 0.0, 1.0) * step(age, 1.0);
}
