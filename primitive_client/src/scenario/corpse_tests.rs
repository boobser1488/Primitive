//! **A dead player's body, found and opened.**
//!
//! "мёртвого игрока нельзя открыть, так как он имеет физику и коллизии
//! сломаны". Played the way a player meets it: somebody dies -- on the open
//! field, against a wall, at the bottom of a pit, on the bed of a pool, in a
//! puddle -- and
//! then a friend who watched, and the dead player themselves once they are up
//! again, walk to the body they *see*, aim at it from every side there is a
//! way to stand on, and open it with the click that opens a chest. The
//! friend empties it at the end, and the server is asked what it holds.
//!
//! Aimed at the figure as it is drawn -- the actor mesh, the vertices of
//! `remote_players::build_actor_mesh_into` -- and not at the cell: a body
//! whose box is somewhere the figure is not is exactly the fault, and a test
//! that aimed at the cell would aim past it.

use super::*;
use primitive_shared::types as t;

/// Every vertex of the figures drawn within two cells and a half of `cell`'s
/// column, as `s` draws them: a body lies out of its cell by up to a cell
/// (`corpse::lie_box`).
fn figure_near(s: &Scenario, cell: (i32, i32, i32)) -> Vec<glam::Vec3> {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    crate::net::remote_players::build_actor_mesh_into(&s.remote, Some(&s.chunks), glam::Vec3::ZERO, &s.light, &mut vertices, &mut indices);
    let (cx, cz) = (cell.0 as f32 + 0.5, cell.2 as f32 + 0.5);
    // Not the living standing by to watch: a figure on its feet is nobody's
    // body.
    let standing: Vec<glam::Vec3> = s
        .remote
        .iter()
        .filter(|p| p.posture != primitive_shared::protocol::Posture::Fallen)
        .map(|p| p.interpolated_pos.as_vec3())
        .collect();
    vertices
        .iter()
        .map(|v| glam::Vec3::from(v.position))
        .filter(|p| (p.x - cx).abs() < 2.5 && (p.z - cz).abs() < 2.5 && (p.y - cell.1 as f32).abs() < 2.5)
        .filter(|p| standing.iter().all(|feet| (p.x - feet.x).hypot(p.z - feet.z) > 0.75))
        .collect()
}

/// The one box the body in `cell` is walked into and stood on, as `s` has it
/// (`geometry::for_each_block_box`, what the collider asks).
fn body_box(s: &Scenario, cell: (i32, i32, i32)) -> ([f32; 3], [f32; 3]) {
    let block = s.block(cell).expect("the body's chunk is not loaded");
    let near = |dx: i32, dy: i32, dz: i32| s.block((cell.0 + dx, cell.1 + dy, cell.2 + dz)).unwrap_or(t::BLOCK_AIR);
    let mut boxes = Vec::new();
    primitive_shared::geometry::for_each_block_box(block, cell.0, cell.1, cell.2, near, |min, max| boxes.push((min, max)));
    assert_eq!(boxes.len(), 1, "a body is {} boxes", boxes.len());
    boxes[0]
}

/// The box the body in `cell` is outlined and aimed at by, as `s` has it
/// (`geometry::block_box_for_aim_near`, what the outline is drawn round).
fn body_outline(s: &Scenario, cell: (i32, i32, i32)) -> ([f32; 3], [f32; 3]) {
    let block = s.block(cell).expect("the body's chunk is not loaded");
    let near = |dx: i32, dy: i32, dz: i32| s.block((cell.0 + dx, cell.1 + dy, cell.2 + dz)).unwrap_or(t::BLOCK_AIR);
    primitive_shared::geometry::block_box_for_aim_near(block, cell.0, cell.1, cell.2, false, near).expect("a body cannot be aimed at")
}

