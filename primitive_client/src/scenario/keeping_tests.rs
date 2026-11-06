//! Keeping animals, riding a horse and fishing, played the way two friends
//! on one server meet them: a wild ewe lured with grain, fed tame by hand,
//! led, shorn and milked; a wild horse fed, broken, saddled, loaded and
//! ridden while the other player watches; a flock and a laden horse that
//! outlive the server being stopped; a horse ridden until it is blown; a rod
//! tied by hand and reeled in, and a line walked away from.
//!
//! **Every click here is the game's click** (`Scenario::use_aimed`, which
//! goes through `frame::interact::right_click_on_an_animal` first). The
//! horse scenarios that came before sent `Mount` and `TendAnimal` down the
//! wire themselves, which proved the server and left the crosshair, the
//! dispatch and the order of the gestures untested -- the half of taming a
//! player actually touches.

use super::*;
use primitive_shared::animals::Species;
use primitive_shared::husbandry::Keeping;
use primitive_shared::notice::Notice;
use primitive_shared::protocol::{EntityId, EntityKind};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected {}: {:#?}", s.name, s.corrections);
}

/// Whether the server has said `what` to this player since `heard` was last
/// cleared.
fn told(s: &Scenario, what: Notice) -> bool {
    s.heard_any(|m| matches!(m, ServerMessage::Notice { what: w } if *w == what))
}

/// The notices this player has been given, newest last, for a failure.
fn notices(s: &Scenario) -> Vec<Notice> {
    s.heard
        .iter()
        .filter_map(|m| match m {
            ServerMessage::Notice { what } => Some(*what),
            _ => None,
        })
        .collect()
}

fn server_sees(s: &Scenario, id: EntityId) -> Option<DVec3> {
    s.server().animal_position(id).map(|p| DVec3::new(f64::from(p.0), f64::from(p.1), f64::from(p.2)))
}

fn apart_on_the_ground(a: DVec3, b: DVec3) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

/// The tack byte this client was last told for an animal.
fn tack_seen(s: &Scenario, id: EntityId) -> Option<u8> {
    match s.entities.get(&id)?.kind {
        EntityKind::Animal { tack, .. } => Some(tack),
        _ => None,
    }
}

/// Turns the head to the animal as this client draws it, and answers whether
/// the crosshair is on it -- the test `right_click_on_an_animal` asks.
fn aim_at_animal(s: &mut Scenario, id: EntityId) -> bool {
    for _ in 0..30 {
        // **Something else standing in the player's face** -- a wild horse of
        // the meadow's own come to see, a lamb under the elbow -- takes every
        // ray at nought blocks, as it would a player's: they step back from
        // it, quietly, and look again.
        let crowded = s
            .sim
            .aimed_at(s.camera.position, s.camera.forward(), crate::INTERACT_RANGE)
            .is_some_and(|(hit, distance)| hit != id && distance < 0.05);
        if crowded {
            if let Some(state) = s.entities.get(&id) {
                s.look_at(DVec3::new(state.x, s.player.eye_position().y, state.z));
            }
            s.hold(Action::Back);
            s.seconds(0.2);
            s.release(Action::Back);
        }
        if let Some(state) = s.entities.get(&id) {
            let middle = DVec3::new(state.x, state.y, state.z);
            for lift in [0.0, 0.2, -0.15, 0.35] {
                s.look_at(middle + DVec3::Y * lift);
                if s.sim.aimed_at(s.camera.position, s.camera.forward(), crate::INTERACT_RANGE).map(|(hit, _)| hit) == Some(id) {
                    return true;
                }
            }
        }
        s.frame();
    }
    false
}

/// A right click at the animal, with whatever is in the hand, through the
/// game's own dispatch.
fn click_on(s: &mut Scenario, id: EntityId) {
    let mut found = aim_at_animal(s, id);
    // **Another animal between**: a wild horse of the meadow's herd come up
    // beside a tame one is the commonest. A player walks round to the other
    // side; a scenario stands there -- only for an animal that trusts people,
    // which a player appearing beside does not startle.
    let trusting = s.server().animal_keeping(id).is_some_and(|k| k.trust >= 1.0 - 1e-4);
    for side in 0..4 {
        if found || !trusting {
            break;
        }
        let at = server_sees(s, id).expect("the animal is gone");
        let a = side as f64 * std::f64::consts::FRAC_PI_2;
        s.stand_at((at.x + a.cos() * 1.7, f64::from(GROUND + 1), at.z + a.sin() * 1.7));
        found = aim_at_animal(s, id);
    }
    assert!(
        found,
        "the crosshair never found the animal: it is at {:?}, the player at {:?}, the client has {} entities and aims at {:?}",
        server_sees(s, id),
        s.feet(),
        s.sim.len(),
        s.sim.aimed_at(s.camera.position, s.camera.forward(), crate::INTERACT_RANGE).map(|(hit, d)| (hit, d, s.sim.species_of(hit), s.entities.get(&hit).map(|e| (e.x, e.y, e.z))))
    );
    s.use_aimed();
    s.frames(2);
}

/// Stands the player a stride from where the server has the animal, on the
/// side away from `+x`, facing it.
fn beside(s: &mut Scenario, id: EntityId) {
    let at = server_sees(s, id).expect("the animal is gone");
    s.stand_at((at.x - 1.6, f64::from(GROUND + 1), at.z));
}

/// The calendar moved on by whole days, so it is still noon: a quarter of a
/// day would be the evening, and the night brings the wolves to the pens.
fn days_pass(s: &mut Scenario, days: f32) {
    let now = s.server().world_days();
    s.server().set_world_days(now + days);
    s.seconds(0.5);
}

