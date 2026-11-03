# The planet as a ball: the plan

Owner, 2026-11-02: «делай» on "the planet is a cylinder, not a ball: there is as
much ground at the poles as at the equator, the polar regions are
disproportionately large, the latitude belts are straight lines".

## The complaint in numbers

On the cylinder the ground poleward of 66° is 26.7% of the planet; on a sphere
it is 8.6%. Poleward of the 76° cap it is 15.6% against 3.0%. Walking round the
70th parallel takes as long as walking round the equator; on a sphere it takes
34% of that.

"Latitude belts are straight lines" is true of every flat-grid option, because
latitude depends on z alone. What makes belts wavy on Earth is land and sea:
that is the ocean gyres' work (`worldgen-climate`), not the planet's shape.

## Three options weighed

**(a) Parallels of their true length on a flat grid (a sinusoidal
projection). Chosen.**

- Every chunk row is a ring of `P(cz) = C·cos φ` blocks, rounded to a chunk.
- Up stays +y, every block stays a block, and grid north stays −z.
- The planet-scale slow fields are read on the sphere; the local fields are
  read on the grid.
- The ground near home is true. Far from home, continents lean on the walked
  map: the shear is λ·sin φ, where λ is the longitude from home in radians. On
  a Small planet it shows beyond about 4 km at 45°.
- **The seam.** One cut runs from pole to pole and has to lie under the sea.
- **The poles.** A ring never goes below `P_MIN = 4096`. That leaves an ice
  tube in the last 652 blocks round each pole, more than twice the widest view,
  so no player can see the back of their own head.
- **Cost.** About 25 files of wrap call sites, plus a rewrite of `plates.rs`
  and of the `trunks.rs` lattice. The cost per column is essentially
  unchanged.

**(b) A cube-sphere: six flat faces glued at their edges. Rejected.**

- Twelve edges turn the horizontal frame by 90°.
- Eight corners, where only 270° of ground meet, sit in temperate country at
  about ±35°.
- Every oriented block, every yaw in the protocol and every neighbour lookup
  would have to be rotated across faces.
- More than 100 files and months of risk. The reasons `planet.rs` gives for
  rejecting a true sphere hold in full.

**(c) Keep the cylinder and remap latitude to equal area (z = R·sin φ).
Rejected.**

- It swaps a lie about area for a lie about shape: 1/cos²φ, 8:1 at 70°.
- Every edition is kept forever, so it cannot ship as a stepping stone.

## The three decisions under (a)

1. **Rings per chunk row in deterministic arithmetic.** A polynomial in plain
   float operations, never the platform's `cos`. A Windows server and an
   Android client must agree on a ring's length to the block. A test pins the
   values.
2. **Slow fields on the sphere, local fields on the grid.**
   - The slow fields are 3D noise read at (λ, φ), calibrated so their
     distribution matches the 2D fields every threshold was tuned on.
   - The projection is centred on the landing meridian, so home is never
     sheared.
3. **The seam runs through the sea, depends on the seed alone, and is stored.**
   - It is the shortest ice-to-ice path through ocean, with at least 1 km of
     sea either side.
   - Where land blocks every path, a strait is drowned in the slow fields
     before the globe is drawn.
   - The seam is written into the origin file and sent in `Welcome`.

**Old worlds.** `Edition` becomes ordered: Waves < Catchments < Globe, and
`catchments()` becomes `>=`. The older editions keep their cylinder to the
block, and an origin file without an edition still reads as Waves.

## Steps

Each step lands with clippy silent, every test green, and every changed golden
frame looked at before it is re-hashed.

0. **`globe-measure`** — tools only:
   - the land share per latitude band;
   - a shear map;
   - a seam census over 100 seeds and 4 sizes;
   - baseline costs.
1. **`globe-rings`** — `bad_engine_core::wrap::Wrap` learns rings per row, and
   every wrap call site is threaded with z. The plane and the cylinder stay
   bit-identical. It ships unused.