/// **The box a body is outlined and walked into by lies under the figure
/// drawn on it, and the figure in nothing else**, as `who` sees it: every
/// corner of the figure inside the outline, the outline no bigger than the
/// figure on any side, the figure's middle over the outline's, its lowest
/// point on the outline's floor (not sunk into the ground, not hung over it),
/// and no corner inside a solid block beside it. The box walked into is the
/// outline's footprint exactly, from the same floor, and stood on at a step
/// (`corpse::lie_collider`). The owner's complaint, as a property: "коллайдер
/// игрока всё ещё вне модели ... за спиной".
pub(super) fn the_figure_is_its_box(s: &Scenario, cell: (i32, i32, i32), case: &str, who: &str) {
    const SLACK: f32 = 0.05;
    let (min, max) = body_outline(s, cell);
    let (foot, top) = body_box(s, cell);
    let figure = figure_near(s, cell);
    assert!(!figure.is_empty(), "{who} draws no body {case}");
    let (lo, hi) = figure.iter().fold((glam::Vec3::MAX, glam::Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let said = format!("{who} draws the body {case} over {lo:?}..{hi:?}, outlined at {min:?}..{max:?}, walked into at {foot:?}..{top:?}");
    for axis in 0..3 {
        assert!(lo[axis] >= min[axis] - SLACK && hi[axis] <= max[axis] + SLACK, "the figure is out of its box: {said}");
        assert!(lo[axis] <= min[axis] + 0.15 && hi[axis] >= max[axis] - 0.15, "the box is bigger than the figure: {said}");
    }
    for axis in [0, 2] {
        let (drawn, walked) = ((lo[axis] + hi[axis]) * 0.5, (min[axis] + max[axis]) * 0.5);
        assert!((drawn - walked).abs() < 0.1, "the figure's middle is {} off the box's: {said}", drawn - walked);
    }
    assert!((lo.y - min[1]).abs() < 0.06, "the figure lies {} off the floor of its box: {said}", lo.y - min[1]);
    let stood = top[1] - foot[1];
    assert!(
        [0, 1, 2].iter().all(|&a| (foot[a] - min[a]).abs() < 1e-4) && (top[0] - max[0]).abs() < 1e-4 && (top[2] - max[2]).abs() < 1e-4,
        "the body is walked into somewhere it is not outlined: {said}"
    );
    assert!(stood > 0.4 && stood <= primitive_shared::geometry::PLAYER_STEP_HEIGHT, "the body is stood on {stood} high: {said}");
    for p in &figure {
        let at = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if at == cell {
            continue;
        }
        let Some(block) = s.block(at).filter(|&b| t::is_collidable(b) && !primitive_shared::corpse::lies_along(b)) else { continue };
        let near = |dx: i32, dy: i32, dz: i32| s.block((at.0 + dx, at.1 + dy, at.2 + dz)).unwrap_or(t::BLOCK_AIR);
        primitive_shared::geometry::for_each_block_box(block, at.0, at.1, at.2, near, |bmin, bmax| {
            let inside = (0..3).all(|a| p[a] > bmin[a] + 0.02 && p[a] < bmax[a] - 0.02);
            assert!(!inside, "{who} draws the body {case} into the {} at {at:?}: {p:?}", t::block_name(block));
        });
    }
}
/// The places on the figure lying over `cell` a player aims at, as `s`
/// draws it: its middle, and the middles of its two ends along its length
/// -- the head and the legs -- wherever they are out in the open rather than
/// drawn into a block beside it.
fn figure_points(s: &Scenario, cell: (i32, i32, i32), case: &str, who: &str) -> Vec<(&'static str, DVec3)> {
    let figure = figure_near(s, cell);
    assert!(!figure.is_empty(), "{who} draws no body {case}");
    let (min, max) = figure.iter().fold((glam::Vec3::MAX, glam::Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let middle = (min + max) * 0.5;
    let along = if max.x - min.x > max.z - min.z { glam::Vec3::X } else { glam::Vec3::Z };
    let half = (max - min).dot(along) * 0.5;
    let end = |sign: f32| {
        let part: Vec<glam::Vec3> = figure.iter().copied().filter(|p| (*p - middle).dot(along) * sign > half * 0.5).collect();
        part.iter().fold(glam::Vec3::ZERO, |sum, &p| sum + p) / part.len().max(1) as f32
    };
    let open = |p: glam::Vec3| {
        let at = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        at == cell || s.block(at).is_some_and(|b| !t::is_collidable(b))
    };
    let mut points = vec![("its middle", middle)];
    for (name, sign) in [("one end", 1.0), ("the other end", -1.0)] {
        let p = end(sign);
        if open(p) {
            points.push((name, p));
        }
    }
    points.into_iter().map(|(name, p)| (name, DVec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z)))).collect()
}

/// `who` stands at `feet`, aims at each part of the body it sees over
/// `cell` and clicks; the body has to be what the crosshair is on and its
/// screen has to open.
fn open_from(p: &mut Scenario, other: &mut Scenario, cell: (i32, i32, i32), feet: (f64, f64, f64), case: &str, who: &str) {
    // The other one out of the way, alive: a swimmer's figure lies at full
    // length too, and the one beside the body is not what is aimed at.
    if other.dead.is_none() {
        other.stand_at(feet_on(FIELD.0 - 12, FIELD.1 - 12));
    }
    p.stand_at(feet);
    p.until_both(other, 0.3, |_, _| false);
    let side = (feet.0 - (f64::from(cell.0) + 0.5), feet.2 - (f64::from(cell.2) + 0.5));
    for (part, point) in figure_points(p, cell, case, who) {
        p.look_at(point);
        assert_eq!(
            p.aimed().map(|(at, block)| (at, t::block_name(block))),
            Some((cell, "corpse")),
            "{who}, standing {side:?} off the body {case} and aiming at {part} of the figure {point:?}, aims at something else \
             (eye {:?}, figures {:?})",
            p.camera.position,
            p.chunks.body_figures().collect::<Vec<_>>()
        );
        p.use_aimed();
        assert!(
            p.until_both(other, 3.0, |p, _| p.chest_screen.is_open()),
            "{who} clicked at {part} of the body {case} from {side:?} and it never opened"
        );
        p.close_screens();
        p.until_both(other, 0.3, |_, _| false);
    }
}

/// The places to look at a body from, a step and a half or two off it on
/// the ground round it: what each case leaves open to stand on.
struct Case {
    name: &'static str,
    /// Where the player is when they die.
    dies_at: (f64, f64, f64),
    /// Where the friend watches from, and the first place it is opened from.
    sides: Vec<(f64, f64, f64)>,
}

/// The places a player dies in, built on the field: the field itself,
/// against a wall, at the bottom of a pit, on the bed of a pool, in a puddle.
fn places(host: &mut Scenario) -> Vec<Case> {
    let g = GROUND;
    let (x0, z) = FIELD;
    // The field.
    let field = (x0 + 2, z);
    // A wall: three of stone on the +x side of where they stand.
    let wall = (x0 + 10, z);
    for y in g + 1..=g + 3 {
        host.server().place_block(wall.0 + 1, y, wall.1, t::BLOCK_STONE);
    }
    // A pit five across and two deep: a body at the bottom of one is reached
    // from its floor, as a chest down there would be -- from the rim it is
    // out of an arm's reach.
    let pit = (x0 + 18, z);
    // A pool the same size, full, opened by somebody standing on its bed.
    let pool = (x0 + 28, z);
    for dx in -2..=2 {
        for dz in -2..=2 {
            for y in g - 1..=g {
                host.server().place_block(pit.0 + dx, y, pit.1 + dz, t::BLOCK_AIR);
                host.server().place_block(pool.0 + dx, y, pool.1 + dz, t::BLOCK_WATER);
            }
        }
    }
    // A puddle three across and one deep, opened from its bank: the water
    // round the body is in front of it from wherever the bank is.
    let puddle = (x0 + 36, z);
    for dx in -1..=1 {
        for dz in -1..=1 {
            host.server().place_block(puddle.0 + dx, g, puddle.1 + dz, t::BLOCK_WATER);
        }
    }
    let at = |(x, z): (i32, i32), dx: f64, dz: f64| (f64::from(x) + 0.5 + dx, f64::from(g + 1), f64::from(z) + 0.5 + dz);
    let down = |(x, z): (i32, i32), dx: f64, dz: f64| (f64::from(x) + 0.5 + dx, f64::from(g - 1), f64::from(z) + 0.5 + dz);
    let round = |place: &dyn Fn(f64, f64) -> (f64, f64, f64)| vec![place(-2.0, 0.0), place(2.0, 0.0), place(0.0, -2.0), place(0.0, 2.0)];
    vec![
        Case { name: "on the field", dies_at: at(field, 0.0, 0.0), sides: round(&|dx, dz| at(field, dx, dz)) },
        Case { name: "against a wall", dies_at: at(wall, 0.0, 0.0), sides: vec![at(wall, -2.0, 0.0), at(wall, 0.0, -2.0), at(wall, 0.0, 2.0)] },
        Case { name: "at the bottom of a pit", dies_at: down(pit, 0.0, 0.0), sides: round(&|dx, dz| down(pit, dx, dz)) },
        Case { name: "on the bed of a pool", dies_at: down(pool, 0.0, 0.0), sides: round(&|dx, dz| down(pool, dx, dz)) },
        Case { name: "in a puddle", dies_at: (f64::from(puddle.0) + 0.5, f64::from(g), f64::from(puddle.1) + 0.5), sides: round(&|dx, dz| at(puddle, dx, dz)) },
    ]
}

/// `host` dies at `case.dies_at`, watched by `friend`, and the cell of the
/// body their death leaves.
fn die(host: &mut Scenario, friend: &mut Scenario, case: &Case) -> (i32, i32, i32) {
    let what = case.name;
    let name = host.name.clone();
    host.give(t::BLOCK_STICK, 3);
    host.stand_at(feet_on(FIELD.0, FIELD.1 + 4));
    friend.stand_at(case.sides[0]);
    host.stand_at(case.dies_at);
    host.until_both(friend, 0.3, |_, _| false);
    host.server().hurt_named(&name, 100.0, "fell");
    assert!(host.until_both(friend, 5.0, |h, _| h.dead.is_some()), "a hundred points did not kill {what}");
    let (dx, dz) = (case.dies_at.0.floor() as i32, case.dies_at.2.floor() as i32);
    let feet = case.dies_at.1.floor() as i32;
    let is_body = |p: &Scenario, y: i32| p.block((dx, y, dz)).is_some_and(|b| t::block_kind(b) == t::BLOCK_CORPSE);
    assert!(
        host.until_both(friend, 3.0, |h, f| (feet - 2..=feet + 3).any(|y| is_body(h, y) && is_body(f, y))),
        "no body in the column the player died {what}"
    );
    (dx, (feet - 2..=feet + 3).find(|&y| is_body(host, y)).expect("a body"), dz)
}

/// **A body is opened where it is seen, from every side there is to stand
/// on, by a friend who watched and by its own player come back** -- on the
/// field, against a wall, at the bottom of a pit and on the bed of a pool --
/// and the friend takes what is in it.
#[test]
fn a_body_is_opened_where_it_lies_from_every_side_by_a_friend_and_by_its_own_player() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z + 4));
    friend.stand_at(feet_on(x0, z - 4));
    let cases = places(&mut host);
    for case in &cases {
        let what = case.name;
        let cell = die(&mut host, &mut friend, case);
        // While they are still dead the friend opens it from where they watched.
        host.until_both(&mut friend, 1.0, |_, _| false);
        open_from(&mut friend, &mut host, cell, case.sides[0], &format!("{what}, its player still dead"), "the friend");

        host.send(ClientMessage::Respawn);
        assert!(host.until_both(&mut friend, 5.0, |h, _| h.dead.is_none()), "never respawned");
        host.stand_at(feet_on(x0 - 12, z - 12));
        host.until_both(&mut friend, 1.0, |_, _| false);
        for &side in &case.sides {
            open_from(&mut friend, &mut host, cell, side, what, "the friend");
            open_from(&mut host, &mut friend, cell, side, what, "its own player");
        }
        if case.name == "on the field" {
            pictures(&mut host, &mut friend, cell, case.sides[0]);
        }
        // The friend takes everything, and the server agrees it is gone.
        open_from(&mut friend, &mut host, cell, case.sides[0], what, "the friend");
        friend.use_aimed();
        assert!(friend.until_both(&mut host, 3.0, |f, _| f.chest_screen.is_open()), "the body {what} would not open to be emptied");
        let before = friend.inventory.count(t::BLOCK_STICK);
        friend.send(ClientMessage::ChestBulkMove { to_chest: false });
        assert!(
            friend.until_both(&mut host, 3.0, |f, _| f.inventory.count(t::BLOCK_STICK) >= before + 3),
            "the sticks in the body {what} never reached the friend's pack"
        );
        friend.close_screens();
        friend.until_both(&mut host, 0.5, |_, _| false);
    }
    assert!(friend.corrections.is_empty(), "the server corrected the friend: {:?}", friend.corrections);
}

