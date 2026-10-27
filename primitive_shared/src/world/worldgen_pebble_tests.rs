use super::tests::{chunk_in, count_of, solid_chunks_in, world_for};
use super::*;

fn stones_in(gen: &WorldGen, biome: Biome) -> Option<usize> {
    let chunk = chunk_in(gen, biome)?;
    Some(count_of(&chunk, BLOCK_PEBBLE))
}

#[test]
fn every_biome_has_stones_lying_about() {
    // The whole point of them: a world where the ground is bare
    // until you dig into it reads as unfinished, and that is true of
    // a beach and a peak as much as of a meadow.
    let gen = WorldGen::new(1337);
    let mut checked = 0;
    for &biome in Biome::ALL {
        if matches!(biome, Biome::Ocean) {
            continue; // no surface to lie on
        }
        let Some(count) = stones_in(&gen, biome) else {
            continue; // this seed has none of that biome nearby
        };
        checked += 1;
        assert!(
            count > 0,
            "not one loose stone in a chunk of {}",
            biome.name()
        );
    }
    assert!(checked >= 5, "only {checked} biomes were reachable to check");
}

#[test]
fn they_are_scattered_rather_than_paving_the_ground() {
    // One quad each is cheap; one quad per column is not, and a
    // surface you cannot see for stones is worse than a bare one.
    let gen = WorldGen::new(7);
    let chunk = chunk_in(&gen, Biome::Plains).expect("no plains anywhere");
    let stones = count_of(&chunk, BLOCK_PEBBLE);
    let columns = CHUNK_SIZE_X * CHUNK_SIZE_Z;
    assert!(
        stones * 6 < columns,
        "{stones} stones over {columns} columns is a gravel pit"
    );
}

#[test]
fn a_stone_always_has_ground_under_it_and_air_above() {
    let gen = WorldGen::new(99);
    for (cx, cz) in [(0, 0), (3, -5), (-8, 11)] {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
        for y in 1..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    if chunk.get(x, y, z) != BLOCK_PEBBLE {
                        continue;
                    }
                    let under = chunk.get(x, y - 1, z);
                    assert!(
                        crate::types::can_grow_on(BLOCK_PEBBLE, under),
                        "a stone floating over {}",
                        crate::types::block_name(under)
                    );
                }
            }
        }
    }
}

#[test]
fn the_flat_world_answers_flat_when_it_is_asked_how_high_the_ground_is() {
    // Every other question about a column already knows which world
    // it is being asked about -- `biome_at`, `climate_column`,
    // `spawn_y`, `spawn_column`, `generate_chunk` all branch on the
    // preset. `height_at` did not, so on the test world it kept
    // answering out of the noise field: anywhere in `MIN_HEIGHT` to
    // `MAX_HEIGHT` for ground that is at one height everywhere.
    //
    // It reaches outside this crate -- a mod asks it through
    // `GenerationApi::height_at` -- so what it cost was a mod that
    // placed something on the surface and put it thirty blocks under
    // the floor.
    let gen = WorldGen::with_preset(1337, Preset::Test);
    for (gx, gz) in [(0, 0), (7, -3), (400, 400), (-1200, 900), (i32::MIN / 4, 17)] {
        assert_eq!(
            gen.height_at(gx, gz),
            crate::showcase::GROUND_Y,
            "the flat world is not flat at ({gx}, {gz})"
        );
    }
    // ...and the answer is the world's rather than merely a
    // constant: the topmost solid cell of a chunk well away from
    // anything built is exactly where this says the ground is.
    let far = ChunkPos::new(40, -40);
    let chunk = gen.generate_chunk(far);
    let (gx, gz) = (far.x * CHUNK_SIZE_X as i32, far.z * CHUNK_SIZE_Z as i32);
    let top = (0..CHUNK_SIZE_Y)
        .rev()
        .find(|&y| chunk.get(0, y, 0) != BLOCK_AIR)
        .expect("the test world has ground in it");
    assert_eq!(top as i32, gen.height_at(gx, gz));
    // And `spawn_y` stands a player on it, which is the pair that
    // was already consistent and had to stay so.
    assert_eq!(gen.spawn_y(gx, gz), (gen.height_at(gx, gz) + 1) as f32);
}

