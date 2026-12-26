// What the three passes of a thing seen through bodies share (seen_through.gd).
uniform float grow = 0.0;          // the hull's width (m); 0: the thing itself
uniform float floor_y = 0.04;      // what's under the ground stays hidden

varying float high;

void vertex() {
	VERTEX += TANGENT * grow;               // the smooth normals, as `MftrModel` keeps them (outline.gdshader)
	high = (MODEL_MATRIX * vec4(VERTEX, 1.0)).y;
}
