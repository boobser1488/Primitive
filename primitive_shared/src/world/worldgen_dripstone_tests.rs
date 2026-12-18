use super::*;
use crate::dripstone::{grows_from, hangs, is_dripstone};
use crate::types::{block_kind, BLOCK_STALACTITE, BLOCK_STALAGMITE};

/// A block of chunks with caves under lowland limestone in it, generated
/// once for every test here: a debug build takes seconds a chunk.
fn sample() -> &'static [Chunk] {
    static SAMPLE: std::sync::OnceLock<Vec<Chunk>> = std::sync::OnceLock::new();
    SAMPLE.get_or_init(|| {
        let gen = WorldGen::new(2024);
        (-3..3).flat_map(|cx| (-3..3).map(move |cz| (cx, cz))).map(|(cx, cz)| gen.generate_chunk(ChunkPos::new(cx, cz))).collect()
    })
}

#[test]
fn caves_grow_stalactites_and_stalagmites() {
    let (mut hanging, mut standing) = (0, 0);
    for chunk in sample() {
        for &block in chunk.blocks.iter() {
            match block_kind(block) {
                BLOCK_STALACTITE => hanging += 1,
                BLOCK_STALAGMITE => standing += 1,
                _ => {}
            }
        }
    }
    assert!(hanging > 0 && standing > 0, "{hanging} stalactites and {standing} stalagmites in thirty-six chunks");
    // Most of the floor's spikes stand under a drip, so there are fewer
    // of them than there are drips -- but not a handful.
    assert!(standing * 4 >= hanging, "{standing} stalagmites under {hanging} stalactites: the drips land nowhere");
}

#[test]
fn no_dripstone_hangs_in_the_air_or_stands_on_anything_but_rock() {
    for chunk in sample() {
        for y in 1..CHUNK_SIZE_Y - 1 {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let block = chunk.get(lx, y, lz);
                    if !is_dripstone(block) {
                        continue;
                    }
                    let root = if hangs(block) { chunk.get(lx, y + 1, lz) } else { chunk.get(lx, y - 1, lz) };
                    // Rock, **or the cell of the same column under it**
                    // (`dripstone::stands_on`): a spike is two to four
                    // cells now and only its root touches the rock.
                    assert!(
                        crate::dripstone::stands_on(block, root),
                        "{block:#x} at {lx},{y},{lz} of {:?} grows from {root:#x}",
                        chunk.pos
                    );
                    assert!(crate::types::can_grow_on(block, root), "the collapse pass would take {block:#x} down");
                }
            }
        }
    }
}