/// A picture taken from `from`, looking at `at`, the camera put back where
/// it was after: the camera is this client's alone and the server never
/// hears of it.
fn photograph(s: &mut Scenario, from: DVec3, at: DVec3, name: &str) {
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// Walks along `yaw` for `seconds`, as a player holding forward does.
fn walk(s: &mut Scenario, yaw: f32, seconds: f32) {
    s.face(yaw);
    s.hold(Action::Forward);
    s.seconds(seconds);
    s.release(Action::Forward);
}

// ---------------------------------------------------------------- a ewe

/// **The whole of keeping a ewe, as two friends see it.** She is wild, and
/// comes to a still hand holding grain; she eats from it three times, a
/// day apart, and refuses a second feed at once; she is then tame and
/// follows the grain across the field; a knife takes two wool off her and
/// she is drawn shorn on both clients; a bowl is refused until she has a
/// lamb, and then it comes back full.
#[test]
fn two_friends_see_a_wild_ewe_come_to_grain_eat_tame_follow_the_sack_and_be_shorn_and_milked() {
    let mut host = Scenario::new();
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    let mut friend = host.join("friend");
    friend.stand_at(feet_on(x0 - 2, z + 4));
    host.give(t::BLOCK_GRAIN, 8);
    host.select(t::BLOCK_GRAIN);
    let ewe = host
        .server()
        .spawn_animal(Species::Sheep, ((x0 + 7) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no room for a ewe");

    // **The lure**: standing still with grain, she comes to the hand.
    let came = host.until_both(&mut friend, 30.0, |h, _| server_sees(h, ewe).is_some_and(|at| apart_on_the_ground(at, h.feet()) < 2.6));
    assert!(came, "a wild ewe seven blocks off never came to a still hand with grain: she is at {:?}", server_sees(&host, ewe));
    host.shot("husbandry/ewe_comes_to_the_grain");

    // Fed: the grain goes, and she trusts a third of the way.
    click_on(&mut host, ewe);
    let fed = host.until(3.0, |s| s.inventory.count(t::BLOCK_GRAIN) == 7);
    assert!(fed, "a click at the ewe with grain in hand fed her nothing: {:?}", notices(&host));
    let keep = host.server().animal_keeping(ewe).expect("fed and not kept");
    assert!((keep.trust - 1.0 / 3.0).abs() < 0.01 && !keep.tame, "one feed came to {keep:?}");
    // ...and not again at once.
    host.heard.clear();
    click_on(&mut host, ewe);
    assert!(host.until(3.0, |s| told(s, Notice::NotHungry)), "a second feed at once was not refused: {:?}", notices(&host));
    assert_eq!(host.inventory.count(t::BLOCK_GRAIN), 7, "the refused feed cost grain");

    // Twice more, a day apart: tame.
    // Not walked up to: she waits at the still hand through the day the
    // calendar jumps (`LURE_CLOSE`), and a player who appeared beside a wild
    // ewe would be one she runs from.
    for _ in 0..2 {
        days_pass(&mut host, 1.0);
        friend.frames(2);
        let at_hand = host.until_both(&mut friend, 20.0, |h, _| server_sees(h, ewe).is_some_and(|at| apart_on_the_ground(at, h.feet()) < 2.6));
        assert!(at_hand, "a day later the ewe is not at the hand: at {:?}", server_sees(&host, ewe));
        let before = host.inventory.count(t::BLOCK_GRAIN);
        click_on(&mut host, ewe);
        let fed = host.until(3.0, |s| s.inventory.count(t::BLOCK_GRAIN) == before - 1);
        assert!(fed, "a day later the ewe would not eat: {:?}, kept {:?}", notices(&host), host.server().animal_keeping(ewe));
    }
    let keep = host.server().animal_keeping(ewe).expect("kept");
    assert!(keep.tame, "three feeds a day apart did not tame her: {keep:?}");
    assert!(
        host.until(3.0, |s| told(s, Notice::AnimalTamed)),
        "the feed that tamed her was never said: {:?}",
        notices(&host)
    );

    // **The sack is the rope**: walked off with grain in hand, she follows.
    // A trace of her and the player, for the failure: where she went and
    // what her body was doing is the whole story of a ewe that did not come.
    let mut trace = Vec::new();
    let mut note = |h: &Scenario| {
        let attitude = match h.entities.get(&ewe).map(|e| e.kind) {
            Some(EntityKind::Animal { attitude, .. }) => Some(attitude),
            _ => None,
        };
        let at = server_sees(h, ewe).map(|p| (p.x.round() as i32, p.z.round() as i32));
        trace.push(format!("{at:?} {attitude:?}, player at {:?}", (h.feet().x.round() as i32, h.feet().z.round() as i32)));
    };
    note(&host);
    walk(&mut host, 0.0, 2.5);
    note(&host);
    let mut followed = false;
    for _ in 0..40 {
        host.until_both(&mut friend, 0.5, |_, _| false);
        note(&host);
        if server_sees(&host, ewe).is_some_and(|at| apart_on_the_ground(at, host.feet()) < 3.0) {
            followed = true;
            break;
        }
    }
    assert!(followed, "a tame ewe let the grain walk away: {trace:?}");
    // The friend sees her where the server has her.
    friend.seconds(0.5);
    let seen = friend.entities.get(&ewe).map(|e| DVec3::new(e.x, e.y, e.z));
    let truth = server_sees(&host, ewe).expect("she is gone");
    assert!(
        seen.is_some_and(|p| apart_on_the_ground(p, truth) < 1.2),
        "the friend sees the ewe at {seen:?}, the server has her at {truth:?}"
    );

    // **Shorn**: two wool, and she looks it to both of them.
    host.give(t::BLOCK_FLINT_KNIFE, 1);
    host.select(t::BLOCK_FLINT_KNIFE);
    beside(&mut host, ewe);
    click_on(&mut host, ewe);
    let wool = host.until(3.0, |s| s.inventory.count(t::BLOCK_WOOL) == primitive_shared::husbandry::FLEECE_WOOL);
    assert!(wool, "a knife at a tame ewe took no wool: {:?}", notices(&host));
    let bare = host.until_both(&mut friend, 3.0, |h, f| {
        [h, f].iter().all(|s| tack_seen(s, ewe).is_some_and(|tack| tack & primitive_shared::horse::TACK_SHORN != 0))
    });
    assert!(bare, "the shorn ewe is not drawn shorn: host {:?}, friend {:?}", tack_seen(&host, ewe), tack_seen(&friend, ewe));
    host.heard.clear();
    click_on(&mut host, ewe);
    assert!(host.until(3.0, |s| told(s, Notice::FleeceNotGrown)), "a bare ewe was shorn again: {:?}", notices(&host));

    // **Milk is the lamb's**: refused without one, a bowl of it with one.
    // The meadow sometimes hands her a lamb of her own before she is ever
    // fed (a wild ewe with young at foot), and then it was tamed with her
    // (`Animals::keep_young_of`) and the refusal has nothing to refuse.
    host.give(t::BLOCK_BOWL, 2);
    host.select(t::BLOCK_BOWL);
    let lambs_kept = |s: &Scenario| -> Vec<EntityId> {
        s.entities
            .iter()
            .filter(|(_, e)| matches!(e.kind, EntityKind::Animal { species: Species::Sheep, growth, .. } if primitive_shared::youth::from_wire(growth) < primitive_shared::youth::GROWN))
            .map(|(&id, _)| id)
            .filter(|&id| s.server().animal_keeping(id).is_some_and(|k| k.tame))
            .collect()
    };
    let lamb = match lambs_kept(&host).first() {
        Some(&lamb) => lamb,
        None => {
            host.heard.clear();
            click_on(&mut host, ewe);
            assert!(host.until(3.0, |s| told(s, Notice::OnlyEweGivesMilk)), "a ewe with no lamb was milked: {:?}", notices(&host));
            let lamb = host.server().animal_gives_birth(ewe).expect("no lamb");
            assert!(host.until(3.0, |s| s.entities.contains_key(&lamb)), "the lamb never reached the client");
            lamb
        }
    };
    click_on(&mut host, ewe);
    let milk = host.until(3.0, |s| s.inventory.count(t::BLOCK_BOWL_MILK) == 1);
    assert!(milk, "a ewe with her lamb gave no milk: {:?}", notices(&host));
    assert!(
        host.server().animal_keeping(lamb).is_some_and(|k| k.tame),
        "a lamb born to a tame ewe is wild"
    );
    let at = server_sees(&host, ewe).expect("she is gone");
    photograph(&mut host, at + DVec3::new(-2.5, 1.3, 2.0), at, "husbandry/shorn_ewe_and_her_lamb");
    no_corrections(&host);
    no_corrections(&friend);
}

// ---------------------------------------------------------------- a horse, wild to ridden

/// **A wild horse to a saddled, laden ride, every step a click, with a friend
/// watching.** Five feeds with an apple, a day apart, and the horse says it
/// takes food from the hand; an empty hand on it is a try at its back until
/// it stands; the saddle and the bags go on with a click; the rein key and a
/// click open the bags; and while the host rides, the friend sees them in
/// the saddle of the horse as it moves.
#[test]
fn a_wild_horse_is_fed_broken_saddled_and_loaded_by_clicks_and_a_friend_sees_it_ridden() {
    let mut host = Scenario::new();
    // **Only the horse this is about.** A wild mare at the hand foaled there
    // now and then (`Animals::raise_young`): the foal stood between the hand
    // and the crosshair, and bolted from the player with its mother after it,
    // forty blocks off -- one run in four failing, never the same way.
    host.server().hold_wild_spawning();
    let (x0, z) = FIELD;
    host.stand_at(feet_on(x0, z));
    let mut friend = host.join("friend");
    friend.stand_at(feet_on(x0 - 4, z + 5));
    host.give(t::BLOCK_APPLE, 8);
    host.select(t::BLOCK_APPLE);
    let horse = host
        .server()
        .spawn_animal(Species::Horse, ((x0 + 8) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5))
        .expect("no room for a horse");
    let came = host.until_both(&mut friend, 30.0, |h, _| server_sees(h, horse).is_some_and(|at| apart_on_the_ground(at, h.feet()) < 2.8));
    assert!(came, "a wild horse eight blocks off never came to a still hand with an apple: at {:?}", server_sees(&host, horse));
    for feed in 0..primitive_shared::husbandry::HORSE_FEEDS_TO_TAME as usize {
        // **Not walked up to again**: the apple is still in the still hand,
        // and a wild horse lured to it waits there (`LURE_CLOSE`) through
        // the day the calendar jumps. A player who appeared beside it would
        // be a player it bolts from (`Notice::ShiesAway`), which is the
        // taming working.
        if feed > 0 {
            days_pass(&mut host, 1.0);
            friend.frames(2);
            let back = host.until_both(&mut friend, 20.0, |h, _| server_sees(h, horse).is_some_and(|at| apart_on_the_ground(at, h.feet()) < 2.8));
            assert!(back, "the horse did not come back to the hand a day later: at {:?}", server_sees(&host, horse));
        }
        let before = host.inventory.count(t::BLOCK_APPLE);
        // **A horse that shied is waited for**, standing still, as a player
        // who has been told so does (`Notice::ShiesAway`): the hand is still
        // out and it comes back to it.
        let mut fed = false;
        for _ in 0..4 {
            host.heard.clear();
            click_on(&mut host, horse);
            fed = host.until(3.0, |s| s.inventory.count(t::BLOCK_APPLE) == before - 1 || told(s, Notice::ShiesAway));
            fed &= host.inventory.count(t::BLOCK_APPLE) == before - 1;
            if fed {
                break;
            }
            host.until_both(&mut friend, 6.0, |_, _| false);
            host.until_both(&mut friend, 20.0, |h, _| server_sees(h, horse).is_some_and(|at| apart_on_the_ground(at, h.feet()) < 2.8));
        }
        assert!(fed, "feed {} was not taken: {:?}, kept {:?}", feed + 1, notices(&host), host.server().animal_keeping(horse));
    }
    assert!(host.until(3.0, |s| told(s, Notice::HorseTakesFood)), "the fifth feed did not say the horse takes food: {:?}", notices(&host));
    assert!(host.server().animal_keeping(horse).is_some_and(|k| k.gentled()), "five feeds and not gentled");

    // Broken: an empty hand on it, until it stands.
    let empty = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&i| host.inventory.block_in(i).is_none()).expect("no empty square");
    host.input.hotbar_slot = empty;
    host.send(ClientMessage::SelectSlot { slot: empty as u8 });
    host.frames(3);
    let mut tries = 0;
    while host.horseback.is_none() {
        tries += 1;
        assert!(tries <= 2 * primitive_shared::husbandry::THROW_CHANCES.len(), "thrown {tries} times: {:?}", notices(&host));
        beside(&mut host, horse);
        host.heard.clear();
        click_on(&mut host, horse);
        let answered = host.until(3.0, |s| {
            s.horseback.is_some() || told(s, Notice::HorseThrowsYou) || told(s, Notice::TooFarAway)
        });
        assert!(answered, "a click with an empty hand at a gentled horse did nothing: {:?}", notices(&host));
        if host.horseback.is_none() && told(&host, Notice::HorseThrowsYou) {
            host.until_both(&mut friend, primitive_shared::husbandry::SETTLE_SECONDS + 0.5, |_, _| false);
        }
    }
    assert!(told(&host, Notice::HorseIsYours), "breaking it was never said: {:?}", notices(&host));
    // Down again with the rein key, standing still.
    host.hold(Action::Rein);
    host.frames(2);
    host.release(Action::Rein);
    assert!(host.until(3.0, |s| s.horseback.is_none()), "the rein key did not get the rider down");
    host.seconds(0.5);

    // The saddle and the bags, each a click.
    host.give(t::BLOCK_SADDLE, 1);
    host.give(t::BLOCK_SADDLEBAGS, 1);
    for tack in [t::BLOCK_SADDLE, t::BLOCK_SADDLEBAGS] {
        host.select(tack);
        beside(&mut host, horse);
        click_on(&mut host, horse);
        let on = host.until(3.0, |s| s.inventory.count(tack) == 0);
        assert!(on, "{} did not go on with a click: {:?}", t::block_name(tack), notices(&host));
    }
    let gear = host.server().horse_gear(horse).expect("no gear");
    assert!(gear.saddle && gear.bags.is_some(), "the tack is not on: {gear:?}");
    // Both see it wear them.
    let dressed = |s: &Scenario| tack_seen(s, horse).is_some_and(|tack| tack & primitive_shared::horse::TACK_SADDLE != 0 && tack & primitive_shared::horse::TACK_BAGS != 0);
    assert!(host.until_both(&mut friend, 3.0, |h, f| dressed(h) && dressed(f)), "the saddle and bags are not drawn on both clients");

    // **The bags: the rein key held and a click.** Ore in, and closed.
    host.give(t::BLOCK_COPPER_ORE, 20);
    host.input.hotbar_slot = empty;
    host.send(ClientMessage::SelectSlot { slot: empty as u8 });
    host.frames(3);
    beside(&mut host, horse);
    host.hold(Action::Rein);
    click_on(&mut host, horse);
    host.release(Action::Rein);
    let open = host.until(3.0, |s| s.chest_screen.is_open());
    assert!(open, "the rein key and a click did not open the bags: {:?}", notices(&host));
    assert_eq!(host.chest_screen.layout(), crate::ui::chest_screen::Layout::Bags);
    host.send(ClientMessage::ChestBulkMove { to_chest: true });
    let loaded = host.until(3.0, |s| s.server().horse_gear(horse).and_then(|g| g.bags).is_some_and(|b| b.count(t::BLOCK_COPPER_ORE) == 20));
    assert!(loaded, "the ore never went into the bags");
    host.send(ClientMessage::CloseChest);
    host.close_screens();
    host.seconds(0.3);

    // Up, and away at a trot, while the friend watches.
    beside(&mut host, horse);
    click_on(&mut host, horse);
    assert!(host.until(3.0, |s| s.horseback.is_some()), "a broken saddled horse would not be got on: {:?}", notices(&host));
    let yaw = host.horseback.as_ref().map_or(0.0, |h| h.body.yaw);
    host.face(yaw);
    host.hold(Action::Forward);
    let start = server_sees(&host, horse).expect("the horse is gone");
    let rode = host.until_both(&mut friend, 6.0, |h, _| server_sees(h, horse).is_some_and(|at| apart_on_the_ground(at, start) > 8.0));
    host.release_all();
    assert!(
        rode,
        "the horse never went anywhere under its rider: server {:?} from {start:?} on {:?}, client horse {:?} at {:?}, chest open {}, gear {:?}, kept {:?}, said {:?}",
        server_sees(&host, horse),
        {
            let c = cell_of(start);
            (-1..=2).map(|dy| (dy, (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))).map(|(dx, dz)| host.server().block_at(c.0 + dx, c.1 + dy, c.2 + dz).map(t::block_name)).collect::<Vec<_>>())).collect::<Vec<_>>()
        },
        host.horseback.as_ref().map(|h| h.feet()),
        host.horseback.as_ref().map(|h| h.body.speed()),
        host.chest_screen.is_open(),
        host.server().horse_gear(horse),
        host.server().animal_keeping(horse),
        notices(&host)
    );
    host.until_both(&mut friend, 1.5, |_, _| false);
    // The friend: the host in the saddle, on the horse where it is.
    let host_id = host.welcome.your_id;
    // The host is the one other body the friend has.
    let rider = friend.remote.iter().next().map(|p| (p.posture, p.target_pos));
    let horse_there = friend.entities.get(&horse).map(|e| (DVec3::new(e.x, e.y, e.z), e.kind));
    let (posture, rider_at) = rider.unwrap_or_else(|| panic!("the friend does not see the host ({host_id}) at all"));
    assert_eq!(posture, primitive_shared::protocol::Posture::Mounted, "the friend sees the rider {posture:?}");
    let (horse_at, kind) = horse_there.expect("the friend does not see the horse");
    assert!(
        matches!(kind, EntityKind::Animal { tack, .. } if tack & primitive_shared::horse::TACK_RIDDEN != 0),
        "the friend sees the horse with nobody on it"
    );
    assert!(
        apart_on_the_ground(rider_at, horse_at) < 1.0,
        "the friend sees the rider at {rider_at:?} and the horse at {horse_at:?}"
    );
    let truth = server_sees(&host, horse).expect("the horse is gone");
    assert!(apart_on_the_ground(horse_at, truth) < 1.5, "the friend's horse is at {horse_at:?}, the server's at {truth:?}");
    let look_from = horse_at + DVec3::new(-4.0, 1.6, 3.0);
    photograph(&mut friend, look_from, horse_at + DVec3::Y, "horses/the_friend_watches_the_rider");
    // Being thrown is the server putting the body down where it fell, which
    // the breaking is made of: not a correction of anything the player did.
    host.corrections.retain(|c| !c.starts_with("thrown"));
    no_corrections(&host);
    no_corrections(&friend);
}

