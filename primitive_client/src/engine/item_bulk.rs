//! **How deep a carried thing is**: the third dimension of every item cut
//! from its picture (`item_model`).
//!
//! ## The report, and what it was about
//!
//! "сделать 3D-модели для большинства предметов". Every tool, pot, loaf and
//! ingot was its sixteen-texel picture given one texel of thickness -- a
//! plate with a silhouette. Broadside that is the picture and nothing is
//! wrong; turned edge-on, which a held axe is for half of every swing and a
//! dropped one for half of every turn, a jug was a line a texel wide and an
//! axe was a sheet of copper with a stick drawn on it.
//!
//! ## What was weighed
//!
//! * **A model of boxes per item, as the furniture has** (`logic::models`,
//!   `.bbmodel` files). The best a single item can look, and the wrong
//!   price for two hundred of them: each is a second asset that has to
//!   agree with its picture, its hotbar icon and its grip, and every new
//!   item is a new model before it can be held. The things that *are* built
//!   this way -- a barrel, a jug standing, a torch -- are built from the
//!   world's own emitters (`mesh::carried_model`) and keep that path.
//! * **Stacked shells of the picture**, one quad a texel of depth. Cheap and
//!   wrong for the reason `relief` gives: from the side the slices come apart
//!   with the sky between them.
//! * **The picture as a depth map (chosen).** Every opaque texel is a column
//!   of texels, standing evenly either side of the picture's plane, and how
//!   deep each column is is decided here from the picture's own shape: a
//!   pot turned round its upright, a lump swollen in the middle, a haft as
//!   deep as it is wide, a blade left thin. No new asset, no new layer --
//!   the sides of a column wear the texel it stands on -- and a new item is
//!   still a new PNG, given the bulk of the thing it is like by its folder
//!   and name in [`bulk_for`].
//!
//! ## The four bulks
//!
//! * [`Bulk::Plate`]: one texel. A hide, a cloth, a feather, a map, a
//!   sail, a flower -- things that are sheets -- and the bow and the arrow,
//!   whose drawn string and nocked shaft are laid a plate's thickness off
//!   the stave (`BowParts::append_drawn`) and would go through anything
//!   deeper.
//! * [`Bulk::Solid`]: swollen toward the middle and never deeper than the
//!   stroke is wide (`depth_map`): a lump of meat is a cushion, a stick is
//!   a rod, an axe head is a wedge on a haft.
//! * [`Bulk::Blade`]: the haft end of the picture solid and the far end a
//!   plate, because a knife, a saw or a chisel is a thin edge on a round
//!   grip and swollen it is a club.
//! * [`Bulk::Lathe`]: each row of the picture turned about its own middle,
//!   so a jug, a bowl, an egg or a mushroom drawn from the side is round
//!   seen from any side -- and a jug's handle, a run of its own on the row,
//!   stays a flat loop rather than becoming a ring.
//!
//! ## What it costs
//!
//! Built once, at load, with the plate it replaces (`TextureManager::load`);
//! every frame only moves it. The pack's dearest model is held under
//! `MOST_TRIANGLES` by a test, and a plate is the floor -- see
//! `item_bulk_tests` for the whole bill.

/// How a picture is given depth. See the module comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bulk {
    /// One texel deep everywhere: the plate every item used to be.
    Plate,
    /// Swollen toward the middle, at most `cap` texels deep.
    Solid { cap: u8 },
    /// A solid haft and a plate blade, split along the picture's diagonal.
    Blade,
    /// Each row turned about its own middle, at most `cap` texels deep.
    Lathe { cap: u8 },
}

/// How deep a haft is, in texels: as deep as a three-texel stroke is wide.
/// Deeper and a knife's grip is fatter than the blade is long.
const HAFT: u8 = 3;

/// Where along a blade's picture -- butt in the lower left, point in the
/// upper right, as every tool in the pack is drawn -- the grip ends and the
/// plate begins, as a fraction of the drawing's diagonal. The knives' and
/// saws' grips stop between 0.35 and 0.45 of it; past this a column that
/// was swollen is an edge that is not thin.
const BLADE_FROM: f32 = 0.45;

