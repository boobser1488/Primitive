# Bad Engine — plan for taking the engine out of Primitive

Written 2026-10-25 from `content-1.5` at `b1005f66` by a read-only planning pass. Nothing is moved yet; every step below waits for the owner's go-ahead.

Owner's decisions: name **Bad Engine** (crates `bad_engine_*`, repo `bad-engine`), licence **MIT**, the README says plainly that the code was written by AI and needs review before serious use.

## 0. What the code shows

- The engine is ~10–12% of the code: of ~405k non-test lines (shared 110k, server 88k, client 206k) a clean engine core is ~45–55k.
- The knot is five files: `primitive_shared/src/voxel/types.rs` (11.9k), `voxel/blocks.rs` (14k), `primitive_client/src/engine/mesh.rs` (12.5k), `primitive_server/src/lib.rs` (20k; `tick_loop` ~2.3k), `primitive_client/src/lib.rs` (10k; `run` ~4.3k).
- `renderer.rs` really knows nothing about players; `mesh.rs` does (321 `BLOCK_*` refs, 30 game modules), as do `texture.rs`, `meadow.rs`, `breeze.rs`, `year.rs`, `lod.rs`, `particles.rs`.
- No block registry: 558 `pub const BLOCK_*`; engine predicates (`is_opaque`, `is_collidable`) carry game exceptions. `blocks::BLOCKS` mixes engine facts (shape, opacity, emission, faces) with game facts (tier, drop, weight).
- Protocol: one bincode enum each way (~90 variants), tag order = wire, `PROTOCOL_VERSION = 79`; ~15 variants are engine-shaped.
- Licence: code is Apache-2.0 today, art all rights reserved. The MIT engine must not carry `assets/fonts/primitive.png`, `MOON_ROWS` (sky.wgsl), `pebble_art`, the 39 model functions in `mesh.rs`, the music motifs, any texture or model. The only other contributor account touched README and screenshots only.

## 1. The map

| Location | Verdict | Notes |
|---|---|---|
| client `platform/` (mod, winit_backend, android, clipboard, console), `crash.rs`, `net/trust.rs` | ENGINE | no references out of the folder |
| `platform/touch.rs`, `brand.rs`, `embedded.rs`, `game.rs`, `my_client.rs` | GAME | |
| `engine/renderer, shadow, sky, fog, camera, frustum, sections, arena, gpu_timing, capture, grade, haze, sun_fx, stars, lamp_shadow, water, curvature, lighting(quality), mod_pass` | ENGINE, small cuts | sky takes plain numbers (`SkyInputs`); `MOON_ROWS` injected by the game; lamp_shadow reads an emission column |
| `engine/texture.rs` | SPLIT | engine: atlas builder, `AtlasSplit`, `FaceLayers` table; game: blocks.toml reader, animal sheets, extras |
| `engine/mesh.rs` | SPLIT (hardest) | engine: `Vertex` bits, faces, AO, `Neighbourhood`, `MeshBuffers`, merge, T-junction lattice, cube/cross/flat; game: snow/drift, turf lips, 39 model functions |
| `engine/mesher.rs` | ENGINE | tint grid instead of `&WorldGen` |
| `engine/lod.rs`, `particles.rs`, `opt.rs`, `*_repro.rs` | SPLIT | |
| `engine/year, meadow, breeze, critters, relief, plant_model, item_model, pebble_art, map_paper, tracks, sway` | GAME | the engine keeps the shader features |
| view-model hands | SPLIT | the over-the-world pass + `HandVertex` engine; hands/body logic game |
| `logic/physics.rs`, `chunk_manager.rs` | SPLIT | sweep/step-up and chunk store engine; rafts, spikes, equipment game |
| `logic/keyframes.rs`, `bbmodel.rs` | ENGINE | |
| `ui/widgets, field, ime, input, split_bar, orbit_smooth`, keybind/style mechanism, `engine/font.rs` (code) | ENGINE | cut 4 upward refs in widgets |
| `ui/snapshot.rs` | SPLIT | rasteriser engine, fixtures game |
| `audio/mixer, clip, ahead, watch, priority, glitch`, composer algorithm, device, vorbis decode | ENGINE | motifs are art |
| `frame/streaming.rs` | ENGINE | the frame order stays game; "acquire first" written into the engine host |
| `scenario/` | GAME | engine part: frame-driven ticks, frame floor, `test_gpu`, shot writer |
| shared `voxel/packed, lighting`, `world/wrap`, `wire/net` | ENGINE | small cuts |
| shared `voxel/types.rs`, `blocks.rs`, `geometry.rs` | SPLIT | ids/chunk/sizes engine; constants and predicates game |
| shared `dig, drift, weathering`, `protocol, notice, form`, worldgen, season, weather, … | GAME | engine gets a `ChunkSource` trait |
| fluid (shared + server water) | SPLIT, later | |
| shared `rustmod.rs` | SPLIT | `hook!`, `Stamp`, fingerprint, `adopt` engine |
| server `TickPacer`, `TickSchedule`, timers, accept loop, `WorldClock`, `world.rs`, `chunkgen`, `simulation`, `rng`, `credentials` | ENGINE | |
| server `net/connection.rs`, `players`, `owed`, `gate`, `anticheat` | SPLIT | |
| server `stores, profiles, commands, plugins`, `logic/*`, `game/`, `my_rules` | GAME | |
| `primitive_modapi`, assets, Android packaging | GAME | engine gets the asset *format*; packaging over engine `platform::android` |

## 2. Couplings and their cuts

- **a. Block facts in hot loops** → `bad_engine_core::BlockTable`: 65,536 `Copy` entries (shape, opacity, emission, opaque/cutout/translucent/liquid/collidable, cover mask, turns, seal per face), filled once by the game from its predicates; test over every id. Precedent: `mesh::cover_table`. Rejected: generic `B: Blocks` (type parameter through ~30k lines, built at the wrong opt level), `dyn Blocks` (virtual call per face). Measure cost before landing.
- **b. Custom geometry** → `trait BlockModels { emit, boxes }`, cold path only; physics and anticheat keep one sweep (`physics_anticheat_agreement_tests`).
- **c. Which picture a face wears** → game-filled `FaceLayers` + per-chunk `FaceLook` callback; the engine never sees a season.
- **d.** `build_mesh(&WorldGen)` → per-column tint grid in `Neighbourhood`.
- **e.** light through partial blocks → seal-per-face column.
- **f.** LOD → `keep_coarse` column + `sea_level` parameter.
- **g.** sky → `SkyInputs` of floats; moon picture via shader specialisation.
- **h.** UI → `UiVertex` + a `Skin` value.
- **i.** renderer upward seams → move `ActorVertex`/`HandVertex` into the engine; skin list as a constructor argument.
- **j.** protocol → engine does not own messages; `read_message<M>`, a `Handshake` trait, a `Wire` trait; game enums unchanged byte for byte. Rejected for now: `ServerMessage<G>` (moves every tag).
- **k.** server → `World<S: ChunkSource>`, accept/connection skeleton, tick pacer, `trait Game { tick, on_message, save }`.
- **l.** mod fingerprint → each engine crate its own `FINGERPRINT`, folded into the game's; `STAMP_LAYOUT` unchanged.
- **m.** env switches → engine takes a prefix from the game (default `BAD_`), `PRIMITIVE_*` keeps working.

