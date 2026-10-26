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