2. **`globe-generator`** — after `worldgen-valleys`, `worldgen-climate` and
   `worldgen-ice-fire` are merged:
   - `Edition::Globe`, reachable only through `PRIMITIVE_EDITION=globe`;
   - the slow fields on the sphere;
   - plates on the sphere: spherical Voronoi rifts, and drift as rotation
     about Euler poles;
   - trunks and gyres on a latitude-longitude lattice;
   - the polar cap and tube.
3. **`globe-seam`** — the sea path, the drowned strait, and the local fields
   read round the ring from the cut.
4. **`globe-server-wire`** — the origin file and `Welcome` carry the seam
   (protocol bump), the anticheat gets a z border, and the landing search runs
   on the sphere. Scenarios.
5. **`globe-client`** — the orbit globe and the chart tell the truth about
   area, and the new-world form gets its line.
6. **`globe-default`** — Globe becomes the newest edition; CHANGELOG, GUIDE and
   wiki.

**For the worldgen branches in flight**, so that porting them is a change of
function and not a hunt through the code:

- gate through `self.catchments()`, never through `edition == …`;
- read latitude only through `degrees_north`;
- give grids in degrees, not in fractions of a lap.

## Tests (sentences)

- `a_ring_is_as_long_as_its_parallel_to_a_chunk`
- `the_rings_shrink_toward_both_poles_and_never_below_the_least_ring`
- `a_rings_length_is_the_same_number_on_every_target`
- `the_least_ring_is_wider_than_twice_the_farthest_view`
- `a_block_and_the_same_block_a_ring_over_are_one_block_in_every_row`
- `a_position_sent_from_across_the_seam_lands_beside_the_player_in_its_own_row`
- `a_plane_and_a_cylinder_wrap_exactly_as_they_did`
- `every_older_edition_draws_its_chunks_to_the_block_as_before`
- `an_origin_file_without_an_edition_is_still_waves`
- `the_sphere_read_slow_fields_keep_the_planes_distribution`
- `the_share_of_the_planet_poleward_of_sixty_six_degrees_is_the_spheres`
- `the_seam_runs_from_ice_to_ice_under_open_water`
- `no_land_stands_within_a_kilometre_of_the_seam`
- `the_polar_tube_is_ice_from_wall_to_wall`
- `the_great_rivers_on_the_sphere_lattice_all_reach_the_sea`

Scenarios:

- `walking_east_round_the_eightieth_parallel_comes_home_in_a_fifth_of_the_equators_walk`
- `a_raft_crosses_the_seam_and_its_rider_never_jumps`

## Measurements

All before and after, on the same machine, with the load written down:

- milliseconds per chunk;
- the overview, `landed_near` and trunk-lattice times, and the memory of the
  per-world tables;
- histograms of the slow fields, 2D against sphere, at every threshold that
  matters;
- the land share per latitude band;
- the seam census;
- the shear at the farthest land on Small;
- golden shots standing on the seam and in the tube.

### Step 2a, 2026-11-03 (`globe-generator`)

Step 2 split in two. **2a is the geometry and the slow fields**; 2b is the
rest of the generator's planet-scale structure.

What 2a did:

- `Edition` is ordered (`Waves < Catchments < Globe`); `catchments()` is
  `>=`, `globe()` is new, the tile caches key the globe apart (`lap_key`),
  `Edition::for_new_worlds` reads `PRIMITIVE_EDITION`, and the origin file
  names `globe`. `Edition::NEWEST` is still `Catchments`.
- In the Globe edition `WorldGen::wrap()` is `Wrap::rings`, and x is
  longitude scaled by the row's ring from the landing meridian
  (`planet::longitude_lap`). The landing meridian's own longitude is its
  column over its row's ring, so a landing found with the origin at nought
  wakes the player in the country the search read; a found x is not taken
  round the equator's lap on a globe (`landed_x`). For the same reason
  `clear_of_region_borders` moves a globe's origin along its row only.
  Moving it to another row would move the slow fields under it, by
  kilometres on Small. A z border under the origin costs the spawn search
  a second region.