## 3. Crate layout (under `engine/` in this workspace until step 11)

```
bad_engine_core      ids, ChunkPos, Chunk, CHUNK_SIZE_*, packed sections, BlockTable, wrap, rng, WorldClock, hook!/Stamp/adopt/fingerprint
bad_engine_voxel     lighting, AABB/ray sweep, mesh core, Neighbourhood, LOD, mesher pool (feature "mesh", off for the server)
bad_engine_net       framing, Noise handshake, trust store, bounded queue + owed
bad_engine_server    accept loop, connections, chunk pump, chunkgen pool, World<S>, players, gate, movement anticheat core, credentials
bad_engine_platform  platform/, crash, asset unpack — the only crate naming winit
bad_engine_ui        UiVertex, widgets, Layout, field, ime, input, keybind/theme mechanism, font metrics, snapshot rasteriser
bad_engine_render    GraphicsState, renderer, shadow, sky, fog, atlas + AtlasSplit, camera, frustum, …, shaders
bad_engine_audio     mixer, clip, composer, vorbis decode, silent device
bad_engine_test      test_gpu (feature), offscreen PNG, byte compare, frame-driven clock
```
Graph: core ← voxel ← server; core ← net ← server; platform, audio standalone; core ← ui; {core, voxel, ui, platform} ← render; {render, server, net} ← test. Game crates depend on engine crates, never the reverse. Old paths keep working through `pub use`.

## 4. Order of work

Each step is one branch merged into `content-1.5` only when: clippy silent; `cargo test --workspace` green with the same test count; scenarios pass; golden frames byte-identical; bincode and save fixtures unchanged; the Android cdylib builds; workspace mods build. Moves are `git mv` + re-exports.

| # | Step | Content | Size | Risk |
|---|---|---|---|---|
| 0 | gates | golden-frame hashes, wire-bytes test, old-saves check, boundary test (no `primitive`/`BLOCK_` under `engine/`), bench baseline, empty `engine/` with MIT LICENSE | ~400 new lines | low |
| 1 | platform | `platform/` minus touch, `crash.rs`; winit tables moved verbatim; `android_main` stays | ~2.8k | medium (device check by hand) |
| 2 | audio | mixer…composer; motifs passed as data; `--export-sounds` byte-identical | ~3.3k + 1.5k tests | low |
| 3 | ui | UiVertex, widgets, field, ime, input, font code, snapshot rasteriser; layout and its hit-test inverse together | ~7k | medium |
| 4 | core | ChunkPos, Chunk, BlockId, packed, wrap, net, hook!/Stamp/adopt; fingerprint fold; serde order unchanged | ~2.5k | medium |
| 5 | render-infra | camera, frustum, sections, arena, gpu_timing, capture, grade, AtlasSplit, mod_pass, opt engine half, test_gpu | ~5k | low–medium |
| 6 | block-table | BlockTable + every-id test; lighting moves to voxel; before/after light ms and bench | ~1.8k | high |
| 7 | collision | sweep core behind `BoxSource`, physics and anticheat both call it | ~1.5k | high |
| 8 | renderer | renderer, shadow, sky, fog, haze, sun_fx, stars, lamp_shadow, particle core, shaders, atlas builder with layer order kept exactly | ~16k | high |
| 9a–c | mesh | vertex/faces/AO; Neighbourhood, MeshBuffers, merge, pool, LOD; build_mesh split with `BlockModels`/`FaceLook` | ~7k to engine | highest |
| 10a–c | server | pacer/schedule/accept/chunkgen/players/owed/credentials/gate; `World<S>`; `trait Game` | ~7k | high (10c may stall; fine to stop after 10b) |
| 11 | second-game + split | `engine/examples/cubes` (4 blocks, flat world) proving no stone age inside; `git subtree split` to the Bad Engine repo; game depends on a git tag; publish after `cubes` builds | ~1k | medium |

~60k lines move. Steps 1–5: a few sessions each; 6–10: several each. Work can pause after step 5 without harm. Steps 6 and 9 need before/after performance numbers.

### Progress

| # | State | Where it is told |
|---|---|---|
| 0 | done | `engine_gates/`, CHANGELOG "Движок выходит из игры" |
| 1 | done | `bad_engine_platform`, CHANGELOG "шаг 1" |
| 2 | done | `bad_engine_audio`, CHANGELOG "шаг 2" |
| 3 | done | `bad_engine_ui`, CHANGELOG "шаг 3" |
| 4 | done | `bad_engine_core`, CHANGELOG "шаг 4", and below |
| 5 | done, in part (see below) | `bad_engine_render`, CHANGELOG "шаг 5", and below |
| 6 | done, in part (see below) | `bad_engine_core::block_table`, `bad_engine_voxel`, CHANGELOG "шаг 6", and below |
| 7 | done | `bad_engine_voxel::collide`, `primitive_shared::collider::BodyBoxes`, CHANGELOG "шаг 7" |
| 8a | done, in part (see below) | `bad_engine_render::{haze, stars}`, CHANGELOG "шаг 8а", and below |
| 8b-1 | done | `bad_engine_render::{sun_fx, sky}`, CHANGELOG "шаг 8б-1", and below |
| 8b-2a | done | `bad_engine_render::{vertex, targets, grade}`, CHANGELOG "шаг 8б-2а", and below |
| 8b-2b | done, in part (see below) | `bad_engine_render::{sky_shader, globals, wgsl}`, CHANGELOG "шаг 8б-2б", and below |

**Step 4, what moved into `bad_engine_core`** (`git mv` where a whole file went, re-exports at every old path):

