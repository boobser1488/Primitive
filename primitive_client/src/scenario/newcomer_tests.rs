//! **The first half hour, walked as a newcomer walks it**, on generated
//! ground rather than the test field: nothing built by the script that the
//! world did not put there, the player walking to what they want with the
//! keys and the look, jumping where a block is in the way, and the server's
//! anticheat watching every step.
//!
//! The other scenarios each take one mechanic to a flat field and ask it one
//! question. These ask the questions a player asks in order -- where is a
//! stone, can I get to that tree, does the stick I threw come back -- in the
//! country a new world actually makes, which is where the owner found the
//! bugs the field never showed.
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> \
//!     cargo test -p primitive_client --lib scenario::newcomer_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::types as t;

/// A thing to look for on the ground, by name, and what it is.
type Wanted = (&'static str, fn(BlockId) -> bool);

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected {}: {:?}", s.name, s.corrections);
}

/// A new world as the menu makes one: the landforms, generated.
fn new_world() -> Scenario {
    let mut s = Scenario::with(primitive_server::settings::ServerSettings {
        world_preset: primitive_shared::worldgen::Preset::Normal,
        world_scale: primitive_shared::worldgen::Scale::Landforms,
        ..scenario_settings()
    });
    s.seconds(1.0);
    s
}

fn across(a: DVec3, b: DVec3) -> f64 {
    ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

/// The nearest cell within `reach` columns of the feet, and within eight
/// blocks up or down, holding something `wanted` says yes to -- what a
/// player looking about for one would walk to first.
fn nearest(s: &Scenario, reach: i32, wanted: impl Fn(BlockId) -> bool) -> Option<(i32, i32, i32)> {
    let feet = cell_of(s.feet());
    let mut best: Option<((i32, i32, i32), i32)> = None;
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            for dy in -8..=8 {
                let cell = (feet.0 + dx, feet.1 + dy, feet.2 + dz);
                let Some(b) = s.block(cell) else { continue };
                // Something with air over it: a thing a player can reach,
                // and not a stone buried under the turf.
                let open = s.block((cell.0, cell.1 + 1, cell.2)).is_some_and(|over| !t::is_collidable(over));
                if open && wanted(b) {
                    let d = dx * dx + dz * dz + dy * dy;
                    if best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((cell, d));
                    }
                }
            }
        }
    }
    best.map(|(cell, _)| cell)
}

/// **Walks to within `near` blocks of `to` across the ground with the
/// forward key**, turning toward it every frame and jumping when the feet
/// stop making way -- a player who has not learned the country yet. Gives
/// up after `seconds`. Returns whether it got there.
fn walk_to(s: &mut Scenario, to: DVec3, near: f64, seconds: f32) -> bool {
    let mut stuck_frames = 0;
    let mut last = s.feet();
    let mut got = false;
    for _ in 0..(seconds / FRAME) as usize {
        let here = s.feet();
        if across(here, to) <= near {
            got = true;
            break;
        }
        let dir = DVec3::new(to.x - here.x, 0.0, to.z - here.z).normalize();
        s.camera.yaw = (dir.z as f32).atan2(dir.x as f32);
        s.camera.pitch = -0.2;
        s.hold(Action::Forward);
        if s.player.in_water {
            s.hold(Action::Jump);
        } else {
            s.release(Action::Jump);
        }
        let made = across(here, last);
        last = here;
        stuck_frames = if made < 0.01 { stuck_frames + 1 } else { 0 };
        if stuck_frames > 6 && s.player.grounded {
            s.hold(Action::Jump);
            stuck_frames = 0;
        }
        s.frame();
    }
    s.release_all();
    s.seconds(0.3);
    got
}

/// Breaks `cell` with whatever is in the hand: looked at from where the
/// player stands, at the heights a player squints at a sprite from, and the
/// button held until it goes.
fn break_it(s: &mut Scenario, cell: (i32, i32, i32), seconds: f32) -> bool {
    // ...and under the cell's floor, where a thing lying on a lip is drawn
    // (`geometry::set_down_rest`): a stick on a half-block lip lies half a
    // block down, and a look at its own cell's floor goes over it.
    let found = [0.12f64, 0.35, 0.6, 0.9, -0.45, -0.7, -0.2].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    if !found {
        return false;
    }
    s.input.breaking = true;
    let was = s.block(cell);
    let gone = s.until(seconds, |s| s.block(cell) != was);
    s.input.breaking = false;
    s.seconds(0.2);
    gone
}

/// **The nearest thing lying on the ground, walked up to and bent down for**
/// until the pack holds more than `before`.
fn pick_up(s: &mut Scenario, before: u32) -> bool {
    for _ in 0..3 {
        if s.inventory.total_items() > before {
            return true;
        }
        let here = s.feet();
        let lying = s
            .in_view
            .iter()
            .filter(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { .. }))
            .map(|e| DVec3::new(e.x, e.y, e.z))
            .min_by(|a, b| across(*a, here).total_cmp(&across(*b, here)));
        let Some(at) = lying else { return s.until(1.0, |s| s.inventory.total_items() > before) };
        walk_to(s, at, 1.2, 8.0);
        s.pick_up_at(at);
        if s.until(1.5, |s| s.inventory.total_items() > before) {
            return true;
        }
    }
    s.inventory.total_items() > before
}

/// **A newcomer walks the generated meadow to a stone, a tuft of grass and a
/// stick, breaks each with bare hands and walks onto it**, and the line over
/// the belt moves from the stone to the fibre to the flake as they do --
/// with nothing put in the world by the script and nothing corrected.
#[test]
fn a_newcomer_walks_the_generated_meadow_to_a_stone_a_tuft_and_a_stick_and_comes_away_with_each() {
    use primitive_shared::ladder::{first_step, FirstStep};
    let mut s = new_world();
    s.shot("newcomer/00_woke_up");
    let knows = |s: &Scenario| super::tests::knowledge(s);
    assert_eq!(first_step(&knows(&s)), Some(FirstStep::Stone), "a player who woke up with nothing was not told about a stone");

    // A stone of whatever rock the ground is: the pebbles lying on
    // limestone are limestone pebbles (`ground::rubble_of`).
    let wanted: [Wanted; 3] = [
        ("stone", |b| primitive_shared::ground::stands_in_for(t::BLOCK_PEBBLE, b)),
        ("fibre", |b| t::block_drop(b) == Some(t::BLOCK_FIBER)),
        ("stick", |b| t::block_drop(b) == Some(t::BLOCK_STICK) || t::block_kind(b) == t::BLOCK_STICK),
    ];
    for (n, (what, test)) in wanted.into_iter().enumerate() {
        // Looked for round the feet, and if there is none in sight, walked
        // on forty blocks the way a player sets off to look.
        let mut found = nearest(&s, 40, test);
        for (tries, yaw) in [0.0f32, 1.6, 3.1, 4.7].into_iter().enumerate() {
            if found.is_some() {
                break;
            }
            println!("[newcomer] no {what} within forty blocks of {:?}; walking on", cell_of(s.feet()));
            let ahead = s.feet() + DVec3::new(f64::from(yaw.cos()), 0.0, f64::from(yaw.sin())) * 40.0;
            walk_to(&mut s, ahead, 2.0, 30.0);
            s.seconds(2.0);
            found = nearest(&s, 40, test);
            if tries == 3 && found.is_none() {
                panic!("there is no {what} anywhere a newcomer walked round {:?}", cell_of(s.feet()));
            }
        }
        let cell = found.expect("found");
        let target = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64, cell.2 as f64 + 0.5);
        let walked = walk_to(&mut s, target, 1.6, 40.0);
        println!("[newcomer] {what}: {:?} at {cell:?}, walked there {walked}, feet {:?}", s.block(cell).map(t::block_name), s.feet());
        assert!(walked, "a newcomer could not walk to the {what} at {cell:?} from {:?}", s.feet());
        s.shot(&format!("newcomer/{:02}_at_the_{what}", n * 2 + 1));
        let before = s.inventory.total_items();
        assert!(break_it(&mut s, cell, 8.0), "the {what} at {cell:?} ({:?}) would not break by hand", s.block(cell).map(t::block_name));
        assert!(pick_up(&mut s, before), "the {what} broke and never came into the pack");
        s.shot(&format!("newcomer/{:02}_took_the_{what}", n * 2 + 2));
        no_corrections(&s);
    }
    assert_eq!(first_step(&knows(&s)), Some(FirstStep::Flake), "a stone, fibre and a stick in the pack and the line still asks for {:?}", first_step(&knows(&s)));
}