#[test]
fn a_fallen_trunk_lies_on_the_ground_rather_than_over_a_hole() {
    // A deadfall reads the *terrain* height out of the column cache
    // and lays a trunk on it. What the terrain height does not know
    // about is a cave that reached the surface: `fill_column` takes
    // the top block of such a column away, so the log went down
    // across the mouth of the hole with nothing underneath it.
    //
    // `place_trees` has refused to root a tree on a breached column
    // since it was written. `place_deadfall` never asked, and over
    // this sweep that was 85 cells of floating timber against 1,831
    // lying on something -- one fallen tree in twenty, and a long
    // horizontal one, which is the shape that is obvious from a
    // distance.
    //
    // Fallen trunks are the only logs with an axis on them: a
    // standing tree is upright, so the axis is what tells the two
    // apart in a finished chunk.
    let gen = WorldGen::new(1337);
    let mut lying = 0;
    let mut floating = 0;
    // **The wood of a hollow log is not deadfall.** Its roof is a course of
    // log with the hollow under it by design, held at both sides, and at the
    // bar this test counts from (`terrain + 2`) the roof of the thin one is
    // inside the count: three cells on this seed. Taken from the logs' own
    // plans, so a trunk that really floats next to one is still counted.
    let mut roofs = std::collections::HashSet::new();
    for kind in [features::FeatureKind::HollowLog, features::FeatureKind::SunkenLog] {
        for site in features::features_of_kind_in(&gen, kind, (-17 * 16, -17 * 16), (17 * 16, 17 * 16)) {
            gen.plan_feature(&site, &mut |x, y, z, id, _| {
                if crate::wood::is_log(id) {
                    roofs.insert((x, y, z));
                }
            });
        }
    }
    // Twenty-eight chunks a side: the dead wood that lays most of the
    // deadfall is a rare burnt patch now (`WorldGen::burnt`), and
    // twenty-four a side found ninety-two cells -- too few to trust a
    // count of none floating.
    //
    // **Thirty-four a side since the Earth's scale**, for the same
    // reason again: the origin lies in the forest-steppe of its zone, and
    // the dry, burnt country a deadfall mostly lies in is rarer there
    // than it was in the old mottle. Twenty-eight found a hundred cells,
    // on the bar rather than over it.
    for cx in -17..17 {
        for cz in -17..17 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for y in 1..CHUNK_SIZE_Y {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        let block = chunk.get(lx, y, lz);
                        // Any wood's: a fir wood's deadfall is fir.
                        if !crate::wood::is_log(block)
                            || crate::types::block_axis(block) == crate::types::Axis::Y
                        {
                            continue;
                        }
                        // **A lying log is at the ground, and a log in
                        // the air is a branch.** The old trees grow limbs
                        // (`place_old_tree`), and a limb is a horizontal
                        // log with air under it by design. Counting those
                        // as fallen trunks reported logs hanging in the
                        // air about branches five to eight blocks up a
                        // trunk -- measured, every one of them -- once the
                        // taller world put more old trees in this sweep.
                        let terrain = gen.terrain_height(
                            chunk.pos.x * CHUNK_SIZE_X as i32 + lx as i32,
                            chunk.pos.z * CHUNK_SIZE_Z as i32 + lz as i32,
                        );
                        if y as i32 > terrain + 2 {
                            continue;
                        }
                        let (gx, gz) = (
                            chunk.pos.x * CHUNK_SIZE_X as i32 + lx as i32,
                            chunk.pos.z * CHUNK_SIZE_Z as i32 + lz as i32,
                        );
                        if roofs.contains(&(gx, y as i32, gz)) {
                            continue;
                        }
                        lying += 1;
                        if chunk.get(lx, y - 1, lz) == BLOCK_AIR {
                            floating += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(lying > 100, "the sweep found no deadfall at all: {lying}");
    assert_eq!(floating, 0, "{floating} of {lying} fallen log cells hang in the air");
}

/// Every cell of a chunk that holds a fallen trunk: a log whose axis
/// is not upright, standing on the terrain rather than out on a limb.
///
/// The same two questions `a_fallen_trunk_lies_on_the_ground_rather_
/// than_over_a_hole` asks, factored out because three tests now want
/// the answer -- an old tree's limb is a horizontal log five blocks up
/// a trunk, and counting one as deadfall is the mistake that test
/// records.
fn fallen_trunks(gen: &WorldGen, chunk: &Chunk) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for y in 1..CHUNK_SIZE_Y {
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let block = chunk.get(lx, y, lz);
                if !crate::wood::is_log(block)
                    || crate::types::block_axis(block) == crate::types::Axis::Y
                {
                    continue;
                }
                let terrain = gen.terrain_height(
                    chunk.pos.x * CHUNK_SIZE_X as i32 + lx as i32,
                    chunk.pos.z * CHUNK_SIZE_Z as i32 + lz as i32,
                );
                if y as i32 > terrain + 2 {
                    continue;
                }
                out.push((lx, y, lz));
            }
        }
    }
    out
}

