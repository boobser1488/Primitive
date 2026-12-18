# bad_engine_server

The parts of a voxel game's authoritative server that keep time and make
terrain, and decide nothing about the game.

- `clock`: the world's hour and calendar, counted in **ticks** rather than
  by the wall -- so a held world, a slow server and a test that drives its
  own ticks all age the world exactly as far as they ran it -- and set by
  hand (an hour, a calendar day), each setting counted so a client can tell
  a jump from its own drift.
- `schedule`: when the next tick is due, on a grid of periods: a wake that
  comes late is caught up, a gap longer than `PAUSE_GAP` (two seconds) is
  a process that was not running and is forgiven rather than replayed.
- `pacer`: a tick loop that runs when it is asked and not a tick more, for
  a harness that counts its own time in frames; and the guard that counts
  a tick however its iteration ends.
- `chunkgen`: one queue and one pool of OS threads that terrain is made
  on -- nearest first, each position once however many ask, a nearer ask
  moving a chunk up and a forgotten one never made -- over a `WorldCache`
  the game implements (what is made, how to make one, where to publish it).

- `credentials`: who may play as whom -- players' passwords (argon2id,
  at most three runs at once in the process), the keys their devices were
  given (kept as hashes), and the waits after wrong guesses, counted per
  network and per name so a stranger guessing at a name cannot shut its
  owner out. What a name is filed under and how a file reaches the disk
  are handed in by the game (`Keeping`).

- `store`: the authority's chunks -- a cache over 32 shards with an LRU,
  the edits kept apart from the generated terrain (so an evicted chunk is
  made again byte for byte, and a save is the edits alone), a journal that
  tells a cache worked out from the blocks whether it is stale, and one
  door every write comes through: a cell compared and written under one
  lock, several cells all or nothing. Beside each chunk it keeps whatever
  the game hands it; it never generates a chunk itself.

- `interest`: who is near whom this tick -- a grid at the interest radius,
  nine cells a query, closed round a planet's date line, over any item
  whose place the game reads once when the grid is built.
- `admission`: connections counted before their handshake, per address
  (an IPv6 /64 as one) and at the door as a whole; and which chunk each
  player has loaded, so a block change goes only to those who can see it.

What a tick does, what a clock reading is sent as, the world a chunk is
generated from, what a block means, and the ids players are filed under
are the game's.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

Licence: MIT (see `../LICENSE`).
