# Bad Engine

In the standalone workspace, `cargo run -p cubes` starts a four-material
flat world in the terminal. Move the light around the wall with `wasd` and
Enter; `q` quits. `cargo test --workspace` runs the engine's own tests.

A voxel engine in Rust: chunked worlds with packed storage and flood-fill
light, a greedy mesher with ambient occlusion, a wgpu renderer (shadows,
sky, fog, a texture atlas that splits itself for GLES phones), a pixel UI
toolkit, a generated-music mixer, an authoritative client/server loop with
Noise-encrypted connections, and a scripted test harness that plays a real
server and client together. Desktop and Android.

**This engine was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It came out of
a game, it runs that game, and it has tests — none of which means it is
correct, secure or fit for your purpose. If you use it for anything that
matters, review it yourself first: the networking, the encryption and the
password handling in particular.

Licence: MIT (see `LICENSE`). The engine ships with no art; the textures,
font, models and music of the game it came from are not part of it.

The crates are being moved into this folder out of the game one step at a
time. So far:

| crate | what it is |
|---|---|
| `bad_engine_platform` | the window, keys, mouse and fingers as plain values; the winit backend (the only code naming winit); clipboard, console, crash log; Android logcat, asset unpack and activity glue |
| `bad_engine_audio` | the output device and its silent fallback (the only code naming cpal); the mixer on the audio thread; a composer that writes music as it plays from a book of motifs and moods the game hands it; underrun watch, thread priority, Ogg Vorbis and WAV clips |
| `bad_engine_ui` | the interface's vertex, widgets laid out in their own space with every hit test the exact inverse of what draws it, text fields and a phone's input method kept in step with them, held keys and key bindings by name, a style sheet of roles re-read while running, a pixel font's metrics and atlas (the sheet is the game's), and a CPU rasteriser for pictures of screens without a card |
| `bad_engine_core` | the block id and the one id it knows (the empty cell), a chunk's size and position, its blocks and how they travel as runs, the same chunk and its light packed a section at a time, a world closed east to west, length-prefixed framing over a stream, `hook!` chains a mod wraps a function with, a static a loaded mod shares with its host, and the layout fingerprint every engine crate carries and a game folds into its own; the block table -- one row of facts for every id, filled by the game, which is how the engine learns what any block but the empty one is |
| `bad_engine_voxel` | sky and block light, a nibble each a cell, flood-filled in world space once a chunk and then only where an edit reaches, reading every block from the table |
| `bad_engine_render` | what a renderer stands on: the camera, the frustum and the walk over sections sight can reach, the vertex arena, GPU timing, a frame to a PNG, a texture atlas split across arrays for GLES phones with the one bind group layout and shader rewrite every pipeline over it takes, a mod's pass over the frame, environment switches under a game's prefix, the device's flags and limits, and one test device a binary |