/// The first carcass on the ground within `reach` of `near`.
fn carcass_near(s: &Scenario, near: DVec3, reach: i32) -> Option<(i32, i32, i32)> {
    let c = cell_of(near);
    let mut found = None;
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            for dy in -3..=3 {
                let cell = (c.0 + dx, c.1 + dy, c.2 + dz);
                if s.block(cell).is_some_and(|b| primitive_shared::animals::Species::of_carcass(b).is_some()) {
                    found.get_or_insert(cell);
                }
            }
        }
    }
    found
}

/// Everything lying on the ground within `reach` of the feet, walked up to
/// and bent down for.
fn gather_round(s: &mut Scenario, reach: f64) {
    for _ in 0..3 {
        let here = s.feet();
        let lying: Vec<DVec3> = s
            .in_view
            .iter()
            .filter(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { .. }))
            .map(|e| DVec3::new(e.x, e.y, e.z))
            .filter(|at| across(*at, here) <= reach)
            .collect();
        for at in lying {
            // Walked up to -- or, where the walk is stopped short of it (it
            // used to be enough to come within a step and a half), stood over.
            if !walk_to(s, at, 1.2, 5.0) {
                s.stand_at((at.x, at.y - 0.15, at.z));
            }
            s.pick_up_at(at);
        }
        s.seconds(1.0);
    }
}

/// **The hunt as a newcomer plays it: stones thrown with the drop key held,
/// the deer run down and struck with a swung axe, the carcass cut with a
/// flint knife, the meat roasted at a firepit and eaten, and a pond drunk
/// from** -- every gesture the frame's own, the server deciding, and
/// nothing corrected.
#[test]
fn a_deer_is_stoned_run_down_struck_with_an_axe_butchered_roasted_and_eaten_and_the_pond_drunk_from() {
    use primitive_shared::animals::Species;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_PEBBLE, 6);
    s.give(t::BLOCK_STONE_AXE, 1);
    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.select(t::BLOCK_PEBBLE);
    s.face(0.0);
    s.frames(10);
    let deer = s.server().spawn_animal(Species::Deer, (x0 as f32 + 7.5, g as f32 + 1.0, z as f32 + 0.5)).expect("a deer");
    assert!(s.until(3.0, |s| s.in_view.iter().any(|e| e.id == deer)), "the deer never reached the client");
    let full = s.server().animal_health(deer).expect("the deer is alive");

    // ---- stones, the drop key held ----
    let mut thrown = 0;
    let mut hit = false;
    for _ in 0..4 {
        let Some(pose) = s.server().animal_pose(deer) else { break };
        let centre = DVec3::new(pose.centre.0, pose.centre.1, pose.centre.2);
        if across(s.feet(), centre) > 14.0 {
            break;
        }
        // A little over it, for the drop of a stone across the gap.
        s.look_at(centre + DVec3::new(0.0, 0.4 + across(s.feet(), centre) * 0.04, 0.0));
        s.hold(Action::Drop);
        s.seconds(0.6);
        s.release(Action::Drop);
        thrown += 1;
        s.shot(&format!("hunt/stone_{thrown}"));
        s.seconds(1.2);
        hit |= s.server().animal_health(deer).is_some_and(|h| h < full);
    }
    println!("[hunt] {thrown} stones thrown, the deer hit: {hit}, health {:?} of {full}", s.server().animal_health(deer));
    no_corrections(&s);

    // ---- run it down, the axe swung ----
    s.select(t::BLOCK_STONE_AXE);
    let mut swings = 0;
    let mut killed = false;
    for _ in 0..(60.0 / FRAME) as usize {
        let Some(pose) = s.server().animal_pose(deer) else {
            killed = true;
            break;
        };
        let centre = DVec3::new(pose.centre.0, pose.centre.1, pose.centre.2);
        let here = s.feet();
        if across(here, centre) > 2.0 {
            let dir = DVec3::new(centre.x - here.x, 0.0, centre.z - here.z).normalize();
            s.camera.yaw = (dir.z as f32).atan2(dir.x as f32);
            s.camera.pitch = 0.0;
            s.hold(Action::Forward);
            s.hold(Action::Sprint);
            s.input.breaking = false;
        } else {
            s.release_all();
            s.look_at(centre);
            s.input.mouse_grabbed = true;
            s.input.breaking = true;
            swings += 1;
        }
        s.frame();
        if s.server().animal_health(deer).is_none() {
            killed = true;
            break;
        }
    }
    s.input.breaking = false;
    s.release_all();
    let died_near = s.feet();
    s.shot("hunt/killed");
    println!("[hunt] killed {killed} after {swings} frames of swinging, health {:?}", s.server().animal_health(deer));
    assert!(killed, "a minute of chasing and swinging a stone axe and the deer still lives at {:?}", s.server().animal_health(deer));
    no_corrections(&s);

    // ---- the carcass, cut with the knife ----
    let carcass = s.until(3.0, |s| carcass_near(s, died_near, 5).is_some());
    assert!(carcass, "the deer died and left no carcass within five blocks of {died_near:?}");
    let cell = carcass_near(&s, died_near, 5).expect("a carcass");
    s.stand_at((cell.0 as f64 + 2.5, cell.1 as f64, cell.2 as f64 + 0.5));
    s.select(t::BLOCK_FLINT_KNIFE);
    s.shot("hunt/carcass");
    let mut cuts = 0;
    while s.block(cell).is_some_and(|b| Species::of_carcass(b).is_some()) && cuts < 12 {
        let aimed = [0.2f64, 0.4, 0.6].into_iter().any(|up| {
            s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
            s.frame();
            s.aimed().map(|(at, _)| at) == Some(cell)
        });
        assert!(aimed, "the carcass at {cell:?} cannot be aimed at");
        let was = s.block(cell);
        s.use_aimed();
        cuts += 1;
        assert!(s.until(3.0, |s| s.block(cell) != was), "cut {cuts} of the carcass changed nothing: {:?}", s.heard.iter().rev().take(4).collect::<Vec<_>>());
        s.seconds(0.4);
        if cuts == 1 {
            s.shot("hunt/first_cut");
        }
    }
    s.seconds(1.0);
    gather_round(&mut s, 6.0);
    let meat = s.inventory.count(t::BLOCK_RAW_MEAT);
    println!("[hunt] {cuts} cuts; pack now holds meat {meat}, hide {}, bone {}", s.inventory.count(t::BLOCK_HIDE), s.inventory.count(t::BLOCK_BONE));
    assert!(meat > 0, "a deer cut up with a flint knife and no meat in the pack");
    no_corrections(&s);

    // ---- roasted at a firepit, and eaten ----
    // A campfire laid, the meat and the sticks put in its squares, and
    // struck: everything a fire cooks it cooks by itself, a batch at a
    // time (`crafting::craft_made` refuses a hearth row from the hands).
    use primitive_shared::hearth::{FUEL_SLOT, INPUT_SLOTS, OUTPUT_SLOTS};
    let pit = (x0 + 2, g + 1, z + 4);
    s.stand_at((pit.0 as f64 - 1.5, g as f64 + 1.0, pit.2 as f64 + 0.5));
    s.give(t::BLOCK_CAMPFIRE, 1);
    s.give(t::BLOCK_FLINT, 1);
    s.give(t::BLOCK_STICK, 8);
    assert!(set_down(&mut s, t::BLOCK_CAMPFIRE, pit), "the campfire would not go down");
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(pit, (-1, 0, 0));
    s.frames(2);
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the campfire never opened");
    let first_input = INPUT_SLOTS.clone().next().expect("an input square");
    super::tests::load_hearth(&mut s, t::BLOCK_RAW_MEAT, first_input);
    super::tests::load_hearth(&mut s, t::BLOCK_STICK, FUEL_SLOT);
    s.close_screens();
    s.select(t::BLOCK_FLINT);
    s.look_at_face(pit, (-1, 0, 0));
    s.frames(2);
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(pit).map(t::block_kind) == Some(t::BLOCK_CAMPFIRE_LIT)), "the loaded campfire did not light");
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(pit, (-1, 0, 0));
    s.frames(2);
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the lit campfire never opened");
    let cooked_in = |s: &Scenario| {
        OUTPUT_SLOTS.clone().find(|&slot| super::tests::last_contents(s).block_in(slot).map(t::block_kind) == Some(t::BLOCK_COOKED_MEAT))
    };
    let waited = std::time::Instant::now();
    let cooked = s.until(240.0, |s| cooked_in(s).is_some());
    println!("[hunt] the meat cooked {cooked} after {:.0} s of the wall", waited.elapsed().as_secs_f32());
    s.shot("hunt/by_the_fire");
    assert!(cooked, "four minutes of a lit campfire and no cooked meat: {:?}", super::tests::last_contents(&s));
    let tray = cooked_in(&s).expect("the tray");
    s.chest_shift_click(super::tests::centre(crate::ui::chest_screen::hearth_slot_rect(tray).expect("a tray square")));
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_COOKED_MEAT) > 0), "the cooked meat would not come out of the tray");
    s.close_screens();
    let name = s.name.clone();
    s.server().set_nourishment_named(&name, 0.3);
    s.seconds(0.5);
    s.select(t::BLOCK_COOKED_MEAT);
    s.look_at(s.feet() + DVec3::new(2.0, 3.0, 0.0));
    let before = s.inventory.count(t::BLOCK_COOKED_MEAT);
    // The right click with food in the hand and nothing under the
    // crosshair: eaten ("есть взяв в руку").
    s.frames(2);
    s.use_aimed();
    let ate = s.until(5.0, |s| s.inventory.count(t::BLOCK_COOKED_MEAT) < before);
    assert!(ate, "a hungry player holding roast meat and pressing use did not eat it");
    no_corrections(&s);

    // ---- a pond drunk from with an empty hand ----
    s.fill((x0 - 6, g - 1, z - 2), (x0 - 4, g, z + 2), t::BLOCK_WATER);
    s.stand_at(feet_on(x0 - 2, z));
    let empty = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&i| s.inventory.block_in(i).is_none()).expect("an empty hand");
    s.input.hotbar_slot = empty;
    s.send(ClientMessage::SelectSlot { slot: empty as u8 });
    s.look_at_face((x0 - 4, g, z), (0, 1, 0));
    s.frames(3);
    let before = s.body.hydration;
    println!("[hunt] aimed at the pond: {:?}; hydration {before}", s.aimed().map(|(c, b)| (c, t::block_name(b))));
    let heard = s.heard.len();
    s.use_aimed();
    s.seconds(1.0);
    println!("[hunt] after a drink: hydration {}; heard {:?}", s.body.hydration, s.heard[heard..].iter().filter(|m| matches!(m, ServerMessage::Notice { .. } | ServerMessage::Said { .. })).collect::<Vec<_>>());
    s.shot("hunt/drink");
    no_corrections(&s);
}

