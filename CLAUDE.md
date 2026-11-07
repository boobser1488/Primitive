# Primitive

A voxel survival game in Rust. ~670k lines, four crates, no engine underneath
it — the renderer, the mesher, the lighting, the physics, the sound and the
world generator are all in this repository and all readable.

This file is what a newcomer needs before touching anything. It is short on
purpose; the code carries the rest, and it carries it deliberately (see
**How this codebase is written**).

## The game

Stone age to iron age, alone or on a small server. A player wakes with
nothing, breaks a rock with their hands, and works up through flint, clay,
copper, bronze and iron. Every step is a *reason to go somewhere* rather than
a number going up: you leave the meadow because the ore is in the hills, and
you come back because the tannery is at home.

The design principle that decides arguments: **a mechanic should create a
decision, not a chore.** Wool is the warmest clothing and useless in rain, so
crossing the north is a plan rather than a stat. A boar is slower than a
running player, so meeting one is a choice to fight or leave. If a proposed
feature has one correct answer, it is not a feature yet.

**The name is "Primitive: Stone to Iron" wherever someone outside the game
reads it** -- the window's title bar, the site, the itch page, the
repository -- and plain "Primitive" everywhere else (`brand::SUBTITLE`).
"Primitive" alone is an ordinary word, and a stone-age survival game of that
very name is announced on Steam, so a search for it finds everything but
this game. The crates, the `PRIMITIVE_*` switches and the Android package
`com.primitive.game` keep the old name on purpose: a new package is a new
app on a phone, and the old one's worlds go with its uninstall.

## The crates

| crate | what it is |
|---|---|
| `primitive_shared` | The rules. Blocks, crafting, worldgen, lighting, inventory, animals, body, equipment. No I/O, no graphics. Both the client and the server depend on it, which is what stops them disagreeing. |
| `primitive_server` | Authority. Owns the world, validates every player action, streams chunks. Runs in-process for singleplayer and standalone for multiplayer — the *same* code, which is why singleplayer cannot drift from multiplayer. |
| `primitive_client` | Window, renderer, interface, sound, prediction. Talks to a server even when that server is inside it. |
| `primitive_modapi` | The native mod boundary. Eight mods under `mods/` (greeter, flight, sandbox, dypt, low_gravity, marble_block, ping_pong, sepia) are in the workspace so a change that breaks a mod breaks the build. |
| `engine/bad_engine_*` | Bad Engine: the engine being lifted out of the game a crate at a time (platform, audio, ui, core, render, voxel). `docs/engine/bad_engine_plan.md` is the map. |
| `engine_gates` | The gates every engine move must pass: the wire's bytes and the golden frames (see **Working on it**). |

## Architecture worth knowing before you edit

**The client is never the authority.** It predicts, the server decides, and a
disagreement is a correction the client applies. Anything that changes what is
*true* about the world belongs in `primitive_server` or `primitive_shared`.

**The platform layer.** `engine/bad_engine_platform` (the first crate of
Bad Engine, see `docs/engine/bad_engine_plan.md`) is the line between the game and
whatever is holding the window; the client re-exports it as
`crate::platform`, with only `platform/touch.rs` (the game's buttons on the
glass) left in the client. The game speaks
`platform::{Event, Key, Size, Window}`; its `winit_backend.rs` is the only
file that names winit, and that crate the only one that depends on it. Android is the same backend with different behaviour —
touch instead of a mouse, a surface that goes away when the activity does.
Do not reach for winit outside that directory.

**The frame waits first.** `GraphicsState::acquire()` blocks for a swapchain
image at the *top* of the frame, before the mouse is read. Waiting at the end
— which is where it used to be — means everything drawn was decided a whole
frame before it appeared. Do not move it back.

**Streaming is rationed.** Chunk integration, mesh dispatch and mesh upload
each get a slice of the frame (`streaming_budget`). An unbudgeted phase is a
phase that lands forty chunks in one frame and stutters. Results are handled
nearest-the-player first so the chunk someone just edited is never starved.

**The interface is laid out in its own space**: y in [-1, 1], x in
[-aspect, aspect]. `widgets::Layout` decides what grows with the size setting
and what stays put. **Anything that hit-tests must be the exact inverse of
what draws it**, and there are tests that say so — get this wrong and the
interface looks right and stops responding where it is drawn.

