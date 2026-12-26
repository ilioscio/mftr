extends RefCounted
## What Kedge's abilities are drawn with (docs/design/new-champion-kedge.md).


static var _disc: ArrayMesh


## A flat disc of radius 1 m, UV like a quad's round it, its corners about half a meter apart on a
## tide: what's soft in the tide is worked out there (tide.gdshader).
static func disc() -> ArrayMesh:
	if _disc != null:
		return _disc
	const RINGS := 14
	const ROUND := 48
	var at := PackedVector3Array([Vector3.ZERO])
	var uv := PackedVector2Array([Vector2(0.5, 0.5)])
	var ix := PackedInt32Array()
	# A little over 1: the outermost edge is straight between its corners, the tide's is round.
	var out := 1.0 / cos(PI / ROUND)
	for k in range(1, RINGS + 1):
		for i in ROUND:
			var p := Vector2.from_angle(TAU * i / ROUND) * out * k / RINGS
			at.append(Vector3(p.x, 0, p.y))
			uv.append(p * 0.5 + Vector2(0.5, 0.5))
			var a := 1 + (k - 1) * ROUND + i
			var b := 1 + (k - 1) * ROUND + (i + 1) % ROUND
			if k == 1:
				ix.append_array([0, a, b])
			else:
				ix.append_array([a - ROUND, a, b, a - ROUND, b, b - ROUND])
	var normals := PackedVector3Array()
	normals.resize(at.size())
	normals.fill(Vector3.UP)
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = at
	arrays[Mesh.ARRAY_NORMAL] = normals
	arrays[Mesh.ARRAY_TEX_UV] = uv
	arrays[Mesh.ARRAY_INDEX] = ix
	_disc = ArrayMesh.new()
	_disc.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return _disc