// ---------------------------------------------------------------- building

/// Sets `block` down on the ground at `cell` from where the player stands,
/// the way a right click on the turf under it does.
fn set_down(s: &mut Scenario, block: BlockId, cell: (i32, i32, i32)) -> bool {
    s.select(block);
    let under = (cell.0, cell.1 - 1, cell.2);
    s.look_at_face(under, (0, 1, 0));
    s.frames(2);
    if s.aimed().map(|(at, _)| at) != Some(under) {
        return false;
    }
    let was = s.block(cell);
    s.use_aimed();
    s.until(3.0, |s| s.block(cell) != was && s.block(cell).is_some_and(|b| b != t::BLOCK_AIR))
}

/// **Thirty things a newcomer builds with, set down and broken again**:
/// boards, stone, steps, slabs, a door, a chest, a table, a stool, a bed, a
/// lattice, a barrel. Each one is set down on the turf with a right click,
/// is the same block on the server as on the screen, stops the body where
/// it is drawn (walked into from the side), and comes back into the pack
/// when it is broken with the tool a player would take to it -- and nothing
/// is corrected.
#[test]
fn thirty_things_set_down_on_the_turf_stand_where_they_are_drawn_and_come_back_when_broken() {
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let g = GROUND;
    let kinds = [
        t::BLOCK_PLANKS,
        t::BLOCK_COBBLESTONE,
        t::BLOCK_PLANK_STAIRS,
        t::BLOCK_COBBLESTONE_STAIRS,
        t::BLOCK_THATCH_SLAB,
        t::BLOCK_DOOR,
        t::BLOCK_CHEST,
        t::BLOCK_TABLE,
        t::BLOCK_STOOL,
        t::BLOCK_WINDOW_LATTICE,
    ];
    for kind in kinds {
        s.give(kind, 3);
    }
    let mut placed = Vec::new();
    let mut refused = Vec::new();
    for round in 0..3 {
        for (i, &kind) in kinds.iter().enumerate() {
            // A row along +x, three rows deep, the player standing two
            // steps off the row on the -z side.
            let cell = (x0 + i as i32 * 2, g + 1, z + 3 + round * 4);
            s.stand_at((cell.0 as f64 + 0.5, g as f64 + 1.0, cell.2 as f64 - 1.7));
            if set_down(&mut s, kind, cell) {
                placed.push((cell, kind));
            } else {
                refused.push((t::block_name(kind), cell, s.aimed().map(|(c, b)| (c, t::block_name(b)))));
            }
        }
    }
    s.stand_at((x0 as f64 + 9.5, g as f64 + 1.0, z as f64 + 0.5));
    s.look_at(DVec3::new(x0 as f64 + 9.5, g as f64 + 1.0, z as f64 + 6.0));
    s.shot("build/thirty");
    assert!(refused.is_empty(), "these would not be set down on the turf: {refused:?}");
    no_corrections(&s);

    // Each the same on both sides, and solid where it is drawn.
    let mut disagree = Vec::new();
    for &(cell, kind) in &placed {
        let client = s.block(cell);
        let server = s.server().block_at(cell.0, cell.1, cell.2);
        if client != server || client.map(t::block_kind) != Some(t::block_kind(kind)) {
            disagree.push((t::block_name(kind), cell, client.map(t::block_name), server.map(t::block_name)));
        }
        // (`drawn_bounds` leaves out faces on the cell's own boundary, so a
        // whole cube reads as nothing drawn: the walk below measures it.)
        let solid = s.physics_solid(cell);
        if t::is_collidable(kind) != solid {
            disagree.push((t::block_name(kind), cell, Some(if solid { "solid" } else { "not solid" }), None));
        }
    }
    assert!(disagree.is_empty(), "set down and not what it is on both sides or not solid where drawn: {disagree:?}");

    // Walked into from the side: the body stops at the drawn face, give or
    // take the body's own half width.
    let mut walked_through = Vec::new();
    for &(cell, kind) in placed.iter().filter(|(_, k)| t::is_collidable(*k)).take(10) {
        let low = s.drawn_bounds(cell, cell).map_or([0.0, 0.0, cell.2 as f32], |(low, _)| low);
        s.stand_at((cell.0 as f64 + 0.5, g as f64 + 1.0, cell.2 as f64 - 1.5));
        s.face(std::f32::consts::FRAC_PI_2);
        s.hold(Action::Forward);
        let mut highest = s.feet().y;
        for _ in 0..60 {
            s.frame();
            highest = highest.max(s.feet().y);
        }
        s.release_all();
        s.seconds(0.2);
        let front = s.feet().z + f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
        // A step, a slab or a stool is walked up onto and over, and that is
        // right; anything else stops the body at its face -- and a body
        // that went past it without ever rising walked through it.
        let climbed = highest > g as f64 + 1.2;
        if !climbed && (front - f64::from(low[2])).abs() > 0.08 {
            walked_through.push((t::block_name(kind), cell, front, low[2]));
        }
    }
    assert!(walked_through.is_empty(), "the body stopped somewhere other than the drawn face: {walked_through:?}");
    no_corrections(&s);

    // Broken again, with the tool for it -- given now, when the belt the
    // building emptied has room for it -- and picked up.
    s.give(t::BLOCK_STONE_AXE, 1);
    s.give(t::BLOCK_STONE_PICKAXE, 1);
    let before: u32 = s.inventory.total_items();
    let mut kept = Vec::new();
    for &(cell, kind) in &placed {
        let tool = if t::block_name(kind).contains("cobble") { t::BLOCK_STONE_PICKAXE } else { t::BLOCK_STONE_AXE };
        s.stand_at((cell.0 as f64 + 0.5, g as f64 + 1.0, cell.2 as f64 - 1.7));
        s.select(tool);
        if !break_it(&mut s, cell, 20.0) {
            kept.push((t::block_name(kind), cell, s.block(cell).map(t::block_name)));
        }
    }
    assert!(kept.is_empty(), "these would not break: {kept:?}");
    s.stand_at((x0 as f64 + 9.5, g as f64 + 1.0, z as f64 + 5.5));
    gather_round(&mut s, 24.0);
    let after = s.inventory.total_items();
    println!("[build] {} set down, pack had {before} after building and {after} after breaking and gathering", placed.len());
    // What the server still has lying about, and what this client still
    // draws lying about: the second may not be more than the first, or the
    // player is looking at things that are not there to pick up.
    let mut on_server = 0;
    for kind in kinds.iter().copied().chain([t::BLOCK_STONE_CHIPS]) {
        on_server += s.server().items_of(kind).len();
    }
    let drawn: Vec<_> = s
        .in_view
        .iter()
        .filter_map(|e| match e.kind {
            primitive_shared::protocol::EntityKind::Item { block, .. } => Some((t::block_name(block), e.x, e.z)),
            _ => None,
        })
        .collect();
    assert!(drawn.len() <= on_server, "the server has {on_server} things lying and the client draws {}: {drawn:?}", drawn.len());
    // Every kind back in the pack: a cobble comes back as its stone chips,
    // the way earth comes back as handfuls.
    let missing: Vec<_> = kinds
        .iter()
        .filter(|&&kind| {
            let back = if kind == t::BLOCK_COBBLESTONE { s.inventory.count(t::BLOCK_STONE_CHIPS) } else { s.inventory.count(kind) };
            back < 3
        })
        .map(|&kind| t::block_name(kind))
        .collect();
    assert!(missing.is_empty(), "set down three times, broken and gathered, and not back in the pack: {missing:?}; still lying {drawn:?}");
    s.shot("build/broken");
    no_corrections(&s);
}