/// **A body's box lies under the figure drawn on it, wherever it fell, and
/// is stood on as a body** -- on the field, against a wall, at the bottom of a
/// pit, on the bed of a pool, in a puddle and at the dead end of a tunnel one
/// wide; seen by the friend who watched while the player is still dead, and by
/// both once they are up again (`the_figure_is_its_box`). Then the player
/// walks over their own body on the field along its length: up onto it at its
/// feet, along it and off past its head, never into it, and the server never corrects them for standing on its legs out
/// over the next cell.
#[test]
fn a_bodys_box_lies_under_its_drawn_figure_and_is_stood_on_as_a_body() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let g = GROUND;
    host.stand_at(feet_on(x0, z + 4));
    friend.stand_at(feet_on(x0, z - 4));
    let mut cases = places(&mut host);
    // A tunnel one wide, two high and three long, under a roof, closed at its
    // +x end: the body has its walls on both sides and at one end.
    let tunnel = (x0 + 44, z);
    for dx in -3..=1 {
        for dz in -1..=1 {
            for y in g + 1..=g + 3 {
                let open = dz == 0 && dx <= 0 && y <= g + 2;
                host.server().place_block(tunnel.0 + dx, y, tunnel.1 + dz, if open { t::BLOCK_AIR } else { t::BLOCK_STONE });
            }
        }
    }
    let inside = |dx: f64| (f64::from(tunnel.0) + 0.5 + dx, f64::from(g + 1), f64::from(tunnel.1) + 0.5);
    cases.push(Case { name: "at the end of a tunnel", dies_at: inside(0.0), sides: vec![inside(-2.0)] });
    for case in &cases {
        let what = case.name;
        // Facing between two axes, so a figure that lay the way they faced
        // would lie across both.
        const FACED: f32 = 0.7;
        host.face(FACED);
        let cell = die(&mut host, &mut friend, case);
        host.until_both(&mut friend, 1.0, |_, _| false);
        // The friend steps back out of the picture -- a swimmer lies at full
        // length too -- and still sees the body.
        friend.stand_at(feet_on(cell.0 - 6, cell.2 + 6));
        host.until_both(&mut friend, 0.5, |_, _| false);
        if what == "on the field" {
            box_pictures(&mut host, cell, case.dies_at, FACED);
        }
        the_figure_is_its_box(&friend, cell, &format!("{what}, its player still dead"), "the friend");
        the_figure_is_its_box(&host, cell, &format!("{what}, its player still dead"), "its own player");
        host.send(ClientMessage::Respawn);
        assert!(host.until_both(&mut friend, 5.0, |h, _| h.dead.is_none()), "never respawned");
        // Coming back to life is a teleport to the spawn, which the server
        // sends as one; what is asked of the corrections is the walking.
        host.corrections.clear();
        host.stand_at(feet_on(cell.0 - 6, cell.2 - 6));
        host.until_both(&mut friend, 1.0, |_, _| false);
        the_figure_is_its_box(&friend, cell, what, "the friend");
        the_figure_is_its_box(&host, cell, what, "its own player");
        if what != "on the field" {
            continue;
        }
        // Over the body along its length, at a walk, from two off one end to
        // two past the other.
        friend.stand_at(feet_on(x0 - 12, z + 12));
        let (min, max) = body_box(&host, cell);
        let long = if max[0] - min[0] > max[2] - min[2] { 0 } else { 2 };
        let middle = [(min[0] + max[0]) * 0.5, 0.0, (min[2] + max[2]) * 0.5];
        let mut start = (f64::from(middle[0]), f64::from(g + 1), f64::from(middle[2]));
        if long == 0 {
            start.0 = f64::from(min[0]) - 2.0;
        } else {
            start.2 = f64::from(min[2]) - 2.0;
        }
        host.stand_at(start);
        host.face(if long == 0 { 0.0 } else { std::f32::consts::FRAC_PI_2 });
        // Walked into along its length, it is stepped up onto at its feet --
        // not at a box behind its back -- walked along and stepped off past
        // its head, and never walked into.
        host.hold(Action::Forward);
        let mut highest = f32::MIN;
        let mut first: Option<f32> = None;
        host.until_both(&mut friend, 8.0, |h, _| {
            let feet = h.feet().as_vec3();
            let over = [0, 2].iter().all(|&a| feet[a] + 0.3 > min[a] + 0.01 && feet[a] - 0.3 < max[a] - 0.01);
            if over {
                assert!(feet.y > max[1] - 0.02, "walking over the body, the player is at {feet:?}, inside it ({min:?}..{max:?})");
                if h.player.grounded {
                    highest = highest.max(feet.y);
                }
            }
            if first.is_none() && feet.y > min[1] + 0.25 {
                first = Some(feet[long]);
            }
            feet[long] >= max[long] + 2.0
        });
        host.release_all();
        assert!((highest - max[1]).abs() < 0.03, "walking over the body the player never stood on it: highest {highest}, its top {}", max[1]);
        assert!((host.feet()[long] as f32) >= max[long] + 1.5, "the player never got past the body: {:?}", host.feet());
        let first = first.expect("the player never went up onto the body");
        assert!(
            (first + 0.3 - min[long]).abs() < 0.2,
            "walking along the body the player went up onto it at {first}, its end is at {}",
            min[long]
        );
        // ...and stands still on its legs, out over the next cell -- every
        // corner of their feet out of the body's own cell -- for a while.
        let (near_edge, far_edge) = (if long == 0 { cell.0 } else { cell.2 } as f32, if long == 0 { cell.0 } else { cell.2 } as f32 + 1.0);
        let along = if max[long] - far_edge >= near_edge - min[long] { far_edge + 0.31 } else { near_edge - 0.31 };
        let end = if long == 0 {
            (f64::from(along), f64::from(max[1]), f64::from(middle[2]))
        } else {
            (f64::from(middle[0]), f64::from(max[1]), f64::from(along))
        };
        host.stand_at(end);
        host.until_both(&mut friend, 3.0, |_, _| false);
        assert!((host.feet().y as f32 - max[1]).abs() < 0.03, "standing on the body's legs the player is at {:?}, its top {}", host.feet(), max[1]);
    }
    assert!(host.corrections.is_empty(), "the server corrected the player: {:?}", host.corrections);
    assert!(friend.corrections.is_empty(), "the server corrected the friend: {:?}", friend.corrections);
}

