//! Making things: whose hands and which fire a recipe is made with, and
//! the two stations where the server judges a moment in time -- the
//! anvil and the potter's wheel.
//!
//! The recipes are in `primitive_shared::crafting` and the stations'
//! rules in `primitive_shared::minigame`, which both sides read; what is
//! here is the part that cannot be shared: reach, the heat that is
//! actually burning near the player, materials, the clock, and the pack
//! the result lands in.

use crate::*;

/// What this player has burning within reach to work at.
///
/// What `crafting::Station` asks, answered against the server's own copy
/// of where the player is and its own map of what is alight. A client
/// that decided this for itself would be a client that smelts bronze in
/// a meadow.
///
/// The *kind* of each fire comes from the world rather than from the
/// fire map, which stores positions and fuel and has never needed to
/// know what it is burning in. One block lookup per nearby fire, on a
/// path taken once per craft.
pub(crate) fn heat_within_reach(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
) -> primitive_shared::crafting::Heat {
    use primitive_shared::types::{block_kind, BLOCK_BLOOMERY_LIT, BLOCK_KILN_LIT};
    let feet = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.position
    };
    let near: Vec<(i32, i32, i32)> = ctx
        .fires
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .within(primitive_shared::geometry::narrow(feet), primitive_shared::types::FIRE_WORKING_RANGE)
        .collect();
    let mut heat = primitive_shared::crafting::Heat::NONE;
    for (x, y, z) in near {
        match ctx.world.cached_block(x, y, z) {
            Some(block) if block_kind(block) == BLOCK_KILN_LIT => heat.kiln = true,
            Some(block) if block_kind(block) == BLOCK_BLOOMERY_LIT => heat.bloomery = true,
            // A cell the server has burning but cannot read is counted
            // as an ordinary fire rather than as nothing: the fire map
            // is the authority on *whether* something is alight, and
            // downgrading a kiln to a campfire refuses a craft where
            // guessing the other way would allow one.
            _ => heat.fire = true,
        }
    }
    // **The workshops are looked for in the world, not in a map.** A fire
    // map exists because fires burn down and have to be ticked; a bench
    // just stands there, and an index of benches would be one more thing
    // to keep in step with every block a player places or breaks, for a
    // question asked once per craft. A cube of cells the range across is
    // a few hundred cached lookups, and the same cube `fire_within_reach`
    // scans on the client -- centre of the cell, from the feet -- so a row
    // the menu offers is a row this allows.
    let range = primitive_shared::types::FIRE_WORKING_RANGE;
    let reach = range.ceil() as i32;
    let (fx, fy, fz) = (feet.0.floor() as i32, feet.1.floor() as i32, feet.2.floor() as i32);
    for dy in -reach..=reach {
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y, z) = (fx + dx, fy + dy, fz + dz);
                let Some(station) = ctx.world.cached_block(x, y, z).and_then(primitive_shared::crafting::Station::of_workshop)
                else {
                    continue;
                };
                // Widened through a generic rather than a cast, so the sum is the
                // same whether a position is kept in `f32` or in `f64`.
                fn wide<T: Into<f64>>(v: T) -> f64 {
                    v.into()
                }
                let (ox, oy, oz) = (f64::from(x) + 0.5 - wide(feet.0), f64::from(y) + 0.5 - wide(feet.1), f64::from(z) + 0.5 - wide(feet.2));
                if ox * ox + oy * oy + oz * oz <= f64::from(range * range) {
                    heat = heat.with_workshop(station);
                }
            }
        }
    }
    heat
}