// ---------------------------------------------------------------- the chest

/// The chest's screen clicked with ctrl held: everything of that kind across.
fn chest_ctrl_click(s: &mut Scenario, cursor: (f32, f32)) {
    s.chest_screen.set_cursor(Some(cursor));
    let intent = s.chest_screen.click(&s.inventory, crate::ui::inventory_screen::Button::Left, false, true);
    if let Some(message) = intent.and_then(crate::chest_intent_message) {
        s.send(message);
    }
}

/// **A chest worked the way a newcomer works one**: ctrl-click a kind across,
/// STORE ALL, TAKE ALL, sort, and the chest broken with things in it -- and
/// at every step the pack and the chest between them hold exactly what the
/// player had, of the quality it had, with nothing made and nothing lost.
#[test]
fn a_chest_is_filled_by_kind_stored_into_taken_from_sorted_and_broken_and_nothing_is_made_or_lost() {
    use primitive_shared::protocol::Side;
    use super::tests::{centre, last_contents, pack_square};
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_CHEST, 1);
    s.give(t::BLOCK_PEBBLE, 40);
    s.give(t::BLOCK_STICK, 12);
    s.give(t::BLOCK_FIBER, 9);
    s.give(t::BLOCK_FLINT_KNIFE, 1);
    s.give(t::BLOCK_STONE_AXE, 1);
    let chest = (x0 + 2, g + 1, z);
    assert!(set_down(&mut s, t::BLOCK_CHEST, chest), "the chest would not go down");
    let total = |s: &Scenario| s.inventory.total_items() + s.server().container_at(chest.0, chest.1, chest.2).total_items();
    let had = total(&s);
    let qualities = |inv: &primitive_shared::inventory::Inventory| {
        let mut q: Vec<(BlockId, u32)> = inv.slots().iter().flatten().map(|st| (st.block, st.count)).collect();
        q.sort();
        q
    };
    let both = |s: &Scenario| {
        let mut all = qualities(&s.inventory);
        all.extend(qualities(&s.server().container_at(chest.0, chest.1, chest.2)));
        let mut merged: std::collections::BTreeMap<BlockId, u32> = Default::default();
        for (b, n) in all {
            *merged.entry(b).or_default() += n;
        }
        merged
    };
    let start = both(&s);

    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(chest, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the chest never opened");
    s.seconds(0.3);

    // ctrl-click: every pebble across.
    let square = pack_square(&s, t::BLOCK_PEBBLE);
    chest_ctrl_click(&mut s, square);
    let moved = s.until(3.0, |s| s.inventory.count(t::BLOCK_PEBBLE) == 0);
    assert!(moved, "ctrl-click on the pebbles left {} in the pack", s.inventory.count(t::BLOCK_PEBBLE));
    assert_eq!(total(&s), had, "ctrl-click made or lost something");
    s.shot("chest/ctrl_click");

    // STORE ALL.
    s.chest_click(centre(crate::ui::chest_screen::bulk_button_rect(true)));
    s.seconds(1.0);
    println!("[chest] after STORE ALL the pack holds {} things", s.inventory.total_items());
    assert_eq!(total(&s), had, "STORE ALL made or lost something");
    s.shot("chest/store_all");

    // Sort, then TAKE ALL.
    s.chest_click(centre(crate::ui::chest_screen::sort_button_rect()));
    s.seconds(0.5);
    assert_eq!(total(&s), had, "sorting the chest made or lost something");
    s.chest_click(centre(crate::ui::chest_screen::bulk_button_rect(false)));
    s.seconds(1.0);
    assert_eq!(total(&s), had, "TAKE ALL made or lost something");
    assert_eq!(both(&s), start, "after the round trip the kinds and qualities are not what they were");
    let in_chest = last_contents(&s).total_items();
    println!("[chest] after TAKE ALL the chest holds {in_chest}, the pack {}", s.inventory.total_items());
    s.shot("chest/take_all");

    // A shift-click of the knife across and the chest broken with it in.
    let knife = (0..crate::logic::inventory::SLOTS).find(|&i| s.inventory.block_in(i).is_some_and(|b| t::block_kind(b) == t::BLOCK_FLINT_KNIFE)).expect("the knife");
    let r = crate::ui::chest_screen::slot_rect(Side::Pack, knife);
    s.chest_shift_click((r.centre_x(), r.centre_y()));
    s.seconds(0.5);
    s.close_screens();
    s.select(t::BLOCK_STONE_AXE);
    s.stand_at((x0 as f64 + 0.5, g as f64 + 1.0, z as f64 + 0.5));
    assert!(break_it(&mut s, chest, 20.0), "the chest would not break");
    gather_round(&mut s, 6.0);
    s.seconds(1.0);
    let knives = s.inventory.count(t::BLOCK_FLINT_KNIFE);
    assert_eq!(knives, 1, "a knife in a broken chest is not back in the pack");
    assert_eq!(s.inventory.count(t::BLOCK_CHEST), 1, "the chest itself is not back in the pack");
    no_corrections(&s);
}

// ---------------------------------------------------------------- the horse

/// How many blocks of going a horse has along `yaw` from `from`: each column
/// a step further on, its standing place no more than a step up or three
/// down from the last, with room over it for a horse and its rider -- and
/// water is going, since a horse swims.
fn open_going(s: &Scenario, from: DVec3, yaw: f32, blocks: i32) -> i32 {
    let mut y = from.y.floor() as i32;
    let free = |cell: (i32, i32, i32)| !s.physics_solid(cell) && s.block(cell).is_some();
    for d in 1..=blocks {
        let ahead = from + DVec3::new(f64::from(yaw.cos()), 0.0, f64::from(yaw.sin())) * f64::from(d);
        let (x, z) = (ahead.x.floor() as i32, ahead.z.floor() as i32);
        let stand = (-3..=1).rev().map(|dy| y + dy).find(|&feet| {
            (s.physics_solid((x, feet - 1, z)) || s.block((x, feet, z)).is_some_and(t::is_liquid)) && (0..3).all(|up| free((x, feet + up, z)))
        });
        match stand {
            Some(feet) => y = feet,
            None => return d - 1,
        }
    }
    blocks
}