- Every `far_field` (weather, rain, rolling, landform, range country,
  upland, belts, branches) is three-dimensional noise on the ball
  (`Lap::far_on_ball`), times `BALL_GAIN = 1.361`: a slice of 3D Perlin
  noise has 0.73 of the 2D field's spread (0.3132 against 0.4263, 300 000
  samples each). The plates and the gyres take their longitude from
  `longitude_lap`; the rain shadow walks upwind on the ball.
- Local fields stay on the grid.

Old worlds: the first edition's prints and the Catchments edition's prints
(taken at 90a0a0e2, before the change) both hold
(`every_older_edition_draws_its_chunks_to_the_block_as_before`).

**Distribution, cylinder against ball** (10 seeds, Small, 1 500 samples a
seed, latitudes -70..70, `the_sphere_read_slow_fields_keep_the_planes_distribution`):

| threshold | cylinder | ball |
|---|---|---|
| basin > 0 (land) | 37.69% | 37.69% |
| highland > 0.5 | 43.77% | 40.59% |
| highland > 0.62 | 18.31% | 15.73% |
| weather < 0 | 52.22% | 53.45% |
| rain < -0.34 (`SAND_SEA.0`) | 11.08% | 10.07% |
| rain < 0 | 50.45% | 50.35% |
| rain > 0.35 | 9.92% | 11.13% |
| sand > 0.05 (`SAND_DESERT`) | 2.84% | 2.98% |
| sand > 0.35 (`SAND_BARE`) | 2.02% | 2.13% |

The basin is the plates' and reads the same longitudes, so it matches
exactly. The highland is three points under. It is the one field built
from bands round a contour (the belts and branches), and the gain matches
spread, not the shape of the tails. That is inside the test's allowance (a
fifth of the share). Not yet looked into.

**The share poleward of 66 degrees** (seed 1, Small): 8.6% of the globe's
ground, as on a sphere. Of the land (the ice counted), 13.4% on the globe
against 37.4% on the cylinder.

**Maps** (seed 1, Small): `target/globe/step2a/overview_catchments_seed1.png`,
`overview_globe_seed1.png` (both latitude-longitude), and
`walked_globe_seed1.png` (the globe as the walked grid lays it, the
landing meridian in the middle). What they show:

- the continents in the same places, since the plates still lie in the
  lap's flat coordinates;
- the climate and the ranges reshaped on the ball;
- the sinusoidal outline of the walked map;
- **a step in the polar cap's edge at the meridian opposite home**. The
  cap's wander and every local field are still periodic in the equator's
  lap and not the row's ring. That is the seam (step 3).

The arcs in the globe's deserts are the overview sampling the dunes (160
blocks) every 91·cos φ blocks: aliasing in the picture, not ground.

