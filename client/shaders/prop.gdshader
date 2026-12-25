// Map props (structures, trees, rocks; `art/props`): the champions' look (10 §2, D80) so the map
// and its characters belong together: the mesh's normals, smooth across bends and crisp at
// creases (a rock stays cut, a canopy rounds), vertex colors as albedo (alpha = baked
// occlusion), the team color on `accent` and `accent_glow`. A soft world-space grain stands in
// for texture (05 §3), and the fog of war darkens what our team doesn't see.
shader_type spatial;
render_mode specular_disabled;
#include "res://shaders/clouds.gdshaderinc"
#include "res://shaders/world.gdshaderinc"

// 0 skin, 1 cloth, 2 metal, 3 emissive, 4 accent, 5 accent_glow (`MftrModel.surface_slots`).
uniform int slot = 1;
uniform vec3 team_accent : source_color = vec3(0.25, 0.55, 1.0);
uniform float exposure = 0.8;
// Scenery drawn in batches gets a per-instance tint (MultiMesh color): a little variety.
uniform bool instance_tint = false;
// Grass and trees move a little in the wind (meters of sway per meter of height).
uniform float sway = 0.0;
// Grass leans away from whoever walks through it (`map_view.gd`): their places and widths (m).
uniform vec4 walkers[8];
uniform int walker_count = 0;
// 1 while a structure is protected (an earlier one in its lane stands): a faint cold sheen.
uniform float protected_glow = 0.0;
// The season's snow (15 §9): how much of every upward facet is covered, and its color.
uniform float snow = 0.0;
// How patchily: 0.25 lies nearly everywhere it can (snow), more leaves bare ground (a rock's moss).
uniform float snow_ragged = 0.25;
uniform vec3 snow_color : source_color = vec3(0.86, 0.9, 0.96);

// What it's covered in, from the painted materials (15 §3.1): 0 stone and wood, a soft wear;
// 1 needles and leaves: their light comes from the crown's round shape, not each leaf's face.
uniform float leafy = 0.0;
// 1 raw rock: grained and chipped, as the cliffs are.
uniform float rocky = 0.0;
// Whose leaves: 0 a broadleaf's, 1 a conifer's needles.
uniform float needles = 0.0;
// How high it stands (m, at scale 1), for the light falling off down a tree; 0 for none.
uniform float crown_height = 0.0;

varying vec3 world_pos;
varying vec3 tint;
varying float up_tree;

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	if (sway > 0.0) {
		float h = max(VERTEX.y, 0.0);
		// The wind (atmosphere.gd's way): a breeze always, and gusts that cross the map as waves.
		float along = world_pos.x * 0.93 + world_pos.z * 0.37;
		float gust = sin(along * 0.22 - TIME * 0.9) * 0.5 + 0.5;
		gust *= gust;
		float breeze = sin(TIME * 2.1 + world_pos.x * 0.9 + world_pos.z * 0.6);
		vec2 lean = vec2(0.93, 0.37) * (breeze * (0.45 + 0.7 * gust) + gust * 1.5) * sway * h;
		if (walker_count > 0) {
			vec2 root = MODEL_MATRIX[3].xz;
			for (int i = 0; i < walker_count; i++) {
				vec2 off = root - walkers[i].xy;
				float near = 1.0 - smoothstep(0.35, 1.15, length(off) / max(walkers[i].z * 1.6, 0.1));
				lean += normalize(off + 0.001) * near * h * 0.85;
				VERTEX.y *= 1.0 - 0.3 * near;
			}
		}
		// In the prop's own turned and scaled space.
		vec3 local = vec3(lean.x, 0.0, lean.y) * mat3(MODEL_MATRIX);
		VERTEX += local / max(dot(MODEL_MATRIX[0].xyz, MODEL_MATRIX[0].xyz), 0.01);
	}
	if (leafy > 0.0) {
		vec3 crown = VERTEX - vec3(0.0, crown_height * 0.3, 0.0);
		crown.y = max(crown.y, 0.0) * 0.8 + 0.25 * length(crown.xz);
		NORMAL = normalize(mix(NORMAL, normalize(crown + vec3(0.0, 0.001, 0.0)), mix(0.93, 0.75, needles) * leafy));
	}
	up_tree = crown_height > 0.0 ? clamp(VERTEX.y / crown_height, 0.0, 1.0) : 1.0;
	tint = instance_tint ? INSTANCE_CUSTOM.rgb * 2.0 : vec3(1.0);
}

void fragment() {
	cloud_sun = cloud_shade(world_pos);
	vec3 c = COLOR.rgb * tint;
	if (slot == 4) {
		c = team_accent * (0.5 + 0.5 * dot(COLOR.rgb, vec3(0.3333)));
	} else if (slot == 5) {
		c = mix(team_accent, vec3(1.0), 0.2);
	}
	if (slot < 3) {
		// The wear of its surface, painted: along the ground and up its height at once.
		vec2 p = vec2(world_pos.x + world_pos.z * 0.6, world_pos.z * 0.5 - world_pos.y);
		float footprint = w_footprint(p);
		float g = w_macro(p, 0.45, footprint).r;
		if (snow > 0.0) {
			// Snow settles on the facets that look up, ragged at its edge.
			float up = (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).y;
			float cover = smoothstep(0.42, 0.62, up + (g - 0.5) * snow_ragged) * snow;
			c = mix(c, snow_color * (0.92 + 0.1 * g) * tint, cover);
		}
		c *= 0.84 + 0.32 * g;
		if (rocky > 0.0) {
			vec2 q = vec2(world_pos.x, world_pos.z * 0.829 - world_pos.y * 0.559) * 1.1;
			vec4 r = w_paint(q, W_ROCK, w_footprint(q));
			c *= 0.4 + 1.2 * r.r;
		}
		if (leafy > 0.0) {
			// Its leaves, painted on the plane the camera looks at (it never turns), so they lie
			// unstretched over every bough.
			vec2 q = vec2(world_pos.x, world_pos.z * 0.829 - world_pos.y * 0.559);
			vec4 leaf = w_paint(q, W_LEAVES, w_footprint(q));
			vec2 spray = mix(leaf.rb, leaf.ga, needles);
			c *= (0.12 + 1.85 * spray.x) * mix(0.7, 1.0, spray.y);
		}
		// The light falls off down into a tree.
		c *= mix(vec3(0.56, 0.62, 0.74), vec3(1.16, 1.13, 1.0), up_tree * up_tree * (3.0 - 2.0 * up_tree));
	}
	if (slot < 3) {
		c = w_soak(c, wetness * 0.7 * cloud_receive);
	}
	vec3 lit = c * mix(0.58, 1.0, COLOR.a) * exposure;
	ALBEDO = w_fogged(lit, world_pos) + vec3(0.04, 0.06, 0.1) * protected_glow;
	ROUGHNESS = 1.0;
	RIM = 0.12;
	RIM_TINT = 0.5;
	vec3 glow = slot == 3 ? c * 0.9 : (slot == 5 ? c * 1.25 : vec3(0.0));
	EMISSION = w_fogged(glow, world_pos);
}

void light() {
	float ndl = clamp(dot(NORMAL, LIGHT), 0.0, 1.0);
	// The champions' soft light with its stylized shoulder (champion_model.gdshader).
	float band = 0.38 + 0.62 * smoothstep(0.02, 0.8, ndl);
	DIFFUSE_LIGHT += band * ATTENUATION * LIGHT_COLOR / PI * (LIGHT_IS_DIRECTIONAL ? cloud_sun : 1.0);
}