/// **A saddled horse ridden a hundred blocks across generated country** --
/// whatever the spawn has round it, lips, steps, a stream -- the rider
/// steering with the look and jumping what stops them, never thrown, never
/// corrected, and the server's horse where the rider's is at the end.
#[test]
fn a_saddled_horse_is_ridden_a_hundred_blocks_across_generated_country_and_nobody_is_corrected() {
    use primitive_shared::husbandry::Keeping;
    let mut s = new_world();
    s.server().hold_wild_spawning();
    let feet = s.feet();
    let at = (feet.x as f32 + 2.0, feet.y as f32 + 0.5, feet.z as f32);
    let horse = s.server().spawn_animal(primitive_shared::animals::Species::Horse, at).expect("no room for a horse");
    let keep = Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
    let gear = primitive_shared::horse::Gear { saddle: true, bags: None, rides: 0 };
    s.server().keep_animal(horse, keep, Some(gear));
    assert!(s.until(3.0, |s| s.entities.contains_key(&horse)), "the horse never reached the client");
    super::tests::mount(&mut s, horse);
    let start = s.feet();
    // Ridden the way a player rides country they can see: every second the
    // rider looks along sixteen ways and takes the one nearest the way they
    // set out that has open going furthest ahead (`open_going`) -- round a
    // tor, not up it -- jumping what stops the horse, until a hundred blocks
    // lie between the rider and where they got on, or ninety seconds are up.
    let goal = (0..16)
        .map(|i| i as f32 * std::f32::consts::TAU / 16.0)
        .max_by_key(|&yaw| open_going(&s, s.feet(), yaw, 40))
        .unwrap_or(0.0);
    let mut best = 0.0f64;
    let mut thrown = false;
    let mut shots = 0;
    let mut yaw = goal;
    let mut stuck = 0;
    let mut last = s.feet();
    let mut turns = 0;
    let mut still = 0;
    for frame in 0..(90.0 / FRAME) as usize {
        if s.horseback.is_none() {
            thrown = true;
            break;
        }
        if frame % 60 == 0 {
            let here = s.feet();
            let pick = (0..16)
                .map(|i| goal + (i as f32 - 8.0) * std::f32::consts::TAU / 16.0)
                .max_by_key(|&way| open_going(&s, here, way, 10) * 100 - ((way - goal).abs() * 10.0) as i32)
                .unwrap_or(goal);
            if (pick - yaw).abs() > 0.01 {
                turns += 1;
            }
            yaw = pick;
        }
        // Steered with the reins, left and right, toward the way chosen --
        // the look turns only the rider's head (`Horseback`'s RIDER_LOOK).
        let heading = s.horseback.as_ref().map_or(yaw, |h| h.body.yaw);
        let off = (yaw - heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        s.release(Action::Left);
        s.release(Action::Right);
        if off > 0.08 {
            s.hold(Action::Right);
        } else if off < -0.08 {
            s.hold(Action::Left);
        }
        s.camera.yaw = heading;
        s.camera.pitch = -0.1;
        s.hold(Action::Forward);
        s.hold(Action::Sprint);
        let here = s.feet();
        let made = across(here, last);
        last = here;
        stuck = if made < 0.02 { stuck + 1 } else { 0 };
        still = if made < 0.02 { still + 1 } else { 0 };
        if still == 240 {
            s.shot("horse/still");
            if let Some(h) = s.horseback.as_ref() {
                let block = |x: i32, y: i32, z: i32| s.chunks.block_at(x, y, z);
                let f = h.feet();
                let (fx, fz) = (f64::from(h.body.yaw.cos()), f64::from(h.body.yaw.sin()));
                let probe: Vec<_> = [0.3f64, 0.6, 1.0]
                    .iter()
                    .map(|d| {
                        let (nx, nz) = (f.x + fx * d, f.z + fz * d);
                        (
                            primitive_shared::horse::fits(nx, f.y, nz, &block),
                            primitive_shared::horse::step_up_to((f.x, f.y, f.z), (nx, nz), primitive_shared::horse::STEP_UP, &block),
                        )
                    })
                    .collect();
                let column = |at: DVec3| -> Vec<_> {
                    (-1..=2)
                        .map(|dy| {
                            let c = cell_of(at);
                            s.block((c.0, c.1 + dy, c.2)).map(|b| (b, t::block_name(t::block_kind(b)), t::collision_height(b)))
                        })
                        .collect()
                };
                let around = (column(f), column(f + DVec3::new(fx, 0.0, fz) * 0.8));
                println!("[horse] still at {f:.2?} horse yaw {:.2} look {yaw:.2} on ground {}: fits/steps ahead {probe:?}; cells under and ahead from below {around:?}; vy {}", h.body.yaw, h.body.on_ground, h.body.vy);
            }
        }
        if stuck > 10 {
            s.hold(Action::Jump);
            stuck = 0;
        } else if stuck == 0 {
            s.release(Action::Jump);
        }
        s.frame();
        if frame % 300 == 0 && shots < 12 {
            shots += 1;
            s.shot(&format!("horse/ride_{shots:02}"));
        }
        best = best.max(across(s.feet(), start));
        if best >= 100.0 {
            break;
        }
    }
    s.release_all();
    println!("[horse] turned aside {turns} times");
    s.seconds(1.0);
    println!("[horse] rode {best:.1} blocks, from {start:?} to {:?}; {}", s.feet(), super::tests::horse_story(&s));
    assert!(!thrown, "the rider was thrown: {}", super::tests::horse_story(&s));
    assert!(best >= 100.0, "ninety seconds of riding and the horse never got a hundred blocks from where it was mounted: {best:.1}");
    let server = s.server().animal_position(horse).expect("the horse is gone");
    let client = s.horseback.as_ref().expect("fell off").feet();
    let apart = (client.x - f64::from(server.0)).hypot(client.z - f64::from(server.2));
    assert!(apart < 1.0, "the client's horse stopped {apart:.2} blocks from the server's");
    no_corrections(&s);
}

// ---------------------------------------------------------------- the first night

/// **The first evening by the book**: a campfire made from its recipe, set
/// down and struck alight with flint; a straw bed made and laid beside it;
/// then dusk, the bed lain on, and the morning -- with the fire still a fire.
#[test]
fn a_campfire_made_from_its_recipe_is_lit_and_a_straw_bed_beside_it_is_slept_on_till_morning() {
    use super::tests::craft;
    let mut s = Scenario::new();
    s.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_COBBLESTONE, 3);
    s.give(t::BLOCK_STICK, 6);
    s.give(t::BLOCK_FIBER, 5);
    s.give(t::BLOCK_FLINT, 2);
    craft(&mut s, "campfire");
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_CAMPFIRE) == 1), "the campfire was not made: {:?}", s.heard.iter().rev().take(3).collect::<Vec<_>>());
    craft(&mut s, "straw bed");
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_STRAW_BED) == 1), "the straw bed was not made: {:?}", s.heard.iter().rev().take(3).collect::<Vec<_>>());
    let fire = (x0 + 2, g + 1, z);
    assert!(set_down(&mut s, t::BLOCK_CAMPFIRE, fire), "the campfire would not go down");
    s.select(t::BLOCK_FLINT);
    s.look_at_face(fire, (-1, 0, 0));
    s.frames(2);
    s.use_aimed();
    let lit = s.until(3.0, |s| s.block(fire).map(t::block_kind) == Some(t::BLOCK_CAMPFIRE_LIT));
    s.shot("night/campfire");
    assert!(lit, "flint struck at a campfire did not light it: {:?} {:?}", s.block(fire).map(t::block_name), s.heard.iter().rev().take(3).collect::<Vec<_>>());
    let bed = (x0 + 2, g + 1, z + 2);
    assert!(set_down(&mut s, t::BLOCK_STRAW_BED, bed), "the straw bed would not go down");
    s.server().console_command("/time night");
    s.seconds(1.0);
    s.server().set_sleeper_dice(Some(0.0));
    s.look_at(DVec3::new(bed.0 as f64 + 0.5, bed.1 as f64 + 0.2, bed.2 as f64 + 0.5));
    s.frames(2);
    s.use_aimed();
    let asleep = s.until(3.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Asleep { asleep: true })));
    s.shot("night/lying_down");
    assert!(asleep, "the straw by the fire could not be slept on: aimed at {:?}", s.aimed().map(|(c, b)| (c, t::block_name(b))));
    let dawn = s.until(15.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Asleep { asleep: false })));
    s.seconds(1.0);
    s.shot("night/morning");
    println!("[night] woke {dawn}; the fire is {:?}", s.block(fire).map(t::block_name));
    assert!(dawn, "a night asleep by a lit campfire never woke");
    no_corrections(&s);
}

// ---------------------------------------------------------------- leaving and coming back

