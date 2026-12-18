# bad_engine_core

The facts every other part of a voxel game has to agree on: a block id
(sixteen bits), a chunk's size and position, its blocks as one y-major
array that travels as runs (`Chunk`, `ChunkPos`); the same chunk and its
light kept in memory a section at a time with a palette (`packed`); a
world closed east to west, and the range every x is kept in (`wrap`); a
small seedable stream of random numbers (`rng`, xorshift64*);
length-prefixed framing over an async stream (`net`); chains a native mod
wraps a function of the game with (`hook!`), a static a loaded mod shares
with its host (`adopt`), and the fingerprint a mod's layout is checked by
(`fingerprint`, worked out by `abi_stamp.rs`, which every Bad Engine crate's
build script includes); and a row of facts for every id -- how much it
dims light, what it makes, whether it fills its cell -- that the game fills
from its own rules (`block_table`), which is the only way the engine learns
what a block is.

A game brings what is its own: every block but the empty one, its messages
(the framing carries any `Serialize`), its chains, and the stamp a loader
reads -- into which it folds this crate's fingerprint
(`fingerprint::fold`).

**These types are save files and wire bytes.** Their serde order, the id's
width and the index's order are frozen; a change to any of them is a new
save format for every game built on this.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

Licence: MIT (see `../LICENSE`).
