//! Meat and fish in the smoke: what a larder rack makes over a fire.
//!
//! ## Why the smoke is its own process and not a faster wind
//!
//! The rack already had a fire in it: a fire beside a frame lifts the damp
//! and the cold (`drying::FIRE_FLOOR`, `DAMP_SLOWS`), so a swamp camp could
//! cure its catch. What came off was still *dried* meat -- the fire bought
//! the drying a pace, and nothing else. That is half of what a fire under
//! a larder is. The other half is the smoke itself, which is not heat but a
//! preservative laid into the flesh: a smoked haunch is a different food
//! from a jerked one, keeps longer, and is a better meal, because it was
//! never dried to leather.
//!
//! So the rack asks two questions now, and the second is new: is the air
//! moving (the sun and the wind, as before), and **is there smoke in it**.
//!
//! ## Cold and hot
//!
//! * **Cold smoke** is a fire banked low -- green or wet wood, which
//!   smoulders (`hearth::burns_green`, `Fires::smouldering_cells`) -- and
//!   the smoke kept round the meat. It takes [`COLD_SMOKE_SECONDS`] a piece
//!   and what comes off is [`smoked_from`]: smoked meat, smoked fish, and
//!   salted-then-smoked, the longest-keeping food in the game
//!   (`food::rot_every`).
//! * **Hot smoke** is a clean fire burning seasoned wood straight under the
//!   frame ([`HOT_BELOW`]): the meat is cooked over it in a few hours
//!   ([`HOT_SMOKE_SECONDS`]) and comes off as cooked meat, which keeps as a
//!   roast keeps. That is the real answer to what hot smoking is -- slow
//!   cooking -- and it is why it has no item of its own: a hot-smoked trout
//!   is a cooked trout with a taste to it, and a second roast in the pack
//!   that went off at the same pace as the first would be a word, not a
//!   food.
//!
//! **Which one a fire gives is the wood, not a setting.** Green wood
//! smoulders and smokes; seasoned wood burns clean and hot. So the player
//! who wants a smokehouse feeds it the logs cut today, and the one who
//! wants supper cooked while they are away feeds it the stack that has
//! seasoned -- the same decision the kiln already asks about green wood
//! (`hearth::GREEN_HEAT`), with the answer reversed.
//!
//! ## Keeping the smoke in
//!
//! An open rack in the wind barely smokes: the smoke of a fire under it
//! goes sideways with the breeze. Three ways a rack is in the smoke, and
//! the rack takes the thickest:
//!
//! * **in the open**, over a smouldering fire: [`IN_THE_OPEN`], too thin to
//!   smoke anything ([`SMOKE_ENOUGH`]) -- what that buys is the dried meat
//!   the fire always bought;
//! * **under a roof**, over a smouldering fire: [`UNDER_A_ROOF`] -- the
//!   smoke pools under the thatch and the frame smokes, slowly;
//! * **in a room full of smoke**: the room's own thickness, from the walk
//!   the hearths already make for a player's eyes (`wildfire::smoke_room`).
//!   A shed with a smouldering fire in it fills to the ceiling, and a rack
//!   in it smokes at the full pace. **That is the smokehouse**, and it is
//!   not a block: it is four walls, a roof and a fire, which a player
//!   already knows how to build and which already choke whoever stands in
//!   them.
//!
//! Rejected: **a smokehouse block**, a box with a fuel slot. It would be a
//! second fire with its own rules, and a hut that filled with smoke beside
//! it would smoke nothing -- the thing a player can see would disagree
//! with the thing that counts.
//!
//! Rejected: **smoke as a multiplier on the drying**, the rack's old shape
//! with a bigger number. Then what comes off is still dried meat and the
//! smoke is a faster wind; nobody builds a shed for a faster wind.
//!
//! ## The wood
//!
//! The game's woods are oak, birch, willow, saxaul, fir and pine
//! (`wood::WOODS`); there is no alder and the apple's wood is oak's. The
//! broadleaves smoke clean -- oak is the smokehouse wood of half of Europe,
//! birch and willow the other half's. **Fir and pine are resinous**, and
//! resin smoke lays a bitter tar on the meat: what comes off is the same
//! smoked meat, marked [`BITTER`], and worth [`BITTER_WORTH`] of a clean
//! one. A rule a player can hold -- "not the needle trees" -- and a reason
//! the taiga camp walks to the birches.
//!
//! **Bitter is a bit on the id, not a new kind**: bits ten and eleven are
//! the furniture's wood and nothing on a food item reads them
//! (`types::WOOD_LOW_SHIFT`). Two kinds per product would be eight new
//! blocks for one word; a quality on the stack would merge a bitter haunch
//! into a clean one. A bit keeps them apart in the pack and costs the name
//! table nothing -- the word comes after the name, as "green" does after a
//! log's ([`label`]).
//!
//! ## What a rack can be seen to do
//!
//! No number: the smoke is the feedback. A smouldering hearth already puts
//! up the thick plume every client draws (`campfire::Flame`), seen from
//! across the valley, and the smoked pieces hang on the far half of the
//! ridge in their own colour (`rack::HANGING`) -- red at the near end, the
//! brown-gold of the smoke at the far one.
//!
//! ## The rats
//!
//! A rat does not raid a frame that has a fire beside it: the fire is light
//! (`vermin::LIGHT_KEEPS_THEM_OUT`), and a smokehouse has a fire in it for
//! as long as it is smoking. So "the smoke keeps the vermin off" is true
//! already, by the rule that was there, and needs nothing of its own. What
//! *is* new is what a gnawed smoked haunch is (`vermin::spoiled`): one rung
//! down the ladder, as the dried one is.
//!
//! ## Left for later
//!
//! * **Smoke-tanned hides.** Smoke is how a brain-tanned skin is made to
//!   shed water. The hide frame is the other rack; it does not ask yet.
//! * **Heat that spoils a cold smoke.** Above about thirty degrees cold
//!   smoking sours the meat before the smoke reaches the middle; the rack's
//!   air reading includes the fire's own warmth, so the threshold needs the
//!   air without the fire first.
//! * **The near half of the ridge changing colour as it smokes**, not only
//!   when the first piece comes off. A column shows a kind, and the hanging
//!   table has no rows left for "half smoked" (`rack::HANGING`).