/// Runs a recipe against a player's pack, up to `times`, and answers how
/// many came out.
///
/// **One path for both callers.** A player's `Craft` message and a mod's
/// `CraftingApi::craft` used to be able to diverge -- there was only
/// one, inline in the connection loop, and the mod API had no way in at
/// all -- and the day they diverged would be the day a mod could smelt
/// bronze in a meadow while a player could not. What is shared is the
/// whole of it: the fire is checked against the *server's* idea of where
/// the player is standing, `ItemCrafted` is asked first and may refuse,
/// and the new pack goes out.
///
/// `times` is bounded by the caller. The connection loop caps what a
/// client may ask for; a mod is native code in this process and is not
/// second-guessed, on the same reasoning `CoreApi::run_command` runs at
/// operator permission.
/// The state the player is in, as `quality` wants it.
///
/// **One place, because there are two benches.** The crafting screen and
/// the anvil both judge a piece out of the same person, and two readings
/// of "how tired are they" that drifted apart would be two mechanics
/// wearing one name. `accuracy` is `None` for every row that has no
/// marker to hit, which is nearly all of them.
pub(crate) fn maker_of(
    state: &net::players::PlayerRuntime,
    at_station: bool,
    tool: f32,
    accuracy: Option<f32>,
) -> primitive_shared::quality::Maker {
    primitive_shared::quality::Maker {
        fatigue: state.vitals.felt_fatigue(),
        comfort: state.vitals.comfort_level(),
        health: (state.vitals.health() / logic::survival::MAX_HEALTH).clamp(0.0, 1.0),
        // The bar the other way up: `nourishment_fraction` is 1 when full
        // and `Maker::hunger` is 1 when empty.
        hunger: 1.0 - state.vitals.nourishment_fraction(),
        at_station,
        tool,
        accuracy,
    }
}

pub(crate) fn craft_for(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    index: usize,
    times: u32,
) -> Crafts {
    use primitive_shared::crafting::{Attempt, Crafted};

    let Some(recipe) = primitive_shared::crafting::recipe(index) else {
        return Crafts::NONE;
    };
    // Whether there is a fire within reach, asked once before the loop
    // and with the player's own lock not yet taken -- `heat_within_reach`
    // takes the fires and then the player, and the reverse order here
    // would be the deadlock that only happens on a busy server.
    let heat = heat_within_reach(ctx, handle);
    // ...and the mods, asked once for the same reason: a hook fired per
    // repetition would be a hook fired sixty-four times for one click.
    if !item_crafted(ctx, handle.id, index, recipe.output.0, recipe.output.1) {
        return Crafts::NONE;
    }
    // ...and the owner's rules (`game::rules::may_craft`), after the mods and
    // only for a craft the game itself would run: a rule's reason shown for
    // what was really an empty pack or the wrong fire would be the wrong
    // words. Before anything is spent, with nothing locked. `told`, so the
    // caller does not say "cannot make that" over the rule's own reason.
    let ready = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        primitive_shared::crafting::feasibility(&state.inventory, recipe, heat).is_ready()
    };
    if ready {
        if let Some(why) = game::rules::may_craft(ctx, handle, recipe, times) {
            game::rules::tell_refused(handle, &why);
            return Crafts { told: true, ..Crafts::NONE };
        }
    }
    // **The knapping die, rolled here and nowhere else.** The recipe
    // table says how often a blow shatters the nodule (`Recipe::failure`)
    // and the pure `craft` is told the outcome rather than rolling it --
    // the shared crate has no random source, on purpose, because the
    // client has a copy of the table and a client that could roll would
    // be a client that could re-roll. One generator per click rather
    // than one per repetition: `from_clock` mixes a counter into the
    // nanoseconds, but sixty-four seeds taken in the same microsecond are
    // sixty-four seeds a step apart, and one stream is the honest shape.
    let mut dice = logic::rng::Rng::from_clock();
    let crafts = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **One judgement for the click, not one per repetition.** The
        // first cut rolled inside the loop, on the argument that eight
        // blades are eight separate things -- and they are, but two of
        // them at different qualities do not stack (`quality`), so a
        // click for sixty-four blades made sixty-four one-item stacks,
        // overflowed a forty-square pack and dropped the rest on the
        // floor. `knapping_on_the_server_shatters_some_of_the_flint`
        // counted eighty-seven blades where a hundred and thirty-five
        // blows had landed, which is how that was found.
        //
        // The honest reading is also the cheap one: a batch is one
        // sitting, by one person, in one state, with one hand. The roll
        // still varies from click to click, which is where the spread
        // was ever going to be felt.
        //
        // The maker is read once for the same reason, before anything is
        // spent: the tool this row is worked with wears as the batch goes
        // (`craft_made`), and re-reading would make the last blade of a
        // long run worse for work the same run did.
        let maker = maker_of(
            &state,
            !recipe.station.is_hearth(),
            primitive_shared::crafting::tool_goodness(&state.inventory, recipe),
            None,
        );
        let quality = maker.judge(dice.range(0.0, 1.0));
        let mut crafts = Crafts::NONE;
        for _ in 0..times {
            let attempt = if dice.chance(recipe.failure) {
                Attempt::Fails
            } else {
                Attempt::Succeeds
            };
            match primitive_shared::crafting::craft_made(
                &mut state.inventory,
                recipe,
                heat,
                attempt,
                quality,
            ) {
                Crafted::Made => crafts.made += 1,
                // A shattered nodule spent its flakes and the loop goes
                // on: the player asked for eight blades and the honest
                // answer to that is "here are the five that did not
                // break", not a stop at the first one that did.
                Crafted::Failed => crafts.failed += 1,
                Crafted::Refused => break,
            }
        }
        state.inventory_dirty |= crafts.ran() > 0;
        crafts
    };
    if crafts.ran() > 0 {
        send_inventory(handle);
        refresh_carried_weight(handle);
    }
    if crafts.made > 0 {
        game::rules::crafted(ctx, handle, recipe, crafts.made);
    }
    if crafts.failed > 0 {
        // Told in words, because the pack shows only that the flakes are
        // gone, and flakes that vanish without a blade look like a bug
        // rather than a bad blow. The same channel every other refusal
        // uses, so it lands in the same place on the screen.
        use primitive_shared::notice::{Notice, Said};
        if crafts.failed == 1 {
            handle.send(ServerMessage::Notice { what: Notice::FlintShattered });
        } else {
            handle.send(ServerMessage::Said {
                said: Said::new(Notice::FlintsShattered, &[crafts.failed]),
                to_log: false,
            });
        }
    }
    crafts
}

