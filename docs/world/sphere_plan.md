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

**Left for 2b:** see step 2b below.

### Step 2b, 2026-11-03 (`globe-generator`)

What 2b did:

- **The plates on the ball** (`plates.rs`, "On a globe"). The
  supercontinent's flat coordinates are read as an azimuthal equidistant
  chart about its middle, so it is a cap of the sphere. The rift walls and
  the warp are the flat ones read through the chart: one field for every
  piece, so the coasts still fit. Each piece drifts by the rotation about
  its own Euler pole that carries its seed to where the flat drift put it,
  and its turn is a rotation about its seed. The cylinder's path is
  unchanged, and its prints hold.
- **The polar cap on the ball.** Every cap noise (wander, ragged edge, pack
  fields, floes) is 3D noise on the ball (`Lap::noise_on_ball`). On a globe
  the cap's land share reads the plates' basin at the column, not the slow
  lattice's blend: the lattice lies on the walked grid, its shear flips
  sign at the meridian opposite home, and the blend stepped there. **The
  tube** past the least ring is ice from wall to wall, ramped in over the
  degree before it.
- **The gyres** measure their shores' distances and widths in degrees of
  the equator (times cos φ). That is the same as columns ∝ cos φ without
  changing the grid. Their land mask now reads the ring's column at each
  cell's longitude (a 2a bug: it read a column of the equator's lap).

**Plates, cylinder against globe** (4 seeds, Small, share of the ground,
`a_globes_plates_still_have_margins_sutures_ranges_and_rift_coasts`):

| | cylinder | globe |
|---|---|---|
| active margin | 3.77% | 3.55% |
| suture | 0.21% | 0.73% |
| ranges | 2.00% | 2.39% |
| rift-coast land | 16.77% | 22.73% |
| land | 31.99% | 40.00% |
| land poleward of 60 | 4.98% | 2.39% |

The extra land and sutures are not at the poles: poleward of 60 the globe
has less land, and no sutures in either. In -70..70 the basin's share is
37.7% against 39.1% (the distribution test). Not yet explained. A first
guess is that pieces drifting outward along great circles converge again
past 90° from the middle, where the flat lap spread them apart. Tuning
`PANGAEA` for the ball is open.

**Cost** (`globe_costs_side_by_side`, `--profile quick`, 48 chunks
scattered over ±60°, second pass):

| | trunk lattice | a chunk |
|---|---|---|
| Small, cylinder | 0.71 s | 128 ms |
| Small, globe | 0.66 s | 103 ms |
| Earth, cylinder | 4.84 s | 894 ms |
| Earth, globe | 4.60 s | 988 ms |

Most of a scattered Earth chunk is cold tiles even on the second pass:
48 places are more than the thread's tile stores keep. So the chunk
figures compare like with like, but they are not the steady-state cost.
On 64 chunks round one place the globe was twice the cylinder (40 against
22 ms) and its heights only 2.2 against 1.5 ms. The rest is the different
country in those chunks, not the globe's arithmetic. A `longitude_lap`
costs 85-90 ns against 10 on the cylinder; a plates read costs 5-9 µs in
both. The trunk lattice is not slower. Step 0's 19 s for Earth was
measured on `with_planet`, beside other agents' builds, so it is not
comparable with the 4.8 s here. The comparison is the two editions in the
one test.

**Maps:** `target/globe/step2b/` (`before_*` is step 2a). The continents
now lie on the ball: the northern one widens toward the pole on the
latitude-longitude map, as the Earth's do. The cap has no step at the far
meridian.

**Left for after 2b:**

- **The trunk lattice on a latitude-longitude lattice.** It is still
  `columns` nodes round the equator's lap, laid at columns of the lap.
  On a globe a node's column is read as a column of its row's ring, so
  past half a ring the lattice reads country at other longitudes twice.
  The way in:
  - the lattice in longitude (node X → `column_of_longitude`);
  - queries entering through `longitude_lap`;
  - each node's area times cos φ in the counts;
  - distances to a link scaled by cos φ east-west.

  It is about 1 500 lines with the geometry of a link in lap columns
  throughout, and it needs its own step, with
  `the_great_rivers_on_the_sphere_lattice_all_reach_the_sea`.
- `PANGAEA` and the drift factors tuned on the ball for the land share.
- The slow lattice itself across the far meridian. It is blended on the
  walked grid, so every slow field steps there by the shear. The cap is
  mended by reading the plates directly. The rest is the seam's (step 3).
- The drainage regions (`catchments`) on the ball, and with them the
  origin's z clearing.
- Step 3's seam and step 4's landing search on the sphere.

### Step 2c, 2026-11-03 (`globe-rivers`)

What 2c did:

- **The great rivers' lattice in longitude** (`trunks.rs`, "On a globe").
  A node's x is its longitude in blocks of the equator (the *frame*), the
  same number of columns round every row.
  - The country under a node is read at its own row's column of that
    longitude (`trunk_column`, the one way out).
  - A column enters the frame once, through `longitude_lap`
    (`trunk_frame`, called only by `trunk_reach` and `delta_at`). A globe's
    column is not taken round the equator's lap first.
  - Every east-west distance is the frame's times the row's parallel over
    the equator (`trunk_squash`): a link's fall, the strait check, a
    mouth's fetch and bay, the near and delta marks, and a column's
    distance to a link. A column measures in a chart of the ground round
    itself, so `Reach::toward` is in walked blocks and `trunk_mouth` steps
    by it unchanged.
  - A node counts its row's share of an equator cell (`GLOBE_UNIT` = 1024
    a cell). `reach_of_sea` weighs its ocean the same way.
  - The bend is 3D noise on the ball (`noise_on_ball`), so a meander is as
    long across as along at every latitude.
  - On a cylinder the squash and the unit are 1 and the frame is the
    column: the Catchments prints hold
    (`every_older_edition_draws_its_chunks_to_the_block_as_before`).
- **The plates' chart is shortened on the ball** (`plates::BALL_REACH`,
  0.85). See below.

**Tests.** `the_great_rivers_on_the_sphere_lattice_all_reach_the_sea`
(seeds 1, 2) checks four things:

- every drawn river walks down to the sea, its basin only growing;
- every node reads within half its ring of home;
- the cells together count 2/π of the cylinder's ground, to 1%;
- a walked column at the middle of a drawn link is told it stands in the
  river: the farthest of about 90 a seed was 0.7 blocks off.