use crate::types::{BlockId, WOOD_LOW_SHIFT};

/// How long one piece takes to cold-smoke at the full thickness, in
/// seconds: eight minutes, about four fifths of a day.
///
/// **Faster than the sun's twelve** (`rack::CURE_SECONDS`), because smoke is
/// warm dry air moving over the meat at night and in the rain as well as
/// by day -- and slower than it would be if it were free: a smoulder
/// burns green logs at seven tenths of a seasoned one's time
/// (`hearth::GREEN_BURN`), so a haunch is four green logs through the fuel
/// slot. A frame of six is five days and a felled birch. That is the
/// decision: smoke the best of a hunt, and dry the rest.
pub const COLD_SMOKE_SECONDS: f32 = 480.0;

/// How long one piece takes to hot-smoke -- to cook through over a clean
/// fire under the frame -- in seconds: two minutes, five hours of a
/// ten-minute day.
pub const HOT_SMOKE_SECONDS: f32 = 120.0;

/// How thick the smoke round a rack in the open is, over a smouldering fire.
///
/// **Below [`SMOKE_ENOUGH`] on purpose**: the wind takes it sideways, and an
/// open rack over a smoky fire is a rack drying by a fire -- which is what
/// it always was (`drying::FIRE_FLOOR`).
pub const IN_THE_OPEN: f32 = 0.15;

/// ...and under a roof: the smoke pools under the thatch. Half the
/// smokehouse's pace, so the lean-to over a fire is the first smokehouse
/// and the shed with walls the better one.
pub const UNDER_A_ROOF: f32 = 0.5;

/// The thinnest smoke that smokes. Below it the rack dries as it did.
pub const SMOKE_ENOUGH: f32 = 0.3;

/// At this thickness and over, the smoke goes at the full pace: a shut
/// room with a smouldering fire fills past it (`wildfire::SMOULDER_SMOKE`),
/// and a leaky one may not.
pub const FULL_SMOKE: f32 = 0.8;

