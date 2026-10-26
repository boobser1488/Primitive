# bad_engine_render

What a wgpu renderer for a chunked voxel world stands on, short of the
renderer: a camera about a render origin that moves in whole blocks, so no
GPU coordinate is ever a seven-digit number; the frustum test for a chunk;
a breadth-first walk over sixteen-block sections that says which of them
sight can reach; one vertex and one index buffer every chunk is drawn
from, grown by half again and with freed blocks held back until the card
is done with them; per-pass GPU timing that never stalls a frame; a frame
written to a PNG, with the look and the eye a photograph is taken from; a
texture atlas laid across as many arrays as the device allows (GLES only
promises 256 layers an array) with the bind group layout every pipeline
over it takes and the rewrite of a shader's fetches; a full-screen pass in
somebody else's WGSL over the finished frame; environment switches read
under the game's prefix and the engine's own `BAD_`; and the instance's
flags, the device's limits and one test device a test binary shares.

A game brings what is its own: its renderer, shaders and pictures, the
prefix its switches are spelled with (`switch::Env::with_prefix`), and the
views of the atlas it filled (`atlas::AtlasBinding`).

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

Licence: MIT (see `../LICENSE`). It ships with no shaders of a game and no
pictures.
