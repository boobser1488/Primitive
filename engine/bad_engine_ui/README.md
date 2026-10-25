# bad_engine_ui

A pixel interface for a game drawn in one draw call: one vertex type
(`UiVertex`) every screen emits into one list; a bitmap font's metrics, the
decoding of its sheet and the table of where each glyph sits in a texture
array (`FontAtlas`); widgets -- panels, buttons, rows, fields, text --
laid out in their own space (y in -1..1, x in -aspect..aspect) by a
`Layout` that grows a screen into the room the window has, with every
hit test the exact inverse of what draws it and tests that say so; an
editable line of text with a caret and a selection; the reconciliation
between a phone's input method and the game's own copy of a field; a held
key set with its press edges; key bindings stored by name; a TOML style
sheet of roles -- sizes, inks, materials, per-element overrides -- that a
running game re-reads when it changes; and, behind the `snapshot` feature,
a rasteriser that paints the vertex list on the CPU the way the card
blends it into an sRGB target, so a screen can be looked at and hashed
without a graphics card.

A game brings what is its own: the font sheet (`font::Font::decode`), the
style sheet (`style::set_builtin`), where its interface pictures landed in
the texture array and whether a finger is what points at it
(`widgets::publish_skin`, `widgets::publish_primary_hand`), its actions
(`keybinds::Bindable`), and its screens.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

Licence: MIT (see `../LICENSE`). It ships with no font and no pictures.