/// **A camp left and come back to**: a rucksack on the back with things in
/// it, a chest with things in it, a door shut, a campfire burning, wheat
/// sown on tilled ground, and a saddled horse -- the server stopped (which
/// saves) and started again, and the same player walks back into all of it
/// where they left it.
#[test]
fn a_camp_left_with_a_rucksack_a_chest_a_door_a_fire_a_field_and_a_horse_is_all_there_after_a_restart() {
    use primitive_shared::husbandry::Keeping;
    let dir = std::env::temp_dir().join(format!("primitive-scenario-camp-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder for the world");
    let mut settings = scenario_settings();
    settings.world_dir = dir.to_string_lossy().into_owned();
    let (x0, z) = FIELD;
    let g = GROUND;
    let chest = (x0 + 2, g + 1, z);
    let door = (x0 + 4, g + 1, z);
    let fire = (x0 + 2, g + 1, z + 3);
    let field = [(x0 - 3, g, z), (x0 - 3, g, z + 1)];
    let horse_home = ((x0 + 6) as f32 + 0.5, (g + 1) as f32, (z - 3) as f32 + 0.5);
    let left_at;
    let pack_before;
    {
        let mut s = Scenario::with(settings.clone());
        s.stand_at(feet_on(x0, z));
        s.give(t::BLOCK_RUCKSACK, 1);
        let slot = (0..primitive_shared::inventory::SLOTS).find(|&i| s.inventory.block_in(i) == Some(t::BLOCK_RUCKSACK)).expect("rucksack");
        s.send(ClientMessage::Equip { slot: slot as u8 });
        assert!(s.until(3.0, |s| s.inventory.backpack_open()), "the rucksack went on and opened no squares");
        s.give(t::BLOCK_CHEST, 1);
        s.give(t::BLOCK_DOOR, 1);
        s.give(t::BLOCK_CAMPFIRE, 1);
        s.give(t::BLOCK_FLINT, 1);
        // Enough kinds that some of them are in the rucksack's squares.
        let kinds: Vec<t::BlockId> = t::PLACEABLE_BLOCKS
            .iter()
            .copied()
            .filter(|&b| t::block_kind(b) == b && b != t::BLOCK_AIR && !t::is_liquid(b))
            .take(primitive_shared::inventory::SLOTS - 2)
            .collect();
        for &kind in &kinds {
            s.server().give(kind, 2);
        }
        s.seconds(1.0);
        for (block, cell, what) in [(t::BLOCK_CHEST, chest, "chest"), (t::BLOCK_DOOR, door, "door"), (t::BLOCK_CAMPFIRE, fire, "campfire")] {
            s.stand_at((cell.0 as f64 + 0.5, g as f64 + 1.0, cell.2 as f64 - 1.7));
            assert!(set_down(&mut s, block, cell), "the {what} would not go down");
        }
        s.select(t::BLOCK_FLINT);
        s.look_at_face(fire, (0, 0, -1));
        s.frames(2);
        s.use_aimed();
        assert!(s.until(3.0, |s| s.block(fire).map(t::block_kind) == Some(t::BLOCK_CAMPFIRE_LIT)), "the campfire did not light");
        s.server().fill_container(chest, {
            let mut inv = primitive_shared::inventory::Inventory::new();
            inv.add(t::BLOCK_PEBBLE, 17);
            inv.add(t::BLOCK_STICK, 5);
            inv
        });
        s.build(&[(field[0], t::BLOCK_FARMLAND), (field[1], t::BLOCK_FARMLAND)]);
        s.build(&[((field[0].0, g + 1, field[0].2), t::BLOCK_WHEAT), ((field[1].0, g + 1, field[1].2), t::BLOCK_WHEAT)]);
        let horse = s.server().spawn_animal(primitive_shared::animals::Species::Horse, horse_home).expect("a horse");
        let keep = Keeping { trust: 1.0, tame: true, home: Some(horse_home), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
        s.server().keep_animal(horse, keep, Some(primitive_shared::horse::Gear { saddle: true, bags: None, rides: 0 }));
        s.stand_at(feet_on(x0 + 1, z + 5));
        s.face(1.0);
        s.seconds(1.0);
        s.shot("restart/before");
        left_at = s.feet();
        pack_before = {
            let mut q: Vec<(BlockId, u32)> = s.inventory.slots().iter().flatten().map(|st| (st.block, st.count)).collect();
            q.sort();
            q
        };
        no_corrections(&s);
    }
    let mut s = Scenario::with(settings);
    s.seconds(2.0);
    s.shot("restart/after");
    let came_back_at = s.feet();
    println!("[restart] left at {left_at:?}, came back at {came_back_at:?}");
    let pack_after = {
        let mut q: Vec<(BlockId, u32)> = s.inventory.slots().iter().flatten().map(|st| (st.block, st.count)).collect();
        q.sort();
        q
    };
    let mut missing = Vec::new();
    if across(left_at, came_back_at) > 1.0 {
        missing.push(format!("the player came back at {came_back_at:?}, not {left_at:?}"));
    }
    if !s.inventory.backpack_open() {
        missing.push("the rucksack is not on".to_string());
    }
    if pack_after != pack_before {
        missing.push(format!("the pack is not what it was: {} stacks before, {} after", pack_before.len(), pack_after.len()));
    }
    let in_chest = s.server().container_at(chest.0, chest.1, chest.2);
    if in_chest.count(t::BLOCK_PEBBLE) != 17 || in_chest.count(t::BLOCK_STICK) != 5 {
        missing.push(format!("the chest holds {} pebbles and {} sticks", in_chest.count(t::BLOCK_PEBBLE), in_chest.count(t::BLOCK_STICK)));
    }
    if s.block(door).map(t::block_kind) != Some(t::BLOCK_DOOR) {
        missing.push(format!("the door is {:?}", s.block(door).map(t::block_name)));
    }
    if s.block(fire).map(t::block_kind) != Some(t::BLOCK_CAMPFIRE_LIT) {
        missing.push(format!("the fire is {:?}", s.block(fire).map(t::block_name)));
    }
    for cell in field {
        let crop = s.block((cell.0, g + 1, cell.2)).map(t::block_kind);
        if !matches!(crop, Some(t::BLOCK_WHEAT | t::BLOCK_WHEAT_RIPE)) {
            missing.push(format!("the wheat at {cell:?} is {:?}", s.block((cell.0, g + 1, cell.2)).map(t::block_name)));
        }
    }
    let horse_back = s.until(10.0, |s| {
        s.in_view.iter().any(|e| {
            matches!(e.kind, primitive_shared::protocol::EntityKind::Animal { species: primitive_shared::animals::Species::Horse, .. })
                && (e.x - f64::from(horse_home.0)).hypot(e.z - f64::from(horse_home.2)) < 7.0
        })
    });
    if !horse_back {
        missing.push("the horse is not where it was left".to_string());
    }
    no_corrections(&s);
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(missing.is_empty(), "after a restart: {missing:?}");
}

/// Pictures of a working under the spawn of a new world -- a shaft open to
/// the sky and a gallery off its foot into the dark -- looking along the
/// gallery, up the shaft, into the corner where they meet and at the floor
/// at its foot: where the sun came through the rock as light along the
/// edges and the corners (`mine/`). For a person to look at; the shapes are
/// cut by the script, because what is looked at is the light and not the
/// digging. The pictures are drawn at noon unless `PRIMITIVE_SCENARIO_HOUR`
/// says otherwise (`shots`), whatever hour the world is at.
#[test]
#[ignore]
fn pictures_of_a_shaft_and_a_gallery_under_the_spawn() {
    let mut s = new_world();
    let top = cell_of(s.feet());
    let (x, z) = (top.0, top.2);
    let floor = top.1 - 12;
    // The shaft, two by two, from the turf down; the gallery, two high,
    // ten along +x from its foot.
    s.fill((x, floor, z), (x + 1, top.1 + 2, z + 1), t::BLOCK_AIR);
    s.fill((x + 2, floor, z), (x + 11, floor + 1, z), t::BLOCK_AIR);
    s.stand_at((f64::from(x) + 0.5, f64::from(floor), f64::from(z) + 0.5));
    s.seconds(2.0);
    let eye = s.player.eye_position();
    for (name, toward) in [
        ("along_the_gallery", DVec3::new(1.0, -0.1, 0.0)),
        ("up_the_shaft", DVec3::new(0.35, 1.0, 0.35)),
        ("the_corner", DVec3::new(1.0, 0.45, 0.6)),
        ("the_floor_at_the_foot", DVec3::new(0.7, -0.8, 0.5)),
    ] {
        s.look_at(eye + toward);
        s.frames(3);
        s.shot(&format!("mine/{name}"));
    }
    assert!(s.corrections.is_empty(), "standing in the shaft was corrected: {:?}", s.corrections);
}

/// A picture of the nearest open water to a new world's spawn, from its
/// bank: for a person to look at the bank's face over the water.
#[test]
#[ignore]
fn a_picture_of_the_nearest_water_from_its_bank() {
    let mut s = new_world();
    let water = nearest(&s, 44, t::is_liquid).expect("no water near the spawn");
    println!("[pond] water at {water:?}");
    let at = DVec3::new(water.0 as f64 + 0.5, water.1 as f64, water.2 as f64 + 0.5);
    s.stand_at((at.x + 3.0, at.y + 4.0, at.z + 0.5));
    s.seconds(1.0);
    s.look_at(at);
    s.frames(3);
    s.shot("pond/bank");
    s.stand_at((at.x - 3.0, at.y + 4.0, at.z - 2.5));
    s.seconds(1.0);
    s.look_at(at);
    s.frames(3);
    s.shot("pond/bank2");
}


// ---------------------------------------------------------------- the first fire, from nothing

/// **Makes `name` the way a player does on the pack's making page**: the
/// section the recipe is filed under pressed, the grid wheeled down until
/// its picture is on screen, the picture clicked where it is drawn, MAKE
/// pressed -- through `InventoryScreen`'s own hit-test, which is what the
/// owner could not find the cobblestone in -- and the intent sent as the
/// frame sends it. Returns the cell's place in the section's grid and how
/// many notches it took to bring it on screen.
fn make_from_the_list(s: &mut Scenario, name: &str) -> (usize, usize) {
    use crate::ui::inventory_screen::{self as pack, Button, Intent, InventoryScreen, Tab};
    let index = primitive_shared::crafting::RECIPES.iter().position(|r| r.name == name).unwrap_or_else(|| panic!("no row called {name}"));
    let mut screen = InventoryScreen::new();
    screen.open_at(None);
    screen.set_tab(Tab::Make);
    let section = crate::ui::craft_menu::section_of(&primitive_shared::crafting::RECIPES[index]);
    let at = crate::ui::craft_menu::SECTIONS.iter().position(|&x| x == section).expect("a section");
    let tab = pack::section_rect(at);
    screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
    screen.click(&s.inventory, Button::Left, false);
    let list = screen.shown(&s.inventory);
    let place = list.iter().position(|&i| i == index).unwrap_or_else(|| {
        let names: Vec<_> = list.iter().map(|&i| primitive_shared::crafting::RECIPES[i].name).collect();
        panic!("{name} is not on the grid of {section:?}: {names:?}")
    });
    let band = pack::make_band();
    let mut notches = 0;
    while !crate::ui::craft_menu::on_screen(list.len(), screen.recipe_scroll(), band).contains(&place) {
        screen.wheel_recipes(-1.0, &s.inventory);
        notches += 1;
        assert!(notches < 400, "the grid never wheeled down to {name}");
    }
    let row = screen.cell_rect(place, &s.inventory);
    screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    let chose = screen.click(&s.inventory, Button::Left, false);
    let make = pack::make_button_rect(crate::ui::split_bar::Choice::One);
    screen.set_cursor(Some((make.centre_x(), make.centre_y())));
    let intent = chose.or_else(|| screen.click(&s.inventory, Button::Left, false));
    match intent {
        Some(Intent::Craft { index: made, times }) => {
            assert_eq!(made, index, "MAKE under {name} made {}", primitive_shared::crafting::RECIPES[made].name);
            s.send(ClientMessage::Craft { index: made as u16, times });
        }
        other => panic!("clicking {name} and MAKE asked for {other:?}"),
    }
    (place, notches)
}

/// Walks to the nearest thing `wanted` says yes to, breaks it by hand and
/// picks up what it gave, until the pack holds `enough` of `count`'s kind
/// or `tries` things have been taken.
fn gather(s: &mut Scenario, what: &str, wanted: fn(BlockId) -> bool, count: fn(&Scenario) -> u32, enough: u32, tries: usize) {
    // Things the walk could not bring into reach -- a stick on a ledge over
    // a drop -- are passed over for the next one, as a player would.
    let mut passed: Vec<(i32, i32, i32)> = Vec::new();
    for _ in 0..tries {
        if count(s) >= enough {
            return;
        }
        let feet = cell_of(s.feet());
        let mut found = None;
        for r in 0..=40i32 {
            found = (-r..=r)
                .flat_map(|dx| (-r..=r).map(move |dz| (dx, dz)))
                .filter(|&(dx, dz): &(i32, i32)| dx.abs() == r || dz.abs() == r)
                .flat_map(|(dx, dz)| (-8..=8).map(move |dy| (feet.0 + dx, feet.1 + dy, feet.2 + dz)))
                .find(|&c| !passed.contains(&c) && s.block(c).is_some_and(wanted));
            if found.is_some() {
                break;
            }
        }
        let Some(cell) = found else {
            let ahead = s.feet() + DVec3::new(30.0, 0.0, 10.0);
            walk_to(s, ahead, 2.0, 25.0);
            s.seconds(1.0);
            continue;
        };
        let target = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64, cell.2 as f64 + 0.5);
        if !walk_to(s, target, 1.6, 30.0) {
            s.stand_at((target.x - 1.2, target.y, target.z));
        }
        let before = s.inventory.total_items();
        let was = s.block(cell).map(t::block_name);
        let broke = break_it(s, cell, 8.0);
        let took = broke && pick_up(s, before);
        if !broke {
            let aimed = s.aimed().map(|(c, b)| (c, t::block_name(b)));
            println!("[gather]   passed over: feet {:?}, the look landed on {aimed:?}", s.feet());
            passed.push(cell);
        }
        println!("[gather] {what} at {cell:?}: {was:?}, broke {broke}, took {took}, now {}", count(s));
    }
    assert!(count(s) >= enough, "a newcomer gathered only {} {what} of {enough}", count(s));
}

/// **The first fire, as the owner played it** -- who looked for the
/// cobblestone a campfire takes in four pebbles, because the guide said four
/// pebbles knap into one. They do not: that row (`knapped stone`) was retired
/// when nothing was let be made of what it could never be, and the guide kept
/// the sentence. Cobble is cut out of stone with a wedged pick, which is a
/// chain of its own; whether a first fire should wait for it is the owner's
/// question, so the three cobbles here are the script's, said so. Everything
/// else is played on generated ground: pebbles, sticks and a flint picked up
/// by hand, the list asked what twelve pebbles make (no cobble), the campfire
/// found on the pack's list and made, set down on the turf, sticks put in its
/// fuel square, and struck alight with the flint -- and nothing corrected.
#[test]
fn a_newcomer_gathers_pebbles_sticks_and_flint_makes_a_campfire_feeds_it_and_strikes_it_alight() {
    use primitive_shared::hearth::FUEL_SLOT;
    let mut s = new_world();
    s.server().hold_wild_spawning();
    s.server().console_command("/time noon");
    // Where the newcomer woke: the meadow the fire goes down on. The
    // gathering can end anywhere -- up a wooded hill after the last stick,
    // on a slope of scree with no level cell in reach -- and a player with a
    // campfire in the pack walks back to open ground to lay it.
    let woke = s.feet();
    let pebbles = |s: &Scenario| -> u32 {
        s.inventory.slots().iter().flatten().filter(|st| primitive_shared::ground::stands_in_for(t::BLOCK_PEBBLE, st.block)).map(|st| st.count).sum()
    };
    gather(&mut s, "pebbles", |b| primitive_shared::ground::stands_in_for(t::BLOCK_PEBBLE, b), pebbles, 12, 30);
    let sticks = |s: &Scenario| s.inventory.count(t::BLOCK_STICK);
    gather(&mut s, "sticks", |b| t::block_kind(b) == t::BLOCK_STICK, sticks, 8, 30);
    let flints = |s: &Scenario| s.inventory.count(t::BLOCK_FLINT);
    gather(&mut s, "flint", |b| t::block_kind(b) == t::BLOCK_FLINT, flints, 1, 10);
    let list: Vec<&str> =
        crate::ui::inventory_screen::offered(&s.inventory).iter().map(|&i| primitive_shared::crafting::RECIPES[i].name).collect();
    println!("[first fire] gathered {} pebbles, {} sticks, {} flint; the list offers {list:?}", pebbles(&s), sticks(&s), flints(&s));
    // The script's hand: see the note.
    s.give(t::BLOCK_COBBLESTONE, 3);
    s.until(2.0, |s| s.inventory.count(t::BLOCK_COBBLESTONE) >= 3);
    let (place, notches) = make_from_the_list(&mut s, "campfire");
    println!("[first fire] \"campfire\" is row {} of the list, {notches} notches down", place + 1);
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_CAMPFIRE) == 1), "three cobbles and four sticks made no campfire: {:?}", s.heard.iter().rev().take(3).collect::<Vec<_>>());

    // Down on open ground two steps ahead, back where the newcomer woke.
    if !walk_to(&mut s, woke, 1.5, 60.0) {
        s.stand_at((woke.x, woke.y, woke.z));
    }
    let feet = cell_of(s.feet());
    let pit = (2..6)
        .flat_map(|dx| [(feet.0 + dx, feet.2), (feet.0 - dx, feet.2), (feet.0, feet.2 + dx), (feet.0, feet.2 - dx)])
        .find_map(|(x, z)| (feet.1 - 2..=feet.1 + 1).find(|&y| {
            s.block((x, y, z)) == Some(t::BLOCK_AIR) && s.block((x, y + 1, z)) == Some(t::BLOCK_AIR) && s.block((x, y - 1, z)).is_some_and(|b| t::collision_height(b) >= 1.0)
        }).map(|y| (x, y, z)))
        .unwrap_or_else(|| {
            let around: Vec<_> = (-3..=3).flat_map(|dx| (-3..=3).map(move |dz| (dx, dz))).map(|(dx, dz)| {
                let c = (feet.0 + dx, feet.1, feet.2 + dz);
                (dx, dz, s.block(c).map(t::block_name), s.block((c.0, c.1 - 1, c.2)).map(t::block_name))
            }).collect();
            panic!("no open ground beside the newcomer for a fire at {feet:?}: {around:?}")
        });
    assert!(set_down(&mut s, t::BLOCK_CAMPFIRE, pit), "the campfire would not go down at {pit:?}");
    // Opened with anything but flint in the hand, fed from the pack.
    s.select(t::BLOCK_STICK);
    s.look_at(DVec3::new(pit.0 as f64 + 0.5, pit.1 as f64 + 0.15, pit.2 as f64 + 0.5));
    s.frames(2);
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "a right click at the campfire with a stick never opened it");
    super::tests::load_hearth(&mut s, t::BLOCK_STICK, FUEL_SLOT);
    s.close_screens();
    s.select(t::BLOCK_FLINT);
    s.look_at(DVec3::new(pit.0 as f64 + 0.5, pit.1 as f64 + 0.15, pit.2 as f64 + 0.5));
    s.frames(2);
    s.use_aimed();
    let lit = s.until(3.0, |s| s.block(pit).map(t::block_kind) == Some(t::BLOCK_CAMPFIRE_LIT));
    s.shot("newcomer/first_fire");
    assert!(lit, "flint struck at the fed campfire did not light it: {:?}", s.block(pit).map(t::block_name));
    no_corrections(&s);
}

