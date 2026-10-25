//! The ground moving and the dry summer, played by two players on one
//! server: a quake both of them feel and a crack both of them see, a slope
//! both of them watch shed pebbles and then slide, and one drought drying
//! both their gardens.
//!
//! **Two players, because the owner will play this with a friend** and
//! every one of these is a thing that happens to the world rather than to a
//! player: if the host saw the hill go and the friend saw it standing, the
//! two of them would be in two worlds. Everything asserted here is what
//! each client was *told* -- its own chunks, its own shaking, its own
//! notices -- and never the server's copy, which is the one copy that
//! cannot disagree with itself.

use super::*;
use primitive_shared::notice::Notice;
use primitive_shared::types as t;
use primitive_shared::upheaval::{Kind, Stage};

/// Has this player been told of a stage of a kind of upheaval?
fn heard(s: &Scenario, kind: Kind, stage: Stage) -> bool {
    s.heard_any(|m| matches!(m, ServerMessage::Upheaval { told } if told.kind == kind && told.stage == stage))
}

fn heard_notice(s: &Scenario, what: Notice) -> bool {
    s.heard_any(|m| matches!(m, ServerMessage::Notice { what: w } if *w == what))
}

/// A cell, and what each of two players has in it.
type Disagreement = ((i32, i32, i32), Option<BlockId>, Option<BlockId>);

/// Every cell of a box, as each of the two players has it, where they
/// differ -- among the cells both have loaded: a chunk one of them has not
/// been sent yet is not a disagreement about the world.
fn disagreements(a: &Scenario, b: &Scenario, low: (i32, i32, i32), high: (i32, i32, i32)) -> Vec<Disagreement> {
    let mut out = Vec::new();
    for x in low.0..=high.0 {
        for y in low.1..=high.1 {
            for z in low.2..=high.2 {
                let (ours, theirs) = (a.block((x, y, z)), b.block((x, y, z)));
                if ours.is_some() && theirs.is_some() && ours != theirs {
                    out.push(((x, y, z), ours, theirs));
                }
            }
        }
    }
    out
}

/// Looks from a point at a point, takes the picture, and looks back.
fn photograph(s: &mut Scenario, from: DVec3, at: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

#[test]
fn two_players_feel_one_quake_and_see_the_same_ground_crack() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 28, z));
    let epicentre = (x0 + 12, z + 10);
    let low = (epicentre.0 - 18, GROUND - 5, epicentre.1 - 18);
    let high = (epicentre.0 + 18, GROUND + 1, epicentre.1 + 18);
    let before: Vec<_> = (low.0..=high.0)
        .flat_map(|x| (low.2..=high.2).map(move |z| (x, GROUND, z)))
        .map(|c| (c, host.server().block_at(c.0, c.1, c.2)))
        .collect();

    host.server().quake_at(epicentre.0, epicentre.1, 1.0);

    // The rumble first, to both -- and no shaking yet.
    assert!(
        host.until_both(&mut friend, 3.0, |h, f| heard(h, Kind::Quake, Stage::Warning) && heard(f, Kind::Quake, Stage::Warning)),
        "the rumble did not reach both players"
    );
    assert!(!heard(&host, Kind::Quake, Stage::Event), "the host was shaken before the rumble had run");

    // ...then the shaking, felt by both, and harder by the nearer.
    let mut peak = (0.0f32, 0.0f32);
    let mut both_shaken = false;
    for _ in 0..(25.0 / FRAME) as usize {
        host.frame();
        friend.frame();
        if heard(&host, Kind::Quake, Stage::Event) && heard(&friend, Kind::Quake, Stage::Event) {
            both_shaken = true;
        }
        peak.0 = peak.0.max(host.tremor());
        peak.1 = peak.1.max(friend.tremor());
        if both_shaken && host.tremor() == 0.0 && friend.tremor() == 0.0 && peak.0 > 0.0 {
            break;
        }
    }
    assert!(both_shaken, "the quake did not reach both players");
    assert!(peak.0 > 0.3, "the host, beside it, barely felt the quake: {}", peak.0);
    assert!(peak.1 > 0.0, "the friend felt nothing of the quake");
    assert!(peak.0 > peak.1, "the nearer player felt it {} and the further {}", peak.0, peak.1);

    // The crack is in both their worlds, cell for cell.
    friend.seconds(1.0);
    host.seconds(1.0);
    let opened: Vec<_> = before
        .iter()
        .filter(|(c, was)| *was != Some(t::BLOCK_AIR) && host.server().block_at(c.0, c.1, c.2) == Some(t::BLOCK_AIR))
        .collect();
    // A crack and not a pit: a strong quake's runs a dozen columns. (The
    // first version stopped at the second, taking its own first column
    // for somebody's edit.)
    assert!(opened.len() >= 6, "a strong quake opened {} cells of crack in the field", opened.len());
    let differ = disagreements(&host, &friend, low, high);
    assert!(differ.is_empty(), "the two players see a different crack: {:?}", &differ[..differ.len().min(6)]);
    for (c, _) in &opened {
        assert_eq!(host.block(*c), Some(t::BLOCK_AIR), "the host does not see the crack at {c:?}");
        assert_eq!(friend.block(*c), Some(t::BLOCK_AIR), "the friend does not see the crack at {c:?}");
    }
    let mid = DVec3::new(f64::from(epicentre.0) + 0.5, f64::from(GROUND) + 0.5, f64::from(epicentre.1) + 0.5);
    photograph(&mut host, mid + DVec3::new(-6.0, 5.0, -6.0), mid, "ground/quake_crack");
}

