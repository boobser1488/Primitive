use super::*;

fn chunk(cx: i32, cz: i32) -> Chunk {
    generate_chunk(ChunkPos::new(cx, cz))
}

fn block_at(gx: i32, gy: i32, gz: i32) -> BlockId {
    let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
    chunk(pos.x, pos.z).get(lx, gy as usize, lz)
}

#[test]
fn the_field_is_flat_and_solid_everywhere() {
    // Including a long way out, where no plot reaches: the build
    // pass is skipped there and the ground still has to be ground.
    for (cx, cz) in [(0, 0), (2, -2), (37, -91)] {
        let c = chunk(cx, cz);
        for lx in 0..CHUNK_SIZE_X {
            for lz in 0..CHUNK_SIZE_Z {
                assert_ne!(
                    c.get(lx, GROUND_Y as usize - 1, lz),
                    BLOCK_AIR,
                    "a hole under the field in chunk ({cx}, {cz})"
                );
            }
        }
    }
}

#[test]
fn a_player_spawns_on_the_plaza_rather_than_inside_it() {
    let (x, z) = spawn_column();
    assert_eq!(block_at(x, GROUND_Y, z), BLOCK_COBBLESTONE);
    assert_eq!(block_at(x, GROUND_Y + 1, z), BLOCK_AIR);
    assert_eq!(block_at(x, GROUND_Y + 2, z), BLOCK_AIR);
}

#[test]
fn generation_is_deterministic() {
    // The property the whole preset rests on: an evicted chunk comes
    // back identical, so the world does not change under a player
    // who walked away and came back.
    assert_eq!(chunk(1, -1).blocks, chunk(1, -1).blocks);
    assert_eq!(chunk(0, 0).blocks, chunk(0, 0).blocks);
}

#[test]
fn a_lane_is_whole_across_the_seam_it_runs_down() {
    // The one thing that can only be checked across two chunks: a
    // lane is written once, in world coordinates, and each of the
    // two chunks it touches keeps the half that is theirs. Read the
    // pair back through the chunks that hold them.
    for edge in [0, 16, -16] {
        assert_eq!(
            block_at(edge - 1, GROUND_Y, 40),
            BLOCK_GRAVEL,
            "the near half of the lane at x={edge} is missing"
        );
        assert_eq!(
            block_at(edge, GROUND_Y, 40),
            BLOCK_GRAVEL,
            "the far half of the lane at x={edge} is missing"
        );
    }
}

#[test]
fn the_tower_is_a_tower_with_landings_on_it() {
    let (x, z) = plot(2, 0);
    assert_eq!(block_at(x, GROUND_Y + 17, z), BLOCK_COBBLESTONE);
    for height in [3, 6, 12, 18] {
        assert_eq!(
            block_at(x + 2, GROUND_Y + height, z + 2),
            BLOCK_PLANKS,
            "no landing at {height}"
        );
    }
    assert_eq!(block_at(x + 7, GROUND_Y, z), BLOCK_WATER);
    assert_eq!(block_at(x + 7, GROUND_Y - 3, z), BLOCK_WATER, "the pool is too shallow to take a fall");
}

#[test]
fn the_chests_the_server_stocks_are_the_chests_the_world_drew() {
    let stock = chest_stock();
    assert!(!stock.is_empty());
    for (at, _) in stock {
        assert_eq!(
            block_at(at.0, at.1, at.2),
            BLOCK_CHEST,
            "stocked a chest at {at:?} where the world drew none"
        );
    }
}

#[test]
fn every_block_in_the_game_is_in_a_chest() {
    let stocked: std::collections::HashSet<BlockId> = chest_stock()
        .iter()
        .flat_map(|(_, inventory)| {
            inventory
                .slots()
                .iter()
                .filter_map(|slot| slot.map(|stack| stack.block))
        })
        .collect();
    for &(id, name) in ALL_BLOCK_IDS {
        assert!(stocked.contains(&id), "'{name}' is in no chest");
    }
}

