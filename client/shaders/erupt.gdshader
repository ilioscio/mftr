// What bursts out of the ground (29 §4.12): ice, bone and stone. One MultiMesh per material
// (erupt.gd); each instance rises past its height, stands, and goes, all worked out here from
// when it was born, so nothing is written to it after that.
//   INSTANCE_CUSTOM  born (s), how long it lasts (s), seed 0-1, how much light it gives
//   COLOR            the mesh's shading (vertex) times the instance's color
shader_type spatial;
render_mode cull_disabled, shadows_disabled;

uniform float now = 0.0;       // seconds, on erupt.gd's clock
uniform float gloss = 0.0;     // 1 for ice: smooth, and lit at its edges

varying vec3 tint;
varying float light;

void vertex() {
	float age = now - INSTANCE_CUSTOM.x;
	float life = INSTANCE_CUSTOM.y;
	float up = clamp(age / 0.09, 0.0, 1.0);
	float over = sin(clamp((age - 0.09) / 0.14, 0.0, 1.0) * 3.14159) * 0.14;
	float down = clamp((age - life + 0.22) / 0.22, 0.0, 1.0);
	float h = max((1.0 - (1.0 - up) * (1.0 - up)) + over - down * down, 0.0);
	if (age < 0.0 || age > life) {
		h = 0.0;
	}
	VERTEX.y *= h;
	VERTEX.xz *= h > 0.0 ? mix(0.7, 1.0, min(h, 1.0)) : 0.0;
	tint = COLOR.rgb;
	light = INSTANCE_CUSTOM.w * (1.0 - smoothstep(0.0, life, age) * 0.7);
}

void fragment() {
	float edge = pow(1.0 - abs(dot(normalize(NORMAL), normalize(VIEW))), 2.0);
	ALBEDO = tint;
	ROUGHNESS = mix(0.9, 0.18, gloss);
	SPECULAR = mix(0.2, 0.7, gloss);
	EMISSION = tint * light * (0.35 + gloss * edge * 1.2);
}
