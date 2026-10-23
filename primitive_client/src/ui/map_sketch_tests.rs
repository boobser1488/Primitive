use super::*;
use crate::logic::map::{ExploredMap, Tile};
use primitive_shared::types::ChunkPos;

/// A bay: grass to the west of x = 40, sea to the east, over chunks
/// -4..4 both ways -- and a river three blocks wide running north to
/// south through the grass at x = -30.
fn bay() -> ExploredMap {
    let mut map = ExploredMap::new();
    for cx in -4..4 {
        for cz in -4..4 {
            let mut tile = Tile::uniform(Ground::Grass, 70);
            for lz in 0..16 {
                for lx in 0..16 {
                    let x = cx * 16 + lx as i32;
                    if x >= 40 {
                        tile.set(lx, lz, Ground::Water, 63);
                    } else if (-31..=-29).contains(&x) {
                        tile.set(lx, lz, Ground::Water, 62);
                    }
                }
            }
            map.insert(ChunkPos::new(cx, cz), tile);
        }
    }
    map.pretend_walked(Vec::new());
    map
}

/// A pixel of a drawn square, as `(r, g, b, a)` bytes.
fn pixel(pixels: &[u8], size: usize, x: usize, y: usize) -> [u8; 4] {
    let i = (y * size + x) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

/// How dark a pixel is drawn over the paper: the paper's lightness less
/// the drawn colour's, weighed by how much of it there is.
fn ink(p: [u8; 4]) -> f32 {
    let lum = |c: [u8; 4]| 0.3 * f32::from(c[0]) + 0.59 * f32::from(c[1]) + 0.11 * f32::from(c[2]);
    (lum([229, 214, 182, 255]) - lum(p)) * f32::from(p[3]) / 255.0
}

#[test]
fn ground_nobody_walked_is_not_drawn_at_all() {
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Grass, 70));
    // Surveyed, but the server never said the player went there.
    assert!(draw_tile(&map, TileKey { level: 3, x: 0, z: 0 }).is_none());
    let mut book = Sketchbook::new();
    let key = TileKey { level: 3, x: 0, z: 0 };
    assert!(book.prepare(&mut map, &[key], Duration::from_secs(5)));
    assert!(book.is_blank(key) && book.layer_of(key).is_none(), "an unwalked tile took a slot");
    assert!(book.take_uploads().is_empty());
}

/// **Two tiles side by side are one picture.** The same square of the
/// world drawn as one region and as two tiles comes out the same to the
/// byte -- every pattern is anchored to the world, and every distance a
/// tile measures fits in the margin it looks past its edges. A seam
/// would be a line down the map at every 32 blocks.
#[test]
fn two_tiles_side_by_side_are_one_picture() {
    let map = bay();
    for level in [3u8, 4, 5] {
        let b = blocks_across(level);
        // The two tiles whose shared edge is nearest the shore.
        let x = (40 / b) - 1;
        let whole = draw_square(&map, level, (i64::from(x) * TILE as i64, 0), TILE * 2);
        let left = draw_tile(&map, TileKey { level, x, z: 0 });
        let right = draw_tile(&map, TileKey { level, x: x + 1, z: 0 });
        let (Some(whole), Some(left), Some(right)) = (whole, left, right) else {
            panic!("level {level}: a walked square was not drawn");
        };
        // Only the top half of the 512-square region is the two tiles.
        for y in 0..TILE {
            for x in 0..TILE {
                assert_eq!(pixel(&whole, TILE * 2, x, y), pixel(&left, TILE, x, y), "level {level}: the left tile differs at {x},{y}");
                assert_eq!(
                    pixel(&whole, TILE * 2, TILE + x, y),
                    pixel(&right, TILE, x, y),
                    "level {level}: the right tile differs at {x},{y}"
                );
            }
        }
    }
}