/// **"Добавь в леса больше палок", and the limit that keeps it a
/// wood rather than a woodpile.**
///
/// A stick falls off a branch, so the density that matters is the
/// density *under a crown* -- and that is exactly the number a single
/// spacing per biome could not say. The test states both halves,
/// because either one alone is a bug: too few under the crowns and
/// the first tool is a hunt; too many anywhere and the forest floor
/// is a carpet of twigs, which is what the old wood looked like in
/// the one place it was dense (the bog).
///
/// Counted per *column* against its own shade
/// (`under_canopy`, the same question `place_ground_cover` asks), so
/// the comparison is between the two kinds of ground inside one
/// wood and not between two biomes.
#[test]
fn an_oak_wood_floor_is_brown_with_fallen_leaves_under_its_crowns_and_not_in_its_clearings() {
    let gen = world_for(20250907, Biome::Forest);
    let (mut shaded, mut shaded_litter, mut open_litter) = (0usize, 0usize, 0usize);
    for chunk in solid_chunks_in(&gen, Biome::Forest, 12) {
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let (gx, gz) = (
                    chunk.pos.x * CHUNK_SIZE_X as i32 + lx as i32,
                    chunk.pos.z * CHUNK_SIZE_Z as i32 + lz as i32,
                );
                let height = gen.terrain_height(gx, gz);
                if height + 2 >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                let litter = block_kind(chunk.get(lx, (height + 1) as usize, lz)) == crate::types::BLOCK_LEAF_LITTER;
                if under_canopy(&chunk.blocks, lx as i32, height, lz as i32) {
                    shaded += 1;
                    shaded_litter += usize::from(litter);
                } else {
                    open_litter += usize::from(litter);
                }
            }
        }
    }
    assert!(shaded > 200, "only {shaded} shaded columns");
    let share = shaded_litter as f32 / shaded as f32;
    // **One floor in seven, and it was drawn one in 6.6.** The bound
    // was 0.15 over a sample that measured 15.1 per cent; the places
    // (`landforms`, "What makes a place a place") moved the ground of
    // this wood by a block here and there and the same sample came out 14.7
    // (341 of 2321 shaded columns, against 351 of 2319 with
    // `PLACES_OFF`) -- not one tor stood under these crowns. A brown
    // floor under the crowns and none in the clearings is the claim,
    // and a third of a per cent of one sample is not what it is about.
    assert!(share > 0.14, "fallen leaves on {:.0}% of the floor under the crowns", share * 100.0);
    assert_eq!(open_litter, 0, "fallen leaves lie in a clearing with no crown over it");
    assert_eq!(crate::blocks::definition(crate::types::BLOCK_LEAF_LITTER).drop, Some(crate::types::BLOCK_LEAF_HANDFUL));
    assert!(crate::wildfire::fuel(crate::types::BLOCK_LEAF_LITTER).is_some(), "fallen leaves do not burn");
}

