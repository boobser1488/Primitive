# Baseline before the engine moves

Measured 2026-10-25 on `content-1.5` at `47b6627b` (the plan's commit; no
engine code moved yet), headless -- no window, no game launched. Every step
of `docs/engine/bad_engine_plan.md` that touches the mesher, the light or the block
table (6 and 9 above all) measures again **the same way, on the same
machine**, and puts its before-and-after beside these. A number here is not
a threshold for a test: it only means something next to a number taken the
same way, which is why the way is written down.

## The machine and its load

GTX 1050 Ti desktop, 4 logical cores, 16 GB. At the start of the
measurement: CPU load 6%, 6.7 GB free, no `cargo`, `rustc` or game process
running (another agent shares the machine and was between builds). The
CLAUDE.md rule holds: on a machine shared with other builds the same build
varies by a fifth, so a later comparison is made as interleaved pairs with
its load written down.

## The mesher and the light

`--profile quick` (thin LTO; CLAUDE.md: the same code as `release`, half the
build), the test binaries run directly, one thread, each run twice -- both
runs given:

```
cargo test -p primitive_client --lib --profile quick -- \
    bench_meshing how_long_meshing_takes where_the_triangles_are --ignored --nocapture --test-threads=1
cargo test -p primitive_shared --lib --profile quick -- bench_lighting --ignored --nocapture --test-threads=1
```

| what | probe | run 1 | run 2 |
|---|---|---|---|
| mesh, one built chunk (surface, pond, caves, two trees) | `mesh::bench::bench_meshing` | 3.129 ms | 3.137 ms |
| light flood-fill, the same chunk (`compute_isolated`) | `bench_meshing` | 0.252 ms | 0.244 ms |
| neighbourhood fill | `bench_meshing` | 0.047 ms | 0.044 ms |
| mesh, an all-air chunk | `bench_meshing` | 0.054 ms | 0.055 ms |
| mesh, 64 generated chunks (seed 1234), best of three, a chunk | `mesh::tests::how_long_meshing_takes` | 6.03 ms | 5.94 ms |
| light flood-fill, four generated chunks (seed 1337), a chunk | `lighting::bench::bench_lighting` | 0.188 ms | |

What must not move at all, whatever the milliseconds do:

- `bench_meshing`'s vertex checksum: **`107cf1123881c9e7`**, with 18030
  vertices and 27624 indices for 6366 solid cells. The mesher moving into
  `bad_engine_voxel` is the same mesher only if this is the same number.
- `how_long_meshing_takes`: **1455718 vertices** over the 64 chunks.
- `lod_bands_repro::where_the_triangles_are` (seed 1209552189, eye at
  (0.5, 83, 0.5), render distance 12):

  ```
  lod_distance = 10 chunks
            the whole disc: 1086152 tris  = fine  669090 (237 ch)  + coarse  318024 (173 ch)  + coarser   99038 ( 31 ch)
         past the fog cull:  984900 tris  = fine  662960 (233 ch)  + coarse  251620 (140 ch)  + coarser   70320 ( 23 ch)
       in view, 8 bearings:  355742 tris  = fine  245629 ( 85 ch)  + coarse   85585 ( 48 ch)  + coarser   24528 (  8 ch)
  lod_distance = 4 chunks
            the whole disc:  855774 tris  = fine  237962 ( 69 ch)  + coarse  270824 (180 ch)  + coarser  346988 (192 ch)
         past the fog cull:  757142 tris  = fine  237962 ( 69 ch)  + coarse  270824 (180 ch)  + coarser  248356 (147 ch)
       in view, 8 bearings:  277012 tris  = fine   99189 ( 28 ch)  + coarse   92433 ( 62 ch)  + coarser   85390 ( 50 ch)
  ```

## The tests

`cargo test --workspace`, dev profile (`CARGO_PROFILE_DEV_DEBUG=0`), the
client at `--test-threads=4` and the rest at 2, before the gates were added:

| binary | passed | ignored |
|---|---|---|
| `primitive_client` lib (scenarios included) | 2859 | 299 |
| `primitive_client` `tests/shaders_compile.rs` | 13 | 0 |
| `primitive_shared` lib | 1589 | 78 |
| `primitive_server` lib | 1424 | 10 |
| everything else (server integration tests, modapi, mods) | 175 | 12 |
| **the workspace** | **6060** | **399** |

One scenario, `two_friends_see_one_ostrich_on_its_nest_alike_and_it_kicks_the_one_who_came_near`,
failed once in the full client run with the machine loaded and passed alone
straight after, before anything here was written; it is counted as passing,
and a step that sees it go red again should run it alone before blaming the
move.

Step 0 adds four tests (`engine_gates`: two for the boundary, two for the
wire), so the count every later step must keep is **6064**, plus whatever
that step adds itself -- and 6064 is what the full run after step 0 gave,
the ostrich scenario among them, with clippy silent.

## The frames

`tools/checks/golden_frames.ps1` wrote 807 hashes to `golden.txt` -- 530 interface
pictures, 277 from the card -- and a `--check` straight after matched all
807: the pictures are the same from run to run, which is what a gate made
of them needs first. The two runs took 5 and 4.5 minutes on the quick
build.

## Step 6: the light through the block table

A probe of its own, because `bench_lighting` times only the isolated pass
and the step changed every way into the light:
`lighting::bench::bench_light_region` in `primitive_shared` -- 36 chunks of
seed 1337, each lit alone (`compute_isolated`), the region loaded into one
map with its seams (`load_chunk`), and 492 edits (`set_block`: shafts dug
twelve deep with a glowstone at the foot, half of them filled back in),
best of seven batches each, and an FNV hash of every light byte after the
load and after the edits. Committed before the step, so the base binary
and the step's binary run the same test. Both built `--release`, the test
executables copied out and run as eight interleaved pairs, one thread;
another agent's `rustc` was running the whole time.

| what | base (`c7b50157`) median | step 6 median |
|---|---|---|
| a chunk alone | 0.1643 ms | 0.1148 ms |
| the region with its seams, a chunk | 0.2179 ms | 0.1641 ms |
| an edit | 0.0404 ms | 0.0368 ms |

What must not move: the hashes, **`7ba2a6ba131a29c9`** after the load and
**`fe7b2a466421e909`** after the edits -- the same in all sixteen runs. They
are the light *of this terrain*: a change to the world generator or to a
block's row moves them honestly, so a later step compares its own binary
against its own base, as this one did, rather than against these numbers.