/// A mound of earth with a steep face: turf on dirt, the crown at
/// `GROUND + 6`, the face falling away east at `x0 + 11`.
fn mound(s: &mut Scenario, x0: i32, z: i32) -> (i32, i32, i32) {
    s.fill((x0 + 4, GROUND + 1, z - 3), (x0 + 11, GROUND + 5, z + 3), t::BLOCK_DIRT);
    s.fill((x0 + 4, GROUND + 6, z - 3), (x0 + 11, GROUND + 6, z + 3), t::BLOCK_GRASS);
    (x0 + 11, GROUND + 6, z)
}

#[test]
fn two_players_watch_the_same_slope_crack_shed_and_slide() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 22, z + 6));
    let edge = mound(&mut host, x0, z);
    assert!(
        host.until_both(&mut friend, 10.0, |h, f| h.block(edge) == Some(t::BLOCK_GRASS) && f.block(edge) == Some(t::BLOCK_GRASS)),
        "the mound never reached both players"
    );
    let mid = DVec3::new(f64::from(edge.0) + 0.5, f64::from(edge.1) - 2.0, f64::from(edge.2) + 0.5);
    let view = mid + DVec3::new(9.0, 6.0, 9.0);
    photograph(&mut host, view, mid, "ground/slope_before");
    // ...and as a player standing on the crown sees the ground the tear
    // will open in: an eye's height over the turf, four blocks back from
    // it. The view above looks along the grass at a sixth of a right angle,
    // and no mark in the ground shows through a meadow knee high at that.
    let torn = (edge.0 - 2, edge.1, edge.2);
    let tear_middle = DVec3::new(f64::from(torn.0) + 0.5, f64::from(torn.1) + 1.0, f64::from(torn.2) + 0.5);
    let on_crown = DVec3::new(f64::from(torn.0) - 3.5, f64::from(torn.1) + 1.0 + 1.62, f64::from(torn.2) - 2.0);
    photograph(&mut host, on_crown, tear_middle, "ground/slope_before_from_the_crown");
    let grown_before = host.blades_over(torn);
    assert!(grown_before > 0, "the crown had no meadow on it to tear");

    // The warning: the sod tears along the back of the crown, both see it,
    // and both are told of the pebbles.
    assert!(host.server().warn_slide(edge, (1, 0)), "the mound's face was not a slope to warn of");
    assert!(
        host.until_both(&mut friend, 5.0, |h, f| {
            h.block(torn) == Some(t::BLOCK_CRACKED_TURF)
                && f.block(torn) == Some(t::BLOCK_CRACKED_TURF)
                && heard(h, Kind::Landslide, Stage::Warning)
                && heard(f, Kind::Landslide, Stage::Warning)
        }),
        "the torn turf and the pebbles did not reach both: host {:?}, friend {:?}",
        host.block(torn),
        friend.block(torn)
    );
    assert!(!heard(&host, Kind::Landslide, Stage::Event), "the slope went before it warned");
    photograph(&mut host, view, mid, "ground/slope_torn");
    photograph(&mut host, on_crown, tear_middle, "ground/slope_torn_from_the_crown");
    crate::engine::meadow::TEARS_AS_BEFORE.with(|b| b.set(true));
    photograph(&mut host, view, mid, "ground/slope_torn_as_before");
    photograph(&mut host, on_crown, tear_middle, "ground/slope_torn_from_the_crown_as_before");
    crate::engine::meadow::TEARS_AS_BEFORE.with(|b| b.set(false));
    // The tear is seen because the meadow is not over it (`meadow::Turf::torn`):
    // the night check's "before" and "torn" differed only in the blades.
    assert_eq!(host.blades_over(torn), 0, "the meadow still grows over the tear ({grown_before} blade corners before it)");

    // ...and the slide: the crown gone and the earth at the foot, the same
    // cells for both.
    host.server().hurry_ground();
    let foot = (edge.0 + 1, GROUND + 1, edge.2);
    assert!(
        host.until_both(&mut friend, 15.0, |h, f| {
            h.block(edge) == Some(t::BLOCK_AIR)
                && f.block(edge) == Some(t::BLOCK_AIR)
                && h.block(foot) == Some(t::BLOCK_DIRT)
                && f.block(foot) == Some(t::BLOCK_DIRT)
        }),
        "the slide did not reach both: crown {:?}/{:?}, foot {:?}/{:?}",
        host.block(edge),
        friend.block(edge),
        host.block(foot),
        friend.block(foot)
    );
    assert!(heard(&host, Kind::Landslide, Stage::Event) && heard(&friend, Kind::Landslide, Stage::Event));
    host.seconds(1.0);
    friend.seconds(1.0);
    let differ = disagreements(&host, &friend, (x0 + 3, GROUND, z - 4), (x0 + 16, GROUND + 8, z + 4));
    assert!(differ.is_empty(), "the two players see a different hillside: {:?}", &differ[..differ.len().min(6)]);
    photograph(&mut host, view, mid, "ground/slope_after");
}

