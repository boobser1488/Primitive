//! The volcanoes held to what the module note promises: on the arcs and
//! nowhere else, spaced as an arc's are, volcanic rock to their summits, a
//! crater lake a proved basin, every ocean island a shield of basalt.

use super::super::glacial::tests::{draw_map, draw_profiles, iced};
use super::super::{Biome, SEA_LEVEL};
use super::*;
use crate::types::{ChunkPos, BLOCK_GRANITE, CHUNK_SIZE_X, CHUNK_SIZE_Z};

/// A medium planet of the newest edition, cut nowhere.
fn medium(seed: u32) -> WorldGen {
    WorldGen::planet_only(seed, super::super::Preset::Normal, super::super::Zone::Temperate, super::super::PlanetSize::Medium)
        .in_edition(super::super::Edition::Catchments)
}

/// Every volcano on a small planet, by its cell.
fn volcanoes(gen: &WorldGen) -> Vec<Volcano> {
    let lap = gen.circumference().expect("a planet");
    let cell = gen.volcano_cell();
    let rows = lap / 2 / cell;
    (0..lap / cell).flat_map(|cx| (-rows..rows).map(move |cz| (cx, cz))).filter_map(|(cx, cz)| gen.volcano_site(cx, cz)).collect()
}

#[test]
fn cones_stand_only_where_a_plate_goes_down() {
    let gen = iced(1337);
    let all = volcanoes(&gen);
    assert!(all.len() >= 3, "a small planet with {} volcanoes", all.len());
    for v in &all {
        let (x, z) = (v.x as i32, v.z as i32);
        assert!(gen.margin_at(x, z) > ARC_LINE, "a volcano at {x},{z} off every active margin");
        assert!(gen.island_field(x, z).is_none() || gen.margin_at(x, z) > ARC_LINE);
    }
    // And no cone of the arc's kind anywhere the margin is not.
    let lap = gen.circumference().unwrap();
    for x in (0..lap).step_by(173) {
        for z in (-lap / 4..lap / 4).step_by(173) {
            if let Some((v, d)) = gen.volcano_near(x, z) {
                if d < v.radius {
                    assert!(gen.margin_at(v.x as i32, v.z as i32) > ARC_LINE);
                }
            }
        }
    }
}

#[test]
fn cones_along_an_arc_are_kilometres_apart_not_a_row_of_pimples() {
    let gen = iced(1337);
    let all = volcanoes(&gen);
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let d = (a.x - b.x).hypot(a.z - b.z);
            assert!(d > a.radius + b.radius, "two cones {d:.0} apart at {:.0},{:.0} and {:.0},{:.0}: their feet overlap", a.x, a.z, b.x, b.z);
        }
    }
}