- `chunk`: `BlockId` (`u16`), `AIR` (the one id the engine knows, 0; the game's `BLOCK_AIR` is defined as it), `CHUNK_SIZE_X/Y/Z`, `CHUNK_VOLUME`, `ChunkPos`, `Chunk` with its run-length serde (`rle_blocks`), `index`, `get`/`set`, `height_at`, `is_well_formed` — cut out of `voxel/types.rs`, field order and serde attributes unchanged. Re-exported from `types`.
- `packed` (whole file, with its tests), `wrap` (whole file, with its tests), `net` (the framing; whole file).
- `hook!` and `__hook_ret` (whole), re-exported at `primitive_shared`'s root, so `primitive_shared::hook!` is the path it was.
- `adopt::Adopted<T>`: the pointer-swap behind `rustmod::adopt`; the game's `ModBlockTable` is now one `Adopted` static. `Globals` is unchanged (one pointer, `repr(C)`).
- `fingerprint`: `FINGERPRINT`, `RUSTC`, `hex`, `fold`. `abi_stamp.rs` moved too and takes the variable prefix from its caller (`PRIMITIVE` for the game, `BAD_ENGINE` for the engine), so every crate is hashed by one file. Every engine crate (core, platform, audio, ui) now has a build script and a `FINGERPRINT`. The game folds them: `primitive_shared`'s number folds the core, the client's folds platform, audio and ui in that order. `STAMP_LAYOUT` is still 1; the stamp still carries one number per game crate.
- `[profile.dev.package.bad_engine_core] opt-level = 2`, because `packed` was compiled at the shared crate's level before it moved.

**What stayed in the game, though the step named it, and why:**

- **`Stamp`, `Side`, `ModTag`, the stamp's magic and symbol names.** The stamp is a frozen C layout whose three numbers are the game's three crates, whose version field is the game's version, and whose magic (`PRIMRMOD`) and symbols (`primitive_rust_mod_*`) are the game's; making it the engine's means generalising its fields, which is a new `STAMP_LAYOUT` — forbidden here. The engine has what a stamp is built from (the fingerprint, `fold`, `RUSTC`) and the adopted static; the stamp itself is the game's ABI contract with its mods.
- **`MOD_KINDS`, `ModBlockTable`, `Content`, `BlockLook`.** A range in the game's own id space (past `BLOCK_BURNING_*`) and rows of the game's `BlockDef`. Order unchanged.
- **`Chunk::generate_flat`.** It laid the game's grass. The engine has `Chunk::flat(pos, floor)`; the two test callers pass `BLOCK_GRASS`.
- **`FORMER_WORLD_HEIGHT` and the reasoning for 384**: the game's history, kept beside its re-export of `CHUNK_SIZE_Y`.
- **The bits inside a `BlockId`** (`VARIANT_SHIFT`, `KIND_MASK`, the wood bits): how the game spends its sixteen bits, named after its furniture and torches. The engine knows the width, not the layout; `BlockTable` (step 6) is where that question comes back.
- **The tests that need the game**: the two `packed` tests over chunks the game's generator makes stay in `voxel/packed.rs`; the framing test over a real `ServerMessage` stays in `wire/net.rs` (the engine has its own over a stand-in message); the `hook!` tests stay in `rustmod_tests.rs`, where they also prove the re-export a mod uses.
- **`secure` (Noise)**: `bad_engine_net` per section 3, not core. **`rng`, `WorldClock`**: in `primitive_server`; they go with the server steps (10a) rather than drag server types into core now.

**Step 5, what moved into `bad_engine_render`** (`git mv` where a whole file went, re-exports at every old path):

- `camera`, `frustum`, `sections`, `arena`, `gpu_timing`, `capture`, `mod_pass` (whole files, with their tests). `frustum` and `sections` now read `ChunkPos`, the chunk's sizes and the section height from `bad_engine_core`. The arena's growth arithmetic and its sizes (`grown_capacity`, `INITIAL_*`, `MAX_ARENA_BYTES`) are public so a game can run its own world through them.
- `atlas`: `AtlasSplit`, `MIN_PER_ARRAY`/`MAX_PER_ARRAY`/`MAX_ARRAYS`, the fetch rewrite (`rewrite_calls`), cut out of `texture.rs` without a character of the arithmetic or the appended WGSL changed. New: `MAX_LAYERS` (2048, what a vertex can name), which the game's `texture.rs` holds equal to `mesh::MAX_TEXTURE_LAYERS` by a compile-time assert; and `AtlasBinding` (the split, one view an array, the sampler), which is what a pass that is not the game's own is handed instead of `TextureManager` (`TextureManager::binding`). `AtlasSplit::ONE` and `layer` are no longer `cfg(test)`.
- `device`: `instance_flags` (still without `DEBUG`; the game's test that says so stays in `renderer_tests`), `terrain_limits` and `buffer_ceiling` (out of `renderer.rs`; the game re-exports `terrain_limits` there), and `test_gpu`.
- `switch`: plan item **m**. An `Env` carries a game's prefix (`Env::with_prefix("PRIMITIVE_")`, the game's `opt::ENV`) and reads `<PREFIX>NAME` first and `BAD_NAME` after it; `flag_or`, `tristate` and `number` are the readers `opt.rs` had. Every `PRIMITIVE_OPT_*` and capture switch keeps its name; each also answers to `BAD_*` now. **Handed in as a value, not set once for the process**: every switch is read once into a `OnceLock`, and a process-wide prefix set late would leave a switch read early remembering the wrong variable for the whole run, silently.
- `ModPass` (three strings) is the engine's; `rustmod` re-exports it, and `ClientRegistrar::render_pass` -- how a mod hands one over -- is the game's.
- Fingerprints: `bad_engine_render` has its build script and `FINGERPRINT`; the client folds it after platform, audio and ui, so the three fold exactly as before. `STAMP_LAYOUT` unchanged.

**`test_gpu` is in `bad_engine_render` behind `test-support`, not in a `bad_engine_test` crate yet.** Section 3 draws `bad_engine_test` over the renderer, the server and the network (the frame-driven clock, the shot writer, the harness), and two of the three are not in the engine yet; a crate for one function would be kept in step for nothing. One device per test binary still holds: the static lives in one crate, linked once into each binary. When the harness moves (step 10 or 11), `test_gpu` moves into it behind a re-export. The same feature carries `mod_pass::over_image` and `mod_pass::validates` (naga is an optional dependency of it), which the scenarios use.

**What stayed in the game, though the step named it, and why:**

- **`grade`.** It reads its eight numbers out of `shader.wgsl` (`include_str!`), the game's shader until step 8, and those numbers -- the olive, the foliage saturation, the warmth -- are the game's look. It goes with the shaders in step 8, as a function over numbers a game hands it.
- **The switches of `opt.rs`.** The engine half of it is the mechanism (`switch`, above). The switches themselves either name what the game draws (seasons, twigs, turf lips, snowed turf, drift light, crowns, hollow rock, water look, haze, sun) or rewrite lines of `shader.wgsl`, and the generic ones (trilinear, mip bias, anisotropy, resolution, depth16, section cull, readout) are read by `renderer.rs`, `texture.rs` and the frame loop, all still the game's. Each moves with the code that reads it (step 8 for most); until then `opt.rs` reads them all through the engine's `Env`, and `announce` still prints the one `[opt]` line.
- **`arena_world_cost_tests`.** It streams, lights and meshes the game's benchmark world; it is the game's measurement of the engine's arithmetic, and lives in `engine/arena_world_cost_tests.rs` in the client.
- **The atlas's tests over the game's shaders** (`the_split_shaders_compile_...`, `a_phone_with_the_gles_minimum_...`, `an_atlas_the_device_can_hold_whole_...`, `the_device_makes_every_array_...`) stay in `texture_tests.rs`: they hold *this* game's shaders and texture count to the contract. The round trip at every array boundary moved to the engine, which also gained a stand-in shader fetched every way a shader can, split and validated.
- **The golden frames, read honestly.** The quick `--check` at the end of step 5 matched 802 of 807. Three differ by the calendar: the worlds screen (`ui/menu_worlds`, `ui/02_worlds_en`, `ui/02_worlds_ru`) prints a world's last-played date as a date, and `golden.txt` was taken a day earlier -- those three will differ every day until the snapshot stops reading the wall clock (worth fixing before step 6 leans on the gate). Two (`gpu/prints_one_array`, `gpu/prints_split_256`) were drawn at the base `69d1d933` in quick too and come out byte-identical to step 5 (`3731229b…`), while `golden.txt` holds `589b2965…`: the drift predates step 5, and step 4 checked only in dev, where these two were already known to differ. Retake `golden.txt` in quick from the merged step 5 (the frames are otherwise unchanged) and make the worlds fixture's dates fixed.
- **The capture switches' meaning in the game's loop** (`lib.rs` passes `engine::opt::ENV` to `Pending::from_env`, `Look::from_env`, `forced_eye`, `eye_drift`, `hud_hidden_by_env`) -- the call sites changed by one argument; the behaviour did not.

**Step 6, what moved** (`git mv` for the light, re-exports at every old path):

- `bad_engine_core::block_table`: `BlockFacts` (one `u32`: opacity, emission, opaque, cutout, translucent, liquid, collidable, holds-light with its sealed side) and `BlockTable` (65,536 rows, `AtomicU32` so a mod's kinds can be amended after the fill; a relaxed load is the plain load it replaced). `MAX_LIGHT` is the engine's too; the game's `types::MAX_LIGHT` stays its own constant and a test holds the two equal. The three-way comparison (`B: Blocks`, `dyn Blocks`, a table) is the module's doc comment.
- `bad_engine_voxel` (new crate, `opt-level = 2` in dev like the shared crate it came from, no wgpu): `lighting` whole -- `LightMap` (now made with `&'static BlockTable`), `BlockSource`, `chunk_blocks`, `compute_isolated(blocks, table)`, `Channel`; the plain reference flood `plainly` behind `test-support`; its own tests over a five-block stand-in table. Its `FINGERPRINT` is folded into `primitive_shared`'s after the core's; `STAMP_LAYOUT` unchanged.
- The game: `voxel/block_table.rs` fills the table from the predicates (`facts_of`), owns `holds_light` (which blocks hold light -- moved out of the light's `holder_table`), `refresh(kinds)` (called by the server's mod loader after a mod's content runs), and the test over every id. `lighting.rs` is the wrapper: `LightMap` a newtype with `Deref` whose `new()` takes nothing (263 call sites unchanged), `compute_isolated(blocks)`, and every test of the light over the game's blocks and terrain.
- Measured (`primitive_shared` `bench_light_region`, `--release`, eight interleaved pairs, one foreign `rustc` running throughout): light hash identical in all 16 runs; medians isolated 0.164 -> 0.115 ms/chunk, region with seams 0.218 -> 0.164 ms/chunk, an edit 0.0404 -> 0.0368 ms.

**What stayed, though the step named it, and why:**

- **Shape, cover mask, turns.** Only the mesher reads them, and the mesher is the game's until step 9; a column with no engine reader is a column nothing in the engine checks. `mesh::cover_table` stays the client's private table (built from the same predicates) until then; when it moves it becomes a column here, filled by the game, held by the same every-id test.
- **Seal per face** (coupling e) is still one sealed side a block (`holds_light`), because that is what the light does today; a mask of six is a change to the light, not a move of it.
- **The mesher, physics and anticheat still call the predicates.** The flags they would read (opaque, cutout, translucent, collidable) are in the row already and agree with the predicates for every id; switching each reader over is its own step (7 for collision, 9 for the mesh), measured there.

**Step 8 is split in three**, because the renderer is ~16k lines and one branch of it would be the big bang section 5 forbids: **8a** the passes that stand on their own, **8b** the renderer core (`renderer.rs`, `shader.wgsl`, the globals block, `shadow`, `grade`, `texture`'s atlas builder, the `opt` switches it reads), **8c** what is left (particles' core, `lod`).

**Step 8a, what moved into `bad_engine_render`** (`git mv`, re-exports at the old paths, no call site changed):

- `haze` (with `haze.wgsl`): the heat shimmer -- `Haze`, `Plume`, `HazeUniform`, `HazeTarget` (the texture, pipeline and block of the bent pass), `ground_heat`, `plume_strength`, `in_sight`, `plume_base`/`plume_sight`, and `plume_weight`, the test copy of the shader's column. Nothing in it named the game except two tests and a comment naming a `PRIMITIVE_` switch (rephrased). The game hands it numbers already: how hot the ground is from the air the server reports, and where each fire is and how hot (`lib.rs`, which keeps `campfire::Flame::heat`).
- `stars` (with its tests): the seeded field, its figures and band, the cube texture the sky shader reads (`StarField::generate`, `cell_of`, `STAR_GRID`, `FACE_CELLS`, `FACES`, `POLE`), and the frame the sky stands in (`sky_turn`, `sky_frame`, `to_world`). **The cut**: the sky turned one turn a year on the sun and read the game's calendar to know how far (`season::day_of_year / YEAR_DAYS`). The engine now takes the year as a share, 0..1; the game's `engine/stars.rs` re-exports the engine's module and shadows `sky_turn` and `sky_frame` with the old `(time_of_day, world_days, latitude)` signatures, which compute the share (`year_share`) with the same division in the same order before handing it on, so the frame is the same to the bit. `to_world` lost its `cfg(test)`: the game's test of its own sun against the stars needs it.
- `bytemuck`'s `derive` is named in the render crate's manifest (the haze block is `Pod`); it was only there before by the workspace unifying features with the client's.
- No new `[profile.dev.package.*]` entry: the client builds at the dev default (0) and `bad_engine_render` at `"*"`'s 1, as since step 5. Code moving from 0 to 1 can only get faster in a debug build; nothing that moved is on a path the shared crate's level (2) was ever about.
- Fingerprint: the render crate's `FINGERPRINT` changes with its source, as it must; the client folds it where it did; `STAMP_LAYOUT` unchanged.
- Gates: clippy silent; `cargo test --workspace` 6139 passed, 409 ignored, 0 failed (client 2752/305, render crate 54; `#[test]` count 6420 before and after, twelve moved client -> engine); golden frames in quick 830 of 832, the two others being `gpu/prints_*` at `3731229b…` against `golden.txt`'s `589b2965…`, the drift recorded at step 5. `tools/checks/golden_frames.ps1` refuses to run without the owner's `client_settings.toml` (pinned by hash in `golden.txt`; untracked, so absent from a fresh worktree) -- copy it in from the main checkout and delete the copy afterwards.

**What stayed, though step 8a named it, and why:**

- **The tests that hold the game to the moved code**: haze's pass order in `renderer.rs` and the biggest fire's shift (`campfire::Flame`); the stars turning the way the game's sun does (`Sky::sun_direction`), the sky shader compiling for a phone and reading the grid the engine paints (`sky.wgsl`). They live in the game's `haze.rs` and `stars_tests.rs`, where what they read is.
- **`sky` (with `sky.wgsl`, `sky_blit.wgsl`).** `Sky` is the game's calendar and weather as much as a sky: it reads the server's time sync (`protocol::TIME_SYNC_SECONDS`), the moon's phases, lightning, the raft's wind and the season, and its colours are the game's look. `sky.wgsl` carries the grade (eight numbers of the game's look, which `grade` reads out of it), `MOON_ROWS` (art, section 0), the cloud deck's look -- and the sun-effects sprites (`vs_sun_fx`/`fs_sun_fx`). Its pipeline is built in `renderer.rs` (and `sun_fx`'s), and nine of the client's test files read it with `include_str!`, twenty times. Coupling **g** (`SkyInputs` of floats, the moon picture by specialisation) is the work, and it is the renderer core's: it belongs with 8b, where the pipeline that compiles it moves.
- **`sun_fx` (with `sun_rays.wgsl`).** Half its GPU work is entry points in `sky.wgsl` (above); `SunEffects` is a settings row (`ClientSettings::sun_effects`, serde); `passes` asks the game's block predicates. Moves with `sky` in 8b; the walk toward the sun (`seen_through`) is already generic over a block closure and goes as it is.
- **`lamp_shadow`.** The walk that matters is `shader.wgsl`'s (`lamp_ray_clear`, `sun_ray`, `flame_aim`); this file's walks are `cfg(test)` copies of it, and `LampUniform` is "`Lamps` in `shader.wgsl` byte for byte", carrying the sun's near plan from `shadow`. What a cell does to the light (`stopping`) asks `mesh::drawn_as_model`, `dig::is_part`, `is_partial`, `collision_depth` -- answers `BlockTable` does not hold -- and the plants as the player set them (`shadow::PlantShadows`); `is_wildfire_flame` names `BLOCK_BURNING_*`; `FireShadows` is a settings row. Moving the CPU half without its shader would put a layout contract across the boundary for nothing. The cut for 8b: the engine's `Volume::gather` takes a classifier (`Fn(BlockId) -> u8`, the stop code) and the emission column of `BlockTable`; the game keeps `stopping` and `is_wildfire_flame` as that classifier.
- **`fog`.** `Fog` is five numbers the shader reads, but everything that makes them is the game's: `for_frame` reads `ClientSettings` and `Sky`; the colours of a cave, a smoky room, a dawn mist and the horizon's ground (`UNDERGROUND`, `SMOKE`, `MIST`, `GROUND_AVERAGE`) are its look; `go_deeper` asks `WaterTint`; `Underground` walks `ChunkManager` and `blocks_the_sky`. Moving the struct alone would leave every method on it in the game, which Rust allows only through a trait every caller imports. It goes with the globals block in 8b, as the engine's struct of numbers with the game's builder beside it.
- **`shadow`.** Reads `shader.wgsl` (its caster pipelines are entry points of it), `mesh::Vertex`, `remote_players::ActorVertex`, `tracks::pipeline`, `lamp_shadow`, the `opt` switches (`hollow_rock`, `smooth_leaf_shadow`, `cutout_prepass`, `graded`), and `ClientSettings`' rows. It is the renderer core's second half and is 8b, with coupling **i** (the vertex types moving into the engine) done first.

**Step 8b-1, what moved into `bad_engine_render`** (`git mv` for `sun_fx.rs` and `sun_rays.wgsl`, re-exports at the old paths, no call site changed -- `renderer.rs`, `lib.rs`' calls and `settings.rs` are untouched):

- `sun_fx` (with `sun_rays.wgsl`): `SunEffects` (the settings row, with its serde derive and `rename_all = "lowercase"`, which is why the render crate now depends on `serde`), `effects`, `Conditions`, `SunFx`, `SunFrame`, `SunUniform`, `Sight`, `GHOSTS`, `DISC_RADIUS`, the shafts' targets and pipelines (`RaysTarget`, `SunFxGpu`) and the walk toward the sun, `seen_through`. **Two cuts.** (1) *What a cell lets the sun through*: `seen_through` took `Fn(i32,i32,i32) -> Option<BlockId>` and multiplied by `passes(id)`, a table of the game's block predicates. The engine's walk takes `Option<f32>`, the share itself (three ways weighed in the module: a trait over the block type, a `BlockTable` column, a closure -- the closure); the game keeps `passes`/`LEAF_PASSES` and its own `seen_through`, which puts `passes` between its block closure and the engine's walk, so `lib.rs` calls what it called. The arithmetic is the same multiply in the same order. (2) *The sky's text*: the glare and the ghosts are two entry points of `sky.wgsl` (`vs_sun_fx`, `fs_sun_fx`), and `SunFxGpu::new` included the whole file. It takes `sky_source: &str` now. The game's `SunFxGpu` is a newtype over the engine's (`Deref`/`DerefMut`) whose `new` is the constructor `renderer.rs` already calls, with `include_str!("sky.wgsl")` filled in -- a free function instead would have changed every `Option<SunFxGpu>` in the file this step must not touch. `SUN_RAYS_WGSL` is public so the game's phone-GLSL test and its "two shaders, one `SunFx` block" test keep reading the shafts' file.
- `sky` (new module, the *plain-numbers half* of `sky.rs`): `SkyClock` -- the world's age as an `f64`, the server's word and the frame's news, the jump onto a clock somebody set, the catch-up that never runs more than one sync past the server and never backwards (`CATCH_UP`, `SNAP_BEYOND`) -- plus `sun_elevation`, `sun_direction`, `moon_direction(time_of_day, phase)`, `SUN_TILT` (the `0.25` the sun's and moon's circle shared as two literals) and `ease_toward`. The game's `Sky` holds a `SkyClock` and keeps `pub time_of_day` as a copy refreshed after every call that can move it (`sync_hour`): a field read in a hundred places is not turned into a call for a move that changes nothing. The sync period (`protocol::TIME_SYNC_SECONDS`) is handed to the clock at construction, as seconds; the moon's phase arrives as a share of a turn (`moon::phase` is called by the game); the weather arrives as the number the cover is heading for and the rate it eases at (`OVERCAST_RATE` stays the game's). The `f64`, the order of operations and the clock's `tick` (run, then take the frame's news) are as they were, and `sky_tests.rs` -- every one through `Sky` -- passes unchanged, which is what proves the delegation.
- New tests, all in the engine: five (`SkyClock` at the day's pace, never more than one sync past the word and never backwards, jumped onto when set and glided to when drifted; the sun's and moon's circle at the quarter-days; the cover easing and stopping on its weather) and, in the game, one that holds `passes` to the numbers the engine's stand-ins use (`the_games_stone_puts_the_sun_out_and_its_leaves_only_dim_it`). Seven `sun_fx` tests moved to the engine with their stand-ins (`AIR`, `STONE`, `LEAVES = 0.4`); the eight that read the game's settings or `sky.wgsl` (one of them an ignored tool) stayed.

- Gates: clippy silent; `#[test]` count 6552 before, 6558 after (+5 engine `sky`, +1 game `passes`); render crate 66 passed (54 before), client `--lib` 2745 passed / 305 ignored with three scenarios red under a loaded machine (two green alone, the deer-tracking one green alone twice here and once on the unmodified head -- the wall-clock sensitivity of scenarios already noted at step 7), `shaders_compile` 13/13, server + modapi + workspace mods 1588 passed / 21 ignored, boundary and wire bytes green; `primitive_shared` not re-run (it depends on `bad_engine_core` and `bad_engine_voxel` only). Golden frames in quick: 830 of 832, the two others the same `gpu/prints_*` pair at `3731229b…` against `golden.txt`'s `589b2965…` as at steps 5, 6 and 8a -- a drift older than this slice, and a picture with no sky in it. **A note for the next slice:** a quick build of the client from nothing is ~38 minutes here on `-j 2`; a golden check is that plus ~8 minutes of drawing.
- **The `gpu/prints_*` "drift" is not a drift; it is the checkout.** Checked in the main checkout after merging 8b-1 (`4e2e2a4c`): all 832 match, the prints pair included -- as they did after 7 and 8a there. Every worktree that saw `3731229b…` was a fresh one, and the main checkout carries an uncommitted `assets/textures/furniture/bronze.png` (the owner's, the anvil's picture, `blocks.toml` line 708), which is in the atlas the prints test draws. `golden.txt` was taken with it; a worktree has the committed one. So: a worktree's `--check` will differ on these two until the owner commits or drops that picture, and that difference says nothing about the step. Not yet proven by drawing both pictures in one checkout -- that is the test if it ever matters.

**What did not move, and exactly why -- the rest of `sky`:**

- **`sky.wgsl` and `sky_blit.wgsl` cannot move without editing `renderer.rs`**, which this slice does not touch: `renderer.rs:809` builds the sky pipeline from `include_str!("sky.wgsl")` (through `lighting.specialise` and `opt::graded`), and `:2781` and `:3132` build the blit from `include_str!("sky_blit.wgsl")`. An `include_str!` is a path, not a name, so a `pub use` cannot stand in for it; moving the files breaks those three lines and nothing short of changing them repairs it. They are 8b-2's first edit, together with the sky pipeline itself.
- **`sky.wgsl` is also not one file's worth of look.** It carries (a) `MOON_ROWS` at the top of the moon's block -- the picture, art, which `moon_face::PICTURE` and the test `the_shader_carries_this_picture` hold equal to the game's drawing; (b) a copy of `shader.wgsl`'s `Globals` and the two blocks the tests hold byte-identical to `shader.wgsl`'s and `particles.wgsl`'s (`// ---- the horizon, shared with sky.wgsl ----`, `// ---- the grade, shared with sky.wgsl and particles.wgsl ----`), so the grade's eight numbers -- the game's look, read out by `grade.rs` -- live in three files at once; (c) the cloud deck's three tones, the moon's and the earthshine's colours, `STAR_WASH` and the band's light; (d) the `LIGHTING` constant `Quality::specialise` rewrites. A shader for an engine would be generated: the grade's numbers, `MOON_ROWS` and the colours become a specialisation (`const` lines substituted before the text is compiled, the way `AtlasSplit::specialise` does for the fetch), and the ten client test files that read `sky.wgsl` by `include_str!` (`grade_tests`, `lighting_tests`, `moon_face_tests`, `renderer_lighting_tools_tests`, `renderer_offscreen_repro_tests`, `renderer_tests`, `sky_tests`, `stars_tests`, `sun_fx_tests` and the integration test `tests/shaders_compile.rs`; two dozen places in all, found by `rg 'include_str!.*sky\.wgsl' primitive_client`) read the specialised text through one function instead. That is coupling **g**, and it needs `grade.rs` (not to be touched here) to hand its numbers over, so it goes with the renderer core.
- **The colours in `Sky`** (`sun_color_for`, `fill_color_for`, `sky_color_for`, `horizon_glow`, `sun_haze`: the game's blues and oranges, and each asks `lighting::Quality`, the game's setting) are look, not a clock; `moonlight`, `night_floor` and `star_uniform` read `primitive_shared::moon`; `strike`/`flash` read `lightning::FLASH_SECONDS`; `blow_the_clouds` reads `raft::wind` and constants (`CLOUD_SCALE`, `CLOUD_WRAP`) that are `sky.wgsl`'s own `0.0022` and tile count; `rain_arrived` is a design (rain waits for the deck). A `SkyInputs` struct of floats for them would be a struct with one reader, the game's `Sky`, and nothing in the engine would call it until the sky pipeline is in the engine.
- **`sun_fx_repro.rs`** (an `--ignored` scout over the game's world) and the eight game-side `sun_fx` tests stay where what they read is.

**Step 8b-2 is split again**, read off the code rather than the table: `renderer.rs` is 8.2k lines whose non-test half names twenty game modules (`clouds`, `reflection`, `shine`, `outline`, `map_paper`, `tracks`, `water`, `particles`, `item_model`, `lamp_shadow`, `lighting::Quality`, the `opt` switches, the skin list, `embedded`, ...), and `git mv` of it before those either move or are handed in would be the big bang section 5 forbids. The slices, each one branch:

- **8b-2a** (done): coupling **i** for the vertex formats; the images a frame is drawn into, cut out of the bottom of `renderer.rs`; two of the device's optional features; the grade's arithmetic; the two shaders with no game look in them (`overlay.wgsl`, `sky_blit.wgsl`).
- **8b-2b**: coupling **g**, the sky. `sky.wgsl` generated rather than included: the grade's eight numbers (now a `Grade` the engine can write back as `const` lines), `MOON_ROWS` and the deck's, the moon's and the earthshine's colours substituted before compiling, the way `AtlasSplit::specialise` rewrites the fetch; the sky pipeline's construction (`LookPipelines`' sky half) an engine function over that text; the ten client test files that `include_str!` it reading the specialised text through one function. With it the **globals block**: `Globals` (`renderer.rs`) is the engine's struct of numbers and its WGSL twin one string the engine owns, which `shader.wgsl`, `sky.wgsl`, `particles.wgsl`, `reflection.wgsl`, `hotbar.wgsl` and `overlay.wgsl` (six copies of `struct Globals` today, `overlay.wgsl`'s already the engine's) are held to; and `fog`'s five numbers as the engine's struct, with the game's builder (`for_frame`, the cave, smoke and mist colours) beside it.
- **8b-2c**: `shadow`. It needs the terrain's vertex *layout* (not its packing): the 20-byte `mesh::Vertex` struct and `layout()` move ahead of step 9a, the bit layout and `pack_*` functions stay with the mesher until 9a. The switches it reads (`hollow_rock`, `smooth_leaf_shadow`, `near_shadow`, `sun_spare`, `near_spare`, `graded`) become constructor values; `lamp_shadow` takes its classifier (step 8a's note) in the same slice, because `shadow` reads `lamp_shadow::SIDE` and `STOPS_SUN`; `tracks::pipeline` and `FigureWatch` are handed in.
- **8b-2d**: `renderer.rs` itself and `shader.wgsl`, after the passes it builds are either the engine's or handed in (`clouds`, `reflection`/`water`/`shine`, `outline`, `map_paper`, `particles`' core -- which is 8c -- and `item_model`'s vertex), the skin list a constructor argument (the second half of coupling **i**), and `texture`'s atlas builder with the allocation order kept exactly. This is the slice that `git mv`s `renderer.rs`, and the owner's uncommitted `mod island_repro` lines have to be carried by hand there.

