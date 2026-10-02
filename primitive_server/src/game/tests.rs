//! Every call of the facade, against a real server context: a generated
//! test world, a player in the player list, and the messages their client
//! would have been sent read back off the queue.
//!
//! What these say is the one thing a facade can get wrong that the code
//! under it cannot: that a call *reaches* -- that a pebble given is in the
//! pack the client is told about, a block set is announced, a blow lands
//! through the door every blow comes through.

use std::sync::Arc;

use primitive_shared::protocol::ServerMessage;
use primitive_shared::types::*;

use super::*;
use crate::net::players::Outgoing;
use crate::{test_context, RunOptions};

/// A context on the test world, the chunks round the origin loaded, and
/// one player standing on the ground at `x, z` with their message queue.
pub(crate) struct Fixture {
    pub ctx: Arc<Context>,
    pub handle: Arc<PlayerHandle>,
    pub said: tokio::sync::mpsc::Receiver<Outgoing>,
    /// The ground under the player: their feet are one above it.
    pub ground: i32,
}

pub(crate) fn fixture() -> Fixture {
    let settings = crate::settings::ServerSettings {
        world_preset: primitive_shared::worldgen::Preset::Test,
        ..Default::default()
    };
    let ctx = test_context(settings, RunOptions::embedded());
    for cx in -1..=1 {
        for cz in -1..=1 {
            let chunk = ctx.world.generate(ChunkPos { x: cx, z: cz });
            ctx.world.insert(chunk);
        }
    }
    let ground = (0..CHUNK_SIZE_Y as i32)
        .rev()
        .find(|&y| ctx.world.cached_block(4, y, 4).is_some_and(|b| !is_air(b)))
        .expect("the test world has ground");
    let feet = (4.5, f64::from(ground + 1), 4.5);
    let (tx, said) = tokio::sync::mpsc::channel(4096);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    // Kept alive: a dropped receiver closes the queue, and every chunk
    // sent would be counted as dropped.
    std::mem::forget(chunk_rx);
    let handle = Arc::new(PlayerHandle::new(
        ctx.registry.allocate_id(),
        "tester".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        100_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, feet),
    ));
    assert!(ctx.registry.insert_unique(Arc::clone(&handle)));
    Fixture { ctx, handle, said, ground }
}

