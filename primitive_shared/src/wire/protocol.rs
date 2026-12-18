//! Wire protocol.
//!
//! Shape of this version (v2), and why:
//!
//! * **Versioned handshake.** The very first thing a client sends is
//!   `Hello`; the server answers `Welcome` or `Rejected`. Anything else
//!   before the handshake is a protocol error. This is what lets an old
//!   client be told "you're out of date" instead of silently desyncing
//!   once the message layout changes.
//! * **Batching.** `RequestChunks`, `BlockUpdates` and `Snapshot` carry
//!   many items per message. At 1 player it makes no difference; at 500
//!   it's the difference between 20 relayed messages per player per tick
//!   and 1.
//! * **Tick-based snapshots.** Player movement is no longer relayed
//!   message-for-message. The server samples every player once per tick
//!   and sends each of them one `Snapshot` containing only the players
//!   inside their interest radius -- O(nearby), not O(all players).
//! * **Server-authoritative correction.** `PositionCorrection` exists so
//!   the anti-cheat can reject a move instead of only logging it.

use serde::{Deserialize, Serialize};

use crate::types::{BlockId, Chunk, ChunkPos};

pub type PlayerId = u64;

/// Bumped on any incompatible change to the messages below. The server
/// refuses a client whose version doesn't match.
///
/// v3 added survival: `Health`, `Died`, `Respawned` and `Respawn`.
/// v4 added `CarriedWeight`, which fed fall damage.
/// v5 moved the inventory to the server: `InventoryState` replaces it,
/// along with `SwapSlots`, `DropSlot`, `Craft` and `SelectSlot`, and
/// `EntityKind::Item` carries dropped stacks in the world.
/// v6 gave the inventory screen the rest of its gestures: `SwapSlots`
/// became `MoveSlots` (which merges rather than only swapping), and
/// `SplitSlot`, `QuickMoveSlot` and `SortInventory` joined it. `Craft`
/// gained `times`.
/// v7 changed nothing about the messages, and is a bump anyway: fibre
/// is a new block id, pulling up grass yields it instead of the tuft,
/// and the recipe table gained two entries while `thatch` changed what
/// it costs. `Craft` names a recipe by its index into that table, so an
/// older client asking for recipe 7 would be spending the wrong
/// ingredients -- which the message format cannot express, and only a
/// version check can catch.
/// v8 added loose stones: a new block id, a tenth recipe, and a third
/// block shape. Same reason as v7 -- `Craft` names a recipe by its index
/// into a table both sides have to agree on, and an older client would
/// be spending the wrong ingredients.
/// v9 changed the rules rather than the messages: rock and standing
/// timber cannot be broken by hand, dressed stone is no longer
/// placeable, and recipe 2 now splits cobble into stones instead of
/// pressing stones into a block. A recipe is named by its index, so two
/// sides disagreeing about what index 2 means is two sides spending
/// different ingredients.
/// v10 added `Attack`, and with it the first damage in the game that is
/// not the ground. Flint is a new block id and a twelfth recipe, and
/// the terrain generator was rebuilt -- the seed is on the wire, so two
/// sides disagreeing about what a seed means is a client drawing a
/// world the server does not have.
/// v11 added chests: `OpenChest`, `CloseChest`, `ChestMove`,
/// `ChestQuickMove` and `ChestState`, and a block id to go with them.
/// The chest is also the first block whose *contents* are server state,
/// which is why the gestures name a side rather than a slot index --
/// see `Side`.
/// v12 also added `ChestBulkMove`: storing forty slots one message at a
/// time is what the rate limit is for, and a transfer that half
/// happened because a message was dropped is worse than one that did
/// not. It changed what a block id *means* rather than adding a message:
/// loose material carries a depth in the same field a log carries its
/// axis in, so a cell of sand may be any of eight heights. Nothing on
/// the wire is a different shape, and that is exactly why this had to
/// be a version bump -- an older client would take a three-eighths
/// drift of snow for a whole block, draw it as one, walk on top of it,
/// and aim at a metre of empty air above it. A refused handshake says
/// so; a world that is quietly the wrong shape does not.
/// v14 added the backpack: a new block id, a second container, and a new
/// thing that happens when you die -- the pack goes into a block at the
/// death site instead of staying on the corpse. No message changed
/// shape, and that is once again exactly why the version had to move. An
/// older client would meet an id it has no row for, draw a dead player's
/// belongings as the unknown-block placeholder, and refuse to open the
/// one thing in the world worth opening; a newer client against an older
/// server would keep expecting to respawn with its pack. Neither is
/// something the message layout can express, and a refused handshake is
/// the only place either can be caught.
/// v15 added ore, metal and tools: thirteen block ids, eight recipes at
/// the end of the table, and a rule about mining that did not exist
/// before -- what you are *holding* now decides whether a block gives
/// way at all.
///
/// No message changed shape, and as with v12 and v14 that is precisely
/// why the number had to move. The disagreements an older peer would
/// have are all invisible ones. An older client would meet copper ore
/// and draw the unknown-block placeholder into the middle of a hillside;
/// worse, it computes its own mining progress, so against this server it
/// would fill a progress bar on a rock it has no tool for and have every
/// swing refused, which reads as the game being broken rather than as a
/// rule. A newer client against an older server would ask for recipes by
/// indices that server does not have. A refused handshake is the only
/// place any of that can be caught.
/// v16 took the metal picks out and put a stone age in: three flint
/// tools instead of a four-rung pick ladder, seven new block ids for the
/// parts they are assembled from, and eight recipes **in the middle of
/// the table** where the one-click flint pick used to be.
///
/// That last part is why this bump is not optional and not cosmetic.
/// `Craft` names a recipe by its index, and every index from the flint
/// pick onwards now means something else -- an older client asking for
/// what it thinks is "copper ingot" would be spending a player's flint
/// on a knife head. Nor could an older client survive the block ids: it
/// would find a knife in a pack it has no row for and draw the unknown
/// placeholder, and it computes its own mining progress, so it would
/// fill a bar on a standing tree it believes nothing can fell and have
/// every swing refused. A newer client against an older server is the
/// mirror image, asking for recipes past the end of that server's
/// table. None of it changes the shape of a message; all of it is
/// caught by the handshake and nowhere else.
/// v17 is the first bump in a while that changes the shape of messages
/// as well as the meaning of the old ones, because 1.5 added things the
/// protocol had no way to say at all.
///
/// New from the client: `Eat`, which spends a slot on a stomach;
/// `UseBlock`, which is the right click that is neither a placement nor
/// a chest -- lighting a fire, feeding it; and `AttackEntity`, which is
/// `Attack` aimed at something that is not a player. New from the
/// server: `Nourishment`, the second bar on the HUD; `WeatherSync`,
/// which is the world clock's counterpart for the sky; and a third
/// `EntityKind`, `Animal`, which carries a species and a facing.
///
/// The invisible half is as usual the more dangerous one. Twenty new
/// block ids -- four plants, four foods, two fires, nine metal tools --
/// none of which an older client has a row for, and it would draw the
/// unknown-block placeholder into the middle of a meadow. Twenty-odd
/// recipes appended, which an older client cannot ask for and a newer
/// one would ask a v16 server for by an index past the end of its table.
/// A rule about where a recipe may be run at all, which the older client
/// does not know and would offer anywhere. And iron ore, which now asks
/// for a copper pick: a v16 client would fill a progress bar on it with
/// flint in hand and have every swing refused, which reads as the game
/// being broken rather than as an age it has not reached.
///
/// # 18: the kiln and the wolf
///
/// Nothing new in the message list at all, and the version still had to
/// go up -- which is exactly the case this constant exists for, and the
/// one it is easiest to skip.
///
/// Four things crossed the wire differently. **`Species` grew a fourth
/// variant**, and an enum on the wire is an index: a v17 client handed a
/// `Wolf` decodes a value its table does not have and drops the frame
/// the whole entity snapshot came in, so every animal in sight vanishes
/// rather than one being drawn wrong. **Four block ids** a v17 client
/// has no row for -- two kilns, a brick and brickwork -- which it would
/// draw as the unknown-block placeholder in the middle of somebody's
/// house. **Four recipes appended**, which a v17 server would look up by
/// an index past the end of its table. And **thirteen recipes moved from
/// the campfire to the kiln**, which is the dangerous one, because it is
/// invisible: a v17 client would offer smelting at a campfire, send the
/// craft, and have the server refuse it with no way to explain why.
///
/// # 19: the field and the crucible
///
/// Sixteen more block ids, eleven more recipes, two more stations and a
/// third refusal in the crafting menu -- and, the dangerous one again,
/// **thirteen recipes changed where they may be run**. A v18 client
/// would offer smelting at a kiln with no crucible in the pack, send the
/// craft, and be refused with nothing on screen to explain it.
///
/// # 20: ice, and a world that is not made of noise
///
/// One more block id -- and, the part that makes this a version rather
/// than a block, **a `Welcome` that carries which generator the world
/// came out of**. The client builds its own copy of the generator from
/// the seed, and used to have no way to be told that the seed was not
/// the whole answer: against a v20 server running the test preset a v19
/// client would tint the field from noise the server never read and name
/// a biome that is not there. The field is in the handshake because that
/// is where every other fact about the world already is.
///
/// # 21: the fire has an inside
///
/// Three hearths became containers, which changes what a right click on
/// one does and adds a screen with slots in it -- so `ChestState` now
/// carries *which kind* of container it is and, for a hearth, how much
/// of its fuel is left and how far along the batch is. A v20 client
/// handed one would draw a forty-slot chest with four things scattered
/// in it and no way to see the fire.
///
/// It also **takes the fire recipes out of the player's crafting list**,
/// which is the dangerous half again: a v20 client would offer smelting
/// to a player standing beside a lit kiln, send the craft, and be
/// refused by a server that no longer runs those recipes for hands.
///
/// # 22: tools wear out
///
/// A slot on the wire went from two numbers to three -- what it holds,
/// how many, and how worn (see `inventory::Stack::damage`) -- and
/// bincode writes fields by position, so a v21 client handed a v22
/// inventory does not fail, it reads the wrong bytes into the wrong
/// fields and draws a pack full of nonsense.
///
/// # 25: the server can grant flight
///
/// `Flight` is a new message, and a new *capability*: a client that
/// receives it stops applying gravity to itself until it is told
/// otherwise. A v24 client handed one fails to decode rather than
/// misreading it -- the variant is past the end of the enum it knows --
/// which is the safe half of the failure. The dangerous half is the
/// other direction: a v24 *server* would never send it, so a v25 client
/// would sit there with the setting it was never granted, which is
/// nothing at all. The bump is for the first case.
///
/// # 24: a rack is a container
///
/// The drying rack grew a screen, and with it two slots in the ordinary
/// container store (see `crate::rack`). A v23 client at a rack asks to
/// *use* the block and gets a container screen it has no layout for;
/// worse, `ChestState` grew a field, and bincode writes fields by
/// position -- so a v23 client handed a v24 container message does not
/// fail, it reads the wrong bytes into the wrong fields.
/// # 26: the client can ask what is extending the server
///
/// `RequestExtensions` and `Extensions` are two new messages, and
/// nothing else moved. What they carry is what `/mods` has always
/// printed -- see `ExtensionList` for why it is a structure rather than
/// the lines that command produces.
///
/// The bump is for the direction that is not a decode failure. A v25
/// client asking a v26 server nothing is fine; a v26 client asking a
/// v25 server would wait for an answer that is never coming, with a
/// screen open and no way to tell "this server has no mods" from "this
/// server does not know the question". A refused handshake says which.
// 27: the calendar (`world_days` on `Welcome` and `TimeSync`), and the
// recipe table grew in the middle -- cord, glue, the spear -- which
// renumbers every recipe index after them on the wire.
//
// # 28: a jug carries things
//
// `PourIntoJug` and `EmptyJug` are two new `ClientMessage` variants,
// and they are in the middle of the enum rather than after it --
// bincode writes a variant as its *index*, so every message past
// `Unequip` is renumbered and a v27 server handed a v28 `Respawn` would
// read it as something else entirely. That alone is the bump.
//
// The quieter half is that `inventory::Stack::damage` grew a second
// meaning (see `inventory::jug_contents`): the same three numbers on
// the wire, but a v27 client shown a v28 jug would draw a wear bar's
// worth of nonsense and, worse, would offer to drag the jug onto
// another one -- which a v27 server would happily merge, because it
// still thinks a jug stacks to four. A refused handshake is the only
// honest answer to that.
//
// # 29: other people are dressed
//
// `PlayerState` grew an [`Outfit`] -- four worn garments and whatever is
// in the hand -- and bincode writes fields by position, so a v28 client
// handed a v29 snapshot does not fail: it reads the next player's id out
// of this player's sleeves. That alone is the bump.
//
// The quieter half is the direction that decodes cleanly. A v29 client
// against a v28 server would find every player bare and empty-handed,
// which is not an error anywhere -- it is exactly what the wire says
// about somebody who has nothing on. A world where nobody can be seen
// wearing what they are wearing is not something a client can detect,
// and a refused handshake is the only place it can be caught.
// # 30: a body gets tired, and can lie down
//
// [`ServerMessage::Body`] grew a fourth number -- how tired the player
// is -- and bincode writes fields by position, so a v29 client reading a
// v30 body would take the fatigue for whatever came next in the stream.
// That alone is the bump.
//
// [`ServerMessage::Asleep`] is the other half and is the reason it could
// not be a client-side effect: while a player is asleep the server
// ignores what their client says about where they are, so a client that
// did not know it was asleep would predict a walk, be corrected, and
// fight the server twenty times a second. The message is what stops the
// prediction.
// # 31: a leg can be broken
//
// [`ServerMessage::Body`] grew a fifth field, and bincode writes fields
// by position: a v30 client reading a v31 body takes the flag for
// whatever comes next in the stream. The flag has to be on the wire at
// all because a limp is *predicted* -- the client applies the speed
// itself, or every step of a broken-legged player is a correction from
// the server twenty times a second.
/// v32: the world is 256 blocks tall and a chunk's blocks travel
/// run-length encoded (`types::rle_blocks`). An old client would read
/// the runs as a raw array and draw noise, so the version says no first.
///
/// v33: the savanna's animals. `Species` grew three variants (zebra,
/// antelope, lion) and bincode sends a species as its index, so a v32
/// client meeting a lion reads an index it has no variant for and drops
/// the whole entity snapshot -- every animal near that player vanishes,
/// not only the lion (the v18 note). Four block ids came with them (the
/// three carcasses and `BLOCK_BONES_2`), which an old client would draw
/// as the unknown-block placeholder. Neither is a crash anywhere, and a
/// refused handshake is the only place it can be caught.
///
/// v34: the experimental trees. Two block ids (`BLOCK_TWIG`,
/// `BLOCK_BOUGH`) that an old client would draw as the unknown-block
/// placeholder -- a forest of grey cubes -- and a third `Preset`, which
/// the handshake carries by index: a v33 client told the world is
/// `branches` fails to read the welcome at all, which is a worse way to
/// learn it than a version refusal.
///
/// v35: a jug opens. `ContainerKind` grew `Vessel` and `ClientMessage`
/// grew `TakeFromJug`, and bincode sends both enums by index: a v34
/// client shown a set-down jug's contents fails to decode the
/// `ChestState` and never opens the screen, and a v34 server handed a
/// `TakeFromJug` reads a `Respawn`. The quiet half is a rule rather than
/// a message: `BLOCK_JUG` is a container now, so a v34 client right
/// clicking a jug on a table sets a block on top of it instead of opening
/// it, and a v34 server breaking one would spill its grain loose rather
/// than fold it back into the jug. A refused handshake is the only place
/// either can be caught.
///
/// v36: the fire has a temperature. [`HearthState`] grew three fields
/// (how hot it is, how hot its batch needs it, whether the rain is on
/// it), and bincode writes fields by position: a v35 client reading a
/// v36 hearth takes the temperature for whatever comes next in the stream
/// and fails to decode the message, so the fire never opens. A number of
/// its own rather than a share of v35, because the two changes were made
/// side by side and a build holding one without the other is a build
/// that would shake hands with one holding both.
///
/// v37: sitting and lying are seen. [`PlayerState`] grew a posture byte
/// after the outfit, `ServerMessage` grew `Posture` and `ClientMessage`
/// grew `StandUp`. A v36 client reading a v37 snapshot takes the posture
/// for the next player's id and scrambles everyone near it; a v36 server
/// handed a `StandUp` reads whatever variant sits at that index. And a bed
/// is two cells now (`types::BED_HEAD`), which a v36 client would draw as
/// two whole beds end to end.
///
/// v38: the chair. A block id (`types::BLOCK_CHAIR`) that a v37 client
/// would draw as the unknown-block placeholder and a v37 server would
/// refuse to let anybody place, and a quiet change to what a snapshot
/// means: the yaw of a player sitting in a chair is the chair's facing,
/// not their camera's, so a v37 client would draw the seat and the figure
/// facing different ways without either side saying anything was wrong.
///
/// v39: the way back and the book. `ServerMessage` grew `Discovered` (the
/// kinds of block this player has held, which is what the recipe book is
/// drawn from) and `Landmarks` (the spawn and the bags this player died
/// away from). Both were added before `Error`, and bincode sends a variant
/// as its index, so a v38 client handed a v39 `Error` reads a `Landmarks`
/// and fails the frame -- which is the safe half. The quiet half is the
/// other direction: a v39 client against a v38 server is never told what
/// it has held and draws an empty book, which looks exactly like a player
/// who has held nothing.
///
/// **Forty: the sea floor and the fish.** Twelve block ids at 280..=291
/// (kelp, seagrass, the corals, the shell and what they give) and two
/// species appended to `animals::Species` -- `Fish` and `Cod`. A v39 client
/// handed a fish reads a species index it has no variant for and fails the
/// frame; handed a stem of kelp it draws the magenta placeholder where a
/// forest is. Neither is a quiet failure, and both are why the number moved.
///
/// **Forty-one: a body has wounds, and they are dressed from the pack.**
/// `ClientMessage` grew `TreatInjury` and `ServerMessage` grew `Injuries`,
/// both sent by index -- a v40 server handed a treatment reads whatever
/// variant sits there, and a v40 client handed the mannequin's state fails
/// the frame. `Body` *lost* its `fractured` flag, which is the quieter
/// break: bincode reads fields by position, so a v40 client would take the
/// next message's first byte for a broken leg. A broken leg is now one
/// wound among the rest (see `injury`), and a flag beside the whole set
/// would be two answers to one question that could disagree.
///
/// **Forty-two: a world is laid somewhere on the planet, and it grows palms
/// and swamps.** `Welcome` grew `zone` after `preset` (`worldgen::Zone`),
/// and bincode reads fields by position: a v41 client would take the zone
/// for the spawn and build its generator at the wrong latitude -- a
/// temperate foliage tint and a temperate snowfall over a tropical server.
/// And new block ids for the palm, the coconut and the swamp, which a v41
/// client would draw as the placeholder.
///
/// **Forty-three: the raft.** `EntityKind` grew `Raft` and `EntitySource`
/// grew a fourth source; `ClientMessage` grew `UseRaft`, `Row` and `Deck`;
/// `ServerMessage` grew `Oars`. All are enums sent by index, so a v42 client
/// shown a raft fails the whole entity frame -- every animal and dropped
/// stack near a raft blinks out with it -- and a v42 server handed a `Deck`
/// reads a `Disconnect` and hangs up on a player who only stepped aboard.
/// Three block ids as well (`types::BLOCK_SAIL`, `BLOCK_OAR`, `BLOCK_RAFT`),
/// which a v42 client would draw as the placeholder in the pack.
///
/// **Forty-four: the gull.** `animals::Species` grew `Gull`, and a species
/// crosses the wire as its index in an `EntityKind::Animal`: a v43 client
/// shown a gull fails the entity frame it arrives in, which on a coast is
/// every animal and dropped stack in sight.
///
/// **Forty-five: the straw pallet is two cells, and morning does not stand
/// a sleeper up.** A straw bed's head half carries `types::BED_HEAD`, which
/// a v44 client calls an invented id -- its anti-cheat refuses it and its
/// mesher draws the placeholder at the head of every pallet. And
/// [`ServerMessage::Asleep`] now goes false at dawn while the body stays
/// `Posture::Lying`: a v44 client has no fade to lift and would show the
/// morning as a snap, which is the thing this version exists to hide.
///
/// **Forty-six: drowned wood.** Two block ids (`types::BLOCK_DROWNED_TWIG`,
/// `BLOCK_DROWNED_BOUGH`) the generator writes into every swamp pool with a
/// snag in it. A v45 client would draw each piece as the placeholder standing
/// in a hole in the pool, and its anti-cheat would call the ids invented the
/// first time the server sent a felled snag's water back.
///
/// **Forty-seven: what another player does is seen.** `PlayerState` grew a
/// [`Gesture`] after `posture`, `ClientMessage` grew `Digging` and
/// `ServerMessage` grew `Blood`. bincode reads fields by position and enum
/// variants by index, so a v46 client reads every snapshot three bytes short
/// and fails it -- nobody else is drawn at all -- and a v46 server handed a
/// `Digging` reads it as the message after it.
///
/// **Forty-eight: fires in the ground.** Eleven block ids at 440..=450 (hay,
/// the raw brick, the four stages of a pit kiln, the log pile lit and unlit,
/// the charcoal heap and the firepit), two recipes appended to `RECIPES`,
/// and `ClientMessage` grew `PileLog`. A v47 client draws every stage of a
/// kiln as the placeholder and calls the ids invented; a v47 server handed a
/// `PileLog` reads it as `Disconnect` and hangs up on a player who only laid
/// a log.
///
/// **Forty-nine: the pit kiln takes fibre.** Hay (440) is gone and the
/// kiln's middle stage is `pit_kiln_fibre`; a v48 peer would hand over or
/// expect an id this build no longer has.
///
/// **Fifty: the wild plants and the birch's bark.** Eleven block ids at
/// 470..=480 (four tall plants, four low, two picked states and the sundew), a
/// tall plant's two variant bits (`types::PLANT_TOP`, `PLANT_YOUNG`), and the
/// birch's pieces in the twig's and bough's upper steps
/// (`types::birch_branch`). A v49 client draws every plant as the placeholder,
/// calls a birch's pieces invented ids the first time a birch is felled, and
/// cannot craft the plantain poultice it has no row for.
///
/// **Fifty-one: a world is drawn at a scale.** `Welcome` grew `scale` after
/// `zone` (`worldgen::Scale`), and bincode reads fields by position: a v50
/// client would take the scale's byte for the first byte of the spawn, and
/// build its generator at the regional scale over a server drawing the
/// Earth's -- foliage tinted from provinces the server never made, and a
/// biome readout naming a meadow where the server grew a forest.
///
/// **Fifty-two: honest metal.** Four block ids at 240..=243 (the whetstone,
/// slag, the steel bar and stream tin), twenty recipes appended to `RECIPES`
/// and eight changed in place, and the variant bits of a tool now carry its
/// edge and, on iron, its steel (`tools`). A v51 client calls the first blunt
/// axe it is sent an invented id, draws slag as the placeholder, and offers a
/// copper smelt of two ore that the server's hearth will never start.
///
/// **Fifty-three: a client may ask whether it is an operator.**
/// `ClientMessage::AmIAnOperator` and `ServerMessage::Operator`, which the
/// give menu is drawn from (`ui::give_screen`) -- a v52 server answers a
/// message it cannot parse, and bincode reads a variant by its number, so
/// the two sides must agree on the list.
///
/// ...and the same bump carries the two block ids a death now leaves:
/// `BLOCK_CORPSE` and `BLOCK_REMAINS` at 205 and 206, in place of the
/// backpack v14 added for exactly this and for exactly this reason. The
/// number is not moved a second time because 53 is still unreleased --
/// what matters is that no *released* build ever meets an id it has no
/// row for. A v52 client would draw a dead player as the unknown-block
/// placeholder and refuse to open the one thing in the world worth
/// opening, and a v52 server would keep laying bags the new client draws
/// as luggage; neither is something a message layout can express, and the
/// handshake is the only place either is caught.
///
/// **Fifty-four: the sail has an angle.** `EntityKind::Raft` grew
/// `sail_angle` after `sail`, and `ClientMessage` grew [`Trim`]. bincode
/// reads fields by position and variants by index, so a v53 client takes
/// the angle's first byte for the stroke and fails the whole entity frame
/// -- every animal and dropped stack near a raft blinks out with the raft
/// -- and a v53 server handed a `Trim` reads it as the message that used to
/// sit at that index and hangs up on a player who only pulled on a rope.
///
/// The number moves this time even though 53 was never released, because
/// unlike the ids 53 carried, this changes the *layout* of a message two
/// live builds in this workspace already exchange.
///
/// **Fifty-five: a body wears what is in it, and the dead lie down.**
/// `ServerMessage::BodyWorn` is appended after `Error`, so a v54 client
/// reads its variant number as nothing it knows and fails the frame -- the
/// handshake is where that has to be caught. `Posture::Fallen` rides the
/// existing byte and would read as standing on a v54 client, which is the
/// statue this bump exists to retire; it needs no bump of its own.
///
/// **Fifty-six: fire.** `ServerMessage::PitPottery` and `Smoke` are appended
/// after `BodyWorn`, so a v55 client fails the frame the first time it sees
/// a pit or a smoky room. The same bump carries the ids fire leaves and the
/// standing torch (505..=511) and resin back at 137, and soot in the variant
/// field of boards, cobble and brick (`wildfire::soot`): a v55 client calls
/// the first sooted ceiling an invented id.
///
/// ...and the fir and the saxaul, the woods of the taiga and the desert
/// (`wood`, ids 490..=497), which a v55 client would draw as the unknown
/// block across every taiga it walks into. Carried by 56 rather than a bump
/// of their own because 56 is not released: no released build meets them.
///
/// ...and fishing on the same terms: three ids at 235..=237 (the trap, the
/// rod, the copper hook), a trap's catch in its variant (`types::trap_catch`)
/// and three recipes appended to `RECIPES`. No message changed -- a cast is a
/// `UseBlock` at water and the float is the client's own drawing
/// (`logic::fishing` in the client) -- so nothing here is a layout a v55 peer
/// would misread; what it would misread is the ids.
///
/// ...and wild bees on the same terms: three ids at 248..=250 (the hive,
/// honey, beeswax), a hive's honey in its variant (`bees::honey_in`) and two
/// recipes appended to `RECIPES`. The stings travel as health, which every
/// build already reads.
///
/// ...and the ground on the same terms (`ground`, `wood`): ids 512..=616 --
/// ten rocks, their rubble, ten soils, ten grasses, the pine and the willow,
/// each wood's own twig and bough, moss -- moss in the third bit of a log's,
/// a rock's and a cobble's variant (`ground::MOSSY`), and seven recipes
/// appended to `RECIPES`. No message changed.
///
/// ...and things set down by hand: `ClientMessage::SetDown` before
/// `Disconnect`, `ServerMessage::SetDownItem` after `Smoke`, and the id they
/// write at 1000 (`types::BLOCK_SET_DOWN`). A v55 server reads the first as
/// `Disconnect`, which is the case the handshake exists to catch.
///
/// **Fifty-seven: a position is an `f64`.** Every place in the world that
/// crosses the wire -- a player in a snapshot, an entity, the client's own
/// transform and deck, the spawn, a correction, a respawn, a posture's seat
/// and a drop of blood -- was an `f32`, and an `f32` a million blocks from
/// zero has neighbours a sixteenth of a block apart: a player seen walking
/// out there moved in sixteenths, and at ten million in whole blocks. bincode
/// writes an `f64` in eight bytes where it wrote four, so a v56 peer reads
/// every one of these messages from the wrong offset.
///
/// ...and comfort on the same number: `ServerMessage::Body` grew `recovery`,
/// and a pat of dung is id 700 (`types::BLOCK_DUNG`). Carried by 57 rather
/// than a bump of its own because 57 is not released: no released build
/// meets either.
/// ...and the two station screens: `OpenStation`, `StationBegin`,
/// `StationRun` and `CloseStation` out, `StationOpen`, `StationBegun` and
/// `StationResult` back. Appended to both enums, so an older peer would read
/// every earlier message correctly and choke on these -- which is what a
/// version bump is for. Carried by 57 for the reason the rest of 57 is: no
/// released build has ever spoken it.
/// ...and fishing, which is the same story a third time: `CastLine`,
/// `Strike`, `Reel` and `ReelIn` out, `Line` back. Appended to both enums
/// and carried by 57, which no release speaks.
/// ...and two bytes of body language: [`PlayerState::limp`] and
/// [`EntityKind::Animal`]'s [`Attitude`]. Both are one byte in a struct that
/// already carries several, both read as "nothing unusual" when zero, and
/// both are carried by 57 for the reason the rest of 57 is.
/// ...and keeping animals: `TendAnimal` out, appended, and a bowl of milk at
/// id 694 (`types::BLOCK_BOWL_MILK`). 57 still, which no release speaks.
/// ...and the barter stall: `StallOffer` and `StallBuy` out, `StallOffers`
/// and `StallRefused` back, `ContainerKind::Stall`, all appended, a block at
/// id 665 and a recipe at the end of `RECIPES`. 57 still, for the same
/// reason. (All of it taken out again at 75.)
/// ...and the horse: `Mount`, `Dismount`, `Rein` and `OpenBags` out,
/// `Mounted` back, `ContainerKind::Saddlebags`, `Posture::Mounted`, a `tack`
/// byte on `EntityKind::Animal`, and a species appended to `Species` (its
/// index is on the wire). All appended, and 57 for the reason the rest is.
/// ...and the larder, the trapline and the pack: blocks at ids 397-414
/// (`types::BLOCK_CURD`), eleven rows at the end of `RECIPES`, and
/// `injury::Treatment::WillowBark` appended (a dressing's place is on the
/// wire, in `Injuries`). 57 still.
/// ...and winter feed and home: hay and the haystack at ids 672-673
/// (`types::BLOCK_HAY`), the haystack's row at the end of `RECIPES`, and
/// `Notice::SleptAtHome` appended. 57 still, which no release speaks.
/// ...and going down before dying: `ServerMessage::Downed` back,
/// `ClientMessage::HelpUp` out and `Posture::Crawling`, all appended, and a
/// `downed::Cause` on the wire by its place in the list. 57 still.
/// ...and deaths told as a code: `notice::Said` gained `who` and `cause`
/// and `Notice::PlayerDied` was appended. 57 still, which no release speaks.
/// ...and the night: `Notice::WokenByWolves` appended. 57 still.
/// ...and the road and the memory of it: `Blaze`, `NameMark` and
/// `ForgetMark` out, `Trail` back, all appended, and blocks at ids 695-696
/// (`types::BLOCK_MAP`, `types::BLOCK_BLAZE`) with one row at the end of
/// `RECIPES`. 57 still, which no release speaks.
/// v58 is the finger's split: `SplitSomeSlot`, `ChestMoveSome` and
/// `TakeSomeFromJug`, a number of a stack rather than all of it or half,
/// appended to `ClientMessage`. A bump rather than another "57 still",
/// because 57 is what 1.5.1 shipped speaking: a 1.5.1 server handed one
/// of these would read a variant index it has never heard of and drop
/// the client mid-gesture, where a bump tells it at the door.
///
/// The second round of wild plants (blocks 790-801, `types::BLOCK_TUMBLEWEED`
/// to `BLOCK_BUTTERCUP`, and two rows at the end of `RECIPES`) came in
/// beside it and needs nothing of its own: a tumbleweed rolls as an
/// `EntityKind::Item`, which was on the wire already.
///
/// **...and the animals' glance and the bite read off the float, in the same
/// number.** No release speaks 58, so every change made before the next one
/// shares it; 57 is spoken by 1.5.0 and 1.5.1, so none could ride on that:
///
/// * `EntityKind::Animal` gained a byte, `glance` -- which way its head is
///   turned off its body -- and that is a field in the middle of a struct,
///   which bincode cannot read around: an old client joining a new server
///   would read every animal after the first one as noise. Carried with it,
///   appended and harmless to an old reader: three more [`Attitude`]s
///   (`Resting`, `Startled`, `Swimming`), five species at the end of
///   `Species`, and blocks at ids 780-784 (`types::BLOCK_CARCASS_ELK`).
/// * `ServerMessage::Line` grew `run` (how hard a hooked fish is running, for
///   the rod to bow by) and two new phase bytes (the tremble and the take),
///   `ServerMessage::Caught` grew the fish's `size`, and
///   `ServerMessage::FishRise` was appended.
///
/// v59 is the garden: `ClientMessage::Uproot` appended (a plant dug up with
/// its root, a pot with its plant), five notices appended to `Notice`, and
/// block 810 (`types::BLOCK_POTTED_PLANT`). A bump rather than "58 still",
/// because 58 is what 1.5.2 shipped speaking, and a 1.5.2 server handed an
/// `Uproot` would read a variant it has never heard of and drop the client
/// with a plant half out of the ground.
///
/// **v60 is the sealed connection and the door with a lock on it**, and it
/// is a bump although no release speaks 59, for a reason no other bump in
/// this list has had: it is not a message an old side fails to read, it is
/// *every* message after the second. Everything past the handshake is
/// sealed (`secure`), which a 59 client could not open whatever it tried --
/// so the two must part at `Hello`, in plain words. That is why `Hello`
/// keeps its place and its fields, why `Rejected` and
/// `DisconnectReason::ProtocolMismatch` keep theirs, and why everything new
/// is appended: a 59 client says `Hello`, reads a plain `Rejected` back and
/// tells its player the server is newer, exactly as it would have for any
/// other bump. And a 60 client at a 59 server is refused by the version
/// before the 59 server reads the handshake frame behind it.
///
/// Appended with it: `ClientMessage::Handshake` and `Login` (who this is,
/// the server's password and the device key, sealed), the server's windows
/// (`OpenForm`, `UpdateForm`, `CloseForm` out, `FormSubmit` and
/// `FormClosed` back -- see `form`), `ServerMessage::DeviceKey`, and three
/// reasons at the end of `DisconnectReason`. `Hello::username` is sent
/// empty now: the name rides in `Login`, so a listener on the wire does not
/// learn who is joining.
/// 61 appends `Welcome::origin`: the world's cut, found once by the
/// server, so that no client searches for it.
/// ...and `Notice::TooHeavyToMove` appended (the load). 61 still.
///
/// **62: the world is 384 blocks tall** (`types::CHUNK_SIZE_Y`). Not one
/// message changed shape, and that is why it is a bump: a chunk's runs
/// (`types::rle_blocks`) now add up to 98 304 cells, and a 61 client
/// refuses any chunk over its own 65 536 -- every chunk it is sent, with an
/// error about a malformed packet and a world that never appears. Told at
/// `Hello` instead, it says the server is newer, which is the truth. And a
/// 62 client at a 61 server would take each 256-tall chunk as short and
/// drop it the same way.
///
/// **63: `ServerMessage::YourFigure` appended** (the body under the eye).
/// It was first appended as "62 still", on the reading that no release
/// spoke 62 -- and the owner has 1.5.2 builds that do. A 62 client handed
/// the new variant reads a message it has never heard of and drops off the
/// server; told at `Hello` instead, it says the server is newer.
///
/// **64: the free look** -- `ClientMessage::FreeLook` and
/// `PlayerState::free_look` appended. A field on every line of every
/// snapshot is a shape a 63 client cannot read.
///
/// **65: a layer of snow** (`dig::is_snow_layer`) -- snow lowered from the
/// top, which a snowfall now lays. A 64 client's `bite` names no such block
/// and refuses every drift on a winter field as an invented id.
///
/// **66: a tree comes down where it can be seen** -- `ServerMessage::TreeFall`
/// appended (`fall`), the logs written when they land rather than when the
/// axe goes through, and `Notice::BedUneven` and `RackUneven` appended. A 65
/// client handed the fall reads a variant it has never heard of.
///
/// ...and in the same unreleased 66, **which tool is better than a hand** (`types::trade_of`). No
/// message changed shape; the mining time did, and both sides work it out
/// (`types::break_seconds_with`). A 65 client swings a pick at a field at
/// iron's speed and a 66 server, billing it at a hand's, refuses every
/// break as too quick -- told at `Hello` instead, it says which is newer.
///
/// **67: dried seagrass** -- block 970 (`types::BLOCK_DRIED_SEAGRASS`), what
/// cutting seagrass gives now, and recipes 344 and 345 that thatch and bed
/// with it. A bump rather than "66 still", for v63's reason: a 66 build in
/// the owner's hands handed a seagrass cut under water would refuse the
/// item as an invented id and the recipe index as past its table.
///
/// **68: the world's meadow** -- `ServerMessage::Welcome::grass` appended
/// (`meadow::Density`). A 67 client reads a `Welcome` one field short and
/// takes the next message's bytes for it.
///
/// **69: a crown and the undergrowth alight** -- block rows 980 and 981
/// (`types::BLOCK_BURNING_LEAVES`, `BLOCK_BURNING_GRASS`). A 68 client sent
/// a burning wood would draw two rows it has no definition for, as nothing
/// where a forest fire is.
///
/// **70: the dry grounds mown** -- dry turf and the sandy soils carry
/// `garden::MOWN` (`garden::carries_blades`), and a sandy soil bitten from
/// the top reads code 6 as that top mown. A 69 client sent a mown dry turf
/// refuses it as an invented id, and one sent a mown top of sandy soil reads
/// a bite from no side -- and both draw the straw blades back over it.
///
/// **71: a body lies along its cell** -- a corpse carries which way it lies in
/// the three bits furniture spends on its wood (`corpse::LIE_MASK`), and its
/// box is the figure, out of its cell at the ends. A 70 client refuses such a
/// body as an invented id, and one that took it would walk through the legs
/// the server stands it on and be corrected for it.
///
/// **72: a throw, a carcass lying along its cell, and a tree that burns.**
/// `ClientMessage::Throw` appended, and an `EntityKind::Arrow` that is not an
/// arrow: a thrown stone, stick or knife in the air (`throwing`). A 71 server
/// reads the message as one it does not know and drops the connection, and a
/// 71 client would draw a thrown stone as an arrow with a stone for a head.
/// And a carcass carries its lie (`carcass::LIE_MASK`), which the skeleton it
/// rots into keeps: a 71 client refuses such a carcass as an invented id.
/// And a tree burns: block rows 1001 to 1004 (`types::BLOCK_BURNING_TWIG` and
/// the rest: a tree's own pieces alight and charred), and a campfire carrying the rock of its ring and the
/// state of its fire in its spare bits (`campfire`). A 71 client sent a
/// burning wood draws its trunks as rows it has never heard of, and refuses
/// every granite ring and every burnt-out one as an invented id.
/// One number for all three, because none was released apart from the others.
///
/// **73: a throw is a hold, and a blow costs breath** -- `ClientMessage::Throw`
/// carries `power`, how long the drop key was held (`throwing::charge`), and
/// `ClientMessage::Breath` and `ServerMessage::Exerted` are appended: the
/// client's tank reported to the server, and what a blow or a throw took out
/// of it told back (`breath`). A 72 server reads the power as the next
/// message's bytes, and a 72 client handed `Exerted` reads a variant it has
/// never heard of. And `ClientMessage::Struggle` and `ServerMessage::Held`
/// after them: a player in a python's coils told so, and the pull against
/// them said rather than walked. One number for all of it, because none of
/// it was released apart.
///
/// **74: prints in the ground** -- `ServerMessage::Tracks` appended: the
/// footprints the server stamps on snow, sand, mud and earth (`tracks`). A
/// 73 client handed one reads a variant it has never heard of.
///
/// **75: the barter stall is gone** -- `ClientMessage::StallOffer` and
/// `StallBuy`, `ServerMessage::StallOffers` and `StallRefused`, and
/// `ContainerKind::Stall` taken out, which moves the tag of every variant
/// after each of them. A 74 client would read a 75 server's `Mounted` as
/// `StallOffers`, and a 74 server a 75 client's `Build` as `StallOffer`.
/// The block's id (665, `types::RETIRED_STALL`) and its recipe row (250) are
/// kept unused rather than given to anything else, so only the messages move.
///
/// **76: native Rust mods** (`rustmod`). `ClientMessage::Login` grew `mods`
/// -- the mods this client runs that the server must run too -- and
/// `ClientMessage::Mod` and `ServerMessage::Mod` were appended: a mod's own
/// channel, its bytes carried and never read by the game. A 75 client's
/// `Login` is a field short, which a 76 server would read the next frame
/// into; told at `Hello` instead, it says which is newer. And
/// `DisconnectReason::Mods` appended, the door's answer when the two lists
/// differ.
///
/// **77: snow in eighths** (`dig::snow_eighths`). No message changed shape;
/// an id did. A layer of snow now spends the variant's third bit on its odd
/// eighth and the "four quarters gone" code on a whole block of fallen snow,
/// and a 76 client's `bite` names neither: it refuses every drift an odd
/// number of eighths deep, and every drift a block deep, as an invented id --
/// half a snowfield missing from its screen. Told at `Hello`, it says which
/// is newer.
///
/// **78: snow round things and in hollows** (`drift`). No message and no id
/// changed; a rule both sides collide by did. A stool in a drift is a box of
/// snow to a 78 server's collider (`geometry::for_each_block_box`), and a
/// layer now stands over a lip with the lip's hollow full of snow -- a 77
/// client walks into the stool's pit and through the hollow, and its
/// anticheat would correct it at every one. Told at `Hello`, it says which is
/// newer.
///
/// **79: the clock says when it was set** -- `ServerMessage::TimeSync` grew
/// `jumps`, how many times the server's clock has been set rather than run
/// (`/time`, a night slept through, a mod), and `Welcome` the same count as
/// `clock_jumps`. A client eases onto its own drift
/// and takes a hand on the clock at once, and before this it could only tell
/// the two apart by size -- so a `/time` of a few minutes slid the sun across
/// the sky. A 78 client reads the count as the next message's bytes.
///
/// **80: things are picked up by hand** -- `ClientMessage::PickUp` (the drop
/// or the stuck arrow a player reaches for) and `ServerMessage::PickedUp`
/// (the sound of it, where it lay) appended. A 79 server handed `PickUp`
/// reads a variant it has never heard of, and a 79 client would wait in
/// vain to walk anything up: nothing goes into a pack by walking over it
/// any more.
///
/// **81: ice in layers** -- block 971, `BLOCK_ICE_SHEET` (a sheet of ice one
/// to seven eighths thick, the thickness in the variant: `ice::eighths`), and
/// `ServerMessage::IceCracked` appended, the sound of a sheet giving way under
/// a weight, which a block change cannot carry (a thaw turns the same sheet
/// into the same water, and is silent). A 80 client reads block 971 as an id it
/// does not know and a 80 server never sends one; the message after
/// `PickedUp` is a variant a 80 client has never heard of.
///
/// **82: a carcass is cut in the pack** -- `ClientMessage::ButcherInPack`
/// appended: a blade dropped on a hare, a bird or a fox carried whole
/// (`carcass::carried_whole`). An 81 server reads a variant it has never
/// heard of.
///
/// **83: water held beside a block** (`held`) -- block 1005, the hollow log,
/// and `ServerMessage::HeldWater` appended: the cells of a chunk that hold
/// water beside their block, sent behind the chunk and as a patch when one
/// changes. An 82 client reads block 1005 as an id it does not know and the
/// message as a variant it has never heard of.
///
/// **84: the cleaver goes into the butcher's table** -- `ClientMessage::Cleaver`
/// appended: driven in, or taken back, at a table's cell (`butchery`); and two
/// blocks an 83 client has never heard of, the table (956) and the bronze
/// cleaver (957). An 83 server reads a variant it has never heard of.
///
/// **85: a throw is drawn as a throw** -- `Action::Throw` appended (the arm
/// whipped over off a wind-up, where a throw used to be sent as a `Strike`,
/// which with a spear in the hand is a thrust), and a thrown spear sticks in
/// what a knife sticks in and is stood there by the client
/// (`throwing::is_stuck_blade`). An 84 client reads the new byte as nothing,
/// which is a throw with no arm.
///
/// **86: clothing under armour** -- a worn set is eleven positions, not
/// five (`equipment::POSITIONS`: seven places, the hands and the shoulders
/// added, and the clothing layer under the first four), so `Outfit::worn`,
/// `BodyWorn::worn` and the `Equipment` a client is sent all grew, and
/// `Unequip`'s byte names a position rather than a slot. An 85 client would
/// read the next player's id out of this one's sleeves; an 85 server handed
/// an `Unequip` for position 8 would ignore it, and the shirt under a
/// cuirass could never come off.
///
/// **87: a whistle and a crouch** -- `ClientMessage::Whistle` and
/// `ClientMessage::Crouch` appended, `ServerMessage::Whistled` appended (who
/// whistled and from where, to everybody within `whistle::REACH`), and
/// `Posture::Crouching` the byte after `Crawling`. An 86 server handed either
/// message reads a variant it has never heard of; an 86 client draws a
/// crouched player standing, which is wrong and harmless, and never hears a
/// whistle.
///
/// **88: the planet's edition** -- `WorldOrigin::edition` appended, so
/// `Welcome::origin` says whether the world's rivers are the drainage
/// networks and its rock laid by province (`worldgen::Edition`). An 87 client
/// would read the edition's byte as the end of the message and draw the
/// first edition's rivers under the server's, every new world's water a
/// block off where the server says it is. It was 87 on its own branch; 87
/// went to the whistle, which reached the main line first.
///
/// **89: a globe's seam** -- `WorldOrigin::seam` appended
/// (`worldgen::SeamPath`): the one line under the sea where a globe's rings
/// are cut, found by the server when the world was made and kept in its
/// origin file. The client builds its generator from it and searches for
/// nothing (`WorldGen::with_origin`); a client that searched for its own
/// could place the cut a chunk off the server's -- the search reads the
/// copies of each column nearest home, and a later build may search a
/// little differently -- and draw a raft's sea a ring out of step with
/// the server's. An 88 client would read the seam's first byte as the end
/// of the message.
///
/// **90: where an arrow is in an animal** -- `EntityKind::Arrow::lodged`
/// appended (`Lodged`): the animal and the point and shaft in its own frame,
/// so the client draws the arrow on the part it is in as that part is drawn
/// -- grazing, lying, turning, falling dead -- rather than where the server's
/// rigid box put it. An 89 client would read the option's byte as the next
/// entity's id.
///
/// **91: the dairy** -- six `Notice` codes appended (`MilkSetting` to
/// `RennetWantsMilk`) and seven block ids (941 to 947: the jug of milk,
/// rennet, bilberries and the barrel of milk, of setting milk, of curd and
/// of whey; see `dairy`). A 90 client would print `???` for a dairy
/// refusal and draw a barrel of milk, a jug of milk or a handful of
/// bilberries as an id it has no row for.
///
/// **92: the smoke's larder** (`smoking`) -- four blocks a 91 client has
/// never heard of (740..=743, smoked meat and fish, plain and salted), the
/// mark of a bitter smoke in bit ten of those four, and two rows of the
/// rack's hanging table that drew peat and draw the smoked pieces now
/// (`rack::HANGING`): a 91 client would draw a smokehouse's ridge hung with
/// sods. No message changed shape. It was 91 on its own branch, built
/// beside the dairy's 91; the dairy went in first and took that number.
///
/// **93: the mortar and the dyes** -- `ClientMessage::Dye` appended (a paste
/// dropped on a garment, two slots) and `ServerMessage::Pounded` appended (a
/// stroke of the pestle counted at a mortar, sent to everybody near it), and
/// five notices appended to `Notice` after the dairy's (`MortarWillNotGrind`
/// to `MortarGround`). The mortar, its loaded kind and the six dyes are ids
/// 958 to 965, and a wool or cloth garment's variant now carries its dye
/// (`dye`), which a 92 server calls an invented id; a 92 client reads either
/// message as a variant it has never heard of. It was 93 on its own branch
/// from the start, beside the dairy's 91 and the smoke's 92.
///
/// **94: the churn and the spit** -- `ServerMessage::Roasting`
/// appended (how far each side of a piece on a spit is roasted, sent to
/// everybody near), and ten notices appended after the mortar's
/// (`ChurnWillNotTake` to `SpitTurnOrTake`). Ids 990 to 995 are new
/// (the churn empty and full, butter, a bowl of buttermilk, the spit bare
/// and loaded); a 93 server calls them invented, and a 93
/// client reads the message as a variant it has never heard of. The churn's
/// strokes ride the mortar's `Pounded`, unchanged.
///
/// **95: work by hand, cell by cell** (`handwork`, `scraping`) --
/// `ClientMessage::OpenWork` and `ClientMessage::WorkDone` appended (a knife
/// at a hide frame, and every stroke of the work in one message), and
/// `ServerMessage::WorkOpen`, `WorkInterrupted` and `WorkEnded` appended (the
/// seed and the knife's slip, a blow that stopped the work, and how the skin
/// came out), with eight notices after the spit's (`StrokeOffThePiece` to
/// `KnockedOffTheHide`). No block id is new: a scraped skin is the same skin
/// with its judgement in the stack's word (`quality`), which a 94 build
/// carries and shows as a word without knowing why it is there -- and cures
/// into one leather, where a 95 frame gives two for a good one
/// (`rack::cured_count`). A 94 peer reads any of the five messages as a
/// variant it has never heard of.
/// From 1.5.3 onward the handshake names the wire version as UTF-8.
pub const PROTOCOL_VERSION: &str = "1.5.3";