/// What a run of `craft_for` did: how many came out, and how many
/// attempts spent their flint on nothing.
///
/// Two numbers rather than the one this used to return, because the
/// callers ask different questions of them. The connection loop says
/// "cannot make that" only when *nothing ran* -- a click that shattered
/// a nodule ran, and telling the player it could not be made on top of
/// telling them it broke is two messages for one blow. A mod's
/// `CraftingApi::craft` reports what was *made*, and a shattered nodule
/// is not a thing made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Crafts {
    pub made: u32,
    pub failed: u32,
    /// Nothing ran, and the player has already been told why -- an owner's
    /// rule refused it (`game::rules::may_craft`) with words of its own.
    pub told: bool,
}

impl Crafts {
    pub const NONE: Crafts = Crafts { made: 0, failed: 0, told: false };

    /// Attempts that spent their inputs, whichever way they went.
    pub fn ran(self) -> u32 {
        self.made + self.failed
    }
}

// ---- the anvil and the potter's wheel ----
//
// **The screens the server has to be the judge of, and the only ones where
// what it is judging is a moment in time.** The rules are in
// `primitive_shared::minigame`, which both sides read; everything here is the
// part that cannot be shared -- reach, materials, the clock, and the pack.
//
// The shape is the chest's, deliberately: a player opens one station, the
// server remembers *which*, and every message after that carries no position.
// See `ClientMessage::OpenStation`.

/// A player standing at an anvil or a wheel, and the run on it.
pub struct StationSeat {
    /// The cell whose block was opened. Re-checked before a run begins,
    /// because a station can be broken -- possibly by somebody else -- while
    /// its screen is up.
    pub at: (i32, i32, i32),
    pub game: primitive_shared::minigame::Game,
    /// The width of the sweet spot this screen was opened with, from the
    /// hammer that was in the hand at the time. Kept rather than re-read, so
    /// a player cannot widen their own window by swapping to an iron hammer
    /// half way through a run -- and so the screen is scored by exactly the
    /// number it was drawn with.
    pub tolerance: f32,
    /// The job under way: which, when the server agreed to it, and the seed
    /// the sweet spots come out of.
    pub run: Option<(primitive_shared::minigame::Job, Instant, u32)>,
    /// The piece a sawhorse run is cutting, already paid for: what it is (in
    /// its wood), how many, and the boards of that wood a true cut hands
    /// back. See `crafting::begin_piece`.
    pub piece: Option<(primitive_shared::types::BlockId, u32, primitive_shared::types::BlockId)>,
    /// The tool on the honing stone: the slot it was in when the run began
    /// and its kind. **Checked again at the end**, so a player who swapped
    /// the axe for a pick half way through does not get the pick sharpened
    /// for the axe's run.
    pub honing: Option<(usize, primitive_shared::types::BlockId)>,
}

