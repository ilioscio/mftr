// Troth's cord, wherever it lies (docs/design/new-champion-troth.md): jet black, two strands
// twisted, with a chalk edge, and a dark line outside that so the chalk shows on snow. The tighter
// it's pulled, the whiter it burns.
//
// `v`: across, -1 to 1. `along`: meters. `px`: a pixel, in `v`. `pull`: 0 to 1. `side`: the color
// of the side whose thread it is, and how much of the chalk takes it.
vec4 cord(float v, float along, float px, float pull, vec4 side) {
	float a = abs(v);
	float twist = smoothstep(-0.25, 0.25, sin((along * 13.0 + v * 1.6) * 1.0));
	vec3 core = mix(vec3(0.012, 0.011, 0.014), vec3(0.15, 0.14, 0.16), twist * 0.8);
	vec3 chalk = mix(vec3(0.93, 0.90, 0.83), side.rgb, side.a);
	vec3 burn = mix(vec3(1.0, 0.97, 0.90), vec3(1.0, 1.0, 1.0), twist);
	// It keeps its side's color while it burns: loops take much of it, the thread itself little.
	// (Brighter than white it would bloom white again, so what is the side's stays under that.)
	burn = mix(burn * 1.5, side.rgb * 1.1, max(smoothstep(0.3, 0.9, side.a), side.a * 0.3));
	core = mix(core, burn, smoothstep(0.15, 0.85, pull));
	float edge = smoothstep(0.42 - px, 0.42 + px, a);
	float outside = smoothstep(0.72 - px, 0.72 + px, a);
	vec3 c = mix(core, chalk * (1.0 + 0.35 * pull * (1.0 - side.a)), edge);
	c = mix(c, vec3(0.02, 0.018, 0.025), outside);
	return vec4(c, 1.0 - smoothstep(1.0 - px * 1.5, 1.0, a));
}

// Both loops of a pair and the thread between them light up at the same moment, every pair at its own.
float pair_pulse(float when) {
	return when < 0.0 ? 0.0 : pow(0.5 + 0.5 * cos(TAU * (TIME / 1.1 - when)), 10.0);
}
