//! **A grove burnt out, as a player standing at its edge sees it end.**
//!
//! "после лесного пожара деревья остаются палками из кубов": every tree a
//! fire had been through was the same black column. What a burn leaves now
//! is `primitive_shared::snag`'s -- snags at many heights with bare black
//! branches, and trunks down in the ash beside their stumps -- and this
//! plays it the way it happens: a dozen oaks, birches, firs and pines in a
//! dry meadow, the grass lit at one side, and the whole fire waited out
//! with a player on a stone pad three blocks from one of the trees.
//!
//! The pictures, before, during and after from several sides, and the
//! first trees going over a frame at a time:
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::burnt_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::types as t;
use primitive_shared::types::BlockId;

/// A fir or a pine as `worldgen::place_conifer` grows one, with its foot on
/// `ground + 1`: a column of its logs, rings of needles from a quarter of the
/// way up, a needle on the tip.
fn conifer(at: (i32, i32, i32), height: i32, (log, needles): (BlockId, BlockId)) -> Vec<((i32, i32, i32), BlockId)> {
    let (x, ground, z) = at;
    let top = ground + height;
    let mut cells = Vec::new();
    for y in (ground + 1 + height / 4)..=top {
        let radius = (1 + (top - y) / 2).min(2);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if (dx.abs() == radius && dz.abs() == radius && radius > 1) || (dx, dz) == (0, 0) {
                    continue;
                }
                cells.push(((x + dx, y, z + dz), needles));
            }
        }
    }
    cells.push(((x, top + 1, z), needles));
    for y in ground + 1..=top {
        cells.push(((x, y, z), log));
    }
    cells
}

/// Is this a tree's wood in any state: a piece, a log either way up, char.
fn is_wood(b: BlockId) -> bool {
    t::is_branch(b) || primitive_shared::wood::is_log(b) || matches!(t::block_kind(b), t::BLOCK_CHARRED_LOG | t::BLOCK_BURNING_LOG)
}

/// `Scenario::build`, a couple of hundred cells at a time: a grove is a few
/// thousand edits, and sent in one go they overran what one client is sent
/// a tick -- the rest owed and still on its way when the wait for them ran
/// out, which is a red scenario about the harness and not about a fire.
fn build_in_parts(s: &mut Scenario, cells: &[((i32, i32, i32), BlockId)]) {
    for part in cells.chunks(200) {
        s.build(part);
    }
}

/// The camera at `from`, looking at `at`, and a picture.
fn photograph(s: &mut Scenario, from: (f64, f64, f64), at: DVec3, name: &str) {
    s.stand_at(from);
    s.look_at(at);
    s.frames(3);
    s.shot(name);
}

