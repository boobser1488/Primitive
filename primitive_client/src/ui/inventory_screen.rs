//! The inventory screen, opened with `I`.
//!
//! ## Interaction
//!
//! Click a slot to pick its stack up, click another to put it down.
//! Click-then-click rather than drag, because a drag has to survive the
//! cursor leaving the window, being released over nothing, and the
//! screen being closed mid-gesture, and each of those is a way to lose a
//! stack.
//!
//! Four gestures, all of them click-then-click:
//!
//! * **Left, left** -- move a stack. Onto the same block it merges;
//!   onto anything else it swaps.
//! * **Left, right** -- place half of what is held, and keep holding
//!   the rest, so a stack can be dealt out across several slots.
//! * **Shift + left** -- send a stack between the bar and the pile
//!   behind it, without picking anything up.
//! * **Left/right on a recipe** -- make one, or make as many as the
//!   ingredients allow.
//!
//! Nothing is ever destroyed: a click on empty space outside the grid
//! puts the held stack back where it came from.
//!
//! **A dressing is put on the body the same way.** Pick a bandage, a
//! splint or a poultice up out of the pack and put it down on the part of
//! the figure that needs it; the parts it would help are lit while it is
//! in hand (see `ui::mannequin`). Click-then-click here too, and not a
//! press-drag-release, for the reason at the top of this note -- and
//! because on a phone the two are the same two taps, so there is one
//! gesture to learn on both.
//!
//! **There is no close button.** Escape, the inventory key, or a tap
//! anywhere off the panel -- which on a phone is the way out, with the
//! system's Back gesture behind it. See `Intent::Close`.
//!
//! Nothing is edited here either. Every gesture turns into an `Intent`
//! for the server, which owns the inventory; the screen only draws the
//! snapshot it is sent. `sync` is what keeps a pick-up honest when that
//! snapshot changes underneath it -- see the note there.
//!
//! ## Layout
//!
//! The hotbar is the bottom row of the same grid, not a separate widget.
//! It is the same ten slots the bar draws, so moving something into the
//! bottom row of the inventory is exactly moving it onto the hotbar, and
//! the player never has to learn that they are two different things.

use crate::ui::hotbar::HotbarVertex;
use crate::logic::inventory::{Inventory, HOTBAR_SLOTS, SLOTS};
use primitive_shared::inventory::{BACKPACK_SLOTS, STORAGE_ROWS};
use crate::engine::texture::{FaceLayers, FontAtlas, FACE_SOUTH, FACE_TOP};
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};
use primitive_shared::injury::{Injuries, Part, Treatment};

// ---- layout ----
//
// The screen is two columns -- the slot grid and the recipe list -- and
// the pair is centred as a whole.
//
// The first version centred the *grid* and hung the recipes off to the
// right. That put the panel's right edge at x = 1.47 in a space that
// only runs to ±aspect, so on anything narrower than about 3:2 the
// crafting column was simply off the screen, and on a 16:9 monitor the
// whole screen sat visibly off to one side.
//
// The two columns are also no longer the same height. Recipe rows carry
// icons now, which makes them taller than a row of slots, so the panel
// is sized to whichever column is taller (`content_height`) and the
// grid is centred inside that band. Sizing to the grid was what kept
// the recipe rows short enough to be a wall of text.
//
// Everything below is derived from the cell size so there is one number
// to change, and a test checks the result fits a *square* window, which
// is the worst case the aspect divide can produce.

/// Side of one slot, in UI units.
///
/// `pub(crate)` because the chest screen is the same grid of the same
/// cells: two screens that drew slots at two sizes would read as two
/// games. See `draw_slot`, which both of them go through.
pub(crate) const CELL: f32 = 0.096;
pub(crate) const GAP: f32 = 0.011;
/// Space between the slot grid and the recipe column.
///
/// Tightened when the body column arrived. The screen is three columns
/// now rather than two, and on a square window -- the worst case the
/// aspect divide can produce -- the three of them plus their padding is
/// what has to fit inside two units of width. What gave was the air
/// between them rather than the size of a slot: a smaller cell would
/// have made the pack read differently from the hotbar it is drawn to
/// match, and that match is the point of `CELL` being shared.
const COLUMN_GAP: f32 = 0.030;
/// Space between the storage rows and the hotbar row, so the bar reads
/// as the thing it is rather than as a fourth row.
pub(crate) const HOTBAR_SPLIT: f32 = 0.030;

/// The margin between the panel's edge and what is in it.
///
/// Tightened with `COLUMN_GAP`, and for the same reason -- see the note
/// there.
pub(crate) const PANEL_PAD: f32 = 0.030;
/// Room above the first row of slots for the word "PACK".
const GRID_LABEL: f32 = 0.046;
/// Room at the top of the panel for the title: the title's own band and
/// nothing else. The book's two buttons that stood in it are tabs in the
/// row under it now (`journal_button_rect`).
fn header_height() -> f32 {
    // No title on a phone: the row of tabs says which page is showing, and
    // the title's band is the height that let the squares stay whole at
    // the physical size. See `phone`.
    if phone() {
        return 0.0;
    }
    widgets::title_band()
}
/// How far the health page's last line stands above the panel's floor.
const FOOTER_MARGIN: f32 = 0.028;

/// The plate a stack count sits on, so a white number over a pale block
/// texture is still readable.
/// How far the count's shadow is offset, and what colour it is.
const COUNT_SHADOW: f32 = 0.0034;
const COUNT_DARK: [f32; 4] = [0.13, 0.13, 0.13, 1.0];
const COUNT_TEXT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// A stack at the slot limit is worth pointing out: it is the reason
/// the next pickup will claim another slot.
const COUNT_FULL: [f32; 4] = crate::ui::widgets::ACCENT;


/// What an empty body square's ghost garment is drawn in.
///
/// Grey rather than the material's own colour, and translucent: a cap
/// drawn in leather brown at full strength is a leather cap *lying in
/// the slot*, which is exactly the thing this square is trying to say it
/// has not got. Measured against the well it sits in it comes to 3.4:1
/// -- the quiet tier's floor, which is where a thing that is a hint
/// rather than a fact belongs.
const GHOST: [f32; 4] = [0.62, 0.58, 0.54, 0.45];

/// Which picture stands for an empty body square.
///
/// The leather set, because it is the one every player meets first --
/// and because the picture is the *garment*, not the material: twelve
/// garments share these four images and the material is a tint over them
/// (`types::garment_tint`), so any of the three sets would draw the same
/// cap. Leather is simply the one whose name the player will have read.
fn ghost_garment(part: usize) -> Option<primitive_shared::types::BlockId> {
    use primitive_shared::equipment::Slot;
    use primitive_shared::types::{
        BLOCK_LEATHER_BOOTS, BLOCK_LEATHER_CAP, BLOCK_LEATHER_LEGGINGS, BLOCK_LEATHER_TUNIC,
    };
    Some(match Slot::from_index(part)? {
        Slot::Head => BLOCK_LEATHER_CAP,
        Slot::Chest => BLOCK_LEATHER_TUNIC,
        Slot::Legs => BLOCK_LEATHER_LEGGINGS,
        Slot::Feet => BLOCK_LEATHER_BOOTS,
        // The rucksack's own picture, which is the bag's -- see the
        // `rucksack` entry in `blocks.toml` for why they share it. The
        // ghost is the item picture drawn faint, exactly as the four
        // garments' are, so an empty back square says "a rucksack goes
        // here" in every language at once.
        Slot::Back => primitive_shared::types::BLOCK_RUCKSACK,
    })
}

/// What to call a body part, in the language being read.
///
/// One place, so the note under the pointer and anything that comes
/// after it cannot disagree about which square is which.
fn part_name(part: usize, language: Language) -> Option<&'static str> {
    use primitive_shared::equipment::Slot;
    Some(language.text(match Slot::from_index(part)? {
        Slot::Head => Msg::SlotHead,
        Slot::Chest => Msg::SlotChest,
        Slot::Legs => Msg::SlotLegs,
        Slot::Feet => Msg::SlotFeet,
        Slot::Back => Msg::SlotBack,
    }))
}

/// Whether dropping the stack in `from` onto the slot `jug` would pour
/// rather than move.
///
/// The client's copy of the rule the server enforces in
/// `pour_into_jug`. It is here only to decide *which gesture this
/// click is*: a wrong answer sends a message the server refuses, which
/// is a click that does nothing rather than a rule that has been got
/// round.
fn pours_into(inventory: &Inventory, from: usize, jug: usize) -> bool {
    let (Some(source), Some(vessel)) = (
        inventory.slots().get(from).copied().flatten(),
        inventory.slots().get(jug).copied().flatten(),
    ) else {
        return false;
    };
    if !primitive_shared::types::pours(source.block) {
        return false;
    }
    if primitive_shared::types::block_kind(vessel.block) != primitive_shared::types::BLOCK_JUG {
        return false;
    }
    match primitive_shared::inventory::jug_contents(&vessel) {
        // Empty: anything that pours may go in.
        None => true,
        // Already holding these goods, and not yet full. A jug holding
        // something *else* is left alone, so dropping sand on a jug of
        // grain is the ordinary swap it looks like rather than a
        // silently refused pour.
        Some((held, count)) => {
            held == source.block && count < primitive_shared::inventory::JUG_UNITS
        }
    }
}

/// The client's copy of the rule `logic::seals::seal_jug` enforces: a lump
/// of wax, resin or clay dropped on a jug that holds something and is not
/// sealed already. **After the pour**, which it never contends with but in
/// one place: clay is goods a jug takes (`types::pours`), so clay dropped on
/// an empty jug or a jug of clay with room is poured; on anything else it
/// seals. A wrong answer is a message the server refuses.
fn seals_onto(inventory: &Inventory, from: usize, jug: usize) -> bool {
    let (Some(lump), Some(vessel)) = (
        inventory.slots().get(from).copied().flatten(),
        inventory.slots().get(jug).copied().flatten(),
    ) else {
        return false;
    };
    primitive_shared::seal::Seal::of_sealant(lump.block)
        .is_some_and(|seal| primitive_shared::seal::sealed_with(&vessel, seal).is_ok())
}

/// The client's copy of the rule `butcher_in_pack` enforces: a carcass carried
/// whole in `carcass`, and in `blade` anything `animals::butcher` will cut it
/// with -- a knife, or a blade that tears the skin. A fist, a stone or a
/// stick dropped on a hare is the ordinary swap it looks like.
fn butchers(inventory: &Inventory, blade: usize, carcass: usize) -> bool {
    let (Some(tool), Some(body)) = (
        inventory.slots().get(blade).copied().flatten(),
        inventory.slots().get(carcass).copied().flatten(),
    ) else {
        return false;
    };
    primitive_shared::carcass::carried_whole(body.block)
        && matches!(
            primitive_shared::animals::butcher(body.block, Some(tool.block)),
            Some(primitive_shared::animals::Butchered::Cut { .. })
        )
}

/// What a click on the screen wants the server to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Merge onto the same block, swap with anything else.
    Move { from: usize, to: usize },
    /// Half of `from` into `to`, which must be empty or the same block.
    Split { from: usize, to: usize },
    /// `count` of `from` into `to`: the split a finger chooses the number
    /// of (`ui::split_bar`). The same rules as the half.
    SplitSome { from: usize, to: usize, count: u32 },
    /// Between the hotbar and the storage rows, whichever way round.
    QuickMove(usize),
    /// `times` is how many the player asked for, not how many are
    /// possible; the server makes as many of them as it can.
    Craft { index: usize, times: u8 },
    /// Put on whatever is in this slot of the pack.
    ///
    /// A slot rather than a block, and no destination: the body part a
    /// garment goes on is a fact about the garment
    /// (`equipment::slot_of`), so there is nothing here for the player
    /// to get wrong or for the client to lie about.
    Equip(usize),
    /// Take off what is on this body part. The index is into
    /// `equipment::ALL_SLOTS`.
    Unequip(usize),
    /// Pour the loose goods held in `from` into the jug in `jug`.
    PourIntoJug { from: usize, jug: usize },
    /// Tip the jug in this slot back out into the pack.
    EmptyJug(usize),
    /// Stop the jug in `jug` with a lump of what is in `from`: wax, resin or
    /// clay (`seal`). The pour's gesture -- the lump dropped on the jug.
    SealJug { from: usize, jug: usize },
    /// Break the seal on the jug in this slot.
    BreakSeal(usize),
    /// The next cut off the carcass in `carcass` with the blade in `blade`:
    /// a knife dropped on a hare carried whole (`carcass::carried_whole`).
    Butcher { carcass: usize, blade: usize },
    /// Put what is in `slot` on a part of the body: a bandage dropped on
    /// a bleeding arm. Whether it suits the wound is the server's to say
    /// (`injury::Injuries::treat`); the screen asks only for something
    /// that is a dressing at all.
    Treat { slot: usize, part: Part },
    /// Put the screen away.
    ///
    /// **There is no button for this any more**, on the chest screen's
    /// reasoning and at the player's request. The `X` in the header was the
    /// fourth way of saying one thing -- Escape, the inventory key and a
    /// tap anywhere off the panel all close the pack, and on a phone Escape
    /// is the system's Back gesture -- and the one that took room from the
    /// title band. What a phone has now is the tap off the panel, with Back
    /// behind it, and `a_phone_always_has_somewhere_off_the_pack_to_tap`
    /// holds the first of those true at every interface size.
    ///
    /// The cost is the chest's cost: a tap beside the panel with a stack in
    /// hand puts the stack back and stays open, so leaving while holding
    /// something is two taps, or Back.
    Close,
    /// Turn to a page of the journal: RECIPES or MAP in the title band
    /// ([`journal_button_rect`]). Like `Close`, the screen's own business
    /// and nothing a server is told -- see `journal::open_from_the_pack`.
    Journal(crate::ui::journal::Tab),
}

/// Which mouse button a click came from. Its own type rather than
/// winit's, so the screen and its tests do not depend on the windowing
/// library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// Which of the three pages the pack screen is showing.
///
/// ## Why three pages and not three screens
///
/// They are one screen because they are one gesture away from each
/// other and because two of them share a grid. The player's own squares
/// are drawn in the same place on the pack page and the rucksack page --
/// see [`slot_in_place`] -- so switching tabs moves one row of ten and
/// nothing else, which is the whole reason a tab is the right control
/// here rather than a second key and a second panel.
///
/// The health page is the odd one and earns its place by what it
/// replaces: the readings it shows were spread across a gauge on the
/// HUD, a bar that only appears when it is bad, a colour on a number and
/// four things that were never shown at all. A player who wants to know
/// why they are slow had nowhere to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    /// Every vital the server sends, read down a page.
    Health,
    /// What the pack has always shown.
    #[default]
    Pack,
    /// The worn rucksack's squares, in the row the pack's own storage
    /// occupies on the page before.
    Backpack,
    /// What the pack can make: the list and the card, on a page of their
    /// own. **On a phone only** -- a desktop has the room to draw them
    /// beside the squares, and does. See [`phone`].
    Make,
    /// The seven ages, what the next one takes, the handful of controls
    /// nobody can guess, and how much of the world has turned up.
    ///
    /// It was a tab of the journal. See `ui::ladder_screen` for the
    /// argument that moved it here and for why it is not in both.
    Learn,
}

/// The four, top to bottom down the rail, in the order they are drawn and
/// indexed. (Left to right, while they were a strip; the sentence below
/// reads the same either way.)
///
/// A player reads them as a sentence about themselves: how am I, what
/// have I, what else have I, where am I going. The body is first because
/// "how am I" comes before "what have I"; the rucksack follows the pack
/// because it is the pack's overflow and it is not always there; the
/// path is last because it is the one page that is not about this
/// minute.
///
/// **The pack used to be in the middle** and the note here said so --
/// the middle is where the eye and the thumb both start, and the pack is
/// what the screen is opened for nine times out of ten. Four tabs have
/// no middle, and of the two places the pack could go, second keeps it
/// where a returning player's thumb already is. The owner named them in
/// this order too -- "рюкзак, здоровье, гайд" is the list, not the
/// sequence -- and moving the pack to the top of the rail would have
/// moved every tab a returning player has learned.
pub const ALL_TABS: [Tab; 4] = [Tab::Health, Tab::Pack, Tab::Backpack, Tab::Learn];

impl Tab {
    fn label(self) -> Msg {
        match self {
            Tab::Health => Msg::TabHealth,
            Tab::Pack => Msg::TabPack,
            Tab::Backpack => Msg::TabBackpack,
            Tab::Make => Msg::Crafting,
            Tab::Learn => Msg::LadderTab,
        }
    }
}

/// **The rucksack's squares fit in the pack's storage rows.**
///
/// [`slot_in_place`] draws them in those rows' places, from the first, so
/// there must be room: the rucksack is half the pack (`BACKPACK_SLOTS`) and
/// the rows above the belt are the rest of it. Checked at compile time,
/// because it is a relation between two constants. Places past the
/// rucksack's last square are no square at all on its page.
const _: () = assert!(BACKPACK_SLOTS <= SLOTS - HOTBAR_SLOTS);

/// Which slot of the inventory is drawn in grid position `place`.
///
/// The belt is the belt on every page: position 0..`HOTBAR_SLOTS` is
/// always the player's own first ten squares, so the row that is on
/// screen during play never moves and never means something else. What
/// changes is the row above it -- the player's own storage on
/// [`Tab::Pack`], the rucksack's ten on [`Tab::Backpack`].
///
/// **This is the only difference between those two pages**, and it is
/// deliberate: the body column, the crafting column and the trays are
/// all still drawn, so switching tabs is not a screen change. Rejected:
/// a page with only the rucksack on it, which would have meant putting
/// the rucksack *on* was impossible from the page the rucksack is on.
///
/// The cost is that the pack's own storage and the rucksack are never on
/// screen together, so moving a stack between them is two gestures
/// through the belt -- or one shift-click, which sends a rucksack stack
/// to the belt (`Inventory::quick_move`).
///
/// `None` for a place on the rucksack page past the rucksack's last square:
/// the pack's storage is three rows and the rucksack two, and a place that
/// answered with a slot the pack does not have was a square drawn empty that
/// no click could fill.
pub fn slot_in_place(tab: Tab, place: usize) -> Option<usize> {
    if tab == Tab::Backpack && place >= HOTBAR_SLOTS {
        let square = place - HOTBAR_SLOTS;
        (square < BACKPACK_SLOTS).then_some(SLOTS + square)
    } else {
        Some(place)
    }
}

/// Where slot `slot` is drawn on page `tab`, if it is: [`slot_in_place`]
/// run backwards, by asking it rather than by a second copy of its rule.
fn place_of(tab: Tab, slot: usize) -> Option<usize> {
    (0..SLOTS).find(|&place| slot_in_place(tab, place) == Some(slot))
}

/// The room a finger's bar may take: the page, inside the panel's frame
/// and right of the rail. The panel is on the glass, so a bar held inside
/// it is too -- whichever square of whichever edge it is beside.
fn page_bounds() -> Rect {
    let panel = panel_rect();
    Rect::new(
        content_left(),
        panel.y0 + widgets::PANEL_BORDER,
        panel.x1 - widgets::PANEL_BORDER,
        panel.y1 - widgets::PANEL_BORDER,
    )
}

/// What a right click on a recipe asks for.
///
/// Not `u8::MAX`: the server runs the loop, and a bound that is merely
/// large is a bound a slow tick can feel. Sixty-four is more than a full
/// pack of any ingredient can make in one go.
pub const CRAFT_MANY: u8 = 64;

