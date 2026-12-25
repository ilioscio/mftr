// Cliffs (15 §4): the walls' stepped faces in the season's dark stone (so the walls read as tall
// against the lit floor and tops, LoL's way), with strata, dark crevices and
// moss creeping down from the top and over the ledge, and a top of the ground's own grass: a
// lighter lip where it rolls over the drop, the forest's gloom deeper in (from the ground control
// map's signed wall distance, 15 §3). Each face is shaded flat (screen-space derivatives), so the
// low-poly cliff looks cut, not smoothed.
shader_type spatial;
render_mode diffuse_lambert, specular_disabled;
#include "res://shaders/clouds.gdshaderinc"
#include "res://shaders/world.gdshaderinc"
#include "res://shaders/grass.gdshaderinc"

uniform vec3 rock : source_color = vec3(0.40, 0.42, 0.44);
uniform vec3 rock_dark : source_color = vec3(0.24, 0.26, 0.29);
uniform vec3 moss : source_color = vec3(0.22, 0.32, 0.17);
uniform float height = 1.4;
// The ground control map (as the ground's): its alpha tells how far a top is from its edge.
uniform sampler2D control : filter_linear, repeat_disable;
uniform bool control_on = false;
uniform vec2 map_size = vec2(100.0);

varying vec3 world_pos;

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	cloud_sun = cloud_shade(world_pos);
	// Flat faces: the normal from the surface's own slope.
	vec3 wn = normalize(cross(dFdx(world_pos), dFdy(world_pos)));
	if (wn.y < -0.01 || (abs(wn.y) < 0.01 && dot(wn, CAMERA_POSITION_WORLD - world_pos) < 0.0)) {
		wn = -wn;
	}
	NORMAL = normalize((VIEW_MATRIX * vec4(wn, 0.0)).xyz);
	vec3 n = abs(wn);
	vec2 pt = world_pos.xz;
	vec3 c;
	if (wn.y > 0.85 && world_pos.y > height - 0.02) {
		// The top is the ground's grass: the forest stands on it. Meters in from the edge decide
		// the lip and the gloom. (Most of the cliffs on screen are tops: the rock below isn't
		// drawn under them.)
		float footprint = w_footprint(pt);
		vec4 broad = w_macro(pt, 6.5, footprint);
		vec4 fine = w_macro(pt + 11.0, 1.4, footprint);
		float inside = 3.0;
		if (control_on) {
			vec2 warp = (broad.gb - 0.5) * 1.1 + (fine.rg - 0.5) * 0.5;
			inside = clamp(1.0 - textureLod(control, (pt + warp) / map_size, 0.0).a * 2.0, 0.0, 1.0) * 10.0;
		}
		float gloom = smoothstep(0.6, 3.0, inside) * 0.8;
		float tufts;
		c = grass_color(pt, footprint, broad, fine, gloom, tufts);
		// The lip catches the light where the turf rolls over the drop.
		float lip = 1.0 - smoothstep(0.2, 0.9, inside + (fine.b - 0.5) * 0.5);
		c *= 1.0 + lip * 0.22;
		vec2 shade = w_shade(pt);
		c *= mix(vec3(0.5, 0.56, 0.66), vec3(1.0), shade.r);
		cloud_sun *= mix(1.0, 0.3 + 0.7 * shade.g, baked_sun);
	} else {
		// The face: painted blocks, along the wall and up it.
		vec2 p = n.y > 0.6 ? pt : vec2(n.x > n.z ? world_pos.z : world_pos.x, -world_pos.y);
		float footprint = w_footprint(p);
		vec4 r = w_paint(p * 1.25, W_ROCK, footprint + 0.32);
		vec4 fine = w_macro(p, 1.8, footprint);
		float tone = r.r + (fine.r - 0.5) * 0.3;
		c = mix(rock_dark, rock, smoothstep(0.12, 0.72, tone));
		c *= (0.6 + 0.75 * r.r) * (0.62 + 0.38 * r.b);
		// Lighter and warmer toward the top, where the sky reaches; dark and cool at the foot.
		float up = clamp(world_pos.y / height, 0.0, 1.0);
		c *= mix(vec3(0.5, 0.54, 0.64), vec3(1.2, 1.16, 1.08), smoothstep(0.0, 0.95, up));
		// Moss: turf hanging over the top edge in tongues, over any ledge (faces looking up), and
		// on the blocks' own shoulders.
		float hang = smoothstep(height - 0.5, height - 0.12, world_pos.y + (fine.g - 0.5) * 0.75);
		float ledge = smoothstep(0.45, 0.8, wn.y) * step(world_pos.y, height - 0.05);
		float shoulder = r.g * smoothstep(0.45, 0.7, fine.b);
		float mossy = clamp(hang + ledge * 0.9 + shoulder * 0.7, 0.0, 1.0);
		if (mossy > 0.0) {
			vec4 g = w_paint(p, snow_ground > 0.5 ? W_SNOW : W_GRASS, footprint);
			c = mix(c, moss * (0.5 + 1.0 * g.r), smoothstep(0.35, 0.6, mossy + (g.a - 0.5) * 0.35));
		}
	}
	c = w_soak(c, wetness);
	ALBEDO = w_fogged(c, world_pos);
	ROUGHNESS = 1.0;
}

void light() {
	WORLD_LIGHT
}