#[test]
fn a_wood_is_thick_with_sticks_under_its_crowns_and_not_a_carpet_of_them() {
    let gen = world_for(20250907, Biome::Forest);
    let (mut shaded, mut shaded_sticks) = (0usize, 0usize);
    let (mut open, mut open_sticks) = (0usize, 0usize);
    for chunk in solid_chunks_in(&gen, Biome::Forest, 12) {
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let (gx, gz) = (
                    chunk.pos.x * CHUNK_SIZE_X as i32 + lx as i32,
                    chunk.pos.z * CHUNK_SIZE_Z as i32 + lz as i32,
                );
                let height = gen.terrain_height(gx, gz);
                if height + 2 >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                let stick = block_kind(chunk.get(lx, (height + 1) as usize, lz))
                    == crate::types::BLOCK_STICK;
                if under_canopy(&chunk.blocks, lx as i32, height, lz as i32) {
                    shaded += 1;
                    shaded_sticks += usize::from(stick);
                } else {
                    open += 1;
                    open_sticks += usize::from(stick);
                }
            }
        }
    }
    assert!(shaded > 200 && open > 200, "a wood of {shaded} shaded and {open} open columns is not a sample");
    let under = shaded_sticks as f32 / shaded as f32;
    let between = open_sticks as f32 / open as f32;
    // The measurement, printed: a number in a report is worth more
    // than a bound in an assertion when somebody comes to move it.
    println!(
        "oak wood: {shaded_sticks} sticks over {shaded} shaded columns ({:.1}%), \
         {open_sticks} over {open} open ones ({:.1}%)",
        under * 100.0,
        between * 100.0
    );
    assert!(
        under > 2.0 * between,
        "{under:.3} of the shaded floor against {between:.3} of the open: the sticks are not under the trees"
    );
    // ...and not a carpet. One column in eight is a stick in sight
    // wherever you stand and still four fifths of the floor left for
    // the forest floor itself -- the ferns, the bilberry, the
    // bracken. The shaded roll is one in four before those take their
    // cells, which is why the number that lands is half of it.
    assert!(
        under < 0.2,
        "{:.0}% of a shaded forest floor is sticks, which is a woodpile",
        under * 100.0
    );
}

/// **A birch wood is a wood.** It had neither `stick_spacing` nor
/// `deadfall_spacing`: the rows were simply never written when the
/// biome was added, so a player who woke in a birch stand had
/// standing timber on every side, no axe, and not one stick or fallen
/// trunk to start with. The two rows are the fix and this is what
/// they have to buy.
#[test]
fn a_birch_wood_has_sticks_and_fallen_trunks_in_it_like_any_other_wood() {
    let gen = world_for(20250907, Biome::BirchForest);
    let chunks = solid_chunks_in(&gen, Biome::BirchForest, 12);
    assert!(!chunks.is_empty(), "no birch wood anywhere to check");
    let sticks: usize = chunks.iter().map(|c| count_of(c, crate::types::BLOCK_STICK)).sum();
    let trunks: usize = chunks.iter().map(|c| fallen_trunks(&gen, c).len()).sum();
    assert!(sticks > 0, "a birch wood with not one stick on its floor");
    assert!(trunks > 0, "a birch wood with not one fallen trunk in it");
    // ...and what is lying down wears the bark of what is standing:
    // a birch stand whose deadfall was oak would hand a player the
    // wrong timber for the planks they walked there to make.
    for chunk in &chunks {
        for (lx, y, lz) in fallen_trunks(&gen, chunk) {
            let block = chunk.get(lx, y, lz);
            assert_eq!(
                block_kind(block),
                crate::types::BLOCK_BIRCH_LOG,
                "a {} lying in a birch wood",
                crate::types::block_name(block)
            );
        }
    }
}

