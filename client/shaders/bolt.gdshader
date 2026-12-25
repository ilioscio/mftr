// An attack's bolt (23 §8): a hot head with a tail of the shooter's color tapering behind it, on
// a flat quad whose +x is the way it flies. Laid over what's under it rather than added, so it
// reads on snow as well as on a dark lane.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never;

uniform vec3 color : source_color = vec3(0.4, 0.7, 1.0);
const float HEAD = 0.78;        // where the head is along the quad
const float LONG = 3.2;         // the quad's length over its width

void fragment() {
	vec2 p = vec2((UV.x - HEAD) * LONG, UV.y - 0.5) * 2.0;     // 1 = half the quad's width
	float behind = clamp(-p.x / (HEAD * LONG * 2.0), 0.0, 1.0);
	// The head is round in front; behind it the width narrows, wavering a little.
	float wide = (1.0 - behind) * (1.0 + 0.12 * sin(TIME * 40.0 + p.x * 3.0) * step(0.02, behind));
	float d = p.x > 0.0 ? length(p) : abs(p.y) / max(wide, 0.001);
	float glow = pow(clamp(1.0 - d, 0.0, 1.0), 1.6) * (1.0 - behind * behind);
	float core = (1.0 - smoothstep(0.22, 0.5, d)) * (1.0 - smoothstep(0.0, 0.42, behind));
	ALBEDO = mix(color * (0.8 + 0.5 * glow), mix(color, vec3(1.0), 0.8) * 1.7, core);
	ALPHA = clamp(glow * 1.15 + core, 0.0, 1.0);
}