#[derive(Default)]
pub struct InventoryScreen {
    /// See `set_heat`.
    heat: primitive_shared::crafting::Heat,
    pub open: bool,
    /// The world keeps no recipe book (`journal::Pages::recipes` off): the
    /// RECIPES button is not drawn and not clicked, and MAP keeps its own
    /// place rather than sliding into the empty one. Negative so that the
    /// default -- every test, every server -- is the book.
    pub no_book: bool,
    /// The slot a click picked up from. The stack stays *in* that slot
    /// until it lands somewhere -- nothing is held in limbo, so closing
    /// the screen at any moment cannot lose it.
    held: Option<usize>,
    /// What was in that slot when it was picked up, so a snapshot that
    /// changes it underneath the player can cancel the gesture instead of
    /// completing it against something else. See `sync`.
    held_block: Option<primitive_shared::types::BlockId>,
    /// Last known cursor position in UI space.
    cursor: Option<(f32, f32)>,
    /// Which of the three pages is showing.
    ///
    /// Kept on the screen rather than in the settings, and deliberately
    /// *not* reset by `close`: a player who was looking at the rucksack
    /// and pressed `I` twice means to be looking at the rucksack. It is
    /// reset by `open_at` only when the page it is on cannot be drawn --
    /// see there.
    tab: Tab,
    /// First recipe row on screen.
    ///
    /// The list scrolls rather than the panel growing. Recipes are
    /// added over time -- the fourteenth is what pushed the screen off
    /// the bottom of a square window -- and a menu that gets taller
    /// with every addition eventually cannot be drawn at all, on a
    /// monitor nobody has yet.
    recipe_scroll: usize,
    /// The part of a line of wheel or finger not yet spent on a whole row
    /// (`wheel_recipes`): toward the end of the list positive.
    recipe_wheel: f32,
    /// Which rung the path page is reading out. See
    /// `ui::ladder_screen::LadderScreen`.
    path: crate::ui::ladder_screen::LadderScreen,
    /// Whether presses come from a finger. See `set_touch`.
    touch: bool,
    /// The recipe a finger has read and not yet made. See `set_touch`.
    chosen: Option<usize>,
    /// How much of the stack in hand the next square pressed receives.
    ///
    /// Chosen on the bar a finger's stack comes with (`ui::split_bar`),
    /// and the whole stack whenever nothing has chosen otherwise -- so a
    /// mouse, which never sees the bar, moves exactly what it always did.
    /// Kept while the stack is in hand, so `1` and a tap per square deals a
    /// stack out; put back with the next pick-up (`release`).
    portion: primitive_shared::inventory::Portion,
}

impl InventoryScreen {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn close(&mut self) {
        self.open = false;
        self.release();
        self.chosen = None;
    }

    fn release(&mut self) {
        self.held = None;
        self.held_block = None;
        self.portion = primitive_shared::inventory::Portion::Whole;
    }

    /// The bar the stack in a finger's hand comes with, if there is one.
    ///
    /// Only on glass (`set_touch`), only while something is held, and
    /// beside the square it was picked up from. One function for the
    /// drawing and the click, like every rectangle on this screen.
    fn split_bar(&self, inventory: &Inventory) -> Option<crate::ui::split_bar::Bar> {
        use crate::ui::split_bar::{Bar, Choice};
        if !self.touch {
            return None;
        }
        let from = self.held?;
        let place = place_of(self.tab, from)?;
        // The shift-click's direction: off the belt is up the screen, into
        // the storage rows over it; anything else comes down to the belt
        // (`Inventory::quick_move`).
        let mut extra = vec![Choice::Across { up: from < HOTBAR_SLOTS }];
        let holds_something = inventory
            .slots()
            .get(from)
            .copied()
            .flatten()
            .as_ref()
            .and_then(primitive_shared::inventory::jug_contents)
            .is_some();
        if holds_something {
            extra.push(Choice::Empty);
        }
        // **A sealed jug comes with OPEN** on glass: the seal broken, the
        // long press's other door. See `seal`.
        if inventory.block_in(from).is_some_and(primitive_shared::seal::is_sealed) {
            extra.push(Choice::Unseal);
        }
        // A tool, a jug, one of anything: there is no part of it to
        // choose, and five buttons that all mean "this one" are five
        // buttons in the way. What it can still do is go across or be
        // tipped out.
        if inventory.count_in(from) <= 1 {
            return Some(Bar::lay_out_row(slot_rect(place), page_bounds(), &extra));
        }
        Some(Bar::lay_out(slot_rect(place), page_bounds(), &extra))
    }

    /// Where a button of the finger's bar is drawn, for the tools that
    /// press it the way a thumb would (`ui::snapshot`).
    #[cfg(test)]
    pub fn split_bar_button(&self, inventory: &Inventory, choice: crate::ui::split_bar::Choice) -> Option<Rect> {
        self.split_bar(inventory)?
            .buttons
            .into_iter()
            .find(|(c, _)| *c == choice)
            .map(|(_, rect)| rect)
    }

    /// A tap on a finger's bar: what it asks the server for, if anything.
    ///
    /// `None` both for a choice of amount, which only changes what the next
    /// square receives, and for a tap between two buttons, which is a tap on
    /// the bar and not on whatever is under it.
    fn on_split_bar(&mut self, inventory: &Inventory, choice: Option<crate::ui::split_bar::Choice>) -> Option<Intent> {
        use crate::ui::split_bar::Choice;
        let from = self.held?;
        let count = inventory.count_in(from);
        match choice? {
            Choice::Across { .. } => {
                self.release();
                // What the shift-click does, exactly: a garment goes on.
                if inventory.block_in(from).is_some_and(primitive_shared::equipment::is_wearable) {
                    Some(Intent::Equip(from))
                } else {
                    Some(Intent::QuickMove(from))
                }
            }
            Choice::Empty => {
                self.release();
                Some(Intent::EmptyJug(from))
            }
            Choice::Unseal => {
                self.release();
                Some(Intent::BreakSeal(from))
            }
            amount => {
                if let Some(portion) = amount.portion(self.portion, count) {
                    self.portion = portion;
                }
                None
            }
        }
    }

    /// Scrolls the recipe list. Positive is down the list.
    ///
    /// Clamped at both ends rather than wrapping: a list that jumps back
    /// to the top when you overscroll costs the player the place they
    /// had found.
    ///
    /// **Clamped against the list on screen, the one `inventory` offers**,
    /// and from where the list is *drawn* (`visible_scroll`). It was bounded
    /// by the whole table -- three hundred and forty-odd rows -- so that a
    /// list which shrank as the pack emptied would not walk back to the top;
    /// and a pack offering two dozen recipes could be wheeled three hundred
    /// rows past its end. The drawing stopped at the last row, the position did not,
    /// and every one of those rows had to be wheeled back before the list
    /// moved again: "the scroll is not bounded, the list goes off into
    /// emptiness and you have to scroll all the way back" (the owner, on a
    /// mouse and on a phone, where a flick hands out a line every few
    /// millimetres). Measured: a list of twenty-six, four rows on screen,
    /// wheeled forty-six notches down, took twenty-five notches up before
    /// its top row changed (`inventory_screen_tests`).
    ///
    /// What the old bound was for still holds without it: a list that
    /// shrinks under a position is drawn clamped (`visible_scroll`) and the
    /// stored position is left alone until the player scrolls, so a recipe
    /// that comes back finds the list where it was.
    pub fn scroll_recipes(&mut self, rows: i32, inventory: &Inventory) {
        let offered = offered(inventory).len();
        let last = offered.saturating_sub(visible_recipes());
        let from = visible_scroll(self.recipe_scroll, offered);
        self.recipe_scroll = (from as i32 + rows).clamp(0, last as i32) as usize;
    }

    /// The wheel or a finger dragged on the list, in the lines the platform
    /// speaks (`platform::Event::MouseWheel`: toward the end of the list is
    /// negative): whole rows, the rest kept for the next event.
    ///
    /// A touchpad sends a line as a dozen events of a twelfth of one each,
    /// and the sign alone -- which is what the list was given -- moved it a
    /// whole row on every one of them: a two-finger stroke ran the list a
    /// dozen rows for a line's worth of travel.
    pub fn wheel_recipes(&mut self, lines: f32, inventory: &Inventory) {
        self.recipe_wheel -= lines;
        let rows = self.recipe_wheel.trunc();
        self.recipe_wheel -= rows;
        if rows != 0.0 {
            self.scroll_recipes(rows as i32, inventory);
        }
    }

    /// How far down the list it is scrolled.
    ///
    /// Read by the tests; the drawing code has it from `self`. Kept
    /// because "where is the list" is the state this screen has, and a
    /// screen whose state cannot be asked about is a screen that cannot
    /// be tested.
    #[allow(dead_code)]
    pub fn recipe_scroll(&self) -> usize {
        self.recipe_scroll
    }

