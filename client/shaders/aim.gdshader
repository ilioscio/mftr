// What a cast would cover, shown before it's made (25 §8): everything within `radius` of a line,
// around each of some points, or the inside of a corner list. A steady outline at the true edge and a light, even inside:
// nothing fills or moves, so it can't be taken for a telegraph of something on its way.
//
// Drawn on a flat quad whose UV spans `bounds` (from xy to zw), in units.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, depth_test_disabled;

const int MOST = 48;
uniform vec4 bounds = vec4(0.0, 0.0, 1.0, 1.0);
uniform vec2 points[MOST];
uniform int count = 1;
uniform int kind = 0;                 // 0 a line through the points, 1 around each, 2 the area inside
uniform float radius = 50.0;
uniform vec3 fill_color : source_color = vec3(1.0);
uniform vec3 line_color : source_color = vec3(1.0);
uniform float fill = 0.1;
uniform float line = 0.8;
uniform float width = 4.0;
uniform float dash = 0.0;             // length of a dash and of a gap (0: unbroken)

void fragment() {
	vec2 p = mix(bounds.xy, bounds.zw, UV);
	float px = max(fwidth(p.x) + fwidth(p.y), 1.0) * 0.6;
	float d = 1e9;
	float went = 0.0;                 // how far along the line the nearest point is
	float before = 0.0;
	float turn = 1.0;
	int last = kind == 2 ? count : kind == 1 ? 0 : count - 1;
	if (count == 1) {
		d = length(p - points[0]);
		went = (atan(p.y - points[0].y, p.x - points[0].x) + PI) * radius;
	}
	for (int i = 0; kind == 1 && i < count; i++) {
		d = min(d, length(p - points[i]));
	}
	for (int i = 0; i < last; i++) {
		vec2 a = points[i];
		vec2 b = points[(i + 1) % count];
		vec2 e = b - a;
		vec2 w = p - a;
		float len = max(length(e), 0.001);
		float t = clamp(dot(w, e) / (len * len), 0.0, 1.0);
		float near = length(w - e * t);
		if (near < d) {
			d = near;
			went = before + t * len;
		}
		before += len;
		bvec3 side = bvec3(p.y >= a.y, p.y < b.y, e.x * w.y > e.y * w.x);
		if (all(side) || all(not(side))) {
			turn = -turn;
		}
	}
	d = kind == 2 ? d * turn : d - radius;
	if (d > 0.0) {
		discard;
	}
	float rim = 1.0 - smoothstep(width, width + px, -d);
	if (dash > 0.0) {
		float s = abs(fract(went / (dash * 2.0)) - 0.5) * 2.0 * dash;
		rim *= smoothstep(dash * 0.5 - px, dash * 0.5 + px, s);
	}
	// A dark seam inside the outline keeps it readable on snow and sand alike.
	float seam = (1.0 - smoothstep(width * 2.0, width * 2.0 + px, -d)) * (1.0 - rim) * step(0.001, fill);
	ALBEDO = mix(mix(fill_color, fill_color * 0.12, seam), line_color, rim);
	ALPHA = max(max(fill, seam * line * 0.6), rim * line) * smoothstep(0.0, px, -d);
}