`every_great_river_runs_to_the_sea_of_its_own_land_and_never_across_one`
runs on two globes as well as two cylinders and is green.

**The strait test is red on one globe.**
`no_great_river_on_a_globe_lies_in_the_sea_between_two_lands` is ignored,
with the reason. Two things were found:

1. Read through the blended slow fields, it failed far from home: a sea node
   (36.9 exact) read as land at 76.8. The blend lies on the walked grid,
   whose rows 64 blocks apart are about 30 blocks of longitude apart at
   0.45 of a lap from home. The test now reads the slow fields exactly on a
   globe, as the lattice does. **The chunks still read the blend, so far
   from home a great river can lie up to the shear off its valley.** That
   is the slow lattice across the far meridian, already listed for step 3.
2. Read exactly, it still fails on seed 1337. One link ends at a land node
   on a speck of land, with deep sea within 30 blocks of the node on the
   link's line. The lattice's strait check reads at most 12 points a link,
   snapped to 64 blocks. A first guess is that the snap puts the last point
   on the speck. Not looked into further.

**Land share and sutures, explained and tuned** (4 seeds, Small,
`a_globes_plates_still_have_margins_sutures_ranges_and_rift_coasts`):

| | cylinder | globe, 2b | globe, 2c |
|---|---|---|---|
| active margin | 3.77% | 3.55% | 2.93% |
| suture | 0.21% | 0.73% | 0.42% |
| ranges | 2.00% | 2.39% | 1.80% |
| rift-coast land | 16.77% | 22.73% | 17.08% |
| land | 31.99% | 40.00% | 30.97% |
| land poleward of 60 | 4.98% | 2.39% | 0.94% |

Why the globe had 40% land:

- The ball has 2/π of the cylinder's ground, and `PANGAEA` is in fractions
  of the lap.
- Its ellipse is 6.3 sr of chart. On the ball that is a cap of 5.3 sr out of
  4π: 42%, against the cylinder's 32%. The azimuthal chart overstates area
  away from its middle, which is why it is 5.3 and not 6.3. 2b measured 40%.
- Shortening the chart by 0.85 makes the cap 4.0 sr, which is 32%.

Why the globe had 3.5 times the sutures:

- A piece's drift reached 0.47 of the lap east or west of the middle, 170°
  round the ball.
- Great circles out of the middle all meet again at its antipode. So pieces
  that drift apart east and west converge behind it and collide.
- On the cylinder's flat lap such pieces stayed their north-south distance
  apart.
- At 0.85 the farthest drift is 145°.

After the change the sutures are twice the cylinder's (0.42% against 0.21%),
inside the old bound of 0.4 to 2.5. The rest of the excess is not
explained. Land poleward of 60° fell to 0.94%, against the cylinder's
4.98%, which overstated it. On a sphere that band is 13.4% of the ground.

`the_sphere_read_slow_fields_keep_the_planes_distribution` no longer holds
the basin's row. The basin is the plates' field, not a noise field with a
gain. Between 70° S and 70° N it is now 29.2% on the ball against the
cylinder's 37.7%, because the cylinder's flat supercontinent crowds those
latitudes. The plates test above holds the land share over the whole
planet. The other eight rows are unchanged.

Rejected: a smaller `PANGAEA` on the globe. It does not shrink the
outline's reach or the rift fringe, which are lap fractions too, so the
continent would be more ragged edge for its size.

**Cost, measured but not settled.** `globe_trunk_lattice_costs` (ignored)
builds the lattice twice in each of four configurations, seed 1337, in a
debug build with other agents building beside it:

| | first | second |
|---|---|---|
| Small, cylinder | 1.97 s | 5.95 s |
| Small, globe | 3.53 s | 13.55 s |
| Earth, cylinder | 93.5 s | 64.3 s |
| Earth, globe | 18.9 s | 94.1 s |

The same build varies by up to five times, so these figures settle
nothing. The next step should run the comparison with `--profile quick`
on a quiet machine. Two things in the code may cost something:

- `ring_of` is called once per question (`trunk_squash`), and
  `longitude_lap` once per column, 85-90 ns.
- Near the poles a column looks `1/squash` times more cells east-west. This
  is capped at half a row and reached only where a near mark is set.

**Maps** (seed 1, Small, `target/globe/step2c/`): `before_*` is the river
lattice of 2c with the plates as 2b left them; `after_*` has the shortened
chart. The great rivers are drawn in blue over the overview. Looked at: the rivers lie on land and end at coasts at every longitude,
the far side from home included. After the change the continents are
smaller, and less of them stands in the high latitudes. The overview's
white arcs are the dune aliasing noted in 2a.

**Left for after 2c:**

- The strait test's speck on seed 1337 (above).
- The slow lattice's blend across the walked grid's shear (step 3). The
  great rivers are laid on the exact fields and the chunks read the blend.
- The drainage regions (`catchments`) on the ball. The networks' nodes are
  still at columns of the equator's lap, though each of them asks the great
  rivers through its own column.
- `PANGAEA`'s outline and rift widths in kilometres: they are 15% smaller on
  a globe than on the cylinder of the same seed.

### Step 3, 2026-11-03 (`globe-seam`)

What 3 did:

- **The seam** (`worldgen/seam.rs`, `WorldGen::seam()`). It is found on
  a grid of whole degrees. A cell is land where the overview's ground
  (`land_before_rivers`, the slow fields exact) stands over the sea and
  is not polar ice. The ice is read on the ball and is the same either
  side of a cut. The land is read in **both copies of the column**: the
  one nearest home and the one a ring away. Which copy a chunk draws
  depends on the cut, and judged in one copy the cut of seed 1337 stood
  beside a hill of the other. A cell is open where no land stands within
  a kilometre and two cells. The land is sampled at a cell's middle, and
  with only one cell of margin seed 1337 still had land 900 blocks off.
  The search goes row by row from cap to cap and crosses each row once,
  leaning at most four cells a row. It is the shortest path through open
  cells, measured on the ball. Kept per world and landing for the process
  (`SEAMS`).
- **The cut.** Every planet column of a globe is read in the copy of its
  ring that begins at the cut and holds home (`round_from_cut`). This
  happens in `on_planet` and in `generate_chunk`, which until now took a
  globe's chunk round the *equator's* lap. The cut is on a chunk edge, so
  no chunk is split.
  - Today's cut, before the seam, was the server's date line. Its range
    began at one meridian for every row, so a landing half a lap from it
    lay outside its own row's range at sixty degrees.