    /// Which page is showing.
    ///
    /// `allow(dead_code)` for `recipe_scroll`'s reason: the drawing code
    /// has it from `self`, and a screen whose state cannot be asked
    /// about is a screen that cannot be tested.
    #[allow(dead_code)]
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Turns to a page. Any pick-up in progress is dropped: the stack it
    /// came from may not be drawn on the new page at all, and a gesture
    /// whose source is off screen is a gesture that finishes somewhere
    /// the player cannot see.
    pub fn set_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.release();
        }
    }

    pub fn set_cursor(&mut self, cursor: Option<(f32, f32)>) {
        self.cursor = cursor;
    }

    /// Whether presses on this screen come from a finger.
    ///
    /// **On glass the first tap on a recipe reads it and the second makes
    /// it.** A mouse points before it presses, so the tooltip -- the name,
    /// and what it spends -- is on screen before the click is. A finger
    /// has no pointing: the tap *was* the first the screen heard of it, so
    /// a recipe cell crafted on contact and the player learned what a
    /// picture meant by spending the materials on it. The first tap now
    /// only puts the cursor there (which raises the same tooltip a mouse
    /// gets) and remembers the recipe; a tap on that same recipe makes it,
    /// and every tap after that makes another, so making five is still
    /// five taps and not ten.
    ///
    /// Rejected: a long press to read. A rest is already the secondary
    /// chord (make as many as possible, see `platform::touch::Chord`), and
    /// "hold to find out what this is" is a gesture nobody tries on a
    /// thing that looks like a button.
    pub fn set_touch(&mut self, touch: bool) {
        self.touch = touch;
    }

    /// Whether the player is standing beside a lit fire.
    ///
    /// State on the screen rather than an argument threaded through
    /// every drawing function, for the same reason the cursor is: it is
    /// a fact about the moment that half a dozen things need and none of
    /// them owns. The frame loop sets it from the world; what the screen
    /// does with it is grey out the recipes that cannot be run here.
    ///
    /// It is only ever *advice*. The server asks the same question
    /// against its own copy of where the player is standing, and a
    /// client that lied here would have its craft refused -- see
    /// `beside_a_fire` on the server.
    pub fn set_heat(&mut self, heat: primitive_shared::crafting::Heat) {
        self.heat = heat;
    }

    /// Exposed for the tests, which assert on the pick-up/put-down
    /// state machine rather than on the pixels it produces.
    #[allow(dead_code)]
    pub fn held(&self) -> Option<usize> {
        self.held
    }

    /// Reconciles a pick-up with a fresh snapshot from the server.
    ///
    /// A held slot is only an *index*, and between picking up and putting
    /// down the server can change what is in it -- an item walked over, a
    /// craft finishing, another gesture landing. Completing the move then
    /// sends whatever happens to be there now, which is how a player
    /// throws away something they never touched. If the block under the
    /// pick-up is not the one they took hold of, the gesture is dropped.
    pub fn sync(&mut self, inventory: &Inventory) {
        self.follow_the_rucksack(inventory);
        if let Some(slot) = self.held {
            if inventory.block_in(slot) != self.held_block || self.held_block.is_none() {
                self.release();
            }
        }
    }

    /// Handles a click, returning what the server should be asked to do.
    ///
    /// `quick` is the shift-click modifier.
    ///
    /// The screen never edits the inventory itself. It cannot: the
    /// server owns it, and a click that moved a stack locally would be
    /// undone by the next snapshot -- visibly, as a stack jumping back.
    pub fn click(&mut self, inventory: &Inventory, button: Button, quick: bool) -> Option<Intent> {
        let cursor = self.cursor?;
        // Taken here so that a press on anything else forgets it: a player
        // who read a recipe, went to move a stack and came back has to
        // read it again rather than find a stale choice making something.
        let chosen = self.chosen;

        // Before everything: the way out. A tap anywhere off the panel is
        // what a thumb can hit, and it is the gesture this kind of screen
        // has on every phone, so it is the one a player tries first. See
        // `Intent::Close` for why it is the only one on the glass.
        if !panel_rect().contains(cursor.0, cursor.1) {
            // **A stack in hand is put back first, and the screen stays
            // open.** Off-panel already meant "cancel", and a player who
            // has picked something up and taps beside the panel is
            // almost always aiming at a slot and missing -- closing on
            // that would put the screen away *and* leave them wondering
            // where the stack went. So the first tap cancels and the
            // second one closes.
            if self.held().is_some() {
                self.release();
                return None;
            }
            return Some(Intent::Close);
        }

        // **A finger's bar, before anything under it.** It is drawn over
        // the squares next to the one the stack came from, so a tap on it
        // that reached the squares would drop the stack under a button.
        // See `ui::split_bar`.
        if let Some(bar) = self.split_bar(inventory) {
            if bar.covers(cursor) {
                return self.on_split_bar(inventory, bar.at(cursor));
            }
        }
        // **The card's two buttons**, on the pack page: MAKE and MAKE ALL
        // for the recipe the card shows. Dead -- a click on nothing -- when
        // it cannot be made here and now, as they are drawn.
        if makes_on(self.tab) {
            use crate::ui::split_bar::Choice;
            for (choice, times) in [(Choice::One, 1), (Choice::All, CRAFT_MANY)] {
                if card_button_rect(choice).contains(cursor.0, cursor.1) {
                    let shown = recipe_at(cursor, self.recipe_scroll, inventory).or(card_recipe(chosen, inventory));
                    let ready = shown
                        .and_then(|index| primitive_shared::crafting::RECIPES.get(index))
                        .is_some_and(|r| primitive_shared::crafting::feasibility(inventory, r, self.heat).is_ready());
                    self.release();
                    return shown.filter(|_| ready).map(|index| Intent::Craft { index, times });
                }
            }
        }

        // **RECIPES and MAP, before anything on a page**, for the tabs'
        // reason below: the title band is outside every grid. On every
        // page, because the band is drawn over every page -- on a desktop.
        // On a phone they stand under the list of the making page and
        // nowhere else, where the squares of the pack page are not.
        let journal_here = !phone() || self.tab == Tab::Make;
        if let Some(page) = journal_button_at(cursor, primitive_shared::trail::carries_map(inventory))
            .filter(|&page| journal_here && !(self.no_book && page == crate::ui::journal::Tab::Recipes))
        {
            self.release();
            return Some(Intent::Journal(page));
        }

        // **The tabs, before anything on a page.** A click that reached
        // the pages first would find the page's own "outside the grid,
        // cancel" arm -- the rail is outside every grid -- and the tabs
        // would never answer.
        if let Some(index) = tab_at(cursor) {
            let wanted = tabs()[index];
            // A rucksack page with no rucksack is refused rather than
            // shown empty: the tab is drawn greyed out (see
            // `tab_rail`), and a disabled control that still works is
            // worse than one that is not there.
            if wanted == Tab::Backpack && !inventory.backpack_open() {
                return None;
            }
            self.set_tab(wanted);
            return None;
        }

        // **Nothing below this point is on the health or path pages.**
        // Both are pages of reading with no slot, no recipe and no drop
        // target, so a click on either that is not a tab is a click on
        // nothing -- and letting it fall through would hit-test the
        // squares of the page underneath, which are not drawn. The path
        // page does have one thing to press, and it is pressed here
        // rather than below, for the same reason.
        if self.tab == Tab::Learn {
            self.path.click(cursor);
            self.release();
            return None;
        }
        if self.tab == Tab::Health {
            self.release();
            return None;
        }

        // Recipes next. They live outside the slot grid, so testing
        // slots first sends every click on the crafting column down the
        // "outside the grid, cancel" path and the menu never responds.
        // **A row chooses; the card makes.** A click on a row of the list
        // shows that recipe on the card -- what it needs, what the pack has
        // -- and the card's MAKE makes it, on a desktop and on glass alike.
        // Kept by recipe, not by row, so a list that shifts after a craft
        // cannot turn "the same place" into a different recipe.
        if let Some(recipe) = recipe_at(cursor, self.recipe_scroll, inventory).filter(|_| makes_on(self.tab)) {
            self.release();
            self.chosen = Some(recipe);
            return None;
        }
        // **...and nothing else on a phone's making page**, which has no
        // squares under it: a tap that fell through would hit-test the
        // pack page's, which are not drawn -- the health page's reason.
        if self.tab == Tab::Make {
            self.release();
            return None;
        }

        // **The figure, before the squares beside it.** A dressing put
        // down on a part asks the server to dress that part. A garment put
        // down on the figure goes on, as it would on its square -- a player
        // who drops a tunic on the body meant the body. Anything else put
        // down here is put back: a stone dropped on an arm is a stack that
        // missed its slot, and sending it would ask the server a question
        // with no answer. Empty hands on the figure are the tooltip's
        // business, not a gesture.
        if let Some(part) = body_part_at(cursor) {
            let from = self.held;
            self.release();
            let block = from.and_then(|slot| inventory.block_in(slot));
            return match (from, block) {
                (Some(slot), Some(b)) if Treatment::of(b).is_some() => {
                    Some(Intent::Treat { slot, part })
                }
                (Some(slot), Some(b)) if primitive_shared::equipment::is_wearable(b) => {
                    Some(Intent::Equip(slot))
                }
                _ => None,
            };
        }

        // The body, before the pack. Two gestures land here and they
        // are the mirror of each other: dropping a held garment on a
        // square puts it on, and clicking a filled square with empty
        // hands takes it off.
        if let Some(part) = equipment_at(cursor) {
            return match self.held.take() {
                Some(from) => {
                    self.release();
                    // Whether it *fits* is the server's to decide -- see
                    // `equip_from_slot`, which refuses anything that is
                    // not a garment for that part. The client sends the
                    // request rather than pre-judging it, on the same
                    // rule every other gesture on this screen follows.
                    Some(Intent::Equip(from))
                }
                None => Some(Intent::Unequip(part)),
            };
        }

        let Some(slot) = self.slot_at(cursor) else {
            // Outside everything: cancel the move. Nothing was taken out
            // of anywhere, so there is nothing to put back.
            self.release();
            return None;
        };

        match (button, self.held) {
            // Half of what is held, and keep holding the rest: dealing a
            // stack out across several slots is one gesture repeated,
            // not a pick-up per slot.
            (Button::Right, Some(from)) => {
                if from == slot {
                    None
                } else {
                    Some(Intent::Split { from, to: slot })
                }
            }
            // A right click with empty hands used not to be a gesture at
            // all -- it could have been made to pick up half, but
            // nothing is held in limbo here and there is nowhere for
            // that half to be. Tipping a jug out is what finally moved
            // into it.
            //
            // **Why not the left click, which is what a jug being
            // "clicked with an empty hand" would mean.** Left click on
            // a full slot picks it up, and that is how *everything* in
            // this screen is moved. Spending it on emptying would mean
            // a jug with grain in it could never be dragged to another
            // square, put in a chest or thrown out -- the player would
            // have to tip it out, move it, and pour it back. So the
            // gesture went to the button that had nothing to do.
            // ...and a sealed jug's seal is broken by the same button: the
            // one thing to do to it before anything else can be.
            (Button::Right, None) if inventory.block_in(slot).is_some_and(primitive_shared::seal::is_sealed) => {
                Some(Intent::BreakSeal(slot))
            }
            (Button::Right, None) => inventory.slots()[slot]
                .as_ref()
                .and_then(primitive_shared::inventory::jug_contents)
                .map(|_| Intent::EmptyJug(slot)),
            (Button::Left, Some(from)) => {
                // **A blade on a carcass cuts it, and stays in the hand**:
                // each drop is one cut, the next in `Species::butchering`'s
                // order, and a hare is four of them -- skin, sinew, bone,
                // meat. Put back after each, it was four picks of the knife
                // for one hare; held, it is four clicks, which is what
                // cutting is. Before the part and the swap, for the pour's
                // reason: a knife dropped on a hare means one thing.
                if from != slot && butchers(inventory, from, slot) {
                    return Some(Intent::Butcher { carcass: slot, blade: from });
                }
                // **Part of it, when a finger's bar said so**, and the rest
                // stays in hand for the next square -- the right button's
                // dealing-out, at any number. A part cannot swap, so onto a
                // different block it is the server's refusal, exactly as
                // the half is; pouring into a jug and putting a stack back
                // on its own square are whole-stack gestures whatever the
                // bar says.
                let count = inventory.count_in(from);
                let part = self.portion.of(count);
                if from != slot && part < count && !pours_into(inventory, from, slot) && !seals_onto(inventory, from, slot) {
                    return Some(Intent::SplitSome { from, to: slot, count: part });
                }
                self.release();
                if from == slot {
                    None // put it back down
                } else if pours_into(inventory, from, slot) {
                    // **Before the move, and it takes the move's
                    // place.** Dropping a handful of grain on a jug can
                    // only sensibly mean one thing, and the swap it
                    // replaces is still available by dropping the grain
                    // on any other square first. The server asks the
                    // same question again -- see `pour_into_jug` -- so
                    // getting this wrong is a gesture that does nothing
                    // rather than one that pours meat into a jug.
                    Some(Intent::PourIntoJug { from, jug: slot })
                } else if seals_onto(inventory, from, slot) {
                    // **...and a lump of wax on a jug seals it**, for the
                    // pour's reason: it can only mean one thing, and the
                    // swap it takes the place of is one square away.
                    Some(Intent::SealJug { from, jug: slot })
                } else {
                    Some(Intent::Move { from, to: slot })
                }
            }
            (Button::Left, None) => {
                // Picking up nothing is not a gesture worth starting.
                if inventory.count_in(slot) == 0 {
                    return None;
                }
                if quick {
                    // **Shift-clicking a garment puts it on.** The
                    // gesture already means "send this where it
                    // obviously goes", and for a cuirass that is not the
                    // other half of the pack. Nothing else changes: a
                    // shift-click on anything that is not a garment is
                    // the move between the hotbar and the storage rows
                    // it always was.
                    if inventory
                        .block_in(slot)
                        .is_some_and(primitive_shared::equipment::is_wearable)
                    {
                        return Some(Intent::Equip(slot));
                    }
                    return Some(Intent::QuickMove(slot));
                }
                self.held = Some(slot);
                self.held_block = inventory.block_in(slot);
                None
            }
        }
    }

    /// The slot the cursor is over, for the throw-out key.
    pub fn hovered_slot(&self) -> Option<usize> {
        self.cursor.and_then(|cursor| self.slot_at(cursor))
    }

    /// Which slot of the inventory a point is over, on the page that is
    /// showing.
    ///
    /// The exact inverse of what draws them: the grid places are the
    /// same on both slot pages and [`slot_in_place`] is the one thing
    /// that differs, so it is applied here and nowhere else.
    fn slot_at(&self, cursor: (f32, f32)) -> Option<usize> {
        if matches!(self.tab, Tab::Health | Tab::Learn) {
            return None;
        }
        slot_place_at(cursor).and_then(|place| slot_in_place(self.tab, place))
    }

    /// Seeds the cursor when the screen opens.
    ///
    /// Without it the first click after opening does nothing: the
    /// pointer has not *moved* yet, so no `CursorMoved` has arrived and
    /// the screen has no idea where it is. That reads as the inventory
    /// ignoring clicks.
    pub fn open_at(&mut self, cursor: Option<(f32, f32)>) {
        self.open = true;
        self.release();
        self.cursor = cursor;
    }

    /// Puts the screen back on the pack page when the page it is on has
    /// stopped existing.
    ///
    /// The only page that can stop existing is the rucksack's, and it
    /// stops the moment the rucksack comes off -- which can happen while
    /// the screen is open, because taking it off is a gesture on this
    /// very screen. Left alone, the player would be looking at ten
    /// squares that are not there.
    ///
    /// Called from `sync`, beside the other thing a fresh snapshot can
    /// invalidate.
    fn follow_the_rucksack(&mut self, inventory: &Inventory) {
        if self.tab == Tab::Backpack && !inventory.backpack_open() {
            self.tab = Tab::Pack;
            self.release();
        }
    }

    /// A fingerprint of what `build` would draw, cheap enough to take
    /// every frame -- see the UI block in `main`, which only rebuilds
    /// the interface when a key like this one changes.
    ///
    /// The raw cursor position is in it because the screen genuinely
    /// draws at the cursor: the tooltip and the stack in hand both ride
    /// the pointer, so a moved mouse *is* a changed screen. The
    /// inventory itself is not -- the caller already fingerprints the
    /// inventory, and hashing it twice would only hide that.
    pub fn ui_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.open.hash(&mut h);
        self.held.hash(&mut h);
        // A finger's bar: pressing `+` twice changes the number and not
        // the pointer, and a key without it would draw the first `+` only.
        self.portion.hash(&mut h);
        self.chosen.hash(&mut h);
        self.tab.hash(&mut h);
        // Which rung is read out. Left out, pressing one would light it
        // and read out the one before it until the mouse moved.
        self.path.key().hash(&mut h);
        self.recipe_scroll.hash(&mut h);
        self.cursor
            .map(|(x, y)| (x.to_bits(), y.to_bits()))
            .hash(&mut h);
        h.finish()
    }

    /// Builds the screen. Returns nothing when closed.
    ///
    /// The `Vec`-returning form, kept for the tests: they assert on one
    /// widget's output in isolation, which is exactly what appending
    /// into a shared list is designed not to produce.
    #[cfg(test)]
    pub fn build(
        &self,
        font: FontAtlas,
        layers: &FaceLayers,
        inventory: &Inventory,
        stamina_fraction: f32,
        language: Language,
    ) -> Vec<HotbarVertex> {
        self.build_wounded(font, layers, inventory, &Injuries::default(), language, stamina_fraction)
    }

    /// ...with a body that has something wrong with it, for the tests and
    /// the snapshots that are about the figure.
    #[cfg(test)]
    pub fn build_wounded(
        &self,
        font: FontAtlas,
        layers: &FaceLayers,
        inventory: &Inventory,
        injuries: &Injuries,
        language: Language,
        stamina_fraction: f32,
    ) -> Vec<HotbarVertex> {
        let mut out = Vec::new();
        self.build_into(
            font,
            layers,
            inventory,
            &primitive_shared::inventory::Equipment::new(),
            injuries,
            &Vitals { stamina: stamina_fraction, ..Vitals::default() },
            crate::ui::ladder_screen::Learning::nothing_yet(),
            language,
            &mut out,
        );
        out
    }

    /// The same screen, appended to a list the caller keeps between
    /// frames -- so a rebuild reuses the allocation instead of making a
    /// fresh one.
    #[allow(clippy::too_many_arguments)] // a screen has a lot on it
    pub fn build_into(
        &self,
        font: FontAtlas,
        layers: &FaceLayers,
        inventory: &Inventory,
        equipment: &primitive_shared::inventory::Equipment,
        injuries: &Injuries,
        vitals: &Vitals,
        learning: crate::ui::ladder_screen::Learning,
        language: Language,
        out: &mut Vec<HotbarVertex>,
    ) {
        crate::ui::style::set_scope("inventory");
        if !self.open {
            return;
        }
        let mut p = Painter::onto_themed(font, std::mem::take(out), crate::ui::style::theme(crate::ui::style::Surface::Bag));
        p.scrim(widgets::SCRIM);

        let panel = panel_rect();
        p.deep_panel(panel);
        // Not indented: nothing stands in front of the title in the band
        // any more (see `Intent::Close`), so it starts where the body
        // column under it does.
        //
        // **The whole band, not twelve thousandths short of it.** The
        // drawn band used to stop above the room `panel_rect` had
        // reserved, which is how the rule under the title ended up
        // floating in the air between the title and the tabs -- and,
        // with the band that much shallower, through the title itself.
        // One number for the room and for what is drawn in it.
        //
        // Across the page, not the panel: the rail runs up beside the
        // title rather than under it. See `page_rect`.
        if !phone() {
            p.panel_header(page_rect(), language.text(self.title()), header_height(), 0.0);
        }
        let carries_map = primitive_shared::trail::carries_map(inventory);
        tab_row_draw(&mut p, layers, self, inventory.backpack_open(), carries_map, language);

        // ---- the health page, which shares nothing below this ----
        //
        // An early return rather than a branch round each of the dozen
        // things below it. The two slot pages are the same screen with
        // one row swapped (`slot_in_place`); the health page is a
        // different screen that happens to be behind the same key, and
        // pretending otherwise would mean a condition on every line of
        // the drawing code.
        if self.tab == Tab::Health {
            health_page(&mut p, vitals, injuries, language);
            self.rail_note(&mut p, language);
            *out = p.into_vertices();
            return;
        }
        // ...and the path page, for the same reason: it shares the
        // panel, the header and the tabs with the pages below, and not
        // one thing under this line.
        if self.tab == Tab::Learn {
            self.path.paint(&mut p, layers, learning, self.cursor, language);
            self.rail_note(&mut p, language);
            *out = p.into_vertices();
            return;
        }

        // The three columns' floors, before anything that stands on them.
        // The list's floor only when there is a list: under "nothing can
        // be made" it was an empty well the height of five rows -- the
        // empty MAKING panel this column was redrawn to be rid of.
        let listed = !offered(inventory).is_empty();
        let making = makes_on(self.tab);
        let squares = squares_on(self.tab);
        for tray in [squares.then(body_tray), squares.then(pack_tray), (listed && making).then(recipe_tray)].into_iter().flatten() {
            p.well(tray, p.theme().tray);
        }
        if making {
            let hovered_recipe = self.cursor.and_then(|c| recipe_at(c, self.recipe_scroll, inventory));
            crafting_panel(
                &mut p,
                layers,
                inventory,
                hovered_recipe,
                card_recipe(self.chosen, inventory),
                self.cursor,
                self.recipe_scroll,
                language,
                self.heat,
            );
        }
        // A phone's making page is the list and the card and nothing else:
        // the squares are a page away (`phone`).
        if !squares {
            self.rail_note(&mut p, language);
            *out = p.into_vertices();
            return;
        }
        // The band behind the belt, so the ten squares that are on screen
        // during play are visibly the same ten -- and their keys over them.
        p.well(belt_strip(), p.theme().row);

        // ---- what the player has on ----
        //
        // Drawn before the pack, so a garment being dragged out of a
        // square passes over the pack rather than under it.
        let over_body = self.cursor.and_then(equipment_at);
        // One caption over the column, level with the ones over the pack
        // and the list: what is on the body.
        {
            let text = language.text(Msg::Worn);
            let (text, scale) = widgets::fit_line(text, widgets::size::caption(), body_column_width());
            p.text(&text, content_left(), caption_top(scale), scale, widgets::ink::faded());
        }
        // **What is in hand decides what the four squares can say.** A
        // boot square with a hat in hand looked exactly like a boot
        // square with nothing in hand, so the only way to learn that a
        // hat does not go on a foot was to try it and watch the stack
        // come back. With something held, every square that will not
        // take it is hatched. See `SlotEdge::Barred`.
        let in_hand = self.held.and_then(|slot| inventory.block_in(slot));
        for part in 0..primitive_shared::equipment::SLOTS {
            let cell = equipment_rect(part);
            let worn = equipment.slots().get(part).copied().flatten();
            let takes_it = in_hand.map(|block| {
                primitive_shared::equipment::slot_of(block).map(|slot| slot.index()) == Some(part)
            });
            draw_slot_worn(
                &mut p,
                cell,
                layers,
                worn.map(|stack| stack.block),
                // Never a count: a garment is a thing you have on, and
                // "1" printed in the corner of every square would be
                // four ones saying nothing.
                0,
                if over_body == Some(part) {
                    SlotEdge::Hovered
                } else if takes_it == Some(false) {
                    SlotEdge::Barred
                } else {
                    SlotEdge::Plain
                },
                worn.map(|stack| stack.condition()),
            );
            // An empty square says which part it is, so the four are not
            // four identical holes.
            //
            // **A ghost of the garment, not a letter.** They were
            // labelled `H C L F` -- one character each, translated, and
            // still a riddle: `C` is a chest piece or a cape or a cap
            // depending on who is reading, and the screen that could
            // have settled it is the one asking the question. A pointer
            // could have been rested on the square for a note; a phone
            // has no pointer to rest, and a phone is where this screen
            // is hardest to read.
            //
            // So the empty square holds the picture of the thing that
            // goes in it, drawn faint -- the shape of a cap over the
            // head square and a pair of boots over the feet one. It is
            // the same trick `icon_beside` is for: a picture works in
            // four languages at once and costs no layer of the texture
            // array, because these four images are already in it (see
            // `types::garment_tint`, which is why twelve garments share
            // them).
            if worn.is_none() {
                if let Some(ghost) = ghost_garment(part) {
                    icon_tinted(&mut p, cell, icon_layer(layers, ghost), GHOST);
                }
            }
        }

        // ---- the figure ----
        //
        // Beside the squares and in the same tray, because they are the
        // same body: the squares say what it is wearing and the figure
        // says what is wrong with it. Its heading sits level with the ones
        // over the squares and the recipes, for the reason those two are
        // level with each other.
        {
            let figure = mannequin_rect();
            crate::ui::mannequin::draw(
                &mut p,
                figure,
                injuries,
                self.cursor.and_then(body_part_at),
                self.held.and_then(|slot| inventory.block_in(slot)),
            );
        }

        let hovered = self.cursor.and_then(|cursor| self.slot_at(cursor));
        // Pointing at a recipe lights up the slots it would spend. The
        // two columns are otherwise unconnected: the row says "4
        // cobblestone" and the player still has to find the cobblestone.
        let wanted = self.cursor.and_then(|c| recipe_at(c, self.recipe_scroll, inventory)).filter(|_| makes_on(self.tab)).or(self.chosen).and_then(primitive_shared::crafting::recipe);

        // **Over grid places, not over slot numbers.** Which slot stands
        // in a place is the page's business (`slot_in_place`), and the
        // belt is the same ten squares on every page -- so this loop
        // draws the same grid either way and the rucksack page differs
        // by one row of contents.
        for place in 0..SLOTS {
            let Some(slot) = slot_in_place(self.tab, place) else {
                continue;
            };
            let block = inventory.block_in(slot);
            let ingredient_here = matches!((wanted, block), (Some(r), Some(b))
                if r.inputs.iter().any(|&(input, _)| input == b));
            let edge = if self.held == Some(slot) {
                SlotEdge::Source
            } else if hovered == Some(slot) {
                SlotEdge::Hovered
            } else if ingredient_here {
                SlotEdge::Ingredient
            } else {
                SlotEdge::Plain
            };
            draw_slot_stack(
                &mut p,
                slot_rect(place),
                layers,
                inventory.slots().get(slot).copied().flatten(),
                edge,
            );
        }

        // The belt's keys in each square's top-left corner, inside the room a
        // count leaves (`widgets::cell_inner`): the number that picks it in
        // play, 1 to 9 and 0.
        //
        // **Not on a phone**, which has no keys to press them with: there the
        // number named nothing a player could do, in writing a fifth under
        // the smallest a phone may draw (`widgets::MIN_CAP_DP`).
        for place in (0..HOTBAR_SLOTS).filter(|_| !phone()) {
            let inner = widgets::cell_inner(slot_rect(place));
            let key = format!("{}", (place + 1) % 10);
            p.text(&key, inner.x0, inner.y1, widgets::size::count() * 0.8, widgets::ink::faded());
        }

        // A word over the storage row on the rucksack page, and none on
        // the pack page.
        //
        // **Only where it changes something.** The pack page names
        // nothing above the belt, on the argument the belt strip makes a
        // dozen lines up: a caption over squares that are obviously the
        // pack says nothing the screen has not said. The rucksack page
        // is the one case where the same row of squares is a different
        // place, and there the word is the only thing saying so.
        if self.tab == Tab::Backpack {
            let row = slot_rect(HOTBAR_SLOTS);
            let text = language.text(Msg::TabBackpack);
            // Over the row itself, and clear of `Msg::Worn`: the pack
            // hangs from the floor of the band now (see `slot_rect`), so
            // its first row is well below the caption line the worn
            // squares use and the two cannot collide.
            let room = slot_rect(SLOTS - 1).x1 - row.x0;
            let scale = widgets::fitted_scale(text, widgets::size::caption(), room, 0.7);
            p.text(text, row.x0, widgets::caption_top_over(row.y1, scale), scale, widgets::ink::accent());
        }

        // **One line, and only what the pack itself decides.**
        //
        // There were four numbers on two lines: weight, load, speed and
        // stamina. Stamina is already a bar on the HUD, drawn a moment
        // ago and still on screen behind this panel, and load is weight
        // said again as a percentage. What is left is the pair that
        // cannot be read anywhere else -- what the pack weighs, and what
        // carrying it is costing you.
        //
        // **In words unless the numbers were asked for** (`ui::words::load`):
        // "load: very heavy: no running" is the stage the body is at, which
        // is what decides the walk; "62 kg, speed 72%" made a player do the
        // sum the stage has already done.
        let weight = inventory.total_weight();
        let load = primitive_shared::load::load_fraction(weight);
        let summary = if vitals.detailed {
            format!(
                "{weight:.0} {}   {} {:.0}%",
                language.text(Msg::KgCarried),
                language.text(Msg::Speed),
                primitive_shared::load::speed_scale(weight) * 100.0,
            )
        } else {
            format!(
                "{}: {}",
                language.text(Msg::Load),
                language.text(crate::ui::words::load(weight)),
            )
        };
        let colour = if load >= 1.0 {
            widgets::ink::danger()
        } else if load > 0.6 {
            widgets::ink::accent()
        } else {
            widgets::ink::faded()
        };
        // **A bar under the belt, and the words over it**: how full the
        // pack is, at a glance, and what that is costing, in words.
        let bar = weight_bar();
        p.track(bar, p.theme().well);
        let filled = load.clamp(0.0, 1.0);
        if filled > 0.0 {
            p.quad(Rect::new(bar.x0, bar.y0, bar.x0 + bar.width() * filled, bar.y1), colour);
        }
        let (summary, scale) = widgets::fit_line(&summary, widgets::size::note(), bar.width());
        p.text(&summary, bar.x0, bar.y1 + 0.010 + widgets::cell_height(scale), scale, colour);

        // A finger's bar, over the page it is about. See `ui::split_bar`.
        if let (Some(bar), Some(from)) = (self.split_bar(inventory), self.held) {
            let count = inventory.count_in(from);
            let caption = inventory
                .block_in(from)
                .map(|block| crate::ui::names::stack_line(block, count, language))
                .unwrap_or_default();
            bar.draw(&mut p, &caption, Some((self.portion, count)), self.cursor, language);
        }

        // Last, so they sit over everything they describe. The stack in
        // hand rides the cursor: the gesture is click-then-click rather
        // than a drag, and without something following the pointer there
        // is nothing on screen that says a stack is in hand at all --
        // only a coloured border on a slot the player has since looked
        // away from.
        if let Some(cursor) = self.cursor {
            match self.held {
                // **Not on glass.** A finger's "pointer" is wherever it last
                // tapped, which after a press of the bar is a button of the
                // bar -- and the stack was drawn riding it, over the `1/2`
                // it had just pressed. The square it came from is ringed
                // and the bar names what is in it; that is what says a stack
                // is held, on glass.
                Some(_) if self.touch => {}
                Some(slot) => held_stack(&mut p, layers, inventory, slot, cursor),
                // Not while carrying something: the two would sit on top
                // of each other, and the player already knows what they
                // picked up.
                None => tooltip(
                    &mut p,
                    self.tab,
                    inventory,
                    injuries,
                    cursor,
                    self.recipe_scroll,
                    language,
                    self.heat,
                    vitals.detailed,
                ),
            }
        }
        self.rail_note(&mut p, language);

        *out = p.into_vertices();
    }

    /// What the heading says: `INVENTORY`, or on a bare rail the name of
    /// the page that is showing.
    ///
    /// **A bare tab has to be told apart without its word, and this is
    /// half of how.** Two answers were on the table and both are taken,
    /// because they answer different questions:
    ///
    /// * *Where am I?* -- the heading. On a bare rail it is the page's own
    ///   name, `ПОЖИТКИ` or `ТЕЛО`, so a player who pressed a picture they
    ///   did not know is told what they opened, at the size titles are
    ///   written and without doing anything. `INVENTORY` over a rail of
    ///   four unnamed pictures says the one thing the player already
    ///   knows. On a worded rail the showing tab says it, and the heading
    ///   stays what it always was.
    /// * *What is that?* -- the note under the pointer (`rail_note`).
    ///
    /// Rejected: the note alone. A phone has no pointer until a finger is
    /// down, and a tap on a tab turns the page at once -- it is harmless,
    /// so it should -- which leaves the heading as the only thing a phone
    /// player reads; making a tab's first tap read its name and the
    /// second turn the page, the way the recipe grid does, would be two
    /// taps for the gesture made on every visit, to spare a player one
    /// harmless look at the wrong page.
    fn title(&self) -> Msg {
        match rail() {
            Rail::Worded => Msg::Inventory,
            Rail::Bare => self.tab.label(),
        }
    }

    /// On a bare rail, the name of the tab under the pointer, in the note
    /// every other thing on this screen is explained in.
    ///
    /// Last, so it is over the page; held to `note_bounds`, which starts
    /// right of the rail, so the name of one tab is never drawn over
    /// another. Not while a stack is in hand, for the tooltip's reason:
    /// the two would sit on each other. On a phone it is there for as long
    /// as the finger that pressed the tab is, which is the moment it is
    /// wanted.
    fn rail_note(&self, p: &mut Painter, language: Language) {
        if rail() != Rail::Bare || self.held.is_some() {
            return;
        }
        let Some(cursor) = self.cursor else { return };
        if let Some(index) = tab_at(cursor) {
            hover_note(p, cursor, language.text(tabs()[index].label()), note_bounds());
        }
    }
}