/// **A dead player's figure stays on their body whatever their client
/// says.** Every client went on stepping a dead body ("gravity still
/// applies"): the river carried it, water floated it, the last push of the
/// blow slid it along the grass, and the server took every step -- so the
/// figure a friend walked to was a block or two off the box that opens, out
/// of its column, and the body was drawn a second time where it really was.
/// Here the dead client walks its body off by hand, a few hundredths of a
/// block a frame, the way the old physics did it.
#[test]
fn a_dead_players_figure_stays_on_their_body_whatever_their_client_says() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let name = host.name.clone();
    let (x0, z) = FIELD;
    let (x, g) = (x0 + 2, GROUND);
    host.give(t::BLOCK_STICK, 3);
    host.stand_at(feet_on(x, z));
    friend.stand_at(feet_on(x - 2, z));
    host.until_both(&mut friend, 0.3, |_, _| false);
    host.server().hurt_named(&name, 100.0, "fell");
    assert!(host.until_both(&mut friend, 5.0, |h, _| h.dead.is_some()), "a hundred points did not kill");
    let cell = (x, g + 1, z);
    assert!(
        host.until_both(&mut friend, 3.0, |h, f| [h, f].iter().all(|p| p.block(cell).is_some_and(|b| t::block_kind(b) == t::BLOCK_CORPSE))),
        "no body where the player died"
    );
    for _ in 0..40 {
        host.player.position.x += 0.05;
        host.until_both(&mut friend, 0.02, |_, _| false);
    }
    host.until_both(&mut friend, 1.0, |_, _| false);
    let seen = friend
        .remote
        .iter()
        .find(|p| p.posture == primitive_shared::protocol::Posture::Fallen)
        .expect("the friend never saw the dead player lying dead");
    let column = (seen.interpolated_pos.x.floor() as i32, seen.interpolated_pos.z.floor() as i32);
    assert_eq!(column, (cell.0, cell.2), "the dead player's figure was walked off their body to {:?}", seen.interpolated_pos);
    open_from(&mut friend, &mut host, cell, feet_on(x - 2, z), "walked on by its dead client", "the friend");
}