/// The longest frame a server reads from a client once the line is sealed.
///
/// **Sixty-four kilobytes -- one sealed record -- against the sixteen
/// megabytes every frame used to be allowed.** What a client legitimately
/// sends is small: the largest is a batched chunk request at its own cap
/// of 2048 positions (16 KiB), then a window's answer (sixteen fields of at
/// most 128 characters, under 9 KiB) and `Login` (a name, two keys and the
/// list of mods, a few hundred bytes). The one message with no size of its
/// own is `Mod`, a native mod's bytes; it is held to this too, and the
/// client refuses to send one past it (`rustmod::send`) rather than have the
/// server hang up on it. Sixteen megabytes from each of a server's
/// connections, queued sixty-four deep, was a gigabyte per connection that
/// a client could ask for with four bytes.
pub const MAX_CLIENT_FRAME_BYTES: u32 = 64 * 1024;

/// How often the server tells every client what the clock reads, in the
/// server's own seconds (its ticks, not the wall).
///
/// **A protocol constant, because the client's sky leans on it**: between two
/// syncs the client runs the sun on by itself, and never further past the
/// last one than this -- so a server that stops sending (held still, stalled,
/// too slow for its tick rate) stops the client's sun within one interval,
/// instead of a sun that ran on and was hauled back. See `Sky::tick`.
pub const TIME_SYNC_SECONDS: f32 = 2.0;