/// Every reading the server sends about the body, in one argument.
///
/// **One struct rather than six more parameters on `build_into`**, which
/// already takes eight. They all arrive in two messages
/// (`ServerMessage::Body` and `Health`/`Nourishment`) and they are all
/// drawn on one page, so they travel together -- and the seventh
/// argument is the one somebody passes in the wrong order.
///
/// `stamina` is the client's own prediction rather than a number off the
/// wire, which is deliberate and is the same value the HUD bar draws:
/// two readings of one thing that disagreed would be worse than not
/// showing it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vitals {
    /// Health left, 0..1.
    pub health: f32,
    /// How full, 0..1.
    pub nourishment: f32,
    /// Breath left, 0..1, as the client predicts it.
    pub stamina: f32,
    /// Everything `ServerMessage::Body` carries.
    pub body: crate::ui::hud::BodyGauges,
    /// Numbers on the readings, or words (`ui::words`,
    /// `ClientSettings::detailed_numbers`).
    pub detailed: bool,
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            health: 1.0,
            nourishment: 1.0,
            stamina: 1.0,
            body: crate::ui::hud::BodyGauges::default(),
            detailed: false,
        }
    }
}

/// How tall one line of the health page is *at most*.
///
/// A ceiling rather than the step itself: ten rows have to end above the
/// panel's floor, and the row that fell through it was the tenth --
/// found in a picture, which is what the dump test is for. The step
/// actually used is whichever is smaller, this or what fits.
const VITAL_ROW: f32 = 0.060;
/// How wide the little bar beside a reading is, and how tall.
///
/// It was 0.26. The four hundredths it gave up paid for [`VITAL_MARK`]
/// and its gap, so the readings at the end of the rows sit within two
/// thousandths of where they always did and the wound column beside
/// them did not have to move at all.
const VITAL_BAR: f32 = 0.22;
const VITAL_BAR_HEIGHT: f32 = 0.020;

/// The mark at the head of a row, for the vitals that are also strips
/// over the hotbar.
///
/// **The join between the two screens, and it was missing.** A player
/// who wanted to know which strip was which read the HUD, came here and
/// found ten words and ten bars in a colour scheme of their own -- the
/// same seven quantities described twice with nothing in common. The
/// mark is the one thing both screens can carry unchanged: the heart at
/// the head of this row is the heart beside that strip, and the pause
/// screen's key names it.
///
/// Four rows have no mark -- wetness, filth, diet and recovery -- and
/// that blank is information rather than an omission: those four are
/// *not* on the HUD, so a player looking for them among the strips
/// would look forever.
const VITAL_MARK: f32 = 0.030;
/// Air between a mark and the word it belongs to.
const VITAL_MARK_GAP: f32 = 0.012;
/// The narrowest the label column is ever drawn, and the widest.
///
/// **It used to be one number, 0.50, and it was wrong.** The comment on
/// it said it had been measured against Polish, and it had -- at some
/// earlier size, for some earlier set of rows. At the size the page
/// actually writes, `roznorodnosc jedzenia` is 0.68 across, so the
/// Polish page drew its longest label straight through the bar beside
/// it. A fixed column has to be re-measured by hand every time a word,
/// a language or a size changes, and nothing tells you when it was not.
///
/// So the column is measured from the labels it is actually holding
/// (see `health_page`), between a floor -- so a page of short words does
/// not pull the bars up against them -- and a ceiling that leaves the
/// wounds beside it a readable column. Nothing on this page is
/// clickable, so a column that is a little wider in Polish costs
/// nothing; a control that moved with the language would be a different
/// argument (see the note over `tab_rect`).
const VITAL_LABEL_MIN: f32 = 0.50;
const VITAL_LABEL_MAX: f32 = 0.78;

/// Draws the health page: every vital down the left, every wound down
/// the right.
///
/// ## Why a bar *and* a number on every row
///
/// The bar is what a glance reads and the number is what a decision
/// needs. The HUD has bars and no numbers, which is right for a thing
/// that is on screen while you are being chased; this page is opened on
/// purpose, and "is my water low" has already been answered by the HUD
/// by the time a player comes here. What they came for is how low.
///
/// ## Comfort
///
/// **It is not on this page and it is not going to be.** Comfort is a
/// hidden score the server adds up out of a dozen things -- warmth, wet,
/// filth, smoke, a fire nearby, a roof, a bed -- and printing it would
/// turn a set of habits into a number to optimise, which is exactly the
/// failure the design rule in `CLAUDE.md` names. What is printed instead
/// is what comfort *does*: the multiplier on how fast breath comes back
/// (`comfort::recovery`, sent as `ServerMessage::Body::recovery`). A
/// player who sees `x0.70` and reads the three rows above it -- soaked,
/// filthy, freezing -- has been told everything the hidden number knows,
/// in terms of things they can do something about.
///
/// Warmth is a temperature and a colour rather than a band name, for a
/// smaller version of the same reason: the five bands have no translated
/// names anywhere in the game, and five new strings to say what a
/// coloured number already says is furniture.
fn health_page(p: &mut Painter, vitals: &Vitals, injuries: &Injuries, language: Language) {
    let panel = panel_rect();
    let left = content_left();
    let top = content_top() - GRID_LABEL;

    // Falling is *good* for four of these and bad for three, so each row
    // says which way is which rather than sharing one ramp -- a green
    // "wetness 90%" is a page that has stopped meaning anything.
    let good_high = |fraction: f32| {
        if fraction < 0.25 {
            widgets::ink::danger()
        } else if fraction < 0.5 {
            widgets::ink::accent()
        } else {
            widgets::ink::good()
        }
    };
    let good_low = |fraction: f32| good_high(1.0 - fraction);

    let body = &vitals.body;
    let warmth_colour = match body.comfort {
        primitive_shared::body::Comfort::Freezing
        | primitive_shared::body::Comfort::Scorching => widgets::ink::danger(),
        primitive_shared::body::Comfort::Cold | primitive_shared::body::Comfort::Warm => {
            widgets::ink::accent()
        }
        primitive_shared::body::Comfort::Comfortable => widgets::ink::good(),
    };
    let groups = f32::from(body.diet_groups.min(4)) / 4.0;
    // **A state, unless the numbers were asked for** (`ui::words`): the
    // number is kept beside each word below so the one setting can bring
    // every figure back, and the colour ramp is the same either way.
    let say = |word: Msg, number: String| {
        if vitals.detailed {
            number
        } else {
            language.text(word).to_string()
        }
    };
    let percent = |fraction: f32| format!("{:.0}%", fraction.clamp(0.0, 1.0) * 100.0);
    use crate::ui::words;

    // (label, what it reads, its colour, how full its bar is, the mark
    // and bar colour it shares with the strip over the hotbar)
    //
    // A table rather than ten copies of the same three draw calls, on
    // the argument `player_model::PARTS` makes at length: a row that is
    // data can be reordered or retuned by anybody, and a row that is
    // code is arithmetic nobody can edit.
    //
    // **The last column is the fix this pass was for.** The reading's
    // colour says how a row is *doing* -- green above half, amber, pink
    // when it is serious -- and that is worth keeping, because four of
    // these are good when they fall and a single ramp would be a lie on
    // half the page. But it was on the bar as well, so the bar said
    // nothing the number did not and the page had no way at all of
    // saying *which meter this is*. The bar now carries the meter's own
    // hue out of `hud::GAUGE_LEGEND` -- the blue of the drop, the ochre
    // of the bowl -- and the reading keeps the ramp. Two facts, two
    // places, instead of one fact twice.
    //
    // Tiredness takes `WEARY_FILL` rather than the rested violet
    // because this page counts it the other way up: the strip fills as
    // a player rests and this bar fills as they tire, so the colour it
    // wants is the one the strip turns when it is nearly empty. Same
    // hue, right end of it.
    type Row = (Msg, String, [f32; 4], Option<f32>, Option<(crate::ui::hud::Icon, [f32; 4])>);
    // The two meters with a picture for a mark draw it here too (the
    // stomach and the drop, `hud::draw_mark`); the rest draw their cells.
    let picture = |label: Msg| match label {
        Msg::VitalHunger => crate::ui::hud::PICTURE_FOOD,
        Msg::VitalThirst => crate::ui::hud::PICTURE_WATER,
        Msg::VitalHealth => crate::ui::hud::PICTURE_HEALTH,
        Msg::VitalStamina => crate::ui::hud::PICTURE_STAMINA,
        Msg::VitalTiredness => crate::ui::hud::PICTURE_REST,
        Msg::VitalWarmth => crate::ui::hud::PICTURE_WARMTH,
        _ => None,
    };
    let rows: [Row; 10] = [
        // **Health is a state and a heart, not a bar**: "убери здоровье как
        // полоску". The mannequin beside this list is where it hurts; this
        // row is how the body is as a whole, in a word (`words::health`),
        // and the HUD no longer has a strip of it to repeat.
        (Msg::VitalHealth, say(words::health(vitals.health), percent(vitals.health)), good_high(vitals.health), None, Some((crate::ui::hud::ICON_HEALTH, crate::ui::hud::HEALTH_FILL))),
        (Msg::VitalHunger, say(words::hunger(vitals.nourishment), percent(vitals.nourishment)), good_high(vitals.nourishment), Some(vitals.nourishment), Some((crate::ui::hud::ICON_FOOD, crate::ui::hud::FED_FILL))),
        (Msg::VitalThirst, say(words::thirst(body.hydration), percent(body.hydration)), good_high(body.hydration), Some(body.hydration), Some((crate::ui::hud::ICON_WATER, crate::ui::hud::WATER_FILL))),
        (Msg::VitalStamina, say(words::breath(vitals.stamina), percent(vitals.stamina)), good_high(vitals.stamina), Some(vitals.stamina), Some((crate::ui::hud::ICON_STAMINA, crate::ui::hud::STAMINA_FILL))),
        (Msg::VitalTiredness, say(words::tiredness(body.fatigue), percent(body.fatigue)), good_low(body.fatigue), Some(body.fatigue), Some((crate::ui::hud::ICON_REST, crate::ui::hud::WEARY_FILL))),
        (Msg::VitalWarmth, say(words::warmth(body.comfort, body.temperature_c), format!("{:.0}°C", body.temperature_c)), warmth_colour, None, Some((crate::ui::hud::ICON_WARMTH, warmth_colour))),
        (Msg::VitalWetness, say(words::wetness(body.wetness), percent(body.wetness)), good_low(body.wetness), Some(body.wetness), None),
        (Msg::VitalDirt, say(words::dirt(body.grime), percent(body.grime)), good_low(body.grime), Some(body.grime), None),
        // Out of four, which is how many groups there are -- the rule
        // that reads this (`food::diet_regen_factor`) reads the count
        // and nothing else. A bare "3" would be a number with no scale.
        (Msg::VitalDiet, say(words::diet(body.diet_groups), format!("{}/4", body.diet_groups.min(4))), good_high(groups), Some(groups), None),
        (
            Msg::VitalRecovery,
            say(words::recovery(body.recovery), format!("x{:.2}", body.recovery)),
            if body.recovery < 0.85 {
                widgets::ink::danger()
            } else if body.recovery < 1.0 {
                widgets::ink::accent()
            } else {
                widgets::ink::good()
            },
            // No bar: it is a multiplier around one rather than a
            // fraction of anything, and a bar under it would have to
            // invent a maximum to be a fraction of.
            None,
            None,
        ),
    ];

    // A row of this page is a word and a number a player reads, so it is
    // written at the size everything read as language is written at. It
    // was 0.82 -- a size nothing else in the game used -- which put the
    // readings a notch under the summary line on the page next door and
    // a notch over the caption above them.
    let scale = widgets::size::body();
    let line = widgets::cell_height(scale);
    // **The label column is measured, not remembered.** See
    // `VITAL_LABEL_MIN`: the fixed 0.50 was measured against Polish once
    // and then the size changed under it, and nothing says when a
    // written-down measurement has gone stale except a picture nobody
    // took.
    let label_width = rows
        .iter()
        .map(|(label, ..)| widgets::measure(language.text(*label), scale))
        .fold(VITAL_LABEL_MIN, f32::max)
        .min(VITAL_LABEL_MAX)
        + widgets::measure("m", scale);
    // **The step is measured, not written down.** Ten rows of a fixed
    // 0.072 put the last one through the bottom of the panel, and the
    // only thing that would have caught that is somebody looking at the
    // picture. The rows share whatever room there is between the first
    // baseline and the panel's floor, and `VITAL_ROW` is a ceiling so
    // they do not sprawl when there is room to spare.
    let floor = panel.y0 + FOOTER_MARGIN + line;
    let step = ((top - floor) / (rows.len() - 1) as f32).min(VITAL_ROW);
    let words_left = left + VITAL_MARK + VITAL_MARK_GAP;
    for (index, (label, reading, colour, fraction, meter)) in rows.iter().enumerate() {
        let baseline = top - index as f32 * step;
        // Centred on the cap height rather than the cell, for the
        // reason `hud::readout` centres its figures that way: two of
        // the nine rows of a glyph are descender space that none of
        // these words uses, and counting them sits the mark visibly
        // low beside its own label.
        let middle = baseline - widgets::PIXEL * scale * crate::engine::font::CAP_HEIGHT as f32 / 2.0;
        if let Some((icon, ink)) = *meter {
            crate::ui::hud::draw_mark(
                p,
                icon,
                picture(*label),
                (left + VITAL_MARK / 2.0, middle),
                VITAL_MARK,
                ink,
            );
        }
        // Elided rather than allowed to run into the bar, in the one
        // case the ceiling bites: `fit` is what every other list on
        // these screens does with a name too long for its column.
        p.text(
            &widgets::fit(language.text(*label), scale, label_width - widgets::measure("m", scale)),
            words_left,
            baseline,
            scale,
            widgets::ink::faded(),
        );
        let bar_left = words_left + label_width;
        // **Warmth is the HUD's thermometer**, in the bar's place: the
        // bulb at the bar's left end and the tube along it, the mercury
        // run up to the body's temperature and coloured by it, and the
        // comfortable band notched on the glass (`hud::thermometer`). It
        // had no bar at all -- a temperature is not a fraction of
        // anything -- and the thermometer is the picture of a temperature
        // that needs no maximum, with the exact degrees beside it.
        if *label == Msg::VitalWarmth {
            let centre = baseline - line + line / 2.0;
            let bulb = VITAL_MARK;
            let cell = bulb / 9.0;
            crate::ui::hud::thermometer(
                p,
                (bar_left + bulb / 2.0, centre),
                bulb,
                (bar_left + bulb, bar_left + VITAL_BAR - 2.0 * cell),
                body.temperature_c,
                body.comfort,
            );
        }
        if let Some(fraction) = *fraction {
            let floor = baseline - line + (line - VITAL_BAR_HEIGHT) / 2.0;
            let track = Rect::new(bar_left, floor, bar_left + VITAL_BAR, floor + VITAL_BAR_HEIGHT);
            p.well(track, p.theme().dark);
            let filled = fraction.clamp(0.0, 1.0);
            if filled > 0.0 {
                p.quad(
                    Rect::new(track.x0, track.y0, track.x0 + track.width() * filled, track.y1),
                    // The meter's own hue where there is one, and the
                    // good/bad ramp for the four that are not on the
                    // HUD -- those have nothing to be consistent with,
                    // and a grey bar beside a pink number would read as
                    // a bar that had stopped working.
                    meter.map_or(*colour, |(_, ink)| ink),
                );
            }
        }
        p.text(reading, bar_left + VITAL_BAR + 0.020, baseline, scale, *colour);
    }

    // ---- what is wrong, in the column the recipes use ----
    //
    // Beside the readings rather than under them, because the readings
    // are a fixed ten rows and the wounds are anything from none to a
    // dozen: stacked, a bad day would push the page off the bottom of
    // the panel, and there is a whole column standing empty on this
    // page.
    // **Where the readings end, not where the recipe column starts.**
    // It was `recipe_left()`, which is right for the two slot pages and
    // wrong here: this page draws no recipes, so a wound line hung off
    // that edge had a quarter of the panel to live in and ran off the
    // right-hand side of the screen -- text lying on the world, which is
    // the exact failure `nothing_is_drawn_outside_the_panel` exists for.
    // Here the whole right half is empty and these are the longest
    // sentences on the screen, so they get all of it.
    // The gap is a reading's width plus air: the numbers are
    // right-aligned by nothing, so "100%" is the widest of them and
    // the wounds have to start clear of it.
    //
    // In words the widest reading is the widest word this language has for
    // any of them, measured once over all of them so the wounds do not
    // jump sideways as a state changes.
    let reading_width = if vitals.detailed {
        widgets::measure("100%", scale)
    } else {
        crate::ui::words::VITAL_WORDS
            .iter()
            .map(|&word| widgets::measure(language.text(word), scale))
            .fold(0.0, f32::max)
    };
    let wounds_left = words_left + label_width + VITAL_BAR + 0.020 + reading_width + 0.06;
    let room = (panel.x1 - PANEL_PAD - wounds_left).max(0.0);
    p.text(
        language.text(Msg::VitalInjuries),
        wounds_left,
        top,
        widgets::size::caption(),
        widgets::ink::faded(),
    );

    // **Every line the same size, wrapped, and down to the panel's own
    // floor.** Three separate mistakes lived in these fifteen lines and
    // they were all the player's complaint:
    //
    // * each line was `fitted_scale`d on its own, so a page of wounds
    //   was a page in four sizes -- `ТОРС` at full size over a sentence
    //   shrunk to two thirds of it, which is the "то слишком крупный,
    //   то наоборот" exactly;
    // * the size it started from, 0.74, was nothing else's;
    // * the floor was `panel.y0 + FOOTER_HEIGHT`, and `FOOTER_HEIGHT` is
    //   room for the summary line that *the other two pages* draw. This
    //   page draws no summary, so it was throwing away a seventh of the
    //   panel and the shelter lines under the wounds -- which are the
    //   whole reason a player opens this page in the cold -- fell off
    //   the bottom of a panel with room to spare. Found by looking at a
    //   PNG, which is the third time that sentence has been written in
    //   this file.
    //
    // Wrapping rather than shrinking, because a sentence at half size
    // beside a word at full size is not a smaller line, it is a
    // different voice.
    let note = widgets::size::note();
    let step = widgets::cell_height(note) + 0.010;
    let floor = panel.y0 + FOOTER_MARGIN;
    let columns = ((room / widgets::measure("m", note)) as usize).max(8);
    let mut y = top - widgets::cell_height(widgets::size::caption()) - 0.020;
    let say = |p: &mut Painter, y: &mut f32, text: &str, colour: [f32; 4]| {
        for line in widgets::wrap(text, columns) {
            // Stops at the panel's floor rather than running through it.
            // A body can carry more wounds than there is room to list,
            // and what is listed first is the worst -- `mannequin::lines`
            // sorts by danger, so the ones that fall off the end are the
            // ones that matter least.
            if *y - widgets::cell_height(note) < floor {
                return;
            }
            p.text(&line, wounds_left, *y, note, colour);
            *y -= step;
        }
    };
    let mut said_anything = false;
    for part in primitive_shared::injury::Part::ALL {
        if injuries.part(part).is_whole() {
            continue;
        }
        for (text, colour) in crate::ui::mannequin::lines(part, injuries, language) {
            say(p, &mut y, &text, colour);
            said_anything = true;
        }
        y -= 0.008;
    }
    if !said_anything {
        say(p, &mut y, language.text(Msg::NoWounds), widgets::ink::good());
    }

    // ---- the place, under the wounds ----
    //
    // Under them and not above, because a wound is the more urgent line
    // and the list sorts by danger; wrapped to the same column, stopping
    // at the same floor, for the same reasons.
    y -= 0.024;
    for (text, colour) in shelter_lines(body, language) {
        say(p, &mut y, &text, colour);
    }
}

