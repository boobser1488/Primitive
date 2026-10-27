use super::tests::*;
use super::*;

#[test]
fn you_do_not_walk_on_water() {
    // Regression: water used to be collidable, so the surface of a
    // lake behaved like a solid floor.
    let chunks = lake_world();
    let mut player = Player::new((Vec3::new(8.0, 25.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..120 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        player.position.y < 20.0,
        "player stayed on the surface at y={}",
        player.position.y
    );
    assert!(player.in_water, "should be in the water by now");
}

#[test]
fn you_sink_slowly_rather_than_falling() {
    let chunks = lake_world();
    let mut swimmer = Player::new((Vec3::new(8.0, 18.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut faller = Player::new((Vec3::new(8.0, 18.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let air = floor_world();

    for _ in 0..30 {
        swimmer.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        faller.update(&air, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        swimmer.position.y > faller.position.y,
        "sinking ({}) should be slower than falling ({})",
        swimmer.position.y,
        faller.position.y
    );
    // **The property, rather than the constant that used to
    // enforce it.** There is no cap on sinking any more -- see the
    // note where `WATER_SINK_SPEED` was -- so what is checked is
    // what the cap was there for: water is not air, and a body in
    // it is going nowhere near as fast.
    assert!(
        swimmer.velocity.y.abs() < faller.velocity.y.abs() * 0.5,
        "sinking at {} against falling at {}",
        swimmer.velocity.y,
        faller.velocity.y
    );
}

/// Runs a player for `seconds` with the given input.
fn run(
    chunks: &ChunkManager,
    player: &mut Player,
    wish: Vec3,
    look: Vec3,
    jump: bool,
    seconds: f32,
) {
    for _ in 0..(seconds * 60.0) as usize {
        player.update(chunks, &[], wish, look, false, jump, false, 1.0 / 60.0);
    }
}

#[test]
fn a_swimmer_left_alone_floats_with_their_head_out() {
    // **The one that matters.** Doing nothing used to sink you until
    // you drowned, so staying alive in a lake meant holding jump for
    // as long as you were in it.
    let chunks = lake_world(); // water to the top of y = 19
    let surface = 19.0 + primitive_shared::fluid::surface_height(
        primitive_shared::types::BLOCK_WATER,
    );

    // From well under, and from a fall in: both end up at the same
    // place, because it is an equilibrium and not a starting state.
    for start in [12.0f32, 25.0] {
        let mut player = Player::new((Vec3::new(8.0, start, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        run(&chunks, &mut player, Vec3::ZERO, Vec3::X, false, 15.0);

        let submersion = surface - player.position.y as f32;
        assert!(
            (submersion - FLOAT_SUBMERSION).abs() < 0.15,
            "from {start} it settled {submersion} deep, not {FLOAT_SUBMERSION}"
        );
        assert!(!player.submerged, "a floating player must be able to breathe");
        assert!(player.swimming, "...while still being in the water");
    }
}

#[test]
fn a_shallow_puddle_is_walked_through_rather_than_swum_in() {
    // Regression, and the reason `submersion` is a number rather
    // than three yes-or-nos: a cell of water can hold an eighth now,
    // and an eighth-deep film used to put the player into swimming
    // mode -- a third of their speed, no friction underfoot, and the
    // jump key swimming them upward out of the puddle.
    use primitive_shared::types::{with_layers, BLOCK_WATER};
    let ankle_deep = floor_with(8, 8, with_layers(BLOCK_WATER, 1));
    let mut player = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    player.refresh_fluid_state_here(&ankle_deep);

    assert!(player.in_water, "the feet are in it");
    assert!(!player.swimming, "an eighth of a block is not something to swim in");

    // ...and it is still walking: on the ground, and a jump is a
    // jump rather than a stroke.
    run(&ankle_deep, &mut player, Vec3::ZERO, Vec3::X, false, 0.5);
    assert!(player.grounded, "a wading player stands on the bottom");
    player.update(&ankle_deep, &[], Vec3::ZERO, Vec3::X, true, true, false, 1.0 / 60.0);
    assert!(player.jumped, "the jump key must still jump in a puddle");
}

#[test]
fn one_cell_of_water_is_a_ford_and_two_is_a_lake() {
    // **The boundary the whole wading regime turns on, and it is
    // two centimetres wide.** A player standing on the floor of a
    // cell of water is `1.0 - fluid::SURFACE_DROP` = 0.88 deep in
    // it, whatever the simulation thinks that cell's depth is --
    // every cell of water is drawn and collided at one height, on
    // purpose (see `fluid::surface_height`). `SWIM_DEPTH` is 0.90.
    //
    // So six hundredths of a block of clearance is all that keeps a
    // stream from being something you have to swim across. The
    // arithmetic of that is asserted where the constant is, at
    // compile time (see the `const _` under `SWIM_DEPTH`); what is
    // here is the same statement made through the collider, against
    // a floor of real water rather than against three numbers.
    use primitive_shared::types::BLOCK_WATER;
    let one_deep = flooded_floor(1);
    let mut wader = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run(&one_deep, &mut wader, Vec3::ZERO, Vec3::X, false, 0.5);
    assert!(wader.in_water && !wader.swimming, "one block of water is a ford");
    assert!(wader.grounded, "a wading player stands on the bottom");

    let two_deep = flooded_floor(2);
    let mut swimmer = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    swimmer.refresh_fluid_state_here(&two_deep);
    assert!(swimmer.swimming, "two blocks of water is a lake");

    // The depth in the cell is not what decides it, and must not
    // start being: the thin end of a spill is a ford exactly like
    // the full cell beside it, because that is how both are drawn.
    for layers in 1..=primitive_shared::fluid::SOURCE_DEPTH {
        let chunks = floor_with(8, 8, primitive_shared::types::with_layers(BLOCK_WATER, layers));
        let mut player = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        player.refresh_fluid_state_here(&chunks);
        assert!(
            !player.swimming,
            "a cell {layers} eighths deep read as somewhere to swim"
        );
    }
}

/// The stone floor of `floor_world` with `cells` of water standing
/// on it, everywhere a walker can reach.
fn flooded_floor(cells: usize) -> ChunkManager {
    use primitive_shared::types::{ChunkPos, BLOCK_WATER};
    let mut chunks = floor_world();
    for cx in -1..=1 {
        for cz in -1..=1 {
            let mut chunk = chunks.get(ChunkPos::new(cx, cz)).unwrap().clone();
            for x in 0..16 {
                for z in 0..16 {
                    for y in 10..10 + cells {
                        chunk.set(x, y, z, BLOCK_WATER);
                    }
                }
            }
            chunks.insert(chunk);
        }
    }
    chunks
}

#[test]
fn a_diver_is_lifted_the_same_however_far_into_a_cell_their_feet_are() {
    // **The client's copy of the twelve per cent at the top of a
    // submerged cell**, which the server's drowning check and the
    // anti-cheat had already closed and this had not. A full cell of
    // water stops `SURFACE_DROP` short of its ceiling, but that drop
    // belongs to the cell where the *air* starts -- so a cell with
    // more water above it is wet to the top of itself, which is what
    // `fluid::surface_height_with_above` says.
    //
    // Asking `surface_height` instead put the surface an eighth of a
    // block low, and because the answer is capped at the player's own
    // height the error showed up only sometimes: submersion swung
    // between 1.68 and 1.80 with nothing but where in a cell the
    // feet happened to be. Buoyancy is a spring in that number (see
    // `BUOYANCY`), so a diver's lift pulsed between 2.4 and 4.0
    // blocks a second squared once every block they rose, and the
    // drag pulsed with it. What is left of the margin matters too:
    // 1.68 is only six hundredths clear of `EYE_HEIGHT`, so the
    // underwater fog and the muffled sound were that far from
    // flickering on and off a metre under the surface.
    let chunks = lake_world(); // water fills y = 10..=19
    for step in 0..40 {
        let feet = 13.0 + step as f32 / 40.0;
        let mut player = Player::new((Vec3::new(8.5, feet, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        player.refresh_fluid_state_here(&chunks);
        assert_eq!(
            player.submersion, PLAYER_HEIGHT,
            "a player at {feet}, three blocks under the surface, read as \
             {} submerged out of {PLAYER_HEIGHT}",
            player.submersion,
        );
        assert!(player.submerged, "...and could see out of the water at {feet}");
    }
}

#[test]
fn wading_is_slower_than_walking_and_faster_than_swimming() {
    // The three regimes in one line, and the order is the whole
    // point: crossing a ford must not be either as quick as the path
    // beside it or as slow as the lake beyond it.
    use primitive_shared::types::{with_layers, BLOCK_WATER};
    let distance = |chunks: &ChunkManager, start: f32| {
        let mut player = Player::new((Vec3::new(2.0, start, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        run(chunks, &mut player, Vec3::X, Vec3::X, false, 1.5);
        player.position.x - 2.0
    };

    let dry = distance(&floor_world(), 10.0);
    // Knee deep, everywhere the player might walk.
    let mut ford = floor_world();
    let mut chunk = ford.get(primitive_shared::types::ChunkPos::new(0, 0)).unwrap().clone();
    for x in 0..16 {
        for z in 0..16 {
            chunk.set(x, 10, z, with_layers(BLOCK_WATER, 5));
        }
    }
    ford.insert(chunk);
    let waded = distance(&ford, 10.0);
    let swum = distance(&lake_world(), 15.0);

    assert!(waded < dry, "wading ({waded}) was as quick as walking ({dry})");
    assert!(waded > swum, "wading ({waded}) was as slow as swimming ({swum})");
}

#[test]
fn a_stroke_carries_you_on_after_you_stop_pressing() {
    // Water has inertia. Velocity used to be *assigned* from the
    // input, so a swimmer reached full speed and stopped dead inside
    // one frame -- the exact thing ground movement was rewritten to
    // stop doing, in the one place where it is least believable.
    let chunks = lake_world();
    let mut player = Player::new((Vec3::new(2.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run(&chunks, &mut player, Vec3::X, Vec3::X, false, 2.0);
    let cruising = player.velocity.x;
    assert!(cruising > 0.5, "never got going: {cruising}");

    player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    assert!(player.velocity.x < cruising, "the water did not slow them");
    assert!(player.velocity.x > 0.0, "stopped dead in a single frame");

    // **The glide, which is the property this model was rewritten
    // for.** A second after letting go a swimmer is still moving at
    // a quarter of a block a second or better. Under the old
    // exponential law -- ninety-eight per cent gone every second --
    // they were down to four hundredths by now, which is a dead
    // stop dressed up as drag.
    run(&chunks, &mut player, Vec3::ZERO, Vec3::X, false, 1.0);
    assert!(
        player.velocity.x > 0.25,
        "the coast lasted no time at all: {}",
        player.velocity.x
    );

    // ...and it does end. A quadratic law on its own decays as
    // `1/t` and never actually stops, which is why there is a
    // linear term beside it -- see `WATER_LINEAR_SIDEWAYS`.
    run(&chunks, &mut player, Vec3::ZERO, Vec3::X, false, 4.0);
    assert!(
        player.velocity.x.abs() < 0.05,
        "never came to rest: {}",
        player.velocity.x
    );
}

/// **How deep you go is how fast you arrived.** Under the old model
/// entry was one multiply -- `velocity.y *= 0.25` on the frame the
/// water was touched -- so stepping off a kerb and falling fifty
/// blocks put you at the same depth. That is a number, not a splash.
///
/// A v-squared law gives this for nothing: the speed decays as
/// `e^(-k x)`, so the distance travelled scales with the log of the
/// entry speed. It is not much deeper for a much longer fall, which
/// is also what water does.
#[test]
fn falling_further_puts_you_deeper() {
    let chunks = lake_world();
    // The surface is at 20; drop from well above it so the fall has
    // somewhere to build up.
    let depth_after = |from: f32| {
        let mut player = Player::new((Vec3::new(8.0, from, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        let mut deepest = from;
        for _ in 0..240 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 120.0);
            deepest = deepest.min(player.position.y as f32);
        }
        20.0 - deepest
    };

    let stepped = depth_after(21.0);
    let dropped = depth_after(40.0);
    assert!(
        dropped > stepped + 0.4,
        "a fifty-block fall ({dropped:.2}) went no deeper than a step ({stepped:.2})"
    );
    // ...and it is still a lake rather than a hole: the bed is at
    // 10, and nothing may reach it by falling.
    assert!(dropped < 9.0, "a fall carried through {dropped:.2} blocks of water");
}

/// Drag is in proportion to how much of the body is in the water, so
/// walking out of a lake is continuous rather than a cliff at the
/// waist.
#[test]
fn half_a_body_in_the_water_gets_half_the_water() {
    let resistance = |submersion: f32| {
        let mut player = Player::new((Vec3::new(8.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        player.submersion = submersion;
        player.velocity = Vec3::new(3.0, 0.0, 0.0);
        player.apply_water_drag(1.0 / 60.0);
        3.0 - player.velocity.x
    };
    let deep = resistance(PLAYER_HEIGHT);
    let half = resistance(PLAYER_HEIGHT * 0.5);
    assert!(deep > 0.0, "fully under the water and nothing slowed it");
    assert!(
        (half / deep - 0.5).abs() < 0.02,
        "half a body took {:.0}% of the drag rather than half",
        half / deep * 100.0
    );
}

#[test]
fn looking_down_and_swimming_forward_is_how_you_dive() {
    // There is no crouch key, so this is the only way down there is
    // -- and without it buoyancy would make the bottom of a lake
    // unreachable.
    let chunks = lake_world();
    let steep = Vec3::new(0.17, -0.985, 0.0).normalize();
    let mut diver = Player::new((Vec3::new(8.0, 18.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut floater = Player::new((Vec3::new(8.0, 18.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);

    run(&chunks, &mut diver, Vec3::X, steep, false, 3.0);
    run(&chunks, &mut floater, Vec3::ZERO, Vec3::X, false, 3.0);

    assert!(
        diver.position.y < floater.position.y - 3.0,
        "diving ({}) went nowhere against floating ({})",
        diver.position.y,
        floater.position.y
    );
    assert!(diver.position.y > 10.0, "dived through the lake bed");

    // ...and strafing is level however steeply you look, or every
    // sideways stroke would be a dive.
    let mut strafer = Player::new((Vec3::new(8.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let before = strafer.position.y;
    run(&chunks, &mut strafer, Vec3::Z, steep, false, 1.0);
    assert!(
        strafer.position.y > before - 0.5,
        "a strafe dived: {} to {}",
        before,
        strafer.position.y
    );
}

#[test]
fn swimming_into_a_bank_climbs_out_of_the_water() {
    // A swimmer is never grounded, so the step-up that walks a
    // player over a kerb never fires for them: the bank of a river
    // was a wall, and the only way out was to hold jump until you
    // cleared the top and then swim forward.
    //
    // A lake with a solid shelf standing in it at x >= 10, whose top
    // is above the water.
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_STONE};
    let mut chunks = lake_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for x in 10..16 {
        for z in 0..16 {
            for y in 0..=20 {
                chunk.set(x, y, z, BLOCK_STONE);
            }
        }
    }
    let _ = Chunk::index(0, 0, 0);
    chunks.insert(chunk);

    let mut player = Player::new((Vec3::new(8.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let start = player.position.y;
    run(&chunks, &mut player, Vec3::X, Vec3::X, false, 6.0);

    assert!(
        player.position.y > start + 1.0,
        "swimming into the bank did not climb it: {} to {}",
        start,
        player.position.y
    );
    // ...and the climb stops at the surface rather than walking up
    // the cliff into the sky.
    assert!(
        player.position.y < 22.0,
        "climbed straight out of the world: {}",
        player.position.y
    );
}

/// A lake with a shore standing in it at x >= 10, whose top is
/// `top`, and the nine chunks a walker needs.
fn lake_with_a_shore(top: usize) -> ChunkManager {
    use primitive_shared::types::{ChunkPos, BLOCK_STONE};
    let mut chunks = lake_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for x in 10..16 {
        for z in 0..16 {
            for y in 0..top {
                chunk.set(x, y, z, BLOCK_STONE);
            }
        }
    }
    chunks.insert(chunk);
    chunks
}

#[test]
fn a_swimmer_can_get_out_of_the_water_onto_a_shore() {
    // **"В воде невозможно прыгать."** Everything that lifts a
    // player out of water -- the jump stroke and the ledge climb --
    // used to be gated on `swimming`, which is false the moment the
    // water is no longer waist deep. So the climb carried the
    // swimmer to their waist and stopped, `grounded` was false
    // because the bank is beside them rather than under them, and
    // the step-up that walks a player over a kerb needs ground to
    // have been standing on. Measured against a shore at the
    // waterline: ten seconds of swimming into it left the player at
    // y=19.14 with the water surface at 19.88, bobbing there for as
    // long as anybody cared to watch, and the jump key did nothing
    // about it.
    //
    // The shore's top is the waterline, which is what a shore is.
    // A cliff standing a metre out of the lake is not climbable from
    // the water and is not meant to be -- see `LEDGE_CLIMB_SPEED`.
    let chunks = lake_with_a_shore(20);
    let mut player = Player::new((Vec3::new(8.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut escaped = false;
    for _ in 0..600 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, true, true, false, 1.0 / 60.0);
        escaped |= player.grounded && !player.in_water;
    }
    assert!(
        escaped,
        "never got out of the water: ended at {:?}, grounded {}, in water {}",
        player.position, player.grounded, player.in_water
    );
}

#[test]
fn the_jump_key_still_lifts_you_when_the_water_is_below_your_waist() {
    // The other half of the same gate, without a bank in it. A
    // player surfacing is off the ground, in the water, and *not*
    // swimming -- the band between `SWIM_DEPTH` and the surface --
    // and in that band the jump key used to fall through to the
    // airborne branch, which reads neither jump flag. Half out of a
    // lake with nothing to push off, holding jump did nothing at
    // all.
    let chunks = lake_world();
    // Feet a little under the surface (19.88): shallower than
    // `SWIM_DEPTH`, so this is the band and not swimming.
    let start = Vec3::new(8.0, 19.4, 8.0);
    //
    // Ten frames and no more. The player is sinking the whole time,
    // and left alone they are back below `SWIM_DEPTH` inside a third
    // of a second -- at which point the old gate opens again and the
    // test stops being about the band at all. The assertion at the
    // end is what says it never left it.
    let lift = |jump: bool| {
        let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
        player.refresh_fluid_state_here(&chunks);
        assert!(player.in_water, "the fixture is dry");
        assert!(!player.swimming, "the fixture is deep enough to swim in");
        for _ in 0..10 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, jump, jump, false, 1.0 / 60.0);
        }
        assert!(!player.swimming, "sank out of the band being tested");
        player.position.y
    };
    let held = lift(true);
    let idle = lift(false);
    assert!(
        held > idle + 0.05,
        "holding jump at the waterline changed nothing: {held} against {idle}"
    );
}

#[test]
fn a_swimmer_never_looks_like_a_runner_to_the_view_bob() {
    // `lib.rs` bills a sprint -- and bobs the view to it -- on
    // "sprinting and grounded and not swimming and actually
    // moving". The two flags in the middle come from here, so a
    // change to what counts as ground or as swimming can switch the
    // run bob on in a lake without anything in `lib.rs` changing.
    // Nothing would fail; the camera would just start lurching
    // underwater.
    let chunks = lake_world();
    let mut player = Player::new((Vec3::new(2.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..600 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, true, true, true, 1.0 / 60.0);
        assert!(
            !(player.grounded && !player.swimming && player.horizontal_speed() > 0.5),
            "a swimmer read as a runner at {:?}: grounded {}, swimming {}, speed {}",
            player.position,
            player.grounded,
            player.swimming,
            player.horizontal_speed()
        );
    }
}

#[test]
fn holding_jump_swims_upward() {
    let chunks = lake_world();
    let mut player = Player::new((Vec3::new(8.0, 12.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let start = player.position.y;
    for _ in 0..60 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, true, true, false, 1.0 / 60.0);
    }
    assert!(
        player.position.y > start + 1.0,
        "should have risen, went from {start} to {}",
        player.position.y
    );
}

#[test]
fn swimming_up_does_not_launch_you_out_of_the_lake() {
    // Set-don't-add: holding jump rises steadily instead of
    // accelerating into orbit.
    let chunks = lake_world();
    let mut player = Player::new((Vec3::new(8.0, 12.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..60 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, true, true, false, 1.0 / 60.0);
        assert!(
            player.velocity.y <= SWIM_UP_SPEED + 0.01,
            "swim speed ran away: {}",
            player.velocity.y
        );
    }
}

/// Stone to y = 9, `depth` cells of water over it, and -- when `bank` is
/// given -- stone at x >= 10 up to that height (exclusive).
fn water_with_a_bank(depth: usize, bank: Option<usize>) -> ChunkManager {
    use primitive_shared::types::{ChunkPos, BLOCK_AIR, BLOCK_STONE, BLOCK_WATER};
    let mut chunks = world_of(|y| {
        if y < 10 {
            BLOCK_STONE
        } else if y < 10 + depth {
            BLOCK_WATER
        } else {
            BLOCK_AIR
        }
    });
    if let Some(top) = bank {
        let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
        for x in 10..16 {
            for z in 0..16 {
                for y in 0..top {
                    chunk.set(x, y, z, BLOCK_STONE);
                }
            }
        }
        chunks.insert(chunk);
    }
    chunks
}

/// The highest the feet get after one press of jump from standing
/// still at `start`, the key held for a third of a second as a person
/// holds it.
fn apex_of_a_jump(chunks: &ChunkManager, player: &mut Player) -> f64 {
    for _ in 0..60 {
        player.update(chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    let floor = player.position.y;
    let mut highest = floor;
    for frame in 0..90 {
        let held = frame < 20;
        player.update(chunks, &[], Vec3::ZERO, Vec3::X, frame == 0, held, false, 1.0 / 60.0);
        highest = highest.max(player.position.y);
    }
    highest - floor
}

#[test]
fn a_jump_from_the_bottom_of_a_ford_is_a_jump_and_lower_than_one_on_land() {
    // "В воде прыгать нельзя нормально." Measured before the fix: a jump
    // from the floor of one cell of water, key held as a person holds it,
    // rose 0.2 of a block -- the stroke's cap cut the take-off to three
    // blocks a second on the second frame.
    let land = apex_of_a_jump(&floor_world(), &mut Player::new(DVec3::new(8.5, 10.0, 8.5), DEFAULT_MOVE_SPEED));
    let ford = water_with_a_bank(1, None);
    let wet = apex_of_a_jump(&ford, &mut Player::new(DVec3::new(8.5, 10.0, 8.5), DEFAULT_MOVE_SPEED));
    assert!(wet > 1.05, "a jump from the bottom of a ford rose {wet}, which is not out of it");
    assert!(wet < land - 0.1, "a jump in a ford rose {wet} and one on land {land}: the water took nothing");
}

#[test]
fn a_wader_jumps_out_of_a_ford_onto_a_bank_a_block_high() {
    let chunks = water_with_a_bank(1, Some(11));
    // The bank is six cells wide and the ford goes on past it, so what
    // is asked is whether the wader ever stood on it.
    let mut player = Player::new(DVec3::new(8.5, 10.0, 8.5), DEFAULT_MOVE_SPEED);
    let mut stood = false;
    for frame in 0..240 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, frame % 30 == 0, true, false, 1.0 / 60.0);
        stood |= player.grounded && (player.position.y - 11.0).abs() < 0.01;
    }
    assert!(stood, "a wader jumping at a bank a block high never stood on it, and ended at {:?}", player.position);
}

#[test]
fn a_swimmer_jumps_out_onto_a_bank_a_block_over_the_water() {
    // A lake ten deep, its surface at 19.88, and a bank whose top is at 21
    // -- a block over the water's own cell. The ledge climb stops at the
    // surface on purpose, and before the clamber this was a wall: the
    // swimmer bobbed at its foot, holding the keys, for ever.
    let chunks = water_with_a_bank(10, Some(21));
    let mut player = Player::new(DVec3::new(8.0, 15.0, 8.5), DEFAULT_MOVE_SPEED);
    let mut stood = false;
    for _ in 0..600 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, true, true, false, 1.0 / 60.0);
        stood |= player.grounded && !player.in_water && (player.position.y - 21.0).abs() < 0.01;
    }
    assert!(stood, "a swimmer never got out onto the bank, and ended at {:?}", player.position);
}

#[test]
fn a_bank_two_blocks_over_the_water_is_not_jumped_onto_from_the_lake_or_the_ford() {
    // What the clamber hands out is a jump from the surface, and a jump
    // does not reach two blocks -- from a lake, or from a ford, where
    // falling back through the water must not be a second jump.
    for (depth, top) in [(10, 22), (1, 12)] {
        let chunks = water_with_a_bank(depth, Some(top));
        let mut player = Player::new(DVec3::new(8.5, 10.5, 8.5), DEFAULT_MOVE_SPEED);
        let mut highest = 0.0f64;
        for frame in 0..600usize {
            player.update(&chunks, &[], Vec3::X, Vec3::X, frame.is_multiple_of(30) || depth > 1, true, false, 1.0 / 60.0);
            highest = highest.max(player.position.y);
        }
        assert!(highest < top as f64 - 0.3, "{depth} deep: a bank topping at {top} was climbed to {highest}");
    }
}

#[test]
fn a_loaded_swimmer_on_the_bottom_pushes_off_it_in_a_damped_jump() {
    // Two cells of water and a body too heavy to float: it stands on the
    // bed, and the jump key was the stroke alone, a slow crawl up.
    let chunks = water_with_a_bank(2, None);
    let mut player = Player::new(DVec3::new(8.5, 10.0, 8.5), DEFAULT_MOVE_SPEED);
    player.buoyancy = 0.0;
    let rise = apex_of_a_jump(&chunks, &mut player);
    assert!(rise > 0.4, "a push off the bottom of deep water rose {rise}");
    assert!(rise < 1.2, "a push off the bottom of deep water rose {rise}, as far as a jump on land");
}

#[test]
fn water_breaks_a_long_fall() {
    let chunks = lake_world();
    let mut player = Player::new((Vec3::new(8.0, 55.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    // Fall until we're in the water.
    for _ in 0..600 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        if player.in_water {
            break;
        }
    }
    assert!(player.in_water, "never reached the water");
    // A few frames later the speed must be back to swimming pace.
    for _ in 0..10 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    // Arrived at something like thirty blocks a second; a sixth of
    // a second later the water has taken nearly all of it. Stated
    // as a speed rather than against a clamp, because there is no
    // clamp -- the drag is what does this now.
    assert!(
        player.velocity.y > -8.0,
        "fall speed survived the splash: {}",
        player.velocity.y
    );
}

/// **"Быстрые реки": a rapid carries a swimmer off.** In water running
/// faster than anybody swims, a swimmer stroking straight upstream for ten
/// seconds ends up downstream of where they started.
#[test]
fn a_swimmer_in_a_rapid_is_carried_downstream_faster_than_they_can_swim_up() {
    let chunks = lake_world();
    let rapid = 3.2;
    assert!(rapid > primitive_shared::worldgen::RAPID_SPEED);
    let mut swimmer = Player::new((Vec3::new(-8.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    swimmer.current = (rapid, 0.0);
    let start = swimmer.position.x;
    for _ in 0..600 {
        swimmer.update(&chunks, &[], -Vec3::X, -Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(swimmer.swimming, "the test lake is not deep enough to swim in");
    let carried = swimmer.position.x - start;
    assert!(carried > 5.0, "ten seconds swimming against a rapid moved the swimmer {carried} blocks downstream");
}

/// **...and a lazy reach is crossed.** A swimmer striking straight
/// across twenty blocks of river running at half a block a second reaches
/// the far side, carried downstream by less than the river is wide: the
/// calm reach is where a river is swum.
#[test]
fn a_swimmer_crosses_a_calm_reach_and_drifts_less_than_the_river_is_wide() {
    let chunks = lake_world();
    let mut swimmer = Player::new((Vec3::new(-8.0, 15.0, -12.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    swimmer.current = (0.5, 0.0);
    let (x0, z0) = (swimmer.position.x, swimmer.position.z);
    let mut seconds = 0.0;
    while swimmer.position.z < z0 + 20.0 && seconds < 30.0 {
        swimmer.update(&chunks, &[], Vec3::Z, Vec3::Z, false, false, false, 1.0 / 60.0);
        seconds += 1.0 / 60.0;
    }
    assert!(swimmer.position.z >= z0 + 20.0, "thirty seconds did not get a swimmer across twenty blocks of a lazy river");
    let drift = swimmer.position.x - x0;
    assert!((0.5..20.0).contains(&drift), "crossing a lazy river drifted the swimmer {drift} blocks");
}

/// **Water nobody swims in still carries them**: a body left alone in a
/// river goes at the river's speed, not at some fraction of it the drag
/// and the frame rate agreed on.
#[test]
fn a_body_left_alone_in_a_river_goes_at_the_river_s_speed() {
    let chunks = lake_world();
    for dt in [1.0 / 30.0, 1.0 / 144.0] {
        let mut floater = Player::new((Vec3::new(-10.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        floater.current = (0.0, 0.9);
        floater.position.z = -12.0;
        let steps = (8.0 / dt) as usize;
        for _ in 0..steps {
            floater.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, dt);
        }
        assert!(
            (floater.velocity.z - 0.9).abs() < 0.1 && floater.velocity.x.abs() < 0.05,
            "a floater at {dt} s a frame runs at {:?} in a river running at 0.9",
            floater.velocity
        );
    }
}

#[test]
fn swimming_is_slower_than_walking() {
    let chunks = lake_world();
    let air = floor_world();
    let mut swimmer = Player::new((Vec3::new(2.0, 15.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut walker = Player::new((Vec3::new(2.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..30 {
        swimmer.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        walker.update(&air, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        swimmer.position.x < walker.position.x,
        "swimming ({}) should be slower than walking ({})",
        swimmer.position.x,
        walker.position.x
    );
}

#[test]
fn submerged_only_counts_when_the_head_is_under() {
    let chunks = lake_world();
    // Standing on the lake bed with the head well above the surface.
    let mut shallow = Player::new((Vec3::new(8.0, 19.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    shallow.refresh_fluid_state_here(&chunks);
    assert!(shallow.in_water, "feet are in the water");
    assert!(!shallow.submerged, "head is in open air");

    let mut deep = Player::new((Vec3::new(8.0, 12.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    deep.refresh_fluid_state_here(&chunks);
    assert!(deep.submerged, "head should be under water");
}

/// A lake with a shelf standing in it at x >= 10: `block` laid over stone,
/// its top in the cell `cell`.
fn lake_with_a_shelf(cell: usize, block: primitive_shared::types::BlockId) -> ChunkManager {
    use primitive_shared::types::{ChunkPos, BLOCK_STONE};
    let mut chunks = lake_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for x in 10..16 {
        for z in 0..16 {
            for y in 0..cell {
                chunk.set(x, y, z, BLOCK_STONE);
            }
            chunk.set(x, cell, z, block);
        }
    }
    chunks.insert(chunk);
    chunks
}

/// **A swimmer goes over a shelf the water is still deep over.** The lake's
/// surface is at 19.88 and a floating body's feet ride at about 18.4; a
/// slab's top at 18.5 is a metre and more under the water, which a swimmer
/// lying along the surface glides over -- and which the old collider, a man
/// standing in the lake, met with its shins and stopped at.
#[test]
fn a_swimmer_glides_over_a_shelf_the_water_is_deep_over() {
    let chunks = lake_with_a_shelf(18, primitive_shared::types::BLOCK_TILE_SLAB);
    let mut player = Player::new((Vec3::new(8.0, 18.4, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run(&chunks, &mut player, Vec3::ZERO, Vec3::X, false, 2.0);
    assert!(player.lying_along, "a body floating in a lake is not lying along it");
    run(&chunks, &mut player, Vec3::X, Vec3::X, false, 4.0);
    assert!(player.position.x > 13.0, "the swimmer stopped at the shelf, at x={}", player.position.x);
    assert!(player.lying_along, "a swimmer stood up in water a metre and more deep");
}

/// **...and stands up where it is not.** Over a shelf with a ford's depth on
/// it, a swimmer's body comes up onto its feet on the shelf, out of the
/// lying collider, without being thrown anywhere.
#[test]
fn a_swimmer_who_reaches_the_shallows_stands_up_on_the_bed() {
    let chunks = lake_with_a_shelf(18, primitive_shared::types::BLOCK_STONE);
    let mut player = Player::new((Vec3::new(8.0, 18.4, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run(&chunks, &mut player, Vec3::ZERO, Vec3::X, false, 2.0);
    run(&chunks, &mut player, Vec3::X, Vec3::X, false, 4.0);
    assert!(!player.lying_along, "a swimmer lay on in a ford, at x={}", player.position.x);
    assert!(player.position.x > 10.5, "the swimmer never reached the shallows: x={}", player.position.x);
    assert!(
        (player.position.y - 19.0).abs() < 0.05,
        "a swimmer stood up somewhere other than on the shelf: feet at {}",
        player.position.y
    );
}

/// **Under a roof a block over the water, a swimmer swims on**: there is no
/// room to stand, so the body goes on lying along the water rather than
/// being stood up into the roof or stopped at its edge.
#[test]
fn a_swimmer_swims_under_a_low_roof_and_does_not_stand_into_it() {
    use primitive_shared::types::{ChunkPos, BLOCK_STONE};
    let mut chunks = lake_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    // A roof from the top of the water cell up, across x 10..13: the
    // surface is at 19.88, so the roof is an eighth of a block over it.
    for x in 10..13 {
        for z in 0..16 {
            for y in 20..24 {
                chunk.set(x, y, z, BLOCK_STONE);
            }
        }
    }
    chunks.insert(chunk);
    let mut player = Player::new((Vec3::new(8.0, 18.4, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run(&chunks, &mut player, Vec3::ZERO, Vec3::X, false, 2.0);
    // Looking a little down, so the stroke takes the head under the roof.
    let look = Vec3::new(1.0, -0.25, 0.0).normalize();
    run(&chunks, &mut player, Vec3::X, look, false, 5.0);
    assert!(player.position.x > 13.0, "a swimmer could not get under a roof a block over a lake: x={}", player.position.x);
}

/// The lake with a wall of stone across it at x 10..=12, from the bed to
/// over the surface, and one hole through its bottom row: the cell at
/// y = 10, z = 8, a block high.
fn lake_with_a_tunnel() -> ChunkManager {
    use primitive_shared::types::{ChunkPos, BLOCK_STONE};
    let mut chunks = lake_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for x in 10..=12 {
        for z in 0..16 {
            for y in 10..24 {
                if !(y == 10 && z == 8) {
                    chunk.set(x, y, z, BLOCK_STONE);
                }
            }
        }
    }
    chunks.insert(chunk);
    chunks
}

/// **The box a swimmer lies in is the top of the body: 0.6 of it, under the
/// crown.** In the hole a block high a body on its feet is inside the roof
/// wherever its feet are put, and a body lying along the water fits with its
/// feet in the floor -- which is where they are while it is lying
/// (`LYING_ALONG`).
#[test]
fn a_body_on_its_feet_never_fits_a_tunnel_a_block_high_and_one_lying_along_the_water_does() {
    let chunks = lake_with_a_tunnel();
    for tenth in 0..=20 {
        let feet = Vec3::new(11.5, 9.0 + tenth as f32 * 0.1, 8.5);
        assert!(aabb_intersects_solid(&chunks, feet, UPRIGHT), "a standing body fits the tunnel with its feet at {}", feet.y);
    }
    let lying = Vec3::new(11.5, 10.0 - LYING_ALONG + 0.2, 8.5);
    assert!(!aabb_intersects_solid(&chunks, lying, LYING_ALONG), "a lying body does not fit the tunnel with its feet at {}", lying.y);
    assert!((PLAYER_HEIGHT - LYING_ALONG - 0.6).abs() < 1e-6, "the lying body is {} tall", PLAYER_HEIGHT - LYING_ALONG);
    // The eye stays inside what is left of the body: breath, the sky and the
    // underwater view are all read at `EYE_HEIGHT` over the feet.
    const { assert!(EYE_HEIGHT > LYING_ALONG && EYE_HEIGHT < PLAYER_HEIGHT, "the eye is outside the lying body") };
}

/// **...and swims through it**, the eye kept on the hole, lying along the
/// water all the way and stood up by nothing.
///
/// **Looking steeply down at it, a diver's look.** With the eye on a point
/// a block and a half ahead the stroke's downward share met the water's lift
/// with the body's top still a sixth of a block over the hole, and the diver
/// hung at the face of the wall: a body under water is pushed up
/// (`BUOYANCY`), and getting down to a hole is a stroke aimed at it.
#[test]
fn a_swimmer_dives_through_a_tunnel_a_block_high_lying_along_the_water() {
    let chunks = lake_with_a_tunnel();
    let mut player = Player::new((Vec3::new(6.5, 18.4, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run(&chunks, &mut player, Vec3::ZERO, Vec3::X, false, 1.0);
    let mut lying = true;
    for _ in 0..(15.0 * 60.0) as usize {
        let eye = player.eye_position().as_vec3();
        let look = (Vec3::new(eye.x + 0.6, 10.25, 8.5) - eye).normalize();
        player.update(&chunks, &[], Vec3::X, look, false, false, false, 1.0 / 60.0);
        if (10.5..12.5).contains(&player.position.x) {
            lying &= player.lying_along;
        }
        if player.position.x > 13.5 {
            break;
        }
    }
    assert!(player.position.x > 13.5, "the swimmer never got through: at {:?}", player.position);
    assert!(lying, "the swimmer stood up inside the tunnel");
}
