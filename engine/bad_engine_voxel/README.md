# bad_engine_voxel

The arithmetic of a voxel world that is not drawing it: today, the light.
Sky and block light, a nibble each in one byte a cell, flood-filled in
world space and kept between edits (`lighting::LightMap`), so a block placed
or broken relights the cells it reaches and nothing else; a chunk lit alone
on a worker (`compute_isolated`) and joined to its neighbours at the seams
on the thread that owns the map.

The light learns what a block is from a `bad_engine_core::BlockTable` the
game fills -- how much it dims, what it makes, whether it fills its cell,
whether it holds light without passing it on. It names no block but air.

Later steps bring the collision sweep and the mesher's core here; until
then this crate is the light alone.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

Licence: MIT (see `../LICENSE`).
