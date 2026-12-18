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

// ------------------------------------------------------------ rules that say no

/// The banner lines (`ServerMessage::Error`) sent to the player since the
/// last call: where a refusal's words go.
fn refusals(f: &mut Fixture) -> Vec<String> {
    f.heard()
        .into_iter()
        .filter_map(|m| match m {
            ServerMessage::Error(text) => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn the_first_rule_to_refuse_is_the_answer_and_the_ones_after_it_are_not_asked() {
    use std::sync::atomic::{AtomicU32, Ordering};
    let f = fixture();
    let asked = Arc::new(AtomicU32::new(0));
    let after = Arc::clone(&asked);
    rules::install(
        &f.ctx,
        On::with(move |on| {
            on.before_place(|_, _| allow());
            on.before_place(|_, e| if e.block.is("torch") { refuse("no torches") } else { allow() });
            let after = Arc::clone(&after);
            on.before_place(move |_, _| {
                after.fetch_add(1, Ordering::Relaxed);
                refuse("the third")
            });
        }),
    );
    let at = (4, f.ground + 1, 4);
    assert_eq!(rules::may_place(&f.ctx, &f.handle, at, BLOCK_TORCH).as_deref(), Some("no torches"));
    assert_eq!(asked.load(Ordering::Relaxed), 0, "a rule after the refusal was asked");
    assert_eq!(rules::may_place(&f.ctx, &f.handle, at, BLOCK_PLANKS).as_deref(), Some("the third"));
    rules::install(
        &f.ctx,
        On::with(|on| {
            on.before_place(|_, _| refuse("   "));
        }),
    );
    let blank = rules::may_place(&f.ctx, &f.handle, at, BLOCK_PLANKS);
    assert!(blank.is_some_and(|why| !why.trim().is_empty()), "an empty reason was a refusal nobody could read");
    rules::install(&f.ctx, On::new());
    assert_eq!(rules::may_place(&f.ctx, &f.handle, at, BLOCK_TORCH), None, "the game as it ships refused something");
}

#[test]
fn a_craft_a_rule_refuses_spends_nothing_and_the_player_is_told_the_rules_reason_and_not_the_games() {
    let mut f = fixture();
    let index = primitive_shared::crafting::RECIPES.iter().position(|r| r.name == "planks").expect("planks");
    f.player().give("log", 1);
    f.player().give("stone_axe", 1);
    rules::install(
        &f.ctx,
        On::with(|on| {
            on.before_craft(|_, e| if e.recipe == "planks" { refuse("Доски — только на верстаке") } else { allow() });
        }),
    );
    f.heard();
    let crafts = crate::craft_for(&f.ctx, &f.handle, index, 1);
    assert_eq!((crafts.made, crafts.told), (0, true));
    assert_eq!(f.player().count("log"), 1, "a refused craft spent its log");
    assert_eq!(refusals(&mut f), vec!["Доски — только на верстаке".to_string()]);
}

#[test]
fn a_craft_that_went_through_is_heard_with_everything_that_came_out() {
    let f = fixture();
    let index = primitive_shared::crafting::RECIPES.iter().position(|r| r.name == "planks").expect("planks");
    f.player().give("log", 2);
    f.player().give("stone_axe", 1);
    let made = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&made);
    rules::install(
        &f.ctx,
        On::with(move |on| {
            let seen = Arc::clone(&seen);
            on.crafted(move |_, e| seen.lock().unwrap().push((e.recipe, e.output.name(), e.count)));
        }),
    );
    let crafts = crate::craft_for(&f.ctx, &f.handle, index, 2);
    assert_eq!(crafts.made, 2);
    assert_eq!(*made.lock().unwrap(), vec![("planks", "planks", 8)]);
}

#[test]
fn a_recipe_switched_off_is_refused_with_its_words_and_switched_on_is_made_again() {
    let mut f = fixture();
    let index = primitive_shared::crafting::RECIPES.iter().position(|r| r.name == "planks").expect("planks");
    f.player().give("log", 1);
    f.player().give("stone_axe", 1);
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let planks = g.recipes().get("planks").expect("planks");
    assert_eq!(planks.inputs(), vec![("log", 1), ("stone_axe", 1)]);
    assert_eq!(planks.output(), ("planks", 4));
    assert_eq!(planks.station(), "hands");
    assert!(g.recipes().making("planks").iter().any(|r| r.name() == "planks"));
    assert!(g.recipes().get("plonks").is_none());

    assert!(g.recipes().disable("Planks", "Пока нельзя"));
    assert!(!g.recipes().is_enabled("planks"));
    f.heard();
    assert_eq!(crate::craft_for(&f.ctx, &f.handle, index, 1).made, 0);
    assert_eq!(refusals(&mut f), vec!["Пока нельзя".to_string()]);
    assert!(g.recipes().enable("planks"));
    assert!(g.recipes().is_enabled("planks"));
    assert_eq!(crate::craft_for(&f.ctx, &f.handle, index, 1).made, 1, "switched back on and still refused");
    assert!(!g.recipes().disable("plonks", "x"), "a recipe nobody knows was switched off");
}

#[test]
fn food_a_rule_refuses_stays_in_the_pack_and_the_player_is_told_why() {
    let mut f = fixture();
    rules::install(
        &f.ctx,
        On::with(|on| {
            on.before_eat(|_, e| if e.food.is("bread") { refuse("Хлеб — на праздник") } else { allow() });
        }),
    );
    f.handle.state.lock().unwrap().vitals.set_nourishment(0.0);
    f.player().give("bread", 1);
    let slot = f.player().inventory().slots().iter().position(|s| s.is_some_and(|(b, _)| b.is("bread"))).unwrap();
    f.heard();
    assert!(!crate::eat_from_slot(&f.ctx, &f.handle, slot), "refused bread was eaten");
    assert_eq!(f.player().count("bread"), 1);
    assert_eq!(refusals(&mut f), vec!["Хлеб — на праздник".to_string()]);
}

#[test]
fn a_blow_a_rule_refuses_leaves_the_animal_whole_and_one_it_allows_is_heard_landing() {
    let mut f = fixture();
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let sheep = g.animals().spawn("sheep", (5.5, f64::from(f.ground + 1), 4.5)).expect("no room for a sheep");
    let full = sheep.health().expect("alive");
    rules::install(
        &f.ctx,
        On::with(|on| {
            on.before_attack(|_, e| match &e.target {
                Target::Animal(a) if a.is("sheep") => refuse("Овец не бьют"),
                _ => allow(),
            });
        }),
    );
    f.heard();
    crate::attack_animal(&f.ctx, &f.handle, sheep.id(), None);
    assert_eq!(sheep.health(), Some(full), "a refused blow landed");
    assert_eq!(refusals(&mut f), vec!["Овец не бьют".to_string()]);

    let hurt = Arc::new(std::sync::Mutex::new(None));
    let seen = Arc::clone(&hurt);
    rules::install(
        &f.ctx,
        On::with(move |on| {
            let seen = Arc::clone(&seen);
            on.animal_hurt(move |_, e| *seen.lock().unwrap() = Some((e.animal.kind(), e.by.is_some(), e.damage > 0.0)));
        }),
    );
    f.handle.state.lock().unwrap().last_swing = None;
    crate::attack_animal(&f.ctx, &f.handle, sheep.id(), None);
    assert!(sheep.health().is_none_or(|h| h < full), "the allowed blow did not land");
    assert_eq!(*hurt.lock().unwrap(), Some(("sheep", true, true)));
}

// ------------------------------------------------------------ the newer events

#[test]
fn getting_out_of_a_bed_is_waking_and_getting_off_a_stool_is_not() {
    use std::sync::atomic::{AtomicU32, Ordering};
    let f = fixture();
    let woke = Arc::new(AtomicU32::new(0));
    let seen = Arc::clone(&woke);
    rules::install(
        &f.ctx,
        On::with(move |on| {
            let seen = Arc::clone(&seen);
            on.woke(move |_, _| {
                seen.fetch_add(1, Ordering::Relaxed);
            });
        }),
    );
    f.handle.state.lock().unwrap().sitting_on = Some((4, f.ground + 1, 4));
    crate::stand_up(&f.ctx, &f.handle, None);
    assert_eq!(woke.load(Ordering::Relaxed), 0, "getting off a stool was waking");
    f.handle.state.lock().unwrap().sleeping_in = Some((4, f.ground + 1, 4));
    crate::stand_up(&f.ctx, &f.handle, None);
    assert_eq!(woke.load(Ordering::Relaxed), 1);
}

#[test]
fn the_season_turning_is_heard_once_on_the_once_a_second_beat_and_not_on_the_first_look() {
    let f = fixture();
    let turned = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&turned);
    rules::install(
        &f.ctx,
        On::with(move |on| {
            let seen = Arc::clone(&seen);
            on.season_changed(move |_, e| seen.lock().unwrap().push((e.was, e.season)));
        }),
    );
    let tick = || crate::fire_plugin_hook(&f.ctx, "on_tick", vec![crate::plugins::Value::Int(20)], None);
    f.ctx.clock.set_world_days(0.0);
    let first = primitive_shared::season::Season::at(0.0);
    tick();
    tick();
    assert!(turned.lock().unwrap().is_empty(), "a season was announced that did not turn");
    let later = (1..2000)
        .map(|d| d as f32 * 0.5)
        .find(|&d| primitive_shared::season::Season::at(d) != first)
        .expect("the seasons never turn");
    f.ctx.clock.set_world_days(later);
    tick();
    tick();
    let next = primitive_shared::season::Season::at(later);
    assert_eq!(*turned.lock().unwrap(), vec![(first.name(), next.name())]);
}

#[test]
fn every_newer_event_point_reaches_its_rules() {
    use std::sync::atomic::{AtomicU32, Ordering};
    let f = fixture();
    let heard = Arc::new(AtomicU32::new(0));
    let h = Arc::clone(&heard);
    rules::install(
        &f.ctx,
        On::with(move |on| {
            let bit = |n: u32| {
                let h = Arc::clone(&h);
                move || {
                    h.fetch_or(1 << n, Ordering::Relaxed);
                }
            };
            let b = bit(0);
            on.player_moved_cell(move |_, e| {
                assert_ne!(e.from, e.to);
                b()
            });
            let b = bit(1);
            on.slept(move |_, _| b());
            let b = bit(2);
            on.fire_lit(move |_, e| {
                assert!(e.player.is_some());
                b()
            });
            let b = bit(3);
            on.animal_hurt(move |_, e| {
                assert!(e.killed && e.by.is_none());
                b()
            });
        }),
    );
    rules::moved_cell(&f.ctx, &f.handle, (0, 0, 0), (1, 0, 0));
    rules::slept(&f.ctx, &f.handle, (4, f.ground + 1, 4));
    rules::fire_lit(&f.ctx, Some(&f.handle), (4, f.ground + 1, 4));
    let ctx = Arc::clone(&f.ctx);
    let deer = G::new(&ctx).animals().spawn("deer", (6.5, f64::from(f.ground + 1), 6.5)).expect("no room for a deer");
    deer.kill();
    assert_eq!(heard.load(Ordering::Relaxed), 0b1111, "{:04b}", heard.load(Ordering::Relaxed));
}

// ------------------------------------------------------------ animals, plants, fire

#[test]
fn an_animal_is_found_asked_about_moved_tamed_hurt_and_killed_by_its_handle() {
    let f = fixture();
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let feet = f64::from(f.ground + 1);
    let sheep = g.animals().spawn("sheep", (5.5, feet, 5.5)).expect("no room for a sheep");
    assert!(g.animals().spawn("dragon", (5.5, feet, 5.5)).is_none());
    assert_eq!(sheep.kind(), "sheep");
    assert!(sheep.is("Sheep") && !sheep.is("deer"));
    assert!(g.animals().all().iter().any(|a| a.id() == sheep.id()));
    assert!(g.animals().near((5, f.ground + 1, 5), 3.0).iter().any(|a| a.id() == sheep.id()));
    assert!(g.animals().near((60, f.ground + 1, 60), 3.0).is_empty());
    assert_eq!(g.animals().get(sheep.id()).map(|a| a.id()), Some(sheep.id()));
    assert!(g.animals().count() >= 1);

    assert!(sheep.teleport((8.5, feet, 2.5)));
    let at = sheep.pos().expect("alive");
    assert!((at.x - 8.5).abs() < 0.01 && (at.z - 2.5).abs() < 0.01, "{at:?}");

    assert!(!sheep.is_tame());
    assert!(sheep.tame());
    assert!(sheep.is_tame());

    let full = sheep.health().expect("alive");
    sheep.hurt(1.0);
    assert!(sheep.health().expect("alive") < full);
    sheep.heal(100.0);
    assert_eq!(sheep.health(), Some(full), "a heal went past the species' health");
    sheep.kill();
    assert!(!sheep.is_alive());
    assert!(sheep.pos().is_none() && !sheep.teleport((0, 80, 0)) && !sheep.tame());
}

#[test]
fn a_frightened_sheep_runs_and_a_frightened_boar_stands() {
    let f = fixture();
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let feet = f64::from(f.ground + 1);
    let sheep = g.animals().spawn("sheep", (5.5, feet, 5.5)).expect("no room for a sheep");
    let boar = g.animals().spawn("boar", (2.5, feet, 2.5)).expect("no room for a boar");
    assert!(sheep.flee_from((4, f.ground + 1, 4)));
    assert!(f.ctx.animals.lock().unwrap().is_fleeing(sheep.id()));
    assert!(!boar.flee_from((4, f.ground + 1, 4)), "a boar was frightened off by a rule");
}

#[test]
fn a_sheep_is_not_frightened_away_from_a_point_that_is_not_a_number() {
    let f = fixture();
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let feet = f64::from(f.ground + 1);
    let sheep = g.animals().spawn("sheep", (5.5, feet, 5.5)).expect("no room for a sheep");
    assert!(!sheep.flee_from((f64::NAN, feet, 4.0)));
    assert!(!f.ctx.animals.lock().unwrap().is_fleeing(sheep.id()));
    let at = sheep.pos().expect("alive");
    assert!(at.x.is_finite() && at.y.is_finite() && at.z.is_finite());
}

#[test]
fn a_retired_recipe_is_not_said_to_be_on() {
    let f = fixture();
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let retired = primitive_shared::crafting::RECIPES
        .iter()
        .find(|r| primitive_shared::crafting::is_retired(r))
        .expect("the table keeps at least one retired row");
    assert!(g.recipes().get(retired.name).is_some(), "a retired row is still in the table");
    assert!(!g.recipes().is_enabled(retired.name), "{} is retired and said to be on", retired.name);
}

#[test]
fn a_crop_is_staged_grown_set_and_harvested_through_the_world() {
    let f = fixture();
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let (x, y, z) = (6, f.ground + 1, 3);
    assert!(g.world().set_block(x, y - 1, z, "farmland"));
    assert!(g.world().set_block(x, y, z, "seeds"));
    let plants = g.plants();
    assert_eq!(plants.stage(x, y, z), Some(Stage { now: 0, of: 2 }));
    assert!(plants.grow(x, y, z));
    assert!(g.world().block(x, y, z).is("wheat"));
    assert_eq!(plants.stage(x, y, z), Some(Stage { now: 1, of: 2 }));
    assert!(!plants.harvest(x, y, z), "green wheat was harvested");
    assert!(plants.set_stage(x, y, z, 2));
    assert!(plants.stage(x, y, z).is_some_and(Stage::is_ripe));
    assert!(!plants.grow(x, y, z), "ripe wheat grew");
    assert!(plants.set_stage(x, y, z, 0));
    assert!(g.world().block(x, y, z).is("seeds"), "set back to the start and it was {}", g.world().block(x, y, z).name());
    assert!(plants.set_stage(x, y, z, 2));
    let lying = f.ctx.items.lock().unwrap().iter().count();
    assert!(plants.harvest(x, y, z));
    assert!(!g.world().block(x, y, z).is("wheat_ripe"), "the harvest left the ripe wheat standing");
    assert!(f.ctx.items.lock().unwrap().iter().count() > lying, "a harvest dropped nothing");
    assert_eq!(plants.stage(x, y - 1, z), None, "farmland grows");
}

#[test]
fn a_campfire_is_lit_and_put_out_through_the_fires_and_announced() {
    let mut f = fixture();
    let ctx = Arc::clone(&f.ctx);
    let g = G::new(&ctx);
    let at = (5, f.ground + 1, 6);
    f.ctx.registry.subscribe(f.handle.id, ChunkPos::from_global(at.0, at.2).0);
    assert!(g.world().set_block(at.0, at.1, at.2, "campfire"));
    let fire = g.fire();
    assert!(!fire.is_burning(at.0, at.1, at.2));
    assert!(!fire.put_out(at.0, at.1, at.2), "a cold fire was put out");
    f.heard();
    assert!(fire.light(at.0, at.1, at.2));
    assert!(fire.is_burning(at.0, at.1, at.2));
    assert!(!fire.light(at.0, at.1, at.2), "a burning fire was lit again");
    let shown = f.heard().iter().any(|m| matches!(m, ServerMessage::BlockUpdate(c) if block_kind(c.block_id) == BLOCK_CAMPFIRE_LIT));
    assert!(shown, "the lit fire was never shown");
    assert!(fire.put_out(at.0, at.1, at.2));
    assert!(!fire.is_burning(at.0, at.1, at.2));
    assert!(g.world().block(at.0, at.1, at.2).is("campfire"));
    assert!(!fire.light(at.0, at.1 + 3, at.2), "air was lit");
}

// ------------------------------------------------------------ items, pack, body

#[test]
fn an_item_is_read_from_the_tables_the_game_decides_by() {
    let f = fixture();
    let items = f.g().items();
    let stone = items.get("stone").expect("stone");
    assert_eq!(stone.weight(), block_weight(BLOCK_STONE));
    assert!(stone.weight() > 0.0 && !stone.is_food() && stone.food_value().is_none() && !stone.is_tool());
    assert_eq!(stone.tier(), "hand");
    assert_eq!(stone.name(), "stone");
    assert!(!stone.name_en().is_empty());
    let bread = items.get("bread").expect("bread");
    assert!(bread.is_food() && bread.food_value().is_some_and(|v| v > 0.0));
    let pick = items.get("copper_pickaxe").expect("copper pickaxe");
    assert!(pick.is_tool() && pick.is_pickaxe() && !pick.is_axe());
    assert_eq!(pick.tier(), "copper");
    assert!(pick.durability().is_some_and(|d| d > 0));
    assert_eq!(pick.stack(), 1);
    assert!(items.get("copper_axe").is_some_and(|a| a.is_axe()));
    assert!(items.get("bred").is_none());
}

#[test]
fn the_pack_and_the_clothes_are_read_as_they_are_when_asked() {
    let f = fixture();
    let p = f.player();
    assert_eq!(p.inventory().first_empty(), Some(0));
    p.give("flint", 3);
    let pack = p.inventory();
    assert_eq!(pack.count("flint"), 3);
    assert_eq!(pack.first_empty(), Some(1));
    assert_eq!(pack.hotbar().len(), primitive_shared::inventory::HOTBAR_SLOTS);
    assert_eq!(pack.selected(), 0);
    assert!(matches!(pack.slots()[0], Some((b, 3)) if b.is("flint")));
    let worn = p.equipment();
    assert!(worn.worn("chest").is_air() && worn.worn("nose").is_air());
    assert_eq!(worn.all().len(), 7);
    assert!(worn.under("chest").is_air());
    assert!(!worn.wears("flint"));
}

#[test]
fn the_body_is_set_within_its_limits_and_the_client_is_sent_the_gauge() {
    let mut f = fixture();
    let body = f.player().body();
    f.heard();
    body.set_hunger(0.5);
    assert!((body.hunger() - 0.5).abs() < 0.01, "{}", body.hunger());
    let fed = f.heard().iter().any(|m| matches!(m, ServerMessage::Nourishment { .. }));
    assert!(fed, "the stomach changed and the client was not told");
    body.set_thirst(2.0);
    assert!((body.thirst() - 1.0).abs() < 0.01, "thirst past the end of the bar: {}", body.thirst());
    body.set_temperature(30.0);
    assert!((body.temperature() - 30.0).abs() < 0.01);
    body.set_wetness(0.75);
    assert!((body.wetness() - 0.75).abs() < 0.01);
    assert!((body.temperature() - 30.0).abs() < 0.01, "wetting the body changed its warmth");
    body.set_fatigue(0.25);
    assert!((body.fatigue() - 0.25).abs() < 0.01);
    let told = f.heard().iter().any(|m| matches!(m, ServerMessage::Body { .. }));
    assert!(told, "the body changed and the client was not told");
    body.set_hunger(f32::NAN);
    assert!((body.hunger() - 0.5).abs() < 0.01, "a hunger that was not a number was taken");
}
