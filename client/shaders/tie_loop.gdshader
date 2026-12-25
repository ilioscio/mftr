// The cord lying round somebody's feet, or the knot of the Banns (ties.gd), on a flat quad.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, shadows_disabled;

#define OVER 1.0
#include "tie_loop_draw.gdshaderinc"