/// What the health page says about the place the player is in: the air
/// their skin is drifting towards, and each thing about the room that is
/// costing or earning them warmth.
///
/// **The causes, in words, and never a score.** The comfort note above
/// says why a hidden number stays hidden; the same goes for a room. What a
/// player can act on is "the wind comes in at the door" and "the smoke
/// hole lets heat out" -- each names the thing to change -- and the air's
/// temperature is there so the change can be seen to work. The walls are
/// named only at the ends -- warm or thin -- because a middling wall is
/// not a decision anybody has to make again.
pub(crate) fn shelter_lines(body: &crate::ui::hud::BodyGauges, language: Language) -> Vec<(String, [f32; 4])> {
    let shelter = &body.shelter;
    let mut lines = Vec::new();
    if shelter.air_c.is_finite() {
        let colour = match primitive_shared::body::Comfort::of(shelter.air_c) {
            primitive_shared::body::Comfort::Comfortable => widgets::ink::good(),
            primitive_shared::body::Comfort::Freezing | primitive_shared::body::Comfort::Scorching => widgets::ink::danger(),
            _ => widgets::ink::accent(),
        };
        lines.push((format!("{} {:.0}°C", language.text(Msg::ShelterAir), shelter.air_c), colour));
    }
    // A fifth: the fog is already grey at it, and the breath goes at half
    // (`wildfire::SMOKE_CHOKES`), which is too late to be the first thing
    // the page says.
    if body.smoke >= 0.2 {
        let colour = if body.smoke >= primitive_shared::wildfire::SMOKE_CHOKES {
            widgets::ink::danger()
        } else {
            widgets::ink::accent()
        };
        lines.push((language.text(Msg::ShelterSmoky).to_string(), colour));
    }
    if shelter.indoors && shelter.draught >= 0.25 {
        lines.push((language.text(Msg::ShelterDraughty).to_string(), widgets::ink::accent()));
    }
    if shelter.roof_open {
        lines.push((language.text(Msg::ShelterHoleTakesHeat).to_string(), widgets::ink::faded()));
    }
    if shelter.indoors {
        if shelter.keeps_out >= 0.85 {
            lines.push((language.text(Msg::ShelterWallsWarm).to_string(), widgets::ink::good()));
        } else if shelter.keeps_out <= 0.6 {
            lines.push((language.text(Msg::ShelterWallsThin).to_string(), widgets::ink::accent()));
        }
    }
    lines
}

/// The row of tabs: the pack's four pages, each a mark and its word, the
/// one showing in the amber; and at the right end the book's two pages.
fn tab_row_draw(p: &mut Painter, layers: &FaceLayers, screen: &InventoryScreen, backpack_on: bool, carries_map: bool, language: Language) {
    let (showing, cursor, no_book) = (screen.tab, screen.cursor, screen.no_book);
    let hovered = |rect: Rect| cursor.is_some_and(|(x, y)| rect.contains(x, y));
    for (index, tab) in tabs().iter().copied().enumerate() {
        let rect = tab_rect(index);
        let enabled = tab != Tab::Backpack || backpack_on;
        p.tab(rect, "", tab == showing, hovered(rect), enabled);
        let (icon, words_x) = tab_contents(rect);
        let tint = if enabled { [1.0; 4] } else { GHOST };
        if !tab_mark(tab).is_some_and(|mark| p.mark_tinted(icon, mark, tint)) {
            textured(p, icon, icon_layer(layers, tab_icon(tab)), tint);
        }
        if rail() == Rail::Worded {
            let ink = if tab == showing {
                widgets::ink::accent()
            } else if enabled {
                widgets::ink::text()
            } else {
                widgets::ink::faded()
            };
            let (word, scale) = widgets::fit_line(language.text(tab.label()), widgets::size::note(), rect.x1 - words_x - TAB_PAD * 0.5);
            let nudge = phone_nudge();
            p.label_left(Rect::new(words_x, rect.y0 - nudge, rect.x1, rect.y1 - nudge), &word, 0.0, scale, ink);
        }
    }
    // On a phone, under the making page's list and on no other page -- the
    // click's own rule (`InventoryScreen::click`).
    let journal_here = !phone() || showing == Tab::Make;
    for page in JOURNAL_PAGES.into_iter().filter(|&page| journal_here && !(no_book && page == crate::ui::journal::Tab::Recipes)) {
        if let Some(rect) = journal_button_rect(page, carries_map) {
            // Drawn as tabs of the same row, in the same small print:
            // as buttons they wrote their words at the button size, and on
            // a phone MAP and RECIPES stood in letters twice the height of
            // the four tabs beside them.
            p.tab(rect, "", false, hovered(rect), true);
            let (word, scale) = widgets::fit_line(language.text(journal_button_label(page)), widgets::size::note(), rect.width() - TAB_PAD * 2.0);
            p.label_in(Rect::new(rect.x0, rect.y0 - phone_nudge(), rect.x1, rect.y1 - phone_nudge()), &word, scale, widgets::ink::text());
        }
    }
}

/// Why a slot's border is lit, if it is.
///
/// A slot can only be one of these at a time, which is the point of the
/// enum: two reasons at once would need an order of precedence, and the
/// player would have to know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotEdge {
    Plain,
    /// Under the pointer.
    Hovered,
    /// Where the stack in hand came from.
    Source,
    /// Holds something the hovered recipe would spend.
    Ingredient,
    /// Nothing in hand may go in it.
    ///
    /// **A state the pack had no way to draw**, and the one the body
    /// page needed most: a boot square with a hat in hand looked exactly
    /// like an empty boot square, so the only way to find out a garment
    /// would not go somewhere was to try it and watch the stack come
    /// back. Decided from `equipment::slot_of` where the four squares
    /// are drawn, so the hatching and the refusal are the one rule.
    Barred,
}

/// Draws one slot: the recess, its border, its icon and its count.
///
/// Shared with the chest screen, which is a grid of exactly these -- and
/// sharing the *drawing* rather than the numbers is what keeps the two
/// looking like one game after either of them is next tweaked.
/// A square nothing in hand may go into: washed rather than ringed. A
/// dimmed cell in a wall of cells reads as an empty one, which is the
/// opposite of what it has to say.
const HIGHLIGHT_BARRED: [f32; 4] = [0.30, 0.26, 0.24, 0.55];

/// The rings that mark a square (`Painter::cell_ring`): the one the
/// pointer is over in the cream of the writing, the one a stack was
/// picked up from in the accent, and one holding an ingredient of the
/// recipe under the cursor in the grey-beige of a quiet line -- one warm
/// colour on the screen, and it means "this one".
const HIGHLIGHT_HOVER_GLOW: [f32; 4] = [0.8469, 0.7913, 0.6724, 1.0];
const HIGHLIGHT_SOURCE_RING: [f32; 4] = crate::ui::widgets::ACCENT;
const HIGHLIGHT_INGREDIENT_RING: [f32; 4] = [0.5520, 0.5029, 0.4233, 1.0];

/// Where the number in the corner of a slot is written from: the pen's
/// starting point for the *bright* copy, with the dark one offset from
/// it.
///
/// **One function, because the test and the drawing have to agree.** The
/// rule the count has to keep is that everything it puts on the screen
/// -- both copies -- lies inside [`widgets::cell_inner`], the floor the
/// cell's picture leaves. That was a margin written out here and a
/// different margin written out in the test, and the two drifted: the
/// test was measuring against the old flat bevel and passing while the
/// player was looking at a digit on the lip.
///
/// The pad carries the shadow's own offset, at both ends, because the
/// shadow is drawn down and to the right: a number placed flush against
/// the floor of the well puts its *shadow* through the lip, which is
/// what the clipped-looking digits along the bottom of every slot were.
fn count_origin(cell: Rect, label: &str) -> (f32, f32) {
    let inner = widgets::cell_inner(cell);
    let scale = widgets::size::count();
    let pad = COUNT_SHADOW + widgets::PIXEL * scale;
    (
        (inner.x1 - pad - widgets::ink_width(label, scale)).max(inner.x0),
        (inner.y0 + pad + widgets::cell_height(scale)).min(inner.y1),
    )
}

/// One bevel in from a cell: where a wash goes, so it does not paint
/// over the well's own edge.
///
/// **The flat bevel's depth, and only for the flat bevel's washes.**
/// Anything drawn over a cell's *picture* asks [`widgets::cell_inner`]
/// instead, which is deeper: these four washes are what a cell is
/// highlighted with where there is no skin, so they are the one thing
/// still measured against the shape they were drawn for.
fn inset(cell: Rect) -> Rect {
    Rect::new(
        cell.x0 + widgets::BEVEL,
        cell.y0 + widgets::BEVEL,
        cell.x1 - widgets::BEVEL,
        cell.y1 - widgets::BEVEL,
    )
}

/// The wear bar's empty half, and the three states of its full half.
const WEAR_BACK: [f32; 4] = [0.06, 0.06, 0.08, 0.9];
const WEAR_GOOD: [f32; 4] = [0.42, 0.78, 0.38, 1.0];
const WEAR_HALF: [f32; 4] = [0.86, 0.72, 0.24, 1.0];
const WEAR_LOW: [f32; 4] = [0.86, 0.32, 0.24, 1.0];

/// The corner a judged piece carries in the grid: rust for *poor*, gold
/// for *fine*, nothing for the two bands between.
///
/// **Only the ends are marked.** The words are four (`quality::Band`) and
/// the tooltip has all of them, but a mark on every made thing is the
/// wear bar under every fresh axe again -- a pack full of corners saying
/// "plain". What a player scanning a chest wants is the one to eat first
/// and the one to keep, and those are the two ends. Rejected: a tint
/// over the whole icon (it fights `icon_tint`, which already colours
/// garments and wood kinds) and a letter (it needs the font at a size
/// the count plate already owns, and would be four languages of it).
///
/// Drawn in the top-right corner, which is the one no other mark uses:
/// the jug's contents are top-left, the wear bar along the bottom, the
/// count bottom-right. **Drawing only**: the cell is the same rectangle
/// whatever is in it, so hit-testing cannot move.
const QUALITY_POOR: [f32; 4] = [0.72, 0.30, 0.18, 1.0];
const QUALITY_FINE: [f32; 4] = [0.98, 0.80, 0.26, 1.0];

/// The corner's colour for this band, or `None` for no corner.
pub(crate) fn quality_corner(band: Option<primitive_shared::quality::Band>) -> Option<[f32; 4]> {
    use primitive_shared::quality::Band;
    match band? {
        Band::Poor => Some(QUALITY_POOR),
        Band::Fine => Some(QUALITY_FINE),
        Band::Plain | Band::Good => None,
    }
}

/// The corner a dulled tool carries in the grid: slate for *dull*, the
/// wear bar's red for *blunt*, nothing for sharp or merely dulled.
///
/// **The last two steps of four, and not the first.** A tool is *dulled* a
/// few dozen swings after every hone (`tools::edge_swings`), so a mark at
/// the first step would sit on nearly every tool in the pack and say
/// nothing -- the wear bar's lesson again (see `QUALITY_FINE`). What a player
/// scanning the hotbar wants is "this one needs the stone": a pick at two
/// thirds of its speed, and a knife that is tearing hides.
///
/// **Top-left, the jug's corner**, and they never meet: a jug takes no edge
/// and a tool holds no contents. Read off the id alone, because that is where
/// the edge is kept (`tools`, "why the edge is in the id"), so every caller
/// that draws a slot draws it without a new argument.
const EDGE_DULL: [f32; 4] = [0.55, 0.62, 0.70, 1.0];

pub(crate) fn edge_corner(block: primitive_shared::types::BlockId) -> Option<[f32; 4]> {
    match primitive_shared::tools::blunt_step(block) {
        2 => Some(EDGE_DULL),
        3 => Some(WEAR_LOW),
        _ => None,
    }
}

/// The mark a wet stack carries in the grid: a drop of the river's blue, in
/// the bottom-left corner -- the one `Corner` keeps for it -- over the
/// darkened icon (`hotbar::icon_tint`).
const WET_DROP: [f32; 4] = [0.30, 0.55, 0.95, 1.0];

pub(crate) fn wet_corner(block: primitive_shared::types::BlockId) -> Option<[f32; 4]> {
    primitive_shared::wet::is_wet(block).then_some(WET_DROP)

}

/// The corners of a slot, and whose each one is.
///
/// **One table, because four marks were placed by four hands.** The jug's
/// contents took the top left, the edge mark took it too (they never
/// meet: a jug takes no edge), quality took the top right, the wear bar
/// the bottom and the count the bottom right. That left exactly one
/// corner, and the next mark -- wetness, which is being added beside this
/// -- would have had to find it by reading every other mark's comment.
/// It is written down here instead: **the bottom left is wetness's**, and
/// the wear bar starts to the right of it so the two cannot overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Corner {
    /// The edge of a dulled tool, or a jug's contents.
    TopLeft,
    /// How well a piece was made.
    TopRight,
    /// Wetness (`wet_corner`). Nothing else may draw here.
    BottomLeft,
}

/// How big a corner mark is, as a fraction of the slot's side.
const MARK: f32 = 0.16;
/// The dark rim round it, so a gold mark shows on straw.
const MARK_RIM: f32 = 0.03;

/// Where a corner mark goes in `cell`, rim included.
pub(crate) fn corner_rect(cell: Rect, corner: Corner) -> Rect {
    let side = cell.width();
    let reach = side * (MARK + MARK_RIM);
    let (x0, x1, y0, y1) = (cell.x0 + widgets::BEVEL, cell.x1 - widgets::BEVEL, cell.y0 + widgets::BEVEL, cell.y1 - widgets::BEVEL);
    match corner {
        Corner::TopLeft => Rect::new(x0, y1 - reach, x0 + reach, y1),
        Corner::TopRight => Rect::new(x1 - reach, y1 - reach, x1, y1),
        Corner::BottomLeft => Rect::new(x0, y0, x0 + reach, y0 + reach),
    }
}

/// A square mark in a corner, on its dark rim.
pub(crate) fn corner_mark(p: &mut Painter, cell: Rect, corner: Corner, colour: [f32; 4]) {
    let rim = corner_rect(cell, corner);
    let inset = cell.width() * MARK_RIM;
    p.quad(rim, WEAR_BACK);
    let mark = match corner {
        Corner::TopLeft => Rect::new(rim.x0, rim.y0 + inset, rim.x1 - inset, rim.y1),
        Corner::TopRight => Rect::new(rim.x0 + inset, rim.y0 + inset, rim.x1, rim.y1),
        Corner::BottomLeft => Rect::new(rim.x0, rim.y0, rim.x1 - inset, rim.y1 - inset),
    };
    p.quad(mark, colour);
}

/// The edge mark: the corner **chipped** rather than filled -- a stair of
/// three steps from the corner inwards, the pixel-art shape of a nick in a
/// blade.
///
/// **A shape, because the colours could not carry it alone.** Blunt is the
/// wear bar's red and poor work is rust, and on the pack's grid the two
/// were a red square top-left and a red square top-right: which one a
/// slot had was a question about position that a player scanning a chest
/// does not ask. A filled square now always means *how it was made*, and a
/// chipped corner always means *the edge*.
fn edge_mark(p: &mut Painter, cell: Rect, colour: [f32; 4]) {
    let rim = corner_rect(cell, Corner::TopLeft);
    let step = cell.width() * MARK / 3.0;
    p.quad(rim, WEAR_BACK);
    for row in 0..3 {
        let top = rim.y1 - step * row as f32;
        let width = step * (3 - row) as f32;
        p.quad(Rect::new(rim.x0, top - step, rim.x0 + width, top), colour);
    }
}

/// Every mark a slot can carry beyond its icon and its count: how well it
/// was made, whether its edge is going, and how worn it is.
///
/// **Shared with the hotbar**, which drew none of them: the dull mark's
/// whole reason (`EDGE_DULL`) is a player scanning the belt for the tool
/// that needs the stone, and the belt during play is the one place that
/// scan happens. The pack showed it and the bar did not.
pub(crate) fn slot_marks(
    p: &mut Painter,
    cell: Rect,
    block: primitive_shared::types::BlockId,
    wear: Option<f32>,
    quality: Option<primitive_shared::quality::Band>,
) {
    if let Some(colour) = quality_corner(quality) {
        corner_mark(p, cell, Corner::TopRight, colour);
    }
    if let Some(colour) = edge_corner(block) {
        edge_mark(p, cell, colour);
    }
    if let Some(colour) = wet_corner(block) {
        corner_mark(p, cell, Corner::BottomLeft, colour);
    }
    // The wear bar, under the icon of anything that wears out.
    //
    // Only for a tool that has actually been used: a bar under every
    // fresh axe is a row of full bars saying nothing, and the thing a
    // player wants to see at a glance is *which* of their tools is about
    // to go. See `inventory::Stack::condition`.
    //
    // **It starts right of the bottom-left corner**, which is wetness's
    // (see `Corner`): at the old `0.12` of a side the two would have been
    // drawn over each other on a wet, worn axe.
    if let Some(condition) = wear.filter(|&c| c < 1.0) {
        let side = cell.width();
        let bar = Rect::new(
            corner_rect(cell, Corner::BottomLeft).x1 + side * 0.03,
            cell.y0 + side * 0.10,
            cell.x1 - side * 0.12,
            cell.y0 + side * 0.16,
        );
        p.quad(bar, WEAR_BACK);
        // Green through amber to red: the colour is the warning, and
        // it has to be readable without reading the length.
        let colour = if condition > 0.5 {
            WEAR_GOOD
        } else if condition > 0.2 {
            WEAR_HALF
        } else {
            WEAR_LOW
        };
        p.quad(Rect::new(bar.x0, bar.y0, bar.x0 + bar.width() * condition.max(0.0), bar.y1), colour);
    }
}

/// The same, for a slot that might hold a worn tool.
///
/// `wear` is how much of it is left, 0..1 -- `None` for a caller that
/// has no stack to ask (a recipe row draws an ingredient, not a thing
/// anybody owns).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_slot_worn(
    p: &mut Painter,
    cell: Rect,
    layers: &FaceLayers,
    block: Option<primitive_shared::types::BlockId>,
    count: u32,
    edge: SlotEdge,
    wear: Option<f32>,
) {
    draw_slot_full(p, cell, layers, block, count, edge, wear, None, None)
}

/// The same again, from the stack itself.
///
/// **The only form that can draw what is inside a jug**, and therefore
/// the one every caller that actually has a `Stack` should use. The
/// contents live in the stack's `damage` (see
/// `inventory::jug_contents`), so a caller that has taken the block and
/// the count apart has already thrown them away -- which is exactly how
/// a jug of grain used to be drawn as an empty jug.
pub(crate) fn draw_slot_stack(
    p: &mut Painter,
    cell: Rect,
    layers: &FaceLayers,
    stack: Option<primitive_shared::inventory::Stack>,
    edge: SlotEdge,
) {
    draw_slot_full(
        p,
        cell,
        layers,
        stack.map(|s| s.block),
        stack.map_or(0, |s| s.count),
        edge,
        stack.map(|s| s.condition()),
        // Sealed or not (`seal::goods_inside`): what is under the wax is
        // still what the player put there, and the corner says so.
        stack
            .as_ref()
            .and_then(primitive_shared::seal::goods_inside),
        stack.and_then(|s| s.quality().band()),
    );
}

