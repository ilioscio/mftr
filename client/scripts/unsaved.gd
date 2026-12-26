extends RefCounted
## Leaving something unsaved in the workshop's editors asks first: save it, don't, or stay.


## Goes on (`go`) at once if nothing is unsaved, else asks over `over`. `save` saves and returns
## whether it's saved now; if it isn't (it couldn't be), we stay.
static func ask(over: Control, dirty: bool, what: String, save: Callable, go: Callable) -> ConfirmationDialog:
	if not dirty:
		go.call()
		return null
	if over.has_meta("asking") and is_instance_valid(over.get_meta("asking")) and not over.get_meta("asking").is_queued_for_deletion():
		return over.get_meta("asking")        # already asked: the answer to that comes first
	var d := ConfirmationDialog.new()
	d.title = "Unsaved changes"
	d.dialog_text = "%s has changes that aren't saved." % what
	d.ok_button_text = "Save"
	d.cancel_button_text = "Keep editing"
	d.add_button("Don't save", false, "drop")
	d.confirmed.connect(func():
		d.queue_free()
		if save.call():
			go.call())
	d.custom_action.connect(func(_a):
		d.queue_free()
		go.call())
	d.canceled.connect(d.queue_free)
	over.add_child(d)
	over.set_meta("asking", d)
	d.popup_centered(Vector2i(460, 0))
	return d