**Step 8b-2a, what moved into `bad_engine_render`** (`git mv` for the two shaders, cuts for the rest, re-exports at every old path; no behaviour change):

- `vertex` (new): `ActorVertex` (with `flat`, `ATTRS`, `layout`), its no-picture coordinate (`ACTOR_UNTEXTURED`, re-exported as `remote_players::UNTEXTURED`) and `OPEN_AIR`; `HandVertex` and `HELD_UNTEXTURED` (re-exported as `hand::UNTEXTURED`); `OverlayVertex`, `OVERLAY_ATTRS` and `OVERLAY_WGSL` (`overlay.wgsl`, `git mv`). The three ways weighed -- each format beside its builder behind a trait, the renderer generic over its vertices, the formats moved with the constants their shaders test for -- are the module's doc. `renderer.rs` and `shadow.rs` name them by the engine's path now; every builder (`player_model`, `own_body`, `mining`, `hand`) still fills them through the game's path. **What stayed**: `SKIN_BITS` (which bits of the light word carry the skin's layer is the game's table of skins), and the two upward references that are values rather than layouts -- the hotbar buffer's starting size and the skin list -- which go with the constructor in 8b-2d. The engine/mod.rs note that defended the seams says so now.
- `targets` (new, cut out of `renderer.rs` without a character of the arithmetic changed): `choose_present_mode`, `create_sky_target` with `SKY_BLIT_WGSL` (`sky_blit.wgsl`, `git mv`), `scene_target_needed`, `create_scene_target`, `SampleSupport`, `choose_sample_count`, `ResolvedUnder`, `create_msaa_view`, `surface_config`, `render_size`, `DepthViews`, `depth_read_view`. `renderer.rs` imports them under the names it used; `depth_read_view` keeps its `renderer::` path for the offscreen tests. The render crate depends on `bad_engine_platform` for `Size` (the edge section 3 draws). **What stayed**: `scale_for` (the automatic choice is the game's settings table), `create_depth_view` (its format and usage are game switches: 16-bit depth, the water's reflection step), `SAMPLES_IN_FORCE` (a settings-screen row).
- `device`: `multi_draw_features`, `format_feature_features`.
- `grade` (new): `Grade` (the eight numbers), `Grade::read` (the shared block's reader that `grade.rs` had, its marker lines -- `GRADE_FROM`/`GRADE_TO`, since the boundary test reads `BLOCK_` and a capital as one of the game's block constants -- and `shared_block`) and `Grade::apply` (the arithmetic, the same lines in the same order). The game's `grade.rs` keeps the argument, the `OnceLock` over `include_str!("shader.wgsl")` and the `opt::grade` switch; its nine tests are tests of the game's look and stay.
- Tests: moved to the engine, with what they test -- the sample-count fallback, the two `ResolvedUnder` tests (the Adreno 710's tearing), and three of the resolution tests that read `render_size` alone; the four that read the game's `RESOLUTION_SCALES` or `scale_for` stay. New in the engine: the vertex formats tile their structs, the no-picture sentinels are outside every picture, `overlay.wgsl` validates and reads the overlay's two inputs; the grade is read off the block and nothing outside it, black grades to the lift, a grey is never foliage, a shader without the block is refused by name.
- Gates: clippy silent; `#[test]` count 7335 before, 7342 after (+3 `vertex`, +4 `grade`; six moved client -> engine); render crate 85 passed (72 before). The full workspace run was taken at the branch point `b07ba442`: 6995 passed, 489 ignored, five red -- two broken on the base itself (the step-over list without the spit, the partial-block walk's hash), fixed upstream by `223347fa`, onto which the branch was rebased and where both are green; three load-flaky scenarios (the clock after a stopped client, the deer and the crouch, the duck off the pond), green alone after the rebase. After the rebase: clippy, the render crate, boundary and wire bytes, the game's grade tests and the reds re-run green; `tests/shaders_compile.rs` 13/13. Golden frames in quick, after the rebase: 832 of 834, the two others the `gpu/prints_*` pair a worktree always differs on (the owner's uncommitted `bronze.png`). Wire bytes unchanged. Android cdylib not checked (the NDK is not on this shell's `PATH`; the one new edge, render -> platform, is a dependency the client already had on every target).

**Step 8b-2b, what moved into `bad_engine_render`** (`git mv` for `sky.wgsl`, a cut for `Globals`; no behaviour change):

- `sky_shader` (new): `SKY_WGSL` (`sky.wgsl`, `git mv`), `SkyLook { grade, moon_rows }` and `SkyLook::wgsl`, `PLAIN_MOON`, `moon_rows_wgsl`. Coupling **g**, done by text the way `AtlasSplit::specialise` does the fetch (a uniform for the look -- sixteen more words loaded on every fragment of the frame's dearest pass, and a binding for the picture -- and the game keeping the whole file were weighed; both are in the module). **The engine's file ships no art and no look of a grade**: the moon is a plain disc (every pixel the middle tone), and the grade block is empty -- `GRADE = false`, `grade` the identity, `GRADE_LUMA` Rec. 709's because the sky reads it outside the block. The game's `engine::sky` holds `MOON_ROWS` (the sixteen words, art) and `wgsl()`: the engine's text with the game's moon written over the plain one and the grade block of `shader.wgsl` spliced in, once, in a `OnceLock`. **Checked when it moved**: the text `wgsl()` builds was diffed against the file the game used to keep -- every difference is a comment line (the moon's note, and three comments that named a `PRIMITIVE_*` switch or `primitive_shared`, rephrased for the boundary test). So the compiled sky is the sky it was, and every test that reads the sky's text reads it through `wgsl()` -- 27 `include_str!`s in fourteen files, `tests/shaders_compile.rs` among them (`primitive::engine::sky::wgsl()`).
- `wgsl` (new): `splice` (a block between two marker lines swapped, written back in the source's line endings) and `set_value` (the value of one `const` or `var<private>` written over). Each refuses, by name, a marker or a name the text does not hold exactly once: an edit that matched nothing is a game drawn in the engine's defaults with nobody told.
- `globals` (new): `Globals`, the frame's one uniform block, cut out of `renderer.rs` with its notes (the offset-table rule: fields appended at the end). Its fields are public now; `renderer.rs` and the repro tests fill it under the name they always used. A test holds it to the size of its twin in `sky.wgsl` through naga's layouter; the game's `every_shader_reads_the_same_globals` still holds `shader.wgsl`'s copy to the sky's field by field.
- **What stayed, and why.** The named colours of the sky (the moon's, its halo's, the earthshine's, the airglow's, a meteor's, the band's) and the colours written inline in the deck's tones and the clear sky are still the engine file's numbers: any named one can be written over with `set_value` already, but hoisting the inline ones into names changes how the shader is written, which has to be priced against the golden frames on its own, not inside a move. **`fog`'s numbers did not move**: the renderer reads the fog from `FrameParams`, not from `Fog`, so an engine struct of five numbers would have no reader in the engine -- the argument 8b-1 made against `SkyInputs` -- and `Fog`'s seven methods are all the game's (caves, smoke, mist, the water's tint); it goes with `FrameParams` in 8b-2d. The sky's *pipeline* (`LookPipelines`' sky half) also stays in `renderer.rs` until 8b-2d: it is built beside the terrain's from one lighting step, and taking it out alone would split the rebuild that keeps them in step.
- Tests: new in the engine -- the shipped sky compiles without a game's look, a stand-in grade and a moon of every tone go in and the sky still compiles, the moon's rows are written as the file writes them; `splice` and `set_value` (five: the block swapped in the source's endings, a value written over its own declaration and no other, writing back what is there changes nothing, a missing name and a missing marker refused); `Globals` the size of its twin. The game's moon test now says to paste a redrawn face into `engine::sky::MOON_ROWS`.
- Gates: clippy silent; `#[test]` count 7342 before, 7351 after (+3 `sky_shader`, +5 `wgsl`, +1 `globals`); render crate 94 passed (85 before). Full `cargo test --workspace` on the final state: 7008 passed, 489 ignored, one red -- the ice scenario `a_drop_from_three_blocks_breaks_five_eighths_of_ice_and_not_seven` (the five-eighths sheet read four after two seconds of standing). Alone it went red twice more and then green three times in a row on this branch, green once on the base; the red runs were the short ones (5.8-7.1 s against 8.4-8.7 s), so it is the scenarios' wall-clock floor under load again, not the sky -- noted here because it is a new name on the flaky list. `tests/shaders_compile.rs` 13/13, boundary and wire bytes green. Golden frames in quick: 832 of 834, the two others the `gpu/prints_*` pair a worktree always differs on (the owner's uncommitted `bronze.png`) -- every sky in the other 832 drawn through the specialised text, byte for byte. Wire bytes unchanged. Android cdylib not checked (no NDK on this shell's `PATH`; no new dependency edge in this slice).

## 5. Risks — do not

- change save formats (`Chunk`, `ChunkPos`, `SaveFile` serde order; `BlockId = u16`; y-major index; `MOD_KINDS` order);
- wrap or reorder protocol enums (a shape change = version bump with its paragraph);
- touch the Android chain (winit 0.29 → android-activity 0.5 → GameActivity 2.0.2), rename the `primitive` library, move `android_main`;
- break the atlas contract (2048 layers, 11-bit layer field, 20-byte vertex, `layout_entries`/`bind_entries`/`specialise`, allocation order, `atlas_split_repro` byte-match);
- move drawing without its hit-test inverse;
- move `GraphicsState::acquire` from the top of the frame or split the streaming budgets;
- change `STAMP_LAYOUT`, or let engine fingerprints go unfolded;
- give `test_gpu` more than one device per test binary;
- do a big-bang branch, add an ECS, rename modules or `PRIMITIVE_*` variables, strip the "why" comments, publish before `cubes` builds, or let the server link wgpu;
- put any art in the MIT repository; keep the GameActivity jar's Apache notice; don't claim more about copyright in AI-written code than the owner can.

## 6. README draft

```markdown
# Bad Engine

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
```