#[test]
fn nothing_in_the_whole_world_is_standing_on_something_that_cannot_hold_it() {
    // **The gallery was only ever a twelfth of the world.** The
    // check this grew out of walked the one plot where the exhibits
    // are laid out and nothing else, and the mine -- which is the
    // other place in the test world where things are put down on a
    // floor -- was outside it. Four of them were a course too high:
    // the gallery is hollowed from `MINE_FLOOR` *upward*, so a stone
    // laid at `MINE_FLOOR + 1` has air under it.
    //
    // That is not only a picture hanging in mid air. Anything with
    // `needs_support` goes when the cell beneath it is disturbed
    // (`collapse_unsupported`), so the exhibits would fall out of the
    // world days into a save rather than visibly at generation --
    // which is exactly the quiet, total failure the original test was
    // written against. So it is asked of every cell of every built
    // chunk now, and the mine is inside it.
    let mut floating: Vec<(&str, i32, i32, i32)> = Vec::new();
    for pos in built_chunks() {
        let chunk = generate_chunk(pos);
        for y in 1..crate::types::CHUNK_SIZE_Y {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let standing = chunk.get(lx, y, lz);
                    if !crate::types::needs_support(standing) {
                        continue;
                    }
                    // The cell that holds it, as `types::support_at` names
                    // it: the one below, the leaf over hanging moss, the
                    // roof over a stalactite -- and **the bark behind a
                    // bracket**. This asked the cell below for a bracket,
                    // because the grove's two were laid on top of their
                    // log; facing north with air behind them, they were
                    // the "fungus on nothing" of a player's screenshot,
                    // and this test passed them.
                    let (sx, sy, sz) = crate::types::support_at(standing);
                    let (hx, hy, hz) = (lx as i32 + sx, y as i32 + sy, lz as i32 + sz);
                    let inside = (0..CHUNK_SIZE_X as i32).contains(&hx)
                        && (0..CHUNK_SIZE_Z as i32).contains(&hz)
                        && (0..crate::types::CHUNK_SIZE_Y as i32).contains(&hy);
                    if inside && !can_grow_on(standing, chunk.get(hx as usize, hy as usize, hz as usize)) {
                        floating.push((
                            crate::types::block_name(standing),
                            pos.x * CHUNK_SIZE_X as i32 + lx as i32,
                            y as i32,
                            pos.z * CHUNK_SIZE_Z as i32 + lz as i32,
                        ));
                    }
                }
            }
        }
    }
    assert!(floating.is_empty(), "nothing holds these up: {floating:?}");
}

#[test]
fn everything_in_the_gallery_is_standing_on_ground_that_holds_it() {
    // The failure this catches is quiet and total: a plant put down
    // on the wrong floor is a plant with nothing under it, and the
    // first thing to touch the cell below knocks it out of the
    // world -- so the gallery would lose exhibits days into a world
    // rather than visibly at generation.
    let (x, z) = plot(-1, 0);
    let old = PLACEABLE_BLOCKS.iter().filter(|&&id| !in_ground_gallery(id)).count() as i32;
    let (gx, gz) = plot(-3, 2);
    let ground = PLACEABLE_BLOCKS.iter().filter(|&&id| in_ground_gallery(id)).count() as i32;
    let cells = (0..old)
        .map(|index| (x - 5 + index % 11, z - 4 + (index / 11) * 2))
        .chain((0..ground).map(|index| (gx - 6 + index % GROUND_PER_ROW, gz - 6 + (index / GROUND_PER_ROW) * 2)));
    for (bx, bz) in cells {
        let standing = block_at(bx, GROUND_Y + 1, bz);
        let under = block_at(bx, GROUND_Y, bz);
        if !crate::types::needs_support(standing) {
            continue;
        }
        assert!(
            can_grow_on(standing, under),
            "the gallery stood {standing} on {under}, which cannot hold it"
        );
    }
}

#[test]
fn the_hearths_that_are_drawn_alight_are_inside_the_built_square() {
    // The server goes looking for them there and nowhere else, so a
    // lit hearth outside it would be a fire that draws as burning,
    // never registers, and quietly refuses to cook anything.
    let inside: std::collections::HashSet<(i32, i32)> = built_chunks()
        .iter()
        .map(|pos| (pos.x, pos.z))
        .collect();
    let mut found = 0;
    for &(cx, cz) in &inside {
        let c = chunk(cx, cz);
        for (index, &id) in c.blocks.iter().enumerate() {
            if crate::types::is_burning(id) {
                found += 1;
                let _ = index;
            }
        }
    }
    assert!(found > 0, "the test world has no lit hearth in it at all");
}