/// The depth of every texel of a picture, in texels, nought where it is
/// transparent.
pub fn depth_map(solid: &[bool], width: usize, height: usize, bulk: Bulk) -> Vec<u8> {
    let at = |x: usize, y: usize| solid[y * width + x];
    let mut depth: Vec<u8> = solid.iter().map(|&s| u8::from(s)).collect();
    match bulk {
        Bulk::Plate => {}
        Bulk::Solid { cap } => swell(solid, width, height, cap, &mut depth),
        Bulk::Blade => {
            swell(solid, width, height, HAFT, &mut depth);
            let Some((x0, y0, x1, y1)) = drawn(solid, width, height) else { return depth };
            let (w, h) = ((x1 + 1 - x0) as f32, (y1 + 1 - y0) as f32);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    // How far from the butt (lower left) toward the point
                    // (upper right), 0..1 across the drawing.
                    let along = 0.5 * ((x as f32 + 0.5 - x0 as f32) / w + (y1 as f32 + 0.5 - y as f32) / h);
                    if at(x, y) && along >= BLADE_FROM {
                        depth[y * width + x] = 1;
                    }
                }
            }
        }
        Bulk::Lathe { cap } => {
            for y in 0..height {
                let mut x = 0;
                while x < width {
                    if !at(x, y) {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    while x < width && at(x, y) {
                        x += 1;
                    }
                    let n = (x - start) as f32;
                    for (i, column) in (start..x).enumerate() {
                        // The chord of a circle as wide as the run, through
                        // the middle of this texel.
                        let off = (2.0 * i as f32 + 1.0 - n) / n;
                        let chord = n * (1.0 - off * off).max(0.0).sqrt();
                        depth[y * width + column] = odd(chord).min(cap.max(1));
                    }
                }
            }
        }
    }
    depth
}

/// The nearest odd whole number to `depth`, at least one.
///
/// **Odd, so every face of a turned pot lies on the texel grid the plate's
/// faces lie on** -- a half texel either side of a whole number of texels --
/// and two neighbouring columns differ by a whole texel a side. Even depths
/// between them made a step half a texel tall every other column, twice the
/// distinct depths and so twice the rectangles across a pot's face: the jug
/// cost 40% more for a curve nobody could tell from this one.
fn odd(depth: f32) -> u8 {
    let n = ((depth - 1.0) * 0.5).round().max(0.0);
    (n as u8).saturating_mul(2).saturating_add(1)
}

/// Swell a silhouette toward its middle: each texel as deep as the least
/// of `cap`, how wide the stroke is through it (the shorter of its row's
/// and its column's run), and two more than twice its distance in from the
/// edge.
///
/// The three bounds are three different shapes, and every picture is one
/// of them somewhere:
///
/// * **the stroke** keeps a stick a rod: a two-texel stroke is two deep
///   wherever it is, rather than a plank;
/// * **the distance** rounds a lump: its rim is three deep and its middle
///   five, a cushion rather than a brick;
/// * **the cap** is what kind of thing it is -- a flint flake stops at
///   three, a loaf goes on to seven.
fn swell(solid: &[bool], width: usize, height: usize, cap: u8, depth: &mut [u8]) {
    let at = |x: usize, y: usize| solid[y * width + x];
    // Distance in from the edge, four-connected, the edge texels one: grown
    // one ring at a time, which at sixteen texels is at most eight sweeps.
    let mut inward = vec![0u8; solid.len()];
    for (index, &s) in solid.iter().enumerate() {
        if s {
            inward[index] = u8::MAX;
        }
    }
    let mut ring = 1u8;
    loop {
        let mut changed = false;
        for y in 0..height {
            for x in 0..width {
                if inward[y * width + x] != u8::MAX {
                    continue;
                }
                let edge = [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                        return true;
                    }
                    let n = inward[ny as usize * width + nx as usize];
                    n < ring
                });
                if edge {
                    inward[y * width + x] = ring;
                    changed = true;
                }
            }
        }
        if !changed || ring == u8::MAX - 1 {
            break;
        }
        ring += 1;
    }
    for y in 0..height {
        for x in 0..width {
            if !at(x, y) {
                continue;
            }
            let run = |dx: i32, dy: i32| {
                let mut n = 1usize;
                for sign in [-1i32, 1] {
                    let (mut cx, mut cy) = (x as i32 + dx * sign, y as i32 + dy * sign);
                    while cx >= 0 && cy >= 0 && cx < width as i32 && cy < height as i32 && at(cx as usize, cy as usize) {
                        n += 1;
                        cx += dx * sign;
                        cy += dy * sign;
                    }
                }
                n
            };
            let stroke = run(1, 0).min(run(0, 1)).min(usize::from(u8::MAX)) as u8;
            let rounded = inward[y * width + x].saturating_mul(2).saturating_add(1);
            depth[y * width + x] = cap.min(stroke).min(rounded).max(1);
        }
    }
}

/// The box the drawing occupies, in texels, inclusive: `(x0, y0, x1, y1)`.
fn drawn(solid: &[bool], width: usize, height: usize) -> Option<(usize, usize, usize, usize)> {
    let mut found: Option<(usize, usize, usize, usize)> = None;
    for y in 0..height {
        for x in 0..width {
            if solid[y * width + x] {
                found = Some(match found {
                    None => (x, y, x, y),
                    Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                });
            }
        }
    }
    found
}