**Cost, not settled.** Eight home chunks of `planet_only` seed 11, timed
on a second pass with the tables built, in a debug build: 3.4 ms a chunk
on the globe against 1.6 on the cylinder (an earlier run gave 10.3 against
7.5 at the two worlds' own landings). The same chunks carry different
ground once the slow fields move, so this is not yet a like-for-like
figure. The first 2b task is a `--profile quick` measurement of the same
ground: the globe adds a `longitude_lap` to every `planet_continents`
call, which `trunks` and `volcanoes` make for each column.

**Left for 2b:**

- plates on the sphere: spherical Voronoi rifts, and drift as rotation
  about Euler poles (the pieces are still ellipses in lap fractions);
- the great rivers' trunk lattice (`trunks.rs`) and the gyres' grid
  (`gyres.rs`) on a latitude-longitude lattice: the gyres read the
  longitude now, but their cells are still `CELL_DEGREES` of the
  cylinder's lap;
- the polar cap and the tube: the cap's edge wander (`cap_edge`) on the
  ball, and ice from wall to wall past `P_MIN`;
- the landing search on the sphere (step 4 lists it), and step 3's seam.

### Step 1, 2026-11-03 (`globe-rings`)

`Wrap::rings` and `Row` are in `bad_engine_core::wrap`; every call site takes
the row of the thing it moves. Nothing builds a globe yet. What the numbers
came to:

- The tube on Small is 41 rows, 656 blocks round each pole, once the rings
  are rounded to a chunk (the plan's 652 is the unrounded parallel).
- Adjacent rows differ by up to about `2π·16·sin φ` blocks: 70 at 45° on
  Small, so at the date line two neighbouring rows meet seventy blocks out
  of step. That is the seam's shear, and why it must lie under the sea.
- Pinned rings (Small): row 341 is 56 752, row 512 is 46 304, row 682 is
  32 784, row 921 is 10 256; Earth row 563 558 is 6 269 136.

### Step 0, 2026-11-03 (`globe-measure`, off `tfc-worldgen-2`)

`globe_measure_tests.rs`, every test ignored, run with `--profile quick` on
the 1050 Ti machine with two or three other agents building beside it, so
the times are good to a fifth at best. The text and the picture are in
`target/globe/`.

**Land share by band, cylinder** (seeds 1-3, 360 x 180 overview). The ice
cap counts as land, which is why 80-90 is 86-92%.

| band | Small: land in band | Small: share of all land, cylinder / ball | Earth: share, cylinder / ball |
|---|---|---|---|
| 80..90 N | 86% | 10.5% / 1.5% | 10.7% / 1.5% |
| 70..80 N | 51% | 6.3% / 2.8% | 6.0% / 2.7% |
| 60..70 N | 32% | 3.8% / 2.8% | 3.8% / 2.8% |
| 40..50 N | 44% | 5.4% / 6.6% | 5.1% / 6.4% |
| 0..10 N | 46% | 5.7% / 9.8% | 5.8% / 10.2% |
| 60..70 S | 21% | 2.5% / 1.8% | 3.2% / 2.4% |
| 70..80 S | 50% | 6.1% / 2.6% | 8.1% / 3.6% |
| 80..90 S | 92% | 11.3% / 1.6% | 11.2% / 1.7% |

Land poleward of 66 degrees (seed 1): **37.5% of the land on the cylinder,
10.9% as the same land would weigh on a ball**. The planet as a whole is
26.7% against 8.6% (above); the land is worse, because the polar ice is
counted as land.

**Shear of option (a) on Small** (seed 1, home at 33.8 E,
`shear_small.png`, a dark line every 15 degrees of lean): the farthest land
leans 179 degrees; of the land 70% leans over 15 degrees, 49% over 30 and
33% over 45. At 45 N a lean of 10 degrees is reached 1.8 km from home. The
ground a player walks in an evening is true; a continent on the far side of
the planet is drawn on its side.

**Seam census** (5 seeds a size; the sea eroded so that every cell of the
path has 1 km of sea round it, or one whole cell where a cell is wider than
a kilometre; 4-connected, x closed round the lap, free in the caps
poleward of 76 degrees):

| size | cell | open seam without a drowned strait |
|---|---|---|
| Small | 0.18 km | 5 of 5 |
| Medium | 1.46 km | 5 of 5 |
| Large | 11.7 km | 5 of 5 |
| Earth | 111 km | 5 of 5 |

No seed needed a strait. On Large and Earth the grid is coarse, so a
channel narrower than a cell is missed and one cell either side is stricter
than a kilometre. The answer holds in both directions. The drowned strait
remains a fallback that the census has not yet needed. Ten seeds a size did
not fit in fifteen minutes: the Earth's overviews and lattice are slow.

**Baselines** (seed 1337, quick profile):

| | Small | Earth |
|---|---|---|
| `landed_near` | 0.00 s | 0.07 s |
| trunk lattice (`drainage_fresh`) | 1.34 s | 19.2 s |
| a chunk, 16 round the spawn | 19 ms | 39 ms |
| overview 360 x 180 | 1.4-1.6 s | 3.5-4.6 s |