/// How long a run may sit unfinished before it is thrown away.
///
/// Twice the longest run there is, plus a minute for a player who opened the
/// screen and went to make tea. What it stops is the one abuse the clock rule
/// cannot: a client that begins a run, waits an hour and *then* sends a
/// perfect set of timings -- by then `Instant::elapsed` is an hour and every
/// claimed press is trivially "not ahead of the server". A run is a run; an
/// hour at a cooling bar is not.
pub(crate) const STATION_RUN_EXPIRES: Duration = Duration::from_secs(90);

/// A player asking to open the anvil or the wheel they are looking at.
pub(crate) fn open_station(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::minigame::{self, Game};
    let (position, held) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        (state.position, state.inventory.block_in(state.selected_slot))
    };
    let Some(game) = station_at(ctx, at) else {
        return;
    };
    if !within_station_reach(ctx, primitive_shared::geometry::narrow(position), at) {
        return;
    }
    // **A hammer in the hand is what makes an anvil an anvil.** Refused here
    // rather than at the first blow, because a screen that opens and then can
    // do nothing is a screen that reads as broken -- and the note says what to
    // go and get. The wheel asks for nothing: a potter works with their hands.
    if game == Game::Anvil && !held.is_some_and(minigame::is_hammer) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedHammerAtAnvil });
        return;
    }
    // ...and a saw is what makes a sawhorse one, for the same reason.
    if game == Game::Saw && !held.is_some_and(minigame::is_saw) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NeedSawAtSawhorse });
        return;
    }
    // **The stone sharpens what is in the hand**, so the hand has to hold an
    // edge. Asked at the door rather than at the first stroke, for the
    // anvil's reason.
    if game == Game::Whet && !held.is_some_and(primitive_shared::tools::takes_an_edge) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::HoldBladeToSharpen });
        return;
    }
    let tolerance = minigame::tolerance(match game {
        Game::Anvil | Game::Saw => held,
        Game::Wheel | Game::Whet => None,
    });
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.station = Some(StationSeat { at, game, tolerance, run: None, piece: None, honing: None });
    }
    handle.send(ServerMessage::StationOpen { game, tolerance });
}

/// Which game, if any, the cell at `at` is.
pub(crate) fn station_at(ctx: &Arc<Context>, at: (i32, i32, i32)) -> Option<primitive_shared::minigame::Game> {
    use primitive_shared::minigame::Game;
    use primitive_shared::types::{block_kind, BLOCK_ANVIL, BLOCK_HONING_STONE, BLOCK_POTTERS_WHEEL, BLOCK_SAWHORSE};
    match block_kind(ctx.world.cached_block(at.0, at.1, at.2)?) {
        BLOCK_ANVIL => Some(Game::Anvil),
        BLOCK_POTTERS_WHEEL => Some(Game::Wheel),
        BLOCK_SAWHORSE => Some(Game::Saw),
        BLOCK_HONING_STONE => Some(Game::Whet),
        _ => None,
    }
}

/// The chest's reach, asked of a station: a player who walked away from the
/// anvil is not working at it any more.
pub(crate) fn within_station_reach(ctx: &Arc<Context>, from: (f32, f32, f32), at: (i32, i32, i32)) -> bool {
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    let (dx, dy, dz) = (centre.0 - from.0, centre.1 - from.1, centre.2 - from.2);
    let distance_squared = dx * dx + dy * dy + dz * dz;
    distance_squared.is_finite() && distance_squared <= chest_reach(ctx).powi(2)
}