// ---------------------------------------------------------------- the server stopped and started

/// **What a player leaves is there when the server comes back.** A tame ewe
/// with a lamb and a saddled horse with twenty ore in its bags, the server
/// stopped as the host's own LEAVE WORLD stops it, and started again on the
/// same folder: the ewe is tame where she was and the bags still hold the
/// ore -- the morning after a night's play with a friend.
#[test]
fn a_tame_ewe_and_a_horses_laden_bags_come_back_after_the_server_is_stopped_and_started() {
    let dir = std::env::temp_dir().join(format!("primitive-scenario-keep-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder for the world");
    let mut settings = scenario_settings();
    settings.world_dir = dir.to_string_lossy().into_owned();
    let (x0, z) = FIELD;
    let ewe_home = ((x0 + 3) as f32 + 0.5, (GROUND + 1) as f32, (z + 3) as f32 + 0.5);
    let horse_home = ((x0 + 3) as f32 + 0.5, (GROUND + 1) as f32, (z - 3) as f32 + 0.5);
    {
        let mut s = Scenario::with(settings.clone());
        // Beside where the horse will stand, within an arm of its bags.
        s.stand_at(feet_on(x0 + 1, z - 3));
        let ewe = s.server().spawn_animal(Species::Sheep, ewe_home).expect("a ewe");
        s.server().keep_animal(ewe, Keeping { trust: 1.0, tame: true, home: Some(ewe_home), hunger: 0.0, ..Keeping::wild() }, None);
        s.server().animal_gives_birth(ewe).expect("a lamb");
        let horse = s.server().spawn_animal(Species::Horse, horse_home).expect("a horse");
        let keep = Keeping { trust: 1.0, tame: true, home: Some(horse_home), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
        let gear = primitive_shared::horse::Gear { saddle: true, bags: Some(primitive_shared::inventory::Inventory::new()), rides: 0 };
        s.server().keep_animal(horse, keep, Some(gear));
        assert!(s.until(3.0, |s| s.entities.contains_key(&horse)), "the horse never reached the client");
        s.give(t::BLOCK_COPPER_ORE, 20);
        s.send(ClientMessage::OpenBags { horse });
        assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the bags never opened");
        s.send(ClientMessage::ChestBulkMove { to_chest: true });
        let loaded = s.until(3.0, |s| s.server().horse_gear(horse).and_then(|g| g.bags).is_some_and(|b| b.count(t::BLOCK_COPPER_ORE) == 20));
        assert!(loaded, "the ore did not go into the bags");
        s.send(ClientMessage::CloseChest);
        s.close_screens();
        s.seconds(1.0);
        // Dropped: the last client holding the server stops it, and a stop
        // saves (`Server::stop`).
    }
    let mut s = Scenario::with(settings);
    s.stand_at(feet_on(x0 + 1, z - 3));
    let kept_near = |s: &Scenario, species: Species, home: (f32, f32, f32)| -> Option<EntityId> {
        s.entities
            .iter()
            .filter(|(_, e)| matches!(e.kind, EntityKind::Animal { species: sp, growth, .. } if sp == species && primitive_shared::youth::from_wire(growth) >= primitive_shared::youth::GROWN))
            .map(|(&id, e)| (id, (e.x - f64::from(home.0)).hypot(e.z - f64::from(home.2))))
            .filter(|&(_, d)| d < 7.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    };
    let back = s.until(15.0, |s| kept_near(s, Species::Sheep, ewe_home).is_some() && kept_near(s, Species::Horse, horse_home).is_some());
    assert!(back, "after the restart the flock and the horse are not where they were left");
    let ewe = kept_near(&s, Species::Sheep, ewe_home).expect("the ewe");
    let horse = kept_near(&s, Species::Horse, horse_home).expect("the horse");
    let keep = s.server().animal_keeping(ewe).expect("the ewe came back wild");
    assert!(keep.tame, "the ewe came back wild: {keep:?}");
    let lambs = s
        .entities
        .values()
        .filter(|e| matches!(e.kind, EntityKind::Animal { species: Species::Sheep, growth, .. } if primitive_shared::youth::from_wire(growth) < primitive_shared::youth::GROWN))
        .count();
    assert_eq!(lambs, 1, "the lamb did not come back with her");
    let gear = s.server().horse_gear(horse).expect("the horse came back bare");
    assert!(gear.saddle, "the saddle is gone after the restart");
    assert_eq!(
        gear.bags.as_ref().map(|b| b.count(t::BLOCK_COPPER_ORE)),
        Some(20),
        "the bags did not come back with their load"
    );
    // ...and the bags open on the restarted server with the ore in them,
    // **reached from beside the horse where it is now, not where it was
    // left.** A kept horse grazes up to `KEPT_LEASH` (five blocks) from
    // home, and the bags reach three: the spot this player was put down on
    // reaches them only while the horse is still at home. How long it stays
    // there was not the test's to say -- the restarted world runs on the
    // frame's clock while the chunks and the animals stream in on real
    // threads, so a loaded machine spent more frames waiting for them, the
    // horse had grazed four to eight blocks east by then (seen on the
    // server, every time the same way), and the server answered
    // `NoBagsInReach`, rightly. Twice in one day's full runs; never alone.
    // With five seconds stood still before the gesture it failed 11 runs
    // of 12. A player walks up to their horse; so does this.
    let grazing = server_sees(&s, horse).expect("the horse is not on the server");
    s.stand_at(feet_on(grazing.x.floor() as i32, grazing.z.floor() as i32 - 2));
    s.send(ClientMessage::OpenBags { horse });
    assert!(
        s.until(3.0, |s| s.chest_screen.is_open()),
        "the bags of the horse that came back never opened: it at {:?}, the player at {:?}, said {:?}, last {:?}",
        server_sees(&s, horse),
        s.feet(),
        notices(&s),
        s.heard.iter().rev().take(5).collect::<Vec<_>>()
    );
    no_corrections(&s);
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- wind

/// **Half a minute of gallop and the horse is blown**: the gauge runs out, it
/// drops to a trot whatever the rider asks, and standing gives the wind
/// back. Ridden in a circle, so the half minute stays on the field.
#[test]
fn a_horse_galloped_until_it_is_blown_drops_to_a_trot_and_gets_its_wind_back_standing() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let at = ((x0 + 2) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5);
    let horse = s.server().spawn_animal(Species::Horse, at).expect("a horse");
    let keep = Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
    s.server().keep_animal(horse, keep, Some(primitive_shared::horse::Gear { saddle: true, bags: None, rides: 0 }));
    assert!(s.until(3.0, |s| s.entities.contains_key(&horse)));
    s.send(ClientMessage::Mount { horse });
    assert!(s.until(3.0, |s| s.horseback.is_some()), "never got on");
    let full = s.horseback.as_ref().expect("on").wind_fraction();
    assert!(full > 0.95, "a fresh horse started with {full:.2} of its wind");
    s.hold(Action::Forward);
    s.hold(Action::Sprint);
    s.hold(Action::Right);
    let seconds = primitive_shared::horse::GALLOP_SECONDS + 8.0;
    let mut top = 0.0f32;
    for _ in 0..(seconds / FRAME) as usize {
        s.frame();
        let (yaw, speed) = s.horseback.as_ref().map(|h| (h.body.yaw, h.body.speed())).expect("fell off");
        s.face(yaw);
        top = top.max(speed);
    }
    let blown = s.horseback.as_ref().expect("fell off");
    let (wind, pace) = (blown.wind_fraction(), blown.body.speed());
    s.release_all();
    assert!(top > primitive_shared::horse::GALLOP * 0.8, "it never galloped: {top:.1}");
    assert!(wind < 0.05, "{seconds:.0} seconds of gallop left {wind:.2} of the wind");
    assert!(pace < primitive_shared::horse::GALLOP * 0.75, "a blown horse still goes {pace:.1} a second under the spur");
    s.seconds(10.0);
    let rested = s.horseback.as_ref().expect("fell off").wind_fraction();
    assert!(rested > wind + 0.1, "ten seconds standing gave back nothing: {wind:.2} to {rested:.2}");
    no_corrections(&s);
}

// ---------------------------------------------------------------- a rod

fn craft(s: &mut Scenario, name: &str) {
    let index = primitive_shared::crafting::RECIPES.iter().position(|r| r.name == name).unwrap_or_else(|| panic!("no row called {name}"));
    s.send(ClientMessage::Craft { index: index as u16, times: 1 });
}

/// A pond dug into the field, five deep and nine across, and the player on
/// its near bank. Answers its near corner.
fn a_pond(s: &mut Scenario) -> (i32, i32) {
    let (x0, z0) = (FIELD.0, FIELD.1 + 3);
    s.stand_at(feet_on(x0 + 4, z0 - 3));
    s.fill((x0, GROUND - 4, z0), (x0 + 8, GROUND, z0 + 8), t::BLOCK_WATER);
    s.stand_at(feet_on(x0 + 4, z0 - 3));
    (x0, z0)
}

fn cast(s: &mut Scenario, pond: (i32, i32)) {
    s.look_at(DVec3::new(pond.0 as f64 + 4.5, GROUND as f64 + 0.9, pond.1 as f64 + 4.5));
    s.press_use(true);
    s.seconds(0.6);
    s.press_use(false);
    s.frames(2);
    assert!(s.fishing_float.is_some(), "the throw never left the hand: {:?}", s.notice.as_ref().map(|n| &n.0));
    let on = s.until(5.0, |s| s.fishing_float.is_some_and(|f| f.phase == crate::logic::fishing::Phase::Waiting));
    assert!(on, "the float never settled on the water: {:?}", s.fishing_float.map(|f| f.phase));
}

/// **A rod tied by hand, and the two ways a line comes in without a fish.**
/// A worked stick, two cords and a hook make a rod; two feathers and a cord
/// make two flies. Cast with the fly beside the rod, the modifier and the
/// use button wind it in with the fly still on it; cast again and walked
/// away from, the line comes in by itself past sixteen blocks.
#[test]
fn a_rod_tied_by_hand_is_wound_in_with_the_modifier_and_a_line_walked_away_from_comes_in() {
    let mut s = Scenario::new();
    let pond = a_pond(&mut s);
    s.give(t::BLOCK_WORKED_STICK, 1);
    s.give(t::BLOCK_CORD, 3);
    s.give(t::BLOCK_COPPER_HOOK, 1);
    s.give(t::BLOCK_FEATHER, 2);
    craft(&mut s, "fishing rod");
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_FISHING_ROD) == 1), "a stick, two cords and a hook made no rod");
    let fly_row = primitive_shared::crafting::RECIPES
        .iter()
        .find(|r| r.inputs.iter().any(|&(b, _)| b == t::BLOCK_FEATHER) && r.inputs.len() == 2 && r.inputs.iter().any(|&(b, _)| b == t::BLOCK_CORD))
        .map(|r| (r.name, r.output))
        .expect("no row ties a fly");
    craft(&mut s, fly_row.0);
    assert!(s.until(3.0, |s| s.inventory.count(fly_row.1 .0) == fly_row.1 .1), "two feathers and a cord tied no flies");
    s.select(t::BLOCK_FISHING_ROD);

    cast(&mut s, pond);
    // Wound in with the modifier: the line comes out, nothing is spent.
    s.hold(Action::Sprint);
    s.press_use(true);
    s.frames(3);
    s.press_use(false);
    s.release(Action::Sprint);
    let in_ = s.until(3.0, |s| s.fishing_float.is_none());
    assert!(in_, "the modifier and the use button did not wind the line in");
    s.seconds(0.5);
    assert_eq!(s.inventory.count(fly_row.1 .0), fly_row.1 .1, "winding in an untouched line cost a fly");
    assert_eq!(s.inventory.count(t::BLOCK_RAW_FISH), 0, "a line wound in brought a fish");

    // Walked away from: past sixteen blocks the line is in.
    cast(&mut s, pond);
    walk(&mut s, std::f32::consts::PI * 1.5, 5.0);
    let gone = s.until(3.0, |s| s.fishing_float.is_none());
    assert!(gone, "a float {:.1} blocks behind the angler is still out", {
        let f = s.fishing_float.map(|f| f.at);
        f.map_or(0.0, |(x, _, z)| (x as f64 - s.feet().x).hypot(z as f64 - s.feet().z))
    });
    no_corrections(&s);
}