/// How far below a rack a clean fire hot-smokes it, in whole cells: the
/// fire's cell from one to this many under the frame's, and no more than a
/// cell to the side. Further off, a fire beside a rack dries it, as it
/// always did -- hot smoking is meat hung *over* the coals.
pub const HOT_BELOW: i32 = 2;

/// The mark a smoked piece carries when the smoke was resinous: bit ten.
pub const BITTER: BlockId = 1 << WOOD_LOW_SHIFT;

/// What a bitter piece is worth to eat, against a clean one: seven tenths.
///
/// **Less than a dried strip** -- a bitter smoked haunch at 9 × 0.7 is 6.3
/// against dried meat's 7 -- so a resinous smoke is a loss and not a
/// cheaper route: the days and the logs bought a worse meal than the sun
/// gives for nothing.
pub const BITTER_WORTH: f32 = 0.7;

/// What a piece on the frame becomes in cold smoke, and `None` for what
/// the smoke does nothing for (kelp and grass dry as they did; a skin is
/// the other rack's).
pub fn smoked_from(raw: BlockId) -> Option<BlockId> {
    use crate::types::*;
    match block_kind(raw) {
        BLOCK_RAW_MEAT | BLOCK_HARE_MEAT | BLOCK_FOWL_MEAT | BLOCK_BEAR_MEAT | BLOCK_WOLF_MEAT => {
            Some(BLOCK_SMOKED_MEAT)
        }
        BLOCK_RAW_FISH => Some(BLOCK_SMOKED_FISH),
        // **Salted first, then smoked**: the salt draws the water and the
        // smoke seals the outside, and what comes off keeps longest of
        // anything (`food::rot_every`).
        BLOCK_SALTED_MEAT => Some(BLOCK_SMOKED_SALTED_MEAT),
        BLOCK_SALTED_FISH => Some(BLOCK_SMOKED_SALTED_FISH),
        _ => None,
    }
}

/// What a piece on the frame becomes over a clean fire under it: cooked,
/// and `None` for what is not meat or fish.
///
/// Salted meat cooks into cooked meat: the salt was for the keeping, and a
/// roast keeps as a roast whatever was rubbed into it first.
pub fn hot_smoked_from(raw: BlockId) -> Option<BlockId> {
    use crate::types::*;
    match smoked_from(raw).map(block_kind) {
        Some(BLOCK_SMOKED_MEAT | BLOCK_SMOKED_SALTED_MEAT) => Some(BLOCK_COOKED_MEAT),
        Some(BLOCK_SMOKED_FISH | BLOCK_SMOKED_SALTED_FISH) => Some(BLOCK_COOKED_FISH),
        _ => None,
    }
}

/// Is this a smoked piece -- the four kinds the smoke makes?
#[inline]
pub fn is_smoked(block: BlockId) -> bool {
    use crate::types::*;
    matches!(
        block_kind(block),
        BLOCK_SMOKED_MEAT | BLOCK_SMOKED_FISH | BLOCK_SMOKED_SALTED_MEAT | BLOCK_SMOKED_SALTED_FISH
    )
}

/// Was this smoked over resin? Only a smoked piece can be: on anything else
/// bit ten is somebody else's (a chair's wood, a jug's seal).
#[inline]
pub fn is_bitter(block: BlockId) -> bool {
    is_smoked(block) && block & BITTER != 0
}

/// The same smoked piece, bitter. Anything else comes back unchanged.
#[inline]
pub fn bittered(block: BlockId) -> BlockId {
    if is_smoked(block) {
        block | BITTER
    } else {
        block
    }
}

/// Does this fuel make a bitter smoke? The needle trees' wood in any form,
/// and the resin itself.
pub fn smokes_bitter(fuel: BlockId) -> bool {
    use crate::types::*;
    match crate::wood::wood_of(fuel) {
        Some(wood) => matches!(wood.log, BLOCK_FIR_LOG | BLOCK_PINE_LOG),
        None => block_kind(fuel) == BLOCK_RESIN,
    }
}

