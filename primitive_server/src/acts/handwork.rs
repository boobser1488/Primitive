//! Work by hand at a piece, cell by cell: a knife at a hide frame
//! (`primitive_shared::scraping`, on `primitive_shared::handwork`).
//!
//! **The station's shape** (`crafting`'s anvil): the player opens one piece,
//! the server remembers which and when, and the one message that follows --
//! every stroke of the work -- is replayed against the server's own clock
//! with the shared rules. What lives here is what cannot be shared: the
//! reach, the knife, the skin on the frame, the clock, the pack.
//!
//! ## Where the skin is while it is worked
//!
//! **On the frame**, from the moment the work opens. A skin in the pack is
//! laced into an empty frame first, so everybody near sees a skin in it and
//! somebody working at it (`digging_until`, which a watcher draws as a hand
//! working what it holds). The judgement replaces that skin at the end: the
//! same skin, its word carrying how well it was scraped (`quality`), or cord
//! in the pack where a skin torn past saving was.
//!
//! **A frame is worked by one person** ([`frame_in_use`]): two players at one
//! hide would be two replays of two runs over one piece, and only one of them
//! could be what happened to it.
//!
//! ## A sitting that is never handed in
//!
//! A client that disconnects, dies or simply never sends `WorkDone` leaves
//! the skin on the frame **as it was laced, unjudged** -- an unscraped skin,
//! which cures into the frame's old one leather. That is a cheat's retry: tear
//! a hole, pull the plug, scrape again. It is accepted, written down, and
//! priced: the retry costs the sitting and the knife's point of wear, it can
//! only ever reach the hide the honest player gets on the first try, and the
//! alternative -- judging an unreported sitting as ruined -- takes a hide off
//! every player whose connection dropped at the frame.

use crate::*;
use primitive_shared::handwork::{self, Stroke, Work};
use primitive_shared::scraping;
use primitive_shared::types::BlockId;

/// A player at a piece of handwork, and the work on it.
pub struct WorkSeat {
    /// The frame. Checked again at the end: it can be broken under the work.
    pub at: (i32, i32, i32),
    pub work: Work,
    pub seed: u32,
    /// The skin on the frame, as it was laced: what the end looks for there.
    pub skin: BlockId,
    /// The knife's slip, decided from the knife the work began with and
    /// carried -- `StationSeat::tolerance`'s argument.
    pub slip: f32,
    pub began: Instant,
    /// When a blow knocked the knife off, in milliseconds of the work.
    /// Strokes after it are not work (`ServerMessage::WorkInterrupted`).
    pub knocked: Option<u32>,
}

/// How long a sitting may stay unreported before it is no longer judged.
///
/// The skin's whole working time, and half a minute for a slow connection
/// and a player looking at the result. Past it the work is refused as work on
/// a stiff skin: what this stops is the client that opens the work, takes an
/// hour working out a perfect run, and *then* sends it -- by then the server's
/// clock no longer catches anything (`StationRun`'s `STATION_RUN_EXPIRES`).
pub(crate) const WORK_EXPIRES: Duration = Duration::from_millis(scraping::WORK_MS as u64 + 30_000);

/// Milliseconds since `began`, saturating.
fn ms_since(began: Instant) -> u32 {
    began.elapsed().as_millis().min(u128::from(u32::MAX)) as u32
}

/// Is somebody other than `me` working at the frame at `at`?
///
/// Asked of every player in turn, each lock taken and let go, never two at
/// once -- `broadcast_chest_state`'s pattern. A sitting past [`WORK_EXPIRES`]
/// is a player who walked off without a word and holds nothing.
fn frame_in_use(ctx: &Arc<Context>, me: PlayerId, at: (i32, i32, i32)) -> bool {
    ctx.registry.handles().iter().filter(|handle| handle.id != me).any(|handle| {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.work.as_ref().is_some_and(|seat| seat.at == at && seat.began.elapsed() < WORK_EXPIRES)
    })
}

