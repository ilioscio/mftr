// The other two passes of a thing seen through bodies (seen_through.gd): its shape faintly where
// something hides it, then, grown a little, a stronger line round that. Each pixel is drawn once,
// however many of its faces lie behind each other there.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, depth_test_inverted, shadows_disabled;
stencil_mode read, write, compare_not_equal, 73;

uniform vec3 color : source_color = vec3(1.0);
uniform float strength = 0.38;

#include "seen_through_draw.gdshaderinc"

void fragment() {
	if (high < floor_y) {
		discard;
	}
	ALBEDO = color;
	ALPHA = strength;
}