/// How many skins a player figure can wear. The pictures are the client's
/// (`player_model::SKIN_FILES`); the number is here because the server is
/// the one that hands them out.
pub const SKINS: u8 = 8;

/// The skin a player wears on a server that has not given them another:
/// one of [`SKINS`], picked by the server's own key and the player's id.
///
/// **The server's, not the player's.** There was a skin picker in the
/// settings, sent to the server on every join (`SetSkin`, gone since). The
/// owner took it out: a figure is how *other* people tell a player apart,
/// so it is the server's to give -- and a server can give one on purpose
/// (the plugins' `set_skin`).
///
/// **Random per server, fixed per player.** Keyed by the server's public
/// key as well as the id, so the same friend is a different figure on two
/// servers (two servers both started on the default seed would otherwise
/// dress everybody the same way), and the same figure every time they come
/// back to one.
///
/// Rejected: *the name's hash alone*, which is what an unchosen skin was --
/// the same on every server, which is "random" only once.
pub fn default_skin(server_key: &[u8; 32], uuid: u128) -> u8 {
    // splitmix64 over the key's four words and the id's two: every bit of
    // both reaches the answer, and nothing here needs to be more than even.
    let mix = |mut z: u64| {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut h = 0u64;
    for word in server_key.chunks_exact(8) {
        h = mix(h ^ u64::from_le_bytes(word.try_into().expect("eight bytes")));
    }
    h = mix(h ^ uuid as u64);
    h = mix(h ^ (uuid >> 64) as u64);
    (h % u64::from(SKINS)) as u8
}

#[cfg(test)]
mod skin_tests {
    use super::*;

    #[test]
    fn a_player_wears_the_same_skin_every_time_on_one_server() {
        let key = [7u8; 32];
        assert_eq!(default_skin(&key, 42), default_skin(&key, 42));
    }

    #[test]
    fn the_skins_are_dealt_evenly_and_differently_on_two_servers() {
        let (a, b) = ([1u8; 32], [2u8; 32]);
        let mut counts = [0u32; SKINS as usize];
        let mut differ = 0;
        for id in 0..8000u128 {
            let uuid = id.wrapping_mul(0x0123_4567_89AB_CDEF_0011_2233_4455_6677);
            let skin = default_skin(&a, uuid);
            assert!(skin < SKINS);
            counts[usize::from(skin)] += 1;
            if skin != default_skin(&b, uuid) {
                differ += 1;
            }
        }
        assert!(counts.iter().all(|&c| (800..1200).contains(&c)), "uneven: {counts:?}");
        assert!(differ > 6000, "two servers dressed {} of 8000 players alike", 8000 - differ);
    }
}

/// What kind of container a screen is showing.
///
/// A chest is forty slots and nothing else. A hearth is seven with roles
/// -- see `crate::hearth` -- and a fire under them; a drying rack is two
/// with roles and the weather over them -- see `crate::rack`. The client
/// draws three different screens and the server serves one set of
/// gestures, which is exactly the split this enum exists to carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContainerKind {
    Chest,
    Hearth(crate::hearth::Kind),
    Rack,
    /// A jug set down on something: one slot of loose goods, up to
    /// `inventory::JUG_UNITS`. See `types::opens_as_vessel`.
    Vessel,
    /// A horse's saddlebags: `horse::BAGS_SLOTS` squares, opened from beside
    /// the horse (`ClientMessage::OpenBags`). The position a `ChestState`
    /// carries for it is the horse's cell when it was opened, and means
    /// nothing: the bags go where the horse goes. Appended, so it rides
    /// fifty-seven's bump.
    Saddlebags,
    /// **A cache opened in its hole** (`cache`): a hide bundle or a lidded
    /// pot, `slots` squares of a chest's rules. The count travels because the
    /// two holders differ in nothing else a screen draws. Appended on
    /// fifty-nine, which no build has shipped.
    Cache { slots: u8 },
}

/// What a hearth is doing, for the screen that is watching it.
///
/// Seconds rather than fractions for the fuel, because the screen shows
/// a flame that shrinks and a player wants to know whether it will last
/// the batch; a fraction of a load that is itself of unknown size says
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HearthState {
    /// Seconds of fuel left, or zero if it is out.
    pub fuel_left: f32,
    /// How far through the current batch, 0..1. Zero when nothing is
    /// cooking, which is also what an unlit hearth reports.
    pub progress: f32,
    /// How hot the fire is, in degrees Celsius. Not zero just because it
    /// is out: a hearth that has burnt through its fuel is still hot for
    /// a minute, and still cooking what it is hot enough for.
    pub degrees: f32,
    /// How hot the batch in it needs the fire to be, or zero if there is
    /// no batch. **This is the number the screen exists to show beside
    /// the other one**: a fire that is burning and not working has, now,
    /// a third reason -- it is not hot enough for what is in it -- and
    /// that reason is the difference between feeding it wood and feeding
    /// it charcoal. See `crate::hearth::needs_degrees`.
    pub needs: f32,
    /// Whether rain is falling on it. A wet fire is a cooler fire (see
    /// `logic::fire` on the server), and a player looking at a gauge that
    /// will not climb should be told why rather than left to wonder what
    /// is wrong with their charcoal.
    pub wet: bool,
}

/// What a drying rack is doing, for the screen that is watching it.
///
/// **The facts rather than the wording.** A rack that is not moving has
/// three different reasons -- there is nothing on it, it is raining on
/// it, it is below freezing -- and they are three different sentences in
/// four languages. What goes on the wire is what the *weather* is doing;
/// which sentence that is belongs to the client, which is where every
/// other word on the screen is decided.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RackState {
    /// How far through the skin on the frame, 0..1. Zero for an empty
    /// rack, which is also what a rack whose tray is full reports.
    pub progress: f32,
    /// How fast it is going, as a multiple of ideal weather. Zero is
    /// stopped; the screen turns it and `rack::CURE_SECONDS` into the
    /// minutes a player actually wants.
    pub rate: f32,
    /// Rain is falling on it. Its own fact rather than "the rate is
    /// zero", because a wet rack and a frozen one are stopped for
    /// different reasons and a player can only do something about one
    /// of them.
    pub wet: bool,
    /// There is a fire beside it -- the oldest way of curing a skin
    /// there is, and the thing that makes a tundra workable.
    pub near_fire: bool,
}

/// What is extending a server, as facts rather than as sentences.
///
/// ## Why this is not the text `/mods` prints
///
/// The command has always answered the same question, and it answers it
/// by formatting: `"greeter 0.2.0 (API 2.1) -- says hello"`. That is the
/// right shape for a console and the wrong one for a screen. A client
/// given those lines would have to parse them back apart to put a
/// version in one column and a description in another, and it would
/// have to do it again in a language the server does not know it is
/// being read in. Two renderings of one fact, one of which is a parser,
/// is exactly the arrangement that drifts.
///
/// So the wire carries the columns and the client decides the wording.
/// `/mods` keeps its lines -- an operator at a console has no screen --
/// and both are built from the same host state.
///
/// ## What a client may do with it
///
/// **Read it.** There is no message for turning a mod off or changing a
/// setting from here, and that is a decision rather than a gap. A mod's
/// settings live in its own `mod.ron` on the server's disk; a client
/// that could write them would be a client writing files on somebody
/// else's machine, and applying them would mean unloading and reloading
/// native code under a running world. An operator who wants a different
/// setting edits the manifest and restarts, which is the only version of
/// that operation this game can honestly offer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtensionList {
    /// The native mod contract this server was built against, or `None`
    /// where the build has no native loader at all.
    ///
    /// An `Option` rather than a zero, because "this server runs mods
    /// and has none installed" and "this build cannot run mods" are
    /// different answers and a player deserves the one that is true.
    /// The client's own embedded server is always the second: it is
    /// built with `default-features = false` precisely so a
    /// singleplayer world carries no scripting engine and `dlopen`s
    /// nothing.
    pub native_api: Option<(u16, u16)>,
    /// Whether this build can run scripted plugins, on the same terms.
    pub scripts_supported: bool,
    /// Everything loaded, scripts and native mods together, in load
    /// order.
    pub items: Vec<ExtensionInfo>,
}

/// Which of the two extension points something came through.
///
/// The screen says so, because the two differ in the one way a player
/// cares about: a scripted plugin that goes wrong is a log line and a
/// native mod that goes wrong is the whole process. See
/// `primitive_modapi`'s module note for the rest of that table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtensionKind {
    /// A scripted plugin: no build step, sandboxed, interpreted.
    Script,
    /// A compiled library loaded into the server process.
    Native,
}

/// One loaded extension, as a screen needs it.
///
/// Every field here is declared by the extension itself, in its manifest
/// -- `plugin.toml` for a script and `mod.ron` for a native mod -- and
/// **not through the native ABI**. That is worth stating because it is
/// what kept `primitive_modapi` untouched by this screen: the host reads
/// the manifest before it `dlopen`s anything, so a mod's name, version,
/// authors, description and settings are all known without asking the
/// library a single question. Adding an out-struct to the contract to
/// carry them would have frozen a shape nothing needed frozen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionInfo {
    pub kind: ExtensionKind,
    pub name: String,
    /// The extension's own version, as it wrote it. Empty is possible:
    /// a plugin manifest may leave it out.
    pub version: String,
    pub description: String,
    /// Who wrote it. A list rather than a string, because a mod manifest
    /// carries a list and joining it on the server would be the server
    /// choosing a separator for a screen it cannot see.
    pub authors: Vec<String>,
    /// Whether it is actually running. False for one switched off in its
    /// manifest, and for one the host stopped calling after too many
    /// failures -- see `reason`.
    pub enabled: bool,
    /// Why it is not running, when that is not obvious. Empty when it
    /// is: a mod that is simply loaded and working has nothing to say
    /// here, and a screen that prints "ok" on every row has taught the
    /// eye to skip the column that matters.
    pub reason: String,
    /// The contract version a native mod was built against. `None` for a
    /// script, which is not built against one.
    pub built_for: Option<(u16, u16)>,
    /// The settings the manifest declares, already rendered, in the
    /// manifest's own order.
    ///
    /// Rendered on the server because the values are the *mod's* types
    /// -- RON carries tagged values the host deliberately does not
    /// understand (see `primitive_modapi::manifest`) -- and a client
    /// that received them raw would need a copy of that vocabulary to
    /// print a number.
    pub settings: Vec<(String, String)>,
}

pub const MAX_USERNAME_LEN: usize = 24;
pub const MAX_CHAT_LEN: usize = 256;

/// What a player is wearing and what is in their hand.
///
/// ## Why this rides in the snapshot instead of a message of its own
///
/// Everything else the server owns about a body -- health, hunger, the
/// pack, the worn set itself (`EquipmentState`) -- is sent *on change*,
/// which is the right shape for a number only its owner can see. This
/// is the first thing about a player that other people look at, and
/// that changes what "on change" costs: a message sent when a helmet
/// goes on reaches whoever is standing there at that moment, and
/// everybody who walks up afterwards sees a bare head until the next
/// time it changes. Getting that right means the server remembering
/// which of its players has been told about which other player's
/// sleeves, and re-sending on every entry into an interest radius --
/// a per-pair table, kept correct across joins, deaths, teleports and
/// the radius edge, to save some bytes.
///
/// So it rides in the snapshot, which is already the complete truth
/// about everyone nearby, once a tick. A player who puts a helmet on is
/// seen in it on the next tick by everyone who can see them, with no
/// bookkeeping anywhere, and a dropped snapshot corrects itself fifty
/// milliseconds later.
///
/// ## What it costs
///
/// Twenty-four bytes: eleven worn positions (both layers, the hands and
/// the shoulders) and one held block, at two bytes each, with no length
/// prefix because the array is a fixed size (a `Vec` would spend eight
/// more bytes per player per tick on a length both ends already know).
/// It was ten when there were four garments and a hand. At the default
/// twenty ticks a second that is **480 bytes per second, per visible
/// player, per recipient** -- and the densest case the interest radius
/// allows, sixteen players in sight of each other, about 115 kB/s
/// across the whole server. Against the
/// 32 kB a *single* chunk costs to stream, that is not a number worth
/// designing around.
///
/// ## Block ids rather than anything cleverer
///
/// Four garments out of twelve and one held block out of a couple of
/// hundred would fit in far less. It is not worth it: an index into the
/// garment table is a second numbering that both sides have to agree
/// on, and the day somebody adds a garment it is a numbering that can
/// disagree *silently* -- a helmet drawn as boots. A block id is the
/// name the rest of the game already uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Outfit {
    /// Indexed by `equipment::Slot::index`. `BLOCK_AIR` for an empty
    /// slot, which is how the rest of the game already says "nothing"
    /// -- an `Option<BlockId>` would be a tag byte per slot per tick to
    /// express what a zero expresses for free.
    ///
    /// **Every position, both layers** (`equipment::POSITIONS`): the seven
    /// places' outer layer at their own index and the clothing under the
    /// first four after them -- the same numbering `Equipment` keeps, so
    /// the outfit is the worn set's blocks and nothing to translate.
    pub worn: [BlockId; crate::equipment::POSITIONS],
    /// What is in the selected hotbar slot, or `BLOCK_AIR` for an empty
    /// hand.
    pub holding: BlockId,
}

impl Outfit {
    /// Nothing on and nothing in hand.
    pub const BARE: Outfit = Outfit {
        worn: [crate::types::BLOCK_AIR; crate::equipment::POSITIONS],
        holding: crate::types::BLOCK_AIR,
    };

    /// What is worn under the outer layer on one body part, or `BLOCK_AIR`
    /// -- always for the places that have one layer.
    #[inline]
    pub fn under_in(&self, slot: crate::equipment::Slot) -> BlockId {
        if slot.index() >= crate::equipment::LAYERED {
            return crate::types::BLOCK_AIR;
        }
        self.worn
            .get(crate::equipment::position(slot, crate::equipment::Layer::Under))
            .copied()
            .unwrap_or(crate::types::BLOCK_AIR)
    }

    /// Puts a block on, at the position it is worn in. Not a rule -- the
    /// server's `Equipment` is that -- but the one way the tools and tests
    /// that draw an outfit dress one, so none of them works the numbering
    /// out by hand.
    pub fn put_on(&mut self, block: BlockId) {
        if let Some(at) = crate::equipment::position_of(block) {
            self.worn[at] = block;
        }
    }

    /// What is on one body part, or `BLOCK_AIR`.
    ///
    /// Indexed rather than matched, so a fifth slot is a row in
    /// `equipment::ALL_SLOTS` and nothing here.
    #[inline]
    pub fn worn_in(&self, slot: crate::equipment::Slot) -> BlockId {
        self.worn
            .get(slot.index())
            .copied()
            .unwrap_or(crate::types::BLOCK_AIR)
    }

    /// Whether there is anything to draw at all.
    ///
    /// The common case on a fresh world, and what lets the client skip
    /// the whole overlay pass for a player wearing nothing.
    #[inline]
    pub fn is_bare(&self) -> bool {
        *self == Outfit::BARE
    }
}

/// One player's state as sampled by the server on a given tick.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    /// Feet, in world space. `f64` for the reason every position on the
    /// wire is: see `PROTOCOL_VERSION`'s fifty-seven.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    /// What they look like: see [`Outfit`], which also carries the
    /// argument for why this is here rather than in a message of its
    /// own.
    pub outfit: Outfit,
    /// Standing, sitting or lying down. See [`Posture`].
    pub posture: Posture,
    /// What their hands are doing. See [`Gesture`].
    pub gesture: Gesture,
    /// How badly they are limping: 0 for a sound walk, 255 for the worst.
    ///
    /// **A broken leg was a number in the walker's own client and nothing
    /// anybody else could see.** `injury::Injuries::speed_factor` has slowed a
    /// fractured leg since fractures existed, and `survival` has had a walk
    /// that costs more when there is nothing left to spend it out of -- so on
    /// another screen a player who had just fallen down a shaft walked home at
    /// two thirds the pace with a perfectly even stride, which reads as
    /// somebody strolling rather than as somebody hurt. The pace crossed the
    /// wire (it is in the positions) and the *gait* did not.
    ///
    /// **One byte, and a scale rather than a flag**, for the reason
    /// [`Posture`] is a byte: a `bool` cannot tell a twisted ankle from a
    /// femur, and the interesting half of an injury is the part where somebody
    /// is still walking. Zero is a sound player, which is nearly every player
    /// nearly always, and a client that has never heard of the field reads a
    /// zero and draws what it drew before.
    ///
    /// Rejected: **sending the injuries themselves.** Which bone is broken is
    /// the hurt player's own business -- it is their screen that shows the
    /// body -- and a watcher only ever needs the one number the body language
    /// is made of. See `survival::limp` for where it comes from.
    pub limp: u8,
    /// **Which leg it is: the left one when true.**
    ///
    /// The limp was a scale and nothing else, and the figure on another screen
    /// always favoured its right leg -- so a player who had broken their left
    /// was watched limping on the wrong one, by the one person who had seen
    /// them fall. A `bool` beside the byte rather than a sign on it, because
    /// the byte is a severity everywhere it is read and a severity that can be
    /// negative is a clamp somebody forgets. Only a fracture has a side
    /// (`injury::Injuries::broken_leg`); exhaustion and a failing body favour
    /// the right, as every limp did before.
    ///
    /// Rejected, again: sending the injuries themselves -- which bone is
    /// broken is still the hurt player's own business, and "the left leg is
    /// the bad one" is a thing anybody watching can see.
    pub limp_left: bool,
    /// **What their arms are doing with a shield or a bow**: the top bit is
    /// a shield held up, the low seven how far a bow is drawn, 0 to 100.
    /// See [`Arms`] for the reading.
    ///
    /// **One byte on every player, and not a `Gesture` action**, because
    /// both are *states* that last -- a shield is up for as long as it is
    /// held and a draw grows for a second and is held for five -- and a
    /// gesture is a thing that happens once. Another screen draws the
    /// shield raised in front of the figure and the string drawn to its
    /// cheek from this (`player_model`), and the shot itself is the
    /// once-only [`Action::Loose`]. Appended on fifty-eight.
    pub arms: u8,
    /// **When this place was theirs**, on the server's clock in milliseconds
    /// (`players::Moved`): the moment their own client took the transform it
    /// came from, or the tick, if the server moved them itself.
    ///
    /// "Анимация работает будто в 30 фпс": a client sends its place on the
    /// first frame a twentieth of a second has passed -- every 50 to 67 ms
    /// -- and the server snapshots it every 50 on a clock of its own, so a
    /// tick carried nothing new as often as one in four and the next carried
    /// two sends' worth. Played back tick by tick that is a figure that
    /// stands still and then lurches, eight to twenty-two times a second
    /// (`remote_players::what_another_player_s_walk_looks_like_over_the_wire`).
    /// Played back on *this* clock, the samples are where they were when they
    /// were true, and a repeat of the last one is recognised as a repeat.
    /// Appended on sixty, which no release has spoken.
    pub moved_at: u32,
    /// Which of the skins they wear ([`SKINS`]), as the server gave it
    /// ([`default_skin`], or a plugin's `set_skin`). A number the receiver
    /// does not have reads as the first.
    pub skin: u8,
    /// **Looking about without turning** (`ClientMessage::FreeLook`): the
    /// head goes where `yaw` says and the body stays where it was, so a
    /// player glancing over their shoulder is drawn glancing, not spun
    /// round on their heels. Appended on sixty-four.
    pub free_look: bool,
}

impl PlayerState {
    /// Whether two lines draw the same figure, wherever it stands: the same
    /// clothes and hand, posture, skin, limp and arms, the same digging,
    /// and -- seated or abed, where the line's facing is the seat's or the
    /// bed's and not the look's -- the same facing, within a few degrees: on
    /// a stool the line's facing is the look, and a sitter looking about is
    /// not a figure that changed with every tick of it. What decides whether
    /// [`ServerMessage::YourFigure`] is sent again.
    pub fn same_figure(&self, other: &PlayerState) -> bool {
        let fixed_facing = matches!(self.posture, Posture::Sitting | Posture::Lying);
        self.outfit == other.outfit
            && self.posture == other.posture
            && self.skin == other.skin
            && self.limp == other.limp
            && self.limp_left == other.limp_left
            && self.arms == other.arms
            && self.gesture.digging == other.gesture.digging
            && (!fixed_facing || (self.yaw - other.yaw).abs() < 0.05)
    }
}

/// The reading of [`PlayerState::arms`].
///
/// **Which shield rides in the same byte**: a shield is up or a bow is
/// drawn, never both (the shield arm is the bow arm), so with the top bit
/// set the low seven are which of `arms::SHIELDS` it is rather than a draw --
/// what lets another screen draw the bound shield bound and the wooden one
/// wooden, for no byte more.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Arms {
    /// A shield held up in front, and which (`arms::SHIELDS`).
    pub guard: bool,
    pub shield_index: u8,
    /// How far a bow is drawn, 0..1.
    pub draw: f32,
}

impl Arms {
    const GUARD: u8 = 0x80;

    pub fn to_wire(self) -> u8 {
        if self.guard {
            return Self::GUARD | self.shield_index.min(0x7F);
        }
        let draw = if self.draw.is_finite() { (self.draw.clamp(0.0, 1.0) * 100.0).round() as u8 } else { 0 };
        draw.min(100)
    }

    /// A byte off the wire. A draw past a hundred is a full draw, the one
    /// reading that cannot draw a string past the archer's ear.
    pub fn from_wire(byte: u8) -> Arms {
        if byte & Self::GUARD != 0 {
            return Arms { guard: true, shield_index: byte & 0x7F, draw: 0.0 };
        }
        Arms { guard: false, shield_index: 0, draw: f32::from(byte.min(100)) / 100.0 }
    }

    /// The shield held up, if one is.
    pub fn shield(self) -> Option<BlockId> {
        self.guard.then(|| crate::arms::SHIELDS.get(usize::from(self.shield_index)).copied()).flatten()
    }
}

/// How a player's body is arranged: on their feet, on a seat, or lying
/// down.
///
/// **On the wire because nobody could see it.** Sitting and sleeping were
/// server state and nothing more: a sleeper was drawn standing upright in
/// the middle of their bed on every other screen, and a player on a stool
/// stood beside it. What another player looks like is the snapshot's job
/// (see `Outfit` for that argument), so this rides in `PlayerState`, and
/// for a sleeper the snapshot's `yaw` is the way the bed runs.
///
/// **One byte, not an enum tag.** bincode writes an enum's tag as a
/// `u32`, and three values in four bytes per player per tick is the waste
/// `Outfit` was designed around. An unknown byte reads as standing, the
/// one reading that cannot trap a figure in a pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum Posture {
    #[default]
    Standing,
    Sitting,
    Lying,
    /// Dead, and not yet respawned.
    ///
    /// **A dead player was a statue.** The server keeps a dead player in
    /// every snapshot until they press respawn -- their position is still
    /// theirs, and dropping them would read as a disconnect -- and nothing
    /// in the snapshot said they were dead, so on every other screen the
    /// figure went on standing over its own body. Only ever in
    /// `PlayerState`: the player's own `ServerMessage::Posture` never
    /// carries it, because the death screen is how a client learns it died.
    Fallen,
    /// In water past the waist: swimming, face down, rather than walking.
    ///
    /// **A swimmer was drawn walking on the lake bed.** The player's own
    /// physics has swum since water had a depth (`physics::Player::swimming`),
    /// and nothing told anybody else: on every other screen the figure stood
    /// upright in the water and strode through it, its legs pedalling at the
    /// pace of the stroke. Judged by the server against its own world at the
    /// waist (`waist_in_water`), the same line the client's physics swims at,
    /// so what everybody sees is what the swimmer's own body is doing.
    ///
    /// Only ever in `PlayerState`, like `Fallen`: a client knows it is
    /// swimming without being told, and the posture message is about
    /// furniture. The byte after `Fallen`, so a v56 client that is sent one
    /// draws a swimmer standing, which is what it drew already.
    Swimming,
    /// Astride a horse: legs either side of its back, hands at the reins.
    ///
    /// **Not `Sitting`**, which is a chair's pose -- knees bent in front,
    /// feet on the floor -- and a rider drawn that way sits *inside* the
    /// horse with their shins through its shoulders. In `PlayerState` for
    /// everybody who can see the rider (the server's `players::snapshot`),
    /// and in the rider's own `ServerMessage::Posture` so their own arms and
    /// shadow agree. The byte after `Swimming`, so an older client draws a
    /// rider standing on the saddle, which is wrong and harmless.
    Mounted,
    /// **Down and crawling**: health gone, not yet dead (`downed`). Face
    /// down and flat, pulling along on the arms.
    ///
    /// Only ever in `PlayerState`, like `Fallen`: a client learns it is down
    /// from `ServerMessage::Downed`. Not `Fallen`, which is a body that has
    /// stopped -- a downed player on another screen has to read as somebody
    /// who can still be reached in time, or nobody would run to help. The
    /// byte after `Mounted`, so an older client draws them standing, which is
    /// wrong and harmless.
    Crawling,
    /// **Crouched**: knees bent, back bowed, going slow and quiet -- the
    /// crouch key (`physics::Player::crouched`). The figure walks it in
    /// short soft steps rather than strides (`player_pose`).
    ///
    /// **In `PlayerState` for everybody, never in the player's own
    /// `ServerMessage::Posture`**: the client crouched itself and knows,
    /// and the posture message is about furniture. Said by the client
    /// (`ClientMessage::Crouch`) because it is a choice nothing in the
    /// world can show, and kept by the server only as long as the body is
    /// on its feet: a swimmer, a rider, a sitter or a downed body is drawn
    /// as that whatever the flag says (`players::player_state`). The byte
    /// after `Crawling`, so an older client draws a crouched player
    /// standing, which is wrong and harmless.
    Crouching,
}