/// The bulk of the thing a picture shows, from where it lives in the pack
/// and what it is called: `tools/copper_knife.png`, `pottery/jug.png`.
///
/// **By the picture and not by the block**, because the picture is what is
/// being given depth and the pack is already sorted by what things are: a
/// folder is a kind of object, and the few that break their folder's rule
/// are named below. A block-by-block table would be four hundred rows that
/// a new item had to be added to before it stopped being a plate; this is a
/// rule a new picture in the right folder already obeys.
///
/// Anything not named is a plate, which is what it was.
pub fn bulk_for(path: &str) -> Bulk {
    let path = path.replace('\\', "/");
    let (folder, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
    let folder = folder.rsplit('/').next().unwrap_or(folder);
    let name = file.trim_end_matches(".png");
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    match folder {
        "tools" => {
            if has(&["torch", "sail", "fishing_rod", "snare"]) {
                // A torch is its own model (`mesh::hand_torch_model`), a
                // sail is cloth, a rod's line is laid by its own grip, and a
                // snare is a loop of cord.
                Bulk::Plate
            } else if has(&["knife", "saw", "chisel", "shovel"]) && !has(&["head"]) {
                Bulk::Blade
            } else if has(&["hammer"]) {
                Bulk::Solid { cap: 5 }
            } else {
                Bulk::Solid { cap: 3 }
            }
        }
        "arms" => {
            if has(&["bow", "arrow"]) && !has(&["arrowhead"]) {
                Bulk::Plate
            } else if has(&["club"]) {
                Bulk::Solid { cap: 5 }
            } else {
                Bulk::Solid { cap: 3 }
            }
        }
        "pottery" => {
            if has(&["jug", "bowl", "vessel", "mould", "shell_sealed", "potted", "mortar"]) {
                Bulk::Lathe { cap: 13 }
            } else if has(&["salt_pan", "planter"]) {
                Bulk::Plate
            } else {
                Bulk::Solid { cap: 5 }
            }
        }
        "food" => {
            if has(&["bowl", "jug", "egg", "apple", "coconut", "stew", "porridge", "mushroom", "prickly_pear"]) {
                Bulk::Lathe { cap: 13 }
            } else if name == "hide" || has(&["barrel"]) {
                Bulk::Plate
            } else if has(&["bread"]) {
                Bulk::Solid { cap: 7 }
            } else if name == "salt" || has(&["fish", "crab", "frog", "kelp", "strip", "side", "grain", "flour", "seed", "millet", "root"]) {
                // Flat things and handfuls: a fish is narrower than it is
                // tall, a heap of grain is a heap.
                Bulk::Solid { cap: 3 }
            } else {
                Bulk::Solid { cap: 5 }
            }
        }
        "metal" => {
            if has(&["dust"]) {
                Bulk::Solid { cap: 3 }
            } else {
                Bulk::Solid { cap: 5 }
            }
        }
        "hide" => {
            if (has(&["wool"]) && !has(&["block"])) || has(&["turtle_shell"]) {
                Bulk::Solid { cap: 5 }
            } else if has(&["bone", "sinew", "bast"]) {
                Bulk::Solid { cap: 3 }
            } else {
                Bulk::Plate
            }
        }
        "medicine" => {
            if has(&["bandage"]) {
                Bulk::Solid { cap: 5 }
            } else {
                Bulk::Solid { cap: 3 }
            }
        }
        "cache" => {
            if has(&["pot"]) {
                Bulk::Lathe { cap: 13 }
            } else if has(&["bundle_item"]) {
                Bulk::Solid { cap: 5 }
            } else {
                Bulk::Plate
            }
        }
        "fire" => {
            if has(&["ash_item"]) {
                Bulk::Solid { cap: 3 }
            } else if has(&["peat_item"]) {
                Bulk::Solid { cap: 5 }
            } else {
                Bulk::Plate
            }
        }
        // Loose stone is a lump, the way the ground already draws it
        // (`relief`): a pebble, a nodule, a cobble picked up.
        "rocks" => Bulk::Solid { cap: 3 },
        "plants" | "terrain" => {
            if has(&["stick", "resin", "pebble", "seeds_item", "pad_item", "stake_item", "prop_item"]) {
                Bulk::Solid { cap: 3 }
            } else {
                Bulk::Plate
            }
        }
        _ => Bulk::Plate,
    }
}

/// The bulk `TextureManager::load` gives a picture: [`bulk_for`], or a
/// plate for everything inside [`with_plates`].
pub fn bulk_when_loading(path: &str) -> Bulk {
    #[cfg(test)]
    if PLATES.with(std::cell::Cell::get) {
        return Bulk::Plate;
    }
    bulk_for(path)
}

#[cfg(test)]
thread_local! {
    static PLATES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// **The pack loaded as it was before it had depth**, for a before-and-after
/// from one binary: everything `f` loads is a plate. A switch in the
/// environment would be read once a process and could not give both halves
/// of one picture.
#[cfg(test)]
pub fn with_plates<T>(f: impl FnOnce() -> T) -> T {
    PLATES.with(|p| p.set(true));
    let out = f();
    PLATES.with(|p| p.set(false));
    out
}

#[cfg(test)]
#[path = "item_bulk_tests.rs"]
mod tests;