/// Is the block at `at` a hide frame?
fn is_frame(ctx: &Arc<Context>, at: (i32, i32, i32)) -> bool {
    ctx.world
        .cached_block(at.0, at.1, at.2)
        .is_some_and(|block| primitive_shared::rack::Trade::of(block) == Some(primitive_shared::rack::Trade::Skins))
}

/// A player asking to work the frame at `at` with the knife in their hand.
pub(crate) fn open_work(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    use primitive_shared::notice::Notice;
    use primitive_shared::rack::HIDE_SLOT;
    let _gate = ctx.handwork_gate.lock().unwrap_or_else(|e| e.into_inner());
    let (position, knife, busy) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // A lost hand-in must not lock the player's next frame until logout.
        if state.work.as_ref().is_some_and(|seat| seat.began.elapsed() >= WORK_EXPIRES) {
            state.work = None;
        }
        if state.vitals.is_dead() {
            return;
        }
        let held = state.inventory.slots().get(state.selected_slot).copied().flatten();
        (state.position, held, state.work.is_some() || state.station.is_some())
    };
    if busy || !is_frame(ctx, at) || !within_station_reach(ctx, primitive_shared::geometry::narrow(position), at) {
        return;
    }
    // **A knife in the hand is what makes a frame a place to scrape.** The
    // client only asks with one (`frame::gestures`); a client that asks
    // without is answered with nothing.
    let Some(knife) = knife.filter(|stack| primitive_shared::types::is_knife(stack.block)) else {
        return;
    };
    if frame_in_use(ctx, handle.id, at) {
        handle.send(ServerMessage::Notice { what: Notice::FrameInUse });
        return;
    }
    // ---- which skin ----
    //
    // The one on the frame if there is one; a fresh one out of the pack if the
    // frame is bare. One at a time, and never one already scraped: a skin's
    // word holds one judgement, and a second sitting over a scraped skin
    // would be a re-roll of the first.
    let on_frame = {
        let chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.contents(at).slots().get(HIDE_SLOT).copied().flatten()
    };
    let skin = match on_frame {
        Some(stack) if !scraping::is_skin(stack.block) || stack.count > 1 => {
            handle.send(ServerMessage::Notice { what: Notice::OneSkinToScrape });
            return;
        }
        Some(stack) if stack.quality().is_marked() => {
            handle.send(ServerMessage::Notice { what: Notice::SkinAlreadyScraped });
            return;
        }
        Some(stack) => stack.block,
        None => {
            // Out of the pack and onto the frame, the pack first: a skin
            // taken and then refused by the frame goes straight back.
            let taken = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let slot = state.inventory.slots().iter().position(|stack| {
                    stack.is_some_and(|stack| scraping::is_skin(stack.block) && !stack.quality().is_marked())
                });
                slot.and_then(|slot| {
                    let block = state.inventory.block_in(slot)?;
                    (state.inventory.take_from(slot, 1) == 1).then_some(block)
                })
            };
            let Some(block) = taken else {
                handle.send(ServerMessage::Notice { what: Notice::NoSkinToScrape });
                return;
            };
            let laced = {
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                chests
                    .edit_standing(
                        at,
                        || is_frame(ctx, at),
                        |contents| {
                            contents.block_in(HIDE_SLOT).is_none()
                                && contents.put_in_slot(HIDE_SLOT, primitive_shared::inventory::Stack::new(block, 1)).is_none()
                        },
                    )
                    .unwrap_or(false)
            };
            if !laced {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let left = state.inventory.add(block, 1);
                drop(state);
                if left > 0 {
                    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
                    let feet = position;
                    items.spawn_worn(block, left, 0, (feet.0, feet.1 + 0.5, feet.2), (0.0, 0.0, 0.0), None, Instant::now());
                }
                send_inventory(handle);
                return;
            }
            handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
            send_inventory(handle);
            refresh_carried_weight(handle);
            refresh_rack_block(ctx, at);
            broadcast_chest_state(ctx, at);
            block
        }
    };
    let seed = (logic::rng::Rng::from_clock().next_u64() >> 32) as u32;
    let slip = scraping::knife_slip(Some(knife));
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        state.work = Some(WorkSeat { at, work: Work::Scrape, seed, skin, slip, began: now, knocked: None });
        // **Seen working by everybody near**: the hand working what it holds,
        // for as long as the skin is workable. Cleared when the work ends.
        state.digging_until = Some(now + WORK_EXPIRES);
    }
    handle.send(ServerMessage::WorkOpen { work: Work::Scrape, seed, skin, slip });
}