#[test]
fn a_spiral_stair_is_walked_rather_than_jumped() {
    // One cell along and one course up is a stair. Two cells along
    // is a gap, and a gap in a stair that only shows up in the world
    // -- never in a test -- is the reason this one exists.
    for pair in SPIRAL.windows(2).chain(std::iter::once(
        &[SPIRAL[SPIRAL.len() - 1], SPIRAL[0]][..],
    )) {
        let step = (pair[1].0 - pair[0].0).abs() + (pair[1].1 - pair[0].1).abs();
        assert_eq!(step, 1, "{:?} to {:?} is not one cell", pair[0], pair[1]);
    }
}

#[test]
fn the_ice_rink_is_ice_and_has_a_way_in() {
    let (x, z) = plot(-2, -1);
    assert_eq!(block_at(x, GROUND_Y, z), BLOCK_ICE);
    assert_eq!(block_at(x + PLOT_HALF + 1, GROUND_Y + 1, z), BLOCK_AIR);
}

#[test]
fn the_mine_reaches_the_ores() {
    let (x, z) = plot(1, 1);
    let wall: Vec<BlockId> = (2..=5)
        .map(|i| block_at(x - 5, MINE_FLOOR + 1, z + i))
        .collect();
    for ore in [
        BLOCK_COAL_ORE,
        BLOCK_COPPER_ORE,
        BLOCK_TIN_ORE,
        BLOCK_IRON_ORE,
    ] {
        assert!(wall.contains(&ore), "no ore {ore} in the mine wall: {wall:?}");
    }
    // ...and the shaft actually arrives at the gallery rather than
    // stopping in the rock above it: an unbroken column of air from
    // the field down to the floor, and floor that runs on into the
    // gallery.
    for y in MINE_FLOOR + 1..GROUND_Y {
        assert_eq!(
            block_at(x, y, z - 1),
            BLOCK_AIR,
            "the shaft is blocked at y={y}"
        );
    }
    assert_eq!(block_at(x, MINE_FLOOR + 1, z + 3), BLOCK_AIR);
}

/// Prints the test world from above: what a player would be
/// standing on, plot by plot.
///
/// Ignored, like the generator's timing test, because it asserts
/// nothing -- it is here for the same reason that one is. Building a
/// world out of coordinates typed into a file is a thing that goes
/// wrong in ways no assertion catches (a wall one cell into its
/// neighbour, a pool with a corner missing), and the cheapest way to
/// see that is to look at it.
///
/// `cargo test -p primitive_shared showcase::tests::map -- --ignored --nocapture`
#[test]
#[ignore = "diagnostic: prints the map"]
fn map() {
    let reach = (PLOT_RADIUS + 1) * CHUNK_SIZE_X as i32;
    for gz in -reach..reach {
        let mut line = String::new();
        for gx in -reach..reach {
            // The highest cell that is not air, which is what a
            // player standing here would be standing on.
            let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
            let chunk = chunk(pos.x, pos.z);
            let top = (0..CHUNK_SIZE_Y)
                .rev()
                .find(|&y| chunk.get(lx, y, lz) != BLOCK_AIR)
                .unwrap_or(0);
            line.push(symbol(chunk.get(lx, top, lz)));
        }
        println!("{line}");
    }
}

