// The world's shared look (15 §7): noise for the procedural materials, the fog of war, and one
// lighting model for the ground, the cliffs and the props, so they sit in the same light.
//
// Include clouds.gdshaderinc first.

global uniform sampler2D fog_map : filter_linear;
global uniform vec2 fog_size;
global uniform float fog_on;
// Settings → Graphics → World detail (D81): 2 high, everything; 1 medium, without the extras (the
// bed under the water, its caustics); 0 low, only the paintings and their shade.
global uniform int world_detail;

// The painted materials (15 §3.1, `mftr_client::materials`): grass, dirt, paving, rock, water and
// snow as tone, mask, openness and height, painted at load and colored here by the season. Four
// fBms in one texture stand where the shaders used to add up octaves (one fetch for sixteen).
// Both are read at a mip level worked out once a pixel (`w_footprint`), so they can be read
// inside branches, and cheaply: gradients cost several times a plain fetch on integrated GPUs.
global uniform sampler2DArray world_paint : filter_linear_mipmap, repeat_enable;
global uniform sampler2D world_macro : filter_linear_mipmap, repeat_enable;
const float W_PAINT_M = 8.0;             // what a painting's side covers, meters
const float W_PAINT_TEXELS = 7.0;        // log2 of its texels a meter
const int W_GRASS = 0;
const int W_DIRT = 1;
const int W_PAVING = 2;
const int W_ROCK = 3;
const int W_WATER = 4;
const int W_SNOW = 5;
const int W_LEAVES = 6;
// The still world's shade over the map and a margin (`mftr_client::shade`): R openness (occlusion),
// G the sun past what stands still, for presets without shadows (`baked_sun` 1).
uniform sampler2D shade_map : filter_linear, repeat_disable, hint_default_white;
uniform vec4 shade_rect = vec4(0.0, 0.0, 1.0, 1.0);   // its corner and size (m)
global uniform float baked_sun;

// log2 of the meters a pixel covers at `p` (meters): the mean of its two axes, so the ground,
// seen at a slant, stays crisp.
float w_footprint(vec2 p) {
	vec2 dx = dFdx(p);
	vec2 dy = dFdy(p);
	return 0.25 * log2(max(dot(dx, dx) * dot(dy, dy), 1e-16));
}

vec4 w_paint(vec2 p, int layer, float footprint) {
	return textureLod(world_paint, vec3(p / W_PAINT_M, float(layer)), footprint + W_PAINT_TEXELS - 0.35);
}

// Four fBms, 0..1 about 0.5, their broadest shapes `size` meters across.
vec4 w_macro(vec2 p, float size, float footprint) {
	return textureLod(world_macro, p / (size * 16.0), footprint + 5.0 - log2(size));
}

// Openness and the baked sun at a point on the map (m).
vec2 w_shade(vec2 p) {
	return textureLod(shade_map, (p - shade_rect.xy) / shade_rect.zw, 0.0).rg;
}

// An integer hash (PCG 2D) of the point's 1/16 grid cell: exact at any world coordinate. (The
// classic fract-of-a-product hash lost precision tens of meters from the origin and drew the
// noise as big flat triangles.)
uvec2 w_pcg2d(uvec2 v) {
	v = v * 1664525u + 1013904223u;
	v.x += v.y * 1664525u;
	v.y += v.x * 1664525u;
	v = v ^ (v >> 16u);
	v.x += v.y * 1664525u;
	v.y += v.x * 1664525u;
	v = v ^ (v >> 16u);
	return v;
}

float w_hash(vec2 p) {
	uvec2 u = uvec2(ivec2(floor(p * 16.0 + 0.5)) + ivec2(1 << 20));
	return float(w_pcg2d(u).x >> 8u) / 16777215.0;
}

vec2 w_hash2(vec2 p) {
	return vec2(w_hash(p), w_hash(p + 19.19));
}

// Round specks: in a grid of `cells` per meter, a dot of `size` (share of a cell) at a jittered
// spot in the cells whose hash passes `keep`. 1 inside a dot, soft at its edge.
float w_specks(vec2 p, float cells, float size, float keep) {
	vec2 g = p * cells;
	vec2 i = floor(g);
	vec2 o = 0.25 + 0.5 * w_hash2(i + 11.0);
	float d = length(g - i - o);
	return step(1.0 - keep, w_hash(i + 5.0)) * (1.0 - smoothstep(size * 0.6, size, d));
}

// Fog of war (the minimap's vision grid): what our team doesn't see is darkened and cooled.
vec3 w_fogged(vec3 c, vec3 wp) {
	if (fog_on < 0.5 || fog_size.x <= 0.0) {
		return c;
	}
	vec2 uv = wp.xz / fog_size;
	float seen = texture(fog_map, clamp(uv, vec2(0.002), vec2(0.998))).r;
	vec3 dark = mix(vec3(dot(c, vec3(0.3, 0.55, 0.15))), c, 0.45) * vec3(0.42, 0.46, 0.58);
	return mix(dark, c, seen);
}

// The shared light() body: a wrapped Lambert (the shadowed side falls off softly), cloud
// shadows on the sun only, and a little of the sun bounced back off the ground into the faces
// turned from it, so a shaded cliff reads as warm stone rather than the sky's blue. The shade's
// coolness is the environment's sky fill (the season's).
#define WORLD_LIGHT 	float ndl = clamp((dot(NORMAL, LIGHT) + 0.3) / 1.3, 0.0, 1.0); 	DIFFUSE_LIGHT += LIGHT_COLOR / PI * (ndl * ATTENUATION * (LIGHT_IS_DIRECTIONAL ? cloud_sun : 1.0) + (LIGHT_IS_DIRECTIONAL ? 0.2 * (1.0 - ndl) : 0.0));
