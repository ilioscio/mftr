// Laid over a champion's body (25 §4.6): a soul's light, or the grave-light in somebody raised.
// The edges glow, a slow band climbs the body, and what's between is washed in the color.
shader_type spatial;
render_mode unshaded, blend_mix, depth_draw_never, shadows_disabled;

uniform vec4 tint : source_color = vec4(1.0, 0.36, 0.78, 1.0);
uniform float body = 0.4;
uniform float rim = 1.0;
uniform float flow = 1.0;

varying vec3 at;

void vertex() {
	at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	float edge = pow(1.0 - clamp(dot(normalize(NORMAL), normalize(VIEW)), 0.0, 1.0), 2.0);
	float band = smoothstep(0.75, 1.0, sin(at.y * 5.0 - TIME * 3.5 + sin(at.x * 4.0 + TIME) * 0.8)) * flow;
	vec3 pale = mix(tint.rgb, vec3(1.0), 0.35);
	// Light from above over the wash, or the folds and the face drown in one flat color.
	float form = 0.12 + 0.62 * clamp(dot(normalize(NORMAL), normalize((VIEW_MATRIX * vec4(0.35, 1.0, 0.45, 0.0)).xyz)), 0.0, 1.0);
	ALBEDO = mix(tint.rgb * 0.8 * form, pale * 1.15, clamp(edge * rim + band * 0.6, 0.0, 1.0));
	ALPHA = clamp(body * 0.55 + edge * rim * 0.8 + band * 0.45, 0.0, 0.95);
}