// ---------------------------------------------------------------- pictures

/// **The before and after, as the player whose body it is sees it**, when
/// `PRIMITIVE_SCENARIO_SHOTS` is set: standing two blocks off the body on the
/// field, the crosshair on the end of the figure, the cell the old aim took
/// (the box alone, `physics::raycast_block_for`) outlined in red, the cell the
/// aim takes now in green, and then the window it opened. One binary, so the
/// two outlines differ in exactly the aim and nothing else; written side by
/// side as `труп.png`.
///
/// The figure is drawn into the picture here, flat and by hand, because the
/// offscreen renderer the shots use draws terrain and no actors -- the same
/// reason `slope_tests::side_view` draws its dots.
fn pictures(s: &mut Scenario, other: &mut Scenario, cell: (i32, i32, i32), feet: (f64, f64, f64)) {
    let Ok(dir) = std::env::var("PRIMITIVE_SCENARIO_SHOTS") else { return };
    if other.dead.is_none() {
        other.stand_at(feet_on(FIELD.0 - 12, FIELD.1 - 12));
    }
    s.stand_at(feet);
    s.until_both(other, 0.3, |_, _| false);
    let points = figure_points(s, cell, "on the field", "its own player");
    let (_, end) = points.iter().copied().find(|(name, _)| *name != "its middle").unwrap_or(points[0]);
    s.look_at(end);
    let old = crate::logic::physics::raycast_block_for(&s.chunks, s.camera.position, s.camera.forward(), crate::INTERACT_RANGE, true)
        .and_then(|(at, _)| s.block(at).map(|block| (at, block)));
    let now = s.aimed();
    let Some(mut before) = super::shots::render(s, &[]) else { return };
    let mut after = before.clone();
    overlay(s, cell, &mut before, old, [220, 40, 40]);
    overlay(s, cell, &mut after, now, [60, 220, 80]);
    s.use_aimed();
    assert!(s.until_both(other, 3.0, |s, _| s.chest_screen.is_open()), "the body never opened for its picture");
    let Some(mut open) = super::shots::render(s, &[]) else { return };
    overlay(s, cell, &mut open, s.aimed(), [60, 220, 80]);
    window(s, &mut open);
    s.close_screens();
    let (w, h) = (before.width(), before.height());
    let mut strip = image::RgbaImage::new(w * 3 + 16, h);
    for (i, panel) in [&before, &after, &open].into_iter().enumerate() {
        image::imageops::replace(&mut strip, panel, i64::from(i as u32 * (w + 8)), 0);
    }
    let dir = std::path::Path::new(&dir);
    let _ = std::fs::create_dir_all(dir.join("corpse"));
    for (name, picture) in [("corpse/before", &before), ("corpse/after", &after), ("corpse/open", &open), ("труп", &strip)] {
        let path = dir.join(format!("{name}.png"));
        picture.save(&path).expect("write png");
        println!("[scenario] {}", path.display());
    }
}

