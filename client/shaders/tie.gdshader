// A thread between two places (ties.gd): a ribbon that always faces the camera, hanging between its
// ends while it's slack and straight while it's pulled. Drawn on a strip whose UV.x goes from one
// end to the other and UV.y across.
shader_type spatial;
render_mode unshaded, blend_mix, cull_disabled, depth_draw_never, shadows_disabled;

#define OVER 1.0
#include "tie_draw.gdshaderinc"