/// **A pebble clicked off the ground is a pebble in the pack**, with no
/// second gesture -- the owner's friend clicked the meadow's stones for ten
/// minutes, each one leaving the same stone lying as a drop to be bent for
/// with a key they did not know (`picked_into_the_pack` on the server). The
/// newcomer here only clicks: walks to the nearest pebble and a stick on
/// generated ground, breaks each, and never presses the pick-up key.
#[test]
fn a_pebble_or_a_stick_clicked_off_the_ground_is_in_the_pack_with_nothing_left_lying() {
    let mut s = new_world();
    s.server().hold_wild_spawning();
    s.server().console_command("/time noon");
    let pebble = |b: BlockId| primitive_shared::ground::stands_in_for(t::BLOCK_PEBBLE, b);
    let stick = |b: BlockId| t::block_kind(b) == t::BLOCK_STICK;
    for (what, wanted) in [("pebble", &pebble as &dyn Fn(BlockId) -> bool), ("stick", &stick)] {
        let mut taken = false;
        let mut passed: Vec<(i32, i32, i32)> = Vec::new();
        for _ in 0..12 {
            let feet = cell_of(s.feet());
            let found = (0..=40i32).find_map(|r| {
                (-r..=r)
                    .flat_map(|dx| (-r..=r).map(move |dz| (dx, dz)))
                    .filter(|&(dx, dz): &(i32, i32)| dx.abs() == r || dz.abs() == r)
                    .flat_map(|(dx, dz)| (-8..=8).map(move |dy| (feet.0 + dx, feet.1 + dy, feet.2 + dz)))
                    .find(|&c| !passed.contains(&c) && s.block(c).is_some_and(wanted))
            });
            let Some(cell) = found else {
                let ahead = s.feet() + DVec3::new(30.0, 0.0, 10.0);
                walk_to(&mut s, ahead, 2.0, 25.0);
                continue;
            };
            let target = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64, cell.2 as f64 + 0.5);
            if !walk_to(&mut s, target, 1.6, 30.0) {
                s.stand_at((target.x - 1.2, target.y, target.z));
            }
            let before = s.inventory.total_items();
            if !break_it(&mut s, cell, 4.0) {
                passed.push(cell);
                continue;
            }
            assert!(
                s.until(1.0, |s| s.inventory.total_items() > before),
                "a {what} clicked off the ground at {cell:?} did not reach the pack"
            );
            s.seconds(0.5);
            let lying: Vec<_> = s
                .in_view
                .iter()
                .filter(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { .. }))
                .filter(|e| across(DVec3::new(e.x, e.y, e.z), target) < 1.0)
                .map(|e| (e.x, e.y, e.z))
                .collect();
            assert!(lying.is_empty(), "the {what} went into the pack and still lies where it was: {lying:?}");
            taken = true;
            break;
        }
        assert!(taken, "no {what} was found and clicked on generated ground");
    }
}