/// **The box against the figure, before and after, side on and from above**,
/// when `PRIMITIVE_SCENARIO_SHOTS` is set: the player's own body on the field
/// while they are still dead, as they see it. Before: the figure as it was
/// drawn -- from the feet they died on, at the way they faced, the arms out
/// wide -- and the box it was walked into and outlined by, the cell's half a
/// block, in red. After: the figure as it is drawn now, its outline in green
/// and the box it is walked into and stood on in yellow.
/// Written as `труп2.png`, the side view over the view from above.
///
/// The "before" is built here, in this binary, out of what the old drawing
/// was made of (`append_player` at the feet and the yaw, the `Fallen` rig
/// with the old arms) and the old box -- so the two columns differ in the
/// fix and in nothing else.
fn box_pictures(s: &mut Scenario, cell: (i32, i32, i32), died: (f64, f64, f64), faced: f32) {
    let Ok(dir) = std::env::var("PRIMITIVE_SCENARIO_SHOTS") else { return };
    let origin = glam::Vec3::new(cell.0 as f32, cell.1 as f32, cell.2 as f32);
    let (min, max) = body_outline(s, cell);
    let collider = body_box(s, cell);
    let middle = glam::DVec3::new(f64::from(min[0] + max[0]) * 0.5, f64::from(min[1]), f64::from(min[2] + max[2]) * 0.5);
    let long_x = max[0] - min[0] > max[2] - min[2];
    // The old figure and the old box.
    let mut old_pose = crate::logic::player_pose::lying_dead(crate::logic::player_pose::Pose::default(), faced);
    old_pose.posture = primitive_shared::protocol::Posture::Fallen;
    let mut old_rig = crate::logic::player_pose::rig(&old_pose);
    old_rig.shoulder[0] = [std::f32::consts::PI - 0.45, 0.4, 0.0];
    old_rig.shoulder[1] = [0.2, 0.3, 0.0];
    let (mut old_v, mut old_i) = (Vec::new(), Vec::new());
    let feet = glam::Vec3::new(died.0 as f32, cell.1 as f32, died.2 as f32) - origin;
    crate::logic::player_model::append_rigged(&old_pose, &old_rig, feet, [1.0; 3], &mut old_v, &mut old_i);
    let old_box = ([cell.0 as f32, cell.1 as f32, cell.2 as f32], [cell.0 as f32 + 1.0, cell.1 as f32 + 0.5, cell.2 as f32 + 1.0]);
    let (mut new_v, mut new_i) = (Vec::new(), Vec::new());
    crate::net::remote_players::build_actor_mesh_into(&s.remote, Some(&s.chunks), origin, &s.light, &mut new_v, &mut new_i);
    let mut rows = Vec::new();
    for view in ["side", "above"] {
        let eye = if view == "side" {
            middle + if long_x { glam::DVec3::new(0.0, 1.4, 3.2) } else { glam::DVec3::new(3.2, 1.4, 0.0) }
        } else {
            middle + glam::DVec3::new(0.0, 4.2, 0.01)
        };
        s.camera.position = eye;
        let to = middle + glam::DVec3::new(0.0, 0.3, 0.0) - eye;
        s.camera.yaw = (to.z as f32).atan2(to.x as f32);
        s.camera.pitch = ((to.y / to.length()) as f32).asin();
        let Some(shot) = super::shots::render(s, &[]) else { return };
        let (mut before, mut after) = (shot.clone(), shot);
        paint(s, origin, &mut before, &old_v, &old_i, &[(old_box, [220, 40, 40])]);
        paint(s, origin, &mut after, &new_v, &new_i, &[(collider, [240, 200, 40]), ((min, max), [60, 220, 80])]);
        rows.push((before, after));
    }
    let (w, h) = (rows[0].0.width(), rows[0].0.height());
    let mut sheet = image::RgbaImage::new(w * 2 + 8, h * 2 + 8);
    for (row, (before, after)) in rows.iter().enumerate() {
        let y = i64::from(row as u32 * (h + 8));
        image::imageops::replace(&mut sheet, before, 0, y);
        image::imageops::replace(&mut sheet, after, i64::from(w + 8), y);
    }
    let path = std::path::Path::new(&dir).join("труп2.png");
    sheet.save(&path).expect("write png");
    println!("[scenario] {}", path.display());
}