/// The word the tooltip puts after a smoked piece's name, or `None`.
pub fn label(block: BlockId) -> Option<&'static str> {
    is_bitter(block).then_some("bitter")
}

/// How a fire under or round a rack is burning, as the rack sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fire {
    /// Burning green or wet fuel (`Fires::smouldering_cells`).
    pub smouldering: bool,
    /// Burning fir, pine or resin ([`smokes_bitter`]).
    pub resinous: bool,
    /// Straight under the frame, within [`HOT_BELOW`].
    pub under: bool,
}

/// What the smoke round a rack is doing this step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Smoke {
    /// Cold smoke, 0..1; nothing at all below [`SMOKE_ENOUGH`].
    pub cold: f32,
    /// A clean fire under the frame: the meat is cooking.
    pub hot: bool,
    /// The smoke is resinous.
    pub bitter: bool,
}

impl Smoke {
    /// The smoke round a rack, from the fires in reach of it, whether it has
    /// a roof, and how thick the smoke of the room it stands in is.
    ///
    /// **A smouldering fire wins over a clean one**: a rack with both a
    /// green fire and a seasoned one under it is in thick smoke, and thick
    /// smoke is what a player loading green logs meant. Hot smoking wants
    /// the clean fire alone under the frame.
    pub fn round(fires: &[Fire], roofed: bool, room: f32) -> Smoke {
        let smouldering = fires.iter().any(|f| f.smouldering);
        let room = if room.is_finite() { room.clamp(0.0, 1.0) } else { 0.0 };
        let cold = if smouldering {
            let here = if roofed { UNDER_A_ROOF } else { IN_THE_OPEN };
            here.max(room)
        } else {
            // A room full of a clean fire's smoke still smokes what hangs in
            // it -- thinner (`wildfire::SMOULDER_SMOKE` is what a green fire
            // adds), but smoke is smoke.
            room
        };
        let cold = if cold >= SMOKE_ENOUGH { cold } else { 0.0 };
        let hot = !smouldering && fires.iter().any(|f| f.under);
        // Bitter if any fire in reach is burning resin: the smoke of one
        // pine log in a shed is in everything hanging there.
        let bitter = (cold > 0.0 || hot) && fires.iter().any(|f| f.resinous);
        Smoke { cold, hot, bitter }
    }

    /// The pace of the cold smoke, 0..1: the share of [`COLD_SMOKE_SECONDS`]
    /// a second of it is worth.
    pub fn cold_pace(&self) -> f32 {
        if self.cold < SMOKE_ENOUGH {
            return 0.0;
        }
        (self.cold / FULL_SMOKE).min(1.0)
    }
}

/// How a piece's time on the frame was spent, as shares of its progress:
/// what decides what comes off.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Earned {
    /// The share of the progress made in cold smoke.
    pub smoked: f32,
    /// ...over a clean fire under the frame.
    pub hot: f32,
    /// ...in resinous smoke, cold or hot.
    pub bitter: f32,
}

/// What a piece that has finished on the frame comes off as.
///
/// **By where most of its time was spent**: more than half in the smoke and
/// it is smoked, more than half over the coals and it is cooked, and
/// otherwise it dried (`rack::cures_into`). Rejected: the last step's
/// conditions -- a haunch that hung five days in the smoke would come off
/// dried because the fire went out an hour before the end. And bitter by
/// the same half, of the smoke it had.
pub fn finished(raw: BlockId, earned: Earned) -> Option<BlockId> {
    if earned.hot > 0.5 {
        if let Some(cooked) = hot_smoked_from(raw) {
            return Some(cooked);
        }
    }
    if earned.smoked > 0.5 {
        if let Some(smoked) = smoked_from(raw) {
            let in_smoke = earned.smoked + earned.hot;
            let bitter = in_smoke > 0.0 && earned.bitter / in_smoke > 0.5;
            return Some(if bitter { bittered(smoked) } else { smoked });
        }
    }
    crate::rack::cures_into(raw)
}

#[cfg(test)]
#[path = "smoking_tests.rs"]
mod tests;
