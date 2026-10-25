# bad_engine_platform

The line between a game and whatever is holding its window: `Event`, `Key`,
`Size`, `Text` and the `Window` trait in the game's own words, a winit 0.29
backend that turns winit's events into them, a clipboard, a console window
on Windows, a crash log, and the Android glue -- logcat, the asset unpack,
the activity's environment file and its frame rate -- for a `GameActivity`
build. The only crate of Bad Engine that names winit.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

The version chain winit 0.29 -> android-activity 0.5 -> GameActivity 2.0.2
is fixed, not a preference; `Cargo.toml` says why. A game built on this
crate takes its `AndroidApp` from here and names neither `android-activity`
nor `ndk` itself.

Licence: MIT (see `../LICENSE`).