- **The server's range is centred on home** (`Wrap::rings_about_home`).
  The cut is not in it: the range is bookkeeping, the cut is the
  generator's.
- **The slow lattice lies in longitude on a globe**
  (`scale::slow_in_longitude`). Its points are `SLOW_STEP` blocks of the
  equator apart, the same number round every row, each read at its own
  row's column. So the slow fields close round the ball with no cut, and
  the blend a chunk reads is the field's own at every distance from home.
- **The strait check snaps in the frame** (`trunks`). Seed 1337's speck
  was a point snapped as a walked column, between the lattice's points.
  `no_great_river_on_a_globe_lies_in_the_sea_between_two_lands` is no
  longer ignored, and it reads the blend as a chunk does.

Rejected, written at `seam.rs`: the antimeridian of home as the cut (it
crossed seed 1's northern continent), and closing each local field round
its own ring (neighbouring rows would be different lattices, a step at
every chunk row far from home). The site grids, caves and catchment
regions need no per-ring cell counts for the same reason: they read the
column in the copy from the cut, and the one place their cells are cut
is under open sea.

**Tests.** `the_seam_runs_from_ice_to_ice_under_open_water` and
`no_land_stands_within_a_kilometre_of_the_seam` (seeds 1, 2 and 1337:
every half degree between the caps, every 50 blocks across ±1 km, as the
chunks draw it), `a_great_river_half_a_ring_from_home_lies_in_its_valley`,
and `a_globes_every_row_is_kept_in_the_ring_centred_on_home` (in
`bad_engine_core`). No seed needed a drowned strait, so
`a_drowned_strait_is_on_the_globe_before_the_landing` was not written.

**The blend against the exact country** under the great rivers'
links (`a_great_river_half_a_ring_from_home_lies_in_its_valley`): seed 1,
18.1 blocks at most near home and 4.0 more than 0.35 of a ring away; seed
2, 36.3 and 36.5. Far from home is now no worse than at home. The test
holds far to twice near. What is left is the blend's own error at a
coast, the same as on a cylinder.

**Cost, not settled.** In a debug build with other agents building, the
seam takes 17-23 s a Small seed with one copy of each column and 46 s
with two. That is about 130 000 reads of the overview's ground. A
release build is about a tenth of that, and it is paid once a world, but
it is paid by every test that draws a globe's chunk. Step 4 stores the
seam in the origin file, so a server pays it once a world's life.

**Left for step 4 and after:**

- **The drowned strait is not built.** The search takes the path through
  the fewest closed cells and counts them (`Seam::drowned`), but nothing
  drowns them in the slow fields yet. No seed has needed it.
- **The seam depends on the landing as well as the seed.** The land is
  read in the copies nearest home, so two landings of one seed may draw
  two seams through one ocean. Both are open. Step 4 stores it.
- The seam into the origin file and `Welcome`, and the client and the
  anticheat told of the cut.
- The cost above, measured with `--profile quick`. A coarser grid or the
  slow fields alone as a first screen are the two ways in.
- Seed 2 is not drawn in `target/globe/step3/`; only seeds 1 and 1337
  fitted in the time.

**Maps** (`target/globe/step3/`, `globe_seam_maps`, seeds 1 and 1337):
`overview_seam_*` is the latitude-longitude overview with the seam in
red, and `walked_seam_*` is the walked map centred on home with each
row's cut in red. Looked at: on both seeds the seam runs through open
ocean from cap to cap. It leans with the ocean, crosses no coast, and
keeps well clear of the continents. On the walked map the continents
are whole on home's side of the cut. The walked map's own left and
right edges are the picture's, not a cut.

### Step 4, 2026-11-03 (`globe-server`)

What 4 did:

- **The seam is kept** (`SeamPath`, `WorldOrigin::seam`). The search's
  path is whole cells that lean at most four a row, so it is kept exactly
  as the first row's column and a lean of four bits a row: 98 bytes, and
  `Seam::of` rebuilds every longitude to the bit. It is the fourth line of
  `origin.txt` (`seam <north> <drowned> <179 digits>`, after `edition
  globe`), and `WorldGen::with_origin` takes it. A generator built from a
  file or a `Welcome` never searches (`seam()` answers the kept one first).
  A globe file without the line finds the seam once and writes it back.
  A seam line that does not parse is no origin, as an unknown edition is.
  `a_globe_world_reads_its_seam_back_from_its_origin_file` uses a seam
  straight down a meridian, which no search would lay, so a search would
  be seen.
- **Protocol 89**: `WorldOrigin::seam` appended. `Welcome::origin` is now
  boxed: inline, the seam made every queued `ServerMessage` 272 bytes, and
  clippy said so (`large_enum_variant`). The bytes on the wire are the
  same either way. The edition already rode in `WorldOrigin` (88).
- **The anticheat stops a body at the poles** (`Wrap::poles`, a quarter of
  the equator's lap either side of it). It is a wall, not a kick: the move
  is refused with the last place as the correction and nothing on the
  score. The per-row x was already judged in the row's ring
  (`rings_about_home` through `World::wrap`). A walk over a globe's date
  line at sixty degrees is checked
  (`walking_over_a_globes_date_line_at_sixty_degrees_is_never_flagged`).
- **The landing searches read the ball** on a globe: the mark through
  `column_at`, every column kept as found (`landed_x`), `settled_near_zone`
  starting from longitude nought's column of its row. Under the search no
  seam is asked for (`without_seam`): every origin the search looks from is
  another seam key, and each would have paid a whole search.
- `ServerSettings::world_edition`, so a scenario's server can make a globe
  while `PRIMITIVE_EDITION` (one value a process) stays unset.
- `WorldGen::seam_x`: the cut of a row in world x, for the raft scenario.

**Seam cost, measured, not cut.** `--profile quick`, Small: 8.9, 12.7 and
12.2 s for seeds 1, 2 and 1337 on a quiet run; 15.9 s for seed 1 with
another agent building. It is now paid once in a world's life, when the
server writes the new world's origin, and never by a client or a reopened
world. Two ways to make the search itself cheaper were weighed (written at
`seam_land`):

- a deep-sea screen (the coast spline's base 12 under the sea read as sea
  without laying the ground) halved it, 15.9 to 7.7 s, but drew 66 cells
  of land as sea on seed 1, and on seed 2 a column it called deep stands at
  81. Rejected: a seam that can miss an island is no seam.
- a coarser grid widens the kilometre's margin by two cells and saves
  nothing on the large planets, where a degree is already 111 km.

**Left for after 4:**

- The search itself is still 9-16 s of quick on Small; on the Earth it is
  unmeasured. A screen that is safe would need the volcanoes' and the ice's
  bounds as well as the coast's.
- The client draws no wall at the poles; the server's correction is the
  only one (step 5).

**Distances across rows by the range's edge** (`Wrap::kept_east_of`). The
step 5 agent found that `east_of` and `beside` were off by the difference
of two rings for two kept positions in different rows near the range's
edge. For example, a body walked past a short ring's end is kept a ring
west, but its step north into a longer ring is kept where it was walked.
`kept_east_of` also tries each end a ring of its own row either way and
keeps the nearest pair, as the client's own fix does. `beside` goes through
it on a globe. The six server callers now use it: the anticheat's move,
fence and reach, the whistle, the horse's carry and the raft's carry.
`two_positions_in_different_rows_by_the_range_edge_are_as_far_apart_as_they_are`
checks this. Cylinders are bit for bit as before.

**Scenarios** (`primitive_client/src/scenario/globe_tests.rs`, Small
globe, seed 4242, `ServerSettings::world_edition`), debug build, three at
once, with a `cargo` build running beside them for most of the runs:

| scenario | runs | green |
|---|---|---|
| `a_raft_crosses_the_seam_and_its_rider_never_jumps` | 9 | 9 (largest step in a frame 0.03 blocks; the seam at x = -15 920) |
| `two_players_either_side_of_a_globes_date_line_see_each_other_and_the_same_ground` (45°) | 9 | 7 |
| the cylinder's own two-player scenario, alongside | 9 | 9 |
| `walking_east_round_the_eightieth_parallel_comes_home_in_a_fifth_of_the_equators_walk` | ignored | red |

The 20 runs were stopped at 9 when the time box ran out. The globe
two-player scenario failed 2 of 9 under that load. Its failure message was
not kept, and the cause has not been looked into.

The eightieth parallel's ring is right: 11 360 blocks, 0.173 of the
equator, cos φ to a chunk at the row's middle. The leg that teleports past
the date line (x = 5 720 on a ring of 11 360) never comes back to the
harness: `stand_at` waits for `expected_move` and `world_ready` and times
out. A teleport a quarter of a ring that does not cross the line works.
This is either the harness's unwrap of a teleport past a globe's line or
chunk streaming there. It is ignored with that reason.

**Not run in the time box:** `a_new_globe_on_every_size_of_planet_wakes_its_player_on_dry_ground_with_nothing_floating_round_them`.
It finds an Earth globe's seam in a debug build, an unmeasured cost. The
shared crate's tests were not rerun after the landing change either.
Clippy over the workspace is silent, and the wire gate, `primitive_server`'s
origin, anticheat, horse and raft tests and `bad_engine_core`'s wrap tests
are green.

### Step 5, 2026-11-03 (`globe-client`, off `globe-seam`)

Done beside step 4, which owns the server, the wire, the origin file and
the landing search; nothing here touches them.

What 5 did:

- **The orbit globe draws a globe as a ball.** `Orbit::new` takes the
  world's edition. A globe's overview is read in the Globe edition, which
  is already a map of the sphere (`column_at`, step 2a), so wrapped on the
  orbit's sphere it is in true areas. Every cylinder is still read in the
  first edition, as before. That is not quite true of a Catchments world:
  its chart draws the first edition's great rivers, which such a world
  does not have. It is left as it was, for the owner.
  - The loading screen's globe reads a saved world's edition off the
    origin file (`worlds::edition_of`): any line beginning `edition`, so
    step 4's seam line cannot break it. A world never started is
    `Edition::for_new_worlds`. The new-world form keeps that edition on the
    menu (`Menu::new_world_edition`).
  - `the_orbit_globe_picks_the_column_it_draws` (seed 1, Small): a place
    picked off the screen at the equator and at 70° is a world column
    whose own coordinates are that place, to two blocks of its ring;
    twenty degrees of longitude at 60° N is half the columns it is at the
    equator; and every orbit cell over the seam between ±70° is sea.
- **The map.** It draws the walked grid, and on a globe the walked grid
  *is* the sinusoidal projection centred on home (`map_screen`'s module
  note says why nothing reprojects it). Every row was already wrapped by
  its own ring, except `ExploredMap::walked_any`, which wrapped a whole
  tile's band by the ring of its north row. It now asks a globe's band a
  chunk row at a time. A trail cell (8 blocks) never straddles two rows
  (16), and the range's west end is on a chunk edge, so no cell straddles
  the range edge either.
  `a_map_square_across_the_globes_range_edge_finds_the_cells_walked_in_every_row`.
  The cylinder keeps its one pass.
- **The walk's pen lifted at every row crossed near the range edge.** The
  first globe map showed it: `walked_to` measured a step with
  `near_block` of the new point beside the last, but the two are kept in
  two rows' ranges, and near the range's edge both are a ring ahead of
  the player -- two different rings. The step read as the rings'
  difference (about 64 blocks at 45°, over `WALK_JUMP`). `kept_east_of`
  takes each a ring either way and keeps the nearest pair.
  `a_walk_across_the_globes_range_edge_is_one_unbroken_line`.
  **The same arithmetic is in `Wrap::east_of` and `Wrap::beside`**, which
  the server measures kept positions with: between two kept positions in
  different rows near the range edge they are off by the rings'
  difference. That is step 4's ground (the anticheat, animals near a
  player out there); it is flagged, not changed, here.
- **Sky, stars, compass, seasons:** all read `latitude_degrees(z)`, which
  depends on z alone and is the same on a globe. No change.
- **The new-world form.** Under a planet's size, in the Globe edition only,
  the line adds «планета — шар: круг на 60° вдвое короче экватора» (en,
  simple, ru, pl). It is a sentence in the help card, not a row, so the
  form's layout is unchanged, and `not_one_vertex_of_the_desktop_menu_moved`
  (default edition) holds without a new fingerprint.
  `the_line_about_the_ball_is_under_a_globes_size_and_nowhere_else` also
  checks that the rings say it: the ring at 60° is half the equator, to
  1%, on every size. Rejected: an edition row on the form, because a new
  world is always the newest edition.
- **Docs.** `planet.rs` now leads with "A ball, on a grid", with the
  cylinder (the older editions) and the cube-sphere written down as the
  rejected options. `orbit.rs` leads with the same.

**Pictures:** `target/globe/step5/` (`globe_snapshot`, seed 1, Small;
desktop 1920x1080 and phone 2712x1220, en and ru). Looked at:

- `orbit_cylinder_*` against `orbit_globe_*`: from 60° N the cylinder's
  ice is a sprawl reaching half the disc; the globe's is a small round cap,
  and the continents keep their shape toward the pole.
- `form_globe_*` carries the line under the size, wrapped in the help card;
  `form_catchments_*` does not.
- `map_globe_range_edge_*`: open sea, and the walk one unbroken line across
  the range edge (before the fix it had a gap at the row boundary).
- **`map_globe_coast_*` shows a staircase coast**, 16.7 km east of home at
  50° N: the coast steps about 32 blocks sideways at every chunk row. That
  is not the map. It is the generator's ground in those chunks. A row's
  slow fields are read at the longitude `x / ring(row)`, and the ring
  changes by a whole chunk between rows (about 77 blocks at 50°), so at
  `x` from home a row's whole slow-field country is shifted by
  `x · Δring / ring` against the row beside it: 32 blocks here, about 70
  half a ring out (step 1's figure). The local fields stay continuous, so
  the coast is a cliff of slow-field land and sea every 16 blocks. Near
  home the shift is under a block. **This is the plan's "lean" in
  practice, and it is a staircase, not a lean.** It has to be settled in
  the generator, not the client. Two ways in, neither tried: read a slow
  field's longitude through a ring interpolated per block row (the field
  then leans smoothly; the local fields and the wrap keep the chunk-row
  ring), or blend the slow lattice across the row boundary.

### Step 5b, 2026-11-03 (`globe-smooth`, off `globe-client`)

The staircase coast, settled in the generator.

- **Longitude is read over the parallel, not the ring.**
  `wrap::parallel_blocks` is `ring_blocks` before its rounding: the same
  cosine series, the same floor (`P_MIN`) and ceiling, at the block's own
  z. `WorldGen::parallel_of` gives it for a planet row of blocks.
  `longitude_lap`, `column_of_longitude`, home's own longitude
  (`home_longitude`), the rain shadow's walk upwind and the great rivers'
  `trunk_squash` all read it. Between two rows of blocks the parallel
  changes by at most 2π blocks, so a column half a parallel from home
  moves at most π blocks a row: a lean, as the plan meant. The ring stays
  where a row closes: the server's range, the cut (`cut_column`,
  `round_from_cut`).