#[test]
fn one_drought_dries_both_gardens_and_spares_the_watered_row() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z - 4));
    friend.stand_at(feet_on(x0 + 20, z + 4));
    // A dry row each, and a row of the friend's with a ditch beside it.
    let hosts: Vec<_> = (0..3).map(|i| (x0 + 2 + i, GROUND + 1, z - 6)).collect();
    let friends: Vec<_> = (0..3).map(|i| (x0 + 22 + i, GROUND + 1, z + 6)).collect();
    // Seven cells from the friend's dry row, which is past the four a ditch
    // waters (`growth::WATER_REACH`).
    let watered: Vec<_> = (0..3).map(|i| (x0 + 22 + i, GROUND + 1, z + 12)).collect();
    let mut cells = Vec::new();
    for &(x, y, cz) in hosts.iter().chain(&friends).chain(&watered) {
        cells.push(((x, y - 1, cz), t::BLOCK_FARMLAND));
        cells.push(((x, y, cz), t::BLOCK_SEEDS));
    }
    for i in 0..3 {
        cells.push(((x0 + 22 + i, GROUND, z + 13), t::BLOCK_WATER));
    }
    host.build(&cells);
    assert!(
        host.until_both(&mut friend, 10.0, |h, f| friends.iter().all(|&c| h.block(c) == Some(t::BLOCK_SEEDS) && f.block(c) == Some(t::BLOCK_SEEDS))),
        "the gardens never reached both players"
    );

    host.server().hold_drought(Some(1.0));
    assert!(
        host.until_both(&mut friend, 5.0, |h, f| heard_notice(h, Notice::DroughtBites) && heard_notice(f, Notice::DroughtBites)),
        "the drought was not told to both players"
    );

    // An afternoon and more of it.
    host.server().advance_growth(primitive_shared::drought::PARCHED_SECONDS * 1.6);
    let dead = |s: &Scenario, row: &[(i32, i32, i32)]| row.iter().all(|&c| s.block(c) == Some(t::BLOCK_WITHERED_CROP));
    // **Waited for the whole afternoon, not for the first of it.** The
    // afternoon is twenty steps (`Server::advance_growth`), and every step is
    // a broadcast of its own. The dry rows wither in the step that crosses
    // `PARCHED_SECONDS`, about the thirteenth; a watered seed that comes up
    // does so in the nineteenth or the twentieth, when its wait -- a crop
    // stage, give or take a quarter (`growth::CROP_STAGE_SECONDS`) -- falls
    // under the 720 seconds run, which for one of the three seeds or more is
    // a run in three or four. This used to wait for the dead rows alone, and so it
    // returned the frame both players had the thirteenth message, while the
    // twentieth could still be in flight to one of them: "the two players see
    // the watered row differently", one run in a few dozen, more under load,
    // never at the same cell -- the same stream, read by two clients at two
    // places in it. So the wait is for every cell asserted on below, as the
    // server wrote it: the server's copy is what the players are waited
    // *towards*, and what is asserted is still what each of them was told
    // (the module note). A client that was never told stays red, eight
    // seconds later than before.
    let told = |s: &Scenario, row: &[(i32, i32, i32)]| row.iter().all(|&c| s.block(c) == s.server().block_at(c.0, c.1, c.2));
    assert!(
        host.until_both(&mut friend, 8.0, |h, f| {
            dead(h, &hosts) && dead(f, &hosts) && dead(h, &friends) && dead(f, &friends) && told(h, &watered) && told(f, &watered)
        }),
        "the drought did not reach both gardens for both players: host's row {:?}, friend's row {:?}, the watered row {:?} / {:?} against the server's {:?}",
        hosts.iter().map(|&c| friend.block(c)).collect::<Vec<_>>(),
        friends.iter().map(|&c| host.block(c)).collect::<Vec<_>>(),
        watered.iter().map(|&c| host.block(c)).collect::<Vec<_>>(),
        watered.iter().map(|&c| friend.block(c)).collect::<Vec<_>>(),
        watered.iter().map(|&c| host.server().block_at(c.0, c.1, c.2)).collect::<Vec<_>>()
    );
    // The watered row is alive -- and, watered, it has grown on through the
    // drought, which is what the ditch was for.
    for &c in &watered {
        let alive = |s: &Scenario| s.block(c).is_some_and(|b| b != t::BLOCK_WITHERED_CROP && t::ripens_into(b).is_some() || b == t::BLOCK_WHEAT);
        assert!(alive(&host), "the watered row died at {c:?} for the host: {:?}", host.block(c));
        assert!(alive(&friend), "the watered row died at {c:?} for the friend: {:?}", friend.block(c));
        assert_eq!(host.block(c), friend.block(c), "the two players see the watered row differently at {c:?}");
    }
    let mid = DVec3::new(f64::from(x0 + 23) + 0.5, f64::from(GROUND) + 1.0, f64::from(z + 9) + 0.5);
    photograph(&mut friend, mid + DVec3::new(-5.0, 4.0, -5.0), mid, "ground/drought_gardens");

    // ...and it breaks, for both.
    host.server().hold_drought(None);
    assert!(
        host.until_both(&mut friend, 5.0, |h, f| heard_notice(h, Notice::DroughtBroke) && heard_notice(f, Notice::DroughtBroke)),
        "the end of the drought was not told to both"
    );
}