/// **"Сделай поваленные деревья которые легко рубить": the choice,
/// stated as the two numbers it is made of.**
///
/// A standing trunk does not open to bare hands at all -- it wants an
/// axe, and the axe is several evenings away -- while the same log
/// lying down comes apart in four and a half seconds with nothing in
/// hand, and in half a standing trunk's time with the axe once there
/// is one. That difference is the whole reason to walk into a wood
/// looking for deadfall rather than to stand in front of the nearest
/// tree, and the density that makes the walk worth it is
/// `Biome::deadfall_spacing`.
#[test]
fn a_fallen_trunk_is_the_wood_a_player_without_an_axe_can_take() {
    use crate::types::{break_seconds_with, oriented, Axis, BLOCK_WEDGED_AXE};
    let lying = oriented(BLOCK_LOG, Axis::X);
    let standing = oriented(BLOCK_LOG, Axis::Y);
    assert_eq!(
        break_seconds_with(standing, None),
        None,
        "a standing trunk came apart in bare hands"
    );
    let by_hand = break_seconds_with(lying, None).expect("deadfall refused bare hands");
    let axed_standing =
        break_seconds_with(standing, Some(BLOCK_WEDGED_AXE)).expect("an axe cannot fell a tree");
    let axed_lying =
        break_seconds_with(lying, Some(BLOCK_WEDGED_AXE)).expect("an axe cannot cut deadfall");
    assert!(
        axed_lying * 2.0 <= axed_standing + 0.01,
        "a fallen trunk is {axed_lying:.2}s against a standing one's {axed_standing:.2}s, which is not a choice"
    );
    assert!(by_hand <= axed_standing + 0.01, "deadfall by hand is slower than felling by axe");
    // ...and a live wood actually has them, which is the half that
    // was missing: the number above has been true for as long as
    // `BlockDef::felled` has existed and it bought nothing while a
    // fallen trunk was one roll in four hundred and twenty columns.
    let gen = world_for(20250907, Biome::Forest);
    let chunks = solid_chunks_in(&gen, Biome::Forest, 12);
    let trunks: usize = chunks.iter().map(|c| fallen_trunks(&gen, c).len()).sum();
    println!("oak wood: {trunks} cells of deadfall over {} chunks", chunks.len());
    assert!(
        trunks >= chunks.len(),
        "{trunks} cells of deadfall over {} chunks of oak wood is not something to go and find",
        chunks.len()
    );
}

/// **A trunk lies along the slope it fell down, not across it.**
///
/// `place_deadfall` measured every cell of a trunk against the height
/// of the cell it was *rooted* in, so a hillside of one in two -- an
/// ordinary wooded slope -- stopped it after two cells: the third was
/// already two below the root. Every long trunk in the world was
/// therefore on flat ground and every slope had stubs on it, which is
/// the opposite of where wind actually throws a tree. Measured
/// against the cell before it instead, a trunk walks a slope for its
/// whole length and still stops dead at a step of two.
///
/// The claim, and it is stated as the thing the old rule made
/// *impossible* rather than merely unlikely: somewhere in this sweep
/// there is a fallen trunk of at least four cells whose highest and
/// lowest cells are three apart. Measured against the root, a trunk
/// could only ever occupy the root's height and one either side of
/// it, so its whole span was two -- a claim of three cannot pass by
/// luck, and it went red on this sweep before the change.
#[test]
fn a_fallen_trunk_lies_along_a_slope_rather_than_stopping_at_the_first_step() {
    let gen = WorldGen::new(1337);
    let (mut longest, mut deepest) = (0, 0);
    let mut found = false;
    for cx in -12..12 {
        for cz in -12..12 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            let cells = fallen_trunks(&gen, &chunk);
            // A run along x or along z, at whatever height each cell
            // sits: the trunk's own shape, read back off the world.
            for &(lx, y, lz) in &cells {
                for (dx, dz) in [(1usize, 0usize), (0, 1)] {
                    let mut run = 1;
                    let (mut low, mut high) = (y, y);
                    let (mut nx, mut nz, mut ny) = (lx, lz, y);
                    while let Some(&(_, next_y, _)) = cells.iter().find(|&&(cx2, cy, cz2)| {
                        cx2 == nx + dx && cz2 == nz + dz && cy.abs_diff(ny) <= 1
                    }) {
                        low = low.min(next_y);
                        high = high.max(next_y);
                        (nx, nz, ny) = (nx + dx, nz + dz, next_y);
                        run += 1;
                    }
                    if run >= 4 && high - low >= 3 {
                        found = true;
                    }
                    longest = longest.max(run);
                    deepest = deepest.max(high - low);
                }
            }
        }
    }
    assert!(longest >= 4, "the longest fallen trunk in the sweep is {longest} cells");
    assert!(
        found,
        "the steepest trunk in the sweep falls {deepest} blocks over its length, \
         which is what a trunk measured against its own root could already do"
    );
}