/// `contents` is what a jug is carrying, drawn instead of the slot's own
/// count -- see the corner mark below.
#[allow(clippy::too_many_arguments)] // a slot has a lot on it
fn draw_slot_full(
    p: &mut Painter,
    cell: Rect,
    layers: &FaceLayers,
    block: Option<primitive_shared::types::BlockId>,
    count: u32,
    edge: SlotEdge,
    wear: Option<f32>,
    contents: Option<(primitive_shared::types::BlockId, u32)>,
    quality: Option<primitive_shared::quality::Band>,
) {
    // **A slot is a cell cut into the panel**, and it is one picture
    // now: a seam, a lip, a floor with a vignette in it. See
    // `Painter::cell`, and the skin block at the top of `widgets`.
    p.cell(cell, p.theme().well);

    // What the pointer is over, and what has been picked up, are drawn
    // *inside* the cell rather than as an outline around it: a second
    // frame round a bevelled hole reads as a third edge, and the eye
    // stops being able to tell which line is the slot.
    //
    // The skin draws each of these as an overlay with its own alpha --
    // a glow under the pointer, a ring of amber thread on the square
    // the stack came from -- and where there is no skin they are the
    // flat washes they have always been. Same rectangle either way.
    match edge {
        // Rings inside the cell, not washes over it: a ring says "this
        // one" round the edge and leaves the thing and its count alone
        // (`Painter::cell_ring`). A barred square is the one that is
        // washed, because what it says is "not here", over the whole of it.
        SlotEdge::Source => p.cell_ring(cell, HIGHLIGHT_SOURCE_RING),
        SlotEdge::Hovered => p.cell_ring(cell, HIGHLIGHT_HOVER_GLOW),
        SlotEdge::Ingredient => p.cell_ring(cell, HIGHLIGHT_INGREDIENT_RING),
        SlotEdge::Barred => p.quad(inset(cell), HIGHLIGHT_BARRED),
        SlotEdge::Plain => {}
    }

    let Some(block) = block else {
        return;
    };
    item_icon(p, cell, layers, block, crate::ui::hotbar::icon_tint(block, [1.0, 1.0, 1.0, 1.0]));

    slot_marks(p, cell, block, wear, quality);

    // The count sits on its own dark plate in the corner. Over a sand or
    // snow icon a plain white number is invisible, and a drop shadow
    // alone is not enough at this size.
    // **A count of one on a tool is noise.** A slot that can only ever
    // hold one thing does not need a number saying so, and thirteen of
    // them across a pack full of tools is thirteen numbers that never
    // change. See `types::stack_limit`.
    //
    // **A full jug is the one slot that has a number worth printing
    // anyway**, and it is not the slot's count -- a jug stacks to one,
    // so its own count is the "1" this rule exists to suppress. What is
    // printed is how many units are *in* it, over a thumbnail of what
    // they are, so a row of four jugs reads as sand, grain, ash, seed
    // rather than as four identical pots. The mark costs no texture
    // layer: it is the contents' own icon, already in the array
    // (`icon_layer`), drawn small.
    let (count, full) = match contents {
        Some((inside, units)) => {
            let size = CELL * 0.34;
            let pad = CELL * 0.07;
            textured(
                p,
                Rect::new(
                    cell.x0 + pad,
                    cell.y1 - pad - size,
                    cell.x0 + pad + size,
                    cell.y1 - pad,
                ),
                icon_layer(layers, inside),
                crate::ui::hotbar::icon_tint(inside, [1.0, 1.0, 1.0, 1.0]),
            );
            (units, units >= primitive_shared::inventory::JUG_UNITS)
        }
        None => {
            if primitive_shared::types::stack_limit(block) == 1 {
                return;
            }
            (count, count >= primitive_shared::types::stack_limit(block))
        }
    };
    // **The number lives inside the well.** It used to be placed from
    // the cell's own edge with a fixed margin, which is fine for one
    // digit and wrong for three: "128" started outside its slot on the
    // left and sat on the bevel at the bottom. Measured, then clamped
    // into the cell's inner area.
    //
    // **And it is one size now, whatever the number.** It used to fall
    // back to four fifths of itself when three digits did not fit,
    // which is how a pack came to show `128` visibly smaller than the
    // `12` in the square beside it -- the player's "то слишком крупный,
    // то наоборот", in one screenshot. `size::count()` is chosen so three
    // digits fit and no fallback is needed; the test that holds it there
    // is `a_three_digit_count_fits_a_slot_without_being_shrunk`.
    let label = count.to_string();
    // **`widgets::cell_inner`, not `inset`, and that one word is the
    // whole of the "text climbing onto the strips" report.** A cell has
    // been a *picture* since the skin arrived, and the lip in that
    // picture is four of its thirty-two texels -- half again as deep as
    // the flat `BEVEL` a cell used to have and this line used to inset
    // by. So every count in the game was drawn three thousandths of a
    // screen too far right and one too far down: the last digit sat on
    // the raised edge of its own slot, and on a phone, where the icon
    // fills more of the square, it read as a number spilling out of it.
    // `nothing_written_on_the_pack_sits_on_the_edge_of_a_slot` is what
    // now says so.
    let scale = widgets::size::count();
    let (x, y) = count_origin(cell, &label);
    // **A shadow rather than a plate.** The count used to sit on a dark
    // rectangle, which is a second thing in the slot; what every
    // interface of this kind does instead is draw the number twice, once
    // dark and offset a pixel, once bright on top. It is legible over a
    // pale sand icon and a black coal one alike, and it adds nothing to
    // the slot but the number.
    let colour = if full { COUNT_FULL } else { COUNT_TEXT };
    p.text(&label, x + COUNT_SHADOW, y - COUNT_SHADOW, scale, COUNT_DARK);
    p.text(&label, x, y, scale, colour);
}

/// Draws the picked-up stack under the cursor.
pub(crate) fn held_stack(
    p: &mut Painter,
    layers: &FaceLayers,
    inventory: &Inventory,
    slot: usize,
    cursor: (f32, f32),
) {
    let Some(block) = inventory.block_in(slot) else {
        return;
    };
    let size = CELL * 0.66;
    let rect = Rect::new(
        cursor.0 - size / 2.0,
        cursor.1 - size / 2.0,
        cursor.0 + size / 2.0,
        cursor.1 + size / 2.0,
    );
    // Slightly transparent, so it reads as carried rather than as one
    // more thing lying on the screen.
    item_picture(p, rect, layers, block, crate::ui::hotbar::icon_tint(block, [1.0, 1.0, 1.0, 0.85]));
    let label = inventory.count_in(slot).to_string();
    // The same size a count is in a slot: the thing under the cursor is
    // a stack, drawn as a stack, and a number that changed size when it
    // was picked up would be the screen saying it had become something
    // else.
    let scale = widgets::size::count();
    p.text(
        &label,
        rect.x1 - widgets::ink_width(&label, scale),
        rect.y0 + widgets::cell_height(scale),
        scale,
        COUNT_TEXT,
    );
}

// ---- tooltip ----

/// The note beside the pointer, in the one place it is defined.
///
/// **These were six colours, a size and forty lines of arithmetic here**,
/// and the chest and the hearth reached into this file by name to get
/// them. A tooltip is not a thing the pack owns: it is a note beside a
/// pointer, and any screen may want one. Both halves moved to
/// `widgets` -- see `Painter::note` -- and these are the names this file
/// already used, kept so the screen reads as it did.
use crate::ui::widgets::ink::{
    danger as tooltip_bad, faded as tooltip_dim, good as tooltip_good, text as tooltip_ink,
};

/// The band a note may be drawn in: the panel, less the furniture at the
/// top of it.
///
/// **Not `panel_rect`**, which is what every note on this screen used to
/// be held to. That rectangle includes the title and the tabs, so a note
/// taken from the top of the recipe grid rode up over the tabs and hid
/// one of the four controls a player uses on every visit. The content
/// band is the room a note is allowed, and it is the room it needs:
/// everything a note can be about is in it. It starts right of the rail
/// now, for the same reason it stops under the title -- a note about the
/// figure's arm pushed left would otherwise be drawn over `ТЕЛО`.
fn note_bounds() -> Rect {
    let panel = panel_rect();
    Rect::new(content_left(), panel.y0, panel.x1 - PANEL_PAD, content_top())
}

/// One line of text in a box, beside the pointer and inside `bounds`.
///
/// The tooltip's box, without the part that decides what to say -- so
/// the chest and the hearth can have one without a second copy of the
/// arithmetic that keeps it on screen.
pub(crate) fn hover_note(p: &mut Painter, cursor: (f32, f32), text: &str, bounds: Rect) {
    p.note(cursor, &[(text.to_string(), tooltip_ink())], bounds);
}

#[allow(clippy::too_many_arguments)] // it is a note about everything on the screen
fn tooltip(
    p: &mut Painter,
    tab: Tab,
    inventory: &Inventory,
    injuries: &Injuries,
    cursor: (f32, f32),
    scroll: usize,
    language: Language,
    heat: primitive_shared::crafting::Heat,
    detailed: bool,
) {
    // A part of the figure: its name, and every wound on it with what the
    // wound needs. On a phone this is what a tap on an arm with empty hands
    // shows, which is how a player with no pointer reads the figure.
    if let Some(part) = body_part_at(cursor) {
        p.note(cursor, &crate::ui::mannequin::lines(part, injuries, language), note_bounds());
        return;
    }
    // A body square, before the pack: the four are outside the grid, so
    // asking `slot_at` first would send every one of them down the
    // "nothing here" path and the note would never appear.
    //
    // **The square says what it is even when it is empty.** The ghost
    // garment in it is the answer a phone gets, and it is a picture; a
    // pointer can have the word as well, and the word is the thing
    // somebody asks for when the picture is a shape they do not yet
    // recognise.
    if let Some(part) = equipment_at(cursor) {
        let Some(name) = part_name(part, language) else {
            return;
        };
        p.note(cursor, &[(name.to_string(), tooltip_ink())], note_bounds());
        return;
    }
    let lines = match slot_place_at(cursor).and_then(|place| slot_in_place(tab, place)) {
        Some(slot) => {
            let Some(block) = inventory.block_in(slot) else {
                return;
            };
            let count = inventory.count_in(slot);
            // Name in the player's language, then which water for a full
            // jug -- the thing that decides whether to drink it, see
            // `types::water_label` -- and for a tool whether it is steeled
            // and how blunt, which the picture cannot show: `tools::label`.
            let mut lines =
                vec![(crate::ui::names::stack_line(block, count, language), tooltip_ink())];
            // ...and how well it was made, on a line of its own, for
            // anything anybody judged (`quality::Band`). **Nothing at all
            // for an unmarked piece**, which is every stone off the ground
            // and everything in a save older than the mechanic: a line
            // saying "plain work" under a lump of coal would put a
            // judgement on a thing nobody made.
            if let Some(band) = inventory
                .slots()
                .get(slot)
                .copied()
                .flatten()
                .and_then(|stack| stack.quality().band())
            {
                lines.push((quality_line(band, language), quality_ink(band)));
            }
            // ...and what a carried pot holds, which one picture draws for
            // every plant: the plant, and how fed its earth is -- the two
            // things a player choosing which pot to take on a trip, or which
            // to feed, has to be able to read without putting it down.
            if let Some(line) = inventory.slots().get(slot).copied().flatten().and_then(|stack| potted_line(&stack, language))
            {
                lines.push((line, tooltip_ink()));
            }
            // ...and which wad a torch has, which the picture says only by a
            // shade (`types::TARRED`): how long it burns and what it is for.
            if let Some(block) = inventory.block_in(slot).filter(|&b| {
                matches!(
                    primitive_shared::types::block_kind(b),
                    primitive_shared::types::BLOCK_TORCH | primitive_shared::types::BLOCK_TORCH_LIT
                )
            }) {
                let line = if primitive_shared::types::is_tarred_torch(block) { Msg::TorchTarred } else { Msg::TorchFibre };
                lines.push((language.text(line).to_string(), tooltip_dim()));
            }
            lines
        }
        // A recipe cell shows what it makes; the tooltip is where what
        // it *costs* lives now. The cell used to carry the whole
        // sentence -- name, count, and the ingredients in pictures --
        // and paid for it in width on every recipe at once, including
        // the seventeen nobody is pointing at.
        None => match recipe_at(cursor, scroll, inventory)
            .and_then(primitive_shared::crafting::recipe)
        {
            Some(r) => recipe_lines(inventory, r, language, heat, detailed),
            None => return,
        },
    };

    p.note(cursor, &lines, note_bounds());

}

/// The line under a pot carried with its plant: "bilberry, rich earth".
/// `None` for anything else.
pub(crate) fn potted_line(stack: &primitive_shared::inventory::Stack, language: Language) -> Option<String> {
    use crate::ui::lang::Msg;
    let (plant, level) = primitive_shared::garden::potted_contents(stack)?;
    let earth = match level {
        0 => Msg::PotEarthPlain,
        1 => Msg::PotEarthFed,
        _ if primitive_shared::garden::is_overfed(level) => Msg::PotEarthBurnt,
        _ => Msg::PotEarthRich,
    };
    Some(format!("{}, {}", crate::ui::names::block(plant, language), language.text(earth)))
}

/// The word under an item saying how well it was made.
fn quality_line(band: primitive_shared::quality::Band, language: Language) -> String {
    use primitive_shared::quality::Band;
    use crate::ui::lang::Msg;
    let msg = match band {
        Band::Poor => Msg::QualityPoor,
        Band::Plain => Msg::QualityPlain,
        Band::Good => Msg::QualityGood,
        Band::Fine => Msg::QualityFine,
    };
    language.text(msg).to_string()
}

/// ...and what colour it is written in.
///
/// **Only the two ends are coloured.** The middle two are the tooltip's
/// own dim ink, because a four-colour scale would make every item in the
/// pack shout something, and what the player is looking for is the one
/// piece that is unusual either way.
fn quality_ink(band: primitive_shared::quality::Band) -> [f32; 4] {
    use primitive_shared::quality::Band;
    match band {
        Band::Poor => tooltip_bad(),
        Band::Fine => tooltip_good(),
        Band::Plain | Band::Good => tooltip_dim(),
    }
}

/// What a recipe says when you point at it: what it makes, what it
/// costs, and whether you can.
fn recipe_lines(
    inventory: &Inventory,
    r: &primitive_shared::crafting::Recipe,
    language: Language,
    heat: primitive_shared::crafting::Heat,
    detailed: bool,
) -> Vec<(String, [f32; 4])> {
    use primitive_shared::crafting::{
        feasibility, possible_crafts, Feasibility,
    };
    use crate::ui::names;

    let mut lines = vec![(names::recipe(r.name, language).into_owned(), tooltip_ink())];
    // The cost, spelled out rather than drawn: a line of text is read
    // once, and the icons it replaces were being drawn for every recipe
    // on screen whether or not anyone was looking at them.
    let cost = r
        .inputs
        .iter()
        .map(|&(block, amount)| {
            let have = inventory.count(block);
            format!("{amount}x {} ({have})", names::block(block, language))
        })
        .collect::<Vec<_>>()
        .join("   ");
    lines.push((cost, tooltip_dim()));
    // The odds of the attempt eating its ingredients and making nothing
    // -- knapping, and nothing else (see `Recipe::failure`). In the
    // colour a refusal is drawn in, because that is what it is a
    // warning of, and as a bare percentage because the one word that
    // would explain it is a word in two alphabets and this tooltip is
    // read in a fraction of a second: a red "50%" beside "knife head"
    // is understood, and the manual says the rest.
    //
    // **In a word now, unless the numbers were asked for** (`ui::words`):
    // the font has both alphabets after all, and "down to luck" is what a
    // knapper knows about the next blow -- "50%" is what a gambler knows.
    if r.failure > 0.0 {
        let odds = if detailed {
            format!("{:.0}%", r.failure * 100.0)
        } else {
            language.text(crate::ui::words::chance(r.failure)).to_string()
        };
        lines.push((odds, tooltip_bad()));
    }

    lines.push(match feasibility(inventory, r, heat) {
        Feasibility::Ready => (
            format!("x{}", possible_crafts(inventory, r)),
            tooltip_good(),
        ),
        Feasibility::NoRoom => (language.text(Msg::NoRoom).to_string(), tooltip_bad()),
        // A player holding everything the recipe wants and standing in
        // a field is being told to go and light a fire, which is a
        // completely different instruction from "find more tin" -- see
        // `Feasibility::NeedsFire`.
        Feasibility::NeedsFire => (language.text(Msg::NeedFire).to_string(), tooltip_bad()),
        Feasibility::NeedsForge => (language.text(Msg::NeedKiln).to_string(), tooltip_bad()),
        Feasibility::NeedsBloomery => {
            (language.text(Msg::NeedBloomery).to_string(), tooltip_bad())
        }
        Feasibility::NeedsWorkshop(station) => {
            use primitive_shared::crafting::Station;
            let line = match station {
                Station::Mason => Msg::NeedMason,
                Station::Wheel => Msg::NeedWheel,
                Station::Leather => Msg::NeedLeatherBench,
                _ => Msg::NeedBench,
            };
            (language.text(line).to_string(), tooltip_bad())
        }
        // **Everything missing, and not the first thing missing.** It used
        // to be `missing_ingredient`, which names one -- so a player short
        // of the ore *and* the charcoal fetched the ore, came back, and was
        // told about the charcoal. Worse, a row refused for want of a
        // *tool* has no missing ingredient at all and fell to the `None`
        // arm, which said "no": the menu knew exactly what was wrong and
        // answered with a word. See `crafting::shortfall`.
        Feasibility::MissingIngredients => {
            let short = primitive_shared::crafting::shortfall(inventory, r, heat);
            let said = short
                .iter()
                .filter(|s| !matches!(s, primitive_shared::crafting::Shortfall::Station(_)))
                .map(|&s| crate::ui::recipe_book::shortfall_text(s, language))
                .collect::<Vec<_>>()
                .join("   ");
            let text = if said.is_empty() { language.text(Msg::No).to_string() } else { said };
            (format!("{} {text}", language.text(Msg::Need)), tooltip_dim())
        }
    });
    lines
}

// ---- there is no tidy button on this screen ----
//
// **Removed at the player's request, and the request was about where it
// sat rather than about what it did**: "кнопка tidy pile и текст
// inventory не правильно лежат и выглядит плохо". Both complaints were
// one mistake. The button was a finger tall on a phone and it lived in
// the title band, so the band was a finger tall too -- an empty stripe
// across the top of the screen with a plate glued into one corner of it
// and the title floating in the middle of the rest. Worse, its foot came
// down on the rule under the title, which is why the line stopped
// halfway across the panel.
//
// Making the band taller still would have made the stripe emptier;
// putting the button somewhere else meant taking the room from the
// slots, which on a phone is the thing the screen is short of. What it
// did is the smallest of the three -- fold the pile together, which the
// player can do by hand in the time it takes to find the button -- so it
// is the one that went.
//
// **A chest still has one** (`chest_screen::sort_button_rect`), where it
// is one of three buttons in an action bar built to hold them and where
// forty slots make it worth the room. Tidying a *chest* is still a
// press; tidying the pack is not, and `ClientMessage::SortInventory`
// keeps working for anything that still sends it -- see the note on that
// variant.

/// Which texture to show for a block in the pack.
///
/// A block that has asked for a picture of its own gets it -- see
/// `texture::ITEM_SLOT`, and `ash` for the case it exists for: a tile of
/// ash says what a floor of it looks like and nothing about the handful
/// you are carrying. Otherwise a face, and the side rather than the top,
/// because for grass the side shows the green strip over dirt and that
/// is what makes it recognisable at icon size.
pub(crate) fn icon_layer(layers: &FaceLayers, block: primitive_shared::types::BlockId) -> u32 {
    if let Some(layer) = layers.layer_for_item(block) {
        return layer;
    }
    let side = layers.layer_for_face(block, FACE_SOUTH);
    if side == 0 {
        layers.layer_for_face(block, FACE_TOP)
    } else {
        side
    }
}

/// A textured block icon filling most of a cell.
/// One block's picture, inside a slot, in a colour.
///
/// The colour is white for nearly everything and is the *material* for a
/// garment, whose picture is greyscale -- see `types::garment_tint` for
/// why twelve garments share four pictures. Callers get it from
/// `hotbar::icon_tint`, which is the one place that decision is made.
pub(crate) fn icon_tinted(p: &mut Painter, cell: Rect, layer: u32, tint: [f32; 4]) {
    let inset = CELL * 0.16;
    textured(
        p,
        Rect::new(
            cell.x0 + inset,
            cell.y0 + inset,
            cell.x1 - inset,
            cell.y1 - inset,
        ),
        layer,
        tint,
    );
}

/// [`item_picture`], inside a slot: the inset [`icon_tinted`] gives an icon.
pub(crate) fn item_icon(p: &mut Painter, cell: Rect, layers: &FaceLayers, block: primitive_shared::types::BlockId, tint: [f32; 4]) {
    let inset = CELL * 0.16;
    item_picture(p, Rect::new(cell.x0 + inset, cell.y0 + inset, cell.x1 - inset, cell.y1 - inset), layers, block, tint);
}

/// How a rooted plant's own picture sits over its clod, as fractions of the
/// icon: its foot raised five sixteenths and as much taken off its width, so
/// it keeps its shape at eleven texels of the sixteen and its base goes a
/// texel into the top of the clod (`plants/root_clod.png`: the lump is rows
/// 10 to 13, the roots under it).
///
/// **Raised, not just covered.** The first composite laid a taller clod over
/// the plant where it stood, and a tuft of grass -- drawn in the bottom half
/// of its picture -- vanished under the earth: a slot of dirt and roots. Most
/// plants are drawn standing on the bottom of their picture, so the plant
/// has to stand on the clod, not in it.
pub(crate) const ROOTED_SIDE: f32 = 2.5 / 16.0;
pub(crate) const ROOTED_LIFT: f32 = 5.0 / 16.0;

/// **One thing's picture, as a thing in a pack**: its icon, and for a plant
/// dug up whole (`garden::is_rooted`) its icon raised over the clod of earth
/// and the roots it came up with.
///
/// "У добытых цельных растений нет корня и земли": a flower dug up with its
/// root and a flower picked were one picture side by side in the pack, told
/// apart only by a yellowing tint that a fresh one does not have and a bar
/// under it. What a player was given has to be visible at a glance.
///
/// **Two layers at draw time rather than a picture per plant**
/// (`FaceLayers::root_clod` says why), and the clod untinted by the wilt:
/// the earth does not yellow, the leaves do, so only the plant takes
/// `icon_tint`'s yellowing and the clod keeps the slot's own alpha.
pub(crate) fn item_picture(p: &mut Painter, rect: Rect, layers: &FaceLayers, block: primitive_shared::types::BlockId, tint: [f32; 4]) {
    let clod = layers.root_clod();
    if primitive_shared::garden::is_rooted(block) && clod != 0 {
        let (w, h) = (rect.x1 - rect.x0, rect.y1 - rect.y0);
        let plant = Rect::new(rect.x0 + w * ROOTED_SIDE, rect.y0 + h * ROOTED_LIFT, rect.x1 - w * ROOTED_SIDE, rect.y1);
        textured(p, plant, icon_layer(layers, block), tint);
        textured(p, rect, clod, [1.0, 1.0, 1.0, tint[3]]);
        return;
    }
    textured(p, rect, icon_layer(layers, block), tint);
}

