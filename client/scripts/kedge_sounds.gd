## Kedge is played before she has a model (docs/design/new-champion-kedge.md), with moves borrowed from
## others. Her own sounds are made, so her abilities and blows are heard with those and not with the borrowed ones.
## It ends by itself: with her model in art/champions/old/kedge/export her moves bring them, and this file
## and its one call in `main.gd` can go.

const ACTIONS := ["q", "w", "e", "r", "attack", "attack4"]


## Puts her sounds in `table` ({ event: [sound] }) if `champion`'s kit has an anchor to throw.
static func lay_over(table: Dictionary, client, champion: String, art: String) -> void:
	if client == null or client.action_of(champion, "moor") == "":
		return
	var own: Array = MftrModel.sounds_ahead(art.path_join("champions/old/kedge/export/kedge.glb"))
	if own.is_empty():
		return
	for event in table.keys():
		var action := String(event).get_slice(".", 0)
		if action in ACTIONS or (action.length() == 2 and action.left(1) in ACTIONS):
			table.erase(event)
	for s in own:
		for event in s.events:
			if not table.has(event):
				table[event] = []
			table[event].append(s)