impl From<u8> for Posture {
    fn from(byte: u8) -> Self {
        match byte {
            1 => Posture::Sitting,
            2 => Posture::Lying,
            3 => Posture::Fallen,
            4 => Posture::Swimming,
            5 => Posture::Mounted,
            6 => Posture::Crawling,
            7 => Posture::Crouching,
            _ => Posture::Standing,
        }
    }
}

impl From<Posture> for u8 {
    fn from(posture: Posture) -> u8 {
        posture as u8
    }
}

/// What a player's hands are doing, for everybody who can see them.
///
/// **On the wire because a player breaking a block was a statue.** The server
/// judged every swing, every edit and every mouthful and told nobody, so on
/// another screen a miner stood still until the block beside them vanished, a
/// spear was never thrust and a meal was never eaten ("анимаций игроков мало,
/// не видно как игрок ломает"). The model could draw a blow and nothing said
/// when.
///
/// **A state and a counter, not an event.** Digging lasts, so it is a flag the
/// snapshot carries for as long as it is true. A blow, a block set down and a
/// mouthful happen once, and a flag for those is missed by every client whose
/// snapshot falls either side of the tick it was set on -- so the last one is
/// named, a count of them rides beside it, and a client that sees the count
/// change starts that gesture from its beginning. A dropped snapshot costs
/// nothing, because the next one carries the same count. Two blows between two
/// snapshots are drawn as one: that is two blows inside a twentieth of a
/// second, which nothing in the game swings.
///
/// Rejected: **an event message per gesture**, sent to everybody near. It is
/// the bookkeeping `Outfit` turned down -- who is near enough now, and who
/// walks up a moment later -- for something that only matters while it is on
/// screen. Rejected too: **inventing the swing on the watching client** from a
/// block changing near somebody, which is a figure flailing at things other
/// people did.
///
/// Three bytes a player a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Gesture {
    /// Swinging at a block, for as long as they are -- what their client
    /// last said with `ClientMessage::Digging`, which the server lets lapse
    /// if it is not said again.
    ///
    /// **Read as "working what is in the hand"**, which with a fishing rod in
    /// it is winding up a cast: the watcher draws the rod back rather than
    /// chopping with it. See [`Action::Cast`] for the throw that ends it.
    pub digging: bool,
    /// The last thing they did that happens once.
    pub last: Action,
    /// How many of those there have been, wrapping. A change is a new one.
    pub count: u8,
}

impl Gesture {
    /// One more of `action`.
    pub fn made(&mut self, action: Action) {
        self.last = action;
        self.count = self.count.wrapping_add(1);
    }
}

/// A gesture that happens once. See [`Gesture`].
///
/// **One byte**, for the reason [`Posture`] is one; an unknown byte reads as
/// nothing, the one reading that cannot leave an arm in the air.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum Action {
    #[default]
    Nothing,
    /// A blow at a player, an animal or a raft: a swing, or with a spear in
    /// hand a thrust.
    Strike,
    /// A block set down.
    Place,
    /// Something eaten.
    Eat,
    /// A jug, a coconut or a river drunk from.
    Drink,
    /// A line thrown: the rod whipped forward off the wind-up.
    ///
    /// The wind-up before it rides [`Gesture::digging`], which to a watcher
    /// is "working what is in the hand" -- with a rod in it, drawing the rod
    /// back. Appended, so it rides fifty-seven's bump: an older client reads
    /// the byte as nothing, which is a cast with no arm, what it drew before.
    Cast,
    /// An arrow loosed: the string let go off a draw. The draw before it
    /// rides [`PlayerState::arms`]. Appended on fifty-eight.
    Loose,
    /// Grass mown: a blade swept low across the body. The mow is one swing
    /// at a turf (`garden::MOWN`), which the digging flag already shows as a
    /// chop -- and a chop at the ground reads as somebody digging a hole, not
    /// cutting hay. Appended on sixty.
    Mow,
    /// Something thrown: the arm whipped over from behind the shoulder and
    /// down through the release (`fight::throw` on the server). It was sent
    /// as a [`Action::Strike`], which with a spear in the hand is a thrust --
    /// the watcher saw a spear driven out level a step and a spear fly off
    /// thirty blocks. The wind-up before it rides [`Gesture::digging`], as a
    /// rod's does, while the thing wound back is a spear. Appended on
    /// eighty-five.
    Throw,
}

impl From<u8> for Action {
    fn from(byte: u8) -> Self {
        match byte {
            1 => Action::Strike,
            2 => Action::Place,
            3 => Action::Eat,
            4 => Action::Drink,
            5 => Action::Cast,
            6 => Action::Loose,
            7 => Action::Mow,
            8 => Action::Throw,
            _ => Action::Nothing,
        }
    }
}

impl From<Action> for u8 {
    fn from(action: Action) -> u8 {
        action as u8
    }
}

pub type EntityId = u64;

/// Which simulation an entity id came from.
///
/// **Three simulations put entities into the same snapshot** -- falling
/// blocks, dropped stacks and animals -- and each of them counted its
/// own from one. The client keys its entity table on the id alone, so a
/// falling block and an animal that both happened to be number seven
/// were one row in that table, and whichever was written last won.
/// Animals are appended after falling blocks, so the animal always won.
///
/// That is the bug a player described as sand "falling instantly, or
/// after a pause with no animation, or not at all": the block *was* in
/// the air on the server the whole way down, sending a position every
/// tick, and the client was drawing a deer at that row instead. All the
/// player ever saw was the cell going empty and, a moment later, a cell
/// further down filling in -- a teleport whose length is how far the
/// sand fell, which is exactly why one block looked fine and five did
/// not.
///
/// The cure is that an id says where it came from. The top eight bits
/// are the source and the remaining fifty-six are that simulation's own
/// count, so the three spaces cannot meet however long a server runs.
///
/// Two alternatives were rejected. **One shared counter in the server's
/// context**: correct, and it makes all three simulations unconstructible
/// without a server, which is what they are each unit-tested without
/// today. **Keying the client's table on `(kind, id)`**: also correct
/// for the three that exist, and it leaves two simulations free to
/// disagree about who owns number seven -- so the fourth thing that
/// replicates an entity brings this straight back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntitySource {
    FallingBlock = 1,
    Item = 2,
    Animal = 3,
    /// See `raft`. The fourth simulation, and exactly the case the note
    /// above was written for: without a source of its own, raft number one
    /// and falling block number one would be one row on the client.
    Raft = 4,
    /// An arrow, in the air or stuck in something. See `archery`.
    Arrow = 5,
}

/// How many low bits of an [`EntityId`] belong to the source's own
/// counter. Fifty-six of them: a server would have to drop a hundred
/// million blocks a second for two thousand years to run out.
const ENTITY_ORDINAL_BITS: u32 = 56;

/// The id under which a simulation's `ordinal`th entity is replicated.
///
/// `ordinal` is whatever the simulation counts internally, from one. It
/// is masked rather than checked: an id that wrapped would collide with
/// the same source's own oldest entity, which is a duplicate id inside
/// one simulation and nothing the others can see.
#[inline]
pub fn entity_id(source: EntitySource, ordinal: u64) -> EntityId {
    ((source as u64) << ENTITY_ORDINAL_BITS) | (ordinal & ((1u64 << ENTITY_ORDINAL_BITS) - 1))
}

/// Which simulation issued this id, if any did.
///
/// For tests and for a log line that has to say what it is looking at;
/// nothing in the game logic asks, because the kind travels in
/// [`EntityKind`] where the renderer can act on it.
#[inline]
pub fn entity_source(id: EntityId) -> Option<EntitySource> {
    match id >> ENTITY_ORDINAL_BITS {
        1 => Some(EntitySource::FallingBlock),
        2 => Some(EntitySource::Item),
        3 => Some(EntitySource::Animal),
        4 => Some(EntitySource::Raft),
        5 => Some(EntitySource::Arrow),
        _ => None,
    }
}

/// What an animal is doing, as far as its body shows it.
///
/// **The server has always known and never said.** An animal's mind is a
/// dozen states -- grazing, at the water with its head down, wary and looking
/// about, stalking something, dozing through the small hours -- and what
/// crossed the wire was a position and a facing, so on screen every one of
/// them was the same box walking or the same box standing. A deer that had
/// stopped at a river for four seconds and a deer that had stopped for no
/// reason were the same picture, which is why the drinking was invisible
/// enough to need a paragraph of its own in `server::logic::animals` to
/// explain how a player was supposed to infer it.
///
/// **A posture, not the mind.** The server's `Mind` has fifteen-odd values,
/// several of which are about *why* rather than about what a body looks like,
/// and half of them change twice a second. What is sent is the handful an eye
/// tells apart at thirty blocks: head down, head up, crouched, asleep. A
/// client cannot tell a deer fleeing a wolf from a deer fleeing a player and
/// does not need to -- it can see both running.
///
/// **One byte, for the reason [`Posture`] is one**, and an unknown byte reads
/// as [`Attitude::Easy`]: the reading that cannot trap an animal with its head
/// in the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum Attitude {
    /// Nothing in particular: walking, standing, running, being a box that
    /// goes about its business. Most of every animal's life, and the value a
    /// client falls back on for anything it does not recognise.
    #[default]
    Easy,
    /// Head up and looking: something was heard, or the feeding bout is
    /// between mouthfuls. The pose that makes a herd read as watchful rather
    /// than as scenery.
    Alert,
    /// Head down in the grass, eating.
    Feeding,
    /// Head down at the water's edge, lower than feeding and reaching
    /// forward: see the server's `Mind::Drink`.
    Drinking,
    /// Crouched and coming on slowly: a wolf's or a lion's stalk, before the
    /// burst. The one attitude that belongs to a predator alone.
    Stalking,
    /// Asleep on its feet, or resting out the middle of the day in the shade.
    /// Head low, and nothing moving.
    Dozing,
    /// **Dead, and going down.** The second or so between the killing blow
    /// and the carcass: the server keeps the body as an entity for
    /// `animals::FALL_SECONDS`, still moving under gravity and its last
    /// shove, and a client rolls it onto its side with the legs gone stiff
    /// (`animal_model::Motion::fallen`). Then the entity goes and the carcass
    /// block is laid where the body came to rest.
    ///
    /// **An attitude, not a message of its own**, because it is exactly what
    /// this byte is for -- what the body is doing, for everybody who can see
    /// it -- and it arrives in the same snapshot as the position the body is
    /// falling through. A `Died` event beside the snapshot would be two things
    /// that can arrive in either order. Appended, for the byte's reason: an
    /// old client reads a 6 as `Easy`, and sees an animal stand still for a
    /// second before its carcass appears, which is what it saw before.
    Dying,
    /// **Lying down**, legs folded under it: the deep rest of the middle of
    /// the day and the small hours, where `Dozing` is resting on its feet.
    ///
    /// Appended, for `Dying`'s reason. **It costs the animal something**, and
    /// that is why it is on the wire at all rather than a pose the client
    /// picks: a lying animal has to get up before it can run (the server's
    /// `RISING_SECONDS`), so a herd bedded down in the long grass is the one
    /// herd a careful player can get close to -- and a player has to be able
    /// to see which herd that is.
    Resting,
    /// **Frozen, head high, facing what it heard**: the half second between
    /// noticing something and deciding about it. What a deer does before it
    /// bolts, and the moment a player who stops dead can still turn into
    /// nothing at all (the server's `FREEZE_SECONDS`).
    Startled,
    /// **In the water on purpose**: swimming with its head up, or sitting on
    /// the surface. Sent rather than guessed because the client does not
    /// know where the water is round an animal without asking its chunks
    /// for every one every frame, and the server already knows.
    Swimming,
    /// **A bird with its wings open**: in the air, or on the ground in the
    /// moment before it leaves it (the server's `WINGS_OPEN_SECONDS`).
    ///
    /// Appended, for `Dying`'s reason. **Sent rather than read off the speed**,
    /// which is what the client did, and why birds folded their wings in the
    /// wrong place: a bird slowing for a landing dropped under the speed line
    /// in the air and came down the last of the way with its wings shut, and
    /// one leaving the ground was already off it before it was fast enough to
    /// have wings. Whether its feet are on the ground is the server's to know,
    /// and it is what the wings answer to: open before the feet leave the
    /// ground, shut the moment they touch it.
    Flying,
    /// **Drawn in**: a turtle in its shell, a sand viper under the sand. The
    /// head and the legs are not out, and a blow mostly finds shell or sand
    /// (the server's `small::HIDDEN_TAKES`).
    Hiding,
    /// **Warning off**: a snake raised and hissing, a cobra's hood spread, an
    /// ostrich with its wings up over a nest -- the one pose that says "one
    /// step nearer and it strikes". Seen and heard by everybody near, because
    /// it is what the decision to walk round is made on.
    Warning,
    /// **Holding on**: a python wrapped round what it has caught. The prey is
    /// named by where it is, not here.
    Gripping,
}

impl From<u8> for Attitude {
    fn from(byte: u8) -> Self {
        match byte {
            1 => Attitude::Alert,
            2 => Attitude::Feeding,
            3 => Attitude::Drinking,
            4 => Attitude::Stalking,
            5 => Attitude::Dozing,
            6 => Attitude::Dying,
            7 => Attitude::Resting,
            8 => Attitude::Startled,
            9 => Attitude::Swimming,
            10 => Attitude::Flying,
            11 => Attitude::Hiding,
            12 => Attitude::Warning,
            13 => Attitude::Gripping,
            _ => Attitude::Easy,
        }
    }
}

/// How long a killed animal is kept as a body going down before its carcass
/// is laid, in seconds: see [`Attitude::Dying`]. Here, beside the attitude,
/// because both sides read it -- the server keeps the body this long
/// (`animals::FALL_SECONDS`) and the client times the roll inside it
/// (`animal_model::FALL_SECONDS`) -- and two copies of one number is a roll
/// that ends after the carcass has already appeared.
pub const DEATH_FALL_SECONDS: f32 = 0.8;

impl From<Attitude> for u8 {
    fn from(attitude: Attitude) -> u8 {
        attitude as u8
    }
}

/// What an entity is. Kept as an enum rather than a free id so the
/// client can't be asked to render something it doesn't understand.
///
/// `PartialEq` and no `Eq`: an animal carries a facing and a hurt
/// flash, both of them floats, and `Eq` on a float is a promise this
/// type cannot make. Nothing compares entity kinds for anything but
/// equality in a test, so the weaker trait costs nothing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EntityKind {
    /// A block in mid-fall. `block` is what it will become when it
    /// lands, and what it's drawn as.
    FallingBlock { block: BlockId },
    /// A dropped stack lying in the world, waiting to be picked up.
    /// Drawn as a small copy of the block it is.
    Item { block: BlockId, count: u32 },
    /// A living thing. The server decides everything about it; this is
    /// what the client needs in order to draw one.
    ///
    /// `yaw` rather than a velocity, because facing is the only part of
    /// an animal's motion the client cannot infer: position comes twice
    /// a tick and is interpolated the way every other entity's is, but a
    /// deer that has stopped is still looking somewhere, and a box that
    /// snaps to face its last direction of travel reads as a bug.
    ///
    /// `hurt` is a flash rather than a health bar -- how recently it was
    /// hit, 0..1, decaying on the server. A number the client turns into
    /// a red tint for a fraction of a second, which is the whole of the
    /// feedback a swing needs. A full health figure would invite a health
    /// bar over every animal, and a world of health bars is a world of
    /// interface rather than of animals.
    ///
    /// `attitude` is what the animal is *doing*, as far as a body says it:
    /// see [`Attitude`], which is where the argument for it lives.
    ///
    /// `growth` is how grown it is, 255 for an adult: see `youth::to_wire`.
    /// A client draws a young animal at `youth::size` of its species and aims
    /// at a box that size, which is the box the server checks a blow against.
    Animal {
        species: crate::animals::Species,
        yaw: f32,
        hurt: f32,
        attitude: Attitude,
        growth: u8,
        /// What it is wearing and who is on it, as `horse::TACK_*` bits:
        /// a saddle, saddlebags, a rider, a halter, the herd's stallion.
        ///
        /// **A byte on every animal for the one species that wears
        /// anything**, and that is the cheap way round. A second entity
        /// kind for a horse would be a second arm in every match over
        /// animals -- the aim, the hit box, the model, the sounds -- for the
        /// sake of a saddle drawn on its back; a byte that is nought on a
        /// deer costs one byte. Zero reads as a wild animal with nothing on,
        /// which is the one reading that cannot put a rider on a boar.
        tack: u8,
        /// **Which way its head is turned off its body**, in hundredths of a
        /// radian: positive to its right, the way a growing yaw turns
        /// (`Camera::right_horizontal`). Nought is straight ahead.
        ///
        /// The one thing about an animal's attention a player reads before
        /// anything else, and the server is the only side that knows what it
        /// is attending to: a deer that heard a twig break to its left turns
        /// its head left before its body, and a wolf watching a person keeps
        /// its eyes on them while it walks round. Derived from where the
        /// animal last placed a threat (`animals::Animal::threat_at`) and
        /// clamped to what a neck does; a byte, because a neck does not need
        /// finer than a degree.
        glance: i8,
    },
    /// A raft on the water. The entity's `y` is its waterline -- see
    /// `raft::Body`.
    ///
    /// **Velocity and turn are sent, unlike an animal's**, because two
    /// clients need them. The one rowing predicts its raft ahead of the
    /// server and has to correct toward where the server's raft *will* be
    /// when the correction lands, which is a position plus a velocity; and
    /// everyone standing on a raft is carried by it, so the deck under
    /// them has to be where the raft is going, not where the last snapshot
    /// left it. Five floats more per raft per tick, for a handful of rafts.
    ///
    /// `stroke` is what the oars are doing, so another player sees them
    /// pulling -- and sees them still when nobody is at them. `hurt` is the
    /// animal's flash: a blow on the timber.
    ///
    /// `sail_angle` is how far the yard is braced round from square
    /// (`raft::Body::sail_angle`). Sent to everyone and not only to the
    /// hand on it, because it is the one thing about a raft that says what
    /// it is *about* to do: a sail braced across the wind is a raft that
    /// is going somewhere, and everyone watching it -- and every client
    /// drawing the yard -- has to be looking at the same angle.
    Raft {
        yaw: f32,
        vx: f32,
        vz: f32,
        spin: f32,
        sail: bool,
        sail_angle: f32,
        stroke: f32,
        hurt: f32,
    },
    /// **An arrow**: in the air, stuck in the ground or a tree, or stuck in
    /// an animal. `block` is which arrow (its head and its paste), and
    /// `velocity` which way it is going -- or, stuck, which way it was going
    /// when it stopped, which is the way the shaft points out of the wood.
    ///
    /// **The velocity is sent, and the client flies it**, on `Raft`'s
    /// argument and a stronger one: an arrow crosses two blocks between two
    /// snapshots, and a straight line between samples twenty times a second
    /// is a polygon, not an arc. Every client runs the same flight
    /// (`archery::Flight`) from what it was told and is corrected by the
    /// next snapshot; the one that loosed it has been flying its own since
    /// the fingers opened. `shooter` is so that client can recognise its own
    /// arrow when the server's copy arrives and let the server's take over.
    ///
    /// Appended on fifty-eight.
    ///
    /// `lodged` is the animal it is in, and where in it (ninety): see
    /// [`Lodged`]. `None` for an arrow in the air, in a block or in a
    /// carcass.
    Arrow {
        block: BlockId,
        velocity: [f32; 3],
        stuck: bool,
        shooter: PlayerId,
        lodged: Option<Lodged>,
    },
}

/// **An arrow in a living animal, in the animal's own frame**: which animal,
/// where its point is from the animal's middle and which way its shaft
/// points, both `(along, up, across)` in blocks with along toward the head --
/// what the server keeps (`arrows::Where::InAnimal`), and never changes
/// while the arrow is in it.
///
/// «Стрелы попадая в животное могут висеть в воздухе», and «когда животное
/// со стрелой умирает ... стрелы телепортируются». The arrow used to be
/// drawn where the snapshot put it: the server's middle of the animal and
/// the server's facing, with the point turned rigidly with it. The animal
/// is drawn by the client -- its facing eased, its head down to the grass,
/// lying on its hip, a leg mid-stride, rolled onto its side as it dies --
/// none of which the server knows, so an arrow in the head of a grazing
/// deer stood in the air where the head would be if it were looking up,
/// one in a resting deer a hand over its back, and through the whole death
/// fall every arrow stayed where the animal had stood, to jump into the
/// carcass when the block came. With the place in the animal on the wire,
/// the client puts the arrow on the part it is in, as that part is drawn
/// (`animal_model::ArrowAnchor`).
///
/// Rejected: **the client working the animal and the offset out** from the
/// two positions it already has. An arrow a tick behind the animal it rides
/// is a quarter of a block off at a run, two animals touching are two
/// candidates, and a dying animal is not moved by the server at all -- the
/// one thing every case needs is the one number the server already keeps.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lodged {
    pub animal: EntityId,
    pub offset: [f32; 3],
    pub heading: [f32; 3],
}

/// One entity as sampled by the server on a given tick.
///
/// Entities are replicated the same way players are: a per-tick
/// snapshot of everything near the recipient, with no explicit despawn
/// message. A client drops anything it stops hearing about, which means
/// a lost despawn can't leave a permanent ghost -- the failure mode is
/// an entity lingering for a fraction of a second.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EntityState {
    pub id: EntityId,
    pub kind: EntityKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// A single block change, for batched updates.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BlockChange {
    pub global_x: i32,
    pub global_y: i32,
    pub global_z: i32,
    pub block_id: BlockId,
}

/// Why the server is disconnecting someone. Kept as an enum rather than a
/// free string so a client (or a future admin UI) can react per-reason.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DisconnectReason {
    ProtocolMismatch { server_version: String },
    ServerFull,
    Banned,
    Timeout,
    AntiCheat(String),
    RateLimited,
    ServerShutdown,
    Other(String),
    // ---- sixty, appended: an old client never reads these (it is refused
    // by version first), but their places are on the wire all the same ----
    /// The server has a password of its own and this was not it -- or there
    /// was none. Two answers in one variant because the client does one
    /// thing with both, which is ask; `wrong` only decides the words.
    ServerPassword { wrong: bool },
    /// The server wants to know who this is and nobody told it in time:
    /// the login window was left unanswered, or there is nothing on the
    /// server able to ask. See `primitive_server::net::gate`.
    NotVerified,
    /// Too many wrong passwords in a row; the door stays shut this long.
    TooManyAttempts { wait_secs: u32 },
    // ---- seventy-six, appended ----
    /// The native Rust mods that must be on both ends are not the same on
    /// both: the door's words, one clause a mod (`rustmod::compare` on the
    /// server), naming each mod and both versions.
    Mods(String),
}

impl std::fmt::Display for DisconnectReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DisconnectReason::ProtocolMismatch { server_version } => {
                write!(f, "protocol mismatch (server speaks v{server_version})")
            }
            DisconnectReason::ServerFull => write!(f, "server is full"),
            DisconnectReason::Banned => write!(f, "banned"),
            DisconnectReason::Timeout => write!(f, "timed out"),
            DisconnectReason::AntiCheat(d) => write!(f, "anti-cheat: {d}"),
            DisconnectReason::RateLimited => write!(f, "too many requests"),
            DisconnectReason::ServerShutdown => write!(f, "server shutting down"),
            DisconnectReason::Other(d) => write!(f, "{d}"),
            DisconnectReason::ServerPassword { wrong: false } => {
                write!(f, "this server asks for a password")
            }
            DisconnectReason::ServerPassword { wrong: true } => {
                write!(f, "that is not this server's password")
            }
            DisconnectReason::NotVerified => {
                write!(f, "the server did not let you in: nobody answered its login window in time")
            }
            DisconnectReason::Mods(why) => write!(f, "the mods differ: {why}"),
            DisconnectReason::TooManyAttempts { wait_secs } => {
                write!(f, "too many wrong passwords; try again in {wait_secs} s")
            }
        }
    }
}