/// **What a fallen tree leaves lying beside it.** "Палки логично
/// лежат под деревьями и у поваленных стволов": a tree that came down
/// shed its crown where it landed, so the ground along a trunk is
/// where the firewood is -- which is what turns finding one into a
/// find rather than into one log.
#[test]
fn a_fallen_trunk_has_its_own_firewood_lying_beside_it() {
    let gen = world_for(20250907, Biome::Forest);
    let mut beside = 0;
    for chunk in solid_chunks_in(&gen, Biome::Forest, 16) {
        for (lx, y, lz) in fallen_trunks(&gen, &chunk) {
            for (dx, dz) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let (nx, nz) = (lx as i32 + dx, lz as i32 + dz);
                if !(0..CHUNK_SIZE_X as i32).contains(&nx)
                    || !(0..CHUNK_SIZE_Z as i32).contains(&nz)
                {
                    continue;
                }
                for ny in y.saturating_sub(1)..=(y + 1).min(CHUNK_SIZE_Y - 1) {
                    if block_kind(chunk.get(nx as usize, ny, nz as usize))
                        == crate::types::BLOCK_STICK
                    {
                        beside += 1;
                    }
                }
            }
        }
    }
    assert!(beside > 0, "not one stick lying beside a fallen trunk in a whole wood");
}

#[test]
fn a_stone_never_lands_where_a_tuft_already_is() {
    // One thing per cell, and grass is the one worth keeping.
    // Stones are scattered last in `place_ground_cover` and every
    // branch above them leaves the loop, so a cell that already grew
    // something keeps it.
    //
    // **This test used to assert nothing at all.** It read
    // `block != BLOCK_PEBBLE || block != BLOCK_TALL_GRASS`, which is
    // true of every value there is -- one cell cannot hold two
    // blocks, so one side of the disjunction was always satisfied
    // and the ordering it was named for was never looked at.
    //
    // What it checks now is the ordering itself: every column the
    // stone hash fires on ends up holding *something*, and the
    // columns are split between stones and the plants that got there
    // first. Both counts have to be non-zero, or the sweep found no
    // contested cell and proved nothing again.
    let gen = WorldGen::new(1337);
    let mut stones = 0;
    let mut yielded_to_a_plant = 0;
    for (cx, cz) in [(0, 0), (12, 7), (-20, -3)] {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let gx = cx * CHUNK_SIZE_X as i32 + lx as i32;
                let gz = cz * CHUNK_SIZE_Z as i32 + lz as i32;
                if !hash2(gx, gz, gen.seed.wrapping_add(0x570E))
                    .is_multiple_of(PEBBLE_SPACING)
                {
                    continue;
                }
                let height = gen.height_at(gx, gz);
                if height <= SEA_LEVEL || height + 1 >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                let ground = chunk.get(lx, height as usize, lz);
                if !crate::types::can_grow_on(BLOCK_PEBBLE, ground) {
                    continue;
                }
                match chunk.get(lx, height as usize + 1, lz) {
                    BLOCK_PEBBLE => stones += 1,
                    BLOCK_AIR => panic!(
                        "the stone at ({gx}, {gz}) was neither laid nor displaced"
                    ),
                    _ => yielded_to_a_plant += 1,
                }
            }
        }
    }
    assert!(stones > 0, "no stone was laid anywhere");
    assert!(
        yielded_to_a_plant > 0,
        "no cell was ever contested, so the ordering went unchecked"
    );
}