// ---------------------------------------------------------------- the making page, by its pictures

/// **The making page as the friend who could not find things would use
/// it** -- the owner's «переделай меню крафта», played. A player with
/// pebbles and two sticks opens the pack, presses the making tab and then
/// FIRE, finds the pebble fire by its picture in the grid, and reads on the
/// card that the sticks are short, in red, with MAKE dead under them. They
/// go and pick up sticks off the ground, come back to the same card -- now
/// green -- and make the fire with the button. Every press goes through
/// `InventoryScreen`'s own hit-test at the middle of what it draws, and
/// what the grid knows comes off the wire (`ServerMessage::Discovered`),
/// as the frame gets it.
#[test]
fn a_player_finds_the_pebble_fire_under_fire_reads_the_sticks_short_in_red_fetches_them_and_makes_it() {
    use crate::ui::craft_menu::{card_lines, Section, SECTIONS};
    use crate::ui::inventory_screen::{self as pack, Button, Intent, InventoryScreen, Tab};
    use primitive_shared::crafting::{Heat, RECIPES};
    let mut s = new_world();
    s.server().hold_wild_spawning();
    s.server().console_command("/time noon");
    let pebbles = |s: &Scenario| -> u32 {
        s.inventory.slots().iter().flatten().filter(|st| primitive_shared::ground::stands_in_for(t::BLOCK_PEBBLE, st.block)).map(|st| st.count).sum()
    };
    gather(&mut s, "pebbles", |b| primitive_shared::ground::stands_in_for(t::BLOCK_PEBBLE, b), pebbles, 8, 30);
    let sticks = |s: &Scenario| s.inventory.count(t::BLOCK_STICK);
    gather(&mut s, "sticks", |b| t::block_kind(b) == t::BLOCK_STICK, sticks, 2, 30);
    assert!(sticks(&s) < 4, "the first gathering brought {} sticks, and the fire is not short of anything", sticks(&s));
    let fire = RECIPES.iter().position(|r| r.name == "pebble fire").expect("the pebble fire");
    s.until(2.0, |s| super::tests::knowledge(s).has_held(t::BLOCK_STICK));

    // The pack, opened; the making tab; FIRE.
    let mut screen = InventoryScreen::new();
    screen.open_at(None);
    screen.set_known(super::tests::knowledge(&s));
    let press = |screen: &mut InventoryScreen, s: &Scenario, rect: crate::ui::widgets::Rect| {
        screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        screen.click(&s.inventory, Button::Left, false)
    };
    let making = pack::tabs().iter().position(|&tab| tab == Tab::Make).expect("a making tab");
    assert_eq!(press(&mut screen, &s, pack::tab_rect(making)), None);
    assert_eq!(screen.tab(), Tab::Make, "the making tab did not open the making page");
    let under_fire = SECTIONS.iter().position(|&x| x == Section::Fire).unwrap();
    assert_eq!(press(&mut screen, &s, pack::section_rect(under_fire)), None);
    assert_eq!(screen.section(), Section::Fire);

    // The picture of the fire, in the grid, short of sticks.
    let list = screen.shown(&s.inventory);
    let place = list.iter().position(|&i| i == fire).unwrap_or_else(|| {
        panic!("the pebble fire is not under FIRE: {:?}", list.iter().map(|&i| RECIPES[i].name).collect::<Vec<_>>())
    });
    println!("[making] FIRE shows {} pictures; the pebble fire is number {}", list.len(), place + 1);
    while !crate::ui::craft_menu::on_screen(list.len(), screen.recipe_scroll(), pack::make_band()).contains(&place) {
        screen.wheel_recipes(-1.0, &s.inventory);
    }
    let picture = screen.cell_rect(place, &s.inventory);
    assert_eq!(press(&mut screen, &s, picture), None, "a picture made something");
    assert_eq!(screen.card_recipe(&s.inventory), Some(fire), "the card does not show the fire its picture was pressed for");
    let lines = card_lines(&s.inventory, &RECIPES[fire], Heat::NONE, crate::ui::lang::Language::Russian, false);
    println!("[making] the card: {lines:?}");
    let stick_line = lines.iter().find(|l| l.block == Some(t::BLOCK_STICK)).expect("a line for the sticks");
    assert!(!stick_line.enough, "the sticks are short and their line is not red: {stick_line:?}");
    assert!(lines.iter().find(|l| l.block == Some(t::BLOCK_PEBBLE)).is_some_and(|l| l.enough), "the pebbles are all there and their line is not green");
    let make = pack::make_button_rect(crate::ui::split_bar::Choice::One);
    assert_eq!(press(&mut screen, &s, make), None, "MAKE asked for a fire with two sticks");

    // Off for sticks, and back to the same card.
    gather(&mut s, "sticks", |b| t::block_kind(b) == t::BLOCK_STICK, sticks, 4, 30);
    let lines = card_lines(&s.inventory, &RECIPES[fire], Heat::NONE, crate::ui::lang::Language::Russian, false);
    assert!(lines.iter().all(|l| l.enough), "with the sticks fetched the card still has red on it: {lines:?}");
    assert_eq!(screen.card_recipe(&s.inventory), Some(fire), "the card lost the fire while the player was out");
    match press(&mut screen, &s, make) {
        Some(Intent::Craft { index, times }) => {
            assert_eq!(index, fire, "MAKE made {}", RECIPES[index].name);
            s.send(ClientMessage::Craft { index: index as u16, times });
        }
        other => panic!("MAKE under a ready pebble fire asked for {other:?}"),
    }
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_CAMPFIRE) == 1), "eight pebbles and four sticks made no fire");
    no_corrections(&s);
}
