// The season's grass (15 §3, §9), shared by the ground and the cliffs' tops so the forest's floor
// and the lane's verge are one meadow. Include world.gdshaderinc first.

uniform vec3 grass_dark : source_color = vec3(0.14, 0.25, 0.12);
uniform vec3 grass_mid : source_color = vec3(0.20, 0.32, 0.14);
uniform vec3 grass_light : source_color = vec3(0.30, 0.41, 0.17);
uniform vec3 grass_gloom : source_color = vec3(0.10, 0.19, 0.15);   // under the canopy, by walls
uniform vec3 flower_a : source_color = vec3(0.40, 0.24, 0.55);
uniform vec3 flower_b : source_color = vec3(0.30, 0.42, 0.68);
uniform vec3 flower_c : source_color = vec3(0.70, 0.62, 0.22);
// 1 under snow: drifts are painted where the grass was.
uniform float snow_ground = 0.0;

// The meadow at `p`: `broad` and `fine` are macro noise a few meters and about a meter across.
// Gives its height too, for tufts to stand over the dirt's edge.
vec3 grass_color(vec2 p, float footprint, vec4 broad, vec4 fine, float gloom, out float height) {
	int layer = snow_ground > 0.5 ? W_SNOW : W_GRASS;
	vec4 g = w_paint(p, layer, footprint);
	if (world_detail >= 1) {
		// The painting again from elsewhere, in patches: no eye finds the repeat.
		vec4 g2 = w_paint(p + vec2(3.37, 5.21), layer, footprint);
		g = mix(g, g2, smoothstep(0.42, 0.58, fine.a));
	}
	height = g.a;
	// Broad patches of light and shade, meters across, then the tufts' own tone.
	float tone = g.r + (broad.r - 0.5) * 0.5 + (fine.b - 0.5) * 0.2;
	vec3 c = mix(grass_dark, grass_mid, smoothstep(0.12, 0.52, tone));
	c = mix(c, grass_light, smoothstep(0.46, 0.92, tone + (broad.g - 0.5) * 0.3));
	c = mix(c, grass_gloom * (0.65 + 0.7 * g.r), gloom);
	c *= 0.8 + 0.2 * g.b;
	if (snow_ground > 0.5) {
		// Glints in the snow's crust.
		return c * (1.0 + 0.5 * g.g);
	}
	// Flowers: clusters of specks where a broad noise is high, never evenly sprinkled.
	float cluster = smoothstep(0.74, 0.86, broad.b) * (1.0 - gloom * 0.6);
	if (cluster <= 0.0 || world_detail < 1) {
		return c;
	}
	float speck = w_specks(p, 9.0, 0.3, 0.22) * cluster;
	vec3 bloom = broad.a < 0.42 ? flower_a : (broad.a < 0.58 ? flower_b : flower_c);
	return mix(c, bloom, speck * 0.75);
}