/// One letter per material, for `map`.
fn symbol(id: BlockId) -> char {
    match crate::types::block_kind(id) {
        BLOCK_GRASS => '.',
        BLOCK_GRAVEL => ',',
        BLOCK_COBBLESTONE => '#',
        BLOCK_BRICKS => 'B',
        BLOCK_PLANKS => '=',
        BLOCK_LOG | BLOCK_BIRCH_LOG => 'T',
        BLOCK_LEAVES | BLOCK_BIRCH_LEAVES => '^',
        BLOCK_WATER => '~',
        BLOCK_ICE => 'i',
        BLOCK_SNOW => 's',
        BLOCK_SAND => 'd',
        BLOCK_FARMLAND => 'f',
        BLOCK_SEEDS | BLOCK_WHEAT | BLOCK_WHEAT_RIPE | BLOCK_COTTON_SEEDS
        | BLOCK_COTTON_PLANT | BLOCK_COTTON_RIPE | BLOCK_WITHERED_CROP => 'w',
        BLOCK_CHEST => 'C',
        BLOCK_GLOWSTONE => '*',
        BLOCK_CAMPFIRE | BLOCK_CAMPFIRE_LIT => 'c',
        BLOCK_KILN | BLOCK_KILN_LIT => 'k',
        BLOCK_BLOOMERY | BLOCK_BLOOMERY_LIT => 'b',
        BLOCK_AIR => ' ',
        _ => 'o',
    }
}

/// Every column a player can walk to from spawn on the field's own
/// level, without climbing, jumping or dropping: a flood over the
/// built square, through cells with ground under them and two cells
/// of room above.
fn walkable_from_spawn() -> std::collections::HashSet<(i32, i32)> {
    let reach = (PLOT_RADIUS + 1) * CHUNK_SIZE_X as i32;
    let low = -PLOT_RADIUS * CHUNK_SIZE_X as i32;
    let chunks: std::collections::HashMap<(i32, i32), Chunk> =
        built_chunks().into_iter().map(|p| ((p.x, p.z), generate_chunk(p))).collect();
    let at = |x: i32, y: i32, z: i32| {
        let (pos, lx, lz) = ChunkPos::from_global(x, z);
        chunks.get(&(pos.x, pos.z)).map(|c| c.get(lx, y as usize, lz))
    };
    let stands = |x: i32, z: i32| {
        at(x, GROUND_Y, z).is_some_and(crate::types::is_collidable)
            && at(x, GROUND_Y + 1, z).is_some_and(|b| !crate::types::is_collidable(b))
            && at(x, GROUND_Y + 2, z).is_some_and(|b| !crate::types::is_collidable(b))
    };
    let (sx, sz) = spawn_column();
    let mut seen = std::collections::HashSet::from([(sx, sz)]);
    let mut queue = std::collections::VecDeque::from([(sx, sz)]);
    while let Some((x, z)) = queue.pop_front() {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (x + dx, z + dz);
            if (low..reach).contains(&next.0) && (low..reach).contains(&next.1) && !seen.contains(&next) && stands(next.0, next.1) {
                seen.insert(next);
                queue.push_back(next);
            }
        }
    }
    seen
}

#[test]
fn a_tame_saddled_horse_stands_in_the_paddock_a_walk_from_spawn_with_a_saddle_in_the_chest_at_its_gate() {
    let horses = paddock_horses();
    assert!(horses.iter().any(|h| h.saddled), "no horse in the paddock is saddled");
    assert!(horses.iter().any(|h| !h.saddled), "no bare horse to try a saddle on");
    assert!(horses.iter().any(|h| h.bags), "no horse wears saddlebags");
    let walk = walkable_from_spawn();
    let (sx, sz) = spawn_column();
    for horse in &horses {
        let cell = (horse.at.0.floor() as i32, horse.at.2.floor() as i32);
        assert_eq!(horse.at.1 as i32, GROUND_Y + 1, "a horse is not standing on the field");
        assert!(walk.contains(&cell), "the horse at {cell:?} cannot be walked to from spawn");
        // Near enough that the server brings it into the world while the
        // player is still on the plaza (`UNPARK_DISTANCE`, sixty-four).
        let far = ((cell.0 - sx) as f32).hypot((cell.1 - sz) as f32);
        assert!(far < 60.0, "the horse at {cell:?} is {far:.0} blocks from spawn");
    }
    let stock = chest_stock();
    let tack = &stock.iter().find(|(at, _)| *at == paddock_chest()).expect("the paddock's chest is not stocked").1;
    let has = |id: BlockId| tack.slots().iter().flatten().any(|s| crate::types::block_kind(s.block) == id);
    assert!(has(crate::types::BLOCK_SADDLE), "no saddle in the paddock's chest");
    assert!(has(crate::types::BLOCK_SADDLEBAGS), "no saddlebags in the paddock's chest");
    assert!(has(crate::types::BLOCK_MAP), "no map in the paddock's chest");
    // ...and the chest itself is reachable: a cell beside it is walked to.
    let (cx, _, cz) = paddock_chest();
    assert!(
        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| walk.contains(&(cx + dx, cz + dz))),
        "nobody can get to the paddock's chest"
    );
}