/// The coast is inked, the sea is hatched in rows out from it, and the
/// meadow far from the water carries no strokes of the sea's.
#[test]
fn a_coast_is_inked_and_the_sea_beside_it_is_hatched() {
    let map = bay();
    // Level 0: eight texels a block. Tile x = 1 covers blocks 32..64, so
    // the shore at x = 40 is texel 64 across it.
    let pixels = draw_tile(&map, TileKey { level: 3, x: 1, z: 0 }).expect("walked");
    let shore = 64;
    let at_shore = (0..TILE).map(|y| ink(pixel(&pixels, TILE, shore, y))).sum::<f32>() / TILE as f32;
    let in_meadow = (0..TILE).map(|y| ink(pixel(&pixels, TILE, 20, y))).sum::<f32>() / TILE as f32;
    assert!(at_shore > in_meadow + 40.0, "the shore is not inked: {at_shore} against {in_meadow} in the meadow");
    // Hatching: rows four texels apart, so in the band 12..26 texels out
    // the rows on the pattern are darker than the rows between them.
    let band = shore + 14..shore + 22;
    let rows = |on: bool| -> f32 {
        let mut sum = 0.0;
        let mut n = 0.0;
        for y in 0..TILE {
            if (y % 4 == 0) == on {
                for x in band.clone() {
                    sum += ink(pixel(&pixels, TILE, x, y));
                    n += 1.0;
                }
            }
        }
        sum / n
    };
    assert!(rows(true) > rows(false) + 8.0, "the sea is not hatched: {} on the rows, {} between", rows(true), rows(false));
}

/// A river is drawn as banks and a wash -- never hatched as a sea.
#[test]
fn a_river_is_a_thin_line_and_not_a_hatched_sea() {
    let map = bay();
    // Level 0, the tile holding x = -32..0: the river at -31..-29 is
    // texels 8..32 across it.
    let pixels = draw_tile(&map, TileKey { level: 3, x: -1, z: 0 }).expect("walked");
    let middle = 20;
    let on_rows: f32 = (0..TILE).filter(|y| y % 4 == 0).map(|y| ink(pixel(&pixels, TILE, middle, y))).sum::<f32>();
    let off_rows: f32 = (0..TILE).filter(|y| y % 4 == 2).map(|y| ink(pixel(&pixels, TILE, middle, y))).sum::<f32>();
    assert!((on_rows - off_rows).abs() < 0.05 * on_rows.max(1.0) + 50.0, "the river is hatched: {on_rows} against {off_rows}");
    // ...and its banks are drawn.
    let bank = (0..TILE).map(|y| ink(pixel(&pixels, TILE, 8, y))).sum::<f32>() / TILE as f32;
    let meadow = (0..TILE).map(|y| ink(pixel(&pixels, TILE, 120, y))).sum::<f32>() / TILE as f32;
    assert!(bank > meadow + 25.0, "the river's bank is not inked: {bank} against {meadow}");
}

/// **A tile is drawn once.** Asked again with nothing changed, the book
/// draws nothing and sends nothing; the ground under it changing is what
/// draws it again -- and only it.
#[test]
fn a_tile_is_drawn_once_and_again_only_when_its_ground_changes() {
    let mut map = bay();
    let mut book = Sketchbook::new();
    let keys = [TileKey { level: 4, x: 0, z: 0 }, TileKey { level: 4, x: -1, z: 0 }];
    assert!(book.prepare(&mut map, &keys, Duration::from_secs(30)));
    assert_eq!(book.take_uploads().len(), 2);
    let drawn = book.drawn();
    assert!(book.prepare(&mut map, &keys, Duration::from_secs(30)));
    assert_eq!(book.drawn(), drawn, "a tile with nothing new under it was drawn again");
    assert!(book.take_uploads().is_empty());
    // A chunk in the east tile changes.
    map.insert(ChunkPos::new(2, 1), Tile::uniform(Ground::Rock, 90));
    assert!(book.prepare(&mut map, &keys, Duration::from_secs(30)));
    let uploads = book.take_uploads();
    assert_eq!(uploads.len(), 1, "an edit in one tile drew {} of them", uploads.len());
    assert_eq!(Some(uploads[0].0), book.layer_of(keys[0]));
}

/// The level is the one whose texels are nearest the screen's pixels.
#[test]
fn a_tile_is_never_stretched_more_than_half_as_much_again() {
    for ppb in [0.2f32, 0.5, 0.9, 1.3, 2.0, 3.1, 5.0, 8.0, 12.0, 40.0] {
        let level = level_for(ppb);
        let ratio = texels_per_block(level) / ppb;
        let clamped = level == 0 || level == LEVELS - 1;
        assert!(clamped || (0.70..=1.42).contains(&ratio), "{ppb} pixels a block drew level {level}, {ratio} texels a pixel");
    }
}

