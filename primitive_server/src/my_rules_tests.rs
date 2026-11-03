use primitive_shared::types::*;

use super::*;
use crate::game::tests::fixture;

#[test]
fn the_game_as_it_ships_has_no_rules_of_the_owners() {
    // The examples are off, and `rules` adds nothing else: a fresh
    // server is the game unchanged. If this goes red, somebody turned
    // the examples on, or wrote a rule into `rules` -- which is what the
    // file is for, so then this test is the one to change.
    assert!(On::with(rules).is_empty(), "the game ships with rules switched on");
}

#[test]
fn the_examples_switched_on_are_every_example() {
    let all = On::with(|on| {
        pebbles_from_stone(on);
        heal_command(on);
        cold_rain_at_night(on);
        extra_wool_from_sheep(on);
        bread_heals(on);
        stone_needs_a_pickaxe(on);
        night_berries_are_poison(on);
        campfire_scares_animals(on);
    });
    assert!(!all.is_empty());
}

#[test]
fn with_the_pickaxe_rule_rock_is_refused_to_a_bare_hand_and_allowed_to_a_pick() {
    let f = fixture();
    crate::game::rules::install(&f.ctx, On::with(stone_needs_a_pickaxe));
    let at = (4, f.ground, 4);
    let by_hand = crate::game::rules::may_break(&f.ctx, &f.handle, at, BLOCK_COBBLESTONE, None);
    assert_eq!(by_hand.as_deref(), Some("Камень руками не взять — нужна кирка."));
    let with_a_pick = crate::game::rules::may_break(&f.ctx, &f.handle, at, BLOCK_STONE, Some(BLOCK_COPPER_PICKAXE));
    assert_eq!(with_a_pick, None, "a pick was refused");
    let dirt = crate::game::rules::may_break(&f.ctx, &f.handle, at, BLOCK_DIRT, None);
    assert_eq!(dirt, None, "the rule refused something that is not rock");
}

#[test]
fn with_the_berry_rule_berries_eaten_at_night_hurt_and_parch_and_by_day_they_do_not() {
    let mut f = fixture();
    crate::game::rules::install(&f.ctx, On::with(night_berries_are_poison));
    let ctx = std::sync::Arc::clone(&f.ctx);
    let g = crate::game::G::new(&ctx);
    let p = f.player();
    let eat_berries = |f: &crate::game::tests::Fixture| {
        f.handle.state.lock().unwrap().vitals.set_nourishment(0.0);
        p.give("berries", 1);
        let slot = f.handle.state.lock().unwrap().inventory.slots().iter().position(|s| s.is_some_and(|s| s.block == BLOCK_BERRIES)).unwrap();
        assert!(crate::eat_from_slot(&f.ctx, &f.handle, slot), "the berries were not eaten");
    };
    g.time().set_hour(12.0);
    let (health, thirst) = (p.health(), p.body().thirst());
    eat_berries(&f);
    assert!(p.health() >= health - 0.01, "berries by day hurt");
    assert!((p.body().thirst() - thirst).abs() < 0.05, "berries by day parched");

    g.time().set_hour(1.0);
    f.told();
    let (health, thirst) = (p.health(), p.body().thirst());
    eat_berries(&f);
    assert!(p.health() < health, "berries at night did not hurt");
    assert!(p.body().thirst() > thirst + 0.1, "berries at night did not parch: {thirst} -> {}", p.body().thirst());
    assert!(f.told().iter().any(|t| t.contains("ядовит")));
}

#[test]
fn with_the_campfire_rule_a_fire_lit_sends_the_sheep_near_it_running_and_leaves_the_far_ones() {
    let f = fixture();
    crate::game::rules::install(&f.ctx, On::with(campfire_scares_animals));
    let ctx = std::sync::Arc::clone(&f.ctx);
    let g = crate::game::G::new(&ctx);
    let fire = (4, f.ground + 1, 4);
    assert!(g.world().set_block(fire.0, fire.1, fire.2, "campfire"));
    let near = g.animals().spawn("sheep", (7.5, f64::from(f.ground + 1), 4.5)).expect("no room for a sheep");
    let far = g.animals().spawn("sheep", (40.5, f64::from(f.ground + 1), 40.5)).expect("no room for a sheep");
    assert!(g.fire().light(fire.0, fire.1, fire.2), "the campfire would not light");
    assert!(f.ctx.animals.lock().unwrap().is_fleeing(near.id()), "the sheep beside the fire did not run");
    assert!(!f.ctx.animals.lock().unwrap().is_fleeing(far.id()), "a sheep forty blocks off ran from the fire");
}


