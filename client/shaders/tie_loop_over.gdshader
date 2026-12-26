// The same loop once more, faintly and over the bodies that stand on it (see tie_over.gdshader).
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, depth_test_disabled, shadows_disabled;

#define OVER 0.3
#include "tie_loop_draw.gdshaderinc"