/// A player asking to start a job. The materials are spent here.
pub(crate) fn station_begin(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    job: primitive_shared::minigame::Job,
) {
    use primitive_shared::minigame::{outcome, Verdict};
    let (at, game, position) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        match state.station.as_ref() {
            // One run at a time. A second "begin" while a run is up is either
            // a double click or a client trying to pay once and score twice.
            Some(seat) if seat.run.is_none() => (seat.at, seat.game, state.position),
            _ => return,
        }
    };
    // **The station is still there and still in reach.** Both can have stopped
    // being true since the screen opened: the player walked off, or somebody
    // else broke the anvil out from under them.
    if job.game() != game
        || station_at(ctx, at) != Some(game)
        || !within_station_reach(ctx, primitive_shared::geometry::narrow(position), at)
    {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NotAtStation });
        return;
    }
    let seed = (logic::rng::Rng::from_clock().next_u64() >> 32) as u32;
    // **Nothing is sent from inside the player's lock.** Every refusal below
    // comes back out as a word and is spoken after it is let go, which is the
    // rule `open_chest` keeps and for its reason: a send that ever grew a lock
    // of its own would deadlock against this one, on a busy server, once.
    let refused = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut *state;
        if job == primitive_shared::minigame::Job::Hone {
            // **Nothing is spent at the stone**: the run works the blade in
            // the hand. A sharp one is refused rather than honed for nothing
            // -- the stone would take its metal and give back what it had.
            let slot = state.selected_slot;
            let held = state.inventory.block_in(slot);
            match held {
                Some(block) if primitive_shared::tools::takes_an_edge(block) => {
                    if primitive_shared::tools::blunt_step(block) == 0 {
                        Some(primitive_shared::notice::Notice::EdgeAlreadySharp)
                    } else {
                        if let Some(seat) = state.station.as_mut() {
                            seat.honing = Some((slot, primitive_shared::types::block_kind(block)));
                            seat.run = Some((job, Instant::now(), seed));
                        }
                        None
                    }
                }
                _ => Some(primitive_shared::notice::Notice::HoldBladeToSharpen),
            }
        } else if let Some(recipe) = job.recipe() {
            // **The row itself, run up to the moment of making** -- any
            // wood's boards, the room checked, all or nothing -- and the
            // piece lifted back off the bench until the cut is judged. The
            // sawhorse stands in for the joiner's bench for the pieces it
            // cuts: it is a second way to a chair, and one that asked for a
            // bench as well would be a toll on the first.
            use primitive_shared::crafting::{begin_piece, Heat, Station};
            match begin_piece(&mut state.inventory, recipe, Heat::NONE.with_workshop(Station::Bench)) {
                Some(piece) => {
                    state.inventory_dirty = true;
                    if let Some(seat) = state.station.as_mut() {
                        seat.piece = Some(piece);
                        seat.run = Some((job, Instant::now(), seed));
                    }
                    None
                }
                None => Some(primitive_shared::notice::Notice::ShortOfMaterials),
            }
        } else {
        let mut short = false;
        for &(block, amount) in job.inputs() {
            if state.inventory.count(block) < amount {
                short = true;
            }
        }
        if short {
            Some(primitive_shared::notice::Notice::ShortOfMaterials)
        } else {
        // **Room for the best the run could go, checked before a thing is
        // spent.** The crafting table's rule for the crafting table's reason:
        // taking the clay and then finding nowhere to put two pots would
        // destroy them, and "my blocks vanished" is the worst bug report there
        // is. See `crafting::feasibility`.
        let best = outcome(job, Verdict::Fine);
        let mut after = state.inventory.clone();
        for &(block, amount) in job.inputs() {
            after.take_exact(block, amount);
        }
        if best.made.is_some_and(|(block, count)| !after.has_room_for(block, count)) {
            Some(primitive_shared::notice::Notice::NoRoomForIt)
        } else {
            for &(block, amount) in job.inputs() {
                state.inventory.take_exact(block, amount);
            }
            state.inventory_dirty = true;
            // The clock starts when the server says so, and not a moment
            // earlier.
            if let Some(seat) = state.station.as_mut() {
                seat.run = Some((job, Instant::now(), seed));
            }
            None
        }
        }
        }
    };
    if let Some(what) = refused {
        handle.send(ServerMessage::Notice { what });
        return;
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
    handle.send(ServerMessage::StationBegun { seed });
}