#[test]
fn with_the_pebble_rule_a_broken_stone_drops_a_pebble_when_the_dice_say_so() {
    let f = fixture();
    let at = (4, f.ground, 4);
    crate::game::rules::install(&f.ctx, On::with(pebbles_from_stone).loaded_dice(0.0));
    crate::game::rules::edited(&f.ctx, &f.handle, at, BLOCK_STONE, BLOCK_AIR);
    assert_eq!(f.lying(BLOCK_PEBBLE), 1, "a stone broken with the dice at zero dropped no pebble");

    crate::game::rules::install(&f.ctx, On::with(pebbles_from_stone).loaded_dice(0.9));
    crate::game::rules::edited(&f.ctx, &f.handle, at, BLOCK_STONE, BLOCK_AIR);
    assert_eq!(f.lying(BLOCK_PEBBLE), 1, "three times in four is not every time");

    crate::game::rules::install(&f.ctx, On::with(pebbles_from_stone).loaded_dice(0.0));
    crate::game::rules::edited(&f.ctx, &f.handle, at, BLOCK_DIRT, BLOCK_AIR);
    crate::game::rules::edited(&f.ctx, &f.handle, at, BLOCK_AIR, BLOCK_STONE);
    assert_eq!(f.lying(BLOCK_PEBBLE), 1, "dirt broken, or stone placed, gave a pebble");
}

#[test]
fn with_the_heal_rule_an_operator_typing_heal_is_healed_and_told() {
    let mut f = fixture();
    crate::game::rules::install(&f.ctx, On::with(heal_command));
    let p = f.player();
    p.hurt(8.0, "was tested");
    let hurt = p.health();
    f.told();
    // The chat's own path: an unknown command, offered to the rules.
    let reply = crate::run_command(&f.ctx, "/heal 2", crate::commands::Permission::Player, Some(p.id()));
    assert!(reply.is_empty(), "the command was called unknown: {reply:?}");
    assert!((p.health() - (hurt + 2.0)).abs() < 0.01, "{} after /heal 2 from {hurt}", p.health());
    crate::run_command(&f.ctx, "/heal", crate::commands::Permission::Player, Some(p.id()));
    assert_eq!(p.health(), crate::survival::MAX_HEALTH);
    assert!(f.told().iter().any(|t| t.starts_with("Здоровье")));
}

#[test]
fn with_the_heal_rule_a_player_who_is_not_an_operator_is_refused() {
    let settings = crate::settings::ServerSettings {
        world_preset: primitive_shared::worldgen::Preset::Test,
        ..Default::default()
    };
    // A shared server, where nobody is an operator until made one.
    let ctx = crate::test_context(settings, crate::RunOptions::standalone());
    let mut f = fixture();
    f.ctx = ctx;
    assert!(f.ctx.registry.insert_unique(std::sync::Arc::clone(&f.handle)));
    crate::game::rules::install(&f.ctx, On::with(heal_command));
    let p = f.player();
    p.hurt(8.0, "was tested");
    let hurt = p.health();
    crate::run_command(&f.ctx, "/heal", crate::commands::Permission::Player, Some(p.id()));
    assert_eq!(p.health(), hurt, "a player healed themselves with an operator's command");
    assert!(f.told().iter().any(|t| t.contains("оператор")));
}

#[test]
fn without_the_heal_rule_heal_is_an_unknown_command() {
    let f = fixture();
    let reply = crate::run_command(&f.ctx, "/heal", crate::commands::Permission::Player, Some(f.handle.id));
    assert!(!reply.is_empty(), "a rule's command answered with the rule switched off");
}

#[test]
fn with_the_rain_rule_a_player_out_in_the_night_rain_is_chilled_and_one_under_a_roof_is_not() {
    let mut f = fixture();
    crate::game::rules::install(&f.ctx, On::with(cold_rain_at_night).loaded_dice(0.0));
    let ctx = std::sync::Arc::clone(&f.ctx);
    let g = crate::game::G::new(&ctx);
    g.weather().set("rain");
    g.time().set_hour(1.0);
    let p = f.player();
    let full = p.health();
    f.told();
    // The plugins' once-a-second tick, exactly as the tick loop fires it.
    crate::fire_plugin_hook(&f.ctx, "on_tick", vec![crate::plugins::Value::Int(20)], None);
    assert!(p.health() < full, "out in the night rain and not chilled");
    assert!(!f.told().is_empty());

    let chilled = p.health();
    let (x, y, z) = p.cell();
    assert!(g.world().set_block(x, y + 3, z, "planks"));
    crate::fire_plugin_hook(&f.ctx, "on_tick", vec![crate::plugins::Value::Int(40)], None);
    assert_eq!(p.health(), chilled, "chilled under a roof");

    assert!(g.world().clear(x, y + 3, z));
    g.time().set_hour(12.0);
    crate::fire_plugin_hook(&f.ctx, "on_tick", vec![crate::plugins::Value::Int(60)], None);
    assert_eq!(p.health(), chilled, "chilled by the rain at noon");
}

