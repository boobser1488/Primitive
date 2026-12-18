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

And the collider (`collide`): the walk over the cells a moving box spans
(a column at a time, a ring round it for boxes that stand out of their
cell, an unarrived chunk as nothing), the sweep along one axis that says
how far the box may go and how high the thing that stopped it stands, and
the overlap tests an escape settles with. What a block's boxes are -- a
slab, a step, a leaning trunk -- is the game's answer, handed in as a
`BoxSource`; where the blocks are, as `Cells`, so a client's store and a
server's world sweep the same way.

A later step brings the mesher's core here.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

Licence: MIT (see `../LICENSE`).
