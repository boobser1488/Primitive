use super::*;
use crate::dripstone::{form, forms_in, hangs, is_dripstone, Form};
use crate::types::{block_kind, BLOCK_GRANITE, BLOCK_STONE, BLOCK_TRAVERTINE};

/// One block of a planet's chunks, generated once with the cave's forms and
/// once without: a debug build takes seconds a chunk. The block the spike
/// tests walk (`worldgen_dripstone_tests::sample`), which has wet limestone
/// caves under it.
fn both() -> &'static (Vec<Chunk>, Vec<Chunk>) {
    static BOTH: std::sync::OnceLock<(Vec<Chunk>, Vec<Chunk>)> = std::sync::OnceLock::new();
    BOTH.get_or_init(|| {
        let at = || (-3..3).flat_map(|cx| (-3..3).map(move |cz| ChunkPos::new(cx, cz)));
        let on = WorldGen::with_scale(2024, Preset::Normal, Zone::default(), Scale::Planet).with_cave_forms(true);
        let off = WorldGen::with_scale(2024, Preset::Normal, Zone::default(), Scale::Planet).with_cave_forms(false);
        (at().map(|pos| on.generate_chunk(pos)).collect(), at().map(|pos| off.generate_chunk(pos)).collect())
    })
}

/// **How far a world's columns are from its planet's**: the generator
/// works in the planet's coordinates and a chunk is asked for by the
/// world's (`WorldGen::generate_chunk`), a whole number of chunks apart.
/// Forgetting it is what made the first measurements of the damp chambers
/// and of the spring's seam read nonsense: both compared a world chunk with
/// a planet position.
fn planet_shift(gen: &WorldGen) -> (i32, i32) {
    let (sx, sz) = (CHUNK_SIZE_X as i32, CHUNK_SIZE_Z as i32);
    (gen.planet_origin.0.div_euclid(sx) * sx, gen.planet_origin.1.div_euclid(sz) * sz)
}

/// Whether a planet column's chamber counts as wet: `grow_cave_forms`' own
/// question, asked of the same tiles.
fn wet_at(gen: &WorldGen, px: i32, pz: i32) -> bool {
    let here = super::features::column(gen, px, pz);
    here.water > here.height || gen.humidity(px, pz) > 0.15
}

/// The cell a piece of dripstone grows out of: the roof over a hanging one,
/// the floor under a standing one.
fn root_of(chunk: &Chunk, lx: usize, y: usize, lz: usize) -> BlockId {
    let block = chunk.get(lx, y, lz);
    if hangs(block) {
        chunk.get(lx, y + 1, lz)
    } else {
        chunk.get(lx, y - 1, lz)
    }
}

fn cells() -> impl Iterator<Item = (usize, usize, usize)> {
    (1..CHUNK_SIZE_Y - 1).flat_map(|y| (0..CHUNK_SIZE_Z).flat_map(move |lz| (0..CHUNK_SIZE_X).map(move |lx| (lx, y, lz))))
}

/// **What was asked**: more of it, and more kinds of it. Every form a cave
/// grows on the floor and the roof turns up in a block of wet limestone
/// country, and the cave holds noticeably more dripstone than the spikes
/// alone gave it.
#[test]
fn a_planets_limestone_caves_grow_every_form_and_much_more_dripstone_than_the_spikes_alone() {
    let (on, off) = both();
    let count = |chunks: &[Chunk]| chunks.iter().map(|c| c.blocks.iter().filter(|&&b| is_dripstone(b)).count()).sum::<usize>();
    let (with, without) = (count(on), count(off));
    let mut seen = std::collections::HashSet::new();
    for chunk in on {
        for &block in chunk.blocks.iter() {
            if is_dripstone(block) {
                seen.insert(std::mem::discriminant(&form(block)));
            }
        }
    }
    println!("dripstone: {with} with the forms, {without} without; {} forms seen", seen.len());
    assert!(with * 2 >= without * 3, "{with} pieces with the forms against {without} without: not noticeably denser");
    for wanted in [Form::Straws, Form::Curtain(false), Form::Flowstone, Form::Rimstone, Form::Massive, Form::Capital] {
        assert!(seen.contains(&std::mem::discriminant(&wanted)), "no {wanted:?} in thirty-six chunks of limestone country");
    }
}

/// **Granite stays bare**, and so does every rock the water does not
/// dissolve: a form grows out of the carbonates or out of more of its own
/// column, and nothing else -- which is what lets a player read the rock
/// off the cave.
#[test]
fn every_form_grows_out_of_the_carbonates_and_a_granite_cave_stays_bare() {
    let (on, _) = both();
    let mut granite_roofs = 0;
    for chunk in on {
        for (lx, y, lz) in cells() {
            let block = chunk.get(lx, y, lz);
            let above = chunk.get(lx, y + 1, lz);
            if matches!(block_kind(above), BLOCK_GRANITE | BLOCK_STONE) {
                granite_roofs += 1;
                // Nothing hangs from it. A stalagmite under it stands on the
                // limestone floor of a chamber cut through two beds.
                assert!(!(is_dripstone(block) && hangs(block)), "{block:#x} hangs from {} at {lx},{y},{lz}", crate::types::block_name(above));
            }
            if !is_dripstone(block) {
                continue;
            }
            let root = root_of(chunk, lx, y, lz);
            assert!(
                forms_in(root) || block_kind(root) == block_kind(block),
                "{:?} at {lx},{y},{lz} of {:?} grew out of {}",
                form(block),
                chunk.pos,
                crate::types::block_name(root)
            );
            assert!(crate::types::can_grow_on(block, root), "the collapse pass would take {:?} down", form(block));
        }
    }
    assert!(granite_roofs > 100, "only {granite_roofs} roofs of other rock to look under");
}