- **The ring and the parallel differ by half a chunk plus half a chunk
  row's change of the parallel**, at most about 58 blocks at seventy
  degrees on Small. A drawn copy from the cut is a ring long and a lap of
  longitude is a parallel long, so the difference is met once a row, at
  the cut, under the open sea (step 3).
- **The slow lattice** (`slow_in_longitude`) is unchanged and still
  consistent: its points are longitudes, each read at
  `column_of_longitude`, and the blend reads `longitude_lap`. Both now go
  through the parallel.
- **A longitude's drawn column** (`drawn_column_of_longitude`): the copy
  nearest home taken round the *parallel* into the copy from the cut.
  Taken round the ring, a longitude between the cut and the meridian
  opposite home came back as many blocks off as the two lengths differ.
  `world_column_at` uses it on a globe, so it now asks for the seam, as
  `coordinates_of` already did. The seam search's second copy of a column
  is a parallel away for the same reason.
- **Rejected:** blending the slow lattice across each chunk row's edge.
  It smooths the slow fields only. The plates, the gyres, the cap and the
  great rivers' frame read longitude too, and they would still step.

**Tests.** `a_coast_half_a_ring_from_home_runs_without_a_step_at_a_chunk_row`
(seed 1, Small) follows a coast row by row over eight chunk rows. It takes
the median, over chunk-row edges, of the jump across the edge less the
mean of the jumps either side. Near home (45°, 0.06 of the parallel west)
that is 0.0 blocks. Far from home (45°, 0.45 of the parallel west) it is
also 0.0, where the coast leans about 2 blocks a row. The step was not
measured on the old code in this run; step 5's map shows it.
`a_globes_column_and_its_longitude_take_each_other_back_to_the_block`:
200 columns a row at 15 latitudes, across the whole copy from the cut
except a margin of the two lengths' difference. Each comes back to the
block through `longitude_lap` and `drawn_column_of_longitude`, and to a
block through `coordinates_of` and `world_column_at`.
`a_rows_ring_is_its_smooth_parallel_rounded_to_a_chunk` is in
`bad_engine_core`. The seam tests, the great river far from home, the
other globe tests and
`every_older_edition_draws_its_chunks_to_the_block_as_before` are green.