/// A box, least corner and greatest.
pub(super) type Aabb = ([f32; 3], [f32; 3]);

/// Paints `vertices` (measured from `origin`) over a shot `s`'s camera took,
/// far faces first and shaded by a sun over the shoulder, and outlines each
/// box in its colour.
pub(super) fn paint(s: &Scenario, origin: glam::Vec3, picture: &mut image::RgbaImage, vertices: &[crate::net::remote_players::ActorVertex], indices: &[u32], boxes: &[(Aabb, [u8; 3])]) {
    let camera = super::shots::camera(s);
    let view = camera.view_proj_about(origin);
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let project = |p: glam::Vec3| {
        let clip = view * p.extend(1.0);
        (clip.w > 1e-4).then(|| ((clip.x / clip.w + 1.0) * 0.5 * w, (1.0 - clip.y / clip.w) * 0.5 * h, clip.w))
    };
    let sun = glam::Vec3::new(0.4, 0.8, 0.3).normalize();
    let mut triangles: Vec<_> = indices
        .chunks_exact(3)
        .filter_map(|tri| {
            let corners: Vec<(f32, f32, f32)> =
                tri.iter().map(|&i| project(glam::Vec3::from(vertices[i as usize].position))).collect::<Option<_>>()?;
            let light = 0.55 + 0.45 * glam::Vec3::from(vertices[tri[0] as usize].normal).dot(sun).max(0.0);
            let shade = [196.0f32, 150.0, 120.0].map(|c| (c * light) as u8);
            let depth = corners.iter().map(|c| c.2).sum::<f32>();
            Some(([(corners[0].0, corners[0].1), (corners[1].0, corners[1].1), (corners[2].0, corners[2].1)], depth, shade))
        })
        .collect();
    triangles.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (corners, _, shade) in triangles {
        fill(picture, corners, shade);
    }
    for &((min, max), colour) in boxes {
        let corner = |i: usize| {
            let p = glam::Vec3::new(
                if i & 1 == 0 { min[0] } else { max[0] },
                if i & 2 == 0 { min[1] } else { max[1] },
                if i & 4 == 0 { min[2] } else { max[2] },
            );
            project(p - origin)
        };
        for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
            if let (Some(a), Some(b)) = (corner(a), corner(b)) {
                line(picture, (a.0, a.1), (b.0, b.1), colour);
            }
        }
    }
}