/// A player handing in a whole run: the timing of every blow.
pub(crate) fn station_run(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, presses: Vec<u32>) {
    use primitive_shared::minigame::{self, Game};
    // **Bounded before it is read.** `presses` came off the wire as a `Vec`,
    // and the length check inside `judge` is a rule about the *game*; this one
    // is a rule about this process. A million-element run would be a
    // million-element allocation a client chose.
    if presses.len() > 16 {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NotARun });
        return;
    }
    let taken = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(seat) = state.station.as_mut() else {
            return;
        };
        seat.run.take().map(|run| (seat.game, seat.tolerance, run, seat.piece.take(), seat.honing.take()))
    };
    let Some((game, tolerance, (job, began, seed), piece, honing)) = taken else {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NothingOnAnvil });
        return;
    };
    let elapsed = began.elapsed();
    if elapsed > STATION_RUN_EXPIRES {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::PieceWentCold });
        return;
    }
    let elapsed_ms = elapsed.as_millis().min(u128::from(u32::MAX)) as u32;
    let accuracy = match minigame::judge(game, seed, tolerance, &presses, elapsed_ms) {
        Ok(accuracy) => accuracy,
        Err(refusal) => {
            // The materials stay spent. A refused run is a bar that was heated
            // and a lump that was wedged; what it is not is a free retry, or
            // every cheat in the book would be worth trying once.
            handle.send(ServerMessage::Notice { what: refusal.note() });
            return;
        }
    };
    let verdict = minigame::verdict(accuracy);
    let mut result = minigame::outcome(job, verdict);
    // **A sawhorse's piece is the one paid for at the start**, in the wood its
    // boards were, and the boards a cut hands back are that wood's too: the
    // table names oak (`minigame::joinery_outcome`), the pack does not.
    if let Some((made, count, boards)) = piece {
        use primitive_shared::types::{block_kind, BLOCK_PLANKS};
        result.made = result.made.map(|_| (made, count));
        for back in &mut result.back {
            if block_kind(back.0) == BLOCK_PLANKS {
                back.0 = boards;
            }
        }
    }
    // **What the pack has no room for falls at the player's feet.** The room
    // was checked when the run began, and a run is seconds long -- long
    // enough to walk over a heap and have the pack filled by it. Both adds
    // below used to drop what they could not place, and a fine run into a
    // full pack paid nothing: the clay spent, and the bowls nowhere.
    let mut no_room: Vec<(primitive_shared::types::BlockId, u32, u32)> = Vec::new();
    let feet = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **The stone works the blade that was on it**, in the slot it was
        // in, and only if it is still the same kind of tool. What the run
        // decided is how much metal the edge cost (`tools::hone_by`); the
        // result names the honed tool so the screen can say what it came to.
        if let Some((slot, kind)) = honing {
            let held = state.inventory.slots().get(slot).copied().flatten();
            if let Some(stack) = held.filter(|stack| primitive_shared::types::block_kind(stack.block) == kind) {
                let honed = primitive_shared::tools::hone_by(stack, verdict);
                state.inventory.take_from(slot, stack.count);
                let _ = state.inventory.put_in_slot(slot, honed);
                result.made = Some((honed.block, 1));
            }
        }
        if let Some((block, count)) = result.made.filter(|_| honing.is_none()) {
            // **The run is half of the piece and the smith is the other
            // half** (`quality::Maker::aim`). What the mini-game already
            // decided is *how much* comes out (`minigame::outcome`); what
            // it decides here is how good it is, together with how tired
            // and how comfortable the person swinging the hammer was.
            // Feeding the accuracy in rather than inventing a second
            // scale is the whole reason `Maker::accuracy` is an option.
            //
            // The hammer is the tool for an anvil job; a potter's hands
            // are the right hands, which is `1.0` and not zero -- see
            // `Maker::craft`.
            //
            // At the sawhorse the saw is the tool, and its edge counts as a
            // chisel's does at the bench (`crafting::tool_goodness`): a blunt
            // saw tears the fibres at the end of the cut.
            let held = state.inventory.slots().get(state.selected_slot).copied().flatten();
            let tool = match game {
                Game::Anvil => held.filter(|stack| minigame::is_hammer(stack.block)).map_or(0.0, |stack| {
                    0.75 * stack.condition() + 0.25 * stack.quality().fraction()
                }),
                Game::Saw => held.filter(|stack| minigame::is_saw(stack.block)).map_or(0.0, |stack| {
                    (0.75 * stack.condition() + 0.25 * stack.quality().fraction())
                        * primitive_shared::tools::edge_factor(stack.block)
                }),
                Game::Wheel | Game::Whet => 1.0,
            };
            let maker = maker_of(&state, true, tool, Some(accuracy));
            let quality = maker.judge(logic::rng::Rng::from_clock().range(0.0, 1.0));
            let word = if primitive_shared::quality::takes_quality(block) {
                primitive_shared::inventory::Stack::new(block, 0)
                    .with_quality(quality)
                    .damage
            } else {
                // A handful of nails is a handful of nails. See
                // `quality::takes_quality` for what marking them costs.
                0
            };
            let left = state.inventory.add_worn(block, count, word);
            if left > 0 {
                no_room.push((block, left, word));
            }
        }
        for &(block, amount) in &result.back {
            let left = state.inventory.add(block, amount);
            if left > 0 {
                no_room.push((block, left, 0));
            }
        }
        // **The hammer takes a blow's worth of wear, and more for a bad run.**
        // Worn from the selected slot, which is where the hand is: a player who
        // swapped tools mid-run wears whatever they swapped *to*, and that is
        // the honest answer -- the run was still scored by the head they
        // started with (`StationSeat::tolerance`), which is the half that could
        // have been cheated.
        //
        // A saw at the sawhorse the same way: a point of wear a piece, and
        // the edge dulls on that wear like any other (`wear_tool`).
        let worn_here = match game {
            Game::Anvil => Some(minigame::is_hammer as fn(primitive_shared::types::BlockId) -> bool),
            Game::Saw => Some(minigame::is_saw as fn(primitive_shared::types::BlockId) -> bool),
            Game::Wheel | Game::Whet => None,
        };
        if let Some(is_the_tool) = worn_here {
            let slot = state.selected_slot;
            if state.inventory.block_in(slot).is_some_and(is_the_tool) {
                for _ in 0..=result.extra_wear {
                    state.inventory.wear_tool(slot);
                }
            }
        }
        state.inventory_dirty = true;
        state.position
    };
    if !no_room.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for (block, count, word) in no_room {
            items.spawn_worn(block, count, word, (feet.0, feet.1 + 0.5, feet.2), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
    handle.send(ServerMessage::StationResult { verdict, made: result.made });
}

/// A player shutting the screen, or having it shut for them.
pub(crate) fn close_station(handle: &Arc<players::PlayerHandle>) {
    // A run abandoned with the screen is a run lost, materials and all. It has
    // to be: the alternative is a player who begins a job, sees the first
    // sweet spot land badly and closes the screen to get their bar back, which
    // would make the game a re-roll rather than a run.
    handle.state.lock().unwrap_or_else(|e| e.into_inner()).station = None;
}

/// The honest tool chain on the server: the knapping die, the resin
/// tap, the spear and the fibre a tuft gives -- through the calls a
/// player's click takes, with a real world and a real pack. The pure
/// rules are tested in `primitive_shared::crafting`; this is the doing.
#[cfg(test)]
#[path = "tool_chain_tests.rs"]
mod tool_chain_tests;

/// The anvil's and the wheel's round trip, played the way the client plays
/// it: `OpenStation`, `StationBegin`, the blows timed off `StationBegun`'s
/// seed, `StationRun`, and what comes back.
#[cfg(test)]
#[path = "station_round_trip_tests.rs"]
mod station_round_trip_tests;
