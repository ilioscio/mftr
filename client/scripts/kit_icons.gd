extends RefCounted
## Glyphs for the abilities of the redesigned kits (25), 64×64, white on the champion's color
## (`Hud.ability_icon` draws the tile). By ability (`shade.q`, a recast's `shade.w2`), else by what
## the ability does (`effigy`).

const GLYPHS := {
	# What the new shapes do, for creator champions.
	"guard": '<path d="M32 8l20 7v15c0 13-8 21-20 27C20 51 12 43 12 30V15z" fill="none" stroke="#fff" stroke-width="5" stroke-linejoin="round"/><path d="M22 32l8 8 14-16" fill="none" stroke="#fff" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/>',
	"form": '<path d="M32 6l7 15 16-3-8 14 12 11-17 1-2 16-8-13-8 13-2-16-17-1 12-11L9 18l16 3z" fill="#fff"/><circle cx="32" cy="33" r="7" fill="#000" opacity=".55"/>',
	"effigy": '<g opacity=".45"><circle cx="42" cy="18" r="9" fill="#fff"/><path d="M27 54c0-14 6-22 15-22s15 8 15 22z" fill="#fff"/></g><circle cx="23" cy="20" r="10" fill="#fff"/><path d="M6 58c0-16 7-25 17-25s17 9 17 25z" fill="#fff"/>',
	"trade": '<path d="M12 24h32M44 24L34 14M44 24L34 34" fill="none" stroke="#fff" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/><path d="M52 42H20M20 42l10-10M20 42l10 10" fill="none" stroke="#fff" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" opacity=".7"/>',
	"strike": '<path d="M10 50C16 24 32 12 54 10 44 24 38 40 20 54z" fill="#fff"/><path d="M40 44l12 10" stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".6"/>',

	# Shade.
	"shade.q": '<path d="M14 12c22 2 34 16 34 38-6-14-17-22-32-22 6-4 5-10-2-16z" fill="#fff"/><path d="M50 12C28 14 16 28 16 50c6-14 17-22 32-22-6-4-5-10 2-16z" fill="#fff" opacity=".5"/><circle cx="32" cy="23" r="4" fill="#fff"/>',
	"shade.w": '<path d="M40 10c8 4 12 14 12 24l4 22H26c2-6 4-10 4-22 0-10 2-20 10-24z" fill="#fff" opacity=".4"/><path d="M24 8c9 4 14 14 14 25l5 23H6c4-6 5-12 5-23C11 22 15 12 24 8z" fill="#fff"/><path d="M17 27l6 3-5 3zM32 27l-6 3 5 3z" fill="#000" opacity=".8"/>',
	"shade.w2": '<path d="M20 12c7 3 10 10 10 18l3 15H7c3-5 3-9 3-15 0-8 3-15 10-18z" fill="#fff"/><path d="M44 21c7 3 10 10 10 18l3 15H31c3-5 3-9 3-15 0-8 3-15 10-18z" fill="#fff" opacity=".5"/><path d="M32 10c8-4 16-2 20 4l4-3-2 12-11-5 4-2c-3-3-9-4-13-1z" fill="#fff"/><path d="M29 56c-8 4-16 2-20-3l-3 3 1-11 11 4-4 2c3 3 8 4 12 2z" fill="#fff" opacity=".7"/>',
	"shade.e": '<path d="M40 8c8 4 13 14 13 24 0 9 2 15 5 20H28c3-5 4-11 4-20 0-10 1-20 8-24z" fill="#fff"/><path d="M34 27l6 3-5 3zM49 27l-6 3 5 3z" fill="#000" opacity=".8"/><path d="M6 26h18M4 36h16M8 46h14" stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".55"/>',
	"shade.r": '<g fill="#fff"><path d="M32 4c6 3 8 9 8 15l2 9H22l2-9c0-6 2-12 8-15z"/><path d="M12 24c6 3 8 9 8 15l2 9H2l2-9c0-6 2-12 8-15z" opacity=".5"/><path d="M52 24c6 3 8 9 8 15l2 9H42l2-9c0-6 2-12 8-15z" opacity=".5"/><path d="M32 36c6 3 8 9 8 15l2 9H22l2-9c0-6 2-12 8-15z" opacity=".5"/></g>',
	"shade.r2": '<g fill="#fff"><path d="M32 4c6 3 8 9 8 15l2 9H22l2-9c0-6 2-12 8-15z" opacity=".45"/><path d="M32 36c6 3 8 9 8 15l2 9H22l2-9c0-6 2-12 8-15z"/></g><path d="M12 44V26M12 26l-6 7M12 26l6 7M52 20v18M52 38l-6-7M52 38l6-7" stroke="#fff" stroke-width="5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>',

	# Rook: the maul's head, and what each toll does with it.
	"rook.q": '<path d="M8 44C10 24 26 10 50 12" fill="none" stroke="#fff" stroke-width="6" stroke-linecap="round" opacity=".55"/><path d="M52 12l4 12-12-3z" fill="#fff" opacity=".55"/><g transform="rotate(38 32 38)"><rect x="18" y="26" width="28" height="17" rx="3" fill="#fff"/><rect x="29" y="43" width="6" height="19" rx="2" fill="#fff"/></g>',
	"rook.q2": '<g transform="rotate(90 32 32)"><rect x="18" y="6" width="28" height="17" rx="3" fill="#fff"/><rect x="29" y="23" width="6" height="36" rx="2" fill="#fff"/></g><path d="M6 16h20M4 48h22" stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".55"/>',
	"rook.q3": '<rect x="18" y="26" width="28" height="18" rx="3" fill="#fff"/><rect x="29" y="4" width="6" height="22" rx="2" fill="#fff"/><path d="M12 50l-6 8M32 50v10M52 50l6 8M8 42l-6 2M56 42l6 2" stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".7"/>',
	"rook.w": '<path d="M32 8c-11 0-15 9-15 20 0 9-3 12-7 17h44c-4-5-7-8-7-17 0-11-4-20-15-20z" fill="#fff"/><circle cx="32" cy="51" r="6" fill="#fff"/><path d="M8 14c-4 6-5 12-4 19M56 14c4 6 5 12 4 19" stroke="#fff" stroke-width="4" fill="none" stroke-linecap="round" opacity=".6"/>',
	"rook.e": '<g transform="rotate(45 38 26)"><rect x="24" y="8" width="28" height="17" rx="3" fill="#fff"/><rect x="35" y="25" width="6" height="26" rx="2" fill="#fff"/></g><path d="M6 58c4-14 10-22 20-28" stroke="#fff" stroke-width="5" fill="none" stroke-linecap="round" stroke-dasharray="8 8" opacity=".7"/>',
	"rook.r": '<rect x="10" y="8" width="44" height="26" rx="4" fill="#fff"/><rect x="28" y="34" width="8" height="26" rx="2" fill="#fff"/><path d="M20 21h24" stroke="#000" stroke-width="5" opacity=".5" stroke-linecap="round"/><path d="M4 12v18M60 12v18" stroke="#fff" stroke-width="4" stroke-linecap="round" opacity=".6"/>',
	"rook.r2": '<path d="M6 54c6-26 18-40 34-44-6 6-8 12-6 18 4-6 10-9 18-8-6 4-10 9-10 16 5-3 10-3 16 0-9 3-14 9-18 18z" fill="#fff"/><path d="M4 60h56" stroke="#fff" stroke-width="4" stroke-linecap="round" opacity=".6"/>',
}


## The key of the icon for `champion`'s ability in `action` (`q`, `w2`), or `kind`'s.
static func key(champion: String, action: String, kind: String) -> String:
	var own := champion.to_lower() + "." + action
	return own if GLYPHS.has(own) else kind
