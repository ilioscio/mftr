// The motifs inside a telegraph (05 §1, 14 §4.4): 0 plain, 1 cracks, 2 rocks, 3 frost, 4 flames,
// 5 bones, 6 stars, 7 arrows, 8 sigil, 9 shadow. Shared by areas and by strikes (29 §4.12).

float hash(vec2 p) {
	p = fract(p * vec2(123.34, 456.21));
	p += dot(p, p + 45.32);
	return fract(p.x * p.y);
}

// A corner of the noise's lattice, 0..1. Whole numbers, so the two cells that share a corner agree
// on it however long the match has run (the hash above rounds, and drew seams through Ember's fire).
float corner(ivec2 c) {
	uint h = uint(c.x) * 1664525u + uint(c.y) * 1013904223u;
	h ^= h >> 16u;
	h *= 2146121005u;
	h ^= h >> 15u;
	h *= 2221713035u;
	h ^= h >> 16u;
	return float(h >> 8u) / 16777216.0;
}

float noise(vec2 p) {
	ivec2 i = ivec2(floor(p));
	vec2 f = fract(p);
	vec2 u = f * f * (3.0 - 2.0 * f);
	return mix(mix(corner(i), corner(i + ivec2(1, 0)), u.x), mix(corner(i + ivec2(0, 1)), corner(i + ivec2(1, 1)), u.x), u.y);
}

// Distance to the nearest cell point and that point's id (Worley).
vec3 cells(vec2 p) {
	vec2 i = floor(p);
	float best = 9.0;
	vec2 id = vec2(0.0);
	for (int y = -1; y <= 1; y++) {
		for (int x = -1; x <= 1; x++) {
			vec2 c = i + vec2(float(x), float(y));
			vec2 o = vec2(hash(c), hash(c + 17.3));
			float d = length(p - c - o);
			if (d < best) {
				best = d;
				id = c;
			}
		}
	}
	return vec3(best, id);
}

// How strongly the motif marks this point (0..1). `q` is the point in units of the radius.
// `kind` the motif, `near` how close the landing is (0..1).
float mark(int kind, float near, vec2 q, float r, float ang) {
	float t = TIME;
	if (kind == 1) {
		// Cracks: jagged lines radiating from the center, reaching out as the cast nears.
		float a = ang * 7.0 / 6.2832;
		float k = floor(a + 0.5);
		float wob = (noise(vec2(k * 3.1, r * 6.0)) - 0.5) * 0.5;
		float line = 1.0 - smoothstep(0.02, 0.06, abs(fract(a + 0.5) - 0.5 - wob * r));
		return line * step(r, 0.25 + near * 0.8);
	}
	if (kind == 2) {
		// Rocks: the shadows of falling stones, darkening and growing until they land.
		vec3 c = cells(q * 3.2);
		float size = 0.12 + 0.30 * near * (0.6 + 0.8 * hash(c.yz));
		return 1.0 - smoothstep(size - 0.04, size, c.x);
	}
	if (kind == 3) {
		// Frost: crystal facets, their edges catching light.
		vec3 c = cells(q * 4.5);
		vec3 c2 = cells(q * 4.5 + 0.11);
		return smoothstep(0.02, 0.0, abs(c.x - c2.x) - 0.02) * 0.8;
	}
	if (kind == 4) {
		// Flames: tongues licking up through the area, thin and quick, hottest along their spines.
		float sway = noise(vec2(q.x * 3.0, q.y * 2.5 - t * 1.6)) - 0.5;
		float n = noise(vec2(q.x * 8.0 + sway * 5.0, q.y * 3.2 + t * 3.0));
		float spine = 1.0 - abs(2.0 * n - 1.0);
		float gaps = noise(vec2(q.x * 4.0 + 9.0, q.y * 4.0 + t * 1.8));
		return smoothstep(0.72, 0.98, spine) * smoothstep(0.3, 0.6, gaps) * (0.55 + 0.45 * near);
	}
	if (kind == 5) {
		// Bones: spikes pointing in from the rim, rib arcs between them.
		float a = fract(ang * 9.0 / 6.2832);
		float spike = step(abs(a - 0.5) * 2.0, (r - 0.45) * 1.6) * step(0.45, r);
		float rib = (1.0 - smoothstep(0.015, 0.035, abs(r - 0.35 - 0.05 * sin(ang * 9.0)))) * step(r, 0.42);
		return max(spike, rib * 0.8);
	}
	if (kind == 6) {
		// Stars: twinkling points and a slow orbit ring.
		vec2 g = floor(q * 9.0);
		float s = step(0.86, hash(g)) * (0.5 + 0.5 * sin(t * 6.0 + hash(g + 3.0) * 20.0));
		float star = s * (1.0 - smoothstep(0.08, 0.22, length(fract(q * 9.0) - 0.5)));
		float orbit = 1.0 - smoothstep(0.01, 0.025, abs(r - 0.62));
		float moon = 1.0 - smoothstep(0.04, 0.07, length(q - 0.62 * vec2(cos(t * 1.5), sin(t * 1.5))));
		return max(star, max(orbit * 0.6, moon));
	}
	if (kind == 7) {
		// Arrows: their shadows, more of them as the volley nears.
		vec2 g = floor(q * 6.0);
		vec2 f = fract(q * 6.0) - 0.5;
		float on = step(1.0 - (0.25 + 0.6 * near), hash(g));
		float a = hash(g + 7.0) * 6.2832;
		vec2 d = vec2(cos(a), sin(a));
		float along = dot(f, d);
		float across = abs(dot(f, vec2(-d.y, d.x)));
		return on * step(abs(along), 0.32) * (1.0 - smoothstep(0.02, 0.05, across));
	}
	if (kind == 8) {
		// Sigil: two runed rings turning against each other.
		float ring1 = 1.0 - smoothstep(0.01, 0.025, abs(r - 0.78));
		float ring2 = 1.0 - smoothstep(0.01, 0.025, abs(r - 0.52));
		float ticks1 = step(0.5, fract((ang + t * 0.6) * 12.0 / 6.2832)) * (1.0 - smoothstep(0.03, 0.05, abs(r - 0.70)));
		float ticks2 = step(0.6, fract((ang - t * 0.9) * 8.0 / 6.2832)) * (1.0 - smoothstep(0.03, 0.05, abs(r - 0.44)));
		return max(max(ring1, ring2), max(ticks1, ticks2));
	}
	if (kind == 9) {
		// Shadow: a swirl drawing inward.
		float s = sin(ang * 3.0 + r * 9.0 - t * 4.0);
		return smoothstep(0.55, 0.9, s) * smoothstep(0.1, 0.4, r);
	}
	return 0.0;
}

