use super::*;
use crate::types::BLOCK_AIR;

#[test]
fn a_lone_piece_of_palm_is_an_upright_post_over_the_middle_of_its_cell() {
    // What `geometry::block_box` answers when it cannot see the world:
    // a piece with no palm round it has no lean to follow.
    let piece = crate::worldgen::palm_cells(0, (1, 0))[0].1;
    let slices: Vec<TrunkSlice> = trunk_slices(piece, |_, _, _| BLOCK_AIR).collect();
    assert_eq!(slices.len(), PALM_SLICES);
    assert_eq!(slices[0].bottom, 0.0);
    assert_eq!(slices[PALM_SLICES - 1].top, 1.0);
    for slice in slices {
        assert_eq!(slice.offset, [0.0, 0.0], "a lone piece leans");
        let (min, max) = slice.bounds();
        assert!(min[0] > 0.0 && max[0] < 1.0 && min[2] > 0.0 && max[2] < 1.0, "a lone post fills its cell");
    }
}

#[test]
fn a_bunch_finds_the_slices_its_trunk_is_drawn_as() {
    // A bunch of coconuts sees one column round itself -- asked further,
    // this panics -- and has to find the very slices its trunk piece is
    // drawn and collided as. Every height, both bends, every count and
    // first side of bunches, leaning each way, on the ground; and a
    // straight trunk, whose foot on the sand must not read as a step.
    use crate::types::{BLOCK_PALM_COCONUTS, BLOCK_SAND};
    const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let straight = crate::worldgen::palm_cells(0, (1, 0))[0].1;
    type Cells = Vec<((i32, i32, i32), BlockId)>;
    let mut worlds: Vec<(String, Cells)> = Vec::new();
    for height in 0u32..4 {
        for bend in 0u32..2 {
            for bunches in 0u32..16 {
                let variant = height | bend << 4 | bunches << 10;
                for lean in SIDES {
                    worlds.push((format!("palm {variant:#x} leaning {lean:?}"), crate::worldgen::palm_cells(variant, lean)));
                }
            }
        }
    }
    let mut upright: Vec<((i32, i32, i32), BlockId)> = (1..=6).map(|y| ((0, y, 0), straight)).collect();
    upright.extend(SIDES.map(|(sx, sz)| ((sx, 6, sz), BLOCK_PALM_COCONUTS)));
    worlds.push(("a straight trunk".to_string(), upright));
    let mut away_from_the_lean = 0;
    for (name, cells) in &worlds {
        let at = |x: i32, y: i32, z: i32| {
            if y <= 0 {
                return BLOCK_SAND;
            }
            cells.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id)
        };
        for &((x, y, z), id) in cells {
            if id != BLOCK_PALM_COCONUTS {
                continue;
            }
            let away = SIDES
                .into_iter()
                .find(|&(sx, sz)| block_kind(at(x - sx, y, z - sz)) == BLOCK_PALM_TRUNK)
                .expect("a bunch beside no trunk");
            let seen: Vec<TrunkSlice> = slices_beside(away, |dx, dy, dz| {
                assert!(dx.abs() <= 1 && dz.abs() <= 1, "{name}: a bunch asked {:?}, past the padding", (dx, dz));
                at(x + dx, y + dy, z + dz)
            })
            .collect();
            let (tx, tz) = (x - away.0, z - away.1);
            let drawn: Vec<TrunkSlice> = trunk_slices(at(tx, y, tz), |dx, dy, dz| at(tx + dx, y + dy, tz + dz)).collect();
            assert_eq!(seen, drawn, "{name}: the bunch at {:?} sees its trunk's bark somewhere it is not drawn", (x, y, z));
            let towards_the_bunch = drawn[0].offset[0] * away.0 as f32 + drawn[0].offset[1] * away.1 as f32;
            away_from_the_lean += usize::from(towards_the_bunch < 0.0);
        }
    }
    assert!(away_from_the_lean > 0, "no bunch hung where its step is out of sight, and the inference went untested");
}

#[test]
fn no_slice_of_any_palm_stands_further_out_of_its_cell_than_the_overhang() {
    // The number every gatherer of boxes widens its search by
    // (`geometry::BOX_OVERHANG`) has to be the most a slice can reach,
    // or a player standing just past it walks into bark nobody looked for.
    let mut reach = 0.0f32;
    for variant in 0u32..64 {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let cells = crate::worldgen::palm_cells(variant, lean);
            let at = |x: i32, y: i32, z: i32| {
                cells.iter().find(|(c, _)| *c == (x, y, z)).map_or(BLOCK_AIR, |(_, id)| *id)
            };
            for &((x, y, z), id) in &cells {
                if block_kind(id) != BLOCK_PALM_TRUNK {
                    continue;
                }
                for slice in trunk_slices(id, |dx, dy, dz| at(x + dx, y + dy, z + dz)) {
                    let (min, max) = slice.bounds();
                    assert!(min[1] >= 0.0 && max[1] <= 1.0, "a slice left its cell's height: {slice:?}");
                    for axis in [0, 2] {
                        reach = reach.max(-min[axis]).max(max[axis] - 1.0);
                    }
                }
            }
        }
    }
    assert!(reach > 0.0, "no palm leans out of a cell, and the overhang is for nothing");
    assert!(
        reach <= crate::geometry::BOX_OVERHANG,
        "a slice stands {reach} out of its cell, past the overhang of {}",
        crate::geometry::BOX_OVERHANG
    );
}
