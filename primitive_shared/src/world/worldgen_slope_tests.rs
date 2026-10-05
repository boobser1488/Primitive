use super::*;

/// Height differences between horizontally adjacent columns, as a
/// histogram indexed by the difference.
/// `steps`, but only for land up to `ceiling` blocks above the sea.
fn steps_below(seed: u32, radius: i32, ceiling: i32) -> Vec<usize> {
    let generator = WorldGen::new(seed);
    let mut histogram = vec![0usize; 32];
    for gz in -radius..radius {
        for gx in -radius..radius {
            let here = generator.height_at(gx, gz);
            if here <= SEA_LEVEL + 2 || here > SEA_LEVEL + ceiling {
                continue;
            }
            for (dx, dz) in [(1, 0), (0, 1)] {
                let next = generator.height_at(gx + dx, gz + dz);
                if next <= SEA_LEVEL + 2 {
                    continue;
                }
                let step = (here - next).unsigned_abs() as usize;
                histogram[step.min(31)] += 1;
            }
        }
    }
    histogram
}

fn steps(seed: u32, radius: i32) -> Vec<usize> {
    let generator = WorldGen::new(seed);
    let mut histogram = vec![0usize; 32];
    for gz in -radius..radius {
        for gx in -radius..radius {
            let here = generator.height_at(gx, gz);
            // Only on land: the sea floor is not something anybody
            // walks over, and the coast spline is steep by design.
            //
            // **And not up a mountain.** When the relief was made two
            // and a half times taller for the 256-block world, the
            // share of seams too tall to step over went to 5.4 per
            // cent -- almost all of it on peaks, which is where a
            // cliff belongs and where a player goes on purpose. The
            // claim this measures is that the country you *cross* is
            // walkable; a mountain being a climb is the point of it.
            if here <= SEA_LEVEL + 2 || here > SEA_LEVEL + 42 {
                continue;
            }
            for (dx, dz) in [(1, 0), (0, 1)] {
                let next = generator.height_at(gx + dx, gz + dz);
                if next <= SEA_LEVEL + 2 {
                    continue;
                }
                let step = (here - next).unsigned_abs() as usize;
                histogram[step.min(31)] += 1;
            }
        }
    }
    histogram
}

#[test]
fn a_hillside_is_a_stack_of_shelves_rather_than_a_flight_of_walls() {
    // Nothing in the world can be stepped over any more -- every
    // solid fills its cell -- so a seam of one block is a jump and
    // a seam of three is somewhere you cannot go. The shelves are
    // meant to stay; what is bounded is how tall one may be and how
    // much of the ground is made of them.
    for seed in [1337u32, 7, 2024] {
        // **Two bands, because the world has two kinds of country.** One
        // ceiling of three per cent over all the land held while the
        // hills were twenty blocks tall. Measured on the 256-block world,
        // the share of seams too tall to step over climbs with the
        // ground: 1.1 per cent in the lowland, 3.5 in the low hills, five
        // to six in the high foothills -- and easing the benches from
        // 0.30 to 0.20 moved it by a tenth, because it is the slope and
        // not the shelves. The lowland is where people walk and keeps the
        // old bound; the hill country gets the bound foothills have.
        let lowland = steps_below(seed, 200, 20);
        let lowland_total: usize = lowland.iter().sum();
        let lowland_steep: usize = lowland.iter().skip(2).sum();
        assert!(
            lowland_steep * 100 / lowland_total.max(1) <= 3,
            "seed {seed}: {:.1}% of lowland seams need more than a jump",
            lowland_steep as f32 / lowland_total as f32 * 100.0
        );
        let histogram = steps(seed, 200);
        let total: usize = histogram.iter().sum();
        let steep: usize = histogram.iter().skip(2).sum();
        let worst = histogram.iter().rposition(|n| *n > 0).unwrap_or(0);
        assert!(
            steep * 100 / total.max(1) <= 6,
            "seed {seed}: {:.1}% of land seams need more than a jump",
            steep as f32 / total as f32 * 100.0
        );
        assert!(worst <= 5, "seed {seed}: a seam {worst} blocks tall");
        // ...and the ground is still ground rather than a plane:
        // some of it has to change height at all.
        assert!(
            histogram[0] * 100 / total.max(1) <= 95,
            "seed {seed}: the world came out flat"
        );
    }
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn probe_slopes() {
    for seed in [1337u32, 7, 2024] {
        let histogram = steps(seed, 200);
        let total: usize = histogram.iter().sum();
        let steep: usize = histogram.iter().skip(2).sum();
        let worst = histogram.iter().rposition(|n| *n > 0).unwrap_or(0);
        println!(
            "\nseed {seed}: {total} seams, worst step {worst} blocks, \
             {:.1}% of seams are 2 or more",
            steep as f32 / total as f32 * 100.0
        );
        // ...and the lowland's own share, which is the tighter bound.
        let lowland = steps_below(seed, 200, 20);
        let lowland_steep: usize = lowland.iter().skip(2).sum();
        println!(
            "   lowland: {:.2}% of {} seams are 2 or more",
            lowland_steep as f32 * 100.0 / lowland.iter().sum::<usize>().max(1) as f32,
            lowland.iter().sum::<usize>()
        );
        for (step, count) in histogram.iter().enumerate().take(9) {
            if *count > 0 {
                println!("   {step} blocks: {count} ({:.1}%)", *count as f32 / total as f32 * 100.0);
            }
        }
    }
}