/// Which of the two open inventories a chest gesture is about.
///
/// A side and a slot rather than one number over both, because the two
/// inventories are two different things on the server -- one belongs to
/// the player and one to a place in the world -- and a single index
/// space would mean a client could name a chest slot where a pack slot
/// was expected by getting the arithmetic wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// The player's own pack, hotbar included.
    Pack,
    /// The chest they currently have open.
    Chest,
}

/// Messages the client sends to the server. The server is the sole source
/// of truth (авторитативный сервер) -- the client only ever *requests*
/// things, it never asserts world state directly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientMessage {
    /// Must be the first message on the connection.
    Hello {
        protocol_version: String,
        username: String,
    },
    RequestChunk(ChunkPos),
    /// Batched form of `RequestChunk` -- one message for a whole new
    /// render-distance ring instead of ~50.
    RequestChunks(Vec<ChunkPos>),
    SetBlock {
        global_x: i32,
        global_y: i32,
        global_z: i32,
        block_id: BlockId,
    },
    /// "My feet are here, looking this way." Rate-limited client-side and
    /// re-validated server-side (see the server's `anticheat` module --
    /// this is exactly the message a cheat client would lie in).
    UpdateTransform {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
        /// **The sender's own clock when it took this transform, in
        /// milliseconds** -- strictly increasing, so the server still detects
        /// reordering and replay with it (`AntiCheat::check_transform`) -- and
        /// now also *when* the place was true, which is what another screen
        /// plays the walk back on (`PlayerState::moved_at`). It was a counter
        /// that said only "after the last one". A client that sends faster
        /// than a millisecond is given one more than the last
        /// (`stamp_transform`).
        sequence: u32,
    },
    Chat(String),
    /// "Am I an operator?"
    ///
    /// **Asked because a menu has to be drawn before it is used.** The
    /// give menu (`ui::give_screen`) is the operator's command `/give`
    /// with a page in front of it, and a page that opens for everybody
    /// and then refuses everybody is a page that reads as broken. The
    /// client cannot work the answer out for itself: who is an operator
    /// is the server's profiles and its own `local_operator`, neither of
    /// which is on the wire.
    ///
    /// Asked again every time the journal is opened rather than once at
    /// the handshake, because `/op` takes effect on the next command and
    /// not on the next login -- a flag settled at the door would be
    /// wrong for as long as the session lasted.
    AmIAnOperator,
    /// Reply to `ServerMessage::Ping`, echoing the nonce back.
    Pong {
        nonce: u64,
    },
    /// "Move the stack in `from` onto `to`."
    ///
    /// Merged if the two hold the same block, swapped otherwise. It was
    /// a plain swap in v5, which meant two part-stacks of stone could
    /// never be made into one.
    MoveSlots {
        from: u8,
        to: u8,
    },
    /// "Put half of `from` in `to`." `to` has to be empty or hold the
    /// same block.
    SplitSlot {
        from: u8,
        to: u8,
    },
    /// "Send this stack between the bar and the pile behind it" -- the
    /// shift-click. Which way round is decided by where the slot is, so
    /// there is nothing here to get wrong.
    QuickMoveSlot {
        slot: u8,
    },
    /// "Tidy the storage rows." The hotbar is left alone: where things
    /// sit on the bar is an arrangement the player made.
    ///
    /// **Nothing in this client sends it any more, and it is still
    /// honoured.** The pack screen's TIDY PILE button is gone -- see the
    /// note where it used to be in `inventory_screen` -- but a message
    /// the server understands is not the same thing as a button, and
    /// three parties still depend on this one: an older client on a
    /// newer server, a mod, and the server's own integration tests,
    /// which use it as the cheapest gesture that always answers with an
    /// inventory. Deleting the variant would be a protocol break bought
    /// for nothing.
    SortInventory,
    /// "Tidy the container I have open."
    ///
    /// The same gesture as `SortInventory`, aimed at the other side of
    /// the screen. A chest is the *one* place a player accumulates
    /// forty part-stacks of nine things, and it was the one place with
    /// no way to fold them together.
    SortChest,
    /// "Throw this out." `whole_stack` is the shift-click: all of it
    /// rather than one.
    DropSlot {
        slot: u8,
        whole_stack: bool,
    },
    /// "Make recipe number `index`, up to `times` of it." An index
    /// rather than a description of the recipe, so a client can only ask
    /// for one the server also has -- it looks the index up in its own
    /// table. The server stops early when the ingredients or the room
    /// run out, so `times` is an ask rather than a promise.
    Craft {
        index: u16,
        times: u8,
    },
    /// Which hotbar slot is selected, so the server knows what a
    /// placement should spend.
    SelectSlot {
        slot: u8,
    },
    /// "Open the chest at that cell."
    ///
    /// The server checks it is within reach and that the cell really
    /// holds a chest, then answers with `ChestState` and remembers which
    /// chest this player has open. Every gesture below is against *that*
    /// chest and carries no position of its own, so a client cannot
    /// reach into a chest across the map by naming it.
    OpenChest {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// "I am done with it." Also sent when the screen closes for any
    /// other reason, so the server stops sending updates for it.
    CloseChest,
    /// "Move this slot onto that one." `half` is the right-click: half
    /// the stack rather than all of it.
    ///
    /// Both sides may be the pack or the chest, so this one message is
    /// also how things are rearranged *within* an open chest.
    ChestMove {
        from: (Side, u8),
        to: (Side, u8),
        half: bool,
    },
    /// "Send this slot to the other side" -- the shift-click. Which way
    /// round is decided by which side it is on, so there is nothing here
    /// to get wrong.
    /// Everything that fits, in one gesture.
    ///
    /// One message rather than forty `ChestQuickMove`s, for two
    /// reasons: a burst of forty is exactly what the message rate limit
    /// exists to stop, and a bulk transfer that is *partly* applied
    /// because the fortieth was dropped is worse than one that is not
    /// applied at all.
    ChestBulkMove {
        /// True to send the pack into the chest, false to empty the
        /// chest into the pack.
        to_chest: bool,
    },
    ChestQuickMove {
        side: Side,
        slot: u8,
    },
    /// "I swung at that player."
    ///
    /// Deliberately the whole of the message. No damage figure, no
    /// position, no direction: the server has its own copy of where
    /// everyone is and its own idea of what a punch is worth, and the
    /// only thing it cannot work out for itself is who was aimed at.
    /// See `primitive_shared::combat` for what it checks.
    Attack {
        target: PlayerId,
    },
    /// The same swing, aimed at something that is not a player.
    ///
    /// A separate message rather than a widened `Attack`, because the
    /// two id spaces are separate: player ids and entity ids are both
    /// `u64` and mean different things, and one message carrying either
    /// would be a message whose meaning depends on which of two tables
    /// the number happens to be found in. That is exactly the kind of
    /// ambiguity an anti-cheat has to resolve, and it should not have to.
    AttackEntity {
        target: EntityId,
    },
    /// "I am swinging at a block that is coming apart" -- or "I have
    /// stopped".
    ///
    /// **What the arm is doing, and nothing it decides.** Breaking is still
    /// `SetBlock` at the end of the swing, judged by the server as it always
    /// was; this changes a figure on other people's screens and nothing in the
    /// world, so there is nothing in it to cheat with. Sent when it changes
    /// and every half second while it is true, and the server lets it lapse
    /// (`players::DIGGING_LAPSES_AFTER`), so a client that drops mid-swing does
    /// not leave a figure hammering at nothing. See [`Gesture`].
    ///
    /// Rejected: working it out on the server from the edits it accepts.
    /// Iron ore is thirteen seconds of swinging and one edit, so the arm would
    /// move once, at the end, which is the statue this exists to cure.
    Digging {
        digging: bool,
    },
    /// "Eat what is in that slot."
    ///
    /// A slot rather than a block id, for the reason `DropSlot` takes
    /// one: the server's copy of the pack is the real one, and a client
    /// naming a *block* would be a client asking to eat something it
    /// might not have. The server checks the slot holds food and that
    /// eating it would do anything at all -- a haunch spent on a full
    /// stomach is an item destroyed.
    Eat {
        slot: u8,
    },
    /// "Put what is in this slot of my pack on that part of my body."
    ///
    /// The gesture the mannequin exists for: a bandage picked up out of the
    /// pack and dropped on a bleeding arm. **A slot and a part, and nothing
    /// about the wound**, on the rule `Eat` follows -- the server reads the
    /// item out of its own copy of the pack and the wound out of its own
    /// copy of the body, so a client can neither dress a wound it does not
    /// have nor spend a bandage it was never given. The part is an index
    /// into `injury::Part::ALL`; out of range is silence.
    ///
    /// Whether the item suits the wound is the server's to decide (see
    /// `injury::Injuries::treat`), and a refusal keeps the item and says why.
    TreatInjury {
        slot: u8,
        part: u8,
    },
    /// "I right-clicked that block, and I did not mean to place
    /// anything."
    ///
    /// The gesture that was missing. A right click used to be one of two
    /// things -- put a block against this face, or open the chest -- and
    /// a fire needs a third: strike a spark into it, or feed it what is
    /// in your hand. Rather than teach `SetBlock` to sometimes not set a
    /// block, this says plainly what it is.
    ///
    /// What it does is decided entirely by the server from the block at
    /// the cell and what the player is holding, so this carries neither.
    /// A client that could name the *effect* could light a fire with an
    /// empty hand.
    UseBlock {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// "Get up": off the bed, or off the stool.
    ///
    /// **What "press any key to get up" was missing.** The screen said it
    /// and nothing sent it: the only way out of a bed was a right click on
    /// that bed, from a body the client had stopped moving. A message of
    /// its own rather than a second `UseBlock`, because getting up is not
    /// about a cell -- a sleeper whose bed was just broken has none to name.
    StandUp,
    /// "Put on whatever is in this slot of my pack."
    ///
    /// A slot rather than a block, on the same rule `Eat` follows: the
    /// server's copy of the pack is the real one, and a client naming a
    /// *block* would be a client asking to wear something it might not
    /// have.
    ///
    /// Which body part it goes on is not in the message either, because
    /// it is a fact about the garment (`equipment::slot_of`) rather than
    /// a choice -- so there is nothing here for a client to get wrong or
    /// to lie about.
    Equip {
        slot: u8,
    },
    /// "Take off what is on this body part and put it in my pack."
    ///
    /// The index is a position (`equipment::position`): a place's outer
    /// layer at the slot's own index, the clothing under it past
    /// `equipment::SLOTS`. Out of range is silence, like every other
    /// out-of-range index in this protocol.
    Unequip {
        slot: u8,
    },
    /// "Pour what is in `from` into the jug in `jug`."
    ///
    /// Two slots and nothing else. Not *how much*: a pour is all of it
    /// that fits, because a player choosing a number is a second screen
    /// and the thing they actually want is a full jug. Not *what*
    /// either -- the server reads both slots out of its own copy of the
    /// pack, on the same rule `Eat` and `Equip` follow, so a client
    /// naming a block would be a client asking to pour something it
    /// might not have.
    ///
    /// The server re-checks all three of the rules the client used to
    /// offer the gesture: that `from` really holds something that pours
    /// (`types::pours`), that `jug` really holds an empty jug or one
    /// already holding the same goods, and that the result is inside
    /// `inventory::JUG_UNITS`.
    PourIntoJug {
        from: u8,
        jug: u8,
    },
    /// "Tip that jug out into my pack."
    ///
    /// Whatever will not fit stays in the jug rather than falling on the
    /// floor or ceasing to exist, so this is safe to send against a full
    /// pack and the client does not have to work out in advance whether
    /// there is room.
    EmptyJug {
        slot: u8,
    },
    /// "Take what is in the jug in `jug` out into `to`" -- all of it, or
    /// half when `half` is set.
    ///
    /// The third gesture on a jug, and the one opening it needed:
    /// `EmptyJug` tips everything into wherever the pack has room, which
    /// is right for a shift-click and wrong for a player dragging seven
    /// seeds out onto the square beside the hoe. **A slot to land in, and
    /// no count**, on the rule `PourIntoJug` states -- the server reads
    /// what is in the jug from its own copy of the pack, so a client that
    /// named a number would be naming grain it might not have. What will
    /// not fit in `to` stays in the jug.
    TakeFromJug {
        jug: u8,
        to: u8,
        half: bool,
    },
    /// "I have read the death screen, put me back in the world."
    ///
    /// Respawning is a request rather than something the server does on
    /// its own timer, so a player who died is not dropped back into the
    /// world before they have seen why.
    Respawn,
    /// "What is extending this server?"
    ///
    /// Sent when the player opens the extensions screen and never
    /// otherwise -- there is no subscription and no periodic refresh,
    /// because the answer changes when the server restarts and at no
    /// other moment. Rate-limited on the same bucket chat is, which is
    /// what stops a client asking sixty times a second for a list that
    /// costs a lock and a few dozen allocations to build.
    RequestExtensions,
    /// "I used that raft": the right click, or a tap, on its timber.
    ///
    /// Standing on the deck and away from the oars, it takes them. At the
    /// oars, it raises or furls the sail. What it does is the server's to
    /// decide from where it has the player, for the reason `UseBlock`
    /// carries no effect.
    UseRaft {
        raft: EntityId,
    },
    /// "These are my oars." Sent by the rower while they are rowing, on
    /// change and every quarter second besides, and clamped by the server
    /// (`raft::Oars::clamped`).
    ///
    /// **An input, not a position.** The server moves the raft; a client
    /// that could say where its raft was could row it through a hillside.
    /// What the rowing client does with its own keys is predict the same
    /// `raft::step` ahead of the server and be corrected -- the arrangement
    /// the player's own movement has, with the authority the other way
    /// round, because a raft carries other people and a player carries
    /// only themselves.
    Row {
        raft: EntityId,
        stroke: f32,
        turn: f32,
    },
    /// "Brace the yard round to here": the sail's angle, in radians off
    /// square, as the hand dragging it is asking for
    /// (`raft::Body::sail_angle`).
    ///
    /// **An angle and not a nudge**, unlike the oars, which are a push.
    /// A stream of "a little further round" messages would have the sail
    /// end up wherever the dropped ones left it, and the one thing the
    /// player can see about this control is exactly where it ended up. An
    /// absolute angle is idempotent: a lost message costs nothing, because
    /// the next one says the whole truth again.
    ///
    /// Clamped by the server (`raft::trim_clamped`) and refused from
    /// anybody who is not at the oars or standing by the mast
    /// (`raft::at_the_sail`) -- a player who could trim a sail from the
    /// bank would be sailing somebody else's raft off down the lake.
    Trim {
        raft: EntityId,
        angle: f32,
    },
    /// "My feet are here, on that raft's deck" -- `UpdateTransform` for a
    /// body standing on something that moves.
    ///
    /// **In the deck's own frame** (`raft::Body::local_of`), and that is the
    /// whole reason it is a message of its own. A client standing on a
    /// raft sees the raft where its last snapshot put it, a tick or two
    /// behind the server's; a world position worked out against that raft
    /// lands a stride behind the server's deck, and everyone else would see
    /// the rider sliding toward the stern of a raft going forwards. A place
    /// on the deck is the same place on both rafts, so the server puts the
    /// rider onto *its* raft and they stay where they are standing.
    ///
    /// Checked against the deck's size and against where the server had
    /// the player (`raft::BOARDING_REACH`), rather than by the anti-cheat's
    /// speed budget, which would read a rider carried at five blocks a
    /// second as a player running at five.
    Deck {
        raft: EntityId,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
        sequence: u32,
    },
    /// "Lay the log in my hand as a pile in this cell": shift and a right
    /// click with a log, TerraFirmaCraft's gesture for a log pile (see
    /// `pit`).
    ///
    /// **A message of its own rather than a flag on `UseBlock`**, because
    /// `UseBlock` names a cell that is *there* and lets the server decide
    /// what using it means; this names an empty cell and one meaning. And
    /// not `SetBlock`: a pile is not the log block the player is holding,
    /// and a placement that sometimes wrote something else would be a
    /// placement the anti-cheat and the client's prediction both have to
    /// learn exceptions to. Before `Disconnect`, which stays last so that
    /// every older message keeps its index.
    PileLog {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// "Send every stack of what is in this slot to the other side" -- the
    /// ctrl-click at an open container.
    ///
    /// **One message, for `ChestBulkMove`'s reasons**: sixteen stacks of
    /// cobble are sixteen shift-clicks, and a burst of sixteen is what the
    /// rate limit is for. The server reads what is in the slot itself and
    /// moves everything of that kind, each stack exactly as a shift-click
    /// would (into a hearth's or a rack's slots by role). Carried by 56,
    /// which is not released.
    ChestMoveKind {
        side: Side,
        slot: u8,
    },
    /// "Set one of what is in my hand down in this cell": the modifier and a
    /// right click at the top of a block, with anything that is not built
    /// with (`types::can_be_set_down`). The cell is the empty one over the
    /// face aimed at.
    ///
    /// **`PileLog`'s arrangement, for `PileLog`'s reasons**: it names an
    /// empty cell and one meaning, and what goes into the cell is not what
    /// is in the hand. No facing on the wire: the server turns it the way
    /// the player it already follows is looking (`PlayerState::yaw`), and a
    /// client that could name one could name an id it has no business
    /// writing. Carried by 56, which is not released.
    SetDown {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// "Open the anvil or the potter's wheel at that cell."
    ///
    /// The chest's arrangement exactly, and for the chest's reason: the
    /// server checks the reach and what is really in the cell, answers with
    /// `StationOpen`, and *remembers* which station this player has open.
    /// Everything below carries no position at all, so a client cannot work
    /// at an anvil across the map by naming one. See
    /// `ClientMessage::OpenChest`.
    OpenStation {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// "Start this job." The materials are taken here, and the server stamps
    /// the moment it agreed -- which is the clock rule 4 of `minigame` is
    /// judged against.
    StationBegin {
        job: crate::minigame::Job,
    },
    /// "Here is the whole run": one press per blow, in milliseconds from the
    /// moment the server let it begin.
    ///
    /// The whole run in one message rather than a message a blow, because
    /// four round trips inside five seconds is a game played against the
    /// network and is exactly the burst the rate limit exists to stop. The
    /// argument in full is in `minigame`.
    StationRun {
        presses: Vec<u32>,
    },
    /// "I am done with it." Sent when the screen closes for any reason, as
    /// `CloseChest` is.
    CloseStation,
    /// **A rod thrown.** `power` is how long the throw was held, as
    /// `fishing::cast_power` scores it (0 to 1); where it goes is the
    /// player's own look direction, which this server already has from
    /// `UpdateTransform`.
    ///
    /// **The aim is not in the message**, and that is the anti-cheat
    /// decision: a direction on the wire is a direction a client can invent,
    /// and a float placed by the server from the transform it is already
    /// validating cannot be aimed anywhere the player is not looking. The
    /// cost is that a throw made in the same frame as a flick of the mouse
    /// lands where the server last heard the player looking, which is a
    /// tenth of a second of lag on a thing that takes a second to wind up.
    CastLine {
        power: f32,
    },
    /// **The strike**: the float went under and the hand came up. Refused
    /// unless the fish is actually on the bait (`fishing::Strike`).
    Strike,
    /// **Reeling, or giving line.** Sent on the change and not every frame:
    /// the fight is stepped on the server's clock, and what the client sends
    /// is which way the hand is.
    Reel {
        pulling: bool,
    },
    /// "Take the line out of the water." A cast abandoned, with nothing on
    /// it.
    ReelIn,
    Disconnect,
    /// **One swing of a dig.** "I have worked a quarter of the way through
    /// the block at this cell, from this face."
    ///
    /// A rock or a soil comes away a slice at a time now (`dig`), and a
    /// slice is a *different* edit from a break: the cell does not become
    /// air, nothing drops, and the tool is not worn. `SetBlock` cannot say
    /// it. Asked with `block_id: BLOCK_AIR` it means the whole block, which
    /// is the one message the break path has always been, and asked with
    /// the bitten id it would arrive down the *placement* half of that
    /// path -- spending an item out of the pack to put a block that is
    /// already there back where it is.
    ///
    /// **The face and not the id.** The client says which way it is
    /// digging; the server reads what is actually in the cell and works
    /// out the next shape itself (`dig::next_bite`). A client that named
    /// the id would be a client that could name the *last* slice on the
    /// first swing, and quarry a hillside in a quarter of the time.
    ///
    /// The last slice is not one of these: when the block has a quarter
    /// left the client sends the `SetBlock` it always sent, and the break
    /// path runs whole -- the drop, the tool's wear, the collapse, the
    /// grime and the plugin hook, none of it duplicated here. See
    /// `dig::next_bite`'s `None`.
    Dig {
        global_x: i32,
        global_y: i32,
        global_z: i32,
        /// The step from the block to the empty cell the digger is on the
        /// other side of, as `dig::Side::from_normal` reads it: one of the
        /// six axial steps, and anything else is refused.
        face: (i8, i8, i8),
    },
    /// **A right click on an animal with something to tend it with**: feed
    /// held out, a knife to shear, an empty bowl to milk into
    /// (`husbandry::is_tending_tool`). Which of those it is, and whether the
    /// animal will have it, is the server's (`Animals::tend`): the client
    /// names the animal and nothing else, the way `UseRaft` names a raft.
    ///
    /// Rejected: **the swing, read differently with food in hand.** Then a
    /// knife would have to shear a tame sheep and cut a wild one, and which
    /// one a blow does would be a rule nobody could see from the hand.
    TendAnimal {
        animal: EntityId,
    },
    /// **A stage of a wall, or a handful of a heap, laid in the cell**: with
    /// whatever is in the selected slot, onto whatever is there
    /// (`build::lay`). The client names the cell and nothing else it could
    /// lie about -- what the cell becomes, what it costs and whether mortar
    /// went under it are the server's, worked out from its own copy of the
    /// cell and the pack, the way `Dig` leaves the next shape to the server.
    ///
    /// Rejected: **`SetBlock` with the next stage in it.** The client would
    /// then say what the wall becomes, and the server would have to work it
    /// out anyway to know whether that was true -- and then again to know
    /// what to charge, which a placement's one-item-of-its-kind rule cannot
    /// say for two stones and a trowel.
    Build {
        global_x: i32,
        global_y: i32,
        global_z: i32,
        /// Which way a new wattle panel runs: along x, so its face is to a
        /// builder looking along z. Read for nothing else.
        along_x: bool,
    },
    /// **Get on that horse.** A right click on a horse with nothing in hand
    /// that tends it. The server decides everything that follows: whether it
    /// will have you at all (tame, or gentled and willing to be tried --
    /// `husbandry::needs_breaking`), whether you stay on (`husbandry::thrown`),
    /// and where you sit. Named like `UseRaft`: the horse and nothing else.
    Mount {
        horse: EntityId,
    },
    /// Get off, beside it.
    Dismount,
    /// **The reins**, while riding: what the rider's keys ask for this
    /// moment (`horse::Reins`). Sent on change and every quarter second while
    /// the horse is asked to move, as `Row` is for the oars -- and it names the
    /// horse, so a stale message about the last horse moves nothing.
    Rein {
        horse: EntityId,
        forward: f32,
        turn: f32,
        /// `horse::Gait::to_wire`.
        gait: u8,
        jump: bool,
    },
    /// **Open that horse's saddlebags**, from beside it (sneak and right
    /// click). Answered with a `ChestState` of `ContainerKind::Saddlebags`,
    /// and every chest gesture after it is against the bags until
    /// `CloseChest` -- the chest's screen and messages, because a pack on a
    /// horse is a container like any other and a second set of gestures
    /// for it would be a second set of rules to keep straight.
    OpenBags {
        horse: EntityId,
    },
    /// **Get that player up off the ground**, with what is in this hand: a
    /// dressing, a splint, food or a jug (`downed::Rescue::can_be_helped`).
    /// Named by the player, as `Attack` is, and judged by the server against
    /// its own reach and its own idea of what the helper is holding and what
    /// the downed body needs -- a client that could name the rescue could
    /// raise anybody with an empty hand.
    HelpUp {
        target: PlayerId,
    },
    /// **Cut a blaze into the trunk being looked at** with the knife in
    /// hand (`types::BLOCK_BLAZE`).
    ///
    /// A message of its own rather than a `UseBlock`, because a plain use
    /// with a knife at a trunk already means something else entirely -- it
    /// taps the tree for resin or bark (the server's `tap_trunk`) -- and
    /// the two cannot be told apart from the cell alone. The client sends
    /// this only for the modifier-held gesture; the server checks the
    /// knife, the reach and the trunk for itself, because a client that
    /// could name the cut could blaze the horizon.
    ///
    /// No face on the wire: which side of the trunk the mark goes on is
    /// read off the player's own yaw, which the server already has and
    /// already trusts for placing everything else that faces.
    Blaze {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// **Call this mark something**, on my map and nobody else's.
    ///
    /// Sent after the server has confirmed the cairn or the blaze, from the
    /// chat box the client opens to ask (`ui::chat::Chat::open_naming`).
    /// It names a cell rather than a mark index, because the client has no
    /// index to name -- and the server refuses a cell it has no mark of,
    /// so a client that made one up changes nothing.
    NameMark {
        global_x: i32,
        global_y: i32,
        global_z: i32,
        name: String,
    },
    /// **That mark is not there any more**: the player went back to the
    /// cell they had written down and found no cairn and no blaze.
    ///
    /// The client is the one that notices, because the client is the one
    /// drawing the map and it has the chunk in hand
    /// (`logic::map::ExploredMap::catch_up`). It has already rubbed the
    /// mark off its own copy by the time it sends this -- a player standing
    /// in front of the heap that is not there must not be shown one -- so
    /// what this message is for is the *next* session, which reads the
    /// profile. Safe to trust: the worst a lying client can do with it is
    /// rub out its own player's mark, and the server refuses a cell it has
    /// no mark of anyway.
    ForgetMark {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// "Put `count` of `from` in `to`" -- `SplitSlot` with the number said
    /// rather than halved. `to` has to be empty or hold the same block.
    ///
    /// **What a finger splits a stack with.** The half was the right mouse
    /// button, and a phone has no right button; the stack a finger holds
    /// comes with a row of buttons that choose any number instead
    /// (`ui::split_bar`), and this is what they send. A count past the
    /// stack moves the stack, and a count past what `to` holds moves what
    /// fits: the server asks the same two questions the half does.
    SplitSomeSlot {
        from: u8,
        to: u8,
        count: u16,
    },
    /// `ChestMove` with the number said: `count` of `from` onto `to`,
    /// either side. The finger's split in a chest, a hearth, a rack or
    /// saddlebags, for `SplitSomeSlot`'s reason.
    ChestMoveSome {
        from: (Side, u8),
        to: (Side, u8),
        count: u16,
    },
    /// `TakeFromJug` with the number said: `count` of what is in the jug
    /// into `to`. The finger's split out of a jug held open.
    TakeSomeFromJug {
        jug: u8,
        to: u8,
        count: u16,
    },
    /// **Dig this up whole** (`garden::uproots`): a plant with its root, or a
    /// pot with its plant. Sent twice -- when the careful dig starts
    /// (`finish: false`) and when the bar fills (`finish: true`).
    ///
    /// **Two sends, because the server keeps the time.** A careful dig is
    /// `garden::UPROOT_FACTOR` times the ordinary one, and that is the whole
    /// of its price: a client that could say "done" on the first frame would
    /// lift every plant it wanted at a plain break's speed. So the start is
    /// told, the server remembers when, and a finish that comes before the
    /// time is up is refused and the plant put back on the client's screen.
    ///
    /// Rejected: a flag on `SetBlock`. The break path is four hundred lines
    /// of drops, wear and collapse that none of this does, and a flag through
    /// it would be one more branch in each of them.
    Uproot {
        global_x: i32,
        global_y: i32,
        global_z: i32,
        finish: bool,
    },
    /// `Attack` with **where the eye was looking** when the blow landed, as
    /// a direction (it need not be normalised).
    ///
    /// **A direction and never a point or a part.** The server casts it from
    /// its own copy of the striker's eye at its own copy of the target and
    /// names the part itself (`hit::person_part_along`); a client can aim
    /// where it likes -- aiming is what a client is for -- and cannot claim a
    /// head the ray does not reach. `Attack` without it still works and
    /// lands where a roll puts it, which is what every blow did before.
    /// Appended on fifty-eight, as are the five after it.
    AttackAimed {
        target: PlayerId,
        aim: [f32; 3],
    },
    /// ...and aimed at an animal or a raft: `AttackEntity` with the look.
    AttackEntityAimed {
        target: EntityId,
        aim: [f32; 3],
    },
    /// "A slow blow has started": a spear drawn back, a club raised
    /// (`combat::windup_seconds`). What the server times an interruption
    /// against: a blow that lands on this player after this and before the
    /// blow does costs them the blow (`fight`). Sent only for a blow that has
    /// a wind-up; a fist lands on the click and has nothing to interrupt.
    WindUp,
    /// The shield in the belt raised, or lowered. The server checks there is
    /// one and that the arm is free to raise it (`fight::Fighter::raise`).
    Guard {
        up: bool,
    },
    /// The bow in the hand drawn (true), or let down without a shot (false).
    ///
    /// **The server keeps the clock**: how hard the arrow flies is how long
    /// *it* saw the string drawn (`arms::draw_power`), not a number the
    /// client sends, so a client cannot claim a full draw on a tap.
    Draw {
        drawing: bool,
    },
    /// Let go: an arrow from the pack along `aim`, off the draw begun with
    /// `Draw`.
    Loose {
        aim: [f32; 3],
    },
    /// "Stop the jug in `jug` with one lump of what is in `from`" -- wax,
    /// resin or clay (`seal`). Appended on fifty-nine, as is the one after
    /// it.
    ///
    /// **Two slots, the pour's shape** (`PourIntoJug`): what the seal is
    /// made of and what it goes on are read by the server out of its own copy
    /// of the pack, so a client cannot seal with wax it does not have or seal
    /// a jug of nothing. On glass it is the same drag as a pour -- the lump
    /// dropped on the jug -- so it needs no button.
    SealJug {
        from: u8,
        jug: u8,
    },
    /// "Break the seal on the jug in `slot`." The seal is spent and the jug
    /// is the open one it was. The right button on the square, a long press
    /// on glass, or using the jug in the hand.
    BreakSeal {
        slot: u8,
    },
    // ---- sixty: the sealed connection and the door. See `secure` and
    // `PROTOCOL_VERSION`'s sixty. ----
    /// The client's half of the Noise handshake, right behind `Hello` and
    /// still in plain: the only message after `Hello` that is.
    Handshake(Vec<u8>),
    /// Who this is, once the connection is sealed. The first sealed
    /// message, and the only one the server reads before it decides
    /// whether to let anybody in.
    ///
    /// Empty strings rather than `Option`s for the two secrets: "none" and
    /// "empty" are the same answer to "what is the password", and a client
    /// that sent `Some("")` would otherwise be a third case to get wrong.
    Login {
        username: String,
        /// The server's own password (`server_password` in its settings).
        server_password: String,
        /// The key this device was handed after its last password login
        /// on this server, for this name (`ServerMessage::DeviceKey`).
        device_key: String,
        /// The native Rust mods this client runs that must be on both ends
        /// (`rustmod::Side::Both`), sorted. The server compares them with its
        /// own and refuses a difference with `DisconnectReason::Mods`.
        /// Appended on seventy-six.
        mods: Vec<crate::rustmod::ModTag>,
    },
    /// The player sent a server's window: which button (`None` when the
    /// window was sent another way, the Enter key in a field), and what
    /// was in every element, in the window's order. See `form`.
    FormSubmit {
        id: crate::form::FormId,
        button: Option<u16>,
        values: Vec<crate::form::FormValue>,
    },
    /// The player closed a server's window without sending it.
    FormClosed {
        id: crate::form::FormId,
    },
    /// "My head is looking about on its own" (true), or no longer (false):
    /// the free-look key held (`logic::free_look` on the client). Passed on
    /// as `PlayerState::free_look`. A state, sent when it changes, for the
    /// reason `Guard` is one. Appended on sixty-four.
    FreeLook {
        on: bool,
    },
    /// "Throw one of what is in my hand, along `aim`." Appended on
    /// seventy-two.
    ///
    /// **The aim is all the client says**: what is thrown is the server's
    /// own copy of the selected slot, how fast it leaves is
    /// `throwing::throwable` of that, and it leaves from the server's own
    /// copy of the eye -- so a client cannot throw what it does not hold,
    /// throw it harder than an arm, or throw it from somewhere it is not.
    ///
    /// **...and how hard, since seventy-three**: `power` is how much of a
    /// whole throw the hold of the drop key was (`throwing::charge`), 0..1.
    /// The one number here the server cannot check -- it never saw the key
    /// -- so it is held to 0..1 there, and what it buys is only a speed
    /// between the drop's and `throwing::throwable`'s (`throwing::speed_at`):
    /// a client that always says 1 throws exactly as hard as the F key
    /// always threw, at the same rest between throws, and never harder.
    /// Under `throwing::DROPS_BELOW` it is the drop at the feet.
    Throw {
        aim: [f32; 3],
        power: f32,
    },
    /// "This much is left in my stamina tank", in its units
    /// (`breath::MAX_STAMINA` is full). Appended on seventy-three.
    ///
    /// **A report that can only lower what the server already thinks.** The
    /// tank is spent mostly on the client -- running, jumping, digging, a
    /// shield held up -- and the server cannot see those, so it is told;
    /// but the server keeps its own copy, spent by every blow and throw and
    /// refilled no faster than a resting body breathes
    /// (`fight::Fighter::breath_said` there), and takes the smaller of the
    /// two. A client that claims a full tank throws exactly as hard as the
    /// server's own copy lets it, and one that never reports is judged by
    /// that copy alone. Sent a few times a second while the tank is not
    /// full (`logic::arms::Arms::report_breath`).
    Breath {
        left: f32,
    },
    /// **"I am pulling against the coils"**: sent while this player is held
    /// (`ServerMessage::Held`), at the rim of the hold and pushing out of
    /// it, a few times a second (`physics::Player::take_struggle`).
    /// Appended on seventy-three.
    ///
    /// **Said, because it can no longer be seen.** The server used to count
    /// a struggle each time it had to put the held player back -- which
    /// meant a client that walked on as if nothing held it and was pulled
    /// back four or five times a second, every pull a `PositionCorrection`.
    /// A client that keeps its body inside the coils itself never strays to
    /// be put back, so the pull it is making has to be told. It buys nothing
    /// the walk did not: the server counts at most one a
    /// `snakes::STRUGGLE_EVERY`, and only from a body at the rim.
    Struggle,
    /// **A native mod's own message** on its own channel (`rustmod`). The
    /// game carries the bytes and never reads them; the server hands them to
    /// whichever mod took the channel, and drops them if none did. Appended
    /// on seventy-six.
    Mod {
        channel: String,
        bytes: Vec<u8>,
    },
    /// **A hand reaching for one thing**: the drop or the stuck arrow
    /// `entity`, which the player is looking at -- the pick-up key, or the
    /// use button aimed at it. The server measures the reach from its own
    /// copy of the eye (`combat::block_within_reach`) and takes what the pack
    /// has room for; nothing on the ground goes into a pack any other way.
    /// Appended on eighty.
    PickUp {
        entity: EntityId,
    },
    /// **"Make the next cut on the carcass in `carcass` with the blade in
    /// `blade`"** -- a knife dropped on a hare in the pack. Appended on
    /// eighty-two.
    ///
    /// Two slots, the seal's shape (`SealJug`): which cut comes off, what it
    /// yields and what the tool does to it are the server's
    /// (`animals::butcher`, the one rule a click on a carcass in the grass
    /// goes by), read out of its own copy of the pack, so a client can
    /// neither cut with a knife it does not have nor skin a hare twice.
    ButcherInPack {
        carcass: u8,
        blade: u8,
    },
    /// **"The cleaver and the butcher's table at that cell"**: the one in hand
    /// driven into its top, or the one standing in it taken back -- the
    /// modifier and the use gesture at a table, or the act button on glass.
    /// Appended on eighty-three.
    ///
    /// One message for both ways, and no say in which: whether it goes in or
    /// comes out is the server's, from what is really in the table and the
    /// hand (`primitive_server::cleaver_at_table`), so a client can neither
    /// pull a cleaver out of a table that has none nor push in one it does not
    /// hold.
    Cleaver {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// **"I whistle"**: two notes through the lips, for a friend to find
    /// the whistler by. Appended on eighty-seven.
    ///
    /// **Nothing in it but the act.** Where it came from is the server's own
    /// copy of the whistler, and whether it may is the server's clock
    /// (`whistle::COOLDOWN_SECONDS`): a client that sent a whistle a frame
    /// would otherwise be a siren nobody could find anything by, and every
    /// deer within earshot running for ever (`Animals::startle`). A refused
    /// whistle is dropped without a word -- the whistler's own client keeps
    /// the same clock and never sends one early, so the only one ever
    /// refused is from a client that did not.
    Whistle,
    /// **"I am crouched", or "I have stood up"** -- the crouch key, sent on
    /// the change. Appended on eighty-seven.
    ///
    /// A flag the client says because nothing in the world shows it: the
    /// server could read a slow walk off the positions (it does,
    /// `animals::Gait`), but not a bent back. What believing it buys a
    /// client is held to what it costs: a crouched body is billed for its
    /// pace against a crouch's budget (`AntiCheat::set_crouching`), so a
    /// modified client cannot run at a walk with a deer's ears shut.
    Crouch {
        down: bool,
    },
    /// **"Dye the garment in `garment` with the paste in `paste`"** -- a
    /// paste dropped on a garment in the pack (`dye`). Appended on
    /// ninety-three.
    ///
    /// Two slots and nothing else, on `SealJug`'s terms: which colour, how
    /// many pastes it soaks up and whether the garment takes a dye at all are
    /// read off the server's own copy of the pack (`dye::apply`), so a client
    /// naming a colour could not dye leather or dye for nothing.
    Dye {
        paste: u8,
        garment: u8,
    },
    /// **"Work the piece at that cell with what is in my hand"** -- a knife at
    /// a hide frame (`handwork`, `scraping`). Appended on ninety-five.
    ///
    /// The station's arrangement (`OpenStation`): the server checks the reach,
    /// the knife and the skin, answers with `WorkOpen`, and remembers the
    /// frame. What follows carries no position, so nobody scrapes a frame
    /// across the map by naming one.
    OpenWork {
        global_x: i32,
        global_y: i32,
        global_z: i32,
    },
    /// **"Here is the whole of the work"**: every stroke, each the cells the
    /// tool entered and the millisecond it did, from the moment `WorkOpen`
    /// was sent. Sent once, when the player is done, cancels, the piece
    /// stiffens, or the server said a blow stopped them (`WorkInterrupted`);
    /// the server replays it against its own clock (`handwork::replay`) and
    /// answers `WorkEnded`. One message rather than one a stroke, for the
    /// reason `StationRun` is.
    WorkDone {
        strokes: Vec<crate::handwork::Stroke>,
    },
}

/// Messages the server sends to the client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerMessage {
    /// Handshake accepted. Carries everything the client needs to
    /// configure itself against *this* server rather than guessing:
    /// where to spawn, how far the server will actually stream, what the
    /// tick rate is, and the current time of day for lighting.
    Welcome {
        your_id: PlayerId,
        protocol_version: String,
        server_name: String,
        tick_rate_hz: f32,
        view_distance_chunks: i32,
        world_seed: u32,
        /// Which generator made it. The seed alone is not the world --
        /// see `worldgen::Preset` -- and the client builds a generator
        /// of its own for the foliage tint and the biome readout.
        preset: crate::worldgen::Preset,
        /// Where on the planet the world is laid, for the preset's
        /// reason: the client's generator tints foliage and decides
        /// snowfall from the latitude, and the seed and the preset alone do
        /// not say which latitude that is. See `worldgen::Zone`.
        zone: crate::worldgen::Zone,
        /// Which scale the country is drawn at, for the zone's reason: the
        /// client's generator reads the climate a world of the Earth's
        /// scale has provinces in, and an old world of the same seed, preset
        /// and zone does not. See `worldgen::Scale`.
        scale: crate::worldgen::Scale,
        spawn: (f64, f64, f64),
        time_of_day: f32,
        /// The world's age in days, hour in the fraction: what the
        /// seasons are read from (`season::Season::at`). Sent beside
        /// `time_of_day` rather than instead of it because the sky wants
        /// the hour wrapped and the calendar wants it whole.
        world_days: f32,
        /// Real seconds per in-game day, so the client can keep the sun
        /// moving smoothly between `TimeSync` messages instead of
        /// stepping it every two seconds.
        day_length_seconds: f32,
        /// How big the planet is, or `None` for a world that is not one,
        /// for the scale's reason: the client's generator closes its fields
        /// round the lap, and its copy of where the date line is
        /// (`primitive_shared::wrap`) is what it moves every position the
        /// server sends to the copy beside its player with. Appended, on
        /// fifty-nine, which no release speaks.
        planet: Option<crate::worldgen::PlanetSize>,
        /// Where the owner landed the world from orbit, degrees north and
        /// east, or `None` for a world laid by its zone's own search: the
        /// client's generator is cut from the planet at the same place
        /// (`WorldGen::landed_at`), for the planet's reason -- a generator
        /// cut elsewhere tints another country's foliage. Appended, on
        /// fifty-nine, which no release speaks.
        landing: Option<(f64, f64)>,
        /// **Where the world is cut from its planet, as the server found
        /// it** -- `None` off a planet. The client builds its generator from
        /// this (`WorldGen::with_origin`) and searches for nothing: the
        /// search it used to repeat from `landing` froze its main thread
        /// for minutes on the Earth-sized planet, and a client that searched
        /// with other code than its server's would cut another world.
        /// Appended on sixty-one.
        ///
        /// **Boxed since eighty-nine**, when a globe's seam made it a
        /// hundred bytes (`worldgen::SeamPath`): inline, every message the
        /// server queues -- a block change, a footstep -- was as large as
        /// the one `Welcome` a player is sent. A box is the same bytes on
        /// the wire (bincode writes what it points at).
        origin: Option<Box<crate::worldgen::WorldOrigin>>,
        /// **How thick the world's meadow grows** (`meadow::Density`),
        /// chosen when the world was made. A graphics step until sixty-eight,
        /// so a guest who turned it down saw a lawn where the host saw a
        /// hayfield; the player keeps only how far out it is drawn.
        /// Appended on sixty-eight.
        grass: crate::meadow::Density,
        /// How many times the clock has been set when this player joined
        /// (`TimeSync::jumps`), read with `time_of_day` and `world_days`:
        /// without it the first `/time` after joining was told from drift
        /// by size alone. Appended on seventy-nine.
        clock_jumps: u32,
    },
    /// The answer to `ClientMessage::AmIAnOperator`.
    ///
    /// A bare yes or no rather than the `Permission` enum: the client has
    /// no business holding the server's authority type, and the only
    /// question it has is whether to draw a page.
    Operator {
        yes: bool,
    },
    /// Handshake refused; the connection closes right after.
    Rejected(DisconnectReason),
    /// One chunk of the world.
    ///
    /// Behind an `Arc` because a chunk is 32 KB and the server hands the
    /// same one to every player who can see it. Sending it used to deep
    /// copy that array per player per chunk -- megabytes a second of
    /// pure memcpy while terrain streams, and in singleplayer it is the
    /// game's own process paying it. `serde`'s `rc` feature serialises
    /// an `Arc<T>` as plain `T`, so the bytes on the wire are exactly
    /// what they were.
    ChunkData(std::sync::Arc<Chunk>),
    BlockUpdate(BlockChange),
    /// Batched block changes (bulk edits, or several edits landing in the
    /// same tick).
    BlockUpdates(Vec<BlockChange>),
    /// All players near the recipient, as of `tick`. Replaces per-message
    /// relaying of movement.
    Snapshot {
        tick: u64,
        states: Vec<PlayerState>,
    },
    /// All entities near the recipient, as of `tick`. Sent only when
    /// there are any, so an idle world costs nothing.
    Entities {
        tick: u64,
        states: Vec<EntityState>,
    },
    PlayerJoined {
        id: PlayerId,
        username: String,
    },
    PlayerLeft {
        id: PlayerId,
    },
    Chat {
        from: Option<PlayerId>,
        username: String,
        text: String,
    },
    /// World clock for the day/night cycle. `time_of_day` is 0.0..1.0,
    /// where 0.0 = midnight, 0.5 = noon. Sun direction and sky/fog colour
    /// are derived from this on the client, so every player sees the same
    /// sky at the same moment.
    TimeSync {
        tick: u64,
        time_of_day: f32,
        /// See `Welcome::world_days`.
        world_days: f32,
        /// How many times the clock has been set rather than run since the
        /// server started (`WorldClock::sync`). A change is a jump the client
        /// takes at once; the same count is the clock running, which the
        /// client eases onto. See `PROTOCOL_VERSION`'s seventy-nine.
        jumps: u32,
    },
    /// Anti-cheat rubber-band: the server rejected the client's reported
    /// position and is telling it where it actually is.
    PositionCorrection {
        x: f64,
        y: f64,
        z: f64,
        reason: String,
    },
    /// Flight, granted or taken away.
    ///
    /// **The one message that changes how the client's own physics
    /// behaves**, and it is worth being explicit about why that is not
    /// a hole in the authoritative model. The client already runs
    /// gravity locally -- it has to, or every step would cost a round
    /// trip -- and the server already checks the result. This does not
    /// hand the client a new freedom: it tells the client which rules
    /// the server is *about to judge it by*, so the two sides agree
    /// before the movement happens rather than arguing about it
    /// afterwards. A client that ignored this message would simply fall.
    /// A client that granted itself flight without being told is exactly
    /// what the anti-cheat still catches.
    ///
    /// Sent on change only, and re-sent on respawn, because dying ends
    /// it -- see `logic::survival`.
    Flight {
        enabled: bool,
        /// Blocks per second, in every direction. Ignored when
        /// `enabled` is false.
        speed: f32,
    },
    /// Keepalive. The client must answer with `ClientMessage::Pong`;
    /// silence past the configured timeout is a disconnect.
    Ping {
        nonce: u64,
    },
    /// The player's whole inventory.
    ///
    /// Sent as a snapshot rather than as deltas, and only when something
    /// changes. Forty slots of `Option<(u16, u32)>` is under half a
    /// kilobyte -- far less than one chunk -- and a snapshot cannot
    /// drift out of step with the server the way a stream of deltas can
    /// after a single dropped message.
    InventoryState {
        inventory: crate::inventory::Inventory,
    },
    /// What is in the chest the player has open.
    ///
    /// A snapshot, for the same reason the inventory is one: forty slots
    /// is under half a kilobyte, and a snapshot cannot drift out of step
    /// with the server the way a stream of deltas can after one dropped
    /// message. Sent when the chest is opened and after every change to
    /// it -- including changes another player made, so two people at one
    /// chest see the same thing.
    ChestState {
        global_x: i32,
        global_y: i32,
        global_z: i32,
        inventory: crate::inventory::Inventory,
        /// Which screen to draw. See `ContainerKind`.
        kind: ContainerKind,
        /// The fire, for a hearth. `None` for a chest, which has none --
        /// an `Option` rather than zeroes, because "no fire here" and "a
        /// fire that has gone out" are different things and the screen
        /// draws them differently.
        hearth: Option<HearthState>,
        /// The weather, for a drying rack, on exactly the same terms.
        rack: Option<RackState>,
    },
    /// The open chest is gone -- broken, or out of range. The client
    /// shuts the screen; anything else would leave it showing a chest
    /// that no longer exists.
    ChestClosed,
    /// Current and maximum health.
    ///
    /// Sent only when the value actually changes, not every tick: health
    /// is static for most of a session, and a per-tick broadcast would
    /// cost more bandwidth than player movement does.
    /// How much air is left, 0..1, and only while it is running out.
    ///
    /// Its own message rather than a field on `Health`, because the two
    /// change on completely different schedules: health changes when
    /// something happens, and breath changes every tick of a dive and
    /// never again. Sent only when it is *not* full, so a player who
    /// never puts their head under water never receives one.
    Breath {
        fraction: f32,
    },
    Health {
        current: f32,
        max: f32,
    },
    /// Blood where somebody can see it: the burst of a blow that landed on a
    /// person, or a drop off an open cut.
    ///
    /// **Sent to everybody near, the player it came off and the player who
    /// struck included, and predicted by nobody.** The attacker sees the blood
    /// a tick after the click rather than on it, and that is the price of the
    /// arrangement block edits (`SetBlock` is never predicted) and animals
    /// (their hurt flash rides the entity snapshot) already have: one source,
    /// so a blow is never drawn twice and never drawn at all when the server
    /// refused it. Prediction with an echo to everyone else was rejected -- a
    /// swing out of reach or inside the cooldown would bleed on the attacker's
    /// screen and nowhere else, and the server would have to know which of its
    /// messages answered which prediction.
    ///
    /// **Only for a blow or a cut** (`injury::Blow::drops`,
    /// `Injuries::drips_per_second`). It replaces the client drawing a burst
    /// for every point of health that went, which drew an illness, hunger or
    /// the cold as a blow twenty times a second: a raw fish was a fountain.
    Blood {
        /// Where, in world coordinates.
        at: (f64, f64, f64),
        /// How many drops.
        drops: u8,
    },
    /// How full the player is, 0..1.
    ///
    /// Its own message rather than a field on `Health`, and for the
    /// opposite reason to `Breath`'s: breath changes fast and rarely,
    /// health changes rarely and suddenly, and nourishment changes
    /// *slowly and always*. Folding it into `Health` would turn a
    /// message sent when something happens into one sent every few
    /// seconds forever.
    ///
    /// Sent on change past a threshold the server keeps, which for a
    /// bar drawn twenty segments wide is about a twentieth.
    Nourishment {
        fraction: f32,
    },
    /// What the sky is doing, for everyone.
    ///
    /// Sent on join and whenever it changes -- which is a few times an
    /// hour, so this is the cheapest message in the protocol. Rain is
    /// the world's, not the client's: two players in one field have to
    /// be standing in the same weather, and the moment it puts a fire
    /// out it stops being decoration. See `primitive_shared::weather`.
    WeatherSync {
        weather: crate::weather::Weather,
    },
    /// How warm the player is and how much water they have left.
    ///
    /// **One message for two meters**, unlike breath and hunger, and the
    /// reason is that they are coupled: heat is most of what drives
    /// thirst (`body::thirst_multiplier`), so the two numbers change
    /// together and a client that had one without the other would draw a
    /// gauge that disagrees with the reason it is moving.
    ///
    /// Sent on change past a threshold the server keeps, on exactly the
    /// terms `Nourishment` is -- these move slowly and continuously, and
    /// a per-tick message for a bar that takes ten minutes to cross
    /// would be more traffic than the movement it accompanies.
    ///
    /// `comfort` is derived rather than sent for its own sake: the
    /// thresholds live in `body::Comfort::of`, and having the client
    /// apply them itself would be two copies of five constants that must
    /// agree.
    Body {
        /// Skin temperature, in the degrees `body` measures in.
        temperature_c: f32,
        comfort: crate::body::Comfort,
        /// Water left, 0..1.
        hydration: f32,
        /// How tired, 0 (fresh) .. 1 (finished).
        ///
        /// **On this message rather than its own**, because it is a
        /// gauge that moves slowly and the gate that decides when to
        /// send this one (`Vitals::needs_body_report`) is exactly the
        /// gate it wants: a number that crawls should be sent when it
        /// has crawled far enough, not twenty times a second.
        fatigue: f32,
        /// How fast stamina comes back, as a multiplier: what the player's
        /// hidden comfort is worth (`comfort::recovery`).
        ///
        /// **The multiplier and not the comfort**, because stamina is the
        /// client's to predict and this is all the prediction needs; the
        /// value itself, and everything it is added up from, stays on the
        /// server where nobody draws it. Sent on this message's gate, a
        /// twentieth of a change at a time -- it settles over tens of
        /// seconds, and a bar that fills a hair faster a moment late is
        /// nothing anybody can see.
        recovery: f32,
        /// How wet, 0 (dry) .. 1 (soaked).
        ///
        /// **Sent because the pack screen now has a page that reads out
        /// every vital**, and wetness is the one that explains the other
        /// three: a soaked player is cold because they are soaked, their
        /// clothes have stopped insulating, and their comfort is on the
        /// floor. It was on the server only, which meant the health page
        /// could show the consequence and not the cause.
        ///
        /// On this message rather than its own, for `fatigue`'s reason:
        /// it crawls, and this message's gate is the gate a crawling
        /// number wants.
        wetness: f32,
        /// How filthy, 0 (clean) .. 1 (caked). See `comfort::step_grime`.
        grime: f32,
        /// How many food groups are in the player's recent diet, which is
        /// what decides how fast a wound closes
        /// (`food::diet_regen_factor`).
        ///
        /// A count and not the groups themselves: the number is the whole
        /// of what the rule reads, and sending which four would put a
        /// list on the wire so the screen could say something the rule
        /// does not care about.
        diet_groups: u8,
    },
    /// Every wound on the player's body, whole.
    ///
    /// **A snapshot, like the pack and the worn set**, and for their
    /// reason: six parts of four wounds is a little over a hundred bytes,
    /// and a snapshot cannot drift out of step after one dropped message the
    /// way a stream of "the left arm is bandaged now" would.
    ///
    /// Sent on join, and after that when something worth drawing changed
    /// -- a wound opened, closed or was dressed, or mended by a shade of the
    /// mannequin's red (`injury::Injuries::worth_reporting`). Its own
    /// message rather than a field on `Body`, because the two change on
    /// different clocks: the gauges crawl every tick, and a body is cut
    /// when something happens.
    ///
    /// It used to be one flag on `Body` -- "a leg is broken" -- and that
    /// note said a countdown on screen would turn an injury into a progress
    /// bar. The severities here are not a countdown: the client draws them
    /// as how bad a part looks, which is what a player can see of their own
    /// arm, and never as seconds left.
    Injuries {
        injuries: crate::injury::Injuries,
    },
    /// The player fell asleep, or woke up.
    ///
    /// **The client stops predicting while this is true.** A sleeping
    /// player is not moved by their own keys -- the server ignores
    /// their transforms -- so a client that went on simulating would
    /// walk away from the bed and be dragged back every tick. It also
    /// draws the screen that says what is happening, because a game
    /// that quietly ignores the controls is a game that has frozen.
    Asleep {
        asleep: bool,
    },
    /// The player sat down, lay down or got up, and where the server put
    /// them to do it.
    ///
    /// **A message and not a correction**, because it is not one: nothing
    /// the client did was wrong. The body is moved onto the seat or the
    /// mattress so that everyone else sees it there, and moved off it again
    /// to a free cell beside the piece -- see `standing_place` -- so a
    /// sleeper never wakes with a headboard through their shoulders. `at`
    /// is `None` when the posture ends where the player already is (they
    /// walked off a stool). `yaw` is the way the bed runs, from the middle
    /// toward the head, and means nothing for the other two.
    Posture {
        posture: Posture,
        at: Option<(f64, f64, f64)>,
        yaw: f32,
    },
    /// The player took the oars of this raft, or let go of them (`None`).
    ///
    /// **What turns the client's movement keys into strokes.** Until this
    /// arrives the keys walk the body about the deck; after it they row, and
    /// the client starts predicting the raft (`ClientMessage::Row`). Sent
    /// beside a `Posture` of sitting or standing, which is what moves the
    /// body onto the rower's seat and what everyone else sees.
    Oars {
        raft: Option<EntityId>,
    },
    /// What the player has on.
    ///
    /// A snapshot, like `InventoryState` and for the same reason: four
    /// slots is a hundred bytes, and a snapshot cannot drift out of step
    /// with the server after one dropped message the way a stream of
    /// deltas can.
    EquipmentState {
        equipment: crate::inventory::Equipment,
    },
    /// The player's health reached zero. The client shows this and asks
    /// for `ClientMessage::Respawn` when the player is ready.
    ///
    /// Carries its own text because the server is the only side that
    /// knows *why* -- the client cannot tell a fall from a drowning, and
    /// "you died" with no cause is the kind of thing players reload a
    /// save over.
    Died {
        cause: String,
    },
    /// Health restored and the player put back at the spawn point.
    Respawned {
        x: f64,
        y: f64,
        z: f64,
    },
    Kick(DisconnectReason),
    /// The answer to `ClientMessage::RequestExtensions`.
    ///
    /// Sent only when asked. An unprompted copy on join would be a
    /// message every player pays for so that the few who open the screen
    /// do not wait a round trip for it.
    Extensions(ExtensionList),
    /// Every kind of block this player has ever held, in id order.
    ///
    /// **The whole list, not what was just learned.** It is sent on join
    /// and then only when it grows, which is a handful of times an
    /// evening, and it is a few hundred bytes at the very end of the game
    /// -- while a delta that went missing would be a recipe the client's
    /// book never shows and nothing ever corrects. The same argument
    /// `InventoryState` makes. See `discovery` for what it decides.
    Discovered {
        kinds: Vec<BlockId>,
    },
    /// Where this player can find their way back to: the world's spawn,
    /// and every bag they died away from and have not yet emptied.
    ///
    /// **Sent to that player alone.** Where somebody's belongings are
    /// lying is theirs to share; a server that told everybody would turn
    /// every death into a race. Resent whenever the list changes -- a
    /// death adds one, emptying or losing a bag takes one away -- and on
    /// join, so the map is right before the player has opened it.
    Landmarks {
        spawn: (i32, i32, i32),
        bags: Vec<(i32, i32, i32)>,
    },
    Error(String),
    /// What a dead player's body at this cell is wearing, in
    /// `equipment::Slot` order, `BLOCK_AIR` for a bare slot.
    ///
    /// **A body wears what is in it**, read off the container rather than
    /// remembered from the moment of death: the first garment for each slot
    /// among its contents (`primitive_server::body_worn`). So a body that
    /// has been stripped of its cuirass is drawn without one, which is the
    /// thing a player walking back to their own grave most wants to see
    /// from a distance -- and nothing new is saved, because the contents
    /// already are.
    ///
    /// **Its own message, not bits of the block.** A corpse's variant field
    /// is three bits and a worn set is four block ids. Sent to everyone
    /// subscribed to the chunk, after the chunk itself and whenever the
    /// contents of a body change; a client that has not heard one draws
    /// the body bare. Rejected: carrying it in `ChestState`, which only the
    /// player looking into the body is sent.
    BodyWorn {
        x: i32,
        y: i32,
        z: i32,
        worn: [BlockId; crate::equipment::POSITIONS],
    },
    /// What pottery is in the pit kiln at this cell, in the order it went
    /// in: raw or fired vessels, moulds, jugs and bricks.
    ///
    /// **The report: "you can't see what the player places -- a brick or a
    /// mould looks like jugs".** The pit's id says how many pieces and
    /// whether they are fired (`pit::Stage`), because that fits the variant
    /// field and a mixture of four kinds does not; so the mesher drew *that
    /// many pots*. This says which, and the mesher draws each as itself.
    ///
    /// `BodyWorn`'s arrangement exactly, for its reason: sent right behind
    /// the chunk the pit is in and to everyone subscribed whenever what is
    /// in it changes, and a client that has not heard one draws plain pots,
    /// which is what every build before this drew. An empty list is a pit
    /// with nothing in it any more.
    PitPottery {
        x: i32,
        y: i32,
        z: i32,
        pieces: Vec<BlockId>,
    },
    /// How thick the smoke is where this player's head is, 0..1: the smoke
    /// of a fire in a closed room (`wildfire::smoke_room`).
    ///
    /// Sent when it changes by a step worth drawing, and once more at
    /// nought, so the fog of a smoky room lifts when the door is opened --
    /// `Breath`'s rule, and `Breath`'s bug if it were not.
    Smoke {
        thickness: f32,
    },
    /// What lies in the cell a hand set something down in
    /// (`types::BLOCK_SET_DOWN`): the thing, or air for nothing.
    ///
    /// `PitPottery`'s arrangement exactly, for its reason: the id says a
    /// thing lies there and which way, and six hundred kinds do not fit in
    /// its variant field. Sent right behind the chunk and to everyone
    /// subscribed whenever what is in the cell changes; a client that has
    /// not heard draws nothing there, which is a gap and never a wrong
    /// object. Only the kind -- a knife is drawn as a knife however worn.
    SetDownItem {
        x: i32,
        y: i32,
        z: i32,
        item: BlockId,
    },
    /// Somebody who was already here when this client came: their name.
    ///
    /// **A newcomer never learnt who was already in the world.** Names travel
    /// in `PlayerJoined`, which goes to everybody *else* at the moment a
    /// player arrives, so the one who arrived last knew nobody's name -- and
    /// when one of them left, the chat said nothing at all, because a leaver
    /// with no name is a leaver the client cannot announce. Its own message
    /// rather than a `PlayerJoined` sent late, because the client says "joined"
    /// in the chat for that one, and a newcomer greeted by a list of people
    /// joining who had been there an hour would be told something untrue.
    /// Appended, so it rides fifty-seven's bump.
    PlayerPresent {
        id: PlayerId,
        username: String,
    },
    /// The station screen may open: which game it is, and how wide the sweet
    /// spot will be.
    ///
    /// **The width comes from the server**, though the client could work it
    /// out from the hammer in its own hand. It is the number the verdict is
    /// judged by (`minigame::tolerance`), and a client drawing one width while
    /// the server scores by another is a screen that lies about a near miss.
    /// One value, decided once, carried -- the same argument `Heat` carries
    /// for the crafting menu.
    StationOpen {
        game: crate::minigame::Game,
        tolerance: f32,
    },
    /// The job's materials are spent and the run has begun. The seed decides
    /// where the sweet spots are, so the client cannot know them before this
    /// arrives and cannot choose them at all.
    StationBegun {
        seed: u32,
    },
    /// How the run went. The pack follows in the usual `Inventory` message;
    /// this is what the screen shows the player.
    StationResult {
        verdict: crate::minigame::Verdict,
        made: Option<(BlockId, u32)>,
    },
    /// **What the line is doing**, to the one player holding it.
    ///
    /// Sent when the phase changes, and once a tick while a fish is on
    /// (the strain moves every frame and is what the player is playing
    /// against). `None` for the float is the line out of the water, however
    /// it came out.
    ///
    /// **One message rather than four.** "There is a float here", "it
    /// dipped", "the fish is pulling this hard", "it is gone" are one
    /// picture that the client draws in one place, and four messages would
    /// be four chances for them to arrive in the wrong order and leave a
    /// float bobbing over a line that is not there.
    ///
    /// **`liveliness` is the spot, not the fish**: 0 for water where a bite
    /// is minutes away, 255 for water where one is seconds away. The client
    /// twitches the float that often, which is how a player reads a spot
    /// without a number on the screen (`fishing` and `logic::fishing`).
    Line {
        float: Option<(i32, i32, i32)>,
        /// `fishing::Phase`, as a byte: see `logic::fishing::Phase::code`.
        phase: u8,
        /// How near the line is to parting, 0 to 255: the strain as a share
        /// of what parts *this* rod's line (`fishing::Fight::tension`), so a
        /// worn rod's gauge fills sooner.
        strain: u8,
        /// How well this water is fishing, 0 to 255.
        liveliness: u8,
        /// **How hard the fish is running**, 0 to 255, while one is on.
        ///
        /// The strain says how near the line is to going; the run says why,
        /// and a moment sooner -- the rod bows and the float is dragged
        /// before the gauge climbs. Without it the one thing a careful
        /// player watches for (`fishing::Fight::running`) was a number only
        /// the server had, and the heaviest fish could only be played by
        /// luck.
        run: u8,
    },
    /// **Somebody has this chest open**, or nobody has any more.
    ///
    /// Sent to everyone subscribed to the chunk and not only to whoever
    /// opened it: a chest is a thing two players stand at, and a lid that
    /// moved for one of them was the reason this is a message at all.
    ///
    /// **A message and not a bit on the block.** The block was the first
    /// answer -- `types::DOOR_OPEN` is exactly that, and the swing of a door
    /// is broadcast as a `BlockUpdate` -- and it has two faults a lid has
    /// and a door does not. It is *saved*: a world whose process was killed
    /// with somebody's hand in a chest loads with that chest open for ever,
    /// and no rule would ever shut it, because the rule that would is "is
    /// anybody standing at it" and nobody is. And a lid takes a third of a
    /// second to move (`mesh::LID_SWING_SECONDS`), so the client has to keep
    /// the lid out of the chunk mesh until it has finished falling, which is
    /// a state the block id cannot hold without the mesh disagreeing with it
    /// for that third of a second -- the two lids, one swinging and one lying
    /// shut through it.
    ///
    /// **A player who arrives after the chest was opened is told with the
    /// chunk.** It used to be the thing this gave up -- nobody said, and they
    /// saw it shut until it was closed -- and so did a player whose chunk was
    /// unloaded and loaded again while a lid was up, because the client
    /// forgets a chunk's lids with the chunk. The server now sends one of
    /// these, `open: true`, behind every chunk for every chest in it that
    /// somebody is at (`primitive_server::open_lids_in`): the one message on
    /// the stream this note once priced, and cheaper than a chest standing
    /// open for ever with nobody at it.
    ///
    /// Appended, so it rides fifty-seven's bump.
    ChestLid {
        x: i32,
        y: i32,
        z: i32,
        open: bool,
    },
    /// What came out of the water on the end of the line: the fish, by kind.
    ///
    /// **The species, not a sentence**, for the reason the lost line is not
    /// a sentence either (`Msg::FishingLineGone`): the words belong to the
    /// player's language, and the server does not know which that is. The
    /// client names it (`ui::names::animal`) -- which is the first place a
    /// player was ever told what they caught; before this a trout and a pike
    /// were both "raw fish" arriving in the pack.
    ///
    /// Appended, so it rides fifty-seven's bump.
    Caught {
        species: crate::animals::Species,
        /// How big it was, `fishing::Size::code`: the count in the pack
        /// already says it, and this is so the words can too.
        size: u8,
    },
    /// A body, a player's or an animal's, driven onto sharpened stakes
    /// (`spikes`) at `at` -- told to everybody near, the victim included,
    /// so each of them hears it where it happened.
    ///
    /// **Its own message because the cause never reaches the client
    /// otherwise.** `Health` says how much is left and not what took it,
    /// and `Blood` is any blow or cut; a sound keyed off either would play
    /// the stakes for a boar's tusk. Putting a cause on `Health` was the
    /// other way and was rejected: it is sent to one player, and a stake
    /// going into somebody -- or into a deer at the palisade -- is heard by
    /// everybody standing near. Appended last so every earlier message
    /// keeps its tag.
    Staked {
        at: (f64, f64, f64),
    },
    /// **A rack said no because the thing is the other rack's work**: a skin
    /// offered to the rack of two by two, a fish to the hide frame
    /// (`rack::refused_for_its_trade`). `rack` is the trade of the one that
    /// refused.
    ///
    /// **The trade, not a sentence**, for `Caught`'s reason: the words belong
    /// to the player's language, and `Error` carries English. Sent only for
    /// this refusal -- a stone dragged onto a rack is refused in silence, as
    /// it always was, because nobody needs telling a stone does not dry. The
    /// words matter here because the rack a player has used for a month
    /// stopped taking hides the day it became the larder, and a refusal with
    /// no reason reads as a broken rack. Appended, so it rides fifty-seven's
    /// bump.
    RackRefused {
        rack: crate::rack::Trade,
    },
    /// **What the place a player stands in is doing to their warmth**: the
    /// air, whether it is a room, how draughty, what the walls are worth,
    /// and whether a smoke hole is letting the fire's heat out
    /// (`shelter::Reading`).
    ///
    /// For the health page, which showed the skin's temperature and not the
    /// reason for it -- and a room that is cold because its door faces the
    /// wind is a room the player can fix only once they are told. Its own
    /// message and not more fields on `Body`, because it changes on a
    /// different clock: `Body` crawls with the skin, and this jumps when a
    /// door opens. Sent on `Reading::differs`. Appended, so it rides
    /// fifty-seven's bump.
    Shelter {
        reading: crate::shelter::Reading,
    },
    /// **You are riding this horse, or you are not** (`None`), and what it
    /// has in it for the ride.
    ///
    /// **What turns the movement keys into reins**, as `Oars` turns them into
    /// strokes: until it arrives the keys walk the body; after it they ride,
    /// and the client starts predicting the horse from the snapshot's
    /// (`horseback`). Sent on mounting and again twice a second while riding,
    /// because `wind` is the one thing the client cannot keep exactly -- it
    /// spends it on its own frames and the server on its ticks -- and a gauge
    /// that drifted from the horse under it would be a rider told they can
    /// gallop by a horse that will not. Appended, so it rides fifty-seven's
    /// bump.
    Mounted {
        horse: Option<EntityId>,
        /// Where the horse's feet are and which way it faces, as the server
        /// has it: what the client starts its prediction from on mounting.
        at: (f64, f64, f64),
        yaw: f32,
        /// Seconds of gallop left (`horse::Mount::wind`).
        wind: f32,
        fettle: crate::horse::Fettle,
    },
    /// **A refusal or a notice, as a code** the client says in the player's
    /// language: see `notice` for why the server no longer sends these as
    /// English in `Error`. Appended, so it rides fifty-seven's bump.
    Notice {
        what: crate::notice::Notice,
    },
    /// **A bolt of lightning came down there.**
    ///
    /// Sent to everyone within earshot (`lightning::HEARD_WITHIN`) the
    /// tick it lands, and what the client does with it is the flash and,
    /// a second or three later, the crack -- the delay worked out from
    /// the distance to `at` on both sides, because the speed of sound is
    /// a constant and a *timestamp* would need the two clocks to agree
    /// to a tenth of a second.
    ///
    /// **An event rather than a block change.** What the bolt did to the
    /// world -- the fire it started, the turf it burnt off -- arrives as
    /// ordinary block changes on the same tick, from the same code path
    /// every other edit goes through. This message carries only the
    /// thing that has no block behind it: the light and the noise. A
    /// client that missed it misses a flash and stays right about the
    /// world, which is the property every cosmetic message here has.
    /// Appended, so it rides fifty-seven's bump.
    Lightning {
        at: (f64, f64, f64),
    },
    /// **You are on the ground**, and why, and how long is left -- or, with
    /// `None`, you are not any more (raised; the death that ends it is
    /// `Died`, which clears it too).
    ///
    /// Sent when a body goes down, when it is raised, and when something
    /// takes time off the clock -- never for the clock simply running, which
    /// the client counts down itself from the last reading. A clock sent
    /// twenty times a second would be twenty packets a second to say what
    /// subtraction already knows. See `downed`.
    Downed {
        down: Option<crate::downed::Down>,
    },
    /// **A notice with numbers in it** (`notice::Said`): "3 of 6 logs on the
    /// pit kiln", "4 flints shattered". `Notice` for everything that is only
    /// words; this for the sentences that were `format!`ed in English on the
    /// server.
    ///
    /// `to_log` is where it goes: the pit's progress -- a stage reached, a
    /// log laid -- was a chat line and stays one, because it is news a player
    /// may want to read back after the banner has gone; a refusal is the
    /// banner, like every other refusal (`Error`'s arm on the client).
    /// Appended, so it rides fifty-seven's bump.
    Said {
        said: crate::notice::Said,
        to_log: bool,
    },
    /// **Where this player has been with a map on them**, and what they
    /// marked (`trail::Trail`).
    ///
    /// Sent whole once on join and then as the player walks out of what
    /// they already had -- a few cells at a time, and nothing at all while
    /// they stand still or walk over old ground. `whole` says which: true
    /// replaces what the client holds, false adds to it. Without the flag
    /// a client that joined mid-session would have to guess whether an
    /// empty list meant "you have walked nowhere" or "nothing new".
    ///
    /// **The land itself is not in here.** The client already has the
    /// chunks and surveys them into a picture of its own; this says which
    /// of that picture the player is allowed to have looked at. Sending
    /// the terrain a second time, as colours, would be a second copy of
    /// the world on the wire for a page nobody has open.
    /// Appended, so it rides fifty-seven's bump.
    Trail {
        cells: Vec<(i32, i32)>,
        marks: Vec<crate::trail::Mark>,
        whole: bool,
    },
    /// **A fish broke the surface here**: a ring, or -- `leap` -- a fish
    /// clean out of the water. To everybody near enough to see it.
    ///
    /// **The server's and not the client's**, for two reasons a client
    /// cannot answer: where the fish are (the swimmers are the server's,
    /// and a ring over empty water would teach a player to cast at
    /// nothing), and what the sky is about to do -- the fish rise more and
    /// jump more before rain (`fishing::rise_rate`, `fishing::leap_share`),
    /// and the next spell is known only to the server's sky. A few a minute
    /// at the busiest dusk, which is less than one chunk's worth of bytes an
    /// hour. Appended, on fifty-eight.
    FishRise {
        x: f32,
        y: f32,
        z: f32,
        leap: bool,
    },
    /// **What a blow just did to you**, beyond the health it took (which is
    /// `Health`) and the wounds (which is `Injuries`): where it landed, and
    /// what that does to the next few seconds.
    ///
    /// * `part` -- `injury::Part::index`, for the flash on the mannequin and
    ///   the jolt of the view: a blow on the head knocks it sideways.
    /// * `blocked` -- the shield took it. The thud, and the arm shaking.
    /// * `dazed` -- seconds of a blow on the head (`combat::DAZED_SECONDS`):
    ///   no swing, no shield, no draw, and a slower walk. The client applies
    ///   it to its own prediction, the limp's way, and the server refuses
    ///   what it refuses for the same span.
    /// * `guard_down` -- seconds the shield arm was knocked aside for
    ///   (`arms::KNOCKED_SECONDS`).
    /// * `shove` -- blocks a second added to the body: a boar's charge taken
    ///   on a shield (`fight::BOAR_SHOVE`). The client adds it to its velocity;
    ///   the anti-cheat's burst allowance is what lets it through.
    /// * `disarmed` -- what was in the hand was knocked out of it.
    ///
    /// Appended on fifty-eight, as are the two after it.
    Struck {
        part: u8,
        blocked: bool,
        dazed: f32,
        guard_down: f32,
        shove: [f32; 3],
        disarmed: bool,
    },
    /// Somebody near was struck, for the flinch: a player (`player`) or an
    /// animal (`entity`) jerks the struck part away, and a raised shield
    /// rocks. Broadcast to everybody near, the struck included, because a
    /// flinch is how anyone watching sees where the blow went.
    Flinch {
        player: Option<PlayerId>,
        entity: Option<EntityId>,
        part: u8,
        blocked: bool,
    },
    /// An arrow went into something here, for the sound of it: into wood
    /// (`0`), into earth or stone (`1`), into flesh (`2`), onto a shield
    /// (`3`), or broke (`4`). A stuck arrow's entity says where it is; this
    /// says what it sounded like, which the client cannot know without
    /// looking up a block that may be in a chunk it has not got.
    ArrowStruck {
        x: f32,
        y: f32,
        z: f32,
        into: u8,
    },
    /// **The ground moved, or is about to** (`upheaval::Told`): a slope's
    /// pebbles and the slide after them, the dust off a sagging roof and the
    /// fall, a quake's rumble and its shaking. Sent to everybody within
    /// earshot of it (`upheaval::Kind::heard_within`) with the strength *they*
    /// feel, so two players at one quake feel it from two places and see the
    /// same blocks move.
    ///
    /// The noise and the shaking only, on `Lightning`'s terms: what moved
    /// arrives as block changes and falling blocks by the paths every edit
    /// takes. Appended; fifty-nine never shipped, so it rides with the
    /// door in sixty.
    Upheaval {
        told: crate::upheaval::Told,
    },
    // ---- sixty: the sealed connection and the door. See `secure` and
    // `PROTOCOL_VERSION`'s sixty. ----
    /// The server's half of the Noise handshake, in plain: its fresh key
    /// and its permanent one, which the client remembers it by.
    Handshake(Vec<u8>),
    /// Open a window on the player's screen. One window at a time: a second
    /// `OpenForm` replaces the first, which the server counts as closed.
    ///
    /// **May arrive before `Welcome`**, which is where a login window is:
    /// the player has not been let into the world yet, and the client draws
    /// the window over its connecting screen. See `form` for what a window
    /// may hold and why the client lays it out rather than the server.
    OpenForm {
        id: crate::form::FormId,
        title: String,
        elements: Vec<crate::form::FormElement>,
    },
    /// The open window, changed -- a "wrong password" line added above the
    /// box. What the player typed survives where the element is the same
    /// kind with the same label, except in a password box, which is
    /// emptied: the password that was refused is the one thing they should
    /// not have to delete by hand.
    UpdateForm {
        id: crate::form::FormId,
        elements: Vec<crate::form::FormElement>,
    },
    /// Close the window, if it is still the one open.
    CloseForm {
        id: crate::form::FormId,
    },
    /// This device's key for the name it logged in as, handed out after a
    /// password login. The client keeps it (`net::trust`) and sends it in
    /// the next `Login`, which then needs no password. Hex.
    DeviceKey {
        key: String,
    },
    /// **The player's own line of the snapshot**: what everybody near them
    /// is told about them this tick -- what they wear and hold, their skin,
    /// their posture, their limp.
    ///
    /// `Snapshot` leaves the recipient out (`InterestGrid::nearby`), and a
    /// client has no other way to its own skin, which the server gives
    /// (`default_skin`, a plugin's `set_skin`). The client draws its own
    /// body under the eye from this (`logic::own_body`), so the body the
    /// player looks down at is the body the others see. Its own message
    /// rather than the player put back into `Snapshot`, where a client has
    /// read its own line as a confirmed gesture since 1.5 and would act it
    /// out in the hand a second time.
    ///
    /// **Sent when the figure changes** (`PlayerState::same_figure`), and on
    /// the first tick a player is in, not every tick: sent every tick it
    /// doubled the messages a client that stops reading has queued against
    /// it -- a stalled client is dropped at a count -- and a server test
    /// whose watcher stopped reading for a fight lost the snapshot it then
    /// waited for. Sent even when nobody else is near, which is when no
    /// `Snapshot` is.
    YourFigure(PlayerState),
    /// **A tree is coming down** (`fall::TreeFall`): what fell, which way,
    /// and the cells its logs will lie in when it lands. Sent as the standing
    /// tree is cleared; the logs arrive as block changes `fall::FALL_SECONDS`
    /// later, and the picture in between ends on exactly them. Appended, 66.
    TreeFall(Box<crate::fall::TreeFall>),
    /// **A blow or a throw of this player's cost this much breath**, in the
    /// stamina tank's units (`breath::effort`): the client takes it out of
    /// the tank it draws (`logic::arms::Arms::told`). The server decides the
    /// cost, and whether the blow was a tired one, out of its own copy of the
    /// tank (`fight::Fighter::exert`); the client only shows it. Appended on
    /// seventy-three.
    Exerted {
        spent: f32,
    },
    /// **A python has this player in its coils** (`at`: where they are held,
    /// `reach`: how far from it the body may go), or has let go (`at`
    /// `None`). `freed` is how much of the way out the player is, 0..1, from
    /// the blows on the python and the pulls against it together. Appended
    /// on seventy-three.
    ///
    /// Sent when it changes and once a second while it holds (`hold_the_held`
    /// on the server), so the line that says so on the screen stays up for
    /// as long as the squeezing does. The client keeps its body inside the
    /// hold (`physics::Player::coils`) instead of walking out of it and
    /// being put back, which is what it did before it was told.
    Held {
        at: Option<(f64, f64, f64)>,
        reach: f32,
        freed: f32,
    },
    /// **Prints in the ground** (`tracks`): the ones stamped since the last
    /// batch in chunks this client holds, or every one in a chunk it has
    /// just been sent. Never one message a footfall: the server gathers a
    /// fifth of a second's prints and sends each player the ones in its own
    /// chunks (`logic::tracks::Tracks::flush`). Each carries the wear it
    /// already has, so the client ages it on from there. Appended on
    /// seventy-four.
    Tracks(Vec<crate::tracks::Print>),
    /// **A native mod's own message** to its client half (`rustmod`); see
    /// `ClientMessage::Mod`. Appended on seventy-six.
    Mod {
        channel: String,
        bytes: Vec<u8>,
    },
    /// **Something was taken up off the ground**, by `by`, where it lay: a
    /// thing reached for (`ClientMessage::PickUp`), an arrow pulled out of
    /// a tree, a sheaf reaped straight into the pack. Sent to everybody
    /// near, for the sound -- the hand closing and what it closed on, at
    /// the place it was (`frame::arms::picked_up`) -- because a stone taken
    /// up is a sound the person beside you hears too. Appended on eighty.
    PickedUp {
        by: PlayerId,
        block: BlockId,
        at: (f64, f64, f64),
    },
    /// **A sheet of ice gave way under something** (`ice::gives_way`), where
    /// it was: the crack, for everybody near enough to hear it.
    ///
    /// **Its own message because the cause never reaches the client in the
    /// block change**: a sheet breaking is a sheet turning into water, and so
    /// is a sheet thawing (`Frost`), which is silent -- a lake opening in the
    /// spring is not a noise. The same two blocks, two different things that
    /// happened, and only the server knows which. Appended on eighty-one, so
    /// every earlier message keeps its tag.
    IceCracked {
        at: (f64, f64, f64),
    },
    /// **The water a chunk's cells hold beside their blocks** (`held`): a
    /// hollow log full of its pool. `whole` is every such cell of the chunk,
    /// sent right behind `ChunkData` (and nothing sent is none); otherwise
    /// the cells that changed, a level of nought taking one out.
    ///
    /// **Its own message, not a field of the chunk or of a block change**:
    /// `Chunk` is built by hand in two hundred places, and `BlockChange` is
    /// a block -- the held water changes while the block does not. Appended
    /// on eighty-three, so every earlier message keeps its tag.
    HeldWater {
        chunk: ChunkPos,
        cells: Vec<(u32, u8)>,
        whole: bool,
    },
    /// **`by` whistled, standing at `at`** (`ClientMessage::Whistle`): sent
    /// to everybody within `whistle::REACH` of it, the whistler included,
    /// who hears their own. Appended on eighty-seven.
    ///
    /// **The place, not only the id**: a friend out of the snapshot's
    /// interest radius is not on the listener's screen at all, and a
    /// whistle is how they are found -- so the sound and the mark at the
    /// edge of the screen (`ui::whistle`) are pointed at the place it was
    /// heard from, which is the whole of what an ear gets.
    Whistled {
        by: PlayerId,
        at: (f64, f64, f64),
    },
    /// **A stroke of the pestle went home in the mortar at `at`**: `done`
    /// strokes of the `of` the bowl wants (`mortar::Contents::strokes_needed`).
    /// Sent to everybody who has the chunk, the one pounding included, on
    /// every stroke the server counts. Appended on ninety-three.
    ///
    /// **Its own message because the strokes are not in the block**
    /// (`mortar`'s module note: no bits left), and a client watching somebody
    /// else pound has to see the pestle go round and the leaves go to pulp
    /// in step with the work -- not a bowl of leaves that turns to paste all
    /// at once on the last stroke. The client moves the pestle on it, throws
    /// the crumbs and plays the knock (`logic::mortar`).
    Pounded {
        at: (i32, i32, i32),
        done: u8,
        of: u8,
    },
    /// **How far each side of the piece on the spit at `at` is roasted**
    /// (`spit`): side `k` -- the side that was down when the piece went
    /// on, then a quarter on each -- as its share of the heat that chars
    /// it, in 255ths. Sent to everybody who has the chunk when a piece goes
    /// on, on every turn, and once a second while it roasts
    /// (`logic::spits::TOLD_EVERY_SECONDS`). Appended on ninety-four.
    ///
    /// **Its own message because the heat is not in the block** (`spit`'s
    /// module note), and the colour of every side -- raw, browned, done,
    /// charred -- is the thing a cook at the spit watches. In 255ths of the
    /// char so the client needs no table of pieces to colour a side.
    Roasting {
        at: (i32, i32, i32),
        sides: [u8; 4],
    },
    /// **The piece is yours to work** (`ClientMessage::OpenWork`): which work,
    /// the seed the piece is laid out from (`scraping::lay_out`), which skin
    /// it is, and the chance a pass of the knife in the hand slips
    /// (`scraping::knife_slip`). Appended on ninety-five.
    ///
    /// **The slip and not the knife**, for `StationOpen`'s reason: one number
    /// decided once from the knife the work began with, carried, so a client
    /// drawing one slip while the server replays another cannot happen, and
    /// a player swapping to a better knife half way buys nothing.
    WorkOpen {
        work: crate::handwork::Work,
        seed: u32,
        skin: BlockId,
        slip: f32,
    },
    /// **A blow knocked the tool off the piece**: hand in what was done now
    /// (`ClientMessage::WorkDone`). Strokes the client stamps after this
    /// arrived are not work -- the server stopped counting at the blow.
    /// Appended on ninety-five.
    WorkInterrupted,
    /// **How the work came out**, to the one who did it. The skin on the frame
    /// and the pack follow in their usual messages; this is what the screen
    /// says. Appended on ninety-five.
    WorkEnded {
        ending: crate::scraping::Ending,
    },
}

impl ClientMessage {
    /// Every world position and block a client names, taken into the one
    /// range the server keeps x in (`crate::wrap`). The first thing the
    /// server does with a message, before anything reads it: a chest opened
    /// a lap east of the range is the chest in the range.
    ///
    /// **Every variant is named**, the positional ones and the rest, so a
    /// variant added without deciding how its x closes is a compile error
    /// here rather than a chest that is two chests on a planet. The raft's
    /// `Deck` is in the raft's own frame, not the world's, and stays as it
    /// came; an `aim` is a direction.
    pub fn wrap_into(&mut self, wrap: crate::wrap::Wrap) {
        use crate::wrap::Row;
        if !wrap.is_planet() {
            return;
        }
        match self {
            ClientMessage::RequestChunk(pos) => pos.x = wrap.wrap_chunk(pos.x, Row::chunk(pos.z)),
            ClientMessage::RequestChunks(positions) => {
                for pos in positions {
                    pos.x = wrap.wrap_chunk(pos.x, Row::chunk(pos.z));
                }
            }
            ClientMessage::UpdateTransform { x, z, .. } => *x = wrap.wrap(*x, Row::of(*z)),
            ClientMessage::SetBlock { global_x, global_z, .. }
            | ClientMessage::OpenChest { global_x, global_z, .. }
            | ClientMessage::UseBlock { global_x, global_z, .. }
            | ClientMessage::PileLog { global_x, global_z, .. }
            | ClientMessage::SetDown { global_x, global_z, .. }
            | ClientMessage::OpenStation { global_x, global_z, .. }
            | ClientMessage::OpenWork { global_x, global_z, .. }
            | ClientMessage::Dig { global_x, global_z, .. }
            | ClientMessage::Build { global_x, global_z, .. }
            | ClientMessage::Blaze { global_x, global_z, .. }
            | ClientMessage::NameMark { global_x, global_z, .. }
            | ClientMessage::ForgetMark { global_x, global_z, .. }
            | ClientMessage::Uproot { global_x, global_z, .. }
            | ClientMessage::Cleaver { global_x, global_z, .. } => {
                *global_x = wrap.wrap_block(*global_x, Row::of_block(*global_z))
            }
            ClientMessage::Hello { .. }
            | ClientMessage::Chat(_)
            | ClientMessage::AmIAnOperator
            | ClientMessage::Pong { .. }
            | ClientMessage::MoveSlots { .. }
            | ClientMessage::SplitSlot { .. }
            | ClientMessage::QuickMoveSlot { .. }
            | ClientMessage::SortInventory
            | ClientMessage::SortChest
            | ClientMessage::DropSlot { .. }
            | ClientMessage::Craft { .. }
            | ClientMessage::SelectSlot { .. }
            | ClientMessage::CloseChest
            | ClientMessage::ChestMove { .. }
            | ClientMessage::ChestBulkMove { .. }
            | ClientMessage::ChestQuickMove { .. }
            | ClientMessage::Attack { .. }
            | ClientMessage::AttackEntity { .. }
            | ClientMessage::Digging { .. }
            | ClientMessage::Eat { .. }
            | ClientMessage::TreatInjury { .. }
            | ClientMessage::StandUp
            | ClientMessage::Equip { .. }
            | ClientMessage::Unequip { .. }
            | ClientMessage::PourIntoJug { .. }
            | ClientMessage::EmptyJug { .. }
            | ClientMessage::TakeFromJug { .. }
            | ClientMessage::Respawn
            | ClientMessage::RequestExtensions
            | ClientMessage::UseRaft { .. }
            | ClientMessage::Row { .. }
            | ClientMessage::Trim { .. }
            | ClientMessage::Deck { .. }
            | ClientMessage::ChestMoveKind { .. }
            | ClientMessage::StationBegin { .. }
            | ClientMessage::StationRun { .. }
            | ClientMessage::CloseStation
            | ClientMessage::CastLine { .. }
            | ClientMessage::Strike
            | ClientMessage::Reel { .. }
            | ClientMessage::ReelIn
            | ClientMessage::Disconnect
            | ClientMessage::TendAnimal { .. }
            | ClientMessage::Mount { .. }
            | ClientMessage::Dismount
            | ClientMessage::Rein { .. }
            | ClientMessage::OpenBags { .. }
            | ClientMessage::HelpUp { .. }
            | ClientMessage::SplitSomeSlot { .. }
            | ClientMessage::ChestMoveSome { .. }
            | ClientMessage::TakeSomeFromJug { .. }
            | ClientMessage::AttackAimed { .. }
            | ClientMessage::AttackEntityAimed { .. }
            | ClientMessage::WindUp
            | ClientMessage::Guard { .. }
            | ClientMessage::Draw { .. }
            | ClientMessage::Loose { .. }
            | ClientMessage::Throw { .. }
            | ClientMessage::Breath { .. }
            | ClientMessage::Struggle
            | ClientMessage::Whistle
            | ClientMessage::Crouch { .. }
            // A mod's bytes: whatever place is in them is the mod's to wrap.
            | ClientMessage::Mod { .. }
            // An entity, by its id: the server knows where it is.
            | ClientMessage::PickUp { .. }
            // Slots in the pack, not places in the world.
            | ClientMessage::SealJug { .. }
            | ClientMessage::Dye { .. }
            // The strokes are cells of a piece, not places in the world.
            | ClientMessage::WorkDone { .. }
            | ClientMessage::BreakSeal { .. }
            | ClientMessage::ButcherInPack { .. }
            // The door and the server's windows: names, keys and fields.
            | ClientMessage::Handshake(_)
            | ClientMessage::Login { .. }
            | ClientMessage::FormSubmit { .. }
            | ClientMessage::FormClosed { .. }
            // A head turned, nowhere in the world.
            | ClientMessage::FreeLook { .. } => {}
        }
    }
}

impl ServerMessage {
    /// Every world position, block and chunk the server names, moved to the
    /// copy nearest `x` -- the client's own player, as it walked (`crate::wrap`).
    /// The first thing the client does with a message, before anything
    /// reads it: an animal a block east of the date line is drawn a block
    /// east of a player standing a block west of it, not forty thousand
    /// kilometres west.
    ///
    /// **Every variant is named**, for `ClientMessage::wrap_into`'s reason.
    /// Left in the server's range on purpose: the trail and the marks
    /// (`Trail`), which the map keeps in that range and closes itself
    /// (`logic::map` in the client); and `Welcome`, whose spawn is where the
    /// client's own frame begins. `FishRise` and `ArrowStruck` are `f32` on
    /// the wire: a ring on the water and the sound of a shaft hitting wood,
    /// where two blocks of rounding at the far side of an Earth-sized lap
    /// are nothing a player could place; they are moved as the rest are.
    pub fn unwrap_near(&mut self, wrap: crate::wrap::Wrap, x: f64) {
        use crate::wrap::Row;
        if !wrap.is_planet() {
            return;
        }
        let block = x.floor() as i32;
        let chunk = block.div_euclid(crate::types::CHUNK_SIZE_X as i32);
        // Every one of these is handed the z of the thing it moves: its
        // copies stand a ring of *its* row apart (`Wrap::near`).
        let near_block = |global_x: &mut i32, z: i32| *global_x = wrap.near_block(*global_x, Row::of_block(z), block);
        let near = |at: &mut f64, z: f64| *at = wrap.near(*at, Row::of(z), x);
        match self {
            ServerMessage::ChunkData(data) => {
                let pos = wrap.near_chunk(data.pos.x, Row::chunk(data.pos.z), chunk);
                if pos != data.pos.x {
                    std::sync::Arc::make_mut(data).pos.x = pos;
                }
            }
            // ...and the water its cells hold, with it (`held`).
            ServerMessage::HeldWater { chunk: pos, .. } => pos.x = wrap.near_chunk(pos.x, Row::chunk(pos.z), chunk),
            ServerMessage::BlockUpdate(change) => near_block(&mut change.global_x, change.global_z),
            ServerMessage::BlockUpdates(changes) => {
                for change in changes {
                    near_block(&mut change.global_x, change.global_z);
                }
            }
            ServerMessage::TreeFall(fall) => fall.move_cells(near_block),
            // A print's column, moved whole: its place in the column is a
            // fraction of the block and does not move with it.
            ServerMessage::Tracks(prints) => {
                for print in prints {
                    near_block(&mut print.x, print.z);
                }
            }
            ServerMessage::Snapshot { states, .. } => {
                for state in states {
                    near(&mut state.x, state.z);
                }
            }
            ServerMessage::YourFigure(state) => near(&mut state.x, state.z),
            ServerMessage::Entities { states, .. } => {
                for state in states {
                    near(&mut state.x, state.z);
                }
            }
            ServerMessage::PositionCorrection { x: at, z, .. } | ServerMessage::Respawned { x: at, z, .. } => near(at, *z),
            ServerMessage::Held { at: Some(at), .. } => near(&mut at.0, at.2),
            ServerMessage::Held { at: None, .. } => {}
            ServerMessage::Blood { at, .. }
            | ServerMessage::Staked { at, .. }
            | ServerMessage::IceCracked { at, .. }
            | ServerMessage::Mounted { at, .. }
            | ServerMessage::PickedUp { at, .. }
            | ServerMessage::Whistled { at, .. }
            | ServerMessage::Lightning { at, .. } => near(&mut at.0, at.2),
            ServerMessage::Posture { at, .. } => {
                if let Some(at) = at {
                    near(&mut at.0, at.2);
                }
            }
            ServerMessage::ChestState { global_x, global_z, .. } => near_block(global_x, *global_z),
            ServerMessage::BodyWorn { x: at, z, .. }
            | ServerMessage::PitPottery { x: at, z, .. }
            | ServerMessage::SetDownItem { x: at, z, .. }
            | ServerMessage::ChestLid { x: at, z, .. } => near_block(at, *z),
            ServerMessage::Line { float, .. } => {
                if let Some(float) = float {
                    near_block(&mut float.0, float.2);
                }
            }
            // A stroke at a mortar: where the pestle and the crumbs are.
            ServerMessage::Pounded { at, .. } => near_block(&mut at.0, at.2),
            ServerMessage::Roasting { at, .. } => near_block(&mut at.0, at.2),
            ServerMessage::Landmarks { spawn, bags } => {
                near_block(&mut spawn.0, spawn.2);
                for bag in bags {
                    near_block(&mut bag.0, bag.2);
                }
            }
            ServerMessage::FishRise { x: at, z, .. } | ServerMessage::ArrowStruck { x: at, z, .. } => {
                *at = wrap.near(f64::from(*at), Row::of(*z), x) as f32;
            }
            // The ground moving: where the slide, the sag or the quake is,
            // for the dust, the pebbles and the sound -- beside the listener
            // over the date line, or a quake a stride east of them shakes
            // nothing because its dust is drawn a lap off.
            ServerMessage::Upheaval { told } => {
                told.at.0 = wrap.near(f64::from(told.at.0), Row::of(told.at.2), x) as f32;
            }
            ServerMessage::Welcome { .. }
            | ServerMessage::Trail { .. }
            | ServerMessage::Operator { .. }
            | ServerMessage::Rejected(_)
            | ServerMessage::Mod { .. }
            | ServerMessage::PlayerJoined { .. }
            | ServerMessage::PlayerLeft { .. }
            | ServerMessage::Chat { .. }
            | ServerMessage::TimeSync { .. }
            | ServerMessage::Flight { .. }
            | ServerMessage::Ping { .. }
            | ServerMessage::InventoryState { .. }
            | ServerMessage::ChestClosed
            | ServerMessage::Breath { .. }
            | ServerMessage::Health { .. }
            | ServerMessage::Nourishment { .. }
            | ServerMessage::WeatherSync { .. }
            | ServerMessage::Body { .. }
            | ServerMessage::Injuries { .. }
            | ServerMessage::Asleep { .. }
            | ServerMessage::Oars { .. }
            | ServerMessage::EquipmentState { .. }
            | ServerMessage::Died { .. }
            | ServerMessage::Kick(_)
            | ServerMessage::Extensions(_)
            | ServerMessage::Discovered { .. }
            | ServerMessage::Error(_)
            | ServerMessage::Smoke { .. }
            | ServerMessage::PlayerPresent { .. }
            | ServerMessage::StationOpen { .. }
            | ServerMessage::StationBegun { .. }
            | ServerMessage::StationResult { .. }
            | ServerMessage::WorkOpen { .. }
            | ServerMessage::WorkInterrupted
            | ServerMessage::WorkEnded { .. }
            | ServerMessage::Caught { .. }
            | ServerMessage::RackRefused { .. }
            | ServerMessage::Shelter { .. }
            | ServerMessage::Notice { .. }
            | ServerMessage::Downed { .. }
            | ServerMessage::Said { .. }
            | ServerMessage::Struck { .. }
            | ServerMessage::Flinch { .. }
            | ServerMessage::Exerted { .. }
            // The door and the server's windows: no place in the world.
            | ServerMessage::Handshake(_)
            | ServerMessage::OpenForm { .. }
            | ServerMessage::UpdateForm { .. }
            | ServerMessage::CloseForm { .. }
            | ServerMessage::DeviceKey { .. } => {}
        }
    }
}

/// Trims/sanitises a username before it's shown to other players or
/// written to a log. Runs on the *server* -- a client can send anything.
///
/// **Empty when nothing is left, and the server refuses an empty name.** It
/// used to become "player", so every name made only of characters this
/// strips was one shared name -- one profile, one pack, one set of rights,
/// for everybody who typed one.
///
/// What goes, besides control characters: **characters that draw
/// nothing** (`invisible`). A name is how players tell each other apart,
/// and "owner" with a zero-width space in it is a different identity that
/// reads, in chat and over a head, exactly as the owner. Every kind of
/// space becomes a plain one, for the same reason.
pub fn sanitize_username(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !invisible(*c))
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .take(MAX_USERNAME_LEN)
        .collect();
    cleaned.trim().to_string()
}

/// Whether a character draws nothing: Unicode's format characters (Cf --
/// the zero-width ones, the direction marks and overrides, the word
/// joiner, the byte-order mark, the tags) and the other invisible ones a
/// name could hide in (the combining grapheme joiner, the variation
/// selectors, the Hangul fillers, the Mongolian ones, the Braille blank).
/// The standard library has no category table; this is the list, from
/// Unicode 15's Cf and its Default_Ignorable_Code_Point.
pub fn invisible(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x034F
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x115F..=0x1160
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x2800
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}

pub fn sanitize_chat(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(MAX_CHAT_LEN)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "protocol_entity_tests.rs"]
mod entity_tests;