**Pictures:** `target/globe/smooth/` holds `before_map_globe_coast_*`
(step 5's) and `map_globe_coast_*` (redrawn). **The redrawn map is still
not smooth.** It is a sawtooth: each chunk row leans about 2.6 blocks a
row, then jumps back 77 blocks at the next chunk row. That is worse than
the 32-block steps before. The cause, probed: for seed 1 `planet_only`,
the cut at 50° N is at -38 016, so the copy drawn from it runs to +4 144,
just east of home. The map's coast at world x 16 696 is **past the cut**.
The generator draws it from the copy a ring west (-25 464), and the ring
is a different number in every chunk row. At a fixed world x, two
neighbouring chunk rows are drawn from columns `ΔRing` (77) blocks apart.
Before this step longitude was ring-periodic, so that did not show
beyond the 32-block shear. Read over the parallel, it is no longer
ring-periodic, and the stagger shows in full. Inside the copy from the
cut, which the test walks, the coast is smooth.

**What is left (step 4's ground, not touched here):** the server's
range (`Wrap::rings_about_home`, centred on home) and the generator's
cut must be the same line in every row. Either the range of each row
begins at that row's cut, or the generator cuts where the range ends.
Otherwise every column between the cut and the edge of the range is
drawn staggered by the change in the ring at each chunk row: here a strip
17 km wide east of home. Step 3 kept the two apart on purpose ("the range
is bookkeeping, the cut is the generator's"). With longitude read over
the parallel, that no longer holds. The range edge has to sit at the cut,
and so under the sea. A test for this, as a player walks it:
`a_coast_past_the_cut_runs_without_a_step_at_a_chunk_row`, the coast read
at world columns kept in the server's range.

### Step 4b, 2026-11-03 (`globe-server`, `globe-smooth` merged)

What 4b did:

- **Each globe row's range begins at its cut** (`Wrap::rings_from_cuts`).
  It no longer centres on home (`rings_about_home`). The generator makes
  the table of every chunk row's cut once per world, landing and seam
  (`WorldGen::cuts`): 4 096 rows on Small, 1.25 million on the Earth,
  kept for the process. So `Wrap` is still `Copy`, and the column the
  server names is the column the generator draws.
  - `a_coast_past_the_cut_runs_without_a_step_at_a_chunk_row` checks 64
    columns of every tenth degree's range against `round_from_cut`. It also
    checks a coast 0.35 of the ring east of the cut at 50°, which steps
    1.0 block at a chunk row.
  - The server's date line is now the seam, under the sea.
- **Chunk distances across rows** (`Wrap::kept_chunk_east_of`;
  `chunk_distance` and the pump's order go through it), for the reason
  `kept_east_of` has.
  `a_chunk_a_row_away_from_a_player_at_the_end_of_a_short_ring_is_as_near_as_it_is`
  checks it.
- **The generator's queue takes a nearer ask and forgets what nobody
  wants** (`chunkgen::Queue::queued` is now a map of distances, and there
  is `ChunkService::forget`). This was the real cause of the 80th
  parallel's hang. It was neither the harness's nearest-copy rule nor the
  anticheat: the chunks under the teleported player were asked for and
  allowed, then sat behind 83 chunks of where the player had stood. Those
  had been queued at distance nought and kept after nobody wanted them.
  With two workers of a debug build, that was most of a minute. A player
  teleporting would have waited the same.
- `Server::launch_raft` wraps its aim into the range. A raft put a ring
  outside the range never moved.
- `Scenario::stand_at` now says, when a teleport never comes back, whether
  the move was answered, whether the world is ready, and which chunks
  round the player are missing.

**Scenarios**, debug, three at once, with `cargo clippy` running beside
them:

| scenario | runs | green |
|---|---|---|
| `a_raft_crosses_the_seam_and_its_rider_never_jumps` (now rowed west over the cut, which is the range's west end) | 8 | 8 |
| `two_players_either_side_of_a_globes_date_line_see_each_other_and_the_same_ground` | 8 | 8 |
| `walking_east_round_the_eightieth_parallel_comes_home_in_a_fifth_of_the_equators_walk` | 8 | 4 |

The loop was stopped at 8 when the time box ran out. The 80th-parallel
failures under load are a few chunks still missing after `stand_at`'s
10 s: one to five of the nine round the player, at x 534..536. A chunk at
eighty degrees takes 0.1 to 1.2 s in a debug build, and there are two
workers. Alone, before the loop, it passed. The cause is not looked into
further: whether the harness wait or the generation cost there.

**Not run:** `a_new_globe_on_every_size_of_planet_wakes_its_player_on_dry_ground_with_nothing_floating_round_them`
in `--profile quick`, and so the Earth's seam cost.

### Step 4c, 2026-11-03 (`globe-server`)

- **`stand_at` waits as long as the ground keeps coming.** It waits ten
  seconds after the last chunk round the feet arrived, not a fixed ten in
  all, and keeps the diagnostic. At eighty degrees a fresh chunk took
  0.14 to 1.2 s of a debug build with two workers. That was measured with
  the generator instrumented, during 4b. No globe-only slowness was found
  in the timings. The first chunk at a new place is the slow one (cold
  tiles), which is no different from a cylinder.
- `every_setting_has_a_note_and_a_box` holds `world_edition` as it holds
  `world_landing`: both are unset by default, so neither is in the file.
- `content-1.5` was already an ancestor, so there was nothing to merge.

**Checks:** workspace clippy is silent. `-p primitive_server` is green
(1 599 tests, the settings one fixed after the run). `-p engine_gates` is
green, with the wire bytes unchanged since step 4. The shared subset
`globe`, `seam`, `every_older_edition` and `wire::` is green in quick (70
tests).

**The three globe scenarios, 20 runs at two threads, debug, beside other
builds:** all 20 of 20 green.

| scenario | runs | green |
|---|---|---|
| `a_raft_crosses_the_seam_and_its_rider_never_jumps` | 20 | 20 |
| `two_players_either_side_of_a_globes_date_line_see_each_other_and_the_same_ground` | 20 | 20 |
| `walking_east_round_the_eightieth_parallel_comes_home_in_a_fifth_of_the_equators_walk` | 20 | 20 |

**The Globe sweep in `--profile quick`**
(`a_new_globe_on_every_size_of_planet_wakes_its_player_on_dry_ground_with_nothing_floating_round_them`,
seed 4242, beside the scenario loop), green, 0 faults:

| size | landing | cut | seam | rivers | spawn search | chunk | spawn |
|---|---|---|---|---|---|---|---|
| Small | none | 17 ms | 15.2 s | 3.2 s | 2.2 s | 77 ms | 43.6°, birch forest |
| Medium | (0, 20) | 5 ms | 27.7 s | 12.7 s | 3.0 s | 76 ms | 0.2°, savanna |
| Large | (85, 0) | 35 ms | 81.2 s | 19.3 s | 5.1 s | 652 ms | 71.9°, taiga |
| Earth | (-30, -179.95) | 292 ms | 92.9 s | 10.5 s | 2.1 s | 50 ms | -12.6°, forest |

On the larger planets the seam is the cost of making a new world: a
minute and a half on the Earth, paid once and kept. The Earth's landing
at 30° S came down at 12.6° S. That is 17° of moving for a mark in the
sea, and it is not looked into.

### Step 6, 2026-11-04 (`globe-default`, off `content-1.5`)

**`Edition::NEWEST` is `Globe`.** Every new planet world -- the menu's,
a dedicated server's without `world_edition`, and a test's or a
scenario's server with no folder (`world::laid_planet`) -- is a ball.
`PRIMITIVE_EDITION=catchments` (or `world_edition = "catchments"` in
`server_settings.toml`) still makes a cylinder. An origin file keeps its
edition, so every world made before draws as it did
(`every_older_edition_draws_its_chunks_to_the_block_as_before`).
Rejected, written at `Edition::NEWEST`: an edition row on the new-world
form. Nothing launches a cylinder by default any more; no launcher
was ever added for the globe, so there was none to take out.

**What moved, and what was decided:**

Only a planet world is drawn by an edition (`laid_new_in` hands every
other scale to `with_planet`), and a scenario's server is `Landforms`
unless it says otherwise, so the flip reached few tests. Each that moved
was read for what it is about:

- **Pinned to the cylinder, because the cylinder's own line is what they
  play** (older worlds on players' disks are cylinders):
  `planet_tests`' two date-line scenarios (`cylinder_settings`), and
  `a_new_worlds_date_line_is_on_a_chunk_edge_and_...` (it holds the line
  at `-ox` in every row and a lap of `circumference`; a globe's range is
  held by step 4b's tests).
- **Played on the globe as well**: the walk, the throw and the ride over
  the line, as `a_walk_a_throw_and_a_ride_over_a_globes_date_line_are_never_corrected`
  (home's own row, the line the seam). Green. The landing from orbit
  (`a_world_landed_from_orbit_wakes_both_players_where_the_mark_was`) was
  left to the newest edition and is green on the ball.
- **Pinned, because what they time or sample is the cylinder's**:
  `every_latitude_band_lands_within_its_budget_on_the_earth_sized_planet`
  budgets `near_first`, which only a cylinder lands through (the ball's
  `nearest_on_ball` took 3.1 s of a debug build at 72° S, 150° W -- not a
  budget anyone set; the globe sweep times it in quick). The two
  `stone_tests` (the stones and the borders are local fields, the same on
  a globe; the globe laid seed 1337's home where only 855 open columns
  stood round the spawn, and the border test's origin is settled on the
  cylinder, which on a ball is a place no world is laid at) and the two
  `variety_tests` censuses of seed 1337's homes.
- **A test's read was a cylinder's**:
  `a_new_earth_world_laid_anywhere_wakes_its_player_on_dry_land` read the
  origin through `Lap::wrap` (round the equator's lap, into `[0, lap)`),
  which on a globe is another longitude: 16-19 (sea) at all three
  origins, with every player waking on dry ground 68-96 high beside it.
  It reads through `landed_x` now, as the search does. Not a fault of the
  game.

**Open, not settled:** round seed 1337's three globe homes (Small, Medium,
Large) the census sampled **no steppe at all** (0 of 4 620 land samples;
the cylinder's homes had over 3%): the homes are mountain, plain and
desert country. A census of three homes does not say whether the globe
has less steppe; a planet-wide share by edition would.

**Checks**, debug unless said, six threads, nothing else of mine
building beside them:

| what | result |
|---|---|
| `cargo test -p primitive_server` | 1 599 passed, 11 ignored, doctests green (8.6 min) |
| `cargo test -p primitive_client --lib scenario::` | 332 passed, 15 ignored (18.4 min) |
| shared `worldgen::planet_tests`, `stone_tests`, `variety_tests`, `every_older_edition` | 7 red on the flip, all green after the above |
| `golden_frames.ps1 --check` (quick) | all 834 frames match: no golden frame draws a new planet world |
| client `ui::menu`, `ui::orbit`, `ui::lang`, `logic::worlds` (the new-world form's edition, `edition_of`) | 260 passed, 2 ignored |
| `cargo clippy --workspace --all-targets` | silent |

Not run: the rest of `primitive_shared`'s tests and of the client's
library (the golden frames' snapshots aside).

**Docs:** CHANGELOG `[новое] Планета — шар`, the GUIDE's planet
section, `wiki/{en,es,pl,ru}/world.html`, and `PRIMITIVE_EDITION` in
`CLAUDE.md`'s switches.

### Step 6a, 2026-11-04 (`globe-ready`, off `content-1.5`)

The three things that kept the globe from being the default for new
worlds. The default itself is not flipped (6b).

**1. The seam, coarse first and exact round the path** (`find_seam`).
A sixteenth of the degree grid is read exactly (`COARSE` = 4, every
fourth cell both ways). A path is laid through it with every cell within
four of a coarse cell of land guessed as land. Then only the cells the
path's openness rests on are read: every cell within the reach of every
cell the path crosses or passes over between two rows (`needed_round`).
Where one is land, the path is laid again and the new cells round it
read, until a path rests on exact reads alone. The guess never stays in
the answer, so the seam is as clear of land as the whole grid read would
have made it; where the path still crosses land, the rest of the grid is
read and the search is the whole one's. The cells are shared out on the
machine's threads every n-th, not in runs.

Cells read, seed 4242: 4 948 to 8 359 of 54 720 (9-15%), in 3-4 rounds.
Seeds 1, 2, 1337 (Small): 10 634, 7 075, 7 078.

| size | seam before (4c sweep) | seam in the sweep now | seam alone |
|---|---|---|---|
| Small | 15.2 s | 9.6 s | 4.5 s, 3.3 s |
| Medium | 27.7 s | 15.6 s | 5.3 s, 5.1 s |
| Large | 81.2 s | 16.9 s | 7.9 s, 8.0 s |
| Earth | 92.9 s | 13.6 s | 8.5 s, 10.5 s |

All `--profile quick`, other agents' builds on the machine (load not
known). The sweep makes its four worlds at once, each seam on all the
threads and the other worlds' rivers beside it, so its column is the
crowded number; "alone" is `probe_the_seams_cost_on_every_size`, one
world at a time, run twice: first with the cells shared out every n-th,
then in runs of 24 to whichever thread is free (`read_seam_cells`). The
pair is one run each and inside the noise -- the runs are kept for the
balance they give, not for a measured gain.

**Not reached:** Small under 2 s. Earth is about the 10 s asked. A
read now costs about three times what it did when the whole grid was
read in rows (some 300 µs against 100): the cells read are scattered
along a path, and the ground's per-thread memories of the last column
and tile are cold for nearly every one. Ways in, not tried: the slow
fields read once for both copies of a cell (they are the same longitude
to a ten-millionth of a lap), and a coarser first picture (`COARSE` 6
reads 1 520 cells first, not 3 420).

The two seam tests are green on their seeds (1, 2, 1337), every half
degree, every 50 blocks across ±1 km.

**2. The making's stages** (`worldgen::making`). A process-wide record of
the stage and its share: `laid_planet` begins the landing, the seam, the
rivers (`WorldGen::lay_rivers`, made before the spawn search so the line
says so) and the search for a place to wake; the seam reports its share
cell by cell from the reading threads. The client's connecting screen
reads it every frame (`Menu::making`, `paint_making`): a line and a bar,
the four stages a quarter each, with a light running along the fill so a
stage with no count of its own (the rivers) is not a still bar. The
in-world loading bar carries "the first chunks" under it. A dedicated
server prints each stage as it begins (`making::listen` in `main.rs`).
A world with its origin and spawn on disk reports nothing. No protocol
change: a dedicated server makes its world before it listens. Snapshots:
`making_snapshot`, `target/globe/ready/`.

**3. The Earth's landing at 30° S** (`nearest_on_ball`). Two causes, both
in `near_first` on a globe. Its circles are offsets of the walked grid,
and away from home's meridian a column of another row is another
longitude by the shear: the mark at -179.95 is half a lap from the
unlaid world's meridian, where the "circle" smeared across the ocean.
And its radii double, so the first land met can be twice as far as the
nearest. A globe now searches on the ball: rings at true distances and
bearings, a sixteenth of the radius apart and as finely sampled, out to
a quarter of the lap. Cylinders keep `near_first`. The globe sweep now
checks every landing against a scan of its own
(`woken_off_the_mark`): the player wakes no further than 1.25 times the
nearest dry ground plus 4 km.

| size | landing | woke (4c) | woke now | off the mark | nearest dry ground |
|---|---|---|---|---|---|
| Medium | (0, 20) | 0.2° | 0.2° | 0 km | 0 km |
| Large | (85, 0) | 71.9° | 72.0° | 6 km | 5 km |
| Earth | (-30, -179.95) | -12.6° | -25.8° | 463 km | 452 km |

**Snapshots** (`target/globe/ready/`, 1280x720 and 2400x1080 touch, en
and ru, each stage, over the planet and over the plain backdrop),
looked at: the stage line sits under the world's name, the bar under it
and the tip below; nothing overlaps CANCEL on either. The in-world
"first chunks" line is not in a snapshot (the overlay bar is the
renderer's).

**Checks:** workspace clippy silent. `primitive_server` origin and
`logic::world::` (29) green; the client's menu, lang, snapshot and
loading tests (199) green. The shared subset in quick (`globe`, `seam`, `every_older_edition`, `making`, `wire::`, `landed`): 75 green, the globe sweep among them.

**Also:** the merge `3f9c4fc5` (HUD bars into the clouds) had taken the
base's `renderer.rs`, and the client did not build; it is the clouds
branch's again (`58b1c547`).

### Step 6c, 2026-11-04 (`globe-landing`, off `content-1.5`)

The release run's two red sweeps (seed 4242, debug, four test threads).

**Earth (85, 0): woke 25 km off, "dry ground 3 km".** Not the search.
A globe's local fields are read on the walked grid, centred on the
world's own origin (`longitude_lap`), so a point of the ball off the
origin's row is another column of them in each world laid elsewhere --
by the origin's longitude times the change of the parallel, three
blocks east a block north at 72° half a lap from the date line. The
sweep's scan read the coast round the mark on the world laid 25 km away;
in the world laid on that ground it is sea. Scanned on the unlaid world
(origin column nought, where every candidate is read as the ground under
its own world's first footstep, `landed_near`): first dry ground off the
ice 25 km, bearing 223°, where the player woke; on the laid world 4 km,
bearing 28°. So `woken_off_the_mark` reads dry ground on the unlaid
world. Rejected: anything in the search -- no origin nearer than 25 km
stands on dry ground in its own world, so no landing could pass the old
yardstick; and a projection not centred on the origin, which shears home.

**Large (-30, -179.95): woke 49 km off, "dry ground 33 km".** By the
date line the two maps agree (both scans: 47-48 km at a 1 km spacing).
The yardstick's own rings (a fortieth of 49 km) fell on an island three
hundred blocks across, 36 over the sea, 33 km off; the search's (a
sixteenth of 33 km) did not. A second, finer read of the disc
(`nearest_on_ball`, tried) found it, and the spawn search then read
30.3 s of sea round it and woke the player at the origin: `spawn_quality`
never takes an island (`on_island`). So the landing passes islands by
(`landed_near`'s `ashore`, the ball's rings only) and the yardstick does
not count them; the finer read was taken back.

**The globe sweep's Earth (-30, -179.95) over its 6 s**: 2.54 s cut and
3.74 s spawn search in the release run, 0.93 s and 1.3 s in this
branch's run of the two sweeps side by side (the release run had the
workspace's other tests beside it). Every world's spawn search is 1-2 s
here, Small's included -- the one drainage region round the origin; the
Earth's spawn search reads no more than the Small planet's. Nothing
avoidable found. The globe sweep alone (debug, four cores, idle): that
world 1.2 s cut and 1.2 s search, 2.4 s. The release run's 6.3 s is 2.6
times it, so `CUT_BUDGET` is 8 s, with the measurement beside it.

**Checks:** both sweeps green in debug at four test threads, run
together; in quick the shared subset `globe`, `every_older_edition`,
`landed`, `seam` and both sweeps (33) and `planet_tests`,
`every_zone_wakes`, `a_player_is_put_down_on_dry_land` (25) green; the
client's `scenario::planet_tests` (3) green in debug; workspace clippy
silent. Every landing of the two sweeps woke where it did before; only
the yardstick moved (Earth (85, 0): 23 km; Large (-30, -179.95): 48 km).
Cylinders do not reach `nearest_on_ball`.

**Also seen, not touched:** `WorldGen::key` leaves out `planet_origin`,
and on a globe a planet column's slow fields depend on it
(`longitude_lap`): the per-thread tiles (`HEIGHT_TILES`, the coast
corners, the gyres' rows) and the process's regions are keyed by it. A
world landed with no mark keeps the zone's `origin_degrees`, the same key
as the unlaid world its search read, with another origin.
Fixed on `globe-cache-key`: a globe's key carries its origin (zero on
every other world, so theirs did not move), and
`two_globes_of_one_seed_laid_apart_never_read_each_others_tiles` was
red before it -- the laid world read 67 where it stands at 88.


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
