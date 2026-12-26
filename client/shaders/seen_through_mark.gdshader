// First pass of a thing seen through bodies (seen_through.gd): draws nothing, but marks where the
// thing itself is seen, so it never shines through its own front.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, shadows_disabled;
stencil_mode write, compare_always, 73;

#include "seen_through_draw.gdshaderinc"

void fragment() {
	ALBEDO = vec3(0.0);
	ALPHA = 0.0 * high;
}