/// One textured quad. The block icons everywhere on this screen -- slots,
/// recipe rows, the stack on the cursor -- are all this.
pub(crate) fn textured(p: &mut Painter, rect: Rect, layer: u32, tint: [f32; 4]) {
    // v = 0 is the top of the image, so the top edge takes v = 0.
    for (position, uv) in [
        ([rect.x0, rect.y0], [0.0, 1.0]),
        ([rect.x1, rect.y0], [1.0, 1.0]),
        ([rect.x1, rect.y1], [1.0, 0.0]),
        ([rect.x0, rect.y0], [0.0, 1.0]),
        ([rect.x1, rect.y1], [1.0, 0.0]),
        ([rect.x0, rect.y1], [0.0, 0.0]),
    ] {
        p.vertices.push(HotbarVertex {
            position,
            uv,
            tex_layer: layer,
            tint,
        });
    }
}

/// A small picture beside a word.
///
/// **Icons rather than more words.** A screen full of labels is a screen
/// a player reads; a screen where the fuel slot has a flame over it and
/// the title has the thing's own block on it is a screen they recognise.
/// The pictures cost nothing -- every block texture and every effect
/// tile is already in the array the interface samples -- and they work in
/// four languages at once, which is the other half of why they are worth
/// the space.
pub(crate) fn icon_beside(p: &mut Painter, at: (f32, f32), size: f32, layer: u32) -> Rect {
    let rect = Rect::new(at.0, at.1 - size, at.0 + size, at.1);
    textured(p, rect, layer, [1.0, 1.0, 1.0, 1.0]);
    rect
}

// ---- crafting ----
//
// A block of cells beside the pack rather than a list of rows. The
// recipes are shapeless (see `primitive_shared::crafting`), so there is
// nothing to arrange on a bench: a cell per recipe, and one click to
// make it.
//
// The cell shows the *result* -- the picture of the thing and how many
// of it -- because that is what the player is shopping for, and because
// it makes a recipe look like what it would become once it is in the
// pack. Everything else about a recipe is a question about one of them,
// and is answered for one of them: point at it and the tooltip gives
// the name, the cost and whether it is possible, while the pack lights
// up the slots it would spend.

// ---- the shape of the pack ----
//
// **Three columns under one row of tabs**, the way Valheim lays its
// inventory out: what is on the body at the left, the pack's squares in
// the middle with the belt as a row of its own under them, and making
// things at the right -- a list of what the pack can make and, under it,
// a card for the one chosen. Over all three, the title and one row of
// tabs: the body, the belongings, the rucksack, the path, and the book's
// two pages.
//
// What it replaced, and why each part went:
//
// * **A rail of tabs down the left and two buttons at the right of the
//   title.** Two kinds of "go somewhere else" in two corners, and the
//   rail cost a column of width the squares needed. One row of tabs is
//   one place to look.
// * **A column of five squares beside a figure**, the squares in a stack
//   that had nothing to do with where on the body each one goes. They
//   stand round the figure now, at the part they dress: the head at the
//   head, the boots at the feet, the rucksack on the back.
// * **A grid of recipe pictures** (four across, the cost in a tooltip).
//   It was chosen over a list of sentences because a list "read as a
//   second screen"; what it cost was that nothing on the screen said what
//   a recipe needs until the pointer rested on it, and a phone has no
//   pointer to rest. A short list -- a picture and a name a row -- with
//   one card that answers "what does it need, what do I have, make it"
//   is what the owner asked for by pointing at Valheim, and the card is
//   the answer the tooltip was.
// * **The squares at 0.096**, the chest's size. The pack's are 1.3 times
//   that ([`PACK_CELL`]): it is the screen a player spends the most time
//   in, and on a phone its squares were the smallest targets in the game.

/// The side of one of the pack's squares: 1.3 times a chest's ([`CELL`]).
pub(crate) const PACK_CELL: f32 = CELL * 1.3;

/// Air between two of the pack's squares.
pub(crate) const PACK_GAP: f32 = 0.012;

/// Air between the pack's last row and the belt under it, which is the
/// whole of what says "these ten are the bar at the bottom of the screen".
const PACK_SPLIT: f32 = 0.046;

/// How wide the figure is, and the air either side of it.
const FIGURE_WIDTH: f32 = 0.310;
const FIGURE_GAP: f32 = 0.014;

/// ...and on a phone, a fifth narrower: the six hundredths that leave a
/// finger of glass beside the pack on a 720-line phone at its physical
/// size, where the pack is the way out of itself (`Intent::Close`). The
/// figure is drawn to its rectangle, so it is a slimmer figure, not a
/// cut-off one.
fn figure_width() -> f32 {
    if phone() {
        0.25
    } else {
        FIGURE_WIDTH
    }
}

/// How wide the making column is.
const RECIPE_COLUMN: f32 = 0.56;

/// How many rows of the list are on screen at once; the rest scroll.
const RECIPE_ROWS: usize = 4;

/// Air between two rows of the list.
const ROW_GAP: f32 = 0.008;

/// How tall a row of the list is: a picture and a name, a finger on glass.
fn row_height() -> f32 {
    widgets::tappable(0.066)
}

/// The room under the belt for how heavy the pack is: a line and a bar.
const WEIGHT_BAND: f32 = 0.090;

/// The bar that says how heavy the pack is, and its air.
const WEIGHT_BAR: f32 = 0.016;

/// Air above and below the row of tabs.
const TAB_AIR: f32 = 0.014;

/// How tall the row of tabs is.
fn tab_height() -> f32 {
    widgets::tappable(0.072)
}

/// Air between the list and the card under it.
const CARD_AIR: f32 = 0.020;

/// How tall the card's two buttons are.
fn card_button_height() -> f32 {
    widgets::tappable(0.072)
}

/// How tall the card is at least: a picture and a name, three lines of
/// what it needs, and its two buttons.
///
/// **Sized so the list and the card end where the belt's weight bar
/// does.** At four lines and five rows the making column stood a fifth
/// of the screen below the pack, and the panel grew to hold it: the
/// whole lower third of the pack's side was an empty floor. A recipe
/// with more makings than three draws its lines closer instead
/// (`crafting_panel`), so nothing is cut off to buy the height back.
fn card_height() -> f32 {
    0.265 + card_button_height()
}

/// The recipe the card shows when the pointer is on no row: the one
/// chosen, while the pack can still make it, and otherwise the first the
/// pack can make.
///
/// **Never an empty card.** With nothing chosen the card used to say
/// "choose something to make" over an empty well a third of the panel
/// tall -- a panel that is all frame and no answer, on the screen a new
/// player opens first. The first recipe on the list is as good a first
/// answer as any, and a click on a row changes it.
pub fn card_recipe(chosen: Option<usize>, inventory: &Inventory) -> Option<usize> {
    let offered = offered(inventory);
    chosen.filter(|index| offered.contains(index)).or_else(|| offered.first().copied())
}

/// Which recipes the pack can make, by index into `RECIPES`.
///
/// What the list shows: only what the pack has the makings of, so a
/// list of what is possible right now is short -- and scrolls, with a
/// bar that says so, when it is not.
pub fn offered(inventory: &Inventory) -> Vec<usize> {
    use primitive_shared::crafting::{has_ingredients, RECIPES};
    RECIPES
        .iter()
        .enumerate()
        .filter(|(_, recipe)| !recipe.station.is_hearth() && has_ingredients(inventory, recipe))
        .map(|(index, _)| index)
        .collect()
}

/// How many recipes are on screen at once.
pub fn visible_recipes() -> usize {
    if !phone() {
        return RECIPE_ROWS;
    }
    // On a phone, as many as stand between the caption and the strip of
    // RECIPES and MAP under the list.
    let room = grid_top() - (panel_rect().y0 + PANEL_PAD + journal_strip());
    (((room + ROW_GAP) / (row_height() + ROW_GAP)).floor() as usize).max(1)
}

/// How wide the list of recipes is: the making column on a desktop, the
/// left half of the making page on a phone.
fn list_width() -> f32 {
    if phone() {
        (phone_band().width() - COLUMN_GAP) * 0.5
    } else {
        RECIPE_COLUMN
    }
}

fn visible_scroll(scroll: usize, offered: usize) -> usize {
    scroll.min(offered.saturating_sub(visible_recipes()))
}

fn recipes_overflow(offered: usize) -> bool {
    offered > visible_recipes()
}

/// Where the `place`th recipe of the list is drawn, with the list scrolled
/// by `scroll`: a row across the making column.
pub fn recipe_rect(place: usize, scroll: usize) -> Rect {
    let row = place.saturating_sub(scroll);
    let y1 = grid_top() - row as f32 * (row_height() + ROW_GAP);
    // A lane at the right for the scroll bar.
    Rect::new(recipe_left(), y1 - row_height(), recipe_left() + list_width() - 0.020, y1)
}

/// The card under the list: what the chosen recipe needs, and its buttons.
///
/// Beside the list on a phone, as tall as the page. See [`phone`].
pub fn card_rect() -> Rect {
    if phone() {
        let band = phone_band();
        return Rect::new(recipe_left() + list_width() + COLUMN_GAP, band.y0, band.x1, band.y1);
    }
    let list_bottom = grid_top() - list_height();
    let floor = panel_rect().y0 + PANEL_PAD + journal_strip();
    Rect::new(recipe_left(), floor, recipe_left() + RECIPE_COLUMN, list_bottom - CARD_AIR)
}

/// The card's two buttons: MAKE (one) and MAKE ALL, side by side at its foot.
pub fn card_button_rect(choice: crate::ui::split_bar::Choice) -> Rect {
    let card = card_rect();
    let pad = 0.014;
    let (y0, y1) = (card.y0 + pad, card.y0 + pad + card_button_height());
    let half = (card.width() - pad * 3.0) / 2.0;
    match choice {
        crate::ui::split_bar::Choice::All => Rect::new(card.x1 - pad - half, y0, card.x1 - pad, y1),
        _ => Rect::new(card.x0 + pad, y0, card.x0 + pad + half, y1),
    }
}

fn list_height() -> f32 {
    let rows = visible_recipes() as f32;
    rows * row_height() + (rows - 1.0) * ROW_GAP
}

/// Where the body column starts: the panel's left, inside its padding.
fn content_left() -> f32 {
    -panel_width() / 2.0 + PANEL_PAD
}

/// How wide the body column is: a square either side of the figure.
fn body_column_width() -> f32 {
    PACK_CELL * 2.0 + FIGURE_GAP * 2.0 + figure_width()
}

/// The left edge of the pack's squares.
fn grid_left() -> f32 {
    content_left() + body_column_width() + COLUMN_GAP
}

/// The left edge of the making column.
fn recipe_left() -> f32 {
    if phone() {
        // A page of its own on a phone, from the panel's left.
        return content_left();
    }
    grid_left() + grid_size().0 + COLUMN_GAP
}

/// The top of the first row of squares, of the figure and of the list:
/// the line the three columns hang from.
fn grid_top() -> f32 {
    content_top() - GRID_LABEL
}

/// The width of the whole panel.
fn panel_width() -> f32 {
    if phone() {
        // The body and the squares; the making is a page (`phone`).
        return PANEL_PAD * 2.0 + body_column_width() + COLUMN_GAP + grid_size().0;
    }
    PANEL_PAD * 2.0 + body_column_width() + COLUMN_GAP * 2.0 + grid_size().0 + RECIPE_COLUMN
}

/// How tall the three columns are, under their captions.
fn content_height() -> f32 {
    let (_, grid) = grid_size();
    if phone() {
        // The making page takes what the squares leave, rather than the
        // squares taking what the list and the card under it would want.
        return grid + WEIGHT_BAND;
    }
    (grid + WEIGHT_BAND).max(list_height() + CARD_AIR + card_height() + journal_strip())
}

fn panel_height() -> f32 {
    header_height() + TAB_AIR * 2.0 + tab_height() + GRID_LABEL + content_height() + PANEL_PAD
}

/// Air inside a tray, round what stands in it.
pub(crate) const TRAY_PAD: f32 = 0.012;

/// The floor the body and its squares stand on.
fn body_tray() -> Rect {
    Rect::new(
        content_left() - TRAY_PAD,
        grid_top() - grid_size().1 - TRAY_PAD,
        content_left() + body_column_width() + TRAY_PAD,
        grid_top() + TRAY_PAD,
    )
}

/// The floor the pack's squares and the belt stand on.
fn pack_tray() -> Rect {
    let (width, height) = grid_size();
    Rect::new(grid_left() - TRAY_PAD, grid_top() - height - TRAY_PAD, grid_left() + width + TRAY_PAD, grid_top() + TRAY_PAD)
}

/// The floor the list stands on.
fn recipe_tray() -> Rect {
    Rect::new(recipe_left() - TRAY_PAD, grid_top() - list_height() - TRAY_PAD, recipe_left() + list_width() + TRAY_PAD, grid_top() + TRAY_PAD)
}

/// The band behind the belt, so the ten squares that are on screen during
/// play are visibly the same ten.
fn belt_strip() -> Rect {
    let first = slot_rect(0);
    let last = slot_rect(HOTBAR_SLOTS - 1);
    Rect::new(first.x0 - TRAY_PAD * 0.5, first.y0 - TRAY_PAD * 0.5, last.x1 + TRAY_PAD * 0.5, last.y1 + TRAY_PAD * 0.5)
}

/// How heavy the pack is: a bar under the belt, as wide as the squares.
fn weight_bar() -> Rect {
    let belt = slot_rect(0);
    let width = grid_size().0;
    let y1 = belt.y0 - TRAY_PAD - WEIGHT_BAND + WEIGHT_BAR + 0.010;
    Rect::new(grid_left(), y1 - WEIGHT_BAR, grid_left() + width, y1)
}

/// The panel: centred, as wide and as tall as its three columns.
fn panel_rect() -> Rect {
    Rect::centred(0.0, 0.0, panel_width(), panel_height())
}

/// The page under the title: the whole panel now that nothing stands
/// beside it.
fn page_rect() -> Rect {
    panel_rect()
}

/// The book's two pages, under the making column (`journal_button_rect`):
/// RECIPES at the right end, always, and MAP before it while there is a map
/// in the pack -- so RECIPES does not move under a thumb that learned it.
pub const JOURNAL_PAGES: [crate::ui::journal::Tab; 2] =
    [crate::ui::journal::Tab::Recipes, crate::ui::journal::Tab::Map];

/// Air between two tabs of the row.
const TAB_GAP: f32 = 0.010;

pub fn journal_button_label(page: crate::ui::journal::Tab) -> Msg {
    match page {
        crate::ui::journal::Tab::Map => Msg::MapTab,
        crate::ui::journal::Tab::Recipes => Msg::RecipesTab,
        crate::ui::journal::Tab::Give => Msg::GiveTab,
    }
}

/// The style sheet's name for a page's button: `inventory.recipes`,
/// `inventory.map`.
fn journal_button_id(page: crate::ui::journal::Tab) -> &'static str {
    match page {
        crate::ui::journal::Tab::Map => "map",
        crate::ui::journal::Tab::Recipes => "recipes",
        crate::ui::journal::Tab::Give => "give",
    }
}

/// How wide every tab of the row is -- one width, the widest word in any
/// language with its mark beside it, so a row of tabs is a row of equal
/// things and does not shift when the language does.
fn tab_width() -> f32 {
    if rail() == Rail::Bare {
        return widgets::tappable(TAB_MARK + 0.04);
    }
    let words = tabs()
        .iter()
        .map(|tab| tab.label())
        .chain(JOURNAL_PAGES.iter().map(|&page| journal_button_label(page)));
    let widest = words
        .flat_map(|msg| Language::ALL.iter().map(move |language| widgets::measure(language.text(msg), widgets::size::note())))
        .fold(0.0f32, f32::max);
    // ...and never so wide that six of them leave the row: a long word
    // in one language is then shortened in its tab (`tab_row_draw`).
    let share = (tab_row().width() - TAB_GAP * 5.0) / 6.0;
    widgets::tappable(widest + TAB_MARK + TAB_PAD * 3.0).min(share)
}

/// How big a tab's mark is, and the air round its word.
const TAB_MARK: f32 = 0.040;
const TAB_PAD: f32 = 0.014;

/// The row of tabs, as one rectangle.
fn tab_row() -> Rect {
    let panel = panel_rect();
    let y1 = panel.y1 - header_height() - TAB_AIR;
    Rect::new(content_left(), y1 - tab_height(), panel.x1 - PANEL_PAD, y1)
}

/// The strip at the foot of the making column the book's buttons stand in,
/// with the air over it.
fn journal_strip() -> f32 {
    tab_height() + CARD_AIR
}

/// **Under the making column, not at the end of the row of tabs.** RECIPES
/// opens the book of what can be made, so it belongs with the making; at
/// the right end of the tabs it read as a fifth page of the pack, and the
/// owner asked for it under the crafting: «кнопку рецепты перенеси под
/// раздел с крафтами». MAP keeps it company, left of it, while there is a
/// map to open. The strip is taken off every page's band
/// (`content_band`), so no page draws under the two buttons.
pub fn journal_button_rect(page: crate::ui::journal::Tab, carries_map: bool) -> Option<Rect> {
    let y0 = panel_rect().y0 + PANEL_PAD;
    let row = Rect::new(recipe_left(), y0, recipe_left() + list_width(), y0 + tab_height());
    let width = tab_width().min((list_width() - TAB_GAP) / 2.0);
    let mut right = row.x1;
    for offered in JOURNAL_PAGES {
        if offered == crate::ui::journal::Tab::Map && !carries_map {
            continue;
        }
        let base = Rect::new(right - width, row.y0, right, row.y1);
        if offered == page {
            return crate::ui::style::place_in("inventory", journal_button_id(page), base);
        }
        right = base.x0 - TAB_GAP;
    }
    None
}

/// Which page's button a point is over.
pub fn journal_button_at(cursor: (f32, f32), carries_map: bool) -> Option<crate::ui::journal::Tab> {
    JOURNAL_PAGES
        .into_iter()
        .find(|&page| journal_button_rect(page, carries_map).is_some_and(|r| r.contains(cursor.0, cursor.1)))
}

/// Whether the tabs carry their words or only their marks.
///
/// **Worded, wherever the row has room**, which with the row across the
/// whole panel is everywhere the panel is drawn; `Bare` is kept for a
/// window the words do not fit, where a tab is its mark and the title
/// names the page showing (`InventoryScreen::title`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rail {
    Worded,
    Bare,
}

thread_local! {
    static RAIL: std::cell::Cell<Rail> = const { std::cell::Cell::new(Rail::Worded) };
}

fn rail() -> Rail {
    RAIL.with(std::cell::Cell::get)
}

