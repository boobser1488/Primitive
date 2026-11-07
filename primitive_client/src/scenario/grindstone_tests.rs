//! The grindstone, played: put down, its trough filled from a jug of river
//! water, and a blunt bronze axe held to it while the use button is held
//! until the edge is back -- the wheel spinning up, sparks flying, and
//! slowing to a stop when the button is let go. And the failure: a steeled
//! iron axe ground on the dry stone, which comes off sharp and soft.
//!
//! Through the real client and the real server: the placement, the click
//! and the held button are the game's own, the turns are counted against
//! the mortar's floor and told in its message (`ServerMessage::Pounded`),
//! the wheel's spin is eased on the client (`logic::mortar`), and the edge
//! and the temper are the server's (`grindstone::turn`).
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::grindstone_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::grindstone::{self, BLOCK_GRINDSTONE, TROUGH_FULL};
use primitive_shared::tools::{blunt_step, is_hardened, steeled, with_edge, BLUNTEST};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

fn photograph(s: &mut Scenario, cell: (i32, i32, i32), name: &str) {
    let at = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.5, cell.2 as f64 + 0.5);
    let from = at + DVec3::new(-1.0, 0.75, -1.05);
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

fn aim_at(s: &mut Scenario, cell: (i32, i32, i32)) -> bool {
    [0.6f64, 0.4, 0.8, 0.25].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    })
}

/// The tool in the hand, as the client's pack has it.
fn in_hand(s: &Scenario) -> t::BlockId {
    s.inventory.block_in(s.input.hotbar_slot).expect("nothing in the hand")
}

/// A grindstone put down by the ordinary click, standing north of the
/// player so its crank and its north face -- where the edge goes -- face
/// them.
fn a_grindstone(s: &mut Scenario) -> (i32, i32, i32) {
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let stone = (x0 + 3, GROUND + 1, z + 1);
    s.stand_at(feet_on(stone.0, stone.2 - 2));
    s.seconds(0.5);
    s.give(BLOCK_GRINDSTONE, 1);
    s.select(BLOCK_GRINDSTONE);
    s.look_at_face((stone.0, stone.1 - 1, stone.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(stone).is_some_and(grindstone::is_grindstone)), "the grindstone was not put down");
    stone
}

/// Holds the use button at the stone until `done` or `seconds` run out;
/// answers whether it came, and the fastest the wheel was seen to turn.
fn grind_until(s: &mut Scenario, stone: (i32, i32, i32), seconds: f32, done: impl Fn(&Scenario) -> bool) -> (bool, f32) {
    assert!(aim_at(s, stone));
    s.press_use(true);
    let mut fastest = 0.0f32;
    let mut came = false;
    for _ in 0..(seconds / FRAME) as usize {
        s.frame();
        fastest = fastest.max(s.chunks.mortars.spin_speed(stone));
        if done(s) {
            came = true;
            break;
        }
    }
    s.press_use(false);
    (came, fastest)
}

#[test]
fn a_blunt_bronze_axe_is_ground_sharp_at_a_wet_stone_and_the_wheel_runs_down_smoothly_after() {
    let mut s = Scenario::new();
    let stone = a_grindstone(&mut s);
    photograph(&mut s, stone, "grindstone/dry");

    // **The trough filled** from a jug of the river.
    s.give(t::BLOCK_JUG_WATER, 1);
    s.select(t::BLOCK_JUG_WATER);
    assert!(aim_at(&mut s, stone));
    s.use_aimed();
    assert!(
        s.until(2.0, |s| s.block(stone).map(grindstone::water) == Some(TROUGH_FULL)),
        "the jug did not fill the trough: {:?}",
        s.block(stone)
    );
    photograph(&mut s, stone, "grindstone/wet");

    // **Ground**: a blunt axe in the hand, the use button held at the stone.
    s.give(with_edge(t::BLOCK_BRONZE_AXE, BLUNTEST), 1);
    s.select(t::BLOCK_BRONZE_AXE);
    assert_eq!(blunt_step(in_hand(&s)), BLUNTEST);
    let mut spinning_shot = false;
    assert!(aim_at(&mut s, stone));
    s.press_use(true);
    let mut fastest = 0.0f32;
    for _ in 0..(20.0 / FRAME) as usize {
        s.frame();
        let speed = s.chunks.mortars.spin_speed(stone);
        fastest = fastest.max(speed);
        if !spinning_shot && speed > 0.8 / grindstone::TURN_SECONDS {
            photograph(&mut s, stone, "grindstone/spinning");
            spinning_shot = true;
        }
        if blunt_step(in_hand(&s)) == 0 {
            break;
        }
    }
    s.press_use(false);
    assert_eq!(blunt_step(in_hand(&s)), 0, "twenty seconds at the stone left the axe at step {}", blunt_step(in_hand(&s)));
    assert!(fastest > 0.8 / grindstone::TURN_SECONDS, "the wheel never came up to the crank's speed: {fastest}");
    assert!(s.specks_thrown() > 0, "no sparks flew");
    assert!(s.sounds().contains(&crate::audio::Sfx::WorkWheel), "no scrape of the wheel");
    assert!(s.block(stone).map(grindstone::water).is_some_and(|w| w < TROUGH_FULL), "the stone drank nothing");

    // **Let go, it runs down**: slower every frame, and never a jump. After
    // the turn already on its way: a stroke the server counted the frame
    // the button came up is drawn whole, as the pestle's last is.
    s.seconds(2.0 * grindstone::TURN_SECONDS);
    let mut last = s.chunks.mortars.spin_speed(stone);
    let mut last_angle = s.chunks.mortars.spin_at(stone);
    for _ in 0..(3.0 / FRAME) as usize {
        s.frame();
        let speed = s.chunks.mortars.spin_speed(stone);
        assert!(speed <= last + 1e-4, "the wheel sped up with nobody on the crank");
        let angle = s.chunks.mortars.spin_at(stone);
        let step = (angle - last_angle).rem_euclid(std::f32::consts::TAU);
        assert!(step < 0.5, "the wheel jumped {step} radians in a frame");
        last = speed;
        last_angle = angle;
    }
    assert_eq!(s.chunks.mortars.spin_speed(stone), 0.0, "the wheel was still turning three seconds after the crank was let go");
    assert!(!s.chunks.mortars.moving());
    no_corrections(&s);
}

#[test]
fn a_steeled_axe_ground_on_the_dry_stone_comes_off_sharp_and_soft() {
    let mut s = Scenario::new();
    let stone = a_grindstone(&mut s);
    let blunt_steel = with_edge(steeled(t::BLOCK_IRON_AXE), BLUNTEST);
    s.give(blunt_steel, 1);
    s.select(t::BLOCK_IRON_AXE);
    assert!(is_hardened(in_hand(&s)));
    let (sharp, _) = grind_until(&mut s, stone, 20.0, |s| blunt_step(in_hand(s)) == 0);
    assert!(sharp, "the dry stone never brought the edge back");
    assert!(!is_hardened(in_hand(&s)), "the dry stone left the steel hard");
    assert!(
        s.heard.iter().any(|m| matches!(m, ServerMessage::Notice { what } if *what == primitive_shared::notice::Notice::GrindstoneTemperLost)),
        "the lost temper was never said"
    );
    photograph(&mut s, stone, "grindstone/dry_after");
    no_corrections(&s);
}