/// A blow heavy enough to knock the knife off the hide landed on this player
/// (`scraping::INTERRUPTS_FROM`, asked in `strike_player_aimed`): the work
/// stops where it is, and the client is asked to hand it in.
pub(crate) fn interrupt_work(handle: &Arc<players::PlayerHandle>) {
    let knocked = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        match state.work.as_mut() {
            Some(seat) if seat.knocked.is_none() => {
                seat.knocked = Some(ms_since(seat.began));
                true
            }
            _ => false,
        }
    };
    if knocked {
        handle.send(ServerMessage::WorkInterrupted);
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::KnockedOffTheHide });
    }
}

/// The work handed in: replayed, judged, and the skin on the frame replaced
/// with what it came to.
pub(crate) fn work_done(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, mut strokes: Vec<Stroke>) {
    use primitive_shared::notice::Notice;
    use primitive_shared::scraping::Ending;
    let _gate = ctx.handwork_gate.lock().unwrap_or_else(|e| e.into_inner());
    let Some(seat) = ({
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.digging_until = None;
        state.work.take()
    }) else {
        return;
    };
    let elapsed = seat.began.elapsed();
    // **Bounded before it is read**: the replay refuses a long run as a rule
    // of the craft, and this is the rule of the process -- `station_run`'s.
    let touches: usize = strokes.iter().map(|stroke| stroke.touches.len()).sum();
    let refused = if strokes.len() > handwork::MAX_STROKES || touches > handwork::MAX_TOUCHES {
        Some(Notice::NotARun)
    } else if elapsed > WORK_EXPIRES {
        Some(Notice::PieceHasSet)
    } else {
        None
    };
    // What a blow cut short ends at the blow: every touch stamped after it is
    // dropped, and a stroke left with nothing in it is no stroke. Dropped
    // rather than refused, because the client may well have stamped a few in
    // the flight of the message that told it.
    if let Some(knocked) = seat.knocked {
        let cut = knocked.saturating_add(handwork::CLOCK_SLACK_MS);
        for stroke in &mut strokes {
            stroke.touches.retain(|touch| touch.at <= cut);
        }
        strokes.retain(|stroke| !stroke.touches.is_empty());
    }
    let piece = scraping::lay_out(seat.seed, seat.skin);
    let hand = scraping::hand(seat.slip);
    let replayed = match refused {
        Some(why) => Err(why),
        None => handwork::replay(piece, hand, seat.seed, &strokes, ms_since(seat.began)).map_err(|refusal| refusal.note()),
    };
    let ending = match replayed {
        Err(why) => {
            // The skin stays as it was laced: a refused run is not a free
            // re-roll of a good one, because there was no judgement to keep.
            handle.send(ServerMessage::Notice { what: why });
            wear_the_knife(handle, 1);
            Ending::Untouched
        }
        Ok(worker) => settle(ctx, handle, &seat, &worker.piece),
    };
    handle.send(ServerMessage::WorkEnded { ending });
    // On the frame, for everybody near: the skin judged, or the frame bare.
    refresh_rack_block(ctx, seat.at);
    broadcast_chest_state(ctx, seat.at);
}