#[test]
fn with_the_wool_rule_a_dead_sheep_leaves_one_more_wool_and_a_dead_deer_does_not() {
    let f = fixture();
    let at = (4.5, f.ground as f32 + 1.0, 4.5);
    let death = |species| crate::animals::Death { species, at, growth: 0.0, shorn: false, yaw: 0.0, body: None };
    use primitive_shared::animals::Species;
    // A lamb, so its drops are a heap on the floor rather than a
    // carcass block, and the wool can be counted where it lies.
    crate::lay_carcass(&f.ctx, death(Species::Sheep));
    let without = f.lying(BLOCK_WOOL);
    crate::game::rules::install(&f.ctx, On::with(extra_wool_from_sheep));
    crate::lay_carcass(&f.ctx, death(Species::Sheep));
    assert_eq!(f.lying(BLOCK_WOOL), without * 2 + 1, "the rule's wool is not on the floor");
    crate::lay_carcass(&f.ctx, death(Species::Deer));
    assert_eq!(f.lying(BLOCK_WOOL), without * 2 + 1, "a deer left wool");
}

#[test]
fn with_the_bread_rule_bread_eaten_heals_and_an_apple_does_not() {
    let mut f = fixture();
    crate::game::rules::install(&f.ctx, On::with(bread_heals));
    let p = f.player();
    p.hurt(6.0, "was tested");
    f.handle.state.lock().unwrap().vitals.set_nourishment(0.0);
    let before = p.health();
    p.give("bread", 1);
    let slot = f.handle.state.lock().unwrap().inventory.slots().iter().position(|s| s.is_some_and(|s| s.block == BLOCK_BREAD)).unwrap();
    f.told();
    assert!(crate::eat_from_slot(&f.ctx, &f.handle, slot), "the bread was not eaten");
    assert!(p.health() >= before + 1.0 - 0.01, "{} from {before}", p.health());
    assert!(f.told().iter().any(|t| t.contains("хлеб")));
}

#[test]
fn a_rule_that_sets_itself_off_is_stopped_rather_than_overflowing_the_stack() {
    let f = fixture();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = std::sync::Arc::clone(&calls);
    crate::game::rules::install(
        &f.ctx,
        On::with(move |on| {
            let counted = std::sync::Arc::clone(&counted);
            on.player_hurt(move |_g, e| {
                counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                e.player.hurt(0.1, "hurt again");
            });
        }),
    );
    f.player().hurt(0.1, "the first blow");
    let n = calls.load(std::sync::atomic::Ordering::Relaxed);
    assert!((1..=8).contains(&n), "{n} calls");
}

#[test]
fn every_event_point_reaches_its_rules() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    let mut f = fixture();
    let heard = Arc::new(AtomicU32::new(0));
    let h = Arc::clone(&heard);
    crate::game::rules::install(
        &f.ctx,
        On::with(move |on| {
            let bit = |n: u32| {
                let h = Arc::clone(&h);
                move || {
                    h.fetch_or(1 << n, Ordering::Relaxed);
                }
            };
            let b = bit(0);
            on.block_placed(move |_, _| b());
            let b = bit(1);
            on.player_joined(move |_, _| b());
            let b = bit(2);
            on.player_left(move |_, e| {
                assert_eq!(e.name, "tester");
                b()
            });
            let b = bit(3);
            on.drank(move |_, _| b());
            let b = bit(4);
            on.player_died(move |_, _| b());
            let b = bit(5);
            on.right_click_block(move |_, e| {
                assert!(e.block.is("stone"));
                b()
            });
            let b = bit(6);
            on.chat(move |_, e| {
                assert_eq!(e.text, "hi");
                b()
            });
            let b = bit(7);
            on.every_tick(move |_| b());
        }),
    );
    let id = crate::plugins::Value::Int(f.handle.id as i64);
    let name = crate::plugins::Value::Text("tester".into());
    crate::game::rules::edited(&f.ctx, &f.handle, (4, f.ground + 1, 4), BLOCK_AIR, BLOCK_STONE);
    crate::fire_plugin_hook(&f.ctx, "on_join", vec![id.clone(), name.clone()], None);
    crate::fire_plugin_hook(&f.ctx, "on_leave", vec![id.clone(), name.clone()], None);
    crate::fire_plugin_hook(&f.ctx, "on_drink", vec![id.clone()], None);
    crate::fire_plugin_hook(&f.ctx, "on_chat", vec![id.clone(), crate::plugins::Value::Text("hi".into())], None);
    crate::game::rules::right_clicked(&f.ctx, &f.handle, (4, f.ground, 4), BLOCK_STONE);
    crate::game::rules::tick(&f.ctx);
    f.player().hurt(1000.0, "was tested");
    f.heard();
    assert_eq!(heard.load(Ordering::Relaxed), 0xFF, "{:08b}", heard.load(Ordering::Relaxed));
}