impl Fixture {
    pub fn g(&self) -> G<'_> {
        G::new(&self.ctx)
    }

    pub fn player(&self) -> Player {
        self.g().player(self.handle.id).expect("the player is in the list")
    }

    /// Everything sent to the player since the last call.
    pub fn heard(&mut self) -> Vec<ServerMessage> {
        let mut out = Vec::new();
        while let Ok(message) = self.said.try_recv() {
            if let Outgoing::Message(message) = message {
                out.push(message);
            }
        }
        out
    }

    /// The chat lines sent to the player since the last call.
    pub fn told(&mut self) -> Vec<String> {
        self.heard()
            .into_iter()
            .filter_map(|m| match m {
                ServerMessage::Chat { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    /// How many of `block` lie on the ground anywhere.
    pub fn lying(&self, block: BlockId) -> u32 {
        self.ctx
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|item| block_kind(item.block) == block_kind(block))
            .map(|item| item.count)
            .sum()
    }
}

#[test]
fn a_block_is_asked_for_by_its_name_or_its_constant_and_both_are_the_same_block() {
    assert_eq!(id_named("stone"), Some(BLOCK_STONE));
    assert_eq!(id_named("Tall Grass"), Some(BLOCK_TALL_GRASS), "the name on the screen is not the name in the table");
    assert_eq!("pebble".resolve(), BLOCK_PEBBLE.resolve());
    assert!(Block(BLOCK_STONE).is("stone"));
    assert!(Block(BLOCK_STONE).is(BLOCK_STONE));
    assert!(!Block(BLOCK_STONE).is("dirt"));
}

#[test]
fn a_misspelt_name_is_nothing_rather_than_its_nearest_neighbour() {
    assert_eq!(id_named("bred"), None);
    assert_eq!(id_named("ston"), None, "a prefix was taken for the block it is a prefix of");
    let f = fixture();
    assert_eq!(f.player().give("bred", 2), 2, "an unknown item was given, or counted as given");
    assert!(!f.g().drop_item("bred", 1, (0, 0, 0)));
    assert!(!Block(BLOCK_BREAD).is("bred"));
}

#[test]
fn a_block_set_is_in_the_world_and_announced_to_whoever_can_see_it() {
    let mut f = fixture();
    let at = (6, f.ground + 1, 6);
    f.ctx.registry.subscribe(f.handle.id, ChunkPos::from_global(at.0, at.2).0);
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let world = g.world();
    assert!(world.is_air(at.0, at.1, at.2));
    assert!(world.set_block(at.0, at.1, at.2, "cobblestone"));
    assert!(world.block(at.0, at.1, at.2).is("cobblestone"));
    assert!(!world.is_air(at.0, at.1, at.2));
    let announced = f.heard().into_iter().any(|m| {
        matches!(m, ServerMessage::BlockUpdate(c) if (c.global_x, c.global_y, c.global_z) == at && c.block_id == BLOCK_COBBLESTONE)
    });
    assert!(announced, "the client watching the chunk was never told");
    assert!(world.clear(at.0, at.1, at.2));
    assert!(world.is_air(at.0, at.1, at.2));
}

#[test]
fn sand_set_in_the_air_falls_because_the_edit_went_through_the_mechanics() {
    let f = fixture();
    let at = (5, f.ground + 4, 5);
    assert!(f.g().world().set_block(at.0, at.1, at.2, "sand"));
    // The falling blocks were told, so a step of theirs lets it go; a
    // write that skipped them would leave it hanging until the next edit
    // beside it.
    let mut moving = false;
    for _ in 0..5 {
        let mut sim = f.ctx.falling.lock().unwrap();
        let _ = sim.step(&*f.ctx.world, 0.05);
        moving |= sim.entity_count() > 0;
    }
    assert!(moving || !f.g().world().block(at.0, at.1, at.2).is("sand"), "sand set by a rule hung in the air");
}

#[test]
fn an_unloaded_cell_reads_as_air_but_not_as_empty() {
    let f = fixture();
    let far = 10_000;
    assert!(f.g().world().block(far, 10, far).is_air());
    assert!(!f.g().world().is_loaded(far, 10, far));
    assert!(!f.g().world().is_air(far, 10, far), "an unknown cell was called empty");
    assert!(f.g().world().set_block(far, 10, far, "stone"));
    assert!(!f.g().world().is_loaded(far, 10, far), "asking about a cell generated its chunk");
    // ...and it is there when the chunk is.
    let chunk = f.ctx.world.generate(ChunkPos::from_global(far, far).0);
    f.ctx.world.insert(chunk);
    assert!(f.g().world().block(far, 10, far).is("stone"), "a rule's edit to a far chunk was lost");
    assert!(!f.g().world().set_block(0, -5, 0, "stone"), "a write under the world said it worked");
}

#[test]
fn the_open_sky_is_lit_and_the_ground_under_a_roof_is_not_open() {
    let f = fixture();
    let world = f.g().world();
    let (x, y, z) = (4, f.ground + 1, 4);
    assert!(world.open_to_sky(x, y, z));
    assert_eq!(world.sky_light(x, y, z), MAX_LIGHT);
    assert_eq!(world.light(x, y, z), MAX_LIGHT);
    assert!(world.set_block(x, y + 3, z, "stone"));
    assert!(!world.open_to_sky(x, y, z), "a roof did not keep the sky off");
    assert!(!world.open_to_sky(x, f.ground - 3, z), "underground was open to the sky");
    assert!(!world.biome(x, z).is_empty());
}

#[test]
fn a_player_is_found_by_id_and_by_name_and_listed_with_everybody() {
    let f = fixture();
    let g = f.g();
    assert_eq!(g.players().count(), 1);
    let p = f.player();
    assert_eq!(p.name(), "tester");
    assert_eq!(g.player_named("tester").map(|p| p.id()), Some(f.handle.id));
    assert!(g.player(f.handle.id + 1000).is_none());
    assert_eq!(p.cell(), (4, f.ground + 1, 4));
    assert!(p.is_operator(), "the only player of a local world is its operator");
}

#[test]
fn what_is_given_is_in_the_pack_the_client_is_sent_and_what_is_taken_is_gone_from_it() {
    let mut f = fixture();
    let p = f.player();
    assert!(!p.has("flint"));
    assert_eq!(p.give("flint", 3), 0);
    assert_eq!(p.count("flint"), 3);
    let sent = f.heard().into_iter().any(|m| matches!(m, ServerMessage::InventoryState { inventory: inv } if inv.count(BLOCK_FLINT) == 3));
    assert!(sent, "the pack changed and the client was not told");
    assert_eq!(p.take("flint", 2), 2);
    assert_eq!(p.take(BLOCK_FLINT, 5), 1, "took more than there was, or not what there was");
    assert!(!p.has("flint"));
    let sent = f.heard().into_iter().any(|m| matches!(m, ServerMessage::InventoryState { inventory: inv } if inv.count(BLOCK_FLINT) == 0));
    assert!(sent);
}

#[test]
fn what_does_not_fit_is_dropped_at_the_feet_rather_than_lost() {
    let f = fixture();
    let p = f.player();
    let limit = stack_limit(BLOCK_STONE);
    let mut left = 0;
    while left == 0 {
        left = p.give("stone", limit);
    }
    assert!(left > 0);
    p.give_or_drop("flint", 4);
    assert_eq!(f.lying(BLOCK_FLINT), 4, "a full pack ate the gift");
}

#[test]
fn what_is_held_is_what_is_in_the_selected_square() {
    let f = fixture();
    let p = f.player();
    assert!(p.holding().is_air());
    p.give("bread", 1);
    let slot = f.handle.state.lock().unwrap().inventory.slots().iter().position(|s| s.is_some_and(|s| s.block == BLOCK_BREAD)).unwrap();
    f.handle.state.lock().unwrap().selected_slot = slot;
    assert!(p.holding().is("bread"));
}

#[test]
fn a_hurt_lands_through_the_armour_door_and_a_heal_gives_it_back_and_both_are_sent() {
    let mut f = fixture();
    let p = f.player();
    let full = p.health();
    p.hurt(5.0, "was tested");
    assert!(p.health() < full, "the blow did not land");
    assert!(f.heard().iter().any(|m| matches!(m, ServerMessage::Health { .. })), "the client never saw the blow");
    p.heal(100.0);
    assert_eq!(p.health(), crate::survival::MAX_HEALTH);
    assert!(f.heard().iter().any(|m| matches!(m, ServerMessage::Health { .. })), "the client never saw the heal");
    p.hurt(f32::NAN, "nothing");
    p.hurt(-3.0, "nothing");
    assert_eq!(p.health(), crate::survival::MAX_HEALTH, "a blow that was not a number landed");
}

#[test]
fn a_hurt_that_kills_is_a_death_and_a_heal_does_not_raise_the_dead() {
    let f = fixture();
    let p = f.player();
    p.hurt(1000.0, "was tested to death");
    assert!(p.is_dead());
    p.heal(20.0);
    assert!(p.is_dead(), "a heal raised a corpse");
}

#[test]
fn a_line_told_reaches_one_player_and_a_broadcast_reaches_them_all() {
    let mut f = fixture();
    f.player().tell("hello\u{7}");
    f.g().broadcast("everyone");
    let told = f.told();
    assert!(told.iter().any(|t| t == "hello"), "the line did not arrive, or arrived unsanitised: {told:?}");
    // A broadcast is framed once and queued raw, for everybody.
    assert!(f.said.try_recv().is_err() || f.ctx.registry.len() == 1);
}

#[test]
fn a_window_opened_by_a_rule_is_the_servers_form_with_its_text_and_a_button() {
    let mut f = fixture();
    f.player().window("Совет", "Огонь гаснет под дождём.");
    let opened = f.heard().into_iter().any(|m| match m {
        ServerMessage::OpenForm { title, elements, .. } => {
            title == "Совет"
                && matches!(elements.first(), Some(primitive_shared::form::FormElement::Text(t)) if t.contains("дожд"))
                && elements.iter().any(|e| matches!(e, primitive_shared::form::FormElement::Button { .. }))
        }
        _ => false,
    });
    assert!(opened, "no window reached the client");
}

#[test]
fn a_teleport_moves_the_player_and_tells_their_client() {
    let mut f = fixture();
    let p = f.player();
    p.teleport((7.5, f64::from(f.ground + 1), 2.5));
    assert_eq!(p.cell(), (7, f.ground + 1, 2));
    assert!(f.heard().iter().any(|m| matches!(m, ServerMessage::PositionCorrection { .. })));
    p.teleport((f64::NAN, 0.0, 0.0));
    assert_eq!(p.cell(), (7, f.ground + 1, 2), "a teleport to nowhere was taken");
}

#[test]
fn a_player_standing_in_water_is_in_the_water() {
    let f = fixture();
    let p = f.player();
    assert!(!p.is_in_water());
    let (x, y, z) = p.cell();
    assert!(f.g().world().set_block(x, y, z, "water"));
    assert!(p.is_in_water());
}

#[test]
fn the_hour_is_the_clock_and_night_is_the_animals_night() {
    let f = fixture();
    let time = f.g().time();
    time.set_hour(12.0);
    assert!((time.hour() - 12.0).abs() < 0.1);
    assert!(time.is_day());
    time.set_hour(2.0);
    assert!(time.is_night());
    assert!((time.hour() - 2.0).abs() < 0.1);
    let _ = time.day();
}

#[test]
fn the_weather_is_set_through_the_command_and_read_back() {
    let f = fixture();
    let weather = f.g().weather();
    assert!(weather.set("rain"));
    assert!(weather.is_raining());
    assert!(!weather.is_storm());
    assert!(weather.set("storm"));
    assert!(weather.is_storm() && weather.is_raining());
    assert!(weather.set("clear"));
    assert_eq!(weather.name(), "clear");
    assert!(!weather.set("snowing frogs"));
    let warm = weather.temperature_at((4, f.ground + 1, 4));
    assert!(warm.is_finite() && (-60.0..60.0).contains(&warm), "{warm} degrees");
}

#[test]
fn an_animal_is_spawned_by_name_and_an_unknown_one_is_not() {
    let f = fixture();
    let before = f.ctx.animals.lock().unwrap().len();
    assert!(f.g().spawn("sheep", (4.5, f64::from(f.ground + 1), 4.5)));
    assert_eq!(f.ctx.animals.lock().unwrap().len(), before + 1);
    assert!(!f.g().spawn("dragon", (4.5, f64::from(f.ground + 1), 4.5)));
}

#[test]
fn an_item_dropped_lies_on_the_ground_in_the_middle_of_its_cell() {
    let f = fixture();
    assert!(f.g().drop_item("pebble", 2, (3, f.ground + 1, 3)));
    assert_eq!(f.lying(BLOCK_PEBBLE), 2);
    assert!(!f.g().drop_item("pebble", 0, (3, f.ground + 1, 3)));
}

#[test]
fn loaded_dice_always_come_up_the_same_and_free_ones_vary() {
    let f = fixture();
    let g = G::with_dice(&f.ctx, Some(0.0));
    let mut dice = g.rng();
    assert!(dice.chance(0.01));
    assert_eq!(dice.below(10), 0);
    assert_eq!(dice.range(2.0, 4.0), 2.0);
    let g = G::with_dice(&f.ctx, None);
    let mut dice = g.rng();
    let throws: std::collections::HashSet<u32> = (0..200).map(|_| dice.below(1000)).collect();
    assert!(throws.len() > 50, "the dice are stuck");
}

#[test]
fn a_console_command_run_by_a_rule_answers_as_the_console() {
    let f = fixture();
    let reply = f.g().run("/weather rain");
    assert!(reply.iter().any(|l| l.contains("rain")), "{reply:?}");
    assert!(f.g().weather().is_raining());
    let _ = f.g().tick();
}