**A cell can hold a block and water at once** (`world/held.rs`): a per-chunk
side layer of water levels, saved as `held.bin` beside `edits.bin` and sent
behind the chunk. The block decides which faces water may cross -- a hollow
log is open at its two ends only. It is the place water beside slabs, steps,
walls and models belongs too, and the module's doc says what each needs.
Not a twin "wet" kind per block: the 10-bit kind space is nearly full, and
1008 and up belong to mods.

## Hard limits that bite

- **2048 texture layers, in one array or in several.** A layer is one number
  everywhere above the fragment shader, and a vertex carries eleven bits of
  it: eight at `mesh::LAYER_SHIFT`, the ninth at `LAYER_HIGH_SHIFT` in the
  hole the texture coordinate left, and the tenth and eleventh at
  `LAYER_TOP_SHIFT` in the `uv` word (a fine coordinate gave up a bit an axis
  for them — 63 pictures wide is still more than any face). The vertex is
  still 20 bytes. It was 256 once, when two ceilings happened to agree —
  eight bits and `Limits::default()` — and then 512; the atlas reached both.
  `blocks.toml` entries naming the same file still share a layer, and twelve
  garments still share four pictures through `types::garment_tint` — room is
  not a reason to stop. There is a test that fails the build when the atlas is
  full, and it explains the ways out.
- **A GLES driver only has to offer 256 layers an array, and the atlas is
  past it** (1243 now, five arrays of 256 where it splits). Vulkan and D3D12 guarantee 2048, and there the atlas
  is one array and every shader is the text in its file. Where the device
  offers less, `texture::AtlasSplit` lays the atlas across up to eight arrays
  of what it offers, bound side by side in group 1, and
  `AtlasSplit::specialise` rewrites every `textureSample*(block_textures, …)`
  into a function that picks the array by `layer / per_array` — one fetch, no
  extra draw calls. Anything that builds a pipeline over the atlas must take
  its layout from `split.layout_entries()`, its bind group from
  `bind_entries`, and its WGSL through `specialise`, or it works on a desktop
  and draws the wrong picture on a phone. `atlas_split_repro` draws a scene
  split at 256 beside the same scene whole; they must match to the byte.
  Eight arrays plus the terrain's four other textures (the near shadow map
  made it four) is twelve of the sixteen texture units GLES promises a
  fragment stage. The water's three reflection pictures (`engine::reflection`)
  are read by `fs_water` alone, which binds no shadow map: eleven there.
- **Asset paths in an APK must be ASCII**, because `AAssetManager_open` takes
  a C string. The packaging script skips anything else, loudly.
- **`shader.wgsl` is longer than a SPIR-V instruction**, and that once
  looked like a driver bug. wgpu's `InstanceFlags::DEBUG` (on in every
  debug build) has naga 0.19 put the WGSL text into one `OpSource`, whose
  length is sixteen bits of words: past 262,123 bytes the count wraps, and
  the GTX 1050 Ti lost the device compiling *any* pipeline over the
  terrain shader -- in tests and tools only, since release has no `DEBUG`.
  Both instances take `engine::instance_flags()`, which leaves `DEBUG`
  out; a test says so. Do not put it back to get labels in a debugger.
- **Chunk coordinates are i32 and the render origin moves in whole blocks**,
  so no GPU coordinate is ever a seven-digit number.

## How this codebase is written

This is the part that surprises people, and it is not negotiable.

**Every non-obvious decision carries a comment saying *why*, and naming the
failure it prevents.** Not what the code does — the code says that. The
comment exists so the next person does not "simplify" it back into the bug it
was written to fix. Read `engine/renderer.rs` or `shared/creatures/animals.rs` for the
register: prose, specific, often naming the symptom a player saw.

A comment that restates the code is worse than no comment. A comment that says
"this used to do X, which broke Y" is the most valuable line in the file.

**Tests are named as full sentences stating the property**, not
`test_foo_works`:

```
fn running_at_a_flat_wall_from_every_angle_is_just_a_stop()
fn a_sheep_cannot_outrun_a_walking_player()
fn the_wheel_never_leaves_the_bar()
fn a_bigger_interface_is_still_clicked_where_it_is_drawn()
```

A test's name should tell you what broke when it goes red.

**`cargo clippy --workspace --all-targets` is silent and every test passes.**
That standard has held for the whole history of this repository. A warning is
not "just a warning" here.