#[test]
fn a_cones_rock_is_volcanic_to_its_summit() {
    let gen = iced(1337);
    let (ox, oz) = gen.origin().planet_origin;
    let mut checked = 0;
    for v in volcanoes(&gen).iter().take(3) {
        // A column on the upper cone, out of the crater, where a range's
        // granite line would have been crossed.
        let (px, pz) = ((v.x + v.crater + CRATER_WALL + 12.0) as i32, v.z as i32);
        let top = gen.height_on_planet(px, pz);
        let chunk = gen.generate_chunk(ChunkPos::from_world(px - ox, pz - oz));
        let (lx, lz) = ((px - ox).rem_euclid(CHUNK_SIZE_X as i32) as usize, (pz - oz).rem_euclid(CHUNK_SIZE_Z as i32) as usize);
        let mut rock = 0;
        for y in (top - 40).max(1)..=top {
            let id = chunk.get(lx, y as usize, lz);
            assert_ne!(id, BLOCK_GRANITE, "granite at {px},{y},{pz} on a volcano's cone, {} under its top", top - y);
            if crate::ground::as_common(id) == crate::types::BLOCK_STONE || id == BLOCK_ANDESITE {
                rock += 1;
            }
        }
        assert!(rock > 10, "hardly any rock in a cone's column at {px},{pz}: {rock}");
        assert_eq!(gen.stratum(px, pz, Biome::SnowyPeaks, Biome::SnowyPeaks.surface()).2, i32::MAX);
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_cone_stands_over_its_country_with_a_crater_at_its_summit() {
    let gen = iced(1337);
    for v in volcanoes(&gen) {
        let (x, z) = (v.x as i32, v.z as i32);
        let middle = gen.height_on_planet(x, z);
        let (reach, _) = v.rim();
        let rim = gen.height_on_planet(x + reach as i32, z);
        let foot = gen.height_on_planet(x + (v.radius * 1.05) as i32, z);
        assert!(rim > middle + 8, "no crater at {x},{z}: rim {rim}, floor {middle}");
        assert!(rim > foot + 60, "a cone at {x},{z} hardly over its foot: rim {rim}, foot {foot}");
    }
}

#[test]
fn every_crater_lake_is_a_proved_basin() {
    let gen = iced(1337);
    let pond = super::super::scale::EARTH_POND_CELL;
    let mut lakes = 0;
    for v in volcanoes(&gen) {
        let (cx, cz) = (v.x as i32, v.z as i32);
        let Some(lake) = gen.lake_site(cx.div_euclid(pond), cz.div_euclid(pond)) else {
            assert!(!v.lake || gen.crater_lake_in_pond_cell(cx.div_euclid(pond), cz.div_euclid(pond)).is_some());
            continue;
        };
        assert!(v.lake, "a lake in a crater that was not offered one at {cx},{cz}");
        lakes += 1;
        let edge = lake.radius + gen.pond_wobble(lake.radius).ceil() as i32 + 1;
        for oz in -edge..=edge {
            for ox in -edge..=edge {
                let d2 = ox * ox + oz * oz;
                let (px, pz) = (cx + ox, cz + oz);
                if d2 <= gen.lake_reach2(&lake, px, pz) {
                    assert!(gen.height_on_planet(px, pz) < lake.water);
                } else if d2 <= edge * edge {
                    assert!(gen.height_on_planet(px, pz) >= lake.water, "a crater lake's rim at {px},{pz} under its water");
                }
            }
        }
    }
    println!("{lakes} crater lakes");
}

#[test]
fn every_ocean_island_is_a_shield_of_basalt() {
    // A medium planet: the small one's oceans are too small for a hot spot
    // anywhere but under the caps.
    let gen = medium(1337);
    let lap = gen.circumference().unwrap();
    let cell = super::super::scale::ISLAND_CELL;
    let rows = lap / 4 / cell;
    let mut shields = 0;
    for cell_x in 0..lap / cell {
        for cell_z in -rows..rows {
            let Some(candidate) = gen.island_candidate(cell_x, cell_z) else { continue };
            let Some(group) = gen.island_group(cell_x, cell_z, candidate) else { continue };
            for island in &group.islands[..group.count] {
                let (x, z) = (island.x as i32, island.z as i32);
                let (laid, on) = gen.laid_land(x, z);
                if gen.polar_cap(x, z) > 0.0 {
                    // Under the cap an island is the ice sheet's: no shield.
                    assert_eq!(gen.island_shield(x, z, laid), laid);
                    continue;
                }
                if !on {
                    continue;
                }
                if shields == 0 {
                    println!("an ocean island at {x},{z}, radius {:.0}", island.radius);
                }
                let raised = gen.land_before_rivers(x, z).0;
                assert!(raised >= laid, "an island lowered by its shield at {x},{z}");
                if island.radius > 80.0 && island.radius < CALDERA_FROM {
                    assert!(raised > laid + 8.0, "an island of {:.0} at {x},{z} with no shield on it", island.radius);
                }
                let (rock, _, granite) = gen.stratum(x, z, Biome::Plains, Biome::Plains.surface());
                // Basalt -- or the andesite of an arc's cone that rose beside
                // the hot spot's island and buried it.
                let in_a_cone = gen.volcano_near(x, z).is_some_and(|(v, d)| d < v.radius);
                assert!(rock == BLOCK_BASALT || in_a_cone && rock == BLOCK_ANDESITE, "an ocean island of {rock} at {x},{z}");
                assert_eq!(granite, i32::MAX, "a granite line over an ocean island at {x},{z}");
                shields += 1;
            }
        }
    }
    assert!(shields > 0, "no ocean island off the caps of a medium planet");
}

#[test]
fn a_lava_field_is_bare_basalt_and_grows_no_tree() {
    let gen = iced(1337);
    let (ox, oz) = gen.origin().planet_origin;
    let v = volcanoes(&gen).into_iter().find(|v| v.base > f64::from(SEA_LEVEL) + 4.0).expect("a volcano on land");
    let mut flows = 0;
    for step in 0..400 {
        let angle = f64::from(step) * 0.031;
        let d = v.radius * 1.2;
        let (px, pz) = ((v.x + angle.cos() * d) as i32, (v.z + angle.sin() * d) as i32);
        if gen.lava(&v, px, pz, d) < 0.6 || gen.height_on_planet(px, pz) <= SEA_LEVEL + 2 {
            continue;
        }
        flows += 1;
        if flows > 6 {
            break;
        }
        let chunk = gen.generate_chunk(ChunkPos::from_world(px - ox, pz - oz));
        let (lx, lz) = ((px - ox).rem_euclid(CHUNK_SIZE_X as i32) as usize, (pz - oz).rem_euclid(CHUNK_SIZE_Z as i32) as usize);
        let top = gen.height_on_planet(px, pz);
        assert_eq!(chunk.get(lx, top as usize, lz), BLOCK_BASALT, "a lava tongue at {px},{pz} not basalt on top");
        let above = chunk.get(lx, top as usize + 1, lz);
        assert!(!crate::wood::is_log(above), "a tree on a lava flow at {px},{pz}");
    }
    assert!(flows > 0, "no lava round the volcano at {:.0},{:.0}", v.x, v.z);
}

/// Prints the volcanoes of a small planet, for the pictures.
#[test]
#[ignore = "a probe: prints places to look at"]
fn probe_the_volcanoes() {
    let gen = iced(1337);
    let origin = gen.origin().planet_origin;
    println!("origin {origin:?}, cell {}", gen.volcano_cell());
    for v in volcanoes(&gen) {
        println!(
            "volcano at {:.0},{:.0} (world {:.0},{:.0}) base {:.0} height {:.0} radius {:.0} crater floor {:.0} lake {} cinders {} lat {:.1}",
            v.x,
            v.z,
            v.x - f64::from(origin.0),
            v.z - f64::from(origin.1),
            v.base,
            v.height,
            v.radius,
            v.crater_floor,
            v.lake,
            v.count,
            gen.degrees_north(v.z as i32)
        );
    }
    let lap = gen.circumference().unwrap();
    let cell = super::super::scale::ISLAND_CELL;
    for cell_x in 0..lap / cell {
        for cell_z in -2..2 {
            let Some(candidate) = gen.island_candidate(cell_x, cell_z) else { continue };
            let Some(group) = gen.island_group(cell_x, cell_z, candidate) else { continue };
            for island in &group.islands[..group.count] {
                println!("island {:.0},{:.0} radius {:.0}", island.x, island.z, island.radius);
            }
        }
    }
}

/// **The pictures**: the arc with its cones, one cone close, an ocean
/// island's shield, and a cone's cross-section.
#[test]
#[ignore = "a picture: writes PNGs to target/worldgen_icefire"]
fn draw_the_volcanoes() {
    let gen = iced(1337);
    let tag = if super::super::glacial::ice_and_fire() { "after" } else { "before" };
    let all = {
        // Placed with the volcanoes on, so a "before" picture is of the same
        // place: read off a copy of the sites a probe printed if they are off.
        let v = volcanoes(&gen);
        if v.is_empty() {
            std::env::var("VOLCANO_AT")
                .ok()
                .and_then(|s| s.split_once(',').map(|(a, b)| (a.trim().parse::<f64>().ok(), b.trim().parse::<f64>().ok())))
                .and_then(|(a, b)| Some(vec![(a?, b?, 600.0)]))
                .unwrap_or_default()
        } else {
            v.iter().map(|v| (v.x, v.z, v.radius)).collect()
        }
    };
    let Some(&(x, z, radius)) = all.first() else {
        println!("no volcano to draw");
        return;
    };
    let (x, z) = (x as i32, z as i32);
    draw_map(&gen, &format!("arc_{tag}.png"), (x, z), 512, 16);
    draw_map(&gen, &format!("cone_{tag}.png"), (x, z), 512, 4);
    draw_map(&gen, &format!("crater_{tag}.png"), (x, z), 256, 1);
    let section: Vec<f64> = (-(radius as i32) * 2..=(radius as i32) * 2).step_by(2).map(|d| f64::from(gen.height_on_planet(x + d, z))).collect();
    draw_profiles(&format!("cone_section_{tag}.png"), &[("ground", [120, 40, 30], section)]);
    // The island on the medium planet `every_ocean_island_is_a_shield_of_basalt`
    // prints: the small one has none off its caps.
    if let Ok(island) = std::env::var("ISLAND_AT") {
        if let Some((a, b)) = island.split_once(',') {
            let gen = medium(1337);
            let (a, b): (i32, i32) = (a.trim().parse().unwrap(), b.trim().parse().unwrap());
            draw_map(&gen, &format!("island_{tag}.png"), (a, b), 512, 1);
            let section: Vec<f64> = (-400..=400).map(|d| f64::from(gen.height_on_planet(a + d, b))).collect();
            draw_profiles(&format!("shield_section_{tag}.png"), &[("ground", [120, 40, 30], section)]);
        }
    }
}

/// **What the ice and the volcanoes cost a chunk**: eight by eight chunks
/// round a volcano and round a glaciated range's flank, the least of three
/// rounds on fresh threads (the drainage regions, shared by the process, are
/// built before the first round). Run in release, once as it is and once
/// under `PRIMITIVE_ICE_FIRE=0` for the before.
#[test]
#[ignore = "a measurement: run it in release"]
fn what_the_ice_and_the_fire_cost_a_chunk() {
    let squares: [(&str, (i32, i32)); 2] = [("a volcano", (22_592, -5_696)), ("a glaciated flank", (32_107, 3_823))];
    for (name, (x, z)) in squares {
        let (cx, cz) = (x.div_euclid(16) - 4, z.div_euclid(16) - 4);
        let warm = iced(1337);
        for dz in 0..8 {
            for dx in 0..8 {
                std::hint::black_box(warm.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
            }
        }
        let mut least = f64::MAX;
        for _round in 0..3 {
            let took = std::thread::spawn(move || {
                let gen = iced(1337);
                let clock = std::time::Instant::now();
                for dz in 0..8 {
                    for dx in 0..8 {
                        std::hint::black_box(gen.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                    }
                }
                clock.elapsed().as_secs_f64()
            })
            .join()
            .expect("a timing thread");
            least = least.min(took);
        }
        println!(
            "ice and fire {}: {:.2} ms a chunk round {name}",
            if super::super::glacial::ice_and_fire() { "on" } else { "off" },
            least * 1_000.0 / 64.0
        );
    }
}
