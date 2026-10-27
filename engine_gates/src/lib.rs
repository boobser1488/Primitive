//! **What every step of taking the engine out has to leave exactly as it
//! was.**
//!
//! `docs/engine/bad_engine_plan.md` moves about sixty thousand lines out of the
//! game into `engine/`, a step at a time, by `git mv` and re-exports. A
//! move is supposed to change *where* code is and nothing else, and the
//! ways it can fail to are quiet ones: a shader that draws one pixel
//! differently, a message whose fields came out of a re-export in another
//! order, a save that no longer opens, an engine file that quietly reaches
//! back up into the game. None of those fails a build. So before anything
//! moves, each of them gets a check that does, and this crate is where the
//! checks and what they compare against live:
//!
//! - `golden.txt` -- SHA-256s of the offscreen frames: the interface drawn
//!   on the CPU by `ui/snapshot.rs` and the GPU repros. Written and
//!   checked by `tools/checks/golden_frames.ps1`, not by `cargo test`, because a
//!   GPU picture is only comparable on the machine and driver that took it
//!   and a test suite that failed on every other machine would be switched
//!   off within a week.
//! - `wire_bytes.txt` and `tests/wire_bytes.rs` -- one message of every
//!   variant each way, encoded by the real framing, byte for byte.
//! - `tests/boundary.rs` -- nothing under `engine/` names the game.
//! - `baseline.md` -- the mesher's and the light's milliseconds a chunk and
//!   the test counts, which later steps must not make worse.
//!
//! The saves have their gate already: `primitive_server/tests/old_saves.rs`
//! opens a real 1.5 world and holds every cell of it.
//!
//! **Why a crate of its own and not a module of the game's.** The boundary
//! test has to stand outside both sides of the line it watches, and the
//! fixtures are about the game and the engine together; filed under either
//! one, they would move with it in step 11, when the engine leaves for its
//! own repository and the gates must stay with the game that still needs
//! them.
