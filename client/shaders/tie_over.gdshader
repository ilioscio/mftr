// The same thread once more, faintly and over everybody: in a packed fight it would be hidden
// behind the bodies it runs between (tie.gdshader draws it where it's in the open).
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, depth_test_disabled, shadows_disabled;

#define OVER 0.38
#include "tie_draw.gdshaderinc"