#[test]
fn a_burnt_grove_leaves_snags_with_bare_branches_and_trunks_down_by_their_stumps() {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let (cx, cz) = (x0 + 30, z0);
    let g = GROUND;
    s.stand_at(feet_on(cx, cz + 22));
    s.server().console_command("/weather clear");
    s.server().console_command("/drought 1");

    // ---- the grove ----
    //
    // On a jittered grid six apart -- the spacing a wood grows at -- three
    // of each: an oak and a birch as the generator grows them grown
    // (`tree_stage_cells`), a fir and a pine of nine to twelve.
    let feet: Vec<(i32, i32)> = (0..12)
        .map(|k| {
            let (i, j) = (k % 4, k / 4);
            (cx - 9 + i * 6 + (k * 7 % 3) - 1, cz - 6 + j * 6 + (k * 5 % 3) - 1)
        })
        .collect();
    // The meadow under it, dry.
    let mut floor = Vec::new();
    for x in cx - 15..=cx + 15 {
        for z in cz - 12..=cz + 12 {
            floor.push(((x, g + 1, z), t::BLOCK_DRY_GRASS));
        }
    }
    // A stone pad for the player, four blocks off the near tree's foot,
    // with nothing on it and nothing round it that burns: they stand where
    // a tree could fall, and no flame reaches them. **The field's own tufts
    // are taken off it too** -- the pad was laid under the meadow's grass at
    // first, and one run in a few the fire came across a tuft in the cell
    // the player stood in and burnt them to death on their own pad.
    let near = feet[9];
    let pad = (near.0, near.1 + 4);
    floor.retain(|&((x, _, z), _)| (x - pad.0).abs() > 2 || (z - pad.1).abs() > 2);
    let mut stone = Vec::new();
    for x in pad.0 - 2..=pad.0 + 2 {
        for z in pad.1 - 2..=pad.1 + 2 {
            stone.push(((x, g, z), t::BLOCK_STONE));
            stone.push(((x, g + 1, z), t::BLOCK_AIR));
        }
    }
    // ...and a firebreak round the grove, two cells of bare stone with
    // nothing on them: in a drought the field's own grass would burn on to
    // the edge of the player's reach, and the scenario is about the grove.
    for x in cx - 17..=cx + 17 {
        for z in cz - 14..=cz + 14 {
            if (x - cx).abs() >= 16 || (z - cz).abs() >= 13 {
                stone.push(((x, g, z), t::BLOCK_STONE));
                stone.push(((x, g + 1, z), t::BLOCK_AIR));
            }
        }
    }
    build_in_parts(&mut s, &stone);
    let mut trees = Vec::new();
    for (k, &(x, z)) in feet.iter().enumerate() {
        let cells: Vec<((i32, i32, i32), BlockId)> = match k % 4 {
            0 | 1 => {
                let leaves = if k % 4 == 0 { t::BLOCK_LEAVES } else { t::BLOCK_BIRCH_LEAVES };
                primitive_shared::worldgen::tree_stage_cells(3, 3 + 17 * k as u32, leaves, |_, _| 0)
                    .expect("a grown tree")
                    .into_iter()
                    .map(|((dx, dy, dz), b)| ((x + dx, g + dy, z + dz), b))
                    .collect()
            }
            2 => conifer((x, g, z), 9 + k as i32 % 3, (t::BLOCK_FIR_LOG, t::BLOCK_FIR_NEEDLES)),
            _ => conifer((x, g, z), 10 + k as i32 % 3, (t::BLOCK_PINE_LOG, t::BLOCK_PINE_NEEDLES)),
        };
        // What the trees take is not grass: the generator writes wood over
        // leaves, and a tree on the meadow stands in it.
        floor.retain(|&(c, _)| !cells.iter().any(|&(w, _)| w == c));
        trees.extend(cells);
    }
    build_in_parts(&mut s, &floor);
    // Leaves first and wood over them, as `branches::in_bark` writes a tree.
    // Where two crowns meet, the first tree's leaf is the one there.
    let wood: Vec<_> = trees.iter().copied().filter(|&(_, b)| is_wood(b)).collect();
    let mut leaves: Vec<((i32, i32, i32), BlockId)> = Vec::new();
    for &(c, b) in trees.iter().filter(|&&(_, b)| !is_wood(b)) {
        if !wood.iter().any(|&(w, _)| w == c) && !leaves.iter().any(|&(l, _)| l == c) {
            leaves.push((c, b));
        }
    }
    build_in_parts(&mut s, &leaves);
    build_in_parts(&mut s, &wood);
    let feet3: Vec<(i32, i32, i32)> = feet.iter().map(|&(x, z)| (x, g + 1, z)).collect();
    let middle = DVec3::new(f64::from(cx) + 0.5, f64::from(g) + 6.0, f64::from(cz) + 0.5);

    // ---- before ----
    photograph(&mut s, feet_on(cx, cz + 24), middle, "burnt/0_before_south");
    photograph(&mut s, feet_on(cx - 26, cz - 4), middle, "burnt/0_before_west");

    // ---- the fire ----
    //
    // The player on the pad, and the grass lit along the west edge.
    s.stand_at(feet_on(pad.0, pad.1));
    let edge: Vec<_> = (cz - 12..=cz + 12)
        .map(|z| ((cx - 15, g + 1, z), primitive_shared::wildfire::alight(t::BLOCK_DRY_GRASS).expect("dry grass burns")))
        .collect();
    for &((x, y, z), b) in &edge {
        s.server().place_block(x, y, z, b);
    }
    let burning_in_the_grove = |s: &Scenario| {
        let mut n = 0;
        for x in cx - 18..=cx + 18 {
            for z in cz - 15..=cz + 15 {
                for y in g + 1..g + 18 {
                    if s.server().block_at(x, y, z).is_some_and(primitive_shared::wildfire::is_blazing) {
                        n += 1;
                    }
                }
            }
        }
        n
    };
    // A generous window, counted in frames: on a loaded machine the server
    // works through the ticks it is asked for behind the frames that ask.
    let mut waited = 0.0;
    let caught = s.until(900.0, |s| {
        waited += FRAME;
        feet3.iter().filter(|&&(x, y, z)| s.server().block_at(x, y + 2, z).is_some_and(primitive_shared::wildfire::is_blazing)).count() >= 3
    });
    println!("[burnt] the fire was in the trees after {waited:.0} s");
    assert!(caught, "the grass fire never climbed the trees");
    s.look_at(middle);
    s.frames(3);
    s.shot("burnt/1_during_from_the_pad");
    photograph(&mut s, feet_on(cx + 24, cz - 2), middle, "burnt/1_during_east");
    s.stand_at(feet_on(pad.0, pad.1));
    s.look_at(middle);

    // ---- the first trees go over ----
    //
    // Waited for in slices of a second, the fire looked at as it goes: a
    // fall heard is photographed a frame of it at a time, the first three.
    //
    // **A slice is a whole second whatever happens in it.** It used to be
    // `until` a fall was heard, and a fall in the air answers that on its
    // first frame: the clock below counted a second a frame for as long as
    // a trunk was falling, the quiet ran out in a quarter of a second, and
    // the pictures after were taken with a tree still in the air.
    let mut falls_seen = 0;
    let mut quiet = 0.0;
    let mut minutes = 0.0;
    while minutes < 25.0 * 60.0 {
        // A burnt tree's own fall, off its stump or its snag -- not a limb
        // that came down when the twig under it burnt through.
        let ours = |s: &Scenario| s.falls.falls().find(|f| f.laid.len() >= 2 && feet.contains(&(f.stump.0, f.stump.2))).cloned();
        let heard = if falls_seen < 3 {
            let frames = (1.0 / FRAME).round() as u32;
            let mut heard = false;
            for _ in 0..frames {
                s.frame();
                if ours(&s).is_some() {
                    heard = true;
                    break;
                }
            }
            heard
        } else {
            s.seconds(1.0);
            false
        };
        minutes += 1.0;
        if heard {
            let fall = ours(&s).expect("a fall");
            // Between the break and where it will lie, a little over the
            // ground: the arc of it, from the trunk standing to the log down.
            let n = fall.laid.len() as f64;
            let (lx, lz) = fall.laid.iter().fold((0.0, 0.0), |(x, z), &((cx, _, cz), _)| (x + f64::from(cx), z + f64::from(cz)));
            let stump = DVec3::new(
                (f64::from(fall.stump.0) + lx / n) / 2.0 + 0.5,
                f64::from(fall.stump.1) + 1.0,
                (f64::from(fall.stump.2) + lz / n) / 2.0 + 0.5,
            );
            println!("[burnt] a tree goes over at {:?} toward {:?}, {} logs", fall.stump, fall.toward, fall.laid.len());
            s.look_at(stump);
            let mut at = 0.0;
            for (k, seconds) in [0.1f32, 0.4, 0.7, 0.95, 1.15, 1.4].into_iter().enumerate() {
                s.seconds(seconds - at);
                at = seconds;
                s.shot(&format!("burnt/2_fall{}_{k}_{seconds:.2}s", falls_seen + 1));
            }
            s.until(4.0, |s| s.falls.is_empty());
            s.frames(3);
            s.shot(&format!("burnt/2_fall{}_9_lying", falls_seen + 1));
            falls_seen += 1;
            s.look_at(middle);
        }
        if minutes as i32 % 5 == 0 {
            if burning_in_the_grove(&s) == 0 {
                quiet += 5.0;
                if quiet >= 15.0 {
                    break;
                }
            } else {
                quiet = 0.0;
            }
        }
    }
    println!("[burnt] the fire was out after about {minutes:.0} s");
    assert_eq!(burning_in_the_grove(&s), 0, "the grove was still burning after {minutes:.0} s");
    // ...and whatever was still in the air is down, and written.
    s.until(10.0, |s| s.falls.is_empty());
    s.seconds(2.0);

    // ...and nothing came down through the player: still on the pad they
    // stood on through the whole fire, alive, and no wood where they are.
    let on_the_pad = cell_of(s.feet());
    let alive = s.health > 0.0;
    let death = s.dead.clone();
    let in_wood = (0..2).any(|dy| s.server().block_at(on_the_pad.0, on_the_pad.1 + dy, on_the_pad.2).is_some_and(is_wood));

    // ---- after ----
    //
    // Taken before anything is asserted, so a red run still shows what it
    // saw. The player goes back to the pad for the asserts after.
    photograph(&mut s, feet_on(cx, cz + 24), middle, "burnt/3_after_south");
    photograph(&mut s, feet_on(cx - 26, cz - 4), middle, "burnt/3_after_west");
    photograph(&mut s, feet_on(cx + 24, cz + 6), middle, "burnt/3_after_east");
    photograph(&mut s, feet_on(cx + 2, cz - 22), middle, "burnt/3_after_north");
    photograph(&mut s, feet_on(cx - 12, cz + 9), DVec3::new(f64::from(cx) + 4.0, f64::from(g) + 3.0, f64::from(cz) - 4.0), "burnt/3_after_inside");

    // ---- what is left ----
    let look = |x, y, z| s.server().block_at(x, y, z);
    let mut snags = 0;
    let mut fallen = 0;
    let mut whole = 0;
    let mut poles = Vec::new();
    for &(x, y, z) in &feet3 {
        let standing = (0..).take_while(|&k| look(x, y + k, z).is_some_and(t::is_branch)).count() as i32;
        let branches = (y..y + standing).any(|yy| {
            [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| look(x + dx, yy, z + dz).is_some_and(t::is_branch))
        });
        let lying = (x - 14..=x + 14).any(|lx| {
            (z - 14..=z + 14).any(|lz| {
                (y..y + 3).any(|ly| {
                    look(lx, ly, lz).is_some_and(|b| t::block_kind(b) == t::BLOCK_CHARRED_LOG && t::block_axis(b) != t::Axis::Y)
                })
            })
        });
        let column: Vec<&str> = (0..14).map(|k| look(x, y + k, z).map_or("?", t::block_name)).collect();
        println!("[burnt] the tree at {:?}: {standing} standing, branches {branches}, lying {lying}: {column:?}", (x, y, z));
        if look(x, y, z).is_some_and(|b| t::block_kind(b) == t::BLOCK_CHARRED_LOG && t::block_axis(b) == t::Axis::Y) {
            let now = primitive_server::logic::felling::burnt_tree((x, y, z), look, |_| false).map(|b| b.fate);
            let beside: Vec<Vec<&str>> = (0..4)
                .map(|k| {
                    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|&(dx, dz)| look(x + dx, y + k, z + dz).map_or("?", t::block_name)).collect()
                })
                .collect();
            println!("[burnt]   a pole: asked again it is {now:?}; beside it {beside:?}");
            poles.push((x, y, z));
        }
        match standing {
            1 | 2 if lying => fallen += 1,
            n if n >= 3 && branches => snags += 1,
            _ => whole += 1,
        }
    }
    println!("[burnt] {snags} snags with bare branches, {fallen} down by their stumps, {whole} other");
    assert!(poles.is_empty(), "poles of char cubes still stand at {poles:?}");
    assert!(snags >= 2, "only {snags} snags stand with bare branches");
    assert!(fallen >= 2, "only {fallen} trees are down by their stumps");
    assert!(s.heard_any(|m| matches!(m, ServerMessage::TreeFall(_))), "the client never heard a burnt tree fall");

    // Nothing in the air: every piece and log joined through wood to
    // something solid that is not wood, and no leaf on nothing.
    let mut wood_cells = std::collections::HashSet::new();
    let mut held = Vec::new();
    for x in cx - 30..=cx + 30 {
        for z in cz - 27..=cz + 27 {
            for y in g + 1..g + 24 {
                if look(x, y, z).is_some_and(is_wood) {
                    wood_cells.insert((x, y, z));
                    if look(x, y - 1, z).is_some_and(|u| !is_wood(u) && t::is_collidable(u)) {
                        held.push((x, y, z));
                    }
                }
            }
        }
    }
    let mut reached: std::collections::HashSet<(i32, i32, i32)> = held.iter().copied().collect();
    while let Some((x, y, z)) = held.pop() {
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            let next = (x + dx, y + dy, z + dz);
            if wood_cells.contains(&next) && reached.insert(next) {
                held.push(next);
            }
        }
    }
    let mut hanging: Vec<_> = wood_cells.difference(&reached).copied().collect();
    hanging.sort_unstable();
    assert!(hanging.is_empty(), "wood left in the air: {hanging:?}");
    let loose = primitive_shared::wildfire::unsupported_leaves(look, (cx, g + 10, cz), 20);
    assert!(loose.is_empty(), "leaves left in the air: {loose:?}");

    assert!(alive, "the player on the pad died: {death:?}");
    assert_eq!((on_the_pad.0, on_the_pad.2), pad, "the player was moved off the pad");
    assert!(!in_wood, "a burnt tree lies in the player");
}
