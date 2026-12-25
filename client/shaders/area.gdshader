// Delayed ground AoE telegraph (05 §1 grammar): a crisp outline at the true radius from cast
// start, an inside that fills radially toward the edge exactly at detonation (so you can read
// how long you have), and a bright flash on detonation. Drawn on a flat quad of 2R × 2R.
//
// The outline is the team's color (who it threatens, 05 §1.3); the inside is the champion's
// signature color and one of its motifs (14 §4.4), so a Rockfall reads as rocks about to land and
// a Hail of Arrows as arrows: 0 plain, 1 cracks, 2 rocks, 3 frost, 4 flames, 5 bones, 6 stars,
// 7 arrows, 8 sigil, 9 shadow.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never;

uniform vec3 color : source_color = vec3(0.95, 0.35, 0.25);   // the inside (signature)
uniform vec3 core : source_color = vec3(1.0, 0.95, 0.85);     // the motif's bright marks
uniform vec3 edge_color : source_color = vec3(0.95, 0.35, 0.25);  // the outline (team)
uniform int motif = 0;
uniform float radius = 160.0;
uniform float progress = 0.0;     // 0 at cast, 1 at detonation
uniform float detonated = 0.0;    // 0..1 flash fade after detonation
uniform vec3 rim_color : source_color = vec3(1.0);  // hard CC: a gold outline (05 §1)
uniform float hard_cc = 0.0;
uniform float snowy = 0.0;        // 1 on snow: the outline is drawn broader and darker, or it drowns

#include "motifs.gdshaderinc"

void fragment() {
	vec2 p = (UV - 0.5) * 2.0 * radius;
	float r = length(p) / radius;
	if (r > 1.0) {
		discard;
	}
	vec2 q = p / radius;
	float ang = atan(q.y, q.x);
	float px = 2.0 / radius;                       // ~2 u of edge softness
	float wide = 6.0 + 2.0 * snowy + 3.0 * hard_cc;
	float outline = smoothstep(1.0 - wide * px, 1.0 - (wide - 3.0) * px, r) * (1.0 - smoothstep(1.0 - px, 1.0, r));
	float fill = 1.0 - smoothstep(progress - px * 2.0, progress, r);
	float front = fill * smoothstep(progress - 0.08, progress, r);   // the growing fill's edge
	float grain = hash(floor(p * 0.25) + floor(TIME * 12.0)) * 0.08;
	float m = motif == 0 ? 0.0 : mark(motif, progress, q, r, ang);
	vec3 c = mix(color, core, clamp(m * (0.55 + 0.45 * progress), 0.0, 1.0));
	float a = 0.10 + (0.22 + 0.2 * snowy) * fill + grain * fill + 0.55 * front + 0.42 * m;
	if (motif == 2) {
		// Rock shadows read dark, not bright.
		c = mix(color, color * 0.25, m);
	}
	if (detonated > 0.0) {
		c = mix(c, mix(core, vec3(1.0, 0.95, 0.8), 0.3), 0.6 * detonated);
		a = max(a, 0.85 * detonated);
	}
	// Gold says it holds whoever it catches; the side's own color still runs round the outside.
	float inner = 1.0 - smoothstep(1.0 - 2.2 * px, 1.0 - 1.6 * px, r);
	vec3 rim = mix(mix(edge_color, vec3(1.0), 0.12 - 0.12 * snowy), rim_color, 0.9 * hard_cc * inner) * (1.0 - 0.2 * snowy);
	ALBEDO = mix(c, rim, outline);
	ALPHA = clamp(max(a, 0.9 * outline), 0.0, 1.0);
}