**Design arguments belong in the code.** When you pick between two approaches,
write down the one you rejected and why. Several files carry a three-way
comparison in a doc comment; that is the house style, not decoration.

## Working on it

```
cargo clippy --workspace --all-targets      # must be silent
cargo test --workspace                      # ~6100 tests, about an hour here
cargo build --release -p primitive_client
cargo test -p primitive_client --lib scenario::   # the game, played by a script
pwsh tools/checks/golden_frames.ps1 --check       # 832 pictures against engine_gates/golden.txt
.\package.ps1 -Zip                          # dist\Primitive-<version> and the zip
```

**The two gates.** `engine_gates/wire_bytes.txt` holds one message of
every kind as bytes: a protocol change that was meant goes with a bump of
`PROTOCOL_VERSION` (with a doc paragraph saying what the new number adds)
and `WIRE_BYTES_BLESS=1 cargo test -p engine_gates --test wire_bytes`. Two
branches that each bumped the protocol meet at merge as two numbers: the
second one in takes the next. `golden.txt` is a SHA-256 of every picture
`golden_frames.ps1` draws; it needs `client_settings.toml` beside it, and
`--check -Keep <dir>` leaves the pictures to look at. **A changed frame is
looked at before its hash is rewritten** -- new blocks in a generated forest
or a new row in a list explain a frame, an unexplained one is the bug. In a
worktree the two `gpu/prints_*` frames always differ, because the owner's
uncommitted `assets/textures/furniture/bronze.png` is in the main checkout
only.