/// Draws the figures `s` draws over a shot of what it sees, the crosshair,
/// and `target`'s aim box outlined in `colour`.
fn overlay(s: &Scenario, cell: (i32, i32, i32), picture: &mut image::RgbaImage, target: Option<((i32, i32, i32), t::BlockId)>, colour: [u8; 3]) {
    let origin = glam::Vec3::new(cell.0 as f32, cell.1 as f32, cell.2 as f32);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    crate::net::remote_players::build_actor_mesh_into(&s.remote, Some(&s.chunks), origin, &s.light, &mut vertices, &mut indices);
    // The box the click lands on.
    let aim = target.and_then(|(at, block)| {
        let near = |dx: i32, dy: i32, dz: i32| s.block((at.0 + dx, at.1 + dy, at.2 + dz)).unwrap_or(t::BLOCK_AIR);
        primitive_shared::geometry::block_box_for_aim_near(block, at.0, at.1, at.2, false, near)
    });
    paint(s, origin, picture, &vertices, &indices, &aim.map(|aim| (aim, colour)).into_iter().collect::<Vec<_>>());
    // The crosshair.
    let (cx, cy) = (picture.width() as f32 * 0.5, picture.height() as f32 * 0.5);
    line(picture, (cx - 9.0, cy), (cx + 9.0, cy), [255, 255, 255]);
    line(picture, (cx, cy - 9.0), (cx, cy + 9.0), [255, 255, 255]);
}
fn fill(picture: &mut image::RgbaImage, [a, b, c]: [(f32, f32); 3], colour: [u8; 3]) {
    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if area.abs() < 1e-3 {
        return;
    }
    let (x0, x1) = (a.0.min(b.0).min(c.0).max(0.0) as u32, a.0.max(b.0).max(c.0).min(picture.width() as f32 - 1.0) as u32);
    let (y0, y1) = (a.1.min(b.1).min(c.1).max(0.0) as u32, a.1.max(b.1).max(c.1).min(picture.height() as f32 - 1.0) as u32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let edge = |u: (f32, f32), v: (f32, f32)| ((v.0 - u.0) * (p.1 - u.1) - (v.1 - u.1) * (p.0 - u.0)) / area;
            if edge(a, b) >= 0.0 && edge(b, c) >= 0.0 && edge(c, a) >= 0.0 {
                picture.put_pixel(x, y, image::Rgba([colour[0], colour[1], colour[2], 255]));
            }
        }
    }
}

pub(super) fn line(picture: &mut image::RgbaImage, a: (f32, f32), b: (f32, f32), colour: [u8; 3]) {
    let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as u32;
    for i in 0..=steps {
        let k = i as f32 / steps as f32;
        let (x, y) = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (px, py) = (x as i64 + dx, y as i64 + dy);
            if (0..i64::from(picture.width())).contains(&px) && (0..i64::from(picture.height())).contains(&py) {
                picture.put_pixel(px as u32, py as u32, image::Rgba([colour[0], colour[1], colour[2], 255]));
            }
        }
    }
}

/// The open container screen painted over the picture, the way the game
/// lays it over the world: built by the screen itself and painted by the
/// interface's own rasteriser (`ui::preview`).
fn window(s: &Scenario, picture: &mut image::RgbaImage) {
    use crate::engine::texture::{FaceLayers, FontAtlas, EXTRA_UI_SKIN};
    use crate::ui::preview::{from_srgb, Canvas};
    let (w, h) = (picture.width(), picture.height());
    let layout = crate::ui::widgets::Layout::for_screen(w as f32 / h as f32, 1.0);
    crate::ui::inventory_screen::lay_out_for(layout);
    crate::ui::widgets::use_skin(FaceLayers::empty_for_test().extra(EXTRA_UI_SKIN));
    let font = FontAtlas::for_size(32, 1_000);
    let mut quads = s.chest_screen.build(font, &FaceLayers::empty_for_test(), &s.inventory, crate::ui::lang::Language::Russian);
    crate::ui::widgets::scale_about(&mut quads, (0.0, 0.0), s.chest_screen.grow_by(layout));
    let pixels = picture.pixels().map(|p| [from_srgb(p.0[0]), from_srgb(p.0[1]), from_srgb(p.0[2]), 1.0]).collect();
    let mut canvas = Canvas { width: w, height: h, pixels };
    canvas.paint(&quads, font, &crate::ui::preview::Game::pictures());
    let to_srgb = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let v = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u8
    };
    for (pixel, painted) in picture.pixels_mut().zip(canvas.pixels) {
        *pixel = image::Rgba([to_srgb(painted[0]), to_srgb(painted[1]), to_srgb(painted[2]), 255]);
    }
}