/// **A spike is a column now, and it is drawn as one spike.** Two to
/// four cells (`dripstone::column`), shaft under shaft under a tip, and
/// now and then the hanging one and the standing one meet into a
/// pillar. The counts are the evidence that the generator lays columns
/// at all rather than one lone cell every time.
#[test]
fn a_cave_grows_columns_of_more_than_one_cell_and_now_and_then_a_pillar() {
    use crate::dripstone::{size, SHAFT};
    let (mut tall, mut lone, mut pillars) = (0, 0, 0);
    for chunk in sample() {
        for y in 1..CHUNK_SIZE_Y - 1 {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let block = chunk.get(lx, y, lz);
                    if !is_dripstone(block) {
                        continue;
                    }
                    // The root of a column: the cell its rock is under.
                    let root = if hangs(block) { chunk.get(lx, y + 1, lz) } else { chunk.get(lx, y - 1, lz) };
                    if block_kind(root) == block_kind(block) {
                        continue; // counted at the root
                    }
                    if size(block) == SHAFT {
                        tall += 1;
                    } else {
                        lone += 1;
                        if hangs(block) {
                            // The air under it, down to the floor or to
                            // whatever is already standing there.
                            let mut air = 0;
                            let mut under = y;
                            while under > 1 && chunk.get(lx, under - 1, lz) == BLOCK_AIR {
                                air += 1;
                                under -= 1;
                            }
                            let met = block_kind(chunk.get(lx, under - 1, lz)) == BLOCK_STALAGMITE;
                            assert!(
                                air < 2 || met,
                                "a one-cell stalactite at {lx},{y},{lz} of {:?} with {air} cells of room under it",
                                chunk.pos
                            );
                        }
                    }
                    // A pillar: a standing column whose tip touches a
                    // hanging one.
                    if block_kind(block) == BLOCK_STALAGMITE {
                        let mut up = y;
                        while up + 1 < CHUNK_SIZE_Y && block_kind(chunk.get(lx, up + 1, lz)) == BLOCK_STALAGMITE {
                            up += 1;
                        }
                        if block_kind(chunk.get(lx, up + 1, lz)) == BLOCK_STALACTITE {
                            pillars += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(tall > 0 && pillars > 0, "{tall} columns and {pillars} pillars: the water builds neither");
    // **A single cell is what a passage with no room in it gets**, and
    // nothing else: every lone stalactite here had either less than two
    // cells of air under it or a spike already rising to meet it.
    // Counted rather than asserted as a ratio, because most of the
    // world's cave cells are in passages a spike cannot stand up in and
    // a ratio would be measuring the caves instead of the dripstone.
    assert!(
        lone > 0,
        "no single cells at all: a passage one cell high should still get its spike ({tall} columns)"
    );
}

/// **Only the rock water dissolves** (`dripstone::forms_in`): no spike
/// grows out of granite, sandstone or plain stone in a new world. The
/// rock a spike is *held* by is a wider list on purpose -- see
/// `forms_in` for the world that would have rained its stalactites.
#[test]
fn dripstone_grows_out_of_the_carbonates_and_out_of_nothing_else() {
    for chunk in sample() {
        for y in 1..CHUNK_SIZE_Y - 1 {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let block = chunk.get(lx, y, lz);
                    if !is_dripstone(block) {
                        continue;
                    }
                    let root = if hangs(block) { chunk.get(lx, y + 1, lz) } else { chunk.get(lx, y - 1, lz) };
                    assert!(
                        crate::dripstone::forms_in(root) || block_kind(root) == block_kind(block),
                        "{block:#x} at {lx},{y},{lz} of {:?} grew out of {}",
                        chunk.pos,
                        crate::types::block_name(root)
                    );
                }
            }
        }
    }
}

#[test]
fn dripstone_is_only_ever_underground() {
    for chunk in sample() {
        for y in 1..CHUNK_SIZE_Y - 1 {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let block = chunk.get(lx, y, lz);
                    if !is_dripstone(block) {
                        continue;
                    }
                    // ...save under a sea grotto's roof, which is a cave at
                    // the sea's own level: the sea a few cells under it
                    // (`cave_forms::over_the_sea`).
                    let grotto = (y.saturating_sub(4)..y).any(|down| chunk.get(lx, down, lz) == crate::types::BLOCK_WATER);
                    assert!(y as i32 <= SEA_LEVEL - 4 || grotto, "{block:#x} at {y}, where a cave is a hollow in a hill");
                    // Rock somewhere straight over it: under a roof,
                    // never under the open sky.
                    let roofed = (y + 1..CHUNK_SIZE_Y).any(|up| is_rock(block_kind(chunk.get(lx, up, lz))));
                    assert!(roofed, "{block:#x} at {lx},{y},{lz} of {:?} is under the sky", chunk.pos);
                }
            }
        }
    }
}

#[test]
fn a_limestone_roof_is_hung_with_more_dripstone_than_any_other_rock() {
    // Per roof cell, so a sample with more stone than limestone in it
    // does not decide the answer.
    //
    // **Its own, wider sample**: limestone is the lowland's upper rock, a
    // few courses thick, and a cave under it is a find -- the shared
    // block of chunks has a hundred such roof cells against thousands of
    // stone. Several worlds are walked until both kinds are plentiful.
    let (mut lime_roof, mut lime_hung, mut other_roof, mut other_hung) = (0u32, 0u32, 0u32, 0u32);
    let chunks = [2024u32, 7, 42, 1337].into_iter().flat_map(|seed| {
        let gen = WorldGen::new(seed);
        (-5..5).flat_map(|cx| (-5..5).map(move |cz| (cx, cz))).map(move |(cx, cz)| gen.generate_chunk(ChunkPos::new(cx, cz)))
    });
    for chunk in chunks {
        if lime_roof > 1000 && other_roof > 1000 {
            break;
        }
        for y in (BEDROCK_TOP + 1) as usize..=(SEA_LEVEL - 4) as usize {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let here = chunk.get(lx, y, lz);
                    let above = chunk.get(lx, y + 1, lz);
                    if !grows_from(above) || !(here == BLOCK_AIR || hangs(here)) {
                        continue;
                    }
                    let hung = u32::from(hangs(here));
                    if block_kind(above) == BLOCK_LIMESTONE {
                        lime_roof += 1;
                        lime_hung += hung;
                    } else {
                        other_roof += 1;
                        other_hung += hung;
                    }
                }
            }
        }
    }
    assert!(lime_roof > 200 && other_roof > 200, "too few roofs to compare: {lime_roof} of limestone, {other_roof} of other rock");
    let lime = f64::from(lime_hung) / f64::from(lime_roof);
    let other = f64::from(other_hung) / f64::from(other_roof);
    assert!(lime > other * 2.0, "limestone {lime:.3} a roof cell against {other:.3} for the rest");
}