**The site and the wiki.** The player wiki is written here (`wiki/`, four
languages, links with `.html` so it opens from a folder). The site is a
separate repository, `C:\projects\web\primal site` (branch `gh-pages`,
https://boobser1488.github.io/Primitive-site/); `python -I
tools/sync_wiki.py <this repo>/wiki` there copies the wiki in and takes
`.html` out of its links (`tools/clean_urls.py`). Commit there with
`-c user.name=Primitive -c user.email=primitive@primitive.invalid`: that
repository has no identity of its own.

**Building fast, and measuring a build.** A plain `cargo build` carries
line tables only -- file and line in every panic, no variables
(`CARGO_PROFILE_DEV_DEBUG=2` for a debugger, `=0` for agents, faster
still). For a picture or a look at the game at speed use
`--profile quick` (thin LTO, `target/quick/`): half the time of
`--release` after a one-line change, and the same picture; `--release`
is for packages and frame measurements. `cargo build --timings` writes
`cargo-timings/cargo-timing.html` into the target directory -- the first
thing to read when a build gets slower; a clean build's critical path is
naga -> wgpu-hal -> wgpu-core -> wgpu -> the client. The Android `.so`
is made only by `package-android.sh` (`cargo rustc --crate-type
cdylib`). A fast linker and `sccache` were measured and gave nothing
here (`.cargo/config.toml` says why). On a machine shared with other
builds the same build varies by a fifth: measure before and after as
interleaved pairs and write the load down.

**Every release must pass the scenarios.** `primitive_client/src/scenario/`
starts a real in-process server with the anticheat on, connects the real
client state (chunks, physics, mining, screens, mesher) without a window,
and plays what a player does -- climbs a staircase, walks into a rack, swims
out of a pool, works an anvil, dies in a rucksack -- asserting on what a
player would see and feel. They exist because every unit test passed while
the player found a staircase that lifted a whole block and stakes that
slowed nobody. A new mechanic gets a scenario; a bug a player finds gets one
first. `PRIMITIVE_SCENARIO_SHOTS=<absolute dir>` writes PNGs of what a
scenario looked at through the real renderer.

**A scenario's time is its frame counter, and the server's ticks come
from it** (`RunOptions::ticks_by_hand`). That is not a detail: the server
used to tick on its own 20 Hz wall clock while the client counted frames,
so on a machine with a few builds on it the world aged three times as
fast as the player did and one to five scenarios out of seventy went red
per run, never the same ones. The only thing still measured by the wall
is the *floor* under a frame -- never shorter than a sixtieth of a second
-- because the anticheat bills a player by `Instant::now()` and a harness
running faster than the wall would be corrected for speed. Two scenarios
want the wall on purpose (the phone in a pocket, the computer asleep) and
say so.

**Measuring, not guessing.** The game benchmarks itself:

```
PRIMITIVE_AUTOSTART=<world in saves/>   open straight into a world
PRIMITIVE_BENCH=<seconds>               run, then exit
PRIMITIVE_SHOT=<path> PRIMITIVE_SHOT_AFTER=<seconds>    write a PNG and carry on
PRIMITIVE_AUTOCONNECT=<host:port>       join a server straight away
PRIMITIVE_TEST_SPAWN=<x>,<z>            put a new player of any world there
                                        instead of the plaza or the spawn search
PRIMITIVE_DEBUG_PANEL=0                 keep the F3 panel off the screen (the
                                        console line still prints)
PRIMITIVE_GRAIN=<blocks>                how tall the landforms' fine relief
                                        stands; 0 draws the ground as it was
                                        before it had any, which is the
                                        "before" of a before-and-after
PRIMITIVE_MENU=<screen>                 open the menu on worlds, new_world,
                                        servers, settings or credits
PRIMITIVE_MENU_ROLL=<n>                 stand the menu's backdrop on the same
                                        place every launch, for a before and
                                        after of one picture
PRIMITIVE_PACK=<page>                   open the pack on body, pack, rucksack
                                        or learn two seconds into the world
PRIMITIVE_TRACKS_LAID=<n>               lay up to n footprints of every shape
                                        and age on the soft ground either side
                                        of the first player, once, and print
                                        how many: the bench's and the
                                        photograph's trampled snowfield
PRIMITIVE_IME_TYPE=<text>               type <text> into a new world's name,
                                        the way an input method commits it,
                                        and create the world
PRIMITIVE_EYE_DRIFT=<dx>,<dz>           carry PRIMITIVE_EYE along at so many
                                        blocks a second: streaming measured
                                        on the move, the same ground every run
PRIMITIVE_CPU_SPLIT=1                   a [cpu] line beside [F3]: the frame's
                                        own `sim` phase by phase, and what the
                                        mesh dispatch spent copying
PRIMITIVE_SEASON_DAY=<0..40>            open the world on that day of the year
                                        (spring 0..10, summer 10..20, autumn
                                        20..30, winter 30..40), the hour kept:
                                        the server's clock, so the snow line
                                        and the cold come with it. Forward
                                        only, and saved with the world -- use
                                        a world kept for photographs
PRIMITIVE_SNOW_LAYERS=<0..8>            snow round the players up to that many
                                        eighths and hold it there: the sky
                                        snows while it grows, a step every
                                        twelve seconds and a cell at a time
                                        (four eighths in about a minute and a
                                        half), never more than the snowfall's
                                        budget a tick, and saved with the
                                        world like any snow. 0 clears it at
                                        once
PRIMITIVE_EDITION=<waves|catchments|globe>  the generator a *new* planet world
                                        is made in; the ball (globe) without
                                        it, `catchments` for the cylinder
                                        beside it. An old world keeps its
                                        origin file's
PRIMITIVE_SHOT_EVERY=<seconds>          with PRIMITIVE_LOOK_SWEEP="<n>x0", a
                                        shot every so many seconds rather
                                        than every frame: a time-lapse for
                                        ffmpeg (shot.000.png, shot.001.png...)
```

`sim`, `encode` and `present` add straight onto the GPU's time now, because
the frame waits for the card before it starts (`GraphicsState::acquire`):
a tenth of a millisecond out of the CPU's part is a tenth off every frame.
`[cpu]` is where that tenth is found, without a profiler -- this machine has
none and a phone never will. The `[F3]` line's `shadow pictures/s
main/near` counts how often the sun's two shadow pictures were retaken; the
near one carries no GPU marks, so its cost hides in `wait` and the count is
how it is seen.

The bench world is not still: animals wander in and out of it on the
server's clock, and one walking near the player retakes the shadow picture
thirty times a second (`entities=` and `shadow pictures/s` say when). Compare
runs with the same animals in them, or seconds without any.

**The frame-cost switches** (`engine/opt.rs`), one per hypothesis, so that a
run with one and a run without it differ in exactly one thing. They exist
because a phone cannot be driven: a setting that can only be reached through
a menu cannot be measured on a device unattended.

```
PRIMITIVE_OPT_TRILINEAR=0         back to the point-sampled minification the
                                  game had before an Adreno 710 said it was
                                  free (14.37 ms against 14.40); on by
                                  default now, magnification still nearest
PRIMITIVE_OPT_MIP_BIAS=-0.5       the terrain fetch asks for a sharper mip
                                  level; compiled into the shader, so it
                                  costs nothing per fragment
PRIMITIVE_OPT_ANISO=4             overrides the anisotropy setting
PRIMITIVE_OPT_RESOLUTION=50       overrides the resolution scale, in per cent
PRIMITIVE_OPT_LOD=4               overrides where the coarse bands start, in
                                  chunks; 0 is the simplification off
PRIMITIVE_OPT_VIEW=8              overrides the render distance, in chunks
PRIMITIVE_OPT_NO_TEXTURE=1        the terrain's atlas fetch, ablated
PRIMITIVE_OPT_NO_MOTTLE=1         the per-block shade and the screen
                                  derivative that fades it, ablated
PRIMITIVE_OPT_NO_LIGHT=1          the beam, the fill, the floor and the
                                  occlusion, ablated
PRIMITIVE_OPT_NO_FOG=1            the fog ramp and the aerial perspective,
                                  ablated
PRIMITIVE_OPT_DEPTH16=1           a 16-bit depth buffer instead of a 32-bit
                                  float one — a third less tile memory a
                                  pixel, at the price of a decal standing
                                  further off its surface. Measured at
                                  0.31 ms and left off: it does not pay for
                                  what it costs on this device
PRIMITIVE_OPT_CHEAP_LIGHT=1       the light's arithmetic, ablated, while
                                  the four varyings it reads are still read
                                  — set beside NO_LIGHT it says whether the
                                  cost is arithmetic or interpolation
PRIMITIVE_OPT_BLOCK_SHADE=1       the blocks' own shade on whatever the
                                  settings say (`=0` off) — the way to see
                                  on a phone the picture its default takes
                                  away
PRIMITIVE_OPT_CLOUDS=volume       the clouds marched as a volume (`=flat` the
                                  cheap deck) whatever the lighting step and
                                  the device would choose (`engine::clouds`;
                                  GLES draws the deck): the two priced
                                  against each other on one device
PRIMITIVE_OPT_CLOUD_SCALE=2       the volume marched at a half of the frame
                                  each way (1..8) instead of a quarter
                                  (`clouds::MARCH_SCALE`); the F3 line's
                                  `clouds` stage is what it costs
PRIMITIVE_OPT_CROWN_INSIDES=1000  see-through crowns keep the faces between
                                  their own leaves to the edge of the world,
                                  as ULTRA drew them before
                                  `lod::CROWN_INSIDES_CHUNKS` (six)
PRIMITIVE_OPT_CUTOUT_PREPASS=3    the cut-out within 3 chunks lays its depth
                                  down first and is shaded over it, once a
                                  pixel. Measured as no gain on a GTX 1050
                                  Ti; there for a tile-based GPU to answer
PRIMITIVE_OPT_HAZE=1              the heat haze drawn at that strength over
                                  the ground whatever the air, the hour and
                                  the setting say (`=0` never): the haze
                                  pass priced in any world, since nothing
                                  is hot in the bench world at its hour
PRIMITIVE_OPT_OWN_FIGURE_NEAR=0   the player's own breathing figure retakes
                                  the main shadow picture again, not only
                                  the near one (`NearCache::figure_due`)
PRIMITIVE_OPT_ENTITY_WATCH=0      the shadow picture retaken for animals
                                  that are there rather than ones that moved
PRIMITIVE_OPT_SUN_CURSOR=0        the sun's rays look the chunk up again at
                                  every cell (`BlockCursor`)
PRIMITIVE_OPT_SIPHASH=1           the client's chunk map back on SipHash
                                  (`ChunkHasher`)
PRIMITIVE_OPT_READOUT_EVERY_FRAME=1  the F3 page built on every frame the
                                  stats are on, as benches paid for it
PRIMITIVE_OPT_SEASONS=0           summer's pictures in every month: the
                                  turf and the crowns as they were before
                                  `engine::year` turned them
PRIMITIVE_OPT_TWIGS=1             a bare crown drawn as crossed twig planes,
                                  as tried and taken back, not a cube of its
                                  thinned winter picture
PRIMITIVE_OPT_DRIFT_LIT=0         the snow in a plant's cell lit flat by its
                                  own cell, as before it was lit like a
                                  layer of snow (the brighter patch by grass)
PRIMITIVE_OPT_SNOWED_TURF=0       a turf's side under snow as it was: the
                                  season's picture and the cut's fringe
PRIMITIVE_OPT_WATER_LOOK=0        the water as it was before it was a surface
                                  over a volume: one window looked into and
                                  along, the sky at three tenths and out of
                                  the alpha (the water lid in shader.wgsl)
PRIMITIVE_OPT_TURF_LIPS=1         the mat of turf a sixteenth proud over
                                  every open cut, with its strands a texel
                                  thick hanging from it (`mesh::TurfLip`):
                                  the small 3D cubes along the edges of
                                  blocks the owner asked to be rid of
PRIMITIVE_OPT_MIRROR=full         the water's mirror at quarter, half or
                                  full of the frame's pixels (or 4, 2, 1)
                                  whatever the setting says: the mirror
                                  step of the reflections priced on a
                                  phone (`reflection::MirrorResolution`)
PRIMITIVE_OPT_BLOCK_SHINE=1       ice and worked metal mirror the water's
                                  copy of the screen whatever the row
                                  БЛЕСК БЛОКОВ says (`=0` never); only at a
                                  water step that copies the screen
                                  (`engine::shine`)
PRIMITIVE_OPT_SUN_SPARE=0         the sun's step retaken whole on the frame
                                  it comes, as before, and no spare texture
                                  made: the step taken ahead in strips
                                  (`shadow::ShadowCache`) is for pictures
                                  of 4096 and up, never on Android, and
                                  costs a second picture (256 MB at 8192)
PRIMITIVE_OPT_NEAR_SPARE=0        the near picture retaken whole on the
                                  step's swap frame, with the main one's
                                  spare still on: the two spares priced
                                  apart from one binary (64 MB more)
```

**With shadows on, the four `NO_` switches measure nothing.** The terrain is
then drawn by the `_shadowed` entry points (`fs_solid_shadowed`,
`fs_cutout_shadowed`), which the ablations do not reach: on the GTX 1050 Ti
with soft shadows every one of them read 4.20-4.24 ms against 4.21 stock.
Turn the shadows off to use them. With shadows on, the shadows themselves
are the thing to price: off, the frame's GPU time went 4.21 ms to 2.82 --
the map pass 0.38, and what reading it costs the cut-out (0.67) and the
solid pass (0.34).

The four `NO_` switches make the picture wrong on purpose: they are
instruments, not settings, and they exist because the device said shading is
58% of the solid pass while `PRIMITIVE_SPECKS=1` — which takes *all* of it
away — cannot say which part. Each is a constant compiled into the shader, so
an unset build is byte-for-byte the shader that was there before.

The last three change nothing about how the game draws. They are there
because "is this pass paying for pixels or for triangles?" is answered by
halving the pixels and reading the stage line, and then by halving the
triangles two different ways and reading it again.

A build with any of them set prints one `[opt]` line at startup, so a
measurement taken off a device says on its face which build it came from.
The `[F3]` line carries `detail=fine/coarse/coarser` — how many loaded
chunks were meshed at each level — because a switch that reached the mesher
and one that did not looked identical from outside the device.

**The fragment shader's own share needs no new switch**: `PRIMITIVE_SPECKS=1`
already replaces the terrain's fragment shader with one flat colour a face
direction — no texture fetch, no light, no fog — while the vertex shader and
every triangle stay exactly as they were. The gap between its `solid` stage
and a stock one is what the shading costs, and everything left is geometry.
(It also leaves the sky out and clears to white, which is what it was written
for; neither touches the solid stage's time.)

**Where the frame goes, on an Adreno 710.** Shading, not geometry: the speck
hunt takes the solid pass from 14.10 ms to 5.80 at the same 255 thousand
triangles, while halving the triangles buys 0.9 ms. So about 5.8 ms is
geometry and about 8.3 is per-fragment work — and the first three rounds of
switches were all pulling on the smaller half. The four ablations price the
larger one at 1.87 (the blocks' own shade), 2.18 (the atlas fetch), 2.63 (the
light) and 1.06 (the fog), which adds to 7.74 of the 8.31: **the work is
spread, and no one change wins it back.** There is no overdraw to blame
either — with a flat fragment shader, a quarter of the pixels cost the same
as all of them.

Where it ended: the solid pass 14.10 ms to 12.19, the frame 18.7 to 16.7, 53
fps to 60 — most of it from making the blocks' own shade a setting, which
took the screen-space derivative that faded it along too and left the whole
of the light costing 0.54 ms where it had cost 2.63.

What a fragment still computes that a vertex could have is close to nothing:
the one term that was moved out to the vertex had to be moved back, and
`shade_lit_sky` carries the test that caught it.

**What the Adreno 710 has already answered** (the `bench` world, the player
standing, 55 s a mode, restarted between them). Two of these switches are
gone because the answer became the game — trilinear filtering, and the main
pass no longer storing a depth buffer nothing can read — and one is gone
because it lost: a depth prepass costs 17.04 ms against 14.40, for the
reason written beside the solid pass in `renderer.rs`. Half the resolution
took the pass down 22% at the same triangle count, so the pass is *part*
fill after all, not pure geometry; `engine/lod_bands_repro.rs` is where the
triangles turned out to be.

`PRIMITIVE_IME_TYPE` is the Android text path checked without a person: it
hands the platform's editor a string exactly as GameTextInput would and then
the game's own mirror has to notice it, filter it and fill the field. On a
device the variables go in `primitive.env` in the app's own directory —
`adb shell run-as com.primitive.game` — because an activity started by the
system has an environment nobody chose.

These are not conveniences. **A phone cannot be driven**: MIUI refuses
synthetic input outright, so every menu tap on a device under test is a tap
a human has to make. Anything that has to be verified on Android has to be
reachable from the environment, or it cannot be verified unattended at all.
When something is not reachable that way, the fix is another hook, not a
hand-run experiment nobody can repeat.

With `debug_overlay_on_start = true` it prints one `[F3]` line per second:
fps, frame avg/p95/p99, per-pass GPU times, draw calls, culled chunks, and
where the frame's own milliseconds went. **`vsync = true` caps the frame rate
and hides everything — turn it off while measuring and put it back.**

`ui/snapshot.rs` renders interface screens without a GPU, which is how a
layout change is checked without a phone in your hand.

No change to performance lands without a before-and-after from the same
conditions. "It should be faster" is not a measurement.

## Android

```
./package-android.sh                # release APK in dist/
./package-android.sh --debuggable   # optimised, but `adb run-as` works
```

No Gradle: `aapt2`, `javac`, `d8`, `jar`, `zipalign`, `apksigner`. The game is
a `cdylib` loaded by **`GameActivity`**; `android_main` is in `lib.rs`.
The script asks for the `cdylib` itself (`cargo rustc --crate-type
cdylib`); the manifest says `lib` only, so a bare `cargo build --target
aarch64-linux-android` makes no `.so`.

There is Java in the package now, and it is the smallest amount that would
do. It used to be `NativeActivity` and no Java at all, and that could not be
typed in: a NativeActivity's content view has no `InputConnection`, so the
input method describes the editor as `TYPE_NULL` and sends it *keycodes* —
and there is no keycode for `щ`, in a game that ships in Russian with a font
declaring three alphabets. `GameActivity` carries GameTextInput and the text
arrives whole. What that costs is `android/games-activity-2.0.2-classes.jar`
(Google's, unmodified) and eight small shim classes under `android/java`,
dexed together by `d8`. Read `android/README-games-activity.txt` before
touching any of it — especially the part about the version not being a
choice.

Things learned the hard way, all of them documented at their site:

- Assets go in with `jar`, never `aapt2 -A` — aapt2 on Windows writes
  backslashes into entry names and then nothing loads.
- `libc++_shared.so` must be shipped; `oboe` needs it and its absence is an
  app that installs and dies in `dlopen`.
- The wgpu surface cannot exist before Android has a window: the loop is
  pumped until `Resumed` first, and therefore pumped for the rest of its life.
- `Suspended` is the last warning there is. The world is saved there.
- winit 0.29's Android `set_ime_allowed` is an empty function **and its
  `KeyEvent.text` is always `None`**. Neither matters any more and both are
  still true: the keyboard is raised with `AndroidApp::show_soft_input`, and
  the text comes from `AndroidApp::text_input_state` — the input method's own
  copy of the field, polled once a frame while a field has focus. See
  `platform::Window::ime_owns_text` for why a phone has two copies of one
  text field and how they are kept in step.
- **The GameActivity versions are a chain, not a preference.** winit 0.29
  depends on `android-activity` 0.5, which vendors GameActivity 2.0.2, which
  is the `.aar` whose classes have to be in the package. Mixing versions
  builds, installs, launches, and dies in `RegisterNatives`.
- **`hasCode="true"` and the dex are one thing.** Either without the other is
  `ClassNotFoundException` on launch — and the real cause hides in a
  *suppressed* exception under it, which is where an afternoon went.
- The launch component changed with the activity, twice:
  `com.primitive.game/com.primitive.game.PrimitiveActivity` now (the
  manifest's own subclass). `am start` against the old
  `com.google.androidgamesdk.GameActivity` or `android.app.NativeActivity`
  says the class does not exist, which reads like a broken install rather
  than a stale command line.
- **`package-android.sh` finds the signing key beside the repo it runs in**,
  so in a git worktree it would make a new one and `adb install -r` would
  refuse the build. Copy `android-debug.keystore` from the main checkout in
  first (it is git-ignored), and delete the copy after.
- **MSAA 4x costs the Adreno 710 about ten frames a second** (45 fps against
  57 at 1x, solid pass 17.5 ms against 13.1, measured 2026-10-30): the owner's
  phone runs it, so a measurement against the figures above has to say which.
- **The event loop must block when there is no surface.** Pumping with a
  zero timeout in every state burns a whole core in the player's pocket
  (measured: 99.6% of one, sustained). It needs both the pump timeout and
  `ControlFlow` changed together, because winit takes the smaller of the two.
- **Startup must service the loop.** `android_main` doing the asset unpack,
  `GraphicsState::new` and the sound bank before the loop is ever pumped
  means Android's lifecycle commands go unanswered, the Java thread blocks
  in `onPause`, and the watchdog kills the process at five seconds. It cost
  seven ANRs in one evening.
- **The signing key lives at `android-debug.keystore` beside the repo, never
  in `target/`.** A `cargo clean` used to change the identity of every
  build, and then `adb install -r` fails with
  `INSTALL_FAILED_UPDATE_INCOMPATIBLE` — the only way out being an uninstall
  that takes the player's worlds with it. A key is not a build artefact.
- `adb shell run-as` needs a package built `--debuggable`, and that is the
  only way to read the settings file, the saves or `crash.log` off a device.

The game's stdout reaches `adb logcat -s Primitive:*`; without that
redirection an Android build says nothing at all about why it failed.

## Where things are

```
primitive_shared/src/     lib.rs re-exports every module under its old name
  world/                  worldgen.rs (+ worldgen/) fluid.rs held.rs ground.rs weather.rs season.rs ...
  voxel/                  types.rs blocks.rs packed.rs lighting.rs geometry.rs dig.rs
  plants/ fire/           garden.rs wood.rs hollow.rs opuntia.rs ... / hearth.rs pit.rs wildfire.rs
  craft/                  crafting.rs discovery.rs quality.rs butchery.rs minigame.rs tools.rs ...
    crafting/             the recipe rows, one file a station: hands.rs heat.rs forge.rs ...
  creatures/ survival/    animals.rs carcass.rs horse.rs fishing.rs ... / body.rs food.rs injury.rs ...
  items/ fight/           inventory.rs equipment.rs ... / combat.rs archery.rs arms.rs hit.rs
  building/ wire/         build.rs raft.rs rack.rs ... / protocol.rs net.rs secure.rs ...
primitive_client/src/
  engine/                 renderer.rs mesh.rs mesher.rs texture.rs *.wgsl
  logic/                  physics.rs chunk_manager.rs entities.rs animal_model.rs
  ui/                     widgets.rs menu.rs hud.rs inventory_screen.rs lang.rs
  platform/               mod.rs winit_backend.rs android.rs touch.rs
  audio/                  bank.rs music.rs      (sound is generated, not sampled)
primitive_server/src/     lib.rs logic/ net/
assets/textures/          blocks.toml plus the pictures
tools/                    textures/ (draw_*.py, skins) models/ checks/ (golden
                          frames, ui audit, homestead shots) git/ (hooks)
docs/                     player/ (GUIDE, mechanics) modding/ engine/ release/ art/
```

Each folder's `mod.rs` says what its modules settle. A module's tests are
in `foo_tests.rs` beside `foo.rs` (`#[path]`), in all three crates; a short
test module stays inline.

`CHANGELOG.md` is written by hand, in prose, and explains mechanisms rather
than listing changes. It is the best history of *why* this code looks like
this. `docs/player/GUIDE.md` is the player-facing manual.