/// **The forms only fill air**: under the caves' ceiling, every cell the
/// forms changed was air the spikes left -- the spikes stand where they
/// stood, and no rock moved. This is the property that makes the pass safe
/// to add to a planet already on a disk (the module note).
#[test]
fn the_cave_forms_only_ever_fill_air_the_spikes_left() {
    let (on, off) = both();
    let mut filled = 0;
    for (a, b) in on.iter().zip(off) {
        for (lx, y, lz) in cells() {
            if y as i32 > SEA_LEVEL - 4 {
                continue;
            }
            let (now, before) = (a.get(lx, y, lz), b.get(lx, y, lz));
            if now != before {
                assert_eq!(before, BLOCK_AIR, "{before:#x} at {lx},{y},{lz} of {:?} became {now:#x}", a.pos);
                assert!(is_dripstone(now), "{now:#x} is not a form");
                filled += 1;
            }
        }
    }
    assert!(filled > 0, "the forms filled nothing");
}

/// **An older world is drawn by its own generator**: only a planet grows
/// the forms, and the switch reads the scale before the environment.
#[test]
fn only_a_planet_grows_the_cave_forms() {
    for scale in [Scale::Regional, Scale::Earth, Scale::Landforms] {
        let gen = WorldGen::with_scale(2024, Preset::Normal, Zone::default(), scale);
        assert!(!gen.cave_forms(), "a {} world grows the cave's forms", scale.name());
    }
}

/// **A damp chamber is a place**: the forms crowd where the region says
/// damp, so the same rock under the same sky holds several times more of
/// them in one chamber than in the next.
#[test]
fn the_forms_crowd_in_the_damp_chambers() {
    let (on, off) = both();
    let gen = WorldGen::with_scale(2024, Preset::Normal, Zone::default(), Scale::Planet);
    let (shift_x, shift_z) = planet_shift(&gen);
    let mut wetness = std::collections::HashMap::new();
    let (mut damp, mut damp_roofs, mut other, mut other_roofs) = (0u32, 0u32, 0u32, 0u32);
    for (a, b) in on.iter().zip(off) {
        let (ox, oz) = (a.pos.x * CHUNK_SIZE_X as i32, a.pos.z * CHUNK_SIZE_Z as i32);
        for (lx, y, lz) in cells() {
            if y as i32 > SEA_LEVEL - 4 || b.get(lx, y, lz) != BLOCK_AIR || !forms_in(a.get(lx, y + 1, lz)) {
                continue;
            }
            let grew = u32::from(is_dripstone(a.get(lx, y, lz)));
            let (px, pz) = (ox + lx as i32 + shift_x, oz + lz as i32 + shift_z);
            let wet = *wetness.entry((px, pz)).or_insert_with(|| wet_at(&gen, px, pz));
            if gen.damp_chamber(px, y as i32, pz, wet) {
                (damp, damp_roofs) = (damp + grew, damp_roofs + 1);
            } else {
                (other, other_roofs) = (other + grew, other_roofs + 1);
            }
        }
    }
    assert!(damp_roofs > 20 && other_roofs > 20, "{damp_roofs} damp roofs and {other_roofs} others: too few to compare");
    let (damp, other) = (f64::from(damp) / f64::from(damp_roofs), f64::from(other) / f64::from(other_roofs));
    assert!(damp > other * 1.5, "a damp roof grows {damp:.3} a cell and any other {other:.3}");
}