/// The marks are on the ink sheet where the drawing looks for them.
#[test]
fn every_mark_is_drawn_on_the_ink_sheet() {
    let sheet = super::ink();
    assert_eq!((sheet.width(), sheet.height()), (TILE as u32, TILE as u32));
    for index in [cell::MOUNTAIN, cell::SNOWY, cell::CROWN, cell::FIR, cell::BUSH, cell::TUFT, cell::CAIRN, cell::BLAZE, cell::BAG, cell::SPAWN] {
        let (x0, y0) = ((index % 8 * CELL) as u32, (index / 8 * CELL) as u32);
        let inked = (0..CELL as u32 * CELL as u32)
            .filter(|i| sheet.get_pixel(x0 + i % CELL as u32, y0 + i / CELL as u32).0[3] > 64)
            .count();
        assert!(inked > 10, "cell {index} of the ink sheet is empty");
    }
    let paper = paper();
    assert_eq!((paper.width(), paper.height()), (TILE as u32, TILE as u32));
}

/// How long one tile takes, printed for the record: the budget in the
/// frame is measured against it.
#[test]
fn a_tile_of_a_bay_is_drawn_in_reasonable_time() {
    let map = bay();
    let started = Instant::now();
    let tile = draw_tile(&map, TileKey { level: 4, x: 0, z: 0 });
    println!("[map] one tile in {:?}", started.elapsed());
    assert!(tile.is_some());
}

/// Hills, woods and rock: heights rolling every few blocks, so slopes are
/// shaded and hatched, with stands of trees and bare tops.
fn hills() -> ExploredMap {
    let mut map = ExploredMap::new();
    for cx in -8..8 {
        for cz in -8..8 {
            let mut tile = Tile::uniform(Ground::Grass, 70);
            for lz in 0..16 {
                for lx in 0..16 {
                    let (x, z) = ((cx * 16 + lx as i32) as f32, (cz * 16 + lz as i32) as f32);
                    let height = 76.0 + 14.0 * (x / 9.0).sin() * (z / 7.0).cos();
                    let ground = if height > 86.0 {
                        Ground::Rock
                    } else if (x / 13.0 + z / 11.0).sin() > 0.3 {
                        Ground::Forest
                    } else {
                        Ground::Grass
                    };
                    tile.set(lx, lz, ground, height as u8);
                }
            }
            map.insert(ChunkPos::new(cx, cz), tile);
        }
    }
    map.pretend_walked(Vec::new());
    map
}

/// **...at every level, over hills.** The finest levels came after the
/// test above and the bay it draws is flat: a slope's shade and hatching
/// are measured from heights softened over neighbouring cells, and at
/// sixty-four texels a block the margin a tile looks past its edge is a
/// handful of blocks -- every soften has to fit inside it, or the hatching
/// stops in a straight line at the tile's edge, which on the page reads as
/// a tile that has not finished loading.
#[test]
fn tiles_meet_without_a_seam_over_hills_at_every_level() {
    let map = hills();
    for level in 0..5u8 {
        for (x, z) in [(0, 0), (-1, -1)] {
            let whole = draw_square(&map, level, (i64::from(x) * TILE as i64, i64::from(z) * TILE as i64), TILE * 2);
            let left = draw_tile(&map, TileKey { level, x, z });
            let right = draw_tile(&map, TileKey { level, x: x + 1, z });
            let below = draw_tile(&map, TileKey { level, x, z: z + 1 });
            let (Some(whole), Some(left), Some(right), Some(below)) = (whole, left, right, below) else {
                panic!("level {level}: a walked square was not drawn");
            };
            let mut differ = 0;
            for v in 0..TILE {
                for u in 0..TILE {
                    differ += usize::from(pixel(&whole, TILE * 2, u, v) != pixel(&left, TILE, u, v));
                    differ += usize::from(pixel(&whole, TILE * 2, TILE + u, v) != pixel(&right, TILE, u, v));
                    differ += usize::from(pixel(&whole, TILE * 2, u, TILE + v) != pixel(&below, TILE, u, v));
                }
            }
            assert_eq!(differ, 0, "level {level}, tile {x},{z}: {differ} texels differ from the same ground drawn whole");
        }
    }
}
