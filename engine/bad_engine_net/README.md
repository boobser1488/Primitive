# bad_engine_net

How a client and a server of a voxel game come to share a sealed
connection, and how a client remembers who it shared one with.

- `secure`: the Noise handshake (`Noise_NX_25519_ChaChaPoly_BLAKE2s`, via
  `snow`) and the sealed records after it. The handshake's four frames --
  a hello, the client's offer, the server's answer or its refusal -- are
  the **game's own messages**, named through a `Handshake` trait the game
  implements; the engine owns their order, the Noise calls between them
  and the records after them, so a game's bytes on the wire are its own
  enums' bytes. A server's permanent key, its fingerprint as a person
  compares it, and the hex and randomness helpers that go with keys.
- `trust`: the keyring a client keeps beside its other files -- each
  server's key by address, the server's own password if the player asked
  for it to be kept, and the device key each name was handed. A different
  key at a known address is the question it answers; what to show the
  player is the game's.

The framing the frames go in is `bad_engine_core::net`.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It encrypts a
game's connections and has tests, which does not make it correct, secure
or fit for your purpose: review it before serious use, and have its
cryptography reviewed by somebody qualified before you trust it with
anything that matters.

Licence: MIT (see `../LICENSE`).