/// Wears the knife in the hand by `points`, if a knife is still in it.
fn wear_the_knife(handle: &Arc<players::PlayerHandle>, points: u32) {
    let broke = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let mut broke = false;
        if state.inventory.block_in(slot).is_some_and(primitive_shared::types::is_knife) {
            for _ in 0..points {
                if matches!(state.inventory.wear_tool(slot), primitive_shared::inventory::Wear::Broke) {
                    broke = true;
                    break;
                }
            }
            state.inventory_dirty = true;
        }
        broke
    };
    send_inventory(handle);
    if broke {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
    }
}

/// What a replayed piece comes to: the skin on the frame replaced, the knife
/// worn, and what the screen is told.
fn settle(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    seat: &WorkSeat,
    piece: &handwork::Piece,
) -> primitive_shared::scraping::Ending {
    use primitive_shared::inventory::Stack;
    use primitive_shared::notice::Notice;
    use primitive_shared::rack::HIDE_SLOT;
    use primitive_shared::scraping::Ending;
    let tally = piece.tally();
    // Nothing came off and nothing was cut: every stroke skipped, or there
    // were none. The skin is the skin it was, and the knife was hardly used.
    if tally.left == tally.start && tally.thin == 0 && tally.broken == 0 {
        return Ending::Untouched;
    }
    let judgement = scraping::judge(piece);
    // ...and the skin has to still be the one laced, alone and unjudged.
    // Somebody else can have lifted it off the frame while this player's
    // hands were full; then there is nothing to put the judgement on.
    let quality = if judgement.ruined {
        None
    } else {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **The knife is the tool, its edge counted** as a chisel's is at the
        // bench (`crafting::tool_goodness`): a dull knife tears the grain it
        // was meant to lift.
        let held = state.inventory.slots().get(state.selected_slot).copied().flatten();
        let tool = held.filter(|stack| primitive_shared::types::is_knife(stack.block)).map_or(0.0, |stack| {
            (0.75 * stack.condition() + 0.25 * stack.quality().fraction()) * primitive_shared::tools::edge_factor(stack.block)
        });
        let maker = maker_of(&state, true, tool, Some(judgement.accuracy));
        Some(maker.judge(logic::rng::Rng::from_clock().range(0.0, 1.0)))
    };
    let replaced = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests
            .edit_standing(
                seat.at,
                || is_frame(ctx, seat.at),
                |contents| {
                    let there = contents.slots().get(HIDE_SLOT).copied().flatten();
                    let same = there.is_some_and(|stack| {
                        stack.block == seat.skin && stack.count == 1 && !stack.quality().is_marked()
                    });
                    if !same {
                        return false;
                    }
                    contents.take_slot(HIDE_SLOT);
                    if let Some(quality) = quality {
                        let _ = contents.put_in_slot(HIDE_SLOT, Stack::new(seat.skin, 1).with_quality(quality));
                    }
                    true
                },
            )
            .unwrap_or(false)
    };
    wear_the_knife(handle, scraping::knife_wear(judgement.holes));
    if !replaced {
        handle.send(ServerMessage::Notice { what: Notice::SkinTakenOff });
        return Ending::Untouched;
    }
    match quality {
        Some(quality) => Ending::Scraped { quality, leather: scraping::leather_from(quality) as u8 },
        None => {
            // **Cut into cord where it hung**: what a skin torn through is
            // still good for. Into the pack, or at the feet if the pack is
            // full -- `station_run`'s rule, for its reason.
            let (left, feet) = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let left = state.inventory.add(primitive_shared::types::BLOCK_CORD, scraping::CORD_FROM_SCRAP);
                state.inventory_dirty = true;
                (left, state.position)
            };
            if left > 0 {
                let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
                items.spawn_worn(
                    primitive_shared::types::BLOCK_CORD,
                    left,
                    0,
                    (feet.0, feet.1 + 0.5, feet.2),
                    (0.0, 0.0, 0.0),
                    None,
                    Instant::now(),
                );
            }
            send_inventory(handle);
            refresh_carried_weight(handle);
            Ending::Ruined { cord: scraping::CORD_FROM_SCRAP as u8 }
        }
    }
}