// ---------------------------------------------------------------- a horse on glass

/// **A rider on a phone: the bags with a tap, the gallop at the stick's rim,
/// and down with the rein.** The glass is played as the frame plays it -- the
/// act button laid out for what is at hand (`interact::horse_at_hand`),
/// pressed where it is drawn, its press turned into the rein key and the
/// click by `events::act_on_the_glass`, let go by `thumb_off_the_rein`.
///
/// Before this a phone had no rein: a rider could not walk a horse, could
/// never get down, and could not open the bags at all -- and the stick's rim,
/// which sprints on foot, only ever trotted.
#[test]
fn on_glass_the_bags_open_with_a_tap_the_sticks_rim_gallops_and_the_rein_gets_the_rider_down() {
    use crate::platform::touch::{ActOnGlass, Hit, Touch};
    use crate::platform::{Size, TouchPhase};
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    let at = ((x0 + 2) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5);
    let horse = s.server().spawn_animal(Species::Horse, at).expect("a horse");
    let keep = Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
    let mut bags = primitive_shared::inventory::Inventory::new();
    bags.add(t::BLOCK_COPPER_ORE, 5);
    s.server().keep_animal(horse, keep, Some(primitive_shared::horse::Gear { saddle: true, bags: Some(bags), rides: 0 }));
    s.server().face_animal(horse, 0.0);
    assert!(s.until(3.0, |s| s.entities.contains_key(&horse)), "the horse never reached the client");

    let phone = Size { width: 2712, height: 1220 };
    let arrangement = crate::settings::TouchLayout::default();
    let keybinds = s.settings.keybinds.clone();
    let mut touch = Touch::default();
    let slot = (0..crate::settings::TouchLayout::BUTTONS)
        .find(|&i| arrangement.buttons[i].emits == crate::settings::Emits::Act)
        .expect("the arrangement has no act button");
    // The glass, as the frame keeps it each frame.
    let glass = |s: &mut Scenario, touch: &mut Touch| {
        touch.resize(phone, arrangement, 1.0);
        touch.set_horse_here(crate::frame::interact::horse_at_hand(s.horseback.is_some(), &s.camera, &s.chunks, &s.sim));
        crate::frame::events::thumb_off_the_rein(touch, &mut s.input, &keybinds);
    };
    let label = |touch: &Touch| crate::settings::Emits::Act.label_as(touch.layout().act(), crate::ui::lang::Language::English);

    // Looking at the field: no button.
    s.face(std::f32::consts::PI);
    s.frames(2);
    glass(&mut s, &mut touch);
    assert!(!touch.layout().buttons[slot].shown, "the act button stood on the glass with no horse, bow or plant at hand");

    // **At the horse, on foot: BAGS, and a tap opens them.**
    assert!(aim_at_animal(&mut s, horse), "the crosshair never found the horse");
    glass(&mut s, &mut touch);
    assert_eq!(touch.layout().act(), ActOnGlass::Bags, "at a horse wearing bags the act button is not BAGS");
    assert_eq!(label(&touch), "BAGS");
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "the bags' button is not on the glass");
    assert_eq!(touch.handle(1, TouchPhase::Started, button.centre.0, button.centre.1, std::time::Instant::now()), Hit::Pressed(slot));
    let event = crate::frame::events::act_on_the_glass(true, &touch, &mut s.input, &keybinds);
    assert!(
        matches!(event, Some(crate::platform::Event::MouseButton { button: crate::platform::MouseButton::Right, pressed: true })),
        "a tap on BAGS was not the click: {event:?}"
    );
    // The click goes down the one path a click goes down.
    s.use_aimed();
    touch.handle(1, TouchPhase::Ended, button.centre.0, button.centre.1, std::time::Instant::now());
    glass(&mut s, &mut touch);
    let open = s.until(3.0, |s| s.chest_screen.is_open());
    assert!(open, "a tap on BAGS did not open the bags");
    assert_eq!(s.chest_screen.layout(), crate::ui::chest_screen::Layout::Bags);
    assert!(!s.input.action_down(&keybinds, Action::Rein), "the rein key stayed down after the thumb lifted");
    s.send(ClientMessage::CloseChest);
    s.close_screens();
    s.seconds(0.3);

    // **Up with a tap on the horse** (a tap in the look area is the right
    // click), and the button is REIN.
    assert!(aim_at_animal(&mut s, horse), "the crosshair lost the horse");
    s.use_aimed();
    assert!(s.until(3.0, |s| s.horseback.is_some()), "a tap on a saddled horse did not put the player on it");
    let yaw = s.horseback.as_ref().map_or(0.0, |h| h.body.yaw);
    s.face(yaw);
    s.frames(2);
    glass(&mut s, &mut touch);
    assert_eq!(touch.layout().act(), ActOnGlass::Rein, "in the saddle the act button is not the rein");
    assert_eq!(label(&touch), "REIN");

    // **The stick at its rim is a gallop.**
    s.input.stick = Some((0.0, 1.0));
    let mut top = 0.0f32;
    for _ in 0..(4.0 / FRAME) as usize {
        s.frame();
        top = top.max(s.horseback.as_ref().expect("fell off").body.speed());
    }
    s.input.stick = None;
    assert!(top > primitive_shared::horse::GALLOP * 0.9, "the stick pushed to its rim only went {top:.1} a second");
    let stopped = s.until(6.0, |s| s.horseback.as_ref().is_some_and(|h| h.may_get_down()));
    assert!(stopped, "the horse never came to a stand with the stick let go");

    // **Down with the rein.**
    glass(&mut s, &mut touch);
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "the rein's button is not on the glass");
    assert_eq!(touch.handle(2, TouchPhase::Started, button.centre.0, button.centre.1, std::time::Instant::now()), Hit::Pressed(slot));
    assert!(crate::frame::events::act_on_the_glass(true, &touch, &mut s.input, &keybinds).is_none(), "the rein was a click");
    s.frames(2);
    touch.handle(2, TouchPhase::Ended, button.centre.0, button.centre.1, std::time::Instant::now());
    glass(&mut s, &mut touch);
    let down = s.until(3.0, |s| s.horseback.is_none() && s.server().player_riding().is_none());
    assert!(down, "a thumb on REIN with the horse standing did not get the rider down");
    assert!(!s.input.action_down(&keybinds, Action::Rein), "the rein key stayed down after the thumb lifted");
    s.seconds(0.5);
    assert!(s.player.grounded, "got down into the air");
    no_corrections(&s);
}

