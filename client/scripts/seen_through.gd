extends RefCounted
## A thing everybody must be able to find in a packed fight, drawn once more, faintly and in its
## side's color, where bodies hide it (Kedge's anchor, docs/design/new-champion-kedge.md). The same
## rule as Troth's threads (tie_over.gdshader): full in the open, faint over whoever hides it.
## A thread is flat and can simply be drawn twice; a solid thing would tint its own front, so this
## one looks where it's hidden. Health bars are on the overlay, always above it.

# A hidden thread is drawn at 0.38, but brings its own black and chalk; one plain color that faint
# is lost on pale stone.
const OVER := 0.75                      # the line round it
const FILL := 0.15
const LINE := 0.045                     # m


static func add(mesh: MeshInstance3D, side: Color, smooth_in_tangent := true) -> void:
	var mark := ShaderMaterial.new()
	mark.shader = preload("res://shaders/seen_through_mark.gdshader")
	var fill := ShaderMaterial.new()
	fill.shader = preload("res://shaders/seen_through.gdshader")
	var line: ShaderMaterial = fill.duplicate()
	fill.set_shader_parameter("strength", FILL)
	line.set_shader_parameter("strength", OVER)
	line.set_shader_parameter("grow", LINE)
	var order := 1
	for m in [mark, fill, line]:
		m.set_shader_parameter("color", side)
		m.set_shader_parameter("smooth_in_tangent", smooth_in_tangent)
		m.render_priority = order
		order += 1
	mark.next_pass = fill
	fill.next_pass = line
	mesh.material_overlay = mark