/// Lays the rest of `body` out with the tabs `rail`.
pub fn under<T>(rail: Rail, body: impl FnOnce() -> T) -> T {
    struct Restore(Rail);
    impl Drop for Restore {
        fn drop(&mut self) {
            RAIL.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(RAIL.with(|cell| cell.replace(rail)));
    body()
}

/// Sets the tabs for a window, before a rectangle of the pack is asked
/// for -- the drawing and the hit-test both ask after this.
///
/// ...and the pack's shape: a phone's ([`phone`]) wherever a finger is
/// what points, for the same reason and asked at the same moment.
pub fn lay_out_for(layout: crate::ui::widgets::Layout) {
    PHONE.with(|cell| cell.set(layout.is_touch()));
    RAIL.with(|cell| cell.set(rail_for(layout)));
}

thread_local! {
    static PHONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the pack is laid out in its phone's shape.
///
/// ## The shape of the pack on a phone
///
/// **Two pages where a desktop has one.** On a desktop the pack page is
/// three columns -- the body, the squares, the making -- side by side,
/// 2.6 units wide. A phone draws the pack at its physical size
/// (`widgets::Layout::physical`, 1.8 to 2.0 on the phones it was cut
/// for), which leaves it 2.1 to 2.4 units of room: the three columns
/// came to a third again more than the glass. Shrunk to fit, which is
/// what was done until now, the squares were 37-42 dp and the writing on
/// the card a cap of 7 -- the "you have to squint" of the complaint.
///
/// So the making column is a page of its own on a phone, `Tab::Make`,
/// laid out for the room a page has: the list down the left, the card
/// with its MAKE and MAKE ALL down the right, beside it rather than
/// under it, and RECIPES and MAP under the list where the desktop has
/// them under the making column. The pack page keeps the body and the
/// squares, at full size, with a finger's width of glass either side to
/// tap the pack shut. The title goes, because the row of tabs under it
/// already says which page is showing, and its band is the height that
/// let the squares stay whole.
///
/// Rejected: fewer columns of squares, scrolled. The belt has to be the
/// ten squares of the bar at the bottom of the screen, in the same row,
/// or moving something onto it is a different gesture from moving it
/// anywhere else (see the note at the top of this file). Rejected too:
/// the card replacing the list in place. It costs a press back to the
/// list for every recipe looked at, where beside it costs nothing.
pub fn phone() -> bool {
    PHONE.with(std::cell::Cell::get)
}

/// Lays the rest of `body` out in the phone's shape (`true`) or the
/// desktop's, restored afterwards.
pub fn as_phone<T>(phone: bool, body: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            PHONE.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(PHONE.with(|cell| cell.replace(phone)));
    body()
}

/// The pack's tabs on this shape: the desktop's four, or the phone's
/// five with the making page between the rucksack and the path.
pub fn tabs() -> &'static [Tab] {
    if phone() {
        &PHONE_TABS
    } else {
        &ALL_TABS
    }
}

/// The phone's tabs. See [`phone`].
pub const PHONE_TABS: [Tab; 5] = [Tab::Health, Tab::Pack, Tab::Backpack, Tab::Make, Tab::Learn];

/// Whether this page draws the making column and answers its presses: the
/// pack's two squares pages on a desktop, the making page on a phone.
fn makes_on(tab: Tab) -> bool {
    if phone() {
        tab == Tab::Make
    } else {
        tab == Tab::Pack || tab == Tab::Backpack
    }
}

/// Whether this page draws the body's column and the squares.
fn squares_on(tab: Tab) -> bool {
    tab == Tab::Pack || tab == Tab::Backpack
}

/// The room the making page has on a phone: the panel under the tabs.
fn phone_band() -> Rect {
    let panel = panel_rect();
    Rect::new(content_left(), panel.y0 + PANEL_PAD, panel.x1 - PANEL_PAD, grid_top())
}

/// Worded when a sixth of the row holds a mark and a short word, bare
/// when it does not.
pub fn rail_for(_layout: crate::ui::widgets::Layout) -> Rail {
    let fits = under(Rail::Worded, || tab_width() >= TAB_MARK + TAB_PAD * 3.0 + 0.10);
    if fits {
        Rail::Worded
    } else {
        Rail::Bare
    }
}

/// The `index`th of the pack's own tabs, from the left of the row.
pub fn tab_rect(index: usize) -> Rect {
    let row = tab_row();
    let width = tab_width();
    let x0 = row.x0 + index as f32 * (width + TAB_GAP);
    Rect::new(x0, row.y0, x0 + width, row.y1)
}

pub fn tab_at(cursor: (f32, f32)) -> Option<usize> {
    (0..tabs().len()).find(|&index| tab_rect(index).contains(cursor.0, cursor.1))
}

/// A tab's picture where the skin has none (a test, or a build whose
/// marks did not load): the block that stands for the page.
fn tab_icon(tab: Tab) -> primitive_shared::types::BlockId {
    use primitive_shared::types::{BLOCK_BANDAGE, BLOCK_IRON_INGOT, BLOCK_RUCKSACK, BLOCK_STONE_AXE, BLOCK_STONE_HAMMER};
    match tab {
        Tab::Health => BLOCK_BANDAGE,
        Tab::Pack => BLOCK_STONE_AXE,
        Tab::Backpack => BLOCK_RUCKSACK,
        Tab::Make => BLOCK_STONE_HAMMER,
        Tab::Learn => BLOCK_IRON_INGOT,
    }
}

/// A tab's mark: the body, the bundle, the rucksack, the path. The making
/// page has none of its own in the skin yet, and wears its block.
fn tab_mark(tab: Tab) -> Option<widgets::Piece> {
    match tab {
        Tab::Health => Some(widgets::Piece::TabBody),
        Tab::Pack => Some(widgets::Piece::TabBundle),
        Tab::Backpack => Some(widgets::Piece::TabRucksack),
        Tab::Make => None,
        Tab::Learn => Some(widgets::Piece::TabPath),
    }
}

/// Where a tab's mark and its word go: the mark at the left, the word
/// after it, both centred on the tab's height.
fn tab_contents(tab: Rect) -> (Rect, f32) {
    let side = TAB_MARK.min(tab.height() * 0.7);
    let x0 = if rail() == Rail::Bare { tab.centre_x() - side / 2.0 } else { tab.x0 + TAB_PAD };
    let icon = Rect::new(x0, tab.centre_y() - side / 2.0, x0 + side, tab.centre_y() + side / 2.0);
    (icon, icon.x1 + TAB_PAD * 0.6)
}

/// How much the frame loop grows the pack. See `widgets::screen_growth`.
pub fn grow_by(layout: crate::ui::widgets::Layout) -> f32 {
    let shared = crate::ui::widgets::screen_growth(layout);
    let own = as_phone(layout.is_touch(), || under(rail_for(layout), extent));
    let grown = layout.shrink_to_fit(shared, own);
    // **On a phone, its own room and never under the physical size.** The
    // shared growth is what fits a *chest*, which is tall and narrow and on
    // a phone runs out of height well under the physical size; held to it,
    // the pack's squares were the chest's 37 dp on a small phone. The phone
    // shape (`phone`) is cut so the pack fits at its physical size with a
    // finger of glass beside it, and a test says it does on both phones.
    //
    // As big as the setting asks (`Layout::at`, the physical size at a
    // phone's default), and no bigger than leaves a finger of glass beside
    // the panel: with no `X`, that glass is the way out (`Intent::Close`).
    if layout.is_touch() {
        let beside = (layout.aspect() - layout.finger().max(widgets::FINGER_SIDE)) / own.0.max(0.001);
        let below = (1.0 - 0.06) / own.1.max(0.001);
        return layout.at(1.0).min(beside).min(below).max(layout.physical());
    }
    grown
}

/// Half the pack's width and half its height, about the middle it grows
/// from.
pub fn extent() -> (f32, f32) {
    let panel = panel_rect();
    (panel.width() / 2.0, panel.y1.abs().max(panel.y0.abs()))
}

/// Which recipe the pointer is over, by index into `RECIPES`.
pub fn recipe_at(cursor: (f32, f32), scroll: usize, inventory: &Inventory) -> Option<usize> {
    let offered = offered(inventory);
    let scroll = visible_scroll(scroll, offered.len());
    let last = (scroll + visible_recipes()).min(offered.len());
    (scroll..last)
        .find(|&place| recipe_rect(place, scroll).contains(cursor.0, cursor.1))
        .map(|place| offered[place])
}

/// The making column: its caption, the list, its scroll bar and the card.
#[allow(clippy::too_many_arguments)] // a column of the screen and everything it reads
fn crafting_panel(
    p: &mut Painter,
    layers: &FaceLayers,
    inventory: &Inventory,
    hovered: Option<usize>,
    chosen: Option<usize>,
    cursor: Option<(f32, f32)>,
    scroll: usize,
    language: Language,
    heat: primitive_shared::crafting::Heat,
) {
    use primitive_shared::crafting::{feasibility, RECIPES};
    let offered = offered(inventory);
    let scroll = visible_scroll(scroll, offered.len());
    // The caption, and how far down a long list is.
    let heading = language.text(Msg::Crafting);
    let caption = widgets::size::caption();
    let column = Rect::new(recipe_left(), grid_top(), recipe_left() + list_width(), content_top());
    let counted = recipes_overflow(offered.len()).then(|| {
        format!("{}-{} {} {}", scroll + 1, (scroll + visible_recipes()).min(offered.len()), language.text(Msg::Of), offered.len())
    });
    let counted_width = counted.as_ref().map_or(0.0, |c| widgets::ink_width(c, widgets::size::note()) + 0.02);
    let (heading, heading_scale) = widgets::fit_line(heading, caption, column.width() - counted_width);
    p.text(&heading, column.x0, caption_top(heading_scale), heading_scale, widgets::ink::faded());
    if let Some(counted) = counted {
        let width = widgets::ink_width(&counted, widgets::size::note());
        let drop = widgets::cap_height(heading_scale) - widgets::cap_height(widgets::size::note());
        p.text(&counted, column.x1 - width, caption_top(heading_scale) - drop, widgets::size::note(), widgets::ink::faded());
    }

    let last = (scroll + visible_recipes()).min(offered.len());
    if offered.is_empty() {
        // Nothing the pack can make: one quiet line where the list would be,
        // not an empty column under a caption.
        // Wrapped, not cut: «из того, что при себе, ничего не сделать» is
        // wider than the column, and cut short it said "nothing n..".
        let room = column.width() - 0.03;
        let mut y = grid_top() - 0.03;
        for line in widgets::wrap_to(language.text(Msg::NothingToMake), widgets::size::note(), room) {
            p.text(&line, column.x0 + 0.015, y, widgets::size::note(), widgets::ink::faded());
            y -= widgets::line_height(widgets::size::note());
        }
        // ...and no card: a card for nothing is the empty panel this
        // column was redrawn to be rid of.
        return;
    }
    if recipes_overflow(offered.len()) && last > scroll {
        let top = recipe_rect(scroll, scroll).y1;
        let bottom = recipe_rect(last - 1, scroll).y0;
        let track = Rect::new(column.x1 - 0.012, bottom, column.x1 - 0.004, top);
        p.track(track, p.theme().well);
        let span = top - bottom;
        let fraction = visible_recipes() as f32 / offered.len() as f32;
        let travel = span * (1.0 - fraction);
        let offset = travel * scroll as f32 / offered.len().saturating_sub(visible_recipes()).max(1) as f32;
        p.quad(Rect::new(track.x0, top - offset - span * fraction, track.x1, top - offset), p.theme().ink_dim);
    }
    for (place, &index) in offered.iter().enumerate().take(last).skip(scroll) {
        let r = &RECIPES[index];
        let rect = recipe_rect(place, scroll);
        let ready = feasibility(inventory, r, heat).is_ready();
        // A row: the band, the amber's brown and an amber edge on the chosen
        // one, a lighter edge under the pointer; the picture, the name, how
        // many it makes.
        let picked = chosen == Some(index);
        p.well(rect, if picked { p.theme().row_selected } else { p.theme().row });
        if picked {
            p.flat_box(rect, [0.0; 4], widgets::ink::accent());
        } else if hovered == Some(index) {
            p.flat_box(rect, [0.0; 4], p.theme().edge_hover);
        }
        let side = rect.height() - 0.014;
        let picture = Rect::new(rect.x0 + 0.007, rect.y0 + 0.007, rect.x0 + 0.007 + side, rect.y1 - 0.007);
        item_picture(p, picture, layers, r.output.0, if ready { [1.0; 4] } else { GHOST });
        let count = format!("x{}", r.output.1);
        let count_width = widgets::ink_width(&count, widgets::size::note());
        let room = rect.x1 - picture.x1 - 0.03 - count_width;
        // No taller than the row holds, descenders and all: the word is
        // centred on its capitals, so what hangs below the middle is the
        // cell less half the capitals.
        let below = widgets::cell_height(1.0) - widgets::cap_height(1.0) / 2.0;
        let size = widgets::size::body().min((rect.height() / 2.0 - 0.006) / below);
        let (name, scale) = widgets::fit_line(&crate::ui::names::recipe(r.name, language), size, room);
        let ink = if ready { widgets::ink::text() } else { widgets::ink::faded() };
        p.label_left(Rect::new(picture.x1, rect.y0, rect.x1, rect.y1), &name, 0.012, scale, ink);
        p.label_left(Rect::new(rect.x1 - count_width - 0.012, rect.y0, rect.x1, rect.y1), &count, 0.0, widgets::size::note(), widgets::ink::faded());
    }

    // ---- the card ----
    let shown = hovered.or(chosen);
    let card = card_rect();
    p.well(card, p.theme().tray);
    // Something is always shown once anything can be made: `chosen` is
    // `card_recipe` already, which falls back to the first on the list.
    let Some(index) = shown else { return };
    let Some(r) = RECIPES.get(index) else { return };
    let pad = 0.015;
    let big = 0.090;
    let picture = Rect::new(card.x0 + pad, card.y1 - pad - big, card.x0 + pad + big, card.y1 - pad);
    item_picture(p, picture, layers, r.output.0, [1.0; 4]);
    let room = card.x1 - picture.x1 - pad * 2.0;
    let (name, scale) = widgets::fit_line(&crate::ui::names::recipe(r.name, language), crate::ui::style::size(crate::ui::style::Text::Heading), room);
    p.text(&name, picture.x1 + pad, picture.y1 - 0.004, scale, widgets::ink::accent());
    let made = format!("x{}", r.output.1);
    p.text(&made, picture.x1 + pad, picture.y1 - 0.012 - widgets::cell_height(scale), widgets::size::note(), widgets::ink::faded());
    // What it needs, a line an ingredient: the picture, the name, and
    // have / need in the colour of whether there is enough.
    let mut y = picture.y0 - 0.014;
    let buttons_top = card_button_rect(crate::ui::split_bar::Choice::One).y1 + 0.012;
    // Closer together, never fewer: a recipe of five makings on a card
    // sized for three draws its lines at three fifths of the pitch rather
    // than leaving the last two off -- a card that hides what it needs is
    // a card that lies about why MAKE is dead.
    let line = (widgets::line_height(widgets::size::note()).max(0.040)).min((y - buttons_top) / r.inputs.len().max(1) as f32);
    // ...and the letters with them, so two lines never print into each
    // other.
    let note = widgets::size::note().min(line / widgets::line_height(1.0));
    for &(block, amount) in r.inputs.iter() {
        let have = inventory.count(block);
        let icon = Rect::new(card.x0 + pad, y - line + 0.004, card.x0 + pad + line - 0.008, y - 0.004);
        item_picture(p, icon, layers, block, [1.0; 4]);
        let tally = format!("{have}/{amount}");
        let tally_width = widgets::ink_width(&tally, note);
        let enough = have >= amount;
        let row = Rect::new(icon.x1, y - line, card.x1 - pad, y);
        let (ingredient, s) =
            widgets::fit_line(&crate::ui::names::block(block, language), note, row.width() - tally_width - 0.03);
        p.label_left(row, &ingredient, 0.010, s, widgets::ink::text());
        p.label_left(
            Rect::new(row.x1 - tally_width, row.y0, row.x1, row.y1),
            &tally,
            0.0,
            note,
            if enough { widgets::ink::good() } else { widgets::ink::danger() },
        );
        y -= line;
    }
    // MAKE in the accent and MAKE ALL beside it, live only when it can be
    // made here and now.
    let ready = feasibility(inventory, r, heat).is_ready();
    for choice in [crate::ui::split_bar::Choice::One, crate::ui::split_bar::Choice::All] {
        let rect = card_button_rect(choice);
        let hovered = cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let press = if hovered { widgets::Press::Hovered } else { widgets::Press::Idle };
        let label = language.text(if choice == crate::ui::split_bar::Choice::All { Msg::MakeAll } else { Msg::Make });
        if choice == crate::ui::split_bar::Choice::One {
            p.primary(rect, label, press, ready);
        } else {
            p.pressable(rect, label, press, ready);
        }
    }
}

/// The pack's squares and the belt, as one block: its width and height.
fn grid_size() -> (f32, f32) {
    let width = HOTBAR_SLOTS as f32 * PACK_CELL + (HOTBAR_SLOTS as f32 - 1.0) * PACK_GAP;
    let rows = STORAGE_ROWS + 1;
    let height = rows as f32 * PACK_CELL + (rows as f32 - 2.0) * PACK_GAP + PACK_SPLIT;
    (width, height)
}

/// Where the columns' captions -- WORN, CRAFTING -- stand: a hair above
/// the squares rather than on them. Sat at `caption_top_over(grid_top())`
/// their feet nearly touched the squares' frames, and the owner asked for
/// them "на пару пикселей вверх" -- a couple of pixels, not the top of the
/// band (that was tried, and was too far from what they name).
const CAPTION_LIFT: f32 = 0.008;

fn caption_top(scale: f32) -> f32 {
    widgets::caption_top_over(grid_top(), scale) + CAPTION_LIFT - phone_nudge()
}

/// How far a phone sets the words of the row of tabs and the captions
/// under it lower than a desktop: one dp, at the size a phone draws the
/// pack (`widgets::Layout::physical`, which puts `AUTHORED_UNIT_DP` dp
/// under a unit) -- three pixels on the owner's phone and two on a
/// 720-line one.
///
/// **The owner's words, looking at the new making page on his phone:
/// «текст "создание" или другие текста в этом месте на 3 пикселя вниз
/// сделай».** Words only: the tabs and everything pressed keep their
/// rectangles, so what is hit is still exactly what is drawn. On a
/// desktop it is nothing, and the owner's earlier "a couple of pixels
/// up" for the captions there (`CAPTION_LIFT`) stands.
fn phone_nudge() -> f32 {
    if phone() {
        1.0 / widgets::AUTHORED_UNIT_DP
    } else {
        0.0
    }
}

/// The top of the captions' band: under the tabs.
fn content_top() -> f32 {
    tab_row().y0 - TAB_AIR
}

/// The room a page that is not the pack's squares has: the three
/// columns' band, under the captions to the panel's floor.
pub fn content_band() -> Rect {
    let panel = panel_rect();
    // On a phone RECIPES and MAP stand on the making page alone, so no
    // other page gives up the strip for them.
    let strip = if phone() { 0.0 } else { journal_strip() };
    Rect::new(content_left(), panel.y0 + PANEL_PAD + strip, panel.x1 - PANEL_PAD, content_top())
}

/// Where each worn square is: round the figure, at the part it dresses.
/// The head, the chest, the legs and the feet down its left side, level
/// with the parts; the rucksack on its right, on the back.
pub fn equipment_rect(slot: usize) -> Rect {
    use primitive_shared::equipment::Slot;
    let figure = mannequin_rect();
    let at = |x0: f32, centre_y: f32| {
        let y = centre_y.clamp(figure.y0 + PACK_CELL / 2.0, figure.y1 - PACK_CELL / 2.0);
        Rect::new(x0, y - PACK_CELL / 2.0, x0 + PACK_CELL, y + PACK_CELL / 2.0)
    };
    let left = content_left();
    let right = content_left() + body_column_width() - PACK_CELL;
    let height = figure.height();
    match Slot::from_index(slot) {
        Some(Slot::Head) => at(left, figure.y1 - PACK_CELL / 2.0),
        Some(Slot::Chest) => at(left, figure.y1 - height * 0.36),
        Some(Slot::Legs) => at(left, figure.y1 - height * 0.62),
        Some(Slot::Feet) => at(left, figure.y0 + PACK_CELL / 2.0),
        Some(Slot::Back) => at(right, figure.y1 - height * 0.36),
        None => at(right, figure.y0 + PACK_CELL / 2.0),
    }
}

/// The figure: between the squares, as tall as the pack's squares and
/// the belt.
pub fn mannequin_rect() -> Rect {
    let left = content_left() + PACK_CELL + FIGURE_GAP;
    Rect::new(left, grid_top() - grid_size().1, left + figure_width(), grid_top())
}

pub fn body_part_at(cursor: (f32, f32)) -> Option<Part> {
    crate::ui::mannequin::part_at(mannequin_rect(), cursor)
}

pub fn equipment_at(cursor: (f32, f32)) -> Option<usize> {
    (0..primitive_shared::equipment::SLOTS).find(|&slot| equipment_rect(slot).contains(cursor.0, cursor.1))
}

/// Where a place of the pack's grid is: the storage rows from the top,
/// and the belt -- places `0..HOTBAR_SLOTS` -- as a row of its own under
/// them, a split's air apart.
pub fn slot_rect(slot: usize) -> Rect {
    let left = grid_left();
    let top = grid_top();
    let (column, row_from_top, extra) = if slot < HOTBAR_SLOTS {
        (slot, STORAGE_ROWS, PACK_SPLIT - PACK_GAP)
    } else {
        let storage = slot - HOTBAR_SLOTS;
        (storage % HOTBAR_SLOTS, storage / HOTBAR_SLOTS, 0.0)
    };
    let x0 = left + column as f32 * (PACK_CELL + PACK_GAP);
    let y1 = top - row_from_top as f32 * (PACK_CELL + PACK_GAP) - extra;
    Rect::new(x0, y1 - PACK_CELL, x0 + PACK_CELL, y1)
}

pub fn slot_place_at(cursor: (f32, f32)) -> Option<usize> {
    (0..SLOTS).find(|&slot| slot_rect(slot).contains(cursor.0, cursor.1))
}

#[cfg(test)]
#[path = "inventory_screen_tests.rs"]
mod tests;


#[cfg(test)]
#[path = "inventory_screen_touch_layout_tests.rs"]
mod touch_layout_tests;