// ---------------------------------------------------------------- a rod on glass

/// One tap in the look area, as a phone delivers it: a press and never a
/// release, through the use button's own handling (`events::use_button`).
fn tap_on_glass(s: &mut Scenario) {
    crate::frame::events::use_button(&mut s.input, true, true, true);
    s.frame();
}

/// **On a phone the rod is played a tap at a time, and the fish comes in.**
/// A tap throws, a tap on the dip strikes, and with the fish on a tap takes
/// the reel up and the next lets it off. A phone's tap is a press with no
/// release, and the use button used to read it as held for the rest of the
/// session: the first cast went out and nothing after it -- no strike, no
/// second cast -- ever reached the rod.
#[test]
fn on_glass_an_angler_taps_to_throw_taps_on_the_dip_to_strike_and_plays_the_fish_in_tap_by_tap() {
    use crate::logic::fishing::Phase;
    let mut s = Scenario::new();
    let pond = a_pond(&mut s);
    // **A long water, because a tap is the full throw** and there is no
    // shorter one on glass: a phone angler's float comes down a dozen blocks
    // and more from the bank, and over the pond the other scenarios use it
    // lands on the far grass.
    s.fill((pond.0, GROUND - 4, pond.1 + 9), (pond.0 + 8, GROUND, pond.1 + 20), t::BLOCK_WATER);
    s.stand_at(feet_on(pond.0 + 4, pond.1 - 3));
    s.give(t::BLOCK_FISHING_ROD, 1);
    s.give(t::BLOCK_WORM, 4);
    s.select(t::BLOCK_FISHING_ROD);
    let fish_before = s.inventory.count(t::BLOCK_RAW_FISH);
    for throw in 0..2 {
        s.look_at(DVec3::new(pond.0 as f64 + 4.5, GROUND as f64 + 0.9, pond.1 as f64 + 10.5));
        tap_on_glass(&mut s);
        // The wind-up goes on to the full throw by itself.
        s.until(3.0, |s| s.fishing_float.is_some());
        assert!(
            s.fishing_float.is_some(),
            "tap {} threw nothing: {:?}, heard {:?}, glass {} tapped {}",
            throw + 1,
            s.notice.as_ref().map(|n| &n.0),
            s.heard.iter().rev().filter(|m| matches!(m, ServerMessage::Line { .. } | ServerMessage::Notice { .. } | ServerMessage::Error(_))).take(4).collect::<Vec<_>>(),
            s.input.glass,
            s.input.use_tapped
        );
        let on = s.until(5.0, |s| s.fishing_float.is_some_and(|f| f.phase == Phase::Waiting));
        assert!(
            on,
            "the float never settled: {:?}, heard {:?}",
            s.fishing_float.map(|f| (f.at, f.phase)),
            s.heard.iter().rev().filter(|m| matches!(m, ServerMessage::Line { .. } | ServerMessage::Notice { .. })).take(4).collect::<Vec<_>>()
        );
        if throw == 0 {
            // In again with the modifier and a tap, and out again: the
            // second throw is the one a stuck button never let happen.
            s.hold(Action::Sprint);
            tap_on_glass(&mut s);
            s.release(Action::Sprint);
            assert!(s.until(3.0, |s| s.fishing_float.is_none()), "the modifier and a tap did not bring the line in");
            s.seconds(0.5);
        }
    }
    // The dip, and a tap.
    let mut dipped = false;
    for _ in 0..12 {
        let name = s.name.clone();
        s.server().hurry_bite(&name);
        if s.until(8.0, |s| s.fishing_float.is_some_and(|f| matches!(f.phase, Phase::Dipping | Phase::Taking))) {
            dipped = true;
            break;
        }
    }
    assert!(dipped, "the float never went under");
    tap_on_glass(&mut s);
    let hooked = s.until(2.0, |s| s.fishing_float.is_some_and(|f| f.phase == Phase::Fighting));
    assert!(hooked, "a tap on the dip did not hook the fish: {:?}", s.fishing_float.map(|f| f.phase));
    // Played by the gauge, a tap to take up and a tap to let off.
    let mut reeling = false;
    let mut frames = 0;
    while s.fishing_float.is_some() && frames < 60 * 120 {
        let strain = s.fishing_float.map_or(0.0, |f| f.strain);
        if (reeling && strain >= 0.5) || (!reeling && strain <= 0.25) {
            reeling = !reeling;
            tap_on_glass(&mut s);
        } else {
            s.frame();
        }
        frames += 1;
    }
    assert!(s.fishing_float.is_none(), "two minutes and the fish was still on");
    let caught = s.until(3.0, |s| s.inventory.count(t::BLOCK_RAW_FISH) > fish_before);
    assert!(caught, "the line came out with no fish: {:?}", s.notice.as_ref().map(|n| &n.0));
    no_corrections(&s);
}