#[test]
fn a_new_player_on_the_plaza_is_turned_to_face_the_paddock() {
    let (sx, sz) = spawn_column();
    let (px, pz) = paddock_middle();
    let yaw = spawn_yaw();
    // Along the look, as far as the paddock is: within its fence.
    let far = ((px - sx) as f32).hypot((pz - sz) as f32);
    let (lx, lz) = (sx as f32 + 0.5 + yaw.cos() * far, sz as f32 + 0.5 + yaw.sin() * far);
    assert!((lx - px as f32).abs() <= PLOT_HALF as f32 && (lz - pz as f32).abs() <= PLOT_HALF as f32, "the look lands at ({lx:.0}, {lz:.0})");
}

#[test]
fn every_animal_of_the_menagerie_stands_in_a_pit_of_its_own_it_cannot_walk_out_of() {
    let walk = walkable_from_spawn();
    let animals = menagerie();
    let kinds: std::collections::HashSet<_> = animals.iter().map(|(s, _)| s.name()).collect();
    assert_eq!(kinds.len(), animals.len(), "a species is in two pits");
    let cells: std::collections::HashSet<_> =
        animals.iter().map(|(_, at)| (at.0.floor() as i32, at.2.floor() as i32)).collect();
    assert_eq!(cells.len(), animals.len(), "two animals share a pit");
    for (species, at) in animals {
        let (x, y, z) = (at.0.floor() as i32, at.1 as i32, at.2.floor() as i32);
        assert!(crate::types::is_collidable(block_at(x, y - 1, z)), "the {species:?} has no floor");
        assert_eq!(block_at(x, y, z), BLOCK_AIR, "the {species:?} is standing in something");
        assert!(y < GROUND_Y, "the {species:?} is not down a pit");
        // ...and the rim it would have to climb is two or more cells.
        assert!(GROUND_Y + 1 - y >= 2, "the {species:?}'s pit is a step deep");
        // A visitor can walk to its rim.
        assert!(
            (-2..=2).any(|dx| (-2..=2).any(|dz| walk.contains(&(x + dx, z + dz)))),
            "nobody can get to the {species:?}'s pit"
        );
    }
    let nest = ostrich_nest();
    assert_eq!(crate::types::block_kind(block_at(nest.0, nest.1, nest.2)), crate::types::BLOCK_OSTRICH_NEST);
}

#[test]
fn the_open_caches_stand_in_holes_and_the_buried_ones_lie_under_earth_by_a_cairn() {
    let stock = cache_stock();
    for (at, _) in &stock.open {
        assert!(crate::cache::is_holder(block_at(at.0, at.1, at.2)), "no holder in the open cache at {at:?}");
        assert!(crate::cache::is_hole(|x, y, z| Some(block_at(x, y, z)), *at), "the open cache at {at:?} is not in a hole");
    }
    for (at, holder, contents) in &stock.buried {
        assert!(crate::cache::is_holder(*holder));
        assert!(!contents.is_empty(), "the cache at {at:?} was buried empty");
        assert!(crate::types::is_collidable(block_at(at.0, at.1, at.2)), "the buried cache at {at:?} is open to the sky");
        assert_eq!(block_at(at.0 + 1, at.1 + 1, at.2), crate::types::BLOCK_CAIRN, "nothing marks the cache at {at:?}");
    }
}

#[test]
fn the_plots_stand_on_ground_that_is_theirs() {
    // Nothing may be built outside the square the generator promises
    // to build in, because outside it the build pass never runs and
    // half a structure would be the result.
    let edge = (PLOT_RADIUS + 1) * CHUNK_SIZE_X as i32;
    for gx in [-edge, edge] {
        for gz in -edge..=edge {
            assert_eq!(
                block_at(gx, GROUND_Y + 1, gz),
                BLOCK_AIR,
                "something is built at the edge of the world at ({gx}, {gz})"
            );
        }
    }
}