/// **Every water find that is placed stands somewhere, and is whole in
/// every chunk it crosses** -- the features' own promise
/// (`a_find_is_whole_across_a_chunk_seam`), asked of the ones not in
/// `FeatureKind::ALL`. A spring's travertine is where its plan put it; a
/// grotto's carved cells, once it is placed, are open -- the sea, its ice,
/// the air, or a form the cave pass hung there afterwards -- and never the
/// rock it was cut out of. A find that is not ready is placed nowhere and
/// not asked (`features::water_find_ready`).
#[test]
fn every_water_find_that_is_placed_stands_somewhere_and_is_whole_across_a_seam() {
    for kind in FeatureKind::OF_THE_WATER.into_iter().filter(|&k| super::features::water_find_ready(k)) {
        let mut found = None;
        'seeds: for seed in [1337u32, 42, 7, 2024, 99, 31337] {
            let gen = WorldGen::with_scale(seed, Preset::Normal, Zone::default(), Scale::Planet).with_cave_forms(true);
            for cz in -16..16 {
                for cx in -16..16 {
                    if let Some(site) = gen.feature_site(kind, cx, cz) {
                        found = Some((gen, site));
                        break 'seeds;
                    }
                }
            }
        }
        let (gen, site) = found.unwrap_or_else(|| panic!("not one {} on six seeds", kind.name()));
        println!("{} at {},{} on ground {}", kind.name(), site.x, site.z, site.ground);
        let mut planned = std::collections::HashMap::new();
        gen.plan_feature(&site, &mut |x, y, z, id, overwrite| {
            if overwrite {
                planned.insert((x, y, z), id);
            }
        });
        let mut chunks = std::collections::HashMap::new();
        let (shift_x, shift_z) = planet_shift(&gen);
        let mut checked = 0;
        for (&(x, y, z), &id) in &planned {
            let (pos, lx, lz) = ChunkPos::from_global(x - shift_x, z - shift_z);
            let chunk = chunks.entry(pos).or_insert_with(|| gen.generate_chunk(pos));
            let found = chunk.get(lx, y as usize, lz);
            let whole = match id {
                BLOCK_TRAVERTINE => found == BLOCK_TRAVERTINE,
                BLOCK_AIR | crate::types::BLOCK_WATER if kind == FeatureKind::SeaGrotto => {
                    found == BLOCK_AIR || crate::types::is_liquid(found) || found == crate::types::BLOCK_ICE || is_dripstone(found)
                }
                _ => continue,
            };
            assert!(whole, "the {}'s cell at {x},{y},{z} planned {id:#x} is {found:#x}", kind.name());
            checked += 1;
        }
        assert!(checked > 20, "a {} of {checked} cells", kind.name());
        println!("{}: {checked} cells whole across {} chunks", kind.name(), chunks.len());
    }
}

/// **Where to photograph it**: prints the densest cluster of forms and a
/// granite-roofed chamber in the block of chunks the tests walk, the first
/// spring and grotto near the origin and a column of bare karst, for
/// `engine::cave_forms_repro` to pin. A tool, not a test.
#[test]
#[ignore = "a tool: prints the places the cave's forms are photographed at"]
fn probe_places_to_photograph() {
    let (on, _) = both();
    let (mut best, mut best_at) = (0, (0, 0, 0));
    let (mut granite, mut granite_at) = (0, (0, 0, 0));
    for chunk in on {
        let (ox, oz) = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
        for (lx, y, lz) in cells() {
            if lx % 2 == 1 || lz % 2 == 1 || y % 2 == 1 || y as i32 > SEA_LEVEL - 4 || chunk.get(lx, y, lz) != BLOCK_AIR {
                continue;
            }
            let (mut forms, mut hard) = (0, 0);
            for dz in -4i32..=4 {
                for dx in -4i32..=4 {
                    for dy in -3i32..=3 {
                        let (x, yy, z) = (lx as i32 + dx, y as i32 + dy, lz as i32 + dz);
                        if !(0..16).contains(&x) || !(0..16).contains(&z) || yy < 1 {
                            continue;
                        }
                        let b = chunk.get(x as usize, yy as usize, z as usize);
                        if is_dripstone(b) && !matches!(form(b), Form::Spike(_)) {
                            forms += 1;
                        }
                        if b == BLOCK_AIR && block_kind(chunk.get(x as usize, yy as usize + 1, z as usize)) == BLOCK_GRANITE {
                            hard += 1;
                        }
                    }
                }
            }
            if forms > best {
                (best, best_at) = (forms, (ox + lx as i32, y as i32, oz + lz as i32));
            }
            if hard > granite {
                (granite, granite_at) = (hard, (ox + lx as i32, y as i32, oz + lz as i32));
            }
        }
    }
    println!("[probe] forms {best} round {best_at:?}; granite roofs {granite} round {granite_at:?}");
    let gen = WorldGen::with_scale(2024, Preset::Normal, Zone::default(), Scale::Planet).with_cave_forms(true);
    // Judged whether or not they are placed (`features::WATER_FINDS_READY`).
    for kind in FeatureKind::OF_THE_WATER {
        let site = (-16..16).flat_map(|cz| (-16..16).map(move |cx| (cx, cz))).find_map(|(cx, cz)| gen.feature_site(kind, cx, cz));
        let (sx, sz) = planet_shift(&gen);
        println!("[probe] {} (world columns): {:?}", kind.name(), site.map(|s| (s.x - sx, s.ground, s.z - sz)));
    }
    let karst = (-40..40).flat_map(|z| (-40..40).map(move |x| (x * 8, z * 8))).find(|&(x, z)| {
        let rock = matches!(block_kind(super::features::column(&gen, x, z).surface.top), crate::types::BLOCK_LIMESTONE | crate::types::BLOCK_DOLOMITE);
        rock && gen.karst_ridge(x, z) > 0.9
    });
    let (sx, sz) = planet_shift(&gen);
    println!("[probe] karst (world columns): {:?}", karst.map(|(x, z)| (x - sx, z - sz)));
}