/// **A throw held to its full strength stays in the water.** The rod lets go
/// by itself at the end of the wind-up -- the throw a player gets by simply
/// holding the button -- and from the bank of a lake that throw used to come
/// down sixteen and a half blocks off, past the line's own leash
/// (`fishing::CAST_HOLDS`), and the line was taken in the moment it landed.
#[test]
fn a_throw_held_to_full_strength_from_the_bank_of_a_lake_lands_and_stays_out() {
    use crate::logic::fishing::Phase;
    let mut s = Scenario::new();
    let pond = a_pond(&mut s);
    s.fill((pond.0, GROUND - 4, pond.1 + 9), (pond.0 + 8, GROUND, pond.1 + 20), t::BLOCK_WATER);
    s.stand_at(feet_on(pond.0 + 4, pond.1 - 3));
    s.give(t::BLOCK_FISHING_ROD, 1);
    s.give(t::BLOCK_WORM, 4);
    s.select(t::BLOCK_FISHING_ROD);
    s.look_at(DVec3::new(pond.0 as f64 + 4.5, GROUND as f64 + 0.9, pond.1 as f64 + 12.5));
    s.press_use(true);
    s.seconds(primitive_shared::fishing::CAST_CHARGE_SECONDS + 0.2);
    s.press_use(false);
    let landed = s.until(3.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Line { float: Some(_), .. })));
    assert!(landed, "the full throw never came down in the lake: {:?}", s.notice.as_ref().map(|n| &n.0));
    let at = s.heard.iter().find_map(|m| match m {
        ServerMessage::Line { float: Some(at), .. } => Some(*at),
        _ => None,
    });
    s.seconds(2.0);
    assert!(
        s.fishing_float.is_some_and(|f| matches!(f.phase, Phase::Waiting | Phase::Settling | Phase::Nibbling)),
        "a full throw that landed at {at:?} ({:.1} blocks from the feet {:?}) was taken in at once: {:?}",
        at.map_or(0.0, |a| (f64::from(a.0) + 0.5 - s.feet().x).hypot(f64::from(a.2) + 0.5 - s.feet().z)),
        s.feet(),
        s.heard.iter().rev().filter(|m| matches!(m, ServerMessage::Line { .. })).take(3).collect::<Vec<_>>()
    );
    no_corrections(&s);
}

// ---------------------------------------------------------------- the dairy

/// **Cheese made as cheese is made, every click the game's** (`dairy`): a
/// tame ewe with her lamb milked four times into one jug, the jug and a
/// bowl poured into a barrel, the lamb's stomach taken from what is left of
/// it and put in, the milk left half a day to set, the curd lifted out with
/// salt into young cheeses and the whey tipped away, and the young cheeses
/// kept a week in a cellar's air until they are cheese.
///
/// **Her day between milkings is put back by hand** (`keep_animal`): the
/// milking rule is a day's wait (`husbandry::MILK_EVERY_DAYS`), tested where
/// it lives, and four calendar days here would be four days of wolves at a
/// pen this scenario is not about.
#[test]
fn a_ewe_milked_into_a_jug_fills_a_barrel_that_rennet_sets_into_curd_salted_and_ripened_into_cheese() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let home = ((x0 + 4) as f32 + 0.5, (GROUND + 1) as f32, z as f32 + 0.5);
    s.stand_at(feet_on(x0, z));
    let ewe = s.server().spawn_animal(Species::Sheep, home).expect("no room for a ewe");
    let rested = Keeping { trust: 1.0, tame: true, home: Some(home), hunger: 0.0, condition: 1.0, since_milked: 5.0, ..Keeping::wild() };
    s.server().keep_animal(ewe, rested, None);
    let lamb = s.server().animal_gives_birth(ewe).expect("no lamb");
    assert!(
        s.until(3.0, |s| s.entities.contains_key(&ewe) && s.entities.contains_key(&lamb)),
        "the ewe and her lamb never reached the client"
    );

    // ---- four milkings into one jug ----
    s.give(t::BLOCK_JUG, 1);
    s.select(t::BLOCK_JUG);
    for n in 1..=primitive_shared::dairy::JUG_MILKINGS {
        let keep = s.server().animal_keeping(ewe).expect("she is kept");
        s.server().keep_animal(ewe, Keeping { since_milked: 5.0, ..keep }, None);
        beside(&mut s, ewe);
        click_on(&mut s, ewe);
        let filled = s.until(3.0, |s| s.inventory.count(primitive_shared::dairy::jug_of_milk(n)) == 1);
        assert!(filled, "milking {n} did not go into the jug: {:?}", notices(&s));
    }
    // A fifth is refused.
    s.heard.clear();
    let keep = s.server().animal_keeping(ewe).expect("she is kept");
    s.server().keep_animal(ewe, Keeping { since_milked: 5.0, ..keep }, None);
    click_on(&mut s, ewe);
    assert!(s.until(3.0, |s| told(s, Notice::JugFullOfMilk)), "a full jug was milked into: {:?}", notices(&s));

    // ---- into the barrel: the jug, and one bowl ----
    let barrel = (x0 + 1, GROUND + 1, z + 2);
    s.build(&[(barrel, t::BLOCK_BARREL)]);
    s.stand_at(feet_on(x0, z));
    let pour = |s: &mut Scenario, held: t::BlockId| {
        s.select(held);
        s.look_at_face(barrel, (0, 1, 0));
        s.use_aimed();
        s.frames(2);
    };
    let in_barrel = |s: &Scenario| s.chunks.block_at(barrel.0, barrel.1, barrel.2);
    pour(&mut s, t::BLOCK_JUG_MILK);
    assert!(
        s.until(3.0, |s| in_barrel(s).and_then(primitive_shared::dairy::level) == Some(4)),
        "the jug did not pour into the barrel: {:?} {:?}",
        s.server().block_at(barrel.0, barrel.1, barrel.2),
        notices(&s)
    );
    assert_eq!(s.inventory.count(t::BLOCK_JUG), 1, "the poured jug did not come back empty");
    s.give(t::BLOCK_BOWL_MILK, 1);
    pour(&mut s, t::BLOCK_BOWL_MILK);
    assert!(s.until(3.0, |s| in_barrel(s).and_then(primitive_shared::dairy::level) == Some(5)), "the bowl did not pour in: {:?}", notices(&s));
    assert_eq!(s.inventory.count(t::BLOCK_BOWL), 1, "the bowl was not given back");
    s.shot("dairy/barrel_of_milk");

    // ---- the rennet: the lamb's ----
    let at = server_sees(&s, lamb).expect("the lamb is gone");
    // Killed outright; what it leaves is laid when its fall is done
    // (`Herd::fell`), a young one's heap.
    s.server().kill_animal(lamb);
    s.stand_at((at.x - 1.0, f64::from(GROUND + 1), at.z));
    let heap = s.until(6.0, |s| s.in_view.iter().any(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { block, .. } if t::block_kind(block) == t::BLOCK_RENNET)));
    assert!(heap, "a lamb killed young left no rennet in its heap");
    s.pick_up_round(3.5);
    assert!(
        s.until(5.0, |s| s.inventory.count(t::BLOCK_RENNET) == 1),
        "a lamb killed young left no rennet to pick up: lying in view {:?}, the lamb was at {at:?}, the feet at {:?}",
        s.in_view
            .iter()
            .filter_map(|e| match e.kind {
                primitive_shared::protocol::EntityKind::Item { block, .. } => Some((t::block_name(block), e.x, e.y, e.z)),
                _ => None,
            })
            .collect::<Vec<_>>(),
        s.feet()
    );
    s.stand_at(feet_on(x0, z));
    s.heard.clear();
    pour(&mut s, t::BLOCK_RENNET);
    let setting = s.until(3.0, |s| in_barrel(s).map(t::block_kind) == Some(t::BLOCK_BARREL_RENNET));
    assert!(setting, "the rennet did not go in: {:?}", notices(&s));
    assert_eq!(s.inventory.count(t::BLOCK_RENNET), 0, "the rennet was not spent");
    // Setting: nothing comes out yet.
    s.give(t::BLOCK_SALT, 3);
    pour(&mut s, t::BLOCK_SALT);
    assert!(s.until(3.0, |s| told(s, Notice::MilkSetting)), "setting milk was not said to be setting: {:?}", notices(&s));

    // ---- half a day, and it has set ----
    let half_a_day = t::DEFAULT_DAY_SECONDS * primitive_shared::dairy::SETS_IN_DAYS;
    s.server().advance_growth(half_a_day * 1.5);
    let set = s.until(5.0, |s| in_barrel(s).map(t::block_kind) == Some(t::BLOCK_BARREL_CURD));
    assert!(set, "half a day did not set the milk: {:?}", s.server().block_at(barrel.0, barrel.1, barrel.2));
    s.shot("dairy/barrel_of_curd");

    // ---- the curd out with salt: five bowls is two cheeses, and whey ----
    for cheeses in 1..=2 {
        pour(&mut s, t::BLOCK_SALT);
        let took = s.until(3.0, |s| s.inventory.count(t::BLOCK_CURD) == cheeses);
        assert!(took, "the curd did not come out as young cheese {cheeses}: {:?}", notices(&s));
    }
    assert_eq!(s.inventory.count(t::BLOCK_SALT), 1, "a young cheese did not cost one salt");
    assert!(s.until(3.0, |s| in_barrel(s).map(t::block_kind) == Some(t::BLOCK_BARREL_WHEY)), "the last curd out did not leave whey");
    // A bare hand tips it, and the barrel is clean.
    let bare = (0..crate::logic::inventory::HOTBAR_SLOTS).find(|&i| s.inventory.block_in(i).is_none()).expect("an empty square");
    s.input.hotbar_slot = bare;
    s.send(ClientMessage::SelectSlot { slot: bare as u8 });
    s.frames(3);
    s.look_at_face(barrel, (0, 1, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| in_barrel(s) == Some(t::BLOCK_BARREL)), "the whey was not tipped out: {:?}", notices(&s));

    // ---- a week in a cellar's air, and not a step less ----
    let week = u64::from(primitive_shared::ferment::CURD_STEPS_IN_A_CELLAR) * u64::from(primitive_shared::ferment::STAGES);
    s.server().work_pack(week - 1, 8.0);
    s.frames(10);
    assert_eq!(s.inventory.count(t::BLOCK_CHEESE), 0, "a young cheese ripened before its week was out");
    s.server().work_pack(week, 8.0);
    assert!(s.until(3.0, |s| s.inventory.count(t::BLOCK_CHEESE) == 2), "a week in the cellar did not ripen the young cheeses");
    no_corrections(&s);
}
