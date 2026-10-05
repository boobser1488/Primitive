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
/// Room at the top of the panel for the title. Named, because "why is
/// there a gap" is exactly the question a bare number in a `Rect::new`
/// never answers.
///
/// **A number again, and the smallest one that holds a line of text.**
/// It was sized by the way out -- an `X` at the band's left end, floored
/// to a finger -- and then by the tidy button that replaced the `X`, so
/// on a phone the band was 0.198: a finger-tall plate in the top corner,
/// the title floating in the middle of the emptiness under it, and the
/// rule under *that*. Both of those controls are gone (see
/// `Intent::Close` and the note under `tab_band` for the tidy button),
/// and what a header band holds now is a title, which is
/// `widgets::title_band()` and nothing else.
///
/// The same on a phone as on a desktop, which is the point: nothing in
/// it is pressed, so nothing in it has to be a finger tall, and a band
/// that grew for a phone was a band that took a row of slots off the
/// screen the phone had least room on.
///
/// A function now, because the title's size is the style sheet's and the
/// sheet is read at run time; the band is *derived* from the title rather
/// than checked against it, so it cannot be shallower than it.
///
/// **On glass it is a finger deep again, and this time it is free.** The
/// band holds RECIPES and MAP now ([`journal_button_rect`]), which are
/// pressed, and a pressed thing is a finger tall on a phone: 0.217 deep
/// against the title's 0.110. The panel grows about its middle, so its
/// half-height is the larger of its top (content and band, 0.479 now) and
/// its bottom (content and footer, 0.412) -- and on a phone neither is
/// what decides how big the pack is drawn. Every centred screen grows by
/// one number measured against the pack's width and *a chest's* height
/// (`widgets::screen_extent`), and the chest is 0.75 tall: the pack is
/// drawn at that shared growth, 1.25, before and after, on both phones
/// at every interface size. `the_journal_buttons_cost_a_phone_none_of_the_pack`
/// holds that. On a desktop the buttons are the title's own height and
/// the band is exactly what it was.
fn header_height() -> f32 {
    widgets::title_band().max(
        widgets::PANEL_BORDER + JOURNAL_BUTTON_AIR * 2.0 + journal_button_height() + widgets::RULE_THICKNESS,
    )
}
/// Room under the grid for the one line of readout, and nothing else.
///
/// It used to be three times this: four lines of control hints -- every
/// gesture the screen understands, spelled out permanently -- and then
/// two lines of numbers under them. They cost a third of the panel's
/// height to say what a player reads once, and the panel is a window
/// over the world.
///
/// A test measures the line that is left against this, because the
/// first guess at it was too small and put the readout through the
/// bottom edge of the panel.
const FOOTER_HEIGHT: f32 = 0.150;
/// How far the readout's baseline sits above the panel's floor.
const FOOTER_MARGIN: f32 = 0.028;

/// The plate a stack count sits on, so a white number over a pale block
/// texture is still readable.
/// How far the count's shadow is offset, and what colour it is.
const COUNT_SHADOW: f32 = 0.0034;
const COUNT_DARK: [f32; 4] = [0.13, 0.13, 0.13, 1.0];
const COUNT_TEXT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// A stack at the slot limit is worth pointing out: it is the reason
/// the next pickup will claim another slot.
const COUNT_FULL: [f32; 4] = [1.0, 0.80, 0.35, 1.0];

/// A recipe the player cannot run: the cell is drawn as any other and
/// then veiled, rather than being given a colour scheme of its own.
///
/// The veil is over the *whole* cell, icon included, so an unavailable
/// recipe recedes as one thing. Dimming the icon alone leaves a bright
/// frame around a grey picture, which reads as a slot with a problem
/// rather than as a recipe that is not yet possible.
const RECIPE_VEIL: [f32; 4] = [0.04, 0.045, 0.06, 0.62];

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

    /// The bar a recipe a finger has read comes with: make one, or as
    /// many as the pack allows -- the right click, which a finger has no
    /// other way to make.
    fn recipe_bar(&self, recipe: usize, inventory: &Inventory) -> Option<crate::ui::split_bar::Bar> {
        use crate::ui::split_bar::{Bar, Choice};
        if !self.touch || self.held.is_some() {
            return None;
        }
        let offered = offered(inventory);
        let scroll = visible_scroll(self.recipe_scroll, offered.len());
        let place = offered.iter().position(|&index| index == recipe)?;
        if place < scroll || place >= scroll + visible_recipes() {
            return None;
        }
        Some(Bar::lay_out_row(recipe_rect(place, scroll), page_bounds(), &[Choice::One, Choice::All]))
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
    /// Bounded by the whole table rather than by what is on offer: the
    /// offered list shrinks as the pack empties, and a scroll position
    /// clamped against it would silently walk back to the top every time
    /// a recipe stopped being possible. What is drawn is clamped instead,
    /// at the moment of drawing -- see `visible_scroll`.
    pub fn scroll_recipes(&mut self, rows: i32) {
        let last = primitive_shared::crafting::RECIPES
            .len()
            .saturating_sub(visible_recipes());
        self.recipe_scroll = (self.recipe_scroll as i32 + rows).clamp(0, last as i32) as usize;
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
        let chosen = self.chosen.take();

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
        if let Some(recipe) = chosen {
            if let Some(bar) = self.recipe_bar(recipe, inventory) {
                if bar.covers(cursor) {
                    use crate::ui::split_bar::Choice;
                    // Still read: a second batch is one more tap.
                    self.chosen = Some(recipe);
                    return match bar.at(cursor) {
                        Some(Choice::One) => Some(Intent::Craft { index: recipe, times: 1 }),
                        Some(Choice::All) => Some(Intent::Craft { index: recipe, times: CRAFT_MANY }),
                        _ => None,
                    };
                }
            }
        }

        // **RECIPES and MAP, before anything on a page**, for the tabs'
        // reason below: the title band is outside every grid. On every
        // page, because the band is drawn over every page.
        if let Some(page) = journal_button_at(cursor, primitive_shared::trail::carries_map(inventory)) {
            self.release();
            return Some(Intent::Journal(page));
        }

        // **The tabs, before anything on a page.** A click that reached
        // the pages first would find the page's own "outside the grid,
        // cancel" arm -- the rail is outside every grid -- and the tabs
        // would never answer.
        if let Some(index) = tab_at(cursor) {
            let wanted = ALL_TABS[index];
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
        if let Some(recipe) = recipe_at(cursor, self.recipe_scroll, inventory) {
            self.release();
            // A finger reads first; see `set_touch`. Kept by recipe, not
            // by cell, so a list that shifts under the thumb after a craft
            // cannot turn "the same place" into a different recipe.
            self.chosen = Some(recipe);
            if self.touch && chosen != Some(recipe) {
                return None;
            }
            return Some(Intent::Craft {
                index: recipe,
                times: match button {
                    Button::Left => 1,
                    Button::Right => CRAFT_MANY,
                },
            });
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
        p.panel_header(page_rect(), language.text(self.title()), header_height(), 0.0);
        let carries_map = primitive_shared::trail::carries_map(inventory);
        for page in JOURNAL_PAGES {
            if let Some(rect) = journal_button_rect(page, carries_map) {
                let hovered = self.cursor.is_some_and(|(x, y)| rect.contains(x, y));
                p.button(rect, language.text(journal_button_label(page)), hovered, true);
            }
        }
        tab_rail(&mut p, layers, self.tab, self.cursor, inventory.backpack_open(), language);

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

        // The trays, before anything that stands in them. See the note
        // over `pack_tray` for what this screen looked like without them
        // and why the answer could not be "more space between the
        // columns".
        for tray in [pack_tray(), recipe_tray()] {
            p.well(tray, p.theme().tray);
        }

        crafting_panel(
            &mut p,
            layers,
            inventory,
            self.cursor.and_then(|c| recipe_at(c, self.recipe_scroll, inventory)),
            self.recipe_scroll,
            language,
            self.heat,
        );
        // A strip behind the hotbar row, so the ten slots that are on
        // screen during play are visibly the same ten.
        //
        // **The strip is the whole label now.** There used to be three
        // words on this screen -- the title said PACK, a second PACK sat
        // over the first row of the pile, and BELT sat under the strip
        // -- and the first two were the same word twice. The third was
        // labelling something the player looks at during every minute of
        // play: the bar at the bottom of the screen, drawn here in the
        // same place, at the same size, with a box round it. A caption
        // under it says nothing the box has not already said.
        p.slab(belt_strip(), p.theme().button);
        // **After the strip, not before it.** The gap this line is drawn
        // in is exactly the margin the belt strip keeps on its left, so a
        // line drawn first is a line the strip paints over for the
        // bottom quarter of its length -- and a rule that stops three
        // quarters of the way down reads as a mistake rather than as a
        // boundary. Over the strip, the belt visibly begins at the line,
        // which is the truth: everything right of it is the pack.
        p.quad(body_divider(), p.theme().dark);

        // ---- what the player has on ----
        //
        // Drawn before the pack, so a garment being dragged out of a
        // square passes over the pack rather than under it.
        let over_body = self.cursor.and_then(equipment_at);
        // A heading, level with the one over the recipes and for the
        // same reason: three columns with a word over two of them reads
        // as a mistake, and the fourth square is not obviously a body
        // part without one.
        {
            let top = equipment_rect(0);
            let text = language.text(Msg::Worn);
            // Room to run on over the pack's first two columns, which carry
            // no caption of their own: the squares under it are one slot
            // wide, and no language names them that briefly.
            let room = slot_rect(HOTBAR_SLOTS + 1).x1 - top.x0;
            let scale = widgets::fitted_scale(text, widgets::size::caption(), room, 0.7);
            p.text(text, top.x0, widgets::caption_top_over(top.y1, scale), scale, widgets::ink::faded());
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
            let text = language.text(Msg::Wounds);
            // No further than the squares' own caption beside it.
            let room = equipment_rect(0).x0 - figure.x0 - 0.012;
            let scale = widgets::fitted_scale(text, widgets::size::caption(), room, 0.7);
            p.text(text, figure.x0, widgets::caption_top_over(figure.y1, scale), scale, widgets::ink::faded());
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
        let wanted = self
            .cursor
            .and_then(|c| recipe_at(c, self.recipe_scroll, inventory))
            .and_then(primitive_shared::crafting::recipe);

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
        // Under the belt, in the space the grid used to be centred in.
        // It is a readout *about the pack*, so it belongs in the pack's
        // column rather than in a footer under both of them.
        //
        // No rule above it any more: a line drawn the whole width of the
        // panel to separate one row of text from the grid over it was
        // furniture around furniture.
        // **Measured from the panel's own floor, not from the belt.**
        // Placed by eye under the belt it was a fixed offset that had to
        // be right for a footer whose height had since changed twice --
        // and the tails of "y" and "%" were being cut off by the bottom
        // bevel. A line's own height plus a margin above the floor
        // cannot be cut by it.
        let baseline = panel.y0 + widgets::cell_height(widgets::size::body()) + FOOTER_MARGIN;
        p.text(&summary, grid_left(), baseline, widgets::size::body(), colour);

        // A finger's bar, over the page it is about. See `ui::split_bar`.
        if let (Some(bar), Some(from)) = (self.split_bar(inventory), self.held) {
            let count = inventory.count_in(from);
            let caption = inventory
                .block_in(from)
                .map(|block| crate::ui::names::stack_line(block, count, language))
                .unwrap_or_default();
            bar.draw(&mut p, &caption, Some((self.portion, count)), self.cursor, language);
        } else if let Some(recipe) = self.chosen {
            if let Some(bar) = self.recipe_bar(recipe, inventory) {
                let name = primitive_shared::crafting::RECIPES
                    .get(recipe)
                    .map(|r| crate::ui::names::recipe(r.name, language).into_owned())
                    .unwrap_or_default();
                bar.draw(&mut p, &name, None, self.cursor, language);
            }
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
            hover_note(p, cursor, language.text(ALL_TABS[index].label()), note_bounds());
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
    let left = grid_left() - body_column_width();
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

/// Draws the rail and the four tabs in it.
///
/// **Which page is showing is said three ways at once**, because it is
/// the one thing on this screen a glance has to get right: the showing
/// tab is lit where the others sit back, it is open on the right so it
/// runs on into the page it opened (`ui/rail_on.png`), and its word is
/// in the accent -- the one colour on the panel that is not grey. Shape
/// and light survive a phone in daylight; the colour is for everyone
/// else.
fn tab_rail(
    p: &mut Painter,
    layers: &FaceLayers,
    showing: Tab,
    cursor: Option<(f32, f32)>,
    backpack_on: bool,
    language: Language,
) {
    // The recess first: the dark strip of the sketch, a well the tabs
    // stand in, the whole height of the panel.
    p.well(rail_rect(), p.theme().well);
    // No words on a bare rail: the page's name is in the title instead,
    // and a tab's name comes up under the pointer. See `rail_note`.
    let (scale, words) = match rail() {
        Rail::Worded => rail_label(language),
        Rail::Bare => (widgets::size::note(), Default::default()),
    };
    for (index, tab) in ALL_TABS.iter().copied().enumerate() {
        let rect = tab_rect(index);
        // The rucksack page exists only while a rucksack is worn. Drawn
        // greyed rather than hidden, because a rail that lost a tab
        // would move the rest of them -- and a control that moves when
        // the player takes their pack off is a control they have to find
        // again.
        let enabled = tab != Tab::Backpack || backpack_on;
        let hovered = cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let ink = p.rail_tab(rect, tab == showing, hovered, enabled);
        let (icon, pens) = tab_contents(index, scale, &words[index]);
        // A greyed tab's picture is the empty body square's ghost: the
        // same faint grey that says "a rucksack goes here" on the figure.
        let tint = if enabled { [1.0; 4] } else { GHOST };
        textured(p, icon, icon_layer(layers, tab_icon(tab)), tint);
        for (line, (x, top)) in words[index].iter().zip(pens) {
            p.text(line, x, top, scale, ink);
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
/// The wash that marks a slot the pointer is over, the one a stack was
/// picked up from, and one holding an ingredient of the recipe under the
/// cursor. Drawn inside the well, over the stone but under the icon.
const HIGHLIGHT_HOVER: [f32; 4] = [1.0, 1.0, 1.0, 0.35];
const HIGHLIGHT_SOURCE: [f32; 4] = [1.0, 0.85, 0.35, 0.45];
const HIGHLIGHT_INGREDIENT: [f32; 4] = [0.55, 0.85, 1.0, 0.30];
/// ...and a square nothing in hand may go into: hatched rather than
/// dimmed. A dimmed cell in a wall of cells reads as an empty one, which
/// is the opposite of what it has to say.
const HIGHLIGHT_BARRED: [f32; 4] = [0.30, 0.26, 0.24, 0.55];

/// The same three, as the skin's overlays carry them.
///
/// **Full alpha, because the picture has the alpha in it.** An overlay
/// drawn out of `ui/slot_hover.png` is transparent everywhere it has
/// nothing to say; multiplying that by a wash's own alpha as well would
/// make the mark half of the half it already is. The colours are the
/// washes' own, at their own strength.
const HIGHLIGHT_HOVER_GLOW: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const HIGHLIGHT_SOURCE_RING: [f32; 4] = [1.0, 0.85, 0.35, 1.0];
const HIGHLIGHT_INGREDIENT_RING: [f32; 4] = [0.55, 0.85, 1.0, 1.0];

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

pub(crate) fn draw_slot(
    p: &mut Painter,
    cell: Rect,
    layers: &FaceLayers,
    block: Option<primitive_shared::types::BlockId>,
    count: u32,
    edge: SlotEdge,
) {
    draw_slot_full(p, cell, layers, block, count, edge, None, None, None)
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
        SlotEdge::Source => {
            if !p.cell_mark(cell, widgets::Piece::SlotSelected, HIGHLIGHT_SOURCE_RING) {
                p.quad(inset(cell), HIGHLIGHT_SOURCE);
            }
        }
        SlotEdge::Hovered => {
            if !p.cell_mark(cell, widgets::Piece::SlotHover, HIGHLIGHT_HOVER_GLOW) {
                p.quad(inset(cell), HIGHLIGHT_HOVER);
            }
        }
        SlotEdge::Ingredient => {
            if !p.cell_mark(cell, widgets::Piece::SlotSelected, HIGHLIGHT_INGREDIENT_RING) {
                p.quad(inset(cell), HIGHLIGHT_INGREDIENT);
            }
        }
        SlotEdge::Barred => {
            if !p.cell_mark(cell, widgets::Piece::SlotBlocked, HIGHLIGHT_BARRED) {
                p.quad(inset(cell), HIGHLIGHT_BARRED);
            }
        }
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

/// How many recipes stand side by side.
///
/// **Crafting is a grid of the same cells the pack is.** It used to be
/// a column of wide rows, each one a sentence in pictures -- name,
/// count, `stone + stone -> wall` -- and beside a grid of forty square
/// slots it read as a second screen borrowed from somewhere else. The
/// eye had to learn two ways of looking at the same window.
///
/// A recipe is a thing you can have, drawn the way everything else you
/// can have is drawn: one cell, the picture of what it makes, and how
/// many of them. What it *costs* is a question about one recipe at a
/// time, so it is answered one recipe at a time -- by the tooltip, and
/// by the pack lighting up the slots it would spend. Both of those were
/// already there; the row was spending width to say permanently what
/// they say on demand.
///
/// **Four.** It was seven, and five before that. Seven was chosen when
/// the grid showed every recipe in the game and "all of it at once, with
/// no scrolling" was worth two columns of width. That stopped being the
/// question when the grid began showing only what the pack can make
/// (`offered`): a list of what is possible right now is short, and when it
/// is not, it scrolls with a bar that says so.
///
/// What the three columns bought is the body. This screen fits a square
/// window with four thousandths of width to spare
/// (`the_whole_screen_fits_a_square_window`), so a figure a third of a
/// unit wide could come from nowhere else -- and a figure whose arm is
/// narrower than two thirds of a slot is a drop target a thumb misses.
/// Four by four is sixteen things makeable at once before the bar appears.
const RECIPE_COLUMNS: usize = 4;


/// Width of the recipe block: the same cells and the same gaps as the
/// pack, so the two grids line up rather than merely sit next to each
/// other.
fn recipe_grid_width() -> f32 {
    RECIPE_COLUMNS as f32 * CELL + (RECIPE_COLUMNS as f32 - 1.0) * GAP
}

/// Where a recipe cell sits.
///
/// Filled left to right and then down, from the top of the content band.
///
/// **`place` is a position on screen, not a recipe id.** The two used to
/// be the same number, and stopped being when the grid started showing
/// only what the player can actually make: what sits in the third cell
/// depends on what is in the pack. The recipe's identity on the wire is
/// still its index in `RECIPES`, and `offered` is the one place the two
/// are translated -- see there for why the ordering underneath never
/// reshuffles.
pub fn recipe_rect(place: usize, scroll: usize) -> Rect {
    let place = place.saturating_sub(scroll);
    let column = place % RECIPE_COLUMNS;
    let row = place / RECIPE_COLUMNS;
    let x0 = recipe_left() + column as f32 * (CELL + GAP);
    // Level with the first row of the pack: two grids of the same cell
    // whose rows do not line up look like a mistake, and this is the
    // one line that keeps them honest.
    let y1 = grid_top() - row as f32 * (CELL + GAP);
    Rect::new(x0, y1 - CELL, x0 + CELL, y1)
}

/// Rows of recipes on screen at once.
///
/// **A number, and it used to be "however many rows the pack has".**
/// That read as elegant -- one height for both columns, nothing to keep
/// in step -- and it was a coupling with nothing behind it: the pack was
/// then halved (`inventory::STORAGE_ROWS`), and halving how much a
/// player can carry silently halved how many recipes they can see. Nine
/// offered rows into eight cells, found by a test rather than by
/// anybody's judgement.
///
/// Five, which is what the body column needs
/// (`equipment_column_height`) -- so the two tall columns are exactly
/// the same height and the band they share is the height of both.
const RECIPE_ROWS: usize = 5;

/// How many recipes are on screen at once.
pub fn visible_recipes() -> usize {
    RECIPE_ROWS * RECIPE_COLUMNS
}

/// The recipes worth showing, in table order, as indices into `RECIPES`.
///
/// **Only what the player can actually make.** The grid used to show
/// every recipe in the game with the impossible ones veiled over, which
/// is a list that grows with the game and is mostly grey: a player
/// hunting for what to do next reads twenty-five cells to find the three
/// that mean anything. Now the twenty-two that need something they have
/// not got are simply not there, and the crafting block is a list of
/// what is possible right now -- which is the question being asked when
/// someone opens it.
///
/// Judged on ingredients, not on room in the pack. A recipe you have the
/// materials for but nowhere to put the result is a recipe you can make
/// in a moment, by dropping one thing; one whose ingredients you have
/// never seen is a different kind of absent. So `NoRoom` stays on screen
/// and says so, and only `MissingIngredients` is hidden.
///
/// Table order is kept. What is on offer changes as the pack does --
/// there is no way round that, it is the point -- but two recipes never
/// swap places with each other, so a thing that was left of another is
/// still left of it the next time both are available.
pub fn offered(inventory: &Inventory) -> Vec<usize> {
    use primitive_shared::crafting::{has_ingredients, RECIPES};
    // **The ingredients, not the verdict.** `feasibility` reports the
    // station before it counts anything, so filtering on it made this
    // list depend on whether the player happened to be standing at a
    // fire: empty-handed in a field offered every metal recipe in the
    // game, and lighting a fire made them all disappear. What belongs on
    // the list is what the player has the makings of; whether they are
    // somewhere they can do it is what the row itself says.
    RECIPES
        .iter()
        .enumerate()
        // **Hands only.** What a fire makes is made *in* the fire now:
        // you open a hearth, load it and let it work (see
        // `primitive_shared::hearth`). Leaving those rows here would
        // offer a player a smelt this screen can no longer run, and the
        // server would refuse it with nothing on screen to explain why.
        //
        // A workshop row is not a fire's and stays: it is made from the pack
        // like a hand row, and the row itself says "needs a workbench" when
        // there is none within reach -- the same reason the list does not
        // hide a row for the lack of a fire, above.
        .filter(|(_, recipe)| !recipe.station.is_hearth() && has_ingredients(inventory, recipe))
        .map(|(index, _)| index)
        .collect()
}

/// Where the window onto the offered list actually starts.
///
/// The stored scroll position is bounded by the whole recipe table, not
/// by the shorter list of what can be made right now -- otherwise using
/// up an ingredient would drag the view back up the page under the
/// player's hand. Clamping here instead means the position survives the
/// list getting shorter and comes back when it grows again.
fn visible_scroll(scroll: usize, offered: usize) -> usize {
    scroll.min(offered.saturating_sub(visible_recipes()))
}

/// Whether the offered list is longer than the window on it.
fn recipes_overflow(offered: usize) -> bool {
    offered > visible_recipes()
}

/// Left edge of the slot grid.
fn grid_left() -> f32 {
    let (grid_width, _) = grid_size();
    // The whole screen is three columns now -- the body, the pack, the
    // recipes -- and the middle of it is what gets centred. The body
    // column shifts the other two right by exactly its own width, which
    // is what keeps the panel symmetrical about the screen rather than
    // symmetrical about the pack with a strip hanging off the side. The
    // rail left of the body is the same argument once more.
    -(grid_width + COLUMN_GAP + recipe_grid_width()) / 2.0
        + body_column_width() / 2.0
        + rail_share() / 2.0
}

/// How much the body takes up: the figure, the four squares beside it,
/// and the gaps after each.
///
/// Named, because it appears in two places -- the grid's own offset and
/// the panel's left edge -- and two copies of a four-term sum are two
/// places to forget the term that was added last, which is how a figure
/// ends up hanging off the panel.
fn body_column_width() -> f32 {
    MANNEQUIN_WIDTH + MANNEQUIN_GAP + CELL + EQUIPMENT_GAP
}

/// Left edge of the recipe block.
fn recipe_left() -> f32 {
    let (grid_width, _) = grid_size();
    grid_left() + grid_width + COLUMN_GAP
}

/// Top of both grids: the pack's first row and the first row of
/// recipes start here.
fn grid_top() -> f32 {
    content_top() - GRID_LABEL
}

// ---- two trays and a score line ----
//
// **The screen is three things and looked like one.** The body squares,
// the pack and the recipes are three different kinds of place -- one you
// drop a garment on, one you rummage in, one you read -- and they were
// drawn as thirty-nine identical wells on one flat slab, told apart by
// the width of the gap between them. That gap is 0.011 inside a grid and
// 0.012 between the pack and the body column: a thousandth of a screen,
// under a pixel at the size this is drawn. So the body column read as a
// fifth column of the pack, and the only thing saying otherwise was a
// four-letter caption in the quiet ink.
//
// The obvious fix -- widen the gaps -- is not available. The panel is
// 1.995 wide and the window it has to fit is 2.0 across at its worst
// (see `the_whole_screen_fits_a_square_window`), so there are four
// thousandths of width in the whole screen and no more.
//
// What costs no width is depth: a group stands in a shallow tray cut
// into the stone, and the tray runs up far enough to carry the group's
// own caption, so a word belongs visibly to the thing under it.
//
// **Two trays, not three, and that is the width talking.** A tray needs
// `TRAY_PAD` on each side of what it holds, so two of them side by side
// need 0.024 between the columns; there is 0.012 between the body and
// the pack and there is nowhere to get the other twelve thousandths
// from. Tried and rejected: pads of 0.006, which is under one bevel, so
// the tray's own edge would be drawn through the squares it was framing.
//
// So the seam that has 0.030 to spend gets the tray edge -- the pack
// against the recipes, which is also the bigger of the two distinctions:
// things you have against things you could make. The seam that has 0.012
// gets a line scored into the tray floor between the body squares and
// the pack ([`body_divider`]), which needs no room at all because it is
// drawn *in* the gap that is already there.

/// How far a tray stands out past the cells in it.
///
/// The same as the gap between two slots plus a bevel, so the border
/// round a group is visibly wider than the gap inside it. That
/// difference is the whole message.
pub(crate) const TRAY_PAD: f32 = 0.012;

/// The tray under the body squares and the pack, captions included.
///
/// Its floor is the belt strip's, not the bottom row's: the strip is a
/// raised slab sitting *in* this tray, and a tray that stopped at the
/// slots would have the belt hanging over its edge.
fn pack_tray() -> Rect {
    Rect::new(
        // From the figure, which is the body column's left edge: the
        // figure, the squares and the pack are all things *on* the player.
        mannequin_rect().x0 - TRAY_PAD,
        // **The lower of the belt and the last worn square**, which used
        // to be simply the belt. With four squares beside a four-row
        // pack the two ended level and the distinction did not exist;
        // there are five squares now and two rows, so the body column
        // reaches a third of a screen below the belt and a tray cut to
        // the belt would have the feet and the back hanging over its
        // edge.
        belt_strip().y0.min(equipment_rect(primitive_shared::equipment::SLOTS - 1).y0) - TRAY_PAD,
        slot_rect(SLOTS - 1).x1 + TRAY_PAD,
        content_top(),
    )
}

/// The line scored between the body squares and the pack.
///
/// Exactly the gap that is already between them, floor to ceiling of the
/// tray they share. It costs no width -- which is the whole reason it is
/// a line and not a second tray -- and what it has to say is small:
/// dropping a tunic on a square to the left of this line puts it on, and
/// dropping it to the right of it puts it away.
fn body_divider() -> Rect {
    let tray = pack_tray();
    Rect::new(
        equipment_rect(0).x1,
        tray.y0 + widgets::BEVEL,
        slot_rect(HOTBAR_SLOTS).x0,
        tray.y1 - widgets::BEVEL,
    )
}

/// The tray under the recipe block.
///
/// Wider on the right than on the left, because the scroll track is
/// drawn out there (see `crafting_panel`) and a groove hanging half off
/// the edge of the tray it belongs to is the sort of detail that reads
/// as a mistake without anybody being able to say what.
fn recipe_tray() -> Rect {
    Rect::new(
        recipe_left() - TRAY_PAD,
        // **Down to the pack tray's floor**, not to the last row of
        // recipes. The pack has a gap before its belt and the recipes have
        // none, so a tray cut to its own cells stopped three hundredths
        // short of the one beside it -- two trays side by side with two
        // floors, which is the one thing a row of trays must not look
        // like. The lower of the two, in case the recipe block is ever the
        // taller.
        (grid_top() - recipes_height() - TRAY_PAD).min(pack_tray().y0),
        recipe_left() + recipe_grid_width() + 0.022,
        content_top(),
    )
}

/// The raised strip the ten in-hand slots are cut into.
fn belt_strip() -> Rect {
    let first = slot_rect(0);
    let last = slot_rect(HOTBAR_SLOTS - 1);
    Rect::new(
        first.x0 - 0.012,
        first.y0 - 0.012,
        last.x1 + 0.012,
        last.y1 + 0.012,
    )
}

/// The whole screen's extent, panel padding included: the rail on the
/// left, then the page.
fn panel_rect() -> Rect {
    Rect::new(
        // Past the rail, which is past the body column: the figure and
        // the squares are inside the panel, and the rail is beside them
        // inside it too. See `rail_share`.
        grid_left() - body_column_width() - rail_share() - PANEL_PAD,
        -content_top() - FOOTER_HEIGHT,
        recipe_left() + recipe_grid_width() + PANEL_PAD,
        // **A title and nothing else over the page.** There was a band of
        // tabs here, between the title and the trays, a finger tall on a
        // phone; the tabs are down the side now, and the panel is that
        // much shorter -- which is where the rail's width was paid back,
        // see `rail_share`.
        content_top() + header_height(),
    )
}

/// The page's own part of the panel: everything right of the rail.
///
/// What the title band is drawn across. The band and its rule start at
/// the page rather than at the panel's edge, so the rail runs the whole
/// height of the panel beside them -- the owner's sketch, a dark strip
/// from the panel's top to its floor -- instead of the title and its
/// rule running over the top of the rail.
fn page_rect() -> Rect {
    let panel = panel_rect();
    Rect::new(content_left() - widgets::PANEL_BORDER, panel.y0, panel.x1, panel.y1)
}

// ---- the way to the book and the map ----
//
// **RECIPES and MAP are two buttons at the right of the title band**, and
// they are the whole of how a phone reaches the recipe book: the journal's
// thumb button was MAP, it was on the glass only while a map was in the
// pack, and so a player with no map -- every player, for the first hours
// -- had no way to the book at all. The owner's words were "make the
// recipes and the map simply options in the inventory menu", and the pack
// is the one screen every phone player opens on every visit.
//
// Three places were weighed:
//
// * **The rail's foot, as two more tabs.** Six tabs share the rail's
//   height, and a tab is 0.171 tall at four; at six it is 0.11, under a
//   finger (0.15) -- the rail would have to grow the panel by two fingers
//   to keep them. And they would be tabs that are not pages of this
//   screen: a tab that, pressed, takes the whole screen away is a tab
//   that lies about what it is.
// * **Pages of the pack itself**, the book and the map moved off the
//   journal. The path page went that way (`ui::ladder_screen`) and it was
//   right for it, because the path is a page to read. The map is not: it
//   is dragged in two directions and pinched, and the journal reads the
//   raw finger for it (`journal::Journal::touch`) where the pack is fed
//   taps by `touch::Pointer`. Moving it means a second owner of the pinch
//   or a pack that takes raw fingers -- a large change to the screen a
//   player touches most, for what a button gives -- and it would cost the
//   same six-tab rail as above.
// * **The title band, right of the title.** Empty since the `X` went
//   (`Intent::Close`), seen first because it is the top of the screen,
//   and where a phone puts a screen's actions. On a desktop the buttons
//   are the title's own height and cost nothing; on glass the band has
//   to be a finger deep, which the footer already nearly pays for (see
//   [`header_height`]). This is the one taken.
//
// **Buttons, not tabs**: they leave this screen, and the journal shows on
// top of the world with its own page tabs. Backing out of the journal
// comes back here (`journal::back_from_the_journal`).
//
// GIVE is not offered here: it is an operator's tool, not a player's
// knowledge, and its key opens it as it always did.

/// The journal's pages the pack offers, right to left.
///
/// **RECIPES at the right edge, always.** It is offered to every player and
/// MAP only to one carrying a map, so the one that is always there takes
/// the place that never moves; MAP appears to its left the moment a map is
/// in the pack, and RECIPES does not shift under a thumb that learned it.
pub const JOURNAL_PAGES: [crate::ui::journal::Tab; 2] =
    [crate::ui::journal::Tab::Recipes, crate::ui::journal::Tab::Map];

/// Air between a journal button and what is around it: the frame above,
/// the rule below, its neighbour and the frame's right edge.
const JOURNAL_BUTTON_AIR: f32 = 0.008;

/// How tall RECIPES and MAP are: the room a title has over its rule, on a
/// desktop, and a finger on glass.
fn journal_button_height() -> f32 {
    let room = widgets::title_band() - widgets::PANEL_BORDER - widgets::RULE_THICKNESS - JOURNAL_BUTTON_AIR * 2.0;
    widgets::tappable(room)
}

/// The word on a page's button. The journal's own tab words, so the button
/// pressed and the tab it lights are called the same thing.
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

/// How wide a page's button is: as wide as its word is in the widest
/// language, and never under a finger on glass.
///
/// **Every language at once**, for the rail's reason: a control whose
/// place depends on its word is in a different place in Polish, and MAP
/// stands where RECIPES ends.
fn journal_button_width(page: crate::ui::journal::Tab) -> f32 {
    let height = journal_button_height();
    let word = Language::ALL
        .iter()
        .map(|language| widgets::button_width_for(language.text(journal_button_label(page)), height))
        .fold(0.0, f32::max);
    // Air past the label's own padding before the finger's floor: at a
    // finger's height the word is lettered a size larger, and `КАРТА` on a
    // button exactly a finger wide ran bevel to bevel.
    widgets::tappable(word + JOURNAL_BUTTON_AIR * 4.0)
}

/// Where a page's button is drawn and pressed, or `None` when the pack
/// does not offer it: MAP with no map in the pack, GIVE ever, or a button
/// the style sheet hides.
///
/// **The one function both halves call**, drawing and hit-testing, and it
/// goes through the style sheet (`style::place_in`) so the interface
/// editor can select and move `inventory.recipes` and `inventory.map` and
/// the press follows the picture.
pub fn journal_button_rect(page: crate::ui::journal::Tab, carries_map: bool) -> Option<Rect> {
    let page_band = page_rect();
    let top = page_band.y1 - widgets::PANEL_BORDER - JOURNAL_BUTTON_AIR;
    let height = journal_button_height();
    let mut right = page_band.x1 - widgets::PANEL_BORDER - JOURNAL_BUTTON_AIR;
    for offered in JOURNAL_PAGES {
        if offered == crate::ui::journal::Tab::Map && !carries_map {
            continue;
        }
        let width = journal_button_width(offered);
        let base = Rect::new(right - width, top - height, right, top);
        if offered == page {
            return crate::ui::style::place_in("inventory", journal_button_id(page), base);
        }
        right = base.x0 - JOURNAL_BUTTON_AIR;
    }
    None
}

/// Which page's button a point is over.
pub fn journal_button_at(cursor: (f32, f32), carries_map: bool) -> Option<crate::ui::journal::Tab> {
    JOURNAL_PAGES
        .into_iter()
        .find(|&page| journal_button_rect(page, carries_map).is_some_and(|r| r.contains(cursor.0, cursor.1)))
}

/// Where the page's contents start: the body column's left edge, one
/// [`RAIL_GAP`] right of the rail.
fn content_left() -> f32 {
    grid_left() - body_column_width()
}

// ---- the rail ----
//
// **The four pages are a column of tabs down the left of the panel, the
// whole height of it.** They were a strip of four across the top, under
// the title. The owner asked for the rail with a sketch -- a dark strip
// beside a grey page, as tall as the page -- and the reasons it is the
// better shape are these:
//
// * **The pages are about different things, and a rail says so.** A
//   strip across the top of a page reads as views of *that* page; the
//   body, the pack, the rucksack and the path are four places, and a
//   column of them beside the page is the shape every program with
//   places in it uses.
// * **Room for a picture.** A tab a quarter of the panel's height and a
//   rail's width is square enough to carry an icon over its word, and
//   the icon is what an eye finds before it reads.
// * **It costs width, and the panel had height to give.** The strip was
//   a finger tall on a phone -- 0.178 of a panel 0.87 tall -- and it is
//   gone; the rail takes `rail_share` across instead. See `Rail` for
//   what the pack does on a window too narrow to pay it.
//
// Every tab the same size, whatever its label, for the strip's old
// reason: a control whose place depends on its word is in a different
// place in Polish.

/// The two shapes the rail comes in.
///
/// **Worded** is the rail as it was drawn first: a picture and the page's
/// name under it, a tab wide enough for `RUCKSACK`. **Bare** is the same
/// four tabs with the pictures alone, a finger wide and no wider -- what
/// the pack falls back to on a window that cannot hold the words.
///
/// ## Why there are two
///
/// The worded rail costs the panel 0.204 of width, and the pack is the
/// widest screen in the game: it fitted a square window with four
/// thousandths to spare before it had a rail. With one rail at one width
/// that price was paid everywhere the pack is the thing that stops the
/// interface growing -- a 4:3 or 5:4 monitor; on a phone it is the chest's
/// height that stops it, and the phone always has the words -- and since
/// every centred screen grows by one shared number
/// measured against the pack (`widgets::screen_growth`), *every* screen
/// came out eight percent smaller there, the chest included, for a rail
/// the chest does not have.
///
/// So the shared number is measured without the rail now
/// ([`content_extent`]), and the rail gives way instead:
///
/// 1. the worded rail, if the whole pack fits the window at the shared
///    growth with it;
/// 2. otherwise the bare rail -- 0.03 narrower -- and the pack at the
///    shared growth if that fits;
/// 3. otherwise the bare rail and the pack alone drawn a little smaller,
///    as small as the window needs and never smaller than that. See
///    [`grow_by`].
///
/// **The bare rail buys less than it looks.** A tab has to be a finger
/// across on glass ([`widgets::FINGER_SIDE`], 0.15) and the words only
/// needed 0.18, so the narrowing is 0.03 of the rail's 0.204: it rescues a
/// sliver of window shapes by itself, and everywhere else it is the third
/// step that does the work. Measured, not guessed, at an interface size
/// of 1.0: a 16:9 monitor has the words and the shared 1.30; a square
/// window the pictures and 0.924 (the pack filled a square window's glass
/// before it had a rail at all); 5:4 the pictures and 1.10 against 1.196;
/// 4:3 the pictures and 1.177 against 1.28. The properties are held by
/// `the_rail_is_worded_or_bare_on_every_window_and_nothing_leaves_it`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rail {
    Worded,
    Bare,
}

thread_local! {
    /// Which rail the pack is laid out with *on this thread*: the frame
    /// loop's, or a test's.
    ///
    /// **Ambient rather than a parameter, and the argument is the one
    /// `widgets::touch_layout` already makes.** Every rectangle on this
    /// screen hangs off `grid_left`, and the rail moves `grid_left` (the
    /// pack is centred with its rail); threading a `Rail` through the
    /// fifty functions that draw *and* hit-test the pack is fifty chances
    /// for the drawing half and the hit-testing half to be handed
    /// different answers -- which is the one failure this screen is not
    /// allowed. One value, set from the window before either half runs
    /// ([`lay_out_for`]), cannot disagree with itself. A thread-local and
    /// not a global so `cargo test`'s threads cannot lay out each other's
    /// packs.
    static RAIL: std::cell::Cell<Rail> = const { std::cell::Cell::new(Rail::Worded) };
}

/// The rail the pack is being laid out with.
fn rail() -> Rail {
    RAIL.with(std::cell::Cell::get)
}

/// Runs `body` with the pack laid out on `rail`, and puts back whatever
/// was there -- even if `body` panics, so a failing assertion cannot leave
/// the rest of a test thread measuring the wrong rail.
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

/// Lays the pack out for this window: what the frame loop calls before it
/// draws the pack and before it hands the pack a cursor, so the two halves
/// of every inverse pair are read off the same rail.
///
/// **A pure function of the window**, which is what keeps the rail from
/// flickering on a window dragged across the boundary: the same width and
/// the same interface size give the same rail every time, with no memory
/// of the frame before, and the worded rail is chosen on exactly the
/// windows wide enough for it -- a set that only grows as the window does
/// (`a_window_that_widens_changes_its_rail_at_most_once`).
pub fn lay_out_for(layout: crate::ui::widgets::Layout) {
    RAIL.with(|cell| cell.set(rail_for(layout)));
}

/// Which rail this window gets: the worded one wherever the whole pack
/// fits at the growth every other screen is drawn at, the bare one
/// everywhere else. See [`Rail`].
pub fn rail_for(layout: crate::ui::widgets::Layout) -> Rail {
    let shared = crate::ui::widgets::screen_growth(layout);
    if layout.holds(under(Rail::Worded, extent), shared) {
        Rail::Worded
    } else {
        Rail::Bare
    }
}

/// How wide one tab is, and so the rail.
///
/// **Worded: 0.18, on both pointers.** A tab in a rail is pressed across
/// its width as much as down its height, so on glass it has to be a
/// finger wide ([`widgets::FINGER_SIDE`], 0.15) as well as a finger tall
/// -- and a rail that was narrower on a desktop would be a page that
/// moved sideways between the two. The rest over the finger is the room
/// `RUCKSACK` needs on one line at [`RAIL_TEXT_FLOOR`] and a hair more;
/// `every_word_on_the_rail_fits_its_tab_in_every_language` measures it.
///
/// **Bare: a finger, on both pointers**, which is as narrow as a tab may
/// be and what the bare rail is for.
fn rail_tab_width() -> f32 {
    match rail() {
        Rail::Worded => 0.180,
        Rail::Bare => widgets::FINGER_SIDE,
    }
}

/// Air between the rail's own lip and the tabs in it, on the left and at
/// both ends. The right has none: see [`tab_rect`].
const RAIL_INSET: f32 = 0.008;

/// The rail, lip included.
fn rail_width() -> f32 {
    rail_tab_width() + RAIL_INSET
}

/// Air between the rail and the page's first column.
///
/// The same as the air between the figure and the body squares
/// (`MANNEQUIN_GAP`): the rail is a separate thing from the figure
/// beside it, and a hair of hide between them is what says so.
const RAIL_GAP: f32 = 0.016;

/// How much wider the panel is for having a rail: 0.204 worded, 0.174
/// bare.
///
/// Paid for, rather than found inside the pack, because the two places it
/// could have been found were both worse:
///
/// * **Three columns of recipes instead of four** buys 0.107 -- half of
///   it -- and costs every player five of the twenty recipes on screen.
/// * **A narrower figure** is a narrower arm, and an arm narrower than
///   two thirds of a slot is a bandage aimed with a thumb landing on the
///   tray beside it (see `MANNEQUIN_WIDTH`).
///
/// Who pays is the pack alone and only where the window is too narrow for
/// it: see [`Rail`] for the order it gives way in.
fn rail_share() -> f32 {
    rail_width() + RAIL_GAP
}

/// The gap between two tabs: narrow, because they are four faces of one
/// thing rather than four buttons that happen to be in a column.
const TAB_GAP: f32 = 0.008;

/// The recess the tabs stand in, the full height of the panel inside its
/// frame.
fn rail_rect() -> Rect {
    let panel = panel_rect();
    let left = panel.x0 + PANEL_PAD;
    Rect::new(left, panel.y0 + PANEL_PAD, left + rail_width(), panel.y1 - PANEL_PAD)
}

/// Where one tab is drawn.
///
/// **The exact inverse of [`tab_at`]**, which is not a style note here:
/// the interface is laid out in its own space and scaled, so a hit test
/// written independently of the drawing is a rail that looks right and
/// answers in the wrong place. There is a test that says so.
///
/// The four share the rail's height between them, so a tab is as tall as
/// the panel allows (0.171) -- over a finger on a phone without asking
/// `tappable` for it, and a test says that too. Flush with the rail's
/// right edge rather than inset from it: the showing tab is open on that
/// side (`ui/rail_on.png`), and a lit tab that stopped short of the page
/// would be a tab with a groove between it and what it opened.
pub fn tab_rect(index: usize) -> Rect {
    let rail = rail_rect();
    let count = ALL_TABS.len() as f32;
    let inner = rail.height() - RAIL_INSET * 2.0;
    let height = (inner - TAB_GAP * (count - 1.0)) / count;
    let top = rail.y1 - RAIL_INSET - index as f32 * (height + TAB_GAP);
    Rect::new(rail.x0 + RAIL_INSET, top - height, rail.x1, top)
}

/// Which tab a point is over, as an index into [`ALL_TABS`].
pub fn tab_at(cursor: (f32, f32)) -> Option<usize> {
    (0..ALL_TABS.len()).find(|&index| tab_rect(index).contains(cursor.0, cursor.1))
}

/// The picture on a tab.
///
/// Pictures the game already has, because a tab's icon has to be the
/// thing a player already knows by sight:
///
/// * the body is a **bandage** -- what the page is for, the one place a
///   dressing is put on;
/// * the pack is a **stone axe**, the first thing every player makes and
///   carries. Not a bag: the bag's picture is the rucksack's (see
///   `blocks.toml`), and two tabs with one picture are one tab too many;
/// * the rucksack is **the rucksack**;
/// * the path is **an iron ingot**, the last rung's mark -- where the path
///   goes, which is what the page is about.
fn tab_icon(tab: Tab) -> primitive_shared::types::BlockId {
    use primitive_shared::types::{BLOCK_BANDAGE, BLOCK_IRON_INGOT, BLOCK_RUCKSACK, BLOCK_STONE_AXE};
    match tab {
        Tab::Health => BLOCK_BANDAGE,
        Tab::Pack => BLOCK_STONE_AXE,
        Tab::Backpack => BLOCK_RUCKSACK,
        Tab::Learn => BLOCK_IRON_INGOT,
    }
}

/// How big the picture on a tab is: a slot's icon, a little smaller,
/// because the word under it needs the height -- and, on a bare tab, a
/// slot's icon and a little larger, because the picture is all the tab
/// has to say itself with.
fn rail_icon() -> f32 {
    match rail() {
        Rail::Worded => 0.056,
        Rail::Bare => 0.080,
    }
}
/// Air between the picture and the word under it.
const RAIL_ICON_AIR: f32 = 0.008;
/// Air at the top and bottom of a tab, inside its lip.
const RAIL_PAD_Y: f32 = 0.012;
/// How far a word keeps from a tab's sides: the picture's lip, three
/// texels -- where the showing tab's accent bar is drawn, see
/// `Painter::rail_tab` -- and a texel of air.
const RAIL_TEXT_PAD: f32 = 4.0 * widgets::SKIN_TEXEL;
/// Between two lines of one word.
const RAIL_LINE_AIR: f32 = 0.002;

/// The smallest the rail will letter a word.
///
/// Half the size of body text, which at the pack's own growth is a font
/// pixel of two screen pixels on a 1080p monitor and three and a half on
/// the phone -- small, and every stroke still there. It is the floor the
/// longest words in the four languages come to rest above (`RUCKSACK`,
/// and Simple English's three-line `BAG ON YOUR BACK`), not a size
/// anything is drawn at on purpose; a test holds every language off it.
const RAIL_TEXT_FLOOR: f32 = 0.50;

/// The word on each tab, laid out: the size the whole rail is lettered
/// at, and each tab's lines.
///
/// **Two decisions, and the ones they beat.**
///
/// * **A word under the picture, on both pointers, and not a bare icon
///   on the phone.** A finger-wide rail has room for `ПОЖИТКИ` at a
///   readable size, and a picture alone would be the one place in the
///   game a player has to learn a symbol to find a page: nothing else
///   here is an unlabelled button.
/// * **One size for the whole rail, wrapped rather than shrunk word by
///   word.** Each word fitted on its own came out at four sizes in one
///   column -- `ТЕЛО` large and `ПОЖИТКИ` small -- which is the complaint
///   `Painter::tab` was rewritten to answer. So the rail is lettered at
///   the largest size at which *every* word fits its tab, breaking at
///   spaces where it has them (Simple English's `BAG ON YOUR BACK` is
///   three short lines), and only the length of the longest single word
///   in a language decides how small that is.
fn rail_label(language: Language) -> (f32, [Vec<String>; 4]) {
    let room_across = rail_tab_width() - RAIL_TEXT_PAD * 2.0;
    let room_down = tab_rect(0).height() - RAIL_PAD_Y * 2.0 - rail_icon() - RAIL_ICON_AIR;
    let lay_out = |scale: f32| -> Option<[Vec<String>; 4]> {
        let mut out: [Vec<String>; 4] = Default::default();
        for (slot, tab) in out.iter_mut().zip(ALL_TABS) {
            let lines = wrap_to(language.text(tab.label()), scale, room_across)?;
            let tall = lines.len() as f32 * widgets::cell_height(scale)
                + (lines.len() as f32 - 1.0) * RAIL_LINE_AIR;
            if tall > room_down {
                return None;
            }
            *slot = lines;
        }
        Some(out)
    };
    let mut scale = widgets::size::note();
    while scale > RAIL_TEXT_FLOOR {
        if let Some(lines) = lay_out(scale) {
            return (scale, lines);
        }
        scale -= 0.01;
    }
    // At the floor whatever happens: a word drawn slightly past its tab
    // is a word that can still be read, and the test that holds every
    // language above this line is what stops it being reached.
    let lines = ALL_TABS.map(|tab| {
        wrap_to(language.text(tab.label()), RAIL_TEXT_FLOOR, room_across)
            .unwrap_or_else(|| vec![language.text(tab.label()).to_string()])
    });
    (RAIL_TEXT_FLOOR, lines)
}

/// Breaks a label at its spaces into lines no wider than `room` at
/// `scale`, or `None` if one of its words is wider than that alone.
fn wrap_to(text: &str, scale: f32, room: f32) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if widgets::ink_width(word, scale) > room {
            return None;
        }
        match lines.last_mut() {
            Some(line) if widgets::ink_width(&format!("{line} {word}"), scale) <= room => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    Some(lines)
}

/// Where a tab's picture and each line of its word go, top down.
///
/// **One function for the drawing and the test** that says no word
/// leaves its tab, so the two cannot measure different words.
fn tab_contents(index: usize, scale: f32, lines: &[String]) -> (Rect, Vec<(f32, f32)>) {
    let tab = tab_rect(index);
    let side = rail_icon();
    let words = if lines.is_empty() {
        0.0
    } else {
        RAIL_ICON_AIR
            + lines.len() as f32 * widgets::cell_height(scale)
            + (lines.len() as f32 - 1.0) * RAIL_LINE_AIR
    };
    let group = side + words;
    // The picture and the word centred together, so a one-line tab and a
    // three-line one have their middles level with their tab's -- and a
    // bare tab's picture sits in the middle of it.
    let top = tab.centre_y() + group / 2.0;
    let icon = Rect::new(tab.centre_x() - side / 2.0, top - side, tab.centre_x() + side / 2.0, top);
    let first = icon.y0 - RAIL_ICON_AIR;
    let pens = lines
        .iter()
        .enumerate()
        .map(|(n, line)| {
            let width = widgets::ink_width(line, scale);
            (
                tab.centre_x() - width / 2.0,
                first - n as f32 * (widgets::cell_height(scale) + RAIL_LINE_AIR),
            )
        })
        .collect();
    (icon, pens)
}

/// How much of the screen the pack takes, about the middle it is
/// centred on.
///
/// What the frame loop asks before growing it, and what a click is
/// divided by on the way back in -- see `widgets::Layout::fit` and
/// `place_cursor`. Measured off `panel_rect` rather than written down,
/// because the panel is itself derived from the cell size and a second
/// copy of the answer would go stale the first time a cell changed.
/// How much bigger than its authored size the pack is drawn.
///
/// **One definition, used to draw it and to hit-test it** -- the frame
/// loop multiplies the geometry by this and `place_cursor` divides a
/// click by it, so a second copy of the arithmetic anywhere is a pack
/// whose slots answer to the wrong square.
///
/// **Not floored at a finger**, which it was for a day: a slot at the
/// size a phone starts at comes out three pixels under one, and forcing
/// the pack up to meet that made every setting below 1.5 draw the same
/// pack. See `Layout::finger`, which is a floor under a widget and not
/// under a screen.
///
/// **The shared number, unless the pack cannot be drawn at it.** Not the
/// pack's own answer: the pack is wide and low and had room to grow half
/// again past the chest, which is what made it look like a different
/// game's screen (see `widgets::screen_growth`). But the shared number is
/// measured without the rail ([`content_extent`]), so on a window too
/// narrow for pack and rail together the pack alone comes down to what
/// the window holds -- the third of [`Rail`]'s three steps, and the only
/// place a screen in this game is drawn under its shared size.
///
/// **It may come out under 1.0, and only here.** A square desktop window
/// cannot hold the pack and a finger-wide rail at the size they were
/// authored (`the_whole_screen_fits_a_square_window`), and what the
/// floor under every other screen protects is a finger: a widget authored
/// a finger tall stays one. No touch device is that shape -- a phone is
/// twice as wide as it is tall and a tablet held sideways is 4:3, where
/// the pack is still drawn at more than its authored size -- and
/// `a_touch_screen_never_draws_the_pack_under_its_authored_size` holds
/// that.
pub fn grow_by(layout: crate::ui::widgets::Layout) -> f32 {
    let shared = crate::ui::widgets::screen_growth(layout);
    layout.shrink_to_fit(shared, under(rail_for(layout), extent))
}

/// The pack's half-extents with the rail it is laid out with.
pub fn extent() -> (f32, f32) {
    let panel = panel_rect();
    (
        panel.width() / 2.0,
        panel.y1.abs().max(panel.y0.abs()),
    )
}

/// The pack's half-extents without its rail: what the growth every
/// centred screen shares is measured against (`widgets::screen_extent`).
///
/// **Without the rail, and that is the fix for the eight percent.** With
/// it, a rail only the pack has made every screen smaller wherever the
/// pack was the widest thing -- see [`Rail`]. The same number whichever
/// rail is laid out, because the rail is taken off whole.
pub fn content_extent() -> (f32, f32) {
    let (half_width, half_height) = extent();
    (half_width - rail_share() / 2.0, half_height)
}

/// Which recipe a point is over, as an index into `RECIPES`.
///
/// Takes the pack because the grid holds only what can be made from it:
/// the cell under the cursor is a *position*, and `offered` is what says
/// which recipe is standing in it.
pub fn recipe_at(
    cursor: (f32, f32),
    scroll: usize,
    inventory: &Inventory,
) -> Option<usize> {
    let offered = offered(inventory);
    let scroll = visible_scroll(scroll, offered.len());
    let last = (scroll + visible_recipes()).min(offered.len());
    (scroll..last)
        .find(|&place| recipe_rect(place, scroll).contains(cursor.0, cursor.1))
        .map(|place| offered[place])
}

/// Draws the recipe column.
fn crafting_panel(
    p: &mut Painter,
    layers: &FaceLayers,
    inventory: &Inventory,
    hovered: Option<usize>,
    scroll: usize,
    language: Language,
    heat: primitive_shared::crafting::Heat,
) {
    use primitive_shared::crafting::{feasibility, RECIPES};

    // What can be made from what is in the pack, and nothing else. See
    // `offered`.
    let offered = offered(inventory);
    let scroll = visible_scroll(scroll, offered.len());

    // Level with the word over the pack, because it is the same kind of
    // word over the same kind of grid.
    let first = recipe_rect(scroll, scroll);
    // The count is a second line about the heading beside it, so it is
    // written at the size every second line is (`size::note()`). It was
    // 0.62 -- a size nothing else on the screen used -- which is why
    // `СОЗДАНИЕ` and `1-20 из 23` read as two labels from two different
    // screens sharing one row.
    let label_scale = widgets::size::note();
    let counted = recipes_overflow(offered.len()).then(|| {
        format!("{}-{} {} {}",
            scroll + 1,
            (scroll + visible_recipes()).min(offered.len()),
            language.text(Msg::Of),
            offered.len())
    });
    // The caption at the size every stone screen writes one -- `MAKING
    // THINGS` and `1-16 of 23` share one line.
    let heading = language.text(Msg::Crafting);
    // **A whole space between them, not two hundredths.** The gap was
    // 0.02 -- about three device pixels at 1280 -- so the heading and
    // the count touched in Russian and read as one run-on word. A gap
    // measured in the text's own `m` cannot be too small for the text.
    let counted_gap = widgets::measure("mm", label_scale);
    // **The row squeezes, not one half of it.** The caption used to be
    // fitted into whatever the count left over, with a floor of seven
    // tenths under it -- and a floor on a fitted label means the label
    // *overflows* rather than shrinking once it is reached. In Simple
    // English with a full pack that is exactly what happened: `MAKING
    // THINGS` and `1-20 OF 24` are twenty-three characters on a column
    // four slots wide, the caption hit its floor at 0.56 and was drawn
    // straight through the count. Both were legible and they were on
    // top of each other, which is the worst of the three outcomes.
    //
    // So the two are treated as one row: whatever they need together,
    // measured, and if that is more than the column has, both are
    // multiplied by the same shortfall. They stay in proportion to each
    // other -- a caption and the note under its wing -- and they cannot
    // collide for any word in any language, which a floor could not
    // promise. If the pair ever comes out too small to read, the answer
    // is a shorter word in `lang.rs`, not a bigger number here.
    let wanted = counted.as_ref().map_or(0.0, |c| widgets::measure(c, label_scale) + counted_gap)
        + widgets::measure(heading, widgets::size::caption());
    let squeeze = if wanted > recipe_grid_width() {
        recipe_grid_width() / wanted
    } else {
        1.0
    };
    let label_scale = label_scale * squeeze;
    let heading_scale = widgets::size::caption() * squeeze;
    // Its own height above the row: `top` is the top of the text and the
    // glyphs hang down from it, so anything less writes the word across the
    // slots it names.
    let caption_top = widgets::caption_top_over(first.y1, heading_scale);
    p.text(heading, first.x0, caption_top, heading_scale, widgets::ink::faded());
    // How far down a longer table this is, when there is one.
    //
    // **On the heading's baseline, not on one of its own.** It was
    // placed at `first.y1 + 0.030` while the heading sits a whole cell
    // and a hair above the same edge, so the two words on this row were
    // drawn a hundredth apart vertically as well as at two sizes -- the
    // picture reads as a caption with something leaning on it. Both
    // hang from the same `top` now, so their cap lines agree.
    if let Some(counted) = counted {
        let width = widgets::ink_width(&counted, label_scale);
        let drop = widgets::cap_height(heading_scale) - widgets::cap_height(label_scale);
        p.text(
            &counted,
            recipe_left() + recipe_grid_width() - width,
            caption_top - drop,
            label_scale,
            widgets::ink::faded(),
        );
    }

    let last = (scroll + visible_recipes()).min(offered.len());

    // A bar down the side, and only when there is something to scroll.
    // Without it the list is a list of eight recipes that mysteriously
    // changes when the wheel is touched; with it, it is obviously a
    // window onto a longer one.
    if recipes_overflow(offered.len()) && last > scroll {
        let top = recipe_rect(scroll, scroll).y1;
        let bottom = recipe_rect(last - 1, scroll).y0;
        let track = Rect::new(
            recipe_left() + recipe_grid_width() + 0.008,
            bottom,
            recipe_left() + recipe_grid_width() + 0.016,
            top,
        );
        // A groove with a stone thumb in it, like everything else on
        // this panel.
        p.well(track, p.theme().well);
        let span = top - bottom;
        let fraction = visible_recipes() as f32 / offered.len() as f32;
        let travel = span * (1.0 - fraction);
        let offset = travel * scroll as f32
            / offered.len().saturating_sub(visible_recipes()).max(1) as f32;
        let thumb = Rect::new(track.x0, top - offset - span * fraction, track.x1, top - offset);
        p.slab(thumb, p.theme().button);
    }

    for (place, &index) in offered.iter().enumerate().take(last).skip(scroll) {
        let r = &RECIPES[index];
        let rect = recipe_rect(place, scroll);
        let ready = feasibility(inventory, r, heat).is_ready();

        // The same cell the pack is made of, holding the picture of what
        // the recipe makes and how many it makes at once -- which is
        // exactly what a slot holding that stack would look like. That
        // is the point: what you would get, drawn where you would get
        // it.
        draw_slot(
            p,
            rect,
            layers,
            Some(r.output.0),
            r.output.1,
            if hovered == Some(index) { SlotEdge::Hovered } else { SlotEdge::Plain },
        );
        // ...and a recipe you cannot run yet recedes rather than
        // shouting. The veil goes over the icon too: see `RECIPE_VEIL`.
        if !ready {
            p.quad(rect, RECIPE_VEIL);
        }

    }
}

/// Total size of the slot grid.
fn grid_size() -> (f32, f32) {
    let width = HOTBAR_SLOTS as f32 * CELL + (HOTBAR_SLOTS as f32 - 1.0) * GAP;
    let rows = STORAGE_ROWS + 1;
    let height = rows as f32 * CELL + (rows as f32 - 1.0) * GAP + HOTBAR_SPLIT;
    (width, height)
}

/// Height of the recipe block.
fn recipes_height() -> f32 {
    let shown = visible_recipes().min(primitive_shared::crafting::RECIPES.len().max(1));
    let rows = shown.div_ceil(RECIPE_COLUMNS).max(1) as f32;
    rows * CELL + (rows - 1.0) * GAP
}

/// How tall the column of worn squares is.
///
/// **It is the tallest thing on the screen now, and it did not used to
/// be.** There are five squares since the rucksack arrived
/// (`equipment::Slot::Back`) and the pack behind them is two rows, where
/// it was four -- so the body, not the pack, is what the band has to be
/// able to hold. Before either change the three columns happened to
/// agree and nothing had to say so.
fn equipment_column_height() -> f32 {
    let squares = primitive_shared::equipment::SLOTS as f32;
    squares * CELL + (squares - 1.0) * GAP
}

/// Top of the band the three columns live in.
///
/// Whichever column is tallest sets it, so none of them can run out of
/// the panel: the recipe list grows with `RECIPE_ROWS`, the grid with
/// the slot count, and the body column with the number of things a
/// person can wear.
fn content_top() -> f32 {
    let (_, grid_height) = grid_size();
    grid_height
        .max(recipes_height())
        .max(equipment_column_height())
        / 2.0
}

/// The band a page that is not a grid gets to draw in.
///
/// Everything between the title and the panel's floor, right of the
/// rail, padded. Named, because the path page is laid out inside it and
/// a second copy of "panel, less the header, less the rail, less the
/// footer margin" is a page that drifts off the panel -- or under the
/// rail -- the next time either of them grows.
pub fn content_band() -> Rect {
    let panel = panel_rect();
    Rect::new(
        content_left(),
        panel.y0 + FOOTER_MARGIN,
        panel.x1 - PANEL_PAD,
        content_top(),
    )
}

/// Where a slot sits on screen.
///
/// Slots 0..HOTBAR_SLOTS are the hotbar and are drawn as the *bottom*
/// row, matching where the real hotbar is. Storage runs above it, in
/// reading order. The grid is centred in the content band rather than
/// hung from its top, so it sits opposite the middle of the recipe list
/// instead of leaving a hole under itself.
/// Where the four equipment squares sit.
///
/// **Down the left of the pack rather than beside the crafting column**,
/// and the reason is which gesture they take part in. What a player does
/// with these is drag a garment out of the pack and drop it on one -- so
/// they belong next to the pack, in the direction the hand is already
/// travelling. The crafting column on the right is a *list you read*,
/// and putting a drop target in it would mean two different kinds of
/// thing in one column.
///
/// Head at the top and feet at the bottom, which is the one ordering
/// nobody has to learn.
pub fn equipment_rect(slot: usize) -> Rect {
    // Aligned with the first slot row and stepping down from it, so the
    // four squares line up with the pack rather than floating beside it.
    let top = content_top() - GRID_LABEL - slot as f32 * (CELL + GAP);
    let left = grid_left() - CELL - EQUIPMENT_GAP;
    Rect::new(left, top - CELL, left + CELL, top)
}

/// How far the equipment column sits from the pack.
///
/// Wider than the gap between two slots, so the four squares read as a
/// separate thing rather than as a fifth column of the pack -- which
/// matters, because dropping a tunic in the pack and dropping it on the
/// body are different gestures with different outcomes.
const EQUIPMENT_GAP: f32 = 0.012;

/// How wide the figure is.
///
/// **A third of a unit, which is what an arm needs to be dropped on.** At
/// this width an arm is two thirds of a slot across and a leg about the
/// same; narrower, and a bandage aimed with a thumb lands on the tray
/// beside the arm. The height is the pack's, so the head sits level with
/// the first row and the feet with the belt, and the four squares beside
/// it line up with the parts they dress.
const MANNEQUIN_WIDTH: f32 = 0.300;
/// Air between the figure and the squares beside it: wider than a gap in
/// the grid, so the arm and the head square do not read as one thing.
const MANNEQUIN_GAP: f32 = 0.016;

/// Where the figure is drawn: left of the equipment squares, as tall as
/// the pack.
pub fn mannequin_rect() -> Rect {
    let left = equipment_rect(0).x0 - MANNEQUIN_GAP - MANNEQUIN_WIDTH;
    // **Down to the last worn square, not down to the belt.** The two
    // were the same line while there were four squares beside a four-row
    // pack; now the pack is two rows and there are five squares, and a
    // figure cut off at the belt would be a head and a chest standing
    // beside a column of squares twice its height. The squares are the
    // right thing to match: they are the same body.
    Rect::new(
        left,
        equipment_rect(primitive_shared::equipment::SLOTS - 1).y0,
        left + MANNEQUIN_WIDTH,
        grid_top(),
    )
}

/// Which part of the figure a point is over. The same rectangles the
/// figure is drawn from -- see `mannequin::part_at`.
pub fn body_part_at(cursor: (f32, f32)) -> Option<Part> {
    crate::ui::mannequin::part_at(mannequin_rect(), cursor)
}

/// Which body part the cursor is over, if any.
pub fn equipment_at(cursor: (f32, f32)) -> Option<usize> {
    (0..primitive_shared::equipment::SLOTS)
        .find(|&slot| equipment_rect(slot).contains(cursor.0, cursor.1))
}

pub fn slot_rect(slot: usize) -> Rect {
    let left = grid_left();
    // **Hung from the floor of the band, not from its ceiling.**
    //
    // It was top-aligned, and the note here said the empty space would
    // then be all in one place, under the belt, "which is where the
    // readout goes". That was true while the pack was four rows deep and
    // the space under it was a finger's width. The pack is two rows now
    // (`inventory::STORAGE_ROWS`) in a band five squares tall -- the
    // body column sets that, see `equipment_column_height` -- and
    // top-aligned it left a third of the tray empty *below* the belt,
    // against the tray's own floor, with nothing under it. A gap against
    // a floor reads as something missing.
    //
    // Bottom-aligned, the belt's underside is level with the last worn
    // square and with the last row of recipes: all three columns stand
    // on one line, the tray is full at the bottom, and what air there is
    // sits between the pile and the captions at the top, bounded on both
    // sides by columns that run the whole height. That is the same
    // argument the old note made, applied to a screen whose proportions
    // have changed.
    let top = equipment_rect(primitive_shared::equipment::SLOTS - 1).y0 + grid_size().1;

    let (column, row_from_top, extra) = if slot < HOTBAR_SLOTS {
        (slot, STORAGE_ROWS, HOTBAR_SPLIT)
    } else {
        let storage = slot - HOTBAR_SLOTS;
        (storage % HOTBAR_SLOTS, storage / HOTBAR_SLOTS, 0.0)
    };

    let x0 = left + column as f32 * (CELL + GAP);
    let y1 = top - row_from_top as f32 * (CELL + GAP) - extra;
    Rect::new(x0, y1 - CELL, x0 + CELL, y1)
}

/// Which *place in the grid* a point is over, if any.
///
/// A place, not a slot: which slot of the inventory is drawn in a place
/// depends on the page (see [`slot_in_place`]), and a free function has
/// no page. `InventoryScreen::slot_at` is the one that answers with a
/// slot.
pub fn slot_place_at(cursor: (f32, f32)) -> Option<usize> {
    (0..SLOTS).find(|&slot| slot_rect(slot).contains(cursor.0, cursor.1))
}

#[cfg(test)]
mod tests {
    use primitive_shared::inventory::MAX_STACK;
    use super::*;
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_STONE};

    /// How many vertices one slot holding `stack` draws.
    fn drawn(stack: primitive_shared::inventory::Stack) -> Vec<crate::ui::hotbar::HotbarVertex> {
        let mut p = Painter::new(FontAtlas::for_test());
        let layers = FaceLayers::empty_for_test();
        draw_slot_stack(&mut p, Rect::new(0.0, 0.0, CELL, CELL), &layers, Some(stack), SlotEdge::Plain);
        p.vertices
    }

    #[test]
    fn a_plant_dug_up_whole_sits_on_its_clod_in_a_slot_and_a_picked_one_does_not() {
        // "У добытых цельных растений нет корня и земли": the two were one
        // picture side by side in the pack.
        use primitive_shared::inventory::Stack;
        use primitive_shared::types::{block_kind, BLOCK_FLOWER, VARIANT_SHIFT};
        // Every picture its own number, so the flower and the clod can be told
        // apart in what was drawn.
        let layers = FaceLayers::by_kind_for_test();
        let drawn = |stack: Stack| {
            let mut p = Painter::new(FontAtlas::for_test());
            draw_slot_stack(&mut p, Rect::new(0.0, 0.0, CELL, CELL), &layers, Some(stack), SlotEdge::Plain);
            p.vertices
        };
        let clod = layers.root_clod();
        assert_ne!(clod, 0, "the clod has no picture in the atlas");
        let dug = primitive_shared::garden::rooted(BLOCK_FLOWER).unwrap();
        let picked = drawn(Stack::new(BLOCK_FLOWER, 1));
        let lifted = drawn(Stack::new(dug, 1));
        assert!(!picked.iter().any(|v| v.tex_layer == clod), "a picked flower was drawn with a root");
        assert!(lifted.iter().any(|v| v.tex_layer == clod), "a flower dug up whole was drawn with no clod under it");
        // The plant stands over its clod: its picture's foot is higher than
        // the clod's, and the clod is drawn after it, over its base.
        let flower = icon_layer(&layers, BLOCK_FLOWER);
        let foot = |layer: u32| lifted.iter().filter(|v| v.tex_layer == layer).map(|v| v.position[1]).fold(f32::MAX, f32::min);
        assert!(foot(flower) > foot(clod), "the flower is not raised over its clod");
        let first_clod = lifted.iter().position(|v| v.tex_layer == clod).unwrap();
        assert!(lifted[..first_clod].iter().any(|v| v.tex_layer == flower), "the clod is drawn under the plant, not over its base");
        // ...and the wilt yellows the flower and never the earth.
        let late = block_kind(BLOCK_FLOWER) | (primitive_shared::types::BlockId::from(primitive_shared::garden::LAST_STAGE) << VARIANT_SHIFT);
        let wilted = drawn(Stack::new(late, 1));
        let earth = wilted.iter().find(|v| v.tex_layer == clod).unwrap();
        assert_eq!(earth.tint[..3], [1.0, 1.0, 1.0], "the clod yellowed with the leaves");
        assert!(wilted.iter().any(|v| v.tex_layer == flower && v.tint[2] < 0.9), "a dying flower was drawn as green as a fresh one");
    }

    #[test]
    fn a_poor_and_a_fine_piece_carry_a_corner_and_a_plain_one_does_not() {
        use primitive_shared::quality::Quality;
        use primitive_shared::types::BLOCK_COOKED_MEAT;
        let meat = |q: f32| primitive_shared::inventory::Stack::new(BLOCK_COOKED_MEAT, 3).with_quality(Quality::from_fraction(q));
        let unmarked = drawn(primitive_shared::inventory::Stack::new(BLOCK_COOKED_MEAT, 3)).len();
        assert_eq!(drawn(meat(0.5)).len(), unmarked, "a plain piece was marked");
        assert_eq!(drawn(meat(0.7)).len(), unmarked, "a good piece was marked");
        assert!(drawn(meat(0.1)).len() > unmarked, "a poor piece carries no corner");
        assert!(drawn(meat(0.95)).len() > unmarked, "a fine piece carries no corner");
        assert_ne!(quality_corner(meat(0.1).quality().band()), quality_corner(meat(0.95).quality().band()), "poor and fine look the same");
    }

    #[test]
    fn a_wet_stick_carries_the_drop_and_a_dry_one_or_a_wet_axe_does_not() {
        use primitive_shared::types::{BLOCK_BRONZE_AXE, BLOCK_STICK};
        use primitive_shared::wet::wetted;
        assert_eq!(wet_corner(wetted(BLOCK_STICK)), Some(WET_DROP));
        assert_eq!(wet_corner(BLOCK_STICK), None);
        // An axe never gets wet, so the corner is the edge's alone.
        assert_eq!(wet_corner(wetted(BLOCK_BRONZE_AXE)), None);
        let dry = crate::ui::hotbar::icon_tint(BLOCK_STICK, [1.0; 4]);
        let wet = crate::ui::hotbar::icon_tint(wetted(BLOCK_STICK), [1.0; 4]);
        assert!(wet[0] < dry[0] && wet[1] < dry[1], "a wet stick is drawn as bright as a dry one");
    }

    #[test]
    fn a_dull_and_a_blunt_tool_are_marked_and_a_sharp_or_dulled_one_is_not() {
        use primitive_shared::tools::with_edge;
        use primitive_shared::types::{BLOCK_BRONZE_AXE, BLOCK_COPPER_SAW, BLOCK_JUG};
        assert_eq!(edge_corner(BLOCK_BRONZE_AXE), None, "a sharp axe carries a mark");
        assert_eq!(edge_corner(with_edge(BLOCK_BRONZE_AXE, 1)), None, "every tool fresh off the stone is marked");
        let dull = edge_corner(with_edge(BLOCK_COPPER_SAW, 2));
        let blunt = edge_corner(with_edge(BLOCK_COPPER_SAW, 3));
        assert!(dull.is_some() && blunt.is_some() && dull != blunt, "dull and blunt do not read apart: {dull:?} {blunt:?}");
        assert_eq!(edge_corner(BLOCK_JUG), None, "a jug's corner was taken by an edge");
    }

    /// **No two marks share ground, and wetness has a corner to go to.** A
    /// fine, blunt, half-worn axe is every mark at once: each is inside the
    /// slot, the three corners are apart, and the wear bar starts right of
    /// the bottom-left one -- see `Corner` for whose each corner is.
    #[test]
    fn every_slot_mark_keeps_to_its_own_corner_and_leaves_one_for_wetness() {
        use primitive_shared::quality::Quality;
        use primitive_shared::tools::with_edge;
        use primitive_shared::types::BLOCK_BRONZE_AXE;
        let cell = Rect::new(0.0, 0.0, CELL, CELL);
        let axe = primitive_shared::inventory::Stack::worn(with_edge(BLOCK_BRONZE_AXE, 3), 1, 400)
            .with_quality(Quality::from_fraction(1.0));
        assert!(axe.condition() < 1.0, "the fixture is not worn");
        for v in drawn(axe) {
            assert!((0.0..=CELL).contains(&v.position[0]) && (0.0..=CELL).contains(&v.position[1]), "drawn outside the slot at {:?}", v.position);
        }
        let apart = |a: Rect, b: Rect| a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
        let corners = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft].map(|c| corner_rect(cell, c));
        for (i, a) in corners.iter().enumerate() {
            for b in &corners[i + 1..] {
                assert!(apart(*a, *b), "two corners overlap: {a:?} {b:?}");
            }
        }
        // The bar's quads are the only ones below the corners' tops and to
        // the right of the bottom-left corner; none may reach into it.
        let wet = corner_rect(cell, Corner::BottomLeft);
        let marks = drawn(axe);
        let plain = drawn(primitive_shared::inventory::Stack::new(with_edge(BLOCK_BRONZE_AXE, 0), 1));
        for v in &marks[plain.len()..] {
            let [x, y] = v.position;
            assert!(!(x > wet.x0 + 1e-6 && x < wet.x1 - 1e-6 && y > wet.y0 + 1e-6 && y < wet.y1 - 1e-6), "a mark is drawn in wetness's corner at {:?}", v.position);
        }
    }

    #[test]
    fn the_quality_corner_stays_inside_its_slot() {
        // Drawing only: a corner that spilled over the edge would be a
        // mark on the neighbour, and the neighbour is where the click goes.
        use primitive_shared::quality::Quality;
        let fine = primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_COOKED_MEAT, 1)
            .with_quality(Quality::from_fraction(1.0));
        for v in drawn(fine) {
            assert!((0.0..=CELL).contains(&v.position[0]) && (0.0..=CELL).contains(&v.position[1]), "drawn outside the slot at {:?}", v.position);
        }
    }

    /// Tapping beside the pack closes it -- unless something is held.
    ///
    /// **The way out on a phone**, now that the `X` is gone (see
    /// `Intent::Close`). The pack closes on Escape and on the inventory
    /// key, and a phone has the first only as the system's Back gesture
    /// and the second not at all while a screen owns the glass (see
    /// `world_owns_the_glass`) -- so this tap is what a thumb has.
    ///
    /// The exception is the chest's: a player holding a stack who taps
    /// beside the panel has almost always missed a slot, and closing on
    /// that would put the screen away and appear to swallow what they were
    /// carrying. So the first tap puts it back and the second one leaves.
    #[test]
    fn tapping_beside_the_pack_closes_it_but_only_with_empty_hands() {
        let mut pack = Inventory::new();
        pack.add(BLOCK_STONE, 64);
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.sync(&pack);

        // Well outside any panel this screen draws.
        let outside = (5.0, 5.0);

        let _ = click_slot(&mut screen, &pack, 0);
        assert!(screen.held().is_some(), "nothing was picked up to test with");
        screen.set_cursor(Some(outside));
        assert_eq!(screen.click(&pack, Button::Left, false), None);
        assert_eq!(screen.held(), None, "the stack was not put back");

        assert_eq!(screen.click(&pack, Button::Left, false), Some(Intent::Close));
    }

    /// The part of the figure a click lands on, for the tests below.
    fn click_part(screen: &mut InventoryScreen, pack: &Inventory, part: Part) -> Option<Intent> {
        let r = crate::ui::mannequin::part_rect(mannequin_rect(), part);
        screen.set_cursor(Some((r.centre_x(), r.centre_y())));
        screen.click(pack, Button::Left, false)
    }

    #[test]
    fn every_part_of_the_body_is_clicked_where_it_is_drawn_and_on_nothing_else() {
        // The figure is hit-tested before the squares and the pack, so a
        // part that overlapped either would take clicks meant for it.
        let panel = panel_rect();
        let tray = pack_tray();
        for part in Part::ALL {
            let r = crate::ui::mannequin::part_rect(mannequin_rect(), part);
            let centre = (r.centre_x(), r.centre_y());
            assert_eq!(body_part_at(centre), Some(part), "{part:?} misses itself");
            assert_eq!(slot_place_at(centre), None, "{part:?} is drawn on a slot");
            assert_eq!(equipment_at(centre), None, "{part:?} is drawn on a square");
            assert!(
                r.x0 >= tray.x0 && r.x1 <= tray.x1 && r.y0 >= tray.y0 && r.y1 <= tray.y1,
                "{part:?} hangs out of the tray"
            );
            assert!(r.x0 >= panel.x0 && r.y0 >= panel.y0, "{part:?} hangs off the panel");
            // Not so thin a thumb aimed at it lands beside it.
            assert!(
                r.width().min(r.height()) >= CELL * 0.6,
                "{part:?} is {:.3} across, under two thirds of a slot",
                r.width().min(r.height())
            );
        }
        for slot in 0..SLOTS {
            let s = slot_rect(slot);
            assert_eq!(body_part_at((s.centre_x(), s.centre_y())), None, "slot {slot} hits the figure");
        }
    }

    #[test]
    fn a_bandage_dropped_on_the_body_asks_the_server_to_dress_that_part() {
        use primitive_shared::types::BLOCK_BANDAGE;
        let mut pack = Inventory::new();
        pack.put_in_slot(0, primitive_shared::inventory::Stack::new(BLOCK_BANDAGE, 3));
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.sync(&pack);

        assert_eq!(click_slot(&mut screen, &pack, 0), None);
        assert_eq!(
            click_part(&mut screen, &pack, Part::LeftArm),
            Some(Intent::Treat { slot: 0, part: Part::LeftArm })
        );
        assert_eq!(screen.held(), None, "the bandage stayed on the pointer after the drop");
        // Empty hands on the figure ask for nothing: that is the tooltip.
        assert_eq!(click_part(&mut screen, &pack, Part::LeftArm), None);
    }

    #[test]
    fn a_stone_dropped_on_the_body_is_put_back_and_a_tunic_is_put_on() {
        use primitive_shared::inventory::Stack;
        use primitive_shared::types::BLOCK_LEATHER_TUNIC;
        let mut pack = Inventory::new();
        pack.put_in_slot(0, Stack::new(BLOCK_STONE, 5));
        pack.put_in_slot(1, Stack::new(BLOCK_LEATHER_TUNIC, 1));
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.sync(&pack);

        let _ = click_slot(&mut screen, &pack, 0);
        assert_eq!(click_part(&mut screen, &pack, Part::Torso), None, "a stone was sent to the body");
        assert_eq!(screen.held(), None, "the stone stayed on the pointer");

        let _ = click_slot(&mut screen, &pack, 1);
        assert_eq!(click_part(&mut screen, &pack, Part::Torso), Some(Intent::Equip(1)));
    }

    #[test]
    fn a_wounded_body_is_drawn_differently_from_a_whole_one() {
        use primitive_shared::injury::Kind;
        let screen = {
            let mut s = InventoryScreen::new();
            s.open = true;
            s
        };
        let pack = stocked();
        let tints = |injuries: &Injuries| {
            screen
                .build_wounded(
                    FontAtlas::for_test(),
                    &FaceLayers::empty_for_test(),
                    &pack,
                    injuries,
                    Language::English,
                    1.0,
                )
                .iter()
                .map(|v| v.tint.map(f32::to_bits))
                .collect::<std::collections::BTreeSet<_>>()
        };
        let mut hurt = Injuries::default();
        hurt.inflict(Part::RightLeg, Kind::Fracture, 1.0);
        assert_ne!(tints(&Injuries::default()), tints(&hurt), "a broken leg drew as a whole one");
    }

    /// Puts the cursor in the middle of a pack square and clicks it
    /// with the named button. `click_slot` below is the same thing for
    /// the left one, which is what every other test wants.
    fn click_slot_with(
        screen: &mut InventoryScreen,
        pack: &Inventory,
        slot: usize,
        button: Button,
    ) -> Option<Intent> {
        let cell = slot_rect(slot);
        screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
        screen.click(pack, button, false)
    }

    #[test]
    fn dropping_a_handful_of_grain_on_a_jug_pours_it_in() {
        use primitive_shared::inventory::{filled_jug, Stack};
        use primitive_shared::types::{BLOCK_GRAIN, BLOCK_JUG, BLOCK_SAND};

        let mut pack = Inventory::new();
        pack.put_in_slot(0, Stack::new(BLOCK_GRAIN, 20));
        pack.put_in_slot(1, Stack::new(BLOCK_JUG, 1));
        pack.put_in_slot(2, filled_jug(BLOCK_SAND, 4));
        pack.put_in_slot(3, Stack::new(BLOCK_STONE, 9));

        // Pick the grain up, drop it on the empty jug.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        assert_eq!(click_slot_with(&mut screen, &pack, 0, Button::Left), None);
        assert_eq!(
            click_slot_with(&mut screen, &pack, 1, Button::Left),
            Some(Intent::PourIntoJug { from: 0, jug: 1 })
        );

        // A jug already holding something *else* is the ordinary swap
        // it looks like -- pouring would have replaced the sand, which
        // is a quiet way of deleting it.
        let mut swapper = InventoryScreen::new();
        swapper.open = true;
        assert_eq!(click_slot_with(&mut swapper, &pack, 0, Button::Left), None);
        assert_eq!(
            click_slot_with(&mut swapper, &pack, 2, Button::Left),
            Some(Intent::Move { from: 0, to: 2 })
        );

        // ...and dropping something that does not pour on an empty jug
        // is still a swap, so the gesture cannot be used on meat.
        let mut mover = InventoryScreen::new();
        mover.open = true;
        assert_eq!(click_slot_with(&mut mover, &pack, 3, Button::Left), None);
        assert_eq!(
            click_slot_with(&mut mover, &pack, 1, Button::Left),
            Some(Intent::Move { from: 3, to: 1 })
        );
    }

    #[test]
    fn a_full_jug_is_tipped_out_by_a_right_click_and_still_picked_up_by_a_left_one() {
        use primitive_shared::inventory::{filled_jug, Stack};
        use primitive_shared::types::BLOCK_JUG;

        let mut pack = Inventory::new();
        pack.put_in_slot(0, filled_jug(primitive_shared::types::BLOCK_ASH, 7));
        pack.put_in_slot(1, Stack::new(BLOCK_JUG, 1));

        let mut screen = InventoryScreen::new();
        screen.open = true;
        assert_eq!(
            click_slot_with(&mut screen, &pack, 0, Button::Right),
            Some(Intent::EmptyJug(0))
        );
        // An empty one has nothing to tip out, so the right click is
        // the nothing it has always been.
        assert_eq!(click_slot_with(&mut screen, &pack, 1, Button::Right), None);

        // **The half that made the right button the right button.** A
        // left click still picks the full jug up, so a jug with
        // something in it can be moved, put in a chest and thrown out
        // like anything else.
        let mut mover = InventoryScreen::new();
        mover.open = true;
        assert_eq!(click_slot_with(&mut mover, &pack, 0, Button::Left), None);
        assert_eq!(mover.held(), Some(0), "a full jug could not be picked up");
    }

    /// A lit kiln within reach, which counts as a fire as well -- so it
    /// is "every station open", which is what these tests want when
    /// they are not about stations at all.
    const KILN: primitive_shared::crafting::Heat = primitive_shared::crafting::Heat {
        fire: false,
        kiln: true,
        bloomery: false,
        // ...and every workshop, for the same reason.
        workshops: u8::MAX,
    };

    fn stocked() -> Inventory {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 5);
        inventory.add(BLOCK_DIRT, 3);
        inventory
    }

    /// A pack that can actually make something.
    ///
    /// The grid shows only what the ingredients allow, so a fixture of
    /// stone and dirt -- neither of which is an ingredient of anything
    /// -- now draws an empty crafting block, and every test about
    /// pointing at or clicking a recipe needs a pack with a recipe in
    /// reach. Flint is the shortest such chain: a nodule knaps into
    /// flakes with nothing else at all.
    fn with_something_to_make() -> Inventory {
        let mut inventory = stocked();
        inventory.add(primitive_shared::types::BLOCK_FLINT, 8);
        inventory.add(primitive_shared::types::BLOCK_STICK, 4);
        inventory.add(primitive_shared::types::BLOCK_FIBER, 8);
        inventory
    }

    /// Where the first offered recipe is drawn, and which one it is.
    fn first_offered(inventory: &Inventory) -> (usize, Rect) {
        let offered = offered(inventory);
        assert!(!offered.is_empty(), "the fixture can make nothing at all");
        (offered[0], recipe_rect(0, 0))
    }

    fn centre_of(slot: usize) -> (f32, f32) {
        let r = slot_rect(slot);
        (r.centre_x(), r.centre_y())
    }

    #[test]
    fn every_slot_has_its_own_place_on_screen() {
        // Two slots sharing a rectangle would make one of them
        // unreachable by the mouse.
        for a in 0..SLOTS {
            for b in (a + 1)..SLOTS {
                assert_ne!(slot_rect(a), slot_rect(b), "slots {a} and {b} overlap");
                assert_ne!(
                    slot_place_at(centre_of(a)),
                    slot_place_at(centre_of(b)),
                    "slots {a} and {b} hit-test the same"
                );
            }
        }
    }

    #[test]
    fn hit_testing_agrees_with_where_things_are_drawn() {
        for slot in 0..SLOTS {
            assert_eq!(slot_place_at(centre_of(slot)), Some(slot), "slot {slot} misses itself");
        }
        assert_eq!(slot_place_at((5.0, 5.0)), None, "empty space hit a slot");
    }

    #[test]
    fn the_hotbar_is_the_bottom_row() {
        // Moving a stack to the bottom row has to be the same gesture as
        // putting it on the hotbar, or the player has to learn that the
        // two are different things.
        let lowest_storage = (HOTBAR_SLOTS..SLOTS)
            .map(|s| slot_rect(s).y0)
            .fold(f32::MAX, f32::min);
        for slot in 0..HOTBAR_SLOTS {
            assert!(
                slot_rect(slot).y1 <= lowest_storage + 1e-4,
                "hotbar slot {slot} is not below the storage rows"
            );
        }
    }

    /// How many recipes there are, for the layout tests.
    const RECIPES_LEN: usize = primitive_shared::crafting::RECIPES.len();

    #[test]
    fn the_recipe_list_scrolls_instead_of_growing_the_screen() {
        // The fourteenth recipe is what pushed this screen off the
        // bottom of a square window. The list has to be able to grow
        // without the panel growing with it, or the menu eventually
        // cannot be drawn at all.
        let mut screen = InventoryScreen::new();
        assert_eq!(screen.recipe_scroll(), 0);
        screen.scroll_recipes(-5);
        assert_eq!(screen.recipe_scroll(), 0, "scrolled above the first row");

        let last = RECIPES_LEN.saturating_sub(visible_recipes());
        screen.scroll_recipes(1000);
        assert_eq!(screen.recipe_scroll(), last, "scrolled past the last row");

        // ...and the row that is first on screen is drawn where the
        // first row goes, whatever its index.
        assert_eq!(
            recipe_rect(last, last).y1,
            recipe_rect(0, 0).y1,
            "the top of the list moved when it scrolled"
        );
    }

    #[test]
    fn the_whole_screen_fits_a_square_window() {
        // The worst case the aspect divide produces that anybody plays in:
        // x runs -1..+1.
        //
        // **As drawn, not as authored**, and that is the rail. Authored,
        // the pack with a finger-wide rail is 2.16 across and no square
        // window holds it at its own size; so on one it gets the bare
        // rail and is drawn smaller (`grow_by`), and what has to be on
        // the glass is the product. Every interface size, because the
        // setting is what moves the pack towards the edge.
        //
        // Regression: the recipe column used to hang off the right of a
        // centred grid, putting the panel's right edge at x = 1.47. On
        // anything narrower than about 3:2 the crafting menu was off the
        // screen entirely, and on 16:9 the whole thing sat visibly to
        // one side.
        for touch in [false, true] {
            widgets::with_touch(touch, || {
                for size in [0.5, 1.0, 1.5, 2.0, 3.0, 4.0] {
                    let square = widgets::Layout::for_screen(1.0, size);
                    lay_out_for(square);
                    assert_eq!(rail(), Rail::Bare, "a square window at {size} kept the worded rail");
                    let drawn = grow_by(square);
                    let (across, down) = extent();
                    assert!(
                        across * drawn <= 1.0 + 1e-4 && down * drawn <= 1.0 + 1e-4,
                        "at {size} the pack is drawn {:.3} by {:.3} on a square window",
                        across * drawn,
                        down * drawn,
                    );
                }
            });
        }
        // ...and everything is inside the panel it is drawn in, on both
        // rails.
        for shape in [Rail::Worded, Rail::Bare] {
            under(shape, everything_is_inside_the_panel);
        }
    }

    fn everything_is_inside_the_panel() {
        let panel = panel_rect();
        assert!(panel.y0 > -1.0 && panel.y1 < 1.0);

        for slot in 0..SLOTS {
            let r = slot_rect(slot);
            assert!(r.x0 >= panel.x0 && r.x1 <= panel.x1, "slot {slot} escapes the panel");
            assert!(r.y0 >= panel.y0 && r.y1 <= panel.y1, "slot {slot} escapes the panel");
        }
        // Every row, at every scroll position it can be seen at: the
        // list is longer than the window on it, and a row is only ever
        // drawn inside that window.
        for scroll in 0..=primitive_shared::crafting::RECIPES.len() {
            for index in scroll..(scroll + visible_recipes()).min(RECIPES_LEN) {
                let r = recipe_rect(index, scroll);
                assert!(r.x0 >= panel.x0 && r.x1 <= panel.x1, "recipe {index} escapes the panel");
                assert!(r.y0 >= panel.y0 && r.y1 <= panel.y1, "recipe {index} escapes the panel");
            }
        }
    }

    #[test]
    fn the_footer_text_fits_inside_the_panel() {
        // The line this replaced was wider than the panel it sat in, so
        // it ran off the edge on every window shape.
        let panel = panel_rect();
        let room = panel.x1 - panel.x0 - 0.06;
        // The readout is the widest thing the footer can be asked to
        // draw, so it is checked at its longest -- in the wordiest
        // language, which is what actually decides the width.
        let summary = "9999 килограммов при себе   скорость 100%";
        assert!(widgets::measure(summary, 0.9) <= room, "the readout runs out of the panel");

        // ...and it has to fit *downwards* too. Every time the footer
        // loses a line the height comes down with it, and the first
        // number tried was too small and put the readout through the
        // bottom edge of the panel -- which no width check could catch.
        let under_belt = slot_rect(0).y0 - 0.052;
        let lowest = under_belt - widgets::cell_height(0.9);
        assert!(
            lowest > panel.y0,
            "the readout reaches {lowest}, below the panel floor at {}",
            panel.y0
        );
    }

    /// An empty body square says what it is without a word.
    ///
    /// **The riddle this replaces**: the four were labelled `H C L F`,
    /// one translated letter apiece, and `C` is a chest piece or a cape
    /// or a cap depending on who is reading. A pointer could have been
    /// rested on the square for a note and a phone has no pointer to
    /// rest -- which is where this screen is hardest to read.
    ///
    /// The property is not "there is a picture": it is that the picture
    /// in the head square is a thing that goes on a head. A ghost drawn
    /// from the wrong garment would be a *confident* lie, which is worse
    /// than the letter was.
    #[test]
    fn an_empty_body_square_shows_the_thing_that_goes_in_it() {
        use primitive_shared::equipment::{slot_of, Slot, SLOTS as BODY_SLOTS};
        for part in 0..BODY_SLOTS {
            let ghost = ghost_garment(part).expect("every body square has a ghost");
            assert_eq!(
                slot_of(ghost),
                Slot::from_index(part),
                "the square for part {part} shows a garment that goes somewhere else",
            );
        }
        assert_eq!(ghost_garment(BODY_SLOTS), None, "a fifth body part grew a ghost");
    }

    /// ...and the word for it, where there is a pointer to ask with.
    ///
    /// Four names, four different names, in each of the four languages.
    /// Two squares answering the same word is the `H C L F` problem with
    /// more letters in it.
    #[test]
    fn every_body_square_has_its_own_name_in_every_language() {
        use primitive_shared::equipment::SLOTS as BODY_SLOTS;
        for &language in Language::ALL {
            let names: Vec<&str> = (0..BODY_SLOTS)
                .map(|part| part_name(part, language).expect("a name for every part"))
                .collect();
            for (n, name) in names.iter().enumerate() {
                assert!(!name.is_empty(), "{language:?}: part {n} has no name");
                assert!(
                    !names[n + 1..].contains(name),
                    "{language:?}: two body squares are both called {name}",
                );
            }
            // ...and none of them is the heading over the whole column,
            // which is the collision that turned up first: `ТЕЛО` was
            // both the word for the column and the word for the chest
            // square in it.
            let heading = language.text(Msg::Worn);
            assert!(
                !names.contains(&heading),
                "{language:?}: a body square is called {heading}, which is the \
                 heading over all four of them",
            );
        }
    }

    /// Each of the three columns is marked off from its neighbour.
    ///
    /// The gaps could not do it -- there is no width left to widen them
    /// with, see `the_whole_screen_fits_a_square_window` -- so the seam
    /// with 0.030 to spend gets a tray edge and the seam with 0.012 gets
    /// a line scored between them. A tray that reached into the column
    /// beside it, or a line drawn across a slot, would say the opposite
    /// of what both are for.
    #[test]
    fn the_columns_are_told_apart_by_a_tray_edge_or_a_score_line() {
        let panel = panel_rect();
        let trays = [("pack", pack_tray()), ("crafting", recipe_tray())];
        for (name, tray) in trays {
            assert!(
                tray.x0 >= panel.x0 && tray.x1 <= panel.x1 && tray.y0 >= panel.y0,
                "the {name} tray hangs off the panel",
            );
        }
        assert!(
            pack_tray().x1 <= recipe_tray().x0,
            "the pack's tray and the crafting tray share a column of the screen",
        );
        // ...and each holds everything it is the tray for.
        for slot in 0..SLOTS {
            let cell = slot_rect(slot);
            let tray = pack_tray();
            assert!(
                cell.x0 >= tray.x0 && cell.x1 <= tray.x1 && cell.y0 >= tray.y0,
                "slot {slot} hangs out of the pack's tray",
            );
        }
        for part in 0..primitive_shared::equipment::SLOTS {
            let cell = equipment_rect(part);
            let tray = pack_tray();
            assert!(
                cell.x0 >= tray.x0 && cell.x1 <= tray.x1 && cell.y0 >= tray.y0,
                "body square {part} hangs out of the tray it shares with the pack",
            );
        }
        // ...the figure too, and clear of the squares beside it.
        let figure = mannequin_rect();
        assert!(
            figure.x0 >= pack_tray().x0 && figure.y0 >= pack_tray().y0 && figure.y1 <= pack_tray().y1,
            "the figure hangs out of the tray it shares with the pack",
        );
        assert!(figure.x1 < equipment_rect(0).x0, "the figure runs into the body squares");
        // ...and the score line lies in the gap between the two of them,
        // touching neither. It is drawn *over* the tray, so a line one
        // thousandth too wide would be a line drawn across a slot.
        let line = body_divider();
        assert!(line.width() > 0.0, "the body divider has no width to be seen in");
        for part in 0..primitive_shared::equipment::SLOTS {
            assert!(equipment_rect(part).x1 <= line.x0, "the divider covers a body square");
        }
        for slot in 0..SLOTS {
            assert!(slot_rect(slot).x0 >= line.x1, "the divider covers a pack slot");
        }
        for place in 0..visible_recipes().min(RECIPES_LEN) {
            let cell = recipe_rect(place, 0);
            let tray = recipe_tray();
            assert!(
                cell.x0 >= tray.x0 && cell.x1 <= tray.x1 && cell.y0 >= tray.y0,
                "recipe cell {place} hangs out of the crafting tray",
            );
        }
    }

    /// The pack's own controls can be hit with a thumb.
    ///
    /// **There is one kind of them left, and that is the measurement.**
    /// It used to be TIDY PILE as well -- 52 device pixels of a 91-pixel
    /// finger on the phone the complaint came from, which is why it was
    /// floored to a finger and why the header band grew to a finger to
    /// hold it. Both are gone: the button is gone (see the note where it
    /// stood) and the band is a line of text tall again. The way out is a
    /// tap off the panel, measured by
    /// `a_phone_always_has_somewhere_off_the_pack_to_tap`.
    #[test]
    fn the_pack_screens_buttons_are_at_least_a_finger_under_a_thumb() {
        widgets::as_a_phone(|| {
            // At the size a phone starts at, at the one the complaint was
            // made at, and past both -- which is where the rail goes bare
            // and the pack is drawn under the shared growth.
            for size in [1.0, 1.5, 1.65, 2.5, 4.0] {
                let phone = widgets::Layout::for_screen(2712.0 / 1220.0, size);
                lay_out_for(phone);
                let drawn = grow_by(phone);
                const SLACK: f32 = 1e-4;
                let panel = panel_rect();
                // **The four tabs**, which are the control a phone player
                // uses on every visit. **Both ways now.** Across was not
                // checked while the tabs were a strip -- a quarter of the
                // panel is far wider than a finger -- and it is the tight
                // one in a rail: a thumb pressing a tab in a column misses
                // sideways as easily as up and down.
                let rail = rail_rect();
                for index in 0..ALL_TABS.len() {
                    let tab = tab_rect(index);
                    for (side, across) in [("down", tab.height()), ("across", tab.width())] {
                        assert!(
                            across >= widgets::FINGER_SIDE - SLACK
                                && across * drawn >= widgets::FINGER_SIDE - SLACK,
                            "at {size} tab {index} is {:.0} device pixels {side}, against a finger of 91",
                            across * drawn * 610.0,
                        );
                    }
                    assert!(
                        widgets::holds(rail, tab, SLACK) && widgets::holds(panel, rail, SLACK),
                        "at {size} tab {index} has grown out of its rail",
                    );
                }
            }
        });
    }

    #[test]
    fn the_screen_is_centred() {
        let panel = panel_rect();
        assert!(
            (panel.x0 + panel.x1).abs() < 1e-4,
            "the panel runs {} to {}, which is not centred",
            panel.x0,
            panel.x1
        );
    }

    #[test]
    fn slots_and_recipes_never_share_a_pixel() {
        // They are hit-tested in sequence, so an overlap would make one
        // of them unreachable.
        for slot in 0..SLOTS {
            let a = slot_rect(slot);
            for index in 0..visible_recipes().min(RECIPES_LEN) {
                let b = recipe_rect(index, 0);
                let overlaps =
                    a.x0 < b.x1 && a.x1 > b.x0 && a.y0 < b.y1 && a.y1 > b.y0;
                assert!(!overlaps, "slot {slot} overlaps recipe {index}");
            }
        }
    }

    /// A left click at the centre of a slot, which is most of what the
    /// tests below do.
    fn click_slot(screen: &mut InventoryScreen, inventory: &Inventory, slot: usize) -> Option<Intent> {
        screen.set_cursor(Some(centre_of(slot)));
        screen.click(inventory, Button::Left, false)
    }

    #[test]
    fn clicking_a_slot_then_another_asks_for_a_move() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        let (a, b) = (0usize, 15usize);
        assert!(inventory.block_in(a).is_some() && inventory.block_in(b).is_none());

        assert_eq!(
            click_slot(&mut screen, &inventory, a),
            None,
            "picking up is not yet a request"
        );
        assert_eq!(screen.held(), Some(a));

        assert_eq!(
            click_slot(&mut screen, &inventory, b),
            Some(Intent::Move { from: a, to: b })
        );
        assert_eq!(screen.held(), None);
    }

    #[test]
    fn a_right_click_while_holding_asks_for_half_and_keeps_holding() {
        // Dealing a stack out across several slots is one gesture
        // repeated, not a pick-up per slot.
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        click_slot(&mut screen, &inventory, 0);

        screen.set_cursor(Some(centre_of(15)));
        assert_eq!(
            screen.click(&inventory, Button::Right, false),
            Some(Intent::Split { from: 0, to: 15 })
        );
        assert_eq!(screen.held(), Some(0), "the split let go of the stack");
    }

    #[test]
    fn a_right_click_with_empty_hands_asks_for_nothing() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        screen.set_cursor(Some(centre_of(0)));
        assert_eq!(screen.click(&inventory, Button::Right, false), None);
        assert_eq!(screen.held(), None);
    }

    #[test]
    fn shift_clicking_sends_a_stack_the_other_way() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        screen.set_cursor(Some(centre_of(0)));
        assert_eq!(
            screen.click(&inventory, Button::Left, true),
            Some(Intent::QuickMove(0))
        );
        assert_eq!(screen.held(), None, "a quick move started a pick-up as well");
    }

    #[test]
    fn a_snapshot_that_changes_the_held_slot_cancels_the_gesture() {
        // The bug: the pick-up is only an index, so if the server puts
        // something else in that slot -- an item walked over, a craft
        // finishing -- finishing the move would send whatever is there
        // now. That is how a player throws away something untouched.
        let mut screen = InventoryScreen::new();
        let mut inventory = stocked();
        screen.open = true;
        click_slot(&mut screen, &inventory, 0);
        assert_eq!(screen.held(), Some(0));

        inventory.take_from(0, MAX_STACK);
        inventory.add(primitive_shared::types::BLOCK_LOG, 1);
        screen.sync(&inventory);
        assert_eq!(screen.held(), None, "the pick-up survived its stack changing");
    }

    #[test]
    fn a_snapshot_that_leaves_the_held_slot_alone_keeps_the_gesture() {
        let mut screen = InventoryScreen::new();
        let mut inventory = stocked();
        screen.open = true;
        click_slot(&mut screen, &inventory, 0);

        // More of the same block: still the stack they took hold of.
        inventory.add(BLOCK_STONE, 1);
        screen.sync(&inventory);
        assert_eq!(screen.held(), Some(0));
    }

    #[test]
    fn the_screen_never_edits_the_inventory_itself() {
        // The server owns it. A stack moved locally would be undone by
        // the next snapshot, visibly, as it jumped back.
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        let before: Vec<_> = (0..SLOTS).map(|s| inventory.block_in(s)).collect();

        click_slot(&mut screen, &inventory, 0);
        click_slot(&mut screen, &inventory, 15);

        let after: Vec<_> = (0..SLOTS).map(|s| inventory.block_in(s)).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn picking_up_an_empty_slot_does_nothing() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        assert_eq!(click_slot(&mut screen, &inventory, SLOTS - 1), None);
        assert_eq!(screen.held(), None);
    }

    #[test]
    fn clicking_the_same_slot_twice_cancels() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        click_slot(&mut screen, &inventory, 0);
        assert_eq!(
            click_slot(&mut screen, &inventory, 0),
            None,
            "asked for a move onto itself"
        );
        assert_eq!(screen.held(), None);
    }

    #[test]
    fn clicking_outside_the_grid_cancels_rather_than_asking_for_anything() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;

        click_slot(&mut screen, &inventory, 0);
        screen.set_cursor(Some((5.0, 5.0)));
        assert_eq!(screen.click(&inventory, Button::Left, false), None);
        assert_eq!(screen.held(), None);
    }

    #[test]
    fn opening_seeds_the_cursor_so_the_first_click_lands() {
        // The bug this fixes: with no starting position, no CursorMoved
        // has arrived yet and the first click after opening does
        // nothing, which reads as the inventory ignoring the mouse.
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open_at(Some(centre_of(0)));
        assert!(screen.open);
        screen.click(&inventory, Button::Left, false);
        assert_eq!(screen.held(), Some(0), "the first click after opening was dead");
    }

    #[test]
    fn a_click_with_no_cursor_at_all_is_ignored() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open_at(None);
        assert_eq!(screen.click(&inventory, Button::Left, false), None);
    }

    #[test]
    fn on_glass_the_first_tap_on_a_recipe_reads_it_and_the_second_makes_it() {
        let mut screen = InventoryScreen::new();
        screen.set_touch(true);
        let inventory = with_something_to_make();
        screen.open = true;
        let (index, row) = first_offered(&inventory);
        // The same point the drawing puts the cell at: the tap that reads
        // it has to be the one the tooltip then answers.
        screen.set_cursor(Some((row.centre_x(), row.centre_y())));
        assert_eq!(
            screen.click(&inventory, Button::Left, false),
            None,
            "the first tap on a recipe made it before its name was ever shown"
        );
        assert_eq!(
            recipe_at((row.centre_x(), row.centre_y()), 0, &inventory),
            Some(index),
            "the tooltip under the tap is not the recipe the tap chose"
        );
        assert_eq!(
            screen.click(&inventory, Button::Left, false),
            Some(Intent::Craft { index, times: 1 })
        );
        assert_eq!(
            screen.click(&inventory, Button::Left, false),
            Some(Intent::Craft { index, times: 1 }),
            "making a second one should not need reading it again"
        );

        // A tap somewhere else forgets the choice.
        screen.set_cursor(Some(centre_of(0)));
        screen.click(&inventory, Button::Left, false);
        screen.release();
        screen.set_cursor(Some((row.centre_x(), row.centre_y())));
        assert_eq!(screen.click(&inventory, Button::Left, false), None);
    }

    // ---- a finger's bar ----

    /// Taps the middle of a rectangle.
    fn tap(screen: &mut InventoryScreen, inventory: &Inventory, at: Rect) -> Option<Intent> {
        screen.set_cursor(Some((at.centre_x(), at.centre_y())));
        screen.click(inventory, Button::Left, false)
    }

    /// Where a button of the bar the stack in hand comes with is drawn.
    fn bar_button(screen: &InventoryScreen, inventory: &Inventory, choice: crate::ui::split_bar::Choice) -> Rect {
        let bar = screen.split_bar(inventory).expect("a finger's stack came with no bar");
        bar.buttons
            .iter()
            .find(|(c, _)| *c == choice)
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| panic!("the bar has no {choice:?}"))
    }

    /// Taps a button of the bar.
    fn press(screen: &mut InventoryScreen, inventory: &Inventory, choice: crate::ui::split_bar::Choice) -> Option<Intent> {
        let at = bar_button(screen, inventory, choice);
        tap(screen, inventory, at)
    }

    /// What the server does with a pack intent, for the tests that count.
    fn apply(inventory: &mut Inventory, intent: Intent) {
        match intent {
            Intent::SplitSome { from, to, count } => assert!(inventory.split_some_into(from, to, count)),
            Intent::Move { from, to } => assert!(inventory.move_or_merge(from, to)),
            other => panic!("not a move: {other:?}"),
        }
    }

    /// **"На телефоне невозможно разделить слот на части."** A finger
    /// splits one off, a half, and any number, with taps and nothing else
    /// -- and the two squares always add up to what there was.
    #[test]
    fn a_finger_splits_off_one_a_half_and_any_number_with_taps() {
        use crate::ui::split_bar::Choice;
        widgets::with_touch(true, || {
            let mut inventory = Inventory::new();
            inventory.add(BLOCK_STONE, 12);
            let mut screen = InventoryScreen::new();
            screen.set_touch(true);
            screen.open = true;
            assert_eq!(tap(&mut screen, &inventory, slot_rect(0)), None);
            assert_eq!(screen.held(), Some(0), "the tap did not pick the stack up");

            // One.
            assert_eq!(press(&mut screen, &inventory, Choice::One), None);
            let one = tap(&mut screen, &inventory, slot_rect(15)).expect("a split of one sent nothing");
            assert_eq!(one, Intent::SplitSome { from: 0, to: 15, count: 1 });
            apply(&mut inventory, one);
            screen.sync(&inventory);
            assert_eq!(screen.held(), Some(0), "the rest did not stay in hand");
            assert_eq!((inventory.count_in(0), inventory.count_in(15)), (11, 1));

            // Half of what is left, rounded up.
            press(&mut screen, &inventory, Choice::Half);
            let half = tap(&mut screen, &inventory, slot_rect(16)).expect("a half sent nothing");
            assert_eq!(half, Intent::SplitSome { from: 0, to: 16, count: 6 });
            apply(&mut inventory, half);
            screen.sync(&inventory);
            assert_eq!((inventory.count_in(0), inventory.count_in(16)), (5, 6));

            // Any number: the whole five, down two.
            press(&mut screen, &inventory, Choice::All);
            press(&mut screen, &inventory, Choice::Less);
            press(&mut screen, &inventory, Choice::Less);
            let three = tap(&mut screen, &inventory, slot_rect(17)).expect("three sent nothing");
            assert_eq!(three, Intent::SplitSome { from: 0, to: 17, count: 3 });
            apply(&mut inventory, three);
            screen.sync(&inventory);
            assert_eq!((inventory.count_in(0), inventory.count_in(17)), (2, 3));

            // ...and `+` past the stack is the whole stack, which moves it
            // and empties the hand.
            press(&mut screen, &inventory, Choice::One);
            press(&mut screen, &inventory, Choice::More);
            press(&mut screen, &inventory, Choice::More);
            let rest = tap(&mut screen, &inventory, slot_rect(18)).expect("the rest sent nothing");
            assert_eq!(rest, Intent::Move { from: 0, to: 18 });
            apply(&mut inventory, rest);
            assert_eq!(screen.held(), None);
            assert_eq!(inventory.count(BLOCK_STONE), 12, "the taps made or lost stone");
            assert_eq!(
                [15, 16, 17, 18].map(|slot| inventory.count_in(slot)),
                [1, 6, 3, 2],
            );
        });
    }

    /// **A seal goes on and comes off with a finger**: the lump tapped and
    /// then the jug tapped, the pour's two taps, and OPEN on the bar a sealed
    /// jug comes with. No right button and no rest anywhere in it.
    #[test]
    fn a_finger_seals_a_jug_with_two_taps_and_opens_it_from_its_bar() {
        use crate::ui::split_bar::Choice;
        use primitive_shared::seal::{sealed_with, Seal};
        use primitive_shared::types::{jug_of, BLOCK_BEESWAX, BLOCK_CLAY, BLOCK_JUG, BLOCK_RESIN};
        widgets::with_touch(true, || {
            let mut inventory = Inventory::new();
            inventory.put_in_slot(0, primitive_shared::inventory::Stack::new(BLOCK_BEESWAX, 3));
            inventory.put_in_slot(1, primitive_shared::inventory::Stack::new(jug_of(primitive_shared::body::Water::Fresh), 1));
            inventory.put_in_slot(2, primitive_shared::inventory::Stack::new(BLOCK_JUG, 1));
            inventory.put_in_slot(3, primitive_shared::inventory::Stack::new(BLOCK_CLAY, 4));
            inventory.put_in_slot(4, primitive_shared::inventory::Stack::new(BLOCK_RESIN, 1));
            let sealed = sealed_with(&primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_GRAIN, 9), Seal::Clay).unwrap();
            inventory.put_in_slot(5, sealed);
            let mut screen = InventoryScreen::new();
            screen.set_touch(true);
            screen.open = true;

            // Wax on the jug of water: a seal.
            tap(&mut screen, &inventory, slot_rect(0));
            assert_eq!(tap(&mut screen, &inventory, slot_rect(1)), Some(Intent::SealJug { from: 0, jug: 1 }));
            // Resin on the same jug: a seal again, whatever the lump.
            tap(&mut screen, &inventory, slot_rect(4));
            assert_eq!(tap(&mut screen, &inventory, slot_rect(1)), Some(Intent::SealJug { from: 4, jug: 1 }));
            // Clay on an empty jug is a pour, as it always was -- clay is goods
            // a jug takes -- and never a seal on nothing.
            tap(&mut screen, &inventory, slot_rect(3));
            assert_eq!(tap(&mut screen, &inventory, slot_rect(2)), Some(Intent::PourIntoJug { from: 3, jug: 2 }));
            // Wax on an empty jug is the swap it looks like: nothing to seal.
            tap(&mut screen, &inventory, slot_rect(0));
            assert_eq!(tap(&mut screen, &inventory, slot_rect(2)), Some(Intent::Move { from: 0, to: 2 }));

            // A sealed jug's bar has OPEN, and OPEN breaks the seal.
            tap(&mut screen, &inventory, slot_rect(5));
            assert_eq!(press(&mut screen, &inventory, Choice::Unseal), Some(Intent::BreakSeal(5)));
            // ...and a plain jug's bar has no such button.
            tap(&mut screen, &inventory, slot_rect(1));
            assert!(
                screen.split_bar(&inventory).is_some_and(|bar| bar.buttons.iter().all(|(c, _)| *c != Choice::Unseal)),
                "an open jug offered to break a seal it has not got"
            );
        });
        // ...and with a mouse, the right button on it.
        let mut inventory = Inventory::new();
        inventory.put_in_slot(
            7,
            sealed_with(&primitive_shared::inventory::Stack::new(jug_of(primitive_shared::body::Water::Fresh), 1), Seal::Wax).unwrap(),
        );
        let mut screen = InventoryScreen::new();
        screen.open = true;
        assert_eq!(click_slot_with(&mut screen, &inventory, 7, Button::Right), Some(Intent::BreakSeal(7)));
    }

    /// **Every mouse gesture on the pack has a finger's way**, made of
    /// plain taps: no right button, no shift, no hover, no rest.
    #[test]
    fn every_mouse_gesture_on_the_pack_is_a_few_taps_on_glass() {
        use crate::ui::split_bar::Choice;
        widgets::with_touch(true, || {
            let mut inventory = Inventory::new();
            inventory.add(BLOCK_STONE, 12);
            inventory.put_in_slot(3, primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_SEEDS, 9));
            let mut screen = InventoryScreen::new();
            screen.set_touch(true);
            screen.open = true;

            // The shift-click: across, off the belt and up.
            tap(&mut screen, &inventory, slot_rect(0));
            assert_eq!(
                press(&mut screen, &inventory, Choice::Across { up: true }),
                Some(Intent::QuickMove(0)),
            );
            assert_eq!(screen.held(), None, "a stack sent across stayed in hand");

            // The right click with empty hands: tipping a jug out. Only a
            // jug with something in it offers it.
            tap(&mut screen, &inventory, slot_rect(0));
            assert!(screen.split_bar(&inventory).is_some_and(|bar| bar.buttons.iter().all(|(c, _)| *c != Choice::Empty)));
            tap(&mut screen, &inventory, slot_rect(0));
            tap(&mut screen, &inventory, slot_rect(3));
            assert_eq!(
                press(&mut screen, &inventory, Choice::Empty),
                Some(Intent::EmptyJug(3)),
            );

            // The hover: what a stack is, said by the bar it comes with.
            tap(&mut screen, &inventory, slot_rect(0));
            let (_, lines) = widgets::while_recording_text(|| {
                let mut out = Vec::new();
                screen.build_into(
                    FontAtlas::for_test(),
                    &FaceLayers::empty_for_test(),
                    &inventory,
                    &primitive_shared::inventory::Equipment::new(),
                    &Injuries::default(),
                    &Vitals::default(),
                    crate::ui::ladder_screen::Learning::nothing_yet(),
                    Language::English,
                    &mut out,
                );
            });
            let named = crate::ui::names::stack_line(BLOCK_STONE, 12, Language::English);
            assert!(lines.iter().any(|line| line.text == named), "the held stack is not named on glass");
            tap(&mut screen, &inventory, slot_rect(0));

            // The right click on a recipe: as many as can be made.
            let makeable = with_something_to_make();
            let (index, row) = first_offered(&makeable);
            assert_eq!(tap(&mut screen, &makeable, row), None, "the first tap made it");
            let bar = screen.recipe_bar(index, &makeable).expect("a read recipe came with no bar");
            let many = bar.buttons.iter().find(|(c, _)| *c == Choice::All).expect("no ALL").1;
            assert_eq!(
                tap(&mut screen, &makeable, many),
                Some(Intent::Craft { index, times: CRAFT_MANY }),
            );
            let one = bar.buttons.iter().find(|(c, _)| *c == Choice::One).expect("no 1").1;
            assert_eq!(tap(&mut screen, &makeable, one), Some(Intent::Craft { index, times: 1 }));
        });
    }

    /// **A mouse never sees the bar**, and moves a stack exactly as it did.
    #[test]
    fn a_mouse_never_sees_a_fingers_bar() {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 12);
        let mut screen = InventoryScreen::new();
        screen.open = true;
        tap(&mut screen, &inventory, slot_rect(0));
        assert!(screen.split_bar(&inventory).is_none(), "a mouse's stack came with a finger's bar");
        assert_eq!(tap(&mut screen, &inventory, slot_rect(15)), Some(Intent::Move { from: 0, to: 15 }));
    }

    /// **The bar, from every square of both slot pages, in every language:
    /// on the page, off its own square, a finger per button, and every
    /// word inside the button it is on.**
    #[test]
    fn a_fingers_bar_stays_on_the_page_and_off_its_square_from_every_square() {
        widgets::with_touch(true, || {
            let (pack, worn) = a_stuffed_pack();
            for tab in [Tab::Pack, Tab::Backpack] {
                for place in 0..SLOTS {
                    let Some(slot) = slot_in_place(tab, place) else { continue };
                    let mut screen = InventoryScreen::new();
                    screen.set_touch(true);
                    screen.open = true;
                    screen.sync(&pack);
                    screen.set_tab(tab);
                    tap(&mut screen, &pack, slot_rect(place));
                    assert_eq!(screen.held(), Some(slot), "{tab:?}: square {place} did not pick up");
                    let bar = screen.split_bar(&pack).expect("no bar");
                    assert!(
                        widgets::holds(page_bounds(), bar.plate, 1e-4),
                        "{tab:?}: the bar from square {place} leaves the page",
                    );
                    assert!(
                        !widgets::crossing(bar.plate, slot_rect(place), 0.0),
                        "{tab:?}: the bar covers square {place}, the one it is about",
                    );
                    for (choice, rect) in &bar.buttons {
                        assert!(rect.width() >= widgets::FINGER_SIDE - 1e-5 && rect.height() >= widgets::FINGER_SIDE - 1e-5);
                        assert_eq!(bar.at((rect.centre_x(), rect.centre_y())), Some(*choice));
                    }
                }
            }
            // Every word the bar writes, in every language, fits the
            // button it is on at the size the button letters it -- the
            // two words that are words, since the rest are `1`, `1/2`, a
            // sign and an arrow.
            let button = Rect::new(0.0, 0.0, crate::ui::split_bar::BUTTON_WIDE, crate::ui::split_bar::BUTTON_TALL);
            for &language in Language::ALL {
                for msg in [Msg::SplitAll, Msg::PourOut] {
                    let word = language.text(msg);
                    let scale = widgets::button_label_scale(button, word, 1.0);
                    assert!(
                        widgets::ink_width(word, scale) <= button.width() - 6.0 * widgets::SKIN_TEXEL,
                        "{language:?}: {word:?} runs onto the lip of its button",
                    );
                    assert!(scale >= 0.55, "{language:?}: {word:?} is lettered at {scale}, too small to read");
                }
            }
            let _ = worn;
        });
    }

    #[test]
    fn with_a_mouse_one_click_on_a_recipe_still_makes_it() {
        let mut screen = InventoryScreen::new();
        let inventory = with_something_to_make();
        screen.open = true;
        let (index, row) = first_offered(&inventory);
        screen.set_cursor(Some((row.centre_x(), row.centre_y())));
        assert_eq!(
            screen.click(&inventory, Button::Left, false),
            Some(Intent::Craft { index, times: 1 }),
            "the read-first rule for fingers reached the mouse"
        );
    }

    #[test]
    fn clicking_a_recipe_asks_for_it() {
        let mut screen = InventoryScreen::new();
        let inventory = with_something_to_make();
        screen.open = true;
        // The cell that is *drawn* first, and whatever recipe is
        // standing in it -- the two are no longer the same number, and
        // the click has to ask for the recipe rather than the position.
        let (index, row) = first_offered(&inventory);
        screen.set_cursor(Some((row.centre_x(), row.centre_y())));
        assert_eq!(
            screen.click(&inventory, Button::Left, false),
            Some(Intent::Craft { index, times: 1 })
        );
        assert_eq!(
            screen.click(&inventory, Button::Right, false),
            Some(Intent::Craft {
                index,
                times: CRAFT_MANY
            }),
            "a right click on a recipe should make as many as it can"
        );
    }

    /// **The header band holds a title and the way to the journal, and
    /// nothing in it asks the server for anything.**
    ///
    /// What is left of `the_tidy_button_is_reachable_and_only_tidies`,
    /// and it is the opposite assertion: that test said the button did
    /// not cover a slot, and the property now is that no click in the
    /// band reaches a slot, a recipe or a tab. The one thing pressed up
    /// there is RECIPES or MAP (`journal_button_rect`), which turns to a
    /// page of the journal and tells the server nothing -- and a click
    /// anywhere else in the band is nothing at all.
    #[test]
    fn nothing_in_the_header_band_asks_the_server_for_anything() {
        let inventory = stocked();
        for touch in [false, true] {
            widgets::with_touch(touch, || {
                // The page's part of the panel: the band runs from the
                // rail to the frame, and the rail beside it is the one
                // place up there that is pressed -- on purpose, and
                // checked by `every_tab_is_clicked_where_it_is_drawn_and_on_nothing_else`.
                let panel = page_rect();
                // Inside the frame, because a point exactly on the
                // panel's edge is outside it and closes the screen --
                // which is the tap-off-the-panel gesture doing its job
                // rather than anything in the band answering.
                let band = Rect::new(
                    panel.x0 + widgets::PANEL_BORDER,
                    panel.y1 - header_height(),
                    panel.x1 - widgets::PANEL_BORDER,
                    panel.y1 - widgets::PANEL_BORDER,
                );
                // Across the whole width of it, because the button stood
                // at the right end and the title at the left, and a
                // control that comes back will come back in one of them.
                for step in 0..=20 {
                    let x = band.x0 + band.width() * step as f32 / 20.0;
                    let at = (x, band.centre_y());
                    assert_eq!(tab_at(at), None, "a tab has climbed into the title band");
                    assert_eq!(slot_place_at(at), None, "a slot is under the title");
                    assert_eq!(recipe_at(at, 0, &inventory), None, "a recipe is under the title");
                    let mut screen = InventoryScreen::new();
                    screen.open = true;
                    screen.set_cursor(Some(at));
                    assert_eq!(
                        screen.click(&inventory, Button::Left, false),
                        journal_button_at(at, primitive_shared::trail::carries_map(&inventory)).map(Intent::Journal),
                        "a click at {at:?} in the title band asked for something other than a page of the journal",
                    );
                }
            });
        }
    }


    // ---- RECIPES and MAP in the title band ----

    /// The windows the journal's buttons are measured on: a desktop, and
    /// the two phones the owner plays on, each with the pointer it has.
    const JOURNAL_WINDOWS: [(&str, f32, bool); 3] = [
        ("1920x1080 desktop", 1920.0 / 1080.0, false),
        ("1280x720 phone", 1280.0 / 720.0, true),
        ("2400x1080 phone", 2400.0 / 1080.0, true),
    ];

    /// Every interface size the setting offers, and past it.
    const JOURNAL_SIZES: [f32; 7] = [0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 4.0];

    /// Runs `body` on each window and size with the pack laid out for it,
    /// handing it the window's name, its layout and the pack's growth.
    fn on_every_window(mut body: impl FnMut(&str, widgets::Layout, f32)) {
        for (name, aspect, touch) in JOURNAL_WINDOWS {
            widgets::pretend_touch(Some(touch));
            for size in JOURNAL_SIZES {
                let layout = widgets::Layout::for_screen(aspect, size);
                lay_out_for(layout);
                body(&format!("{name} at {size}"), layout, grow_by(layout));
            }
        }
        widgets::pretend_touch(None);
    }

    fn with_a_map() -> Inventory {
        let mut pack = Inventory::new();
        pack.put_in_slot(7, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_MAP, 1));
        pack
    }

    /// **RECIPES and MAP are pressed where they are drawn**, on a desktop
    /// and on both phones at every interface size: the rectangle the build
    /// placed (what the interface editor outlines) is the one the hit test
    /// answers for, and a press at its middle -- grown onto the glass the
    /// way the frame grows the pack, and read back the way the frame reads
    /// a finger -- asks for that page and nothing else.
    #[test]
    fn the_book_and_the_map_are_pressed_where_they_are_drawn_on_every_window() {
        let font = FontAtlas::for_size(32, 1_000);
        let layers = FaceLayers::empty_for_test();
        on_every_window(|name, layout, scale| {
            for pack in [Inventory::new(), with_a_map()] {
                let carries = primitive_shared::trail::carries_map(&pack);
                let mut screen = InventoryScreen::new();
                screen.open = true;
                let (_, placed) = crate::ui::style::while_recording_places(|| screen.build(font, &layers, &pack, 1.0, Language::English));
                for page in JOURNAL_PAGES {
                    let Some(rect) = journal_button_rect(page, carries) else { continue };
                    let id = format!("inventory.{}", journal_button_id(page));
                    let drawn = placed.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("{name}: {id} was not placed by the build"));
                    assert_eq!(drawn.at, Some(rect), "{name}: {id} is drawn somewhere other than where it is pressed");
                    let on_glass = (rect.centre_x() * scale, rect.centre_y() * scale);
                    screen.set_cursor(Some(layout.hit(on_glass, scale)));
                    assert_eq!(
                        screen.click(&pack, Button::Left, false),
                        Some(Intent::Journal(page)),
                        "{name}: a press on the middle of {id} did not ask for its page",
                    );
                }
            }
        });
    }

    /// **On glass both buttons are a finger, both ways**, at every interface
    /// size, in the authored units and as drawn -- the measure the rail's
    /// tabs are held to. A desktop's are the title's own height.
    #[test]
    fn on_glass_the_book_and_the_map_are_at_least_a_finger_both_ways() {
        const SLACK: f32 = 1e-4;
        on_every_window(|name, _, drawn| {
            if !widgets::touch_layout() {
                return;
            }
            for page in JOURNAL_PAGES {
                let Some(rect) = journal_button_rect(page, true) else { continue };
                for (side, across) in [("tall", rect.height()), ("wide", rect.width())] {
                    assert!(
                        across >= widgets::FINGER_SIDE - SLACK && across * drawn >= widgets::FINGER_SIDE - SLACK,
                        "{name}: {page:?} is {across:.3} {side}, under a finger of {:.3}",
                        widgets::FINGER_SIDE,
                    );
                }
            }
        });
    }

    /// **MAP is there only with a map in the pack, and RECIPES always** --
    /// and RECIPES does not move when MAP arrives, because the one that is
    /// always there is the one a thumb learns.
    #[test]
    fn map_is_offered_only_with_a_map_and_recipes_always_in_the_same_place() {
        use crate::ui::journal::Tab;
        on_every_window(|name, _, _| {
            assert_eq!(journal_button_rect(Tab::Map, false), None, "{name}: MAP offered with no map to open");
            let alone = journal_button_rect(Tab::Recipes, false).unwrap_or_else(|| panic!("{name}: no RECIPES without a map"));
            assert!(journal_button_rect(Tab::Map, true).is_some(), "{name}: a map in the pack and no MAP");
            assert_eq!(journal_button_rect(Tab::Recipes, true), Some(alone), "{name}: RECIPES moved when MAP arrived");
            assert_eq!(journal_button_rect(Tab::Give, true), None, "{name}: the pack offers the operator's page");
            // ...and with no map, the place MAP would stand is nothing to
            // press: it falls through to whatever is under it.
            let map_place = Rect::new(alone.x0 - 0.05, alone.y0, alone.x0 - 0.01, alone.y1);
            assert_eq!(journal_button_at((map_place.centre_x(), map_place.centre_y()), false), None, "{name}: a hidden MAP still pressed");
        });
    }

    /// **The buttons stand in the title band, clear of the title and of
    /// each other**, in every language, on both rails: inside the page's
    /// part of the panel and its frame, above the rule, and right of where
    /// the longest title any language writes there ends.
    #[test]
    fn the_book_and_the_map_stay_in_the_title_band_clear_of_the_title() {
        use crate::ui::journal::Tab as Page;
        on_every_window(|name, _, _| {
            let page = page_rect();
            let band_floor = page.y1 - header_height() + widgets::RULE_THICKNESS;
            let recipes = journal_button_rect(Page::Recipes, true).expect("RECIPES");
            let map = journal_button_rect(Page::Map, true).expect("MAP");
            assert!(map.x1 <= recipes.x0, "{name}: MAP and RECIPES overlap");
            for rect in [recipes, map] {
                assert!(
                    rect.x1 <= page.x1 - widgets::PANEL_BORDER + 1e-5
                        && rect.y1 <= page.y1 - widgets::PANEL_BORDER + 1e-5
                        && rect.y0 >= band_floor - 1e-5,
                    "{name}: {rect:?} is out of the title band",
                );
            }
            let longest = Language::ALL
                .iter()
                .flat_map(|language| {
                    [Msg::Inventory].into_iter().chain(ALL_TABS.map(Tab::label)).map(move |msg| language.text(msg))
                })
                .map(|text| widgets::measure(text, widgets::title_scale()))
                .fold(0.0, f32::max);
            let title_end = page.x0 + widgets::PANEL_BORDER + 0.008 + longest;
            assert!(title_end < map.x0, "{name}: the longest title ends at {title_end:.3}, over MAP at {:.3}", map.x0);
        });
    }

    /// **The finger-deep band costs a phone none of the pack**: on both
    /// phones, at every interface size, the pack is still drawn at the
    /// growth every centred screen shares -- not shrunk to fit -- and its
    /// height is still not the one that growth is measured by (a chest's
    /// is). If either went red, the band would be taking the room the
    /// tidy button's band once took. See [`header_height`].
    #[test]
    fn the_journal_buttons_cost_a_phone_none_of_the_pack() {
        on_every_window(|name, layout, scale| {
            if !widgets::touch_layout() {
                return;
            }
            assert!(
                (scale - widgets::screen_growth(layout)).abs() < 1e-5,
                "{name}: the pack is drawn at {scale:.3}, under the shared {:.3}",
                widgets::screen_growth(layout),
            );
            assert!(
                content_extent().1 <= crate::ui::chest_screen::chest_extent().1,
                "{name}: the pack's height ({:.3}) is what every screen's growth is measured by now",
                content_extent().1,
            );
        });
    }

    /// **A press on RECIPES with a stack in hand puts the stack back**:
    /// the pack shuts for the book, and a gesture whose source is on a
    /// screen that is not up is a gesture that finishes somewhere unseen.
    #[test]
    fn pressing_recipes_with_a_stack_in_hand_puts_the_stack_back() {
        let pack = stocked();
        let mut screen = InventoryScreen::new();
        screen.open = true;
        click_slot(&mut screen, &pack, 0);
        assert!(screen.held().is_some());
        let rect = journal_button_rect(crate::ui::journal::Tab::Recipes, false).expect("RECIPES");
        screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        assert_eq!(screen.click(&pack, Button::Left, false), Some(Intent::Journal(crate::ui::journal::Tab::Recipes)));
        assert_eq!(screen.held(), None, "the stack stayed in hand across the book");
    }

    #[test]
    fn closing_mid_move_forgets_the_pick_up() {
        let mut screen = InventoryScreen::new();
        let inventory = stocked();
        screen.open = true;
        click_slot(&mut screen, &inventory, 0);
        screen.close();
        assert_eq!(screen.held(), None);
    }

    #[test]
    fn a_closed_screen_draws_nothing() {
        let screen = InventoryScreen::new();
        let inventory = stocked();
        assert!(screen
            .build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &inventory,
                1.0,
                Language::English,
            )
            .is_empty());
    }

    /// Draws the screen to a PNG, for looking at.
    ///
    /// Not a check -- it asserts nothing. It exists because the only
    /// other way to see this screen is to build the client, start a
    /// world and press I, and a layout is the kind of thing that has to
    /// be *looked* at: text over text, a column off its grid and a
    /// number in the wrong corner all pass every assertion in this file.
    ///
    /// ```text
    /// cargo test -p primitive_client --lib -- --ignored dump
    /// ```
    ///
    /// Writes `inventory_screen.png` into `target/` (or `$PRIMITIVE_UI_DUMP`).
    /// Block icons have no textures here, so they come out as flat
    /// squares; everything else -- panels, borders, glyphs -- is exactly
    /// what the game draws.
    ///
    /// `PRIMITIVE_UI_TAB=health|pack|rucksack` picks the page. The
    /// rucksack page comes with a rucksack on, because there is no other
    /// state it exists in.
    #[test]
    #[ignore = "diagnostic: writes a picture of the screen"]
    fn dump_the_screen_to_a_png() {
        const WIDTH: u32 = 1600;
        const HEIGHT: u32 = 900;

        let mut screen = InventoryScreen::new();
        screen.open = true;
        let page = std::env::var("PRIMITIVE_UI_TAB").unwrap_or_default();
        screen.set_tab(match page.as_str() {
            "health" => Tab::Health,
            "rucksack" => Tab::Backpack,
            _ => Tab::Pack,
        });
        let mut inventory = stocked();
        inventory.add(primitive_shared::types::BLOCK_LOG, 12);
        inventory.add(primitive_shared::types::BLOCK_COBBLESTONE, MAX_STACK);
        inventory.add(primitive_shared::types::BLOCK_LEAVES, 30);
        inventory.add(primitive_shared::types::BLOCK_SAND, 7);
        // Two states, because the overlays are the parts most likely to
        // land somewhere silly: the tooltip under the pointer, and the
        // stack riding it once something has been picked up.
        let carrying = std::env::var("PRIMITIVE_UI_HELD").is_ok();
        let over_recipe = std::env::var("PRIMITIVE_UI_RECIPE").is_ok();
        screen.set_cursor(Some(centre_of(3)));
        if over_recipe {
            let row = recipe_rect(4, 0); // turf: two different ingredients
            screen.set_cursor(Some((row.centre_x(), row.centre_y())));
        }
        if carrying {
            screen.click(&inventory, Button::Left, false);
            let over = slot_rect(HOTBAR_SLOTS + 4);
            screen.set_cursor(Some((over.centre_x(), over.centre_y())));
        }
        let mut worn = primitive_shared::inventory::Equipment::new();
        if screen.tab() == Tab::Backpack {
            inventory.open_backpack();
            worn.wear(primitive_shared::inventory::Stack::new(
                primitive_shared::types::BLOCK_RUCKSACK,
                1,
            ));
            inventory.put_in_slot(
                primitive_shared::inventory::BACKPACK_RANGE.start,
                primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_FLINT, 9),
            );
        }
        // Something wrong with the body, so the health page's right-hand
        // column has something in it -- a page of "no wounds" cannot show
        // whether a list of them fits.
        let mut hurt = Injuries::default();
        hurt.inflict(Part::LeftArm, primitive_shared::injury::Kind::Cut, 0.7);
        hurt.inflict(Part::RightLeg, primitive_shared::injury::Kind::Fracture, 0.5);
        let vitals = Vitals {
            detailed: false,
            health: 0.62,
            nourishment: 0.41,
            stamina: 0.72,
            body: crate::ui::hud::BodyGauges {
                hydration: 0.28,
                fatigue: 0.66,
                wetness: 0.5,
                grime: 0.7,
                recovery: 0.74,
                diet_groups: 2,
                ..crate::ui::hud::BodyGauges::default()
            },
        };
        let mut vertices = Vec::new();
        screen.build_into(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &inventory,
            &worn,
            &hurt,
            &vitals,
            crate::ui::ladder_screen::Learning::nothing_yet(),
            Language::English,
            &mut vertices,
        );

        let path = std::env::var("PRIMITIVE_UI_DUMP")
            .unwrap_or_else(|_| "target/inventory_screen.png".to_string());
        widgets::dump_to_png(&vertices, WIDTH, HEIGHT, &path);
        println!("wrote {path}");
    }

    // ---- the three tabs ----

    /// A pack with a rucksack on its back and its ten extra squares
    /// open, which is the only state the third tab exists in.
    fn with_a_rucksack() -> (Inventory, primitive_shared::inventory::Equipment) {
        let mut pack = stocked();
        pack.open_backpack();
        let mut worn = primitive_shared::inventory::Equipment::new();
        assert!(
            worn.wear(primitive_shared::inventory::Stack::new(
                primitive_shared::types::BLOCK_RUCKSACK,
                1
            ))
            .is_none(),
            "a rucksack would not go on"
        );
        (pack, worn)
    }

    /// The pack the layout guards are run against: **the content that
    /// breaks layouts, not the content a tidy player has.**
    ///
    /// Every square full, counts in three digits, the longest item names
    /// either alphabet owns, a rucksack worn and its ten squares full
    /// too. `stocked()` is five stones and three dirt, and every guard
    /// below used to be checked against it -- so the readout under the
    /// belt said `12 kg` where a real pack says `8420 кг при себе
    /// скорость 15%`, and a line that runs off the panel only when the
    /// pack is full is a line that runs off the panel.
    ///
    /// Deliberately the same shape as `snapshot::a_stuffed_pack`, which
    /// is what the PNGs are taken of: a guard and a picture that
    /// disagree about the fixture are a guard and a picture that cannot
    /// be read against each other.
    fn a_stuffed_pack() -> (Inventory, primitive_shared::inventory::Equipment) {
        use primitive_shared::inventory::Stack;
        use primitive_shared::types::*;
        let (mut pack, mut worn) = with_a_rucksack();
        pack.put_in_slot(5, Stack::new(BLOCK_BRICK_COURSES, 999));
        pack.put_in_slot(7, Stack::new(BLOCK_PEGGED_BIRCH_PLANKS, 640));
        pack.put_in_slot(8, Stack::worn(BLOCK_COPPER_PICKAXE, 1, 3));
        let filler = [
            BLOCK_COBBLESTONE, BLOCK_LOG, BLOCK_PLANKS, BLOCK_COAL, BLOCK_CLAY,
            BLOCK_FLINT, BLOCK_STICK, BLOCK_COPPER_ORE, BLOCK_SAND, BLOCK_VESSEL,
        ];
        for slot in 0..SLOTS {
            if pack.slots()[slot].is_none() {
                pack.put_in_slot(
                    slot,
                    Stack::new(filler[slot % filler.len()], 100 + (slot as u32 * 37) % 800),
                );
            }
        }
        for square in 0..BACKPACK_SLOTS {
            pack.put_in_slot(
                SLOTS + square,
                Stack::new(filler[square % filler.len()], 7 + square as u32 * 61),
            );
        }
        // Something on every body square as well: an empty one draws a
        // ghost and no wear bar, and a square that draws nothing is a
        // square a layout mistake hides in.
        worn.wear(Stack::new(BLOCK_WOOL_TUNIC, 1));
        worn.wear(Stack::new(BLOCK_LEATHER_CAP, 1));
        (pack, worn)
    }

    // ---- the type scale, and text that stays out of the way ----
    //
    // The player's two complaints about these screens were one sentence
    // -- "в инвентаре текст заходит на элементы, и то слишком крупный,
    // то наоборот" -- and they are two properties: nothing is written
    // over anything, and the same kind of thing is the same size
    // everywhere. Both were true only as far as somebody had last
    // looked at a PNG. These are the three tests that hold them.

    /// One page of the pack as it was actually drawn: what was written
    /// on it and what furniture was put down under it.
    ///
    /// **A struct rather than the four-tuple this used to be**, which
    /// had grown a `#[allow(clippy::type_complexity)]` over it and was
    /// about to grow a fifth member. The fifth member is the one that
    /// matters: the same page is a different layout under a finger, and
    /// every guard below used to be checked on a desktop only.
    struct Page {
        tab: Tab,
        language: Language,
        /// Whether this page was laid out for a finger.
        touch: bool,
        /// Which rail it was laid out with: every guard runs on both,
        /// because the bare rail is a different panel and a different
        /// page left edge.
        rail: Rail,
        /// **The panel as it was while this page was drawn**, and the
        /// controls with it. Not `panel_rect()` asked again at assertion
        /// time: the panel is a different height under a finger, so a
        /// guard that measured a phone's page against a desktop's panel
        /// would report the title hanging off the top of a screen it is
        /// comfortably inside -- which is exactly what the first run of
        /// `nothing_on_the_pack_is_drawn_outside_the_panel` did.
        panel: Rect,
        controls: Vec<Rect>,
        lines: Vec<crate::ui::widgets::Written>,
        furniture: Vec<crate::ui::widgets::Placed>,
    }

    impl Page {
        /// What a failure says it was looking at.
        fn where_(&self) -> String {
            format!(
                "{:?}/{:?}/{}/{:?}",
                self.tab,
                self.language,
                if self.touch { "phone" } else { "desktop" },
                self.rail,
            )
        }

        /// Every rule scored on this page.
        fn rules(&self) -> impl Iterator<Item = Rect> + '_ {
            self.furniture
                .iter()
                .filter(|p| p.what == crate::ui::widgets::Furniture::Rule)
                .map(|p| p.rect)
        }

        /// Every cell of every grid on it.
        fn cells(&self) -> impl Iterator<Item = Rect> + '_ {
            self.furniture
                .iter()
                .filter(|p| p.what == crate::ui::widgets::Furniture::Cell)
                .map(|p| p.rect)
        }
    }

    /// Every page of the pack, in every language, on both kinds of
    /// pointer, with a pack that is full and named at its longest.
    ///
    /// **Both kinds of pointer is the widening this pass is about.** The
    /// pack is authored in one space and scaled, so INTERFACE SIZE
    /// cannot move one thing past another -- but `widgets::tappable`
    /// can, and did: the tab strip and the header band are two of the
    /// three things on this screen whose height depends on what is
    /// pointing at them, and on a phone the header was twice the desktop
    /// one. Every guard under here now runs over `[false, true]`, which
    /// is the whole of the difference between the two layouts.
    fn every_page_drawn() -> Vec<Page> {
        let (pack, worn) = a_stuffed_pack();
        let mut hurt = Injuries::default();
        hurt.inflict(Part::LeftArm, primitive_shared::injury::Kind::Cut, 0.8);
        hurt.inflict(Part::RightLeg, primitive_shared::injury::Kind::Fracture, 0.9);
        let vitals = Vitals {
            detailed: false,
            health: 0.34,
            nourishment: 0.22,
            stamina: 0.61,
            body: crate::ui::hud::BodyGauges {
                hydration: 0.45,
                fatigue: 0.82,
                wetness: 0.5,
                grime: 0.65,
                recovery: 0.72,
                diet_groups: 2,
                ..crate::ui::hud::BodyGauges::default()
            },
        };
        let mut pages = Vec::new();
        for (shape, touch) in [Rail::Worded, Rail::Bare]
            .into_iter()
            .flat_map(|shape| [(shape, false), (shape, true)])
        {
            under(shape, || crate::ui::widgets::with_touch(touch, || {
                for &language in Language::ALL {
                    for tab in ALL_TABS {
                        let mut screen = InventoryScreen::new();
                        screen.open = true;
                        screen.sync(&pack);
                        screen.set_tab(tab);
                        // **No cursor.** The tooltip and the stack in
                        // hand are drawn *at* the pointer and are meant
                        // to cover what is under them; a test that
                        // counted those as overlaps would be a test
                        // nobody could make pass.
                        //
                        // **With the skin on**, because the lip is the
                        // picture's and a screen drawn without one has
                        // no lip to climb.
                        let ((_, lines), furniture) =
                            crate::ui::widgets::while_recording_furniture(|| {
                                crate::ui::widgets::while_recording_text(|| {
                                    crate::ui::widgets::with_skin(1, || {
                                        let mut out = Vec::new();
                                        screen.build_into(
                                            FontAtlas::for_test(),
                                            &FaceLayers::empty_for_test(),
                                            &pack,
                                            &worn,
                                            &hurt,
                                            &vitals,
                                            crate::ui::ladder_screen::Learning::nothing_yet(),
                                            language,
                                            &mut out,
                                        );
                                    })
                                })
                            });
                        // A recorder that answered nothing would make
                        // every check below pass by drawing nothing,
                        // which is the one way a layout test can lie.
                        assert!(
                            !lines.is_empty(),
                            "{tab:?}/{language:?} wrote nothing at all"
                        );
                        pages.push(Page {
                            tab,
                            language,
                            touch,
                            rail: shape,
                            panel: panel_rect(),
                            controls: pack_controls(),
                            lines,
                            furniture,
                        });
                    }
                }
            }));
        }
        // The same, for the furniture: only the grids have cells, so it
        // is asked across the pages rather than on each.
        assert!(
            pages.iter().any(|page| !page.furniture.is_empty()),
            "the recorder saw no cells on any page of the pack",
        );
        pages
    }

    /// **No reading on the body page is written through the bar beside
    /// it**, in any of the four languages.
    ///
    /// The column used to be a written-down 0.50 whose comment said it
    /// had been measured against Polish. It had been, once, at a size
    /// the page no longer writes at: `roznorodnosc jedzenia` is 0.68
    /// across at `size::body()`, so the Polish page drew its longest label
    /// straight through the bar. A number somebody measured by hand is a
    /// number that goes stale silently; this is what stops it.
    #[test]
    fn no_reading_on_the_body_page_is_written_through_the_bar_beside_it() {
        for page in every_page_drawn() {
            if page.tab != Tab::Health {
                continue;
            }
            // The bars and the readings are drawn from the same
            // `label_width` the labels are, so the one thing worth
            // asserting is that no two lines on a row touch -- which
            // `no_two_lines_the_pack_writes_are_drawn_over_each_other`
            // already says. What this adds is the bar, which is not
            // text: every label has to end before the first bar starts.
            let bar_left = page
                .lines
                .iter()
                // A reading is a figure, or -- unless the numbers were
                // asked for -- one of the state words (`ui::words`).
                .filter(|line| {
                    line.text.ends_with('%')
                        || crate::ui::words::VITAL_WORDS.iter().any(|&word| page.language.text(word) == line.text)
                })
                .map(|line| line.rect.x0)
                .fold(f32::INFINITY, f32::min);
            assert!(bar_left.is_finite(), "{}: the body page printed no readings", page.where_());
            let bar_left = bar_left - VITAL_BAR - 0.020;
            // Only the rows' own labels, which are the lines that begin
            // exactly at the column the marks leave -- the title and the
            // tabs are over this page too and neither is a row of it.
            let words_left = under(page.rail, || grid_left() - body_column_width())
                + VITAL_MARK
                + VITAL_MARK_GAP;
            for line in &page.lines {
                if (line.rect.x0 - words_left).abs() > 1e-4 {
                    continue;
                }
                assert!(
                    line.rect.x1 <= bar_left + 1e-4,
                    "{}: {:?} reaches {} and the bars start at {bar_left}",
                    page.where_(),
                    line.text,
                    line.rect.x1,
                );
            }
        }
    }

    /// **A label either sits wholly inside a slot or wholly clear of
    /// every slot, and nothing straddles one.**
    ///
    /// The two cases are the count stamped in a square's corner, which
    /// belongs there, and everything else, which does not. What this
    /// catches is the third case: a caption drawn across the top row of
    /// the grid it names, or a heading whose last letters lie on the
    /// first slot. That is what "текст заходит на элементы" is, and no
    /// test the pack had could see it -- the vertex list says where a
    /// glyph is, not which line it belongs to. See
    /// `widgets::while_recording_text`.
    #[test]
    fn nothing_the_pack_writes_straddles_the_edge_of_a_slot() {
        // **Only the squares that page draws.** The body page and the
        // path page are pages of writing with no slot on them at all,
        // and measuring their text against a grid that is not there
        // would fail on `22%` sitting where a slot would have been.
        // On the rail the page was drawn with: the bare rail moves every
        // square of the pack a little to the left.
        let squares = || -> Vec<Rect> {
            (0..SLOTS)
                .map(slot_rect)
                .chain((0..primitive_shared::equipment::SLOTS).map(equipment_rect))
                .chain((0..visible_recipes()).map(|place| recipe_rect(place, 0)))
                .collect()
        };
        for page in every_page_drawn() {
            if matches!(page.tab, Tab::Health | Tab::Learn) {
                continue;
            }
            let squares = under(page.rail, squares);
            for line in &page.lines {
                for square in &squares {
                    assert!(
                        !widgets::crossing(line.rect, *square, 0.0)
                            || widgets::holds(*square, line.rect, 1e-4),
                        "{}: {:?} is written across the edge of a slot \
                         ({:?} against {square:?})",
                        page.where_(),
                        line.text,
                        line.rect,
                    );
                }
            }
        }
    }

    /// **No two lines are drawn on top of each other.**
    ///
    /// The exception is a line drawn twice at the same place, which is a
    /// shadow -- `hud::readout` and the slot counts both draw a dark
    /// copy a pixel behind a bright one, and that is one line as far as
    /// a reader is concerned.
    ///
    /// This is the test that found `СОЗДАНИЕ` and `1-20 из 23` sharing a
    /// row two hundredths and two sizes apart.
    #[test]
    fn no_two_lines_the_pack_writes_are_drawn_over_each_other() {
        for page in every_page_drawn() {
            for (i, a) in page.lines.iter().enumerate() {
                for b in &page.lines[i + 1..] {
                    if a.text == b.text {
                        continue;
                    }
                    // A hair of tolerance: a glyph cell carries two rows
                    // of descender space that most lines leave empty, so
                    // two stacked lines touch by a pixel without either
                    // of them being readable as over the other.
                    let slack = crate::ui::widgets::PIXEL * 1.5;
                    assert!(
                        !widgets::crossing(a.rect, b.rect, slack),
                        "{}: {:?} is drawn over {:?}",
                        page.where_(),
                        a.text,
                        b.text,
                    );
                }
            }
        }
    }

    /// **Nothing the pack writes is drawn over the rule under its own
    /// title.**
    ///
    /// **The watchdog for the complaint this pass answers**, in the
    /// player's words: "текст inventory не правильно лежит". It did. The
    /// title band was 0.088 deep on a desktop, `panel_header` centred
    /// the title in the whole of it, and the scored line along its floor
    /// is four texels thick -- so the rule came up through the bottom
    /// fifth of `ИНВЕНТАРЬ`, of `CHEST`, of `KILN`, of every title in
    /// the game. Neither of the two guards above could see it: one
    /// compares lines of text to each other and a rule is not text, and
    /// the other compares text to *cells* and a rule is not a cell.
    ///
    /// So `Painter::rule` records itself now (see
    /// `widgets::Furniture::Rule`), the title is centred in the room
    /// above its rule rather than in the band that contains it, and
    /// `widgets::title_band()` is the depth that leaves such a room.
    ///
    /// The ink, not the cell: a heading in capitals puts nothing in the
    /// bottom two rows of its own box, and a rule two thirds of a pixel
    /// into that emptiness is a rule nobody can see -- see
    /// `widgets::descender_slack`.
    #[test]
    fn nothing_the_pack_writes_is_drawn_over_a_scored_rule() {
        let mut seen = 0;
        for page in every_page_drawn() {
            for rule in page.rules() {
                seen += 1;
                for line in &page.lines {
                    let ink = Rect::new(
                        line.rect.x0,
                        line.rect.y0 + widgets::descender_slack(line.scale),
                        line.rect.x1,
                        line.rect.y1,
                    );
                    assert!(
                        !widgets::crossing(ink, rule, widgets::PIXEL * 0.25),
                        "{}: the rule at {rule:?} is drawn through {:?} at {:?}",
                        page.where_(),
                        line.text,
                        line.rect,
                    );
                }
            }
        }
        // The pack scores exactly one rule -- the one under its title --
        // on every page, in every language, under either pointer, on
        // either rail. A
        // recorder that saw none would make the whole of the above pass
        // by looking at nothing.
        assert_eq!(
            seen,
            ALL_TABS.len() * Language::ALL.len() * 2 * 2,
            "the recorder did not see the rule under the title on every page",
        );
    }

    /// **Nothing on the pack is drawn outside the panel it belongs to.**
    ///
    /// Every line of text and every control, against the panel less its
    /// own stitched frame. "Не заезжало" is two failures and this is the
    /// second one: a thing can be clear of everything else on the screen
    /// and still be half printed on the border, which is where the tidy
    /// button's top sixteen thousandths used to be and where a long word
    /// in Polish is the next one to go.
    ///
    /// The frame is [`widgets::PANEL_BORDER`] and not a margin somebody
    /// picked, because the frame is what a thing is printed *on* when it
    /// goes wrong.
    #[test]
    fn nothing_on_the_pack_is_drawn_outside_the_panel() {
        for page in every_page_drawn() {
            let panel = page.panel;
            let inside = Rect::new(
                panel.x0 + widgets::PANEL_BORDER,
                panel.y0 + widgets::PANEL_BORDER,
                panel.x1 - widgets::PANEL_BORDER,
                panel.y1 - widgets::PANEL_BORDER,
            );
            for line in &page.lines {
                // Down the page only the ink is measured, for
                // `descender_slack`'s reason; across, the box is the ink.
                let ink = Rect::new(
                    line.rect.x0,
                    line.rect.y0 + widgets::descender_slack(line.scale),
                    line.rect.x1,
                    line.rect.y1,
                );
                assert!(
                    widgets::holds(inside, ink, widgets::PIXEL * 0.5),
                    "{}: {:?} at {:?} is drawn outside the panel {inside:?}",
                    page.where_(),
                    line.text,
                    line.rect,
                );
            }
            for (index, control) in page.controls.iter().enumerate() {
                assert!(
                    widgets::holds(inside, *control, 1e-4),
                    "{}: control {index} at {control:?} is drawn outside the panel {inside:?}",
                    page.where_(),
                );
            }
            // ...and every cell of every grid, which is the furniture
            // the pages are mostly made of.
            for cell in page.cells() {
                assert!(
                    widgets::holds(inside, cell, 1e-4),
                    "{}: a cell at {cell:?} is drawn outside the panel {inside:?}",
                    page.where_(),
                );
            }
            // **And no control stands on a scored line.** The other
            // half of the tidy button's mistake: it was a finger tall
            // in a band that held a title and a rule, so its foot came
            // down across the rule and the line stopped halfway over
            // the panel. A control that is over a boundary is a control
            // the eye reads as belonging to the wrong side of it.
            for rule in page.rules() {
                for (index, control) in page.controls.iter().enumerate() {
                    assert!(
                        !widgets::crossing(*control, rule, 1e-4),
                        "{}: control {index} at {control:?} stands on the rule at {rule:?}",
                        page.where_(),
                    );
                }
            }
        }
    }

    /// Every control the pack screen has, in one list.
    ///
    /// Four tabs, and that is now the whole of it. The list is written
    /// out rather than recorded, because a control is a thing that is
    /// *hit-tested* and the rectangle that matters is the one the hit
    /// test uses -- which is exactly the pair this interface's rule is
    /// about (see the note over `tab_rect`).
    fn pack_controls() -> Vec<Rect> {
        (0..ALL_TABS.len()).map(tab_rect).collect()
    }

    /// **No control on the pack stands on another, on a slot, on a
    /// recipe, or in the title band.**
    ///
    /// The generalisation of `the_tidy_button_is_reachable_and_only_tidies`,
    /// which asked this of one button. Controls are hit-tested in an
    /// order, so one drawn over another is one the player cannot press
    /// however carefully they aim -- and the interface looks completely
    /// right while it happens.
    #[test]
    fn no_control_on_the_pack_is_drawn_over_anything_else() {
        let pack = stocked();
        for touch in [false, true] {
            widgets::with_touch(touch, || {
                let where_ = if touch { "phone" } else { "desktop" };
                let controls = pack_controls();
                for (i, a) in controls.iter().enumerate() {
                    for b in &controls[i + 1..] {
                        assert!(
                            !widgets::crossing(*a, *b, 1e-4),
                            "{where_}: two controls are drawn over each other, \
                             {a:?} and {b:?}",
                        );
                    }
                    for slot in 0..SLOTS {
                        assert!(
                            !widgets::crossing(*a, slot_rect(slot), 1e-4),
                            "{where_}: a control covers slot {slot}",
                        );
                    }
                    for part in 0..primitive_shared::equipment::SLOTS {
                        assert!(
                            !widgets::crossing(*a, equipment_rect(part), 1e-4),
                            "{where_}: a control covers body square {part}",
                        );
                    }
                    for place in 0..visible_recipes().min(RECIPES_LEN) {
                        assert!(
                            !widgets::crossing(*a, recipe_rect(place, 0), 1e-4),
                            "{where_}: a control covers recipe cell {place}",
                        );
                    }
                    // ...and it answers where it is drawn, which is the
                    // other half of a control being in the right place.
                    let centre = (a.centre_x(), a.centre_y());
                    assert_eq!(slot_place_at(centre), None, "{where_}: a slot is under a control");
                    assert_eq!(
                        recipe_at(centre, 0, &pack),
                        None,
                        "{where_}: a recipe is under a control",
                    );
                }
            });
        }
    }

    /// **Nothing written on this screen straddles the edge of a slot.**
    ///
    /// The watchdog for the complaint that started this pass: "the text
    /// climbs onto the strips". A stack count belongs in the floor of
    /// its own cell; a caption belongs beside the grid. What neither may
    /// be is *half on the lip* -- a number with its last digit over the
    /// raised edge of the square it is counting, which is what every
    /// count in the game was doing since the cells became pictures and
    /// the screens went on insetting by the old flat `BEVEL`.
    ///
    /// The rule is deliberately about straddling rather than about
    /// touching: a line inside [`widgets::cell_inner`] is where a count
    /// is supposed to be, and a line entirely outside the cell is a
    /// caption minding its own business. Anything else is the bug.
    ///
    /// Checked in every language, on every tab and under either pointer,
    /// because the words that overflow are never the English ones.
    #[test]
    fn nothing_written_on_the_pack_sits_on_the_edge_of_a_slot() {
        for page in every_page_drawn() {
            for cell in page.cells() {
                let inner = widgets::cell_inner(cell);
                for line in &page.lines {
                    if !widgets::crossing(line.rect, cell, 0.0) {
                        continue;
                    }
                    // A tenth of a font pixel of slack, which is the
                    // rounding two different ways of adding the same
                    // margins come to -- not enough to hide a digit.
                    // **Slack down the page is the descender rows, and
                    // sideways it is a rounding.** A line's box hangs
                    // the whole nine-row cell below the top it was
                    // given, and the bottom two of those rows are
                    // descender space a count never puts ink in. Across
                    // is where the overflows were, and across it stays
                    // tight. The same pair the HUD's watchdog uses.
                    let down = widgets::descender_slack(line.scale);
                    let across = widgets::PIXEL * 0.1;
                    let inside = line.rect.x0 >= inner.x0 - across
                        && line.rect.x1 <= inner.x1 + across
                        && line.rect.y0 >= inner.y0 - down
                        && line.rect.y1 <= inner.y1 + across;
                    assert!(
                        inside,
                        "{}: {:?} at {:?} is on the edge of the slot {cell:?} \
                         (its floor is {inner:?})",
                        page.where_(),
                        line.text,
                        line.rect,
                    );
                }
            }
        }
    }

    /// **Three digits fit a slot at `size::count()`, with room for the
    /// shadow.**
    ///
    /// What holds that number down. It used to be 0.72 with "and if it
    /// does not fit, multiply by 0.8", so `128` was drawn visibly
    /// smaller than the `12` in the square beside it. The largest stack
    /// in the game is 128 and a jug holds under a thousand units, so
    /// three digits is the whole of what has to fit -- and if a future
    /// stack limit needs four, this is what will say so.
    #[test]
    fn a_three_digit_count_fits_a_slot_without_being_shrunk() {
        // **Against the picture's own floor and through the placement
        // the drawing uses**, neither of which this used to do: it
        // measured a margin of its own against the flat bevel, so it
        // went on passing while the player was looking at a digit
        // sitting on the lip of the slot.
        let cell = Rect::new(0.0, 0.0, CELL, CELL);
        let inner = widgets::cell_inner(cell);
        // The widest three digits this font has, rather than "128":
        // every digit in it is the same width, but saying so out loud is
        // what makes the assertion mean what it says.
        let widest = "888";
        let scale = widgets::size::count();
        let (x, y) = count_origin(cell, widest);
        // Both copies: the dark one is drawn down and to the right of
        // the bright one, so it is the one that reaches the lip first.
        let ink = widgets::ink_width(widest, scale);
        let cell_h = widgets::cell_height(scale);
        assert!(
            x >= inner.x0 && x + COUNT_SHADOW + ink <= inner.x1,
            "a three-digit count no longer fits the floor of a slot at size::count(): \
             {x}..{} against {}..{}",
            x + COUNT_SHADOW + ink,
            inner.x0,
            inner.x1,
        );
        assert!(
            y - COUNT_SHADOW - cell_h >= inner.y0 && y <= inner.y1,
            "a three-digit count no longer stands on the floor of a slot",
        );
        // A relation between two constants, so it is checked where
        // constants are: at compile time. As a runtime `assert!` clippy
        // rightly calls it an assertion with a constant value.
        const _: () = assert!(
            primitive_shared::inventory::MAX_STACK < 1000,
            "a stack of four digits: size::count() has to come down, or the corner has to grow",
        );
    }

    #[test]
    fn every_tab_is_clicked_where_it_is_drawn_and_on_nothing_else() {
        // The interface is laid out in its own space and then scaled, so
        // a hit test written independently of the drawing is a strip
        // that looks right and answers in the wrong place. `tab_rect` is
        // what draws and `tab_at` is what answers, and this is the line
        // that says they are the same rectangles -- on both rails, and
        // through the growing the frame loop does: a window that gets the
        // bare rail is a window where the pack is drawn at its own size
        // rather than the shared one, and a click divided by the shared
        // one would land a tab away.
        for (shape, window) in [(Rail::Worded, 1920.0 / 1080.0), (Rail::Bare, 1.0)] {
            let layout = widgets::Layout::for_screen(window, 1.0);
            lay_out_for(layout);
            assert_eq!(rail(), shape, "a {window:.2} window did not get the {shape:?} rail");
            let growth = grow_by(layout);
            for index in 0..ALL_TABS.len() {
                let rect = tab_rect(index);
                // Where the frame loop draws its middle, and where a click
                // there comes back to.
                let drawn = (rect.centre_x() * growth, rect.centre_y() * growth);
                assert_eq!(
                    tab_at(layout.hit(drawn, growth)),
                    Some(index),
                    "{shape:?}: tab {index} does not answer where it is drawn",
                );
            }
            tabs_answer_where_they_are_drawn();
        }
    }

    fn tabs_answer_where_they_are_drawn() {
        let (pack, _) = with_a_rucksack();
        for (index, tab) in ALL_TABS.iter().copied().enumerate() {
            let rect = tab_rect(index);
            let centre = (rect.centre_x(), rect.centre_y());
            assert_eq!(tab_at(centre), Some(index), "{tab:?} misses itself");
            // ...and the four corners just inside it, which is where a
            // thumb lands when it is aiming at the tab beside this one.
            for (x, y) in [
                (rect.x0 + 0.002, rect.y0 + 0.002),
                (rect.x1 - 0.002, rect.y0 + 0.002),
                (rect.x0 + 0.002, rect.y1 - 0.002),
                (rect.x1 - 0.002, rect.y1 - 0.002),
            ] {
                assert_eq!(tab_at((x, y)), Some(index), "{tab:?} misses its own corner");
            }

            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen.set_cursor(Some(centre));
            assert_eq!(screen.click(&pack, Button::Left, false), None, "a tab asked the server for something");
            assert_eq!(screen.tab(), tab, "clicking {tab:?} turned to another page");
        }
        // Between two tabs, beside the rail, and well away from it, is
        // nothing.
        for index in 1..ALL_TABS.len() {
            let gap = (tab_rect(index).centre_x(), tab_rect(index).y1 + TAB_GAP / 2.0);
            assert_eq!(tab_at(gap), None, "the gap over tab {index} is a tab");
        }
        let beside = (content_left() - RAIL_GAP / 2.0, tab_rect(1).centre_y());
        assert_eq!(tab_at(beside), None, "the air between the rail and the page is a tab");
        assert_eq!(tab_at((0.0, -0.9)), None, "the bottom of the screen is a tab");
        // ...and no tab is drawn over a slot, a recipe, the figure or the
        // title band: everything a tab could be mistaken for is right of
        // the rail, and so is the page.
        for index in 0..ALL_TABS.len() {
            let rect = tab_rect(index);
            let centre = (rect.centre_x(), rect.centre_y());
            assert_eq!(slot_place_at(centre), None, "a tab sits on a slot");
            assert_eq!(recipe_at(centre, 0, &pack), None, "a tab sits on a recipe");
            assert_eq!(body_part_at(centre), None, "a tab sits on the figure");
            assert!(
                rect.x1 <= content_left() - RAIL_GAP + 1e-4,
                "tab {index} reaches into the page",
            );
        }
    }

    #[test]
    fn the_rucksack_page_cannot_be_opened_without_a_rucksack() {
        // The squares do not exist when nothing is worn on the back (see
        // `Inventory::open_backpack`), so a page that showed them would
        // be a page of ten holes that swallow clicks.
        let bare = stocked();
        let rucksack = tab_rect(2);
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.set_cursor(Some((rucksack.centre_x(), rucksack.centre_y())));
        assert_eq!(screen.click(&bare, Button::Left, false), None);
        assert_eq!(screen.tab(), Tab::Pack, "the rucksack page opened with no rucksack");

        let (worn, _) = with_a_rucksack();
        assert_eq!(screen.click(&worn, Button::Left, false), None);
        assert_eq!(screen.tab(), Tab::Backpack, "a worn rucksack still would not open its page");

        // ...and taking it off while the page is open puts the screen
        // back on the pack rather than leaving it on ten squares that
        // have stopped existing.
        screen.sync(&bare);
        assert_eq!(screen.tab(), Tab::Pack, "the page outlived the rucksack");
    }

    #[test]
    fn the_rucksacks_squares_are_clicked_where_the_storage_row_is_drawn() {
        // The two slot pages are one grid with one row swapped
        // (`slot_in_place`). The belt has to mean the belt on both --
        // it is the row a player uses during play -- and the row above
        // it has to mean the rucksack on the page that says so.
        let (pack, _) = with_a_rucksack();
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.set_tab(Tab::Backpack);
        for place in 0..HOTBAR_SLOTS {
            assert_eq!(slot_in_place(Tab::Backpack, place), Some(place), "the belt moved");
        }
        for place in HOTBAR_SLOTS..HOTBAR_SLOTS + primitive_shared::inventory::BACKPACK_SLOTS {
            let slot = slot_in_place(Tab::Backpack, place).expect("a place on the rucksack page with no square");
            assert!(
                primitive_shared::inventory::BACKPACK_RANGE.contains(&slot),
                "grid place {place} is not a rucksack square on the rucksack page"
            );
            // ...and it is reached by clicking exactly where it is drawn.
            let rect = slot_rect(place);
            screen.set_cursor(Some((rect.centre_x(), rect.centre_y())));
            assert_eq!(screen.hovered_slot(), Some(slot), "place {place} hit-tests to the wrong slot");
        }
        // Every rucksack square is reachable and no two share a place.
        let reached: std::collections::HashSet<usize> =
            (HOTBAR_SLOTS..SLOTS).filter_map(|p| slot_in_place(Tab::Backpack, p)).collect();
        assert_eq!(reached.len(), primitive_shared::inventory::BACKPACK_SLOTS);
        // ...and on the pack page the same places are the player's own.
        for place in 0..SLOTS {
            assert_eq!(slot_in_place(Tab::Pack, place), Some(place));
        }
        let _ = pack;
    }

    #[test]
    fn a_note_never_covers_the_tabs_or_hangs_off_the_panel() {
        // The picture that earned this: a note about a beam, taken from
        // the top row of the recipe grid, drawn straight over the word
        // RUCKSACK. A tooltip explains a control; one that hides a
        // different control has cost more than it paid.
        //
        // Every corner of the content band is tried, and with a long
        // line as well as a short one -- the failure needs a note wide
        // or tall enough to be pushed somewhere, and a one-word note
        // fits wherever it is put. On both rails: the band starts right
        // of whichever one the window has.
        for shape in [Rail::Worded, Rail::Bare] {
            under(shape, a_note_stays_in_its_band);
        }
    }

    fn a_note_stays_in_its_band() {
        let bounds = note_bounds();
        let long = "Bronzowy hełm (stępiony) x1   1 kg";
        for text in ["oak", long] {
            for corner in [
                (bounds.x0, bounds.y0),
                (bounds.x1, bounds.y0),
                (bounds.x0, bounds.y1),
                (bounds.x1, bounds.y1),
                (bounds.centre_x(), bounds.y1),
            ] {
                let mut p = Painter::new(FontAtlas::for_test());
                hover_note(&mut p, corner, text, bounds);
                for v in p.into_vertices() {
                    assert!(
                        v.position[0] >= bounds.x0 - 1e-3
                            && v.position[0] <= bounds.x1 + 1e-3
                            && v.position[1] >= bounds.y0 - 1e-3
                            && v.position[1] <= bounds.y1 + 1e-3,
                        "a note at {corner:?} put a vertex at {:?}, outside {bounds:?}",
                        v.position,
                    );
                }
            }
        }
        // ...and the band it is held to really does stay clear of every
        // tab, which is the half of the fix a coordinate test cannot see
        // on its own. Beside them now rather than below them: the rail
        // runs the panel's whole height, so it is the band's left edge
        // that keeps a note off `ТЕЛО`.
        for index in 0..ALL_TABS.len() {
            assert!(
                !widgets::crossing(bounds, tab_rect(index), 1e-4),
                "the note band reaches over tab {index}",
            );
        }
    }

    /// **No word on the rail leaves its tab, in any language, on either
    /// pointer** -- and none is lettered at the floor it would be forced
    /// down to if it did not fit.
    ///
    /// The rail is a finger wide and four languages have to live in it:
    /// `RUCKSACK` is the longest single word, Simple English's `BAG ON YOUR
    /// BACK` the longest label, and Polish and Russian bring their own.
    /// `rail_label` picks one size for the whole rail from what fits; this
    /// is the line that says it found one for every language, measured on
    /// the same rectangles and pens the drawing uses (`tab_contents`).
    #[test]
    fn every_word_on_the_rail_fits_its_tab_in_every_language() {
        // The worded rail: the bare one has no words to fit, and names its
        // tabs in the heading and under the pointer instead (see
        // `a_bare_tab_is_named_in_the_heading_and_under_the_pointer`).
        for touch in [false, true] {
            under(Rail::Worded, || widgets::with_touch(touch, || {
                for &language in Language::ALL {
                    let (scale, words) = rail_label(language);
                    assert!(
                        scale > RAIL_TEXT_FLOOR,
                        "{language:?}: the rail came down to its floor, so some word does not fit",
                    );
                    for (index, lines) in words.iter().enumerate() {
                        let tab = tab_rect(index);
                        let room = Rect::new(
                            tab.x0 + RAIL_TEXT_PAD,
                            tab.y0 + RAIL_PAD_Y,
                            tab.x1 - RAIL_TEXT_PAD,
                            tab.y1 - RAIL_PAD_Y,
                        );
                        assert_eq!(
                            lines.join(" "),
                            language.text(ALL_TABS[index].label()),
                            "{language:?}: tab {index} lost a word to its wrapping",
                        );
                        let (icon, pens) = tab_contents(index, scale, lines);
                        assert!(widgets::holds(room, icon, 1e-4), "{language:?}: tab {index}'s picture leaves it");
                        for (line, (x, top)) in lines.iter().zip(pens) {
                            let ink = Rect::new(
                                x,
                                top - widgets::cell_height(scale),
                                x + widgets::ink_width(line, scale),
                                top,
                            );
                            assert!(
                                widgets::holds(room, ink, 1e-4),
                                "{language:?}/{}: {line:?} at {ink:?} leaves tab {index} ({room:?})",
                                if touch { "phone" } else { "desktop" },
                            );
                            assert!(
                                !widgets::crossing(ink, icon, 0.0),
                                "{language:?}: {line:?} is written over tab {index}'s picture",
                            );
                        }
                    }
                }
            }));
        }
    }

    /// Every window a player might hold the pack in: a square, the
    /// squarest monitor, 4:3, 16:10, 16:9, a phone and wider, at every
    /// interface size the setting offers, under either pointer.
    fn every_window() -> Vec<(f32, f32, bool)> {
        let mut windows = Vec::new();
        for touch in [false, true] {
            for aspect in [1.0, 1.25, 4.0 / 3.0, 1.6, 16.0 / 9.0, 2.0, 2712.0 / 1220.0, 2.4] {
                for size in [0.5, 0.75, 1.0, 1.25, 1.5, 1.65, 2.0, 2.5, 3.0, 4.0] {
                    windows.push((aspect, size, touch));
                }
            }
        }
        windows
    }

    /// **On every window the rail is worded or bare, and whichever it is,
    /// nothing leaves the glass, the panel or the rail.**
    ///
    /// The worded rail exactly where the whole pack fits at the growth
    /// every other screen is drawn at, and the pack at that growth there;
    /// the bare one everywhere else, with the pack at the shared growth or
    /// under it and never over; and the drawn pack on the glass in both.
    #[test]
    fn the_rail_is_worded_or_bare_on_every_window_and_nothing_leaves_it() {
        for (aspect, size, touch) in every_window() {
            widgets::with_touch(touch, || {
                let layout = widgets::Layout::for_screen(aspect, size);
                lay_out_for(layout);
                let shared = widgets::screen_growth(layout);
                let drawn = grow_by(layout);
                let (across, down) = extent();
                let at = format!("{aspect:.2} at {size} ({})", if touch { "phone" } else { "desktop" });
                match rail() {
                    Rail::Worded => assert!(
                        (drawn - shared).abs() < 1e-5,
                        "{at}: a worded rail was drawn at {drawn}, not the shared {shared}",
                    ),
                    Rail::Bare => assert!(
                        !layout.holds(under(Rail::Worded, extent), shared) && drawn <= shared + 1e-5,
                        "{at}: the rail went bare on a window that holds the words",
                    ),
                }
                assert!(
                    across * drawn <= aspect + 1e-4 && down * drawn <= 1.0 + 1e-4,
                    "{at}: the pack is drawn {:.3} by {:.3}, off the glass",
                    across * drawn,
                    down * drawn,
                );
                let (panel, rail) = (panel_rect(), rail_rect());
                assert!(widgets::holds(panel, rail, 1e-4), "{at}: the rail leaves the panel");
                for index in 0..ALL_TABS.len() {
                    assert!(
                        widgets::holds(rail, tab_rect(index), 1e-4),
                        "{at}: tab {index} leaves the rail",
                    );
                }
                assert!(
                    rail.x1 + RAIL_GAP <= content_left() + 1e-4,
                    "{at}: the rail runs into the page",
                );
            });
        }
    }

    /// **Dragging a window wider changes its rail at most once, from bare
    /// to worded, and never back.**
    ///
    /// The flicker this rules out is a rail that went worded, made the pack
    /// wider, found it no longer fitted and went bare again -- a frame each
    /// way for as long as the window sat on the line. `rail_for` is a pure
    /// function of the window and the worded rail is chosen on a set of
    /// widths that only grows, and this is the sweep that says so: every
    /// interface size, the window's width in steps of a two-hundredth.
    #[test]
    fn a_window_that_widens_changes_its_rail_at_most_once() {
        for touch in [false, true] {
            widgets::with_touch(touch, || {
                for size in [0.5, 1.0, 1.5, 1.65, 2.0, 2.5, 3.0, 4.0] {
                    let mut changes = 0;
                    let mut last = rail_for(widgets::Layout::for_screen(1.0, size));
                    for step in 0..=300 {
                        let aspect = 1.0 + step as f32 * 0.005;
                        let now = rail_for(widgets::Layout::for_screen(aspect, size));
                        if now != last {
                            assert_eq!(
                                (last, now),
                                (Rail::Bare, Rail::Worded),
                                "at {size} the rail went back to bare at {aspect:.3}",
                            );
                            changes += 1;
                            last = now;
                        }
                    }
                    assert!(changes <= 1, "at {size} the rail changed {changes} times");
                    // ...and the same window twice is the same rail twice.
                    let window = widgets::Layout::for_screen(1.6, size);
                    assert_eq!(rail_for(window), rail_for(window));
                }
            });
        }
    }

    /// **A touch screen never draws the pack under its authored size.**
    ///
    /// The one screen allowed under 1.0 is the pack (`grow_by`), and it is
    /// allowed there because nothing it would shrink is a finger on a
    /// desktop. A finger-floored tab stays a finger only while the pack is
    /// drawn at least as big as it was authored, so this holds the
    /// allowance to the windows no phone or tablet is: 4:3 and wider, the
    /// squarest a tablet held sideways gets, at every interface size.
    #[test]
    fn a_touch_screen_never_draws_the_pack_under_its_authored_size() {
        widgets::as_a_phone(|| {
            for (aspect, size, _) in every_window() {
                if aspect < 4.0 / 3.0 - 1e-4 {
                    continue;
                }
                let layout = widgets::Layout::for_screen(aspect, size);
                assert!(
                    grow_by(layout) >= 1.0 - 1e-5,
                    "a {aspect:.2} touch screen at {size} draws the pack at {}",
                    grow_by(layout),
                );
            }
        });
    }

    /// **The rail does not change how big any other screen is drawn.**
    ///
    /// The eight percent this fixes: every centred screen grows by one
    /// number measured against the widest of them, and while the pack was
    /// measured with its rail a chest on a 4:3 monitor came out smaller for
    /// tabs it does not have. The shared number is measured without the
    /// rail now, so it is one number whichever rail is laid out, and it is
    /// the number the pack gave before it had one -- which is what keeps a
    /// chest, a hearth and every station at the size they were.
    #[test]
    fn the_rail_does_not_change_how_big_any_other_screen_is() {
        let worded = under(Rail::Worded, widgets::screen_extent);
        let bare = under(Rail::Bare, widgets::screen_extent);
        assert!(
            (worded.0 - bare.0).abs() < 1e-5 && (worded.1 - bare.1).abs() < 1e-5,
            "the shared extent moves with the pack's rail: {worded:?} against {bare:?}",
        );
        // The pack without a rail: three columns and their gaps, the pad
        // either side -- the panel exactly as it was before the rail.
        let (grid_width, _) = grid_size();
        let bare_pack = (body_column_width() + grid_width + COLUMN_GAP + recipe_grid_width()) / 2.0
            + PANEL_PAD;
        for shape in [Rail::Worded, Rail::Bare] {
            let (across, _) = under(shape, content_extent);
            assert!(
                (across - bare_pack).abs() < 1e-5,
                "{shape:?}: the pack is measured {across} across for the others, not {bare_pack}",
            );
        }
        for (aspect, size, touch) in every_window() {
            widgets::with_touch(touch, || {
                let layout = widgets::Layout::for_screen(aspect, size);
                let worded = under(Rail::Worded, || widgets::screen_growth(layout));
                let bare = under(Rail::Bare, || widgets::screen_growth(layout));
                assert!(
                    (worded - bare).abs() < 1e-4,
                    "{aspect:.2} at {size}: the shared growth is {worded} on one rail and {bare} on the other",
                );
            });
        }
    }

    /// **A bare tab is named twice: in the heading, for the page that is
    /// showing, and under the pointer, for the tab it is over.** See
    /// `InventoryScreen::title` for why both.
    #[test]
    fn a_bare_tab_is_named_in_the_heading_and_under_the_pointer() {
        let (pack, worn) = with_a_rucksack();
        for &language in Language::ALL {
            for (showing, over) in [(Tab::Pack, 2), (Tab::Health, 3), (Tab::Learn, 0)] {
                let lines = under(Rail::Bare, || {
                    let mut screen = InventoryScreen::new();
                    screen.open = true;
                    screen.sync(&pack);
                    screen.set_tab(showing);
                    let tab = tab_rect(over);
                    screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
                    let (_, lines) = crate::ui::widgets::while_recording_text(|| {
                        let mut out = Vec::new();
                        screen.build_into(
                            FontAtlas::for_test(),
                            &FaceLayers::empty_for_test(),
                            &pack,
                            &worn,
                            &Injuries::default(),
                            &Vitals::default(),
                            crate::ui::ladder_screen::Learning::nothing_yet(),
                            language,
                            &mut out,
                        );
                    });
                    lines
                });
                let said = |msg: Msg| lines.iter().any(|line| line.text == language.text(msg));
                assert!(said(showing.label()), "{language:?}: the heading does not name {showing:?}");
                assert!(
                    said(ALL_TABS[over].label()),
                    "{language:?}: nothing names tab {over} under the pointer",
                );
                // Simple English calls the pack page and the whole screen
                // the same thing, WHAT YOU CARRY, and that is not the
                // heading failing to change.
                assert!(
                    !said(Msg::Inventory)
                        || language.text(Msg::Inventory) == language.text(showing.label())
                        || language.text(Msg::Inventory) == language.text(ALL_TABS[over].label()),
                    "{language:?}: a bare rail still says INVENTORY over a page it does not name",
                );
            }
        }
        // ...and on a worded rail the heading is what it always was, and
        // no note repeats a word the tab already carries.
        let lines = under(Rail::Worded, || {
            let mut screen = InventoryScreen::new();
            screen.open = true;
            let tab = tab_rect(3);
            screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
            crate::ui::widgets::while_recording_text(|| {
                let mut out = Vec::new();
                screen.build_into(
                    FontAtlas::for_test(),
                    &FaceLayers::empty_for_test(),
                    &pack,
                    &worn,
                    &Injuries::default(),
                    &Vitals::default(),
                    crate::ui::ladder_screen::Learning::nothing_yet(),
                    Language::Russian,
                    &mut out,
                );
            })
            .1
        });
        let path = Language::Russian.text(Msg::LadderTab);
        assert!(lines.iter().any(|line| line.text == Language::Russian.text(Msg::Inventory)));
        assert_eq!(
            lines.iter().filter(|line| line.text == path).count(),
            1,
            "a worded tab's name is written twice",
        );
    }

    #[test]
    fn the_health_page_shows_every_vital_the_server_sends() {
        // **Every one, and the test is what makes that true.** The page
        // is a table (`health_page`) and a table is easy to add a row to
        // and easy to forget one from; so each reading is nudged on its
        // own and the page has to come out different. A reading the
        // table does not name draws the same pixels twice and fails
        // here.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.set_tab(Tab::Health);
        let pack = stocked();
        let worn = primitive_shared::inventory::Equipment::new();
        // Compared as bytes, because a vertex is a plain-old-data
        // struct for the GPU and has no `PartialEq` -- and adding one
        // for a test would be a trait on a hot type for the sake of an
        // assertion.
        let draw = |vitals: &Vitals| {
            let mut out = Vec::new();
            screen.build_into(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &pack,
                &worn,
                &Injuries::default(),
                vitals,
                crate::ui::ladder_screen::Learning::nothing_yet(),
                Language::English,
                &mut out,
            );
            bytemuck::cast_slice::<_, u8>(&out).to_vec()
        };
        let calm = Vitals::default();
        let base = draw(&calm);
        assert!(!base.is_empty(), "the health page drew nothing at all");

        let changed: [(&str, Vitals); 9] = [
            ("health", Vitals { health: 0.31, ..calm }),
            ("food", Vitals { nourishment: 0.31, ..calm }),
            ("breath", Vitals { stamina: 0.31, ..calm }),
            ("water", Vitals { body: crate::ui::hud::BodyGauges { hydration: 0.31, ..calm.body }, ..calm }),
            ("tiredness", Vitals { body: crate::ui::hud::BodyGauges { fatigue: 0.31, ..calm.body }, ..calm }),
            (
                "warmth",
                Vitals {
                    body: crate::ui::hud::BodyGauges {
                        temperature_c: primitive_shared::body::NEUTRAL_C - 9.0,
                        // What the server says the skin reads as, which is
                        // what the word is chosen by (`ui::words::warmth`).
                        comfort: primitive_shared::body::Comfort::of(primitive_shared::body::NEUTRAL_C - 9.0),
                        ..calm.body
                    },
                    ..calm
                },
            ),
            ("wetness", Vitals { body: crate::ui::hud::BodyGauges { wetness: 0.31, ..calm.body }, ..calm }),
            ("dirt", Vitals { body: crate::ui::hud::BodyGauges { grime: 0.31, ..calm.body }, ..calm }),
            ("diet", Vitals { body: crate::ui::hud::BodyGauges { diet_groups: 3, ..calm.body }, ..calm }),
        ];
        for (name, vitals) in changed {
            assert_ne!(draw(&vitals), base, "'{name}' is not on the health page");
        }
        // Comfort is the tenth and it is shown as what it *does* -- the
        // multiplier on how fast breath comes back -- never as the
        // hidden score itself. See the note on `health_page`.
        let uncomfortable = Vitals { body: crate::ui::hud::BodyGauges { recovery: 0.64, ..calm.body }, ..calm };
        assert_ne!(draw(&uncomfortable), base, "comfort's effect is not on the health page");

        // ...and so are the wounds, which arrive in their own message.
        let mut hurt = Injuries::default();
        hurt.inflict(Part::LeftArm, primitive_shared::injury::Kind::Cut, 0.8);
        let mut with_wounds = Vec::new();
        screen.build_into(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &pack,
            &worn,
            &hurt,
            &calm,
            crate::ui::ladder_screen::Learning::nothing_yet(),
            Language::English,
            &mut with_wounds,
        );
        assert_ne!(
            bytemuck::cast_slice::<_, u8>(&with_wounds).to_vec(),
            base,
            "a cut arm is not on the health page"
        );
    }

    #[test]
    fn the_health_page_has_no_slots_and_no_recipes_under_it() {
        // It is a different screen behind the same key, and the pages
        // under it are not drawn -- so a click that fell through to them
        // would move a stack the player cannot see.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.set_tab(Tab::Health);
        let pack = with_something_to_make();
        for probe in [centre_of(0), centre_of(HOTBAR_SLOTS)] {
            screen.set_cursor(Some(probe));
            assert_eq!(screen.hovered_slot(), None, "the health page hovers a slot");
            assert_eq!(screen.click(&pack, Button::Left, false), None, "a click on the health page asked for something");
            assert_eq!(screen.held(), None, "a click on the health page picked something up");
        }
    }

    #[test]
    fn every_tab_and_every_vital_has_a_word_in_every_language() {
        // Four languages, and a missing line is an English word in the
        // middle of a Russian page -- see `lang::Language::text`, which
        // falls back rather than failing.
        for msg in [
            Msg::TabHealth,
            Msg::TabPack,
            Msg::TabBackpack,
            Msg::SlotBack,
            Msg::VitalHealth,
            Msg::VitalHunger,
            Msg::VitalThirst,
            Msg::VitalStamina,
            Msg::VitalTiredness,
            Msg::VitalWarmth,
            Msg::VitalWetness,
            Msg::VitalDirt,
            Msg::VitalDiet,
            Msg::VitalRecovery,
            Msg::VitalInjuries,
            Msg::NoBackpack,
        ] {
            let mut seen: Vec<&str> = Vec::new();
            for language in Language::ALL {
                let text = language.text(msg);
                assert!(!text.trim().is_empty(), "{msg:?} is blank in {language:?}");
                seen.push(text);
            }
            // Russian and Polish are different alphabets and different
            // languages; a line that is the same in both is a line
            // somebody forgot to translate.
            assert_ne!(
                language_of(&seen, Language::Russian),
                language_of(&seen, Language::Polish),
                "{msg:?} is the same in Russian and Polish"
            );
        }
    }

    fn language_of<'a>(seen: &[&'a str], language: Language) -> &'a str {
        let index = Language::ALL.iter().position(|&l| l == language).expect("a language");
        seen[index]
    }

    #[test]
    fn nothing_the_screen_draws_escapes_its_panel() {
        // The broad version of the fits-a-square-window test, and the
        // one that catches content rather than layout: a recipe name
        // wider than its row, a status string that outgrows its corner,
        // an icon row that runs past the column. All of those look like
        // text lying on the world outside the panel.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        screen.set_cursor(Some(centre_of(0)));
        let mut inventory = stocked();
        // Enough of everything that every recipe row is in its longest
        // state -- counts, "x N", and the widest names.
        for block in [BLOCK_STONE, BLOCK_DIRT, primitive_shared::types::BLOCK_LOG] {
            inventory.add(block, MAX_STACK);
        }

        for held in [false, true] {
            if held {
                screen.click(&inventory, Button::Left, false);
            }
            let vertices = screen.build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &inventory,
                1.0,
                Language::English,
            );
            let panel = panel_rect();
            // Borders are drawn *outside* the rectangle they frame, and
            // the panel's shadow is deliberately further out still --
            // that offset is the whole of what makes it read as a shadow
            // rather than as a second border. Neither is content, and
            // this test is about content not escaping.
            let slack = 0.02;
            for v in &vertices {
                let [x, y] = v.position;
                // The scrim, which is meant to cover the whole screen.
                if x.abs() > 4.0 {
                    continue;
                }
                assert!(
                    x >= panel.x0 - slack && x <= panel.x1 + slack,
                    "something is drawn at x={x}, outside a panel of {}..{}",
                    panel.x0,
                    panel.x1
                );
                assert!(
                    y >= panel.y0 - slack && y <= panel.y1 + slack,
                    "something is drawn at y={y}, outside a panel of {}..{}",
                    panel.y0,
                    panel.y1
                );
            }
        }
    }

    #[test]
    fn the_stack_in_hand_follows_the_cursor() {
        // Click-then-click needs something on the pointer, or nothing on
        // screen says a stack is in hand except a border on a slot the
        // player has looked away from.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        let inventory = stocked();
        let build = |screen: &InventoryScreen| {
            screen.build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &inventory,
                1.0,
                Language::English,
            )
        };
        // Measured with the pointer over nothing in particular, so the
        // difference is the stack in hand rather than a tooltip. The
        // footer is the one part of the panel that answers neither
        // `slot_at` nor `recipe_at` -- pointing at a recipe now raises a
        // tooltip of its own, which is what this used to measure by
        // mistake.
        let panel = panel_rect();
        let off_the_grid = (panel.x0 + 0.02, panel.y0 + 0.02);
        assert!(slot_place_at(off_the_grid).is_none() && recipe_at(off_the_grid, 0, &inventory).is_none());
        screen.set_cursor(Some(off_the_grid));
        let empty_handed = build(&screen);

        screen.set_cursor(Some(centre_of(0)));
        screen.click(&inventory, Button::Left, false);
        assert_eq!(screen.held(), Some(0));
        screen.set_cursor(Some(off_the_grid));
        let carrying = build(&screen);
        assert!(
            carrying.len() > empty_handed.len(),
            "the held stack drew nothing on the cursor"
        );
    }

    #[test]
    fn crafting_is_the_same_grid_of_the_same_cells_as_the_pack() {
        // The whole of the redesign, as measurements: a recipe is a
        // cell, the cells are the pack's cells, and the two grids line
        // up with each other. A crafting column drawn to its own
        // proportions is what made the screen read as two screens.
        let pack = slot_rect(SLOTS - 1);
        let first = recipe_rect(0, 0);
        assert!(
            ((first.x1 - first.x0) - (pack.x1 - pack.x0)).abs() < 1e-5,
            "recipe cells are a different size from the pack's"
        );
        assert!(((first.y1 - first.y0) - (pack.y1 - pack.y0)).abs() < 1e-5);
        // **Level at the bottom, where it used to be level at the top.**
        // The pack hangs from the floor of the band now (`slot_rect`),
        // so the row that lines up with the recipe column is the belt
        // against the *last* recipe row rather than the pile against the
        // first. The property is the same one and it is still the point:
        // two grids of one cell size whose rows are half a cell out of
        // step is what made this read as two screens.
        let last_row = recipe_rect((RECIPE_ROWS - 1) * RECIPE_COLUMNS, 0);
        assert!((last_row.y0 - slot_rect(0).y0).abs() < 1e-5, "the grids do not line up");
        // ...and the pile above the belt is off that rhythm by exactly
        // `HOTBAR_SPLIT` and nothing else -- the gap that makes the belt
        // read as the belt.
        // The storage row *nearest* the belt, whichever slots it holds:
        // with three rows above the belt, the first storage slot is in the
        // row furthest from it.
        let nearest = (HOTBAR_SLOTS..SLOTS).map(|slot| slot_rect(slot).y0).fold(f32::MAX, f32::min);
        let split = nearest - slot_rect(0).y1;
        assert!((split - (GAP + HOTBAR_SPLIT)).abs() < 1e-5, "the belt's gap is not the belt's gap");

        // Filled across and then down, with the same gap the pack uses.
        let second = recipe_rect(1, 0);
        assert!((second.x0 - first.x1 - GAP).abs() < 1e-5, "wrong gap between recipes");
        assert!((second.y1 - first.y1).abs() < 1e-5, "the second recipe is not beside the first");
        let next_row = recipe_rect(RECIPE_COLUMNS, 0);
        assert!((next_row.x0 - first.x0).abs() < 1e-5, "the row did not wrap to the left");
        assert!(next_row.y1 < first.y0, "the second row overlaps the first");

        // The whole *table* no longer has to fit -- the grid shows only
        // what can be made, and that list is short. What still has to
        // hold is that a plausible pack fits without scrolling, because
        // a player who can make six things should see six things.
        let inventory = with_something_to_make();
        assert!(
            offered(&inventory).len() <= visible_recipes(),
            "{} offered recipes do not fit in {} cells",
            offered(&inventory).len(),
            visible_recipes()
        );
    }

    #[test]
    fn only_what_can_be_made_is_offered() {
        use primitive_shared::crafting::{feasibility, Feasibility, RECIPES};
        use primitive_shared::types::BLOCK_FLINT;

        // An empty pack can make nothing, and shows nothing. The grid
        // used to show all of it, veiled -- a wall of grey squares that
        // says "not yet" twenty-nine times.
        let empty = Inventory::new();
        assert!(offered(&empty).is_empty(), "an empty pack was offered recipes");

        // A nodule of flint knaps into flakes with nothing else at all,
        // so exactly the recipes it can reach appear.
        let mut pack = Inventory::new();
        pack.add(BLOCK_FLINT, 4);
        let offered = offered(&pack);
        assert!(!offered.is_empty(), "flint offered nothing to do with it");
        for &index in &offered {
            assert!(
                !matches!(
                    feasibility(&pack, &RECIPES[index], KILN),
                    Feasibility::MissingIngredients
                ),
                "{} was offered without its ingredients",
                RECIPES[index].name
            );
        }
        // ...and nothing that needs something absent slipped in.
        for (index, recipe) in RECIPES.iter().enumerate() {
            if matches!(feasibility(&pack, recipe, KILN), Feasibility::MissingIngredients) {
                assert!(!offered.contains(&index), "{} should be hidden", recipe.name);
            }
        }
        // Table order survives filtering: two recipes never swap places.
        assert!(offered.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn a_click_asks_for_the_recipe_in_the_cell_not_the_cell() {
        // The bug this guards: position and recipe id used to be the
        // same number. With the grid filtered they are not, and a click
        // that sent the position would craft whatever happened to sit at
        // that index in the table -- the wrong thing, silently.
        let mut screen = InventoryScreen::new();
        let inventory = with_something_to_make();
        screen.open = true;
        let offered = offered(&inventory);
        assert!(offered.len() > 1, "need at least two offers to tell them apart");
        // Second cell on screen.
        let cell = recipe_rect(1, 0);
        screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
        assert_eq!(
            screen.click(&inventory, Button::Left, false),
            Some(Intent::Craft { index: offered[1], times: 1 }),
            "the click asked for the cell's position rather than its recipe"
        );
    }

    #[test]
    fn pointing_at_a_recipe_says_what_it_costs() {
        // The cost used to be drawn into every row, all the time. Now it
        // is a tooltip, so it has to actually appear -- otherwise the
        // recipe is a picture of a result with no way to find out what
        // it takes.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        let inventory = with_something_to_make();
        let build = |screen: &InventoryScreen| {
            screen.build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &inventory,
                1.0,
                Language::Russian,
            )
        };
        let panel = panel_rect();
        screen.set_cursor(Some((panel.x0 + 0.02, panel.y0 + 0.02)));
        let idle = build(&screen).len();

        let (_, cell) = first_offered(&inventory);
        screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
        assert!(build(&screen).len() > idle, "pointing at a recipe said nothing");
    }

    #[test]
    fn hovering_a_recipe_points_at_the_slots_it_would_spend() {
        // Without it the row says "4 cobblestone" and the player is left
        // to find the cobblestone themselves, in forty slots of icons.
        let mut screen = InventoryScreen::new();
        screen.open = true;
        let mut inventory = Inventory::new();
        inventory.add(primitive_shared::types::BLOCK_LOG, 4);

        let lit = |screen: &InventoryScreen| {
            screen
                .build(
                    FontAtlas::for_test(),
                    &FaceLayers::empty_for_test(),
                    &inventory,
                    1.0,
                    Language::English,
                )
                .iter()
                // The wash inside the well, which is what marks an
                // ingredient now that a slot is a bevelled hole rather
                // than a framed square.
                .filter(|v| v.tint == HIGHLIGHT_INGREDIENT)
                .count()
        };

        screen.set_cursor(Some(centre_of(SLOTS - 1)));
        assert_eq!(lit(&screen), 0, "a slot was lit with no recipe hovered");

        // Recipe 0 turns a log into planks, and the log is in slot 0.
        let row = recipe_rect(0, 0);
        screen.set_cursor(Some((row.centre_x(), row.centre_y())));
        assert!(lit(&screen) > 0, "the ingredient slot was not pointed out");
    }

    /// **Nothing is drawn outside the panel.**
    ///
    /// The class of bug this catches is the one that keeps coming back:
    /// a line of text placed by eye at a fixed offset from something
    /// that later moved, whose descenders then hang over the panel's
    /// bottom bevel or off its side. A vertex outside the frame is that
    /// bug, whatever drew it.
    ///
    /// The scrim is excluded by construction: it is drawn far outside
    /// the visible range on purpose, and it is the first quad.
    #[test]
    fn nothing_is_drawn_outside_the_panel() {
        let mut screen = InventoryScreen::new();
        screen.open = true;
        let mut inventory = Inventory::new();
        inventory.add(primitive_shared::types::BLOCK_COBBLESTONE, 128);
        inventory.add(primitive_shared::types::BLOCK_LOG, 9);
        screen.sync(&inventory);

        let panel = panel_rect();
        let vertices = screen.build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &inventory,
            0.7,
            Language::English,
        );
        escapes_nothing(&vertices, panel);

        // ...and the other two pages, in every language, with a body in
        // a bad enough state that the health page is carrying its
        // longest lines. **This is the test the health page was written
        // against**: its tenth row fell through the panel's floor and
        // its wound lines ran off the right of the screen, and neither
        // was visible from the page that was being checked.
        let mut hurt = Injuries::default();
        for part in [Part::LeftArm, Part::RightLeg, Part::Torso, Part::Head] {
            hurt.inflict(part, primitive_shared::injury::Kind::Cut, 0.9);
            hurt.inflict(part, primitive_shared::injury::Kind::Fracture, 0.9);
        }
        let low = Vitals {
            detailed: false,
            health: 0.03,
            nourishment: 0.03,
            stamina: 0.03,
            body: crate::ui::hud::BodyGauges {
                hydration: 0.03,
                fatigue: 0.97,
                wetness: 1.0,
                grime: 1.0,
                recovery: 0.51,
                diet_groups: 4,
                temperature_c: primitive_shared::body::NEUTRAL_C - 12.0,
                ..crate::ui::hud::BodyGauges::default()
            },
        };
        let (packed, worn) = with_a_rucksack();
        for &language in Language::ALL {
            for tab in ALL_TABS {
                screen.set_tab(tab);
                let mut out = Vec::new();
                screen.build_into(
                    FontAtlas::for_test(),
                    &FaceLayers::empty_for_test(),
                    &packed,
                    &worn,
                    &hurt,
                    &low,
                    crate::ui::ladder_screen::Learning::nothing_yet(),
                    language,
                    &mut out,
                );
                escapes_nothing(&out, panel);
            }
        }
    }

    /// Every vertex is inside the panel, bar the scrim behind it and the
    /// shadow under it.
    ///
    /// Its own function because three pages in four languages is twelve
    /// calls, and a copy of the assertion per call is eleven places for
    /// the slack to be written down differently.
    fn escapes_nothing(vertices: &[HotbarVertex], panel: Rect) {
        // The panel's shadow is the one thing drawn outside it on
        // purpose -- down and to the right by exactly this much.
        let slack = widgets::SHADOW_OFFSET + 0.001;
        for vertex in vertices.iter().skip(6) {
            let (x, y) = (vertex.position[0], vertex.position[1]);
            assert!(
                x >= panel.x0 - 0.001
                    && x <= panel.x1 + slack
                    && y >= panel.y0 - slack
                    && y <= panel.y1 + 0.001,
                "something is drawn at ({x:.3}, {y:.3}), outside the panel                  ({:.3}..{:.3}, {:.3}..{:.3})",
                panel.x0,
                panel.x1,
                panel.y0,
                panel.y1
            );
        }
    }

    #[test]
    fn an_open_screen_draws_every_slot() {
        let mut screen = InventoryScreen::new();
        screen.open = true;
        let inventory = stocked();
        let vertices = screen.build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &inventory,
            1.0,
            Language::English,
        );
        assert!(
            vertices.len() > SLOTS * 6,
            "only {} vertices for {SLOTS} slots",
            vertices.len()
        );
    }

    #[test]
    fn a_jug_with_something_in_it_is_drawn_differently_from_an_empty_one() {
        use primitive_shared::inventory::{filled_jug, Stack};
        use primitive_shared::types::{BLOCK_GRAIN, BLOCK_JUG};
        // **The count on a slot that stacks to one is suppressed**, and
        // a jug now stacks to one -- so the number that says how much
        // grain is in it goes down the one path that was written to
        // print nothing here. Two packs, drawn: if they come out the
        // same length, a full jug looks exactly like an empty one and
        // the player has no way at all to tell which is which.
        let draw = |pack: &Inventory| {
            let mut screen = InventoryScreen::new();
            screen.open = true;
            screen
                .build(
                    FontAtlas::for_test(),
                    &FaceLayers::empty_for_test(),
                    pack,
                    1.0,
                    Language::English,
                )
                .len()
        };

        let mut empty = Inventory::new();
        empty.put_in_slot(0, Stack::new(BLOCK_JUG, 1));
        let mut full = Inventory::new();
        full.put_in_slot(0, filled_jug(BLOCK_GRAIN, 12));

        assert!(
            draw(&full) > draw(&empty),
            "a jug of grain drew the same as an empty jug"
        );
    }
}


#[cfg(test)]
mod touch_layout_tests {
    use super::*;
    use crate::ui::widgets::Layout;

    /// The phone this was cut for, held sideways.
    const PHONE: f32 = 2712.0 / 1220.0;

    #[test]
    fn the_interface_size_setting_makes_the_pack_bigger_until_the_glass_stops_it() {
        // **The complaint this answers**, in the player's words: the
        // interface setting "affects only the HUD". It did -- every
        // centred screen was capped by one number that worked out to
        // 1.05 whatever the window was, so the hotbar moved and nothing
        // else did.
        //
        // **What changed, and why the name did.** It used to demand a
        // step of the pack for every step of the setting all the way to
        // the top of the range, and that was only satisfiable because
        // the pack started absurdly small: at 1.0 it was a quarter of a
        // 1280x720 window, so there was a great deal of unused glass for
        // the setting to walk through. Rule 1 in `widgets` spends that
        // glass on the default, and a screen that begins nearly filling
        // the window cannot be made to fill it three more times. So the
        // property is the honest one: each step is a bigger pack unless
        // the pack is already against the glass -- and a step that does
        // nothing while there is still room is still a failure.
        for aspect in [16.0f32 / 9.0, PHONE] {
            let mut previous = 0.0;
            for requested in [0.5f32, 1.0, 1.5, 2.0] {
                let layout = Layout::for_screen(aspect, requested);
                let scale = grow_by(layout);
                // The glass that stops the pack is the *shared* one: it
                // is grown by what fits it and a chest together, so a pack
                // with room of its own to spare is still against the
                // glass when the chest is. See `widgets::screen_growth`.
                let room_left = scale < layout.ceiling(widgets::screen_extent()) - 1e-3;
                assert!(
                    scale > previous + 0.1 || !room_left,
                    "at {aspect:.2}, asking for {requested} drew the pack at {scale}, \
                     barely past {previous}, with glass to spare",
                );
                previous = scale;
            }
            // ...and somewhere in that range the pack did grow, or the
            // setting is inert again by another route.
            let layout = Layout::for_screen(aspect, 2.0);
            assert!(
                grow_by(layout) > grow_by(Layout::for_screen(aspect, 0.5)) * 1.1,
                "at {aspect:.2} the whole range of the setting draws one pack",
            );
        }
    }

    #[test]
    fn a_slot_at_the_size_a_phone_starts_at_is_near_enough_a_finger() {
        // Near enough, and *not* forced: the size a phone starts at
        // draws a slot within a few percent of a finger, and buying
        // those few percent by flooring the pack cost every setting
        // below 1.5 -- they all drew the same pack. See `grow_by`.
        let layout = Layout::for_screen(PHONE, 1.5);
        if !layout.is_touch() {
            return;
        }
        let drawn = CELL * grow_by(layout);
        assert!(
            drawn >= layout.finger() * 0.9,
            "a slot comes out {drawn} against a finger of {}",
            layout.finger(),
        );
    }

    #[test]
    fn no_two_neighbouring_settings_draw_the_same_pack() {
        // The failure a touch floor introduced and this is here to stop
        // coming back: the setting moved between 0.5 and 1.5 and the
        // pack sat still, because the floor was above all of them.
        //
        // The pairs moved down the range with rule 1 in `widgets`. The
        // failure being guarded against is a *floor* -- several settings
        // all answering the same number because something underneath
        // them refuses to go below it -- and a floor bites at the bottom
        // of the range, which is where these now look. Above the glass
        // the settings genuinely do answer the same number, and that is
        // arithmetic rather than a bug: see the test above.
        //
        // They moved once more when the natural growth came down to 1.3:
        // below about 0.77 a setting asks for less than the size the pack
        // was authored at, and *that* floor is rule 1's and stated --
        // `Layout::fit` never draws a screen smaller than authored. So the
        // pairs start where a setting can be told apart from it.
        let layout = |r| Layout::for_screen(PHONE, r);
        for pair in [(0.8f32, 1.0f32), (1.0, 1.2), (1.2, 1.4)] {
            let (small, large) = (grow_by(layout(pair.0)), grow_by(layout(pair.1)));
            // A step that reaches the glass part way is still a step: on a
            // phone held sideways the chest's height stops every screen
            // at about 1.34, a few hundredths past what 1.0 asks for.
            let ceiling = layout(pair.1).ceiling(widgets::screen_extent());
            let room_left = large < ceiling - 1e-3;
            assert!(
                large > small * 1.02 || !room_left,
                "{} and {} both draw the pack at about {small}",
                pair.0,
                pair.1,
            );
        }
    }

    /// **With no `X`, a phone's way out is the glass beside the pack**, so
    /// there has to be some at every interface size a player can choose.
    ///
    /// Measured in the window's own units after the pack has grown, against
    /// a finger: somewhere left, right, above or below the panel is at least
    /// a finger deep, and a tap there really does close it. At the largest
    /// sizes the pack runs to the sides of a phone held sideways and the
    /// room is under it, which is why all four sides are asked.
    #[test]
    fn a_phone_always_has_somewhere_off_the_pack_to_tap() {
        widgets::as_a_phone(|| {
            for requested in [1.0f32, 1.25, 1.5, 1.65, 2.0, 3.0, 4.0] {
                let layout = Layout::for_screen(PHONE, requested);
                let scale = grow_by(layout);
                let panel = panel_rect();
                let rooms = [
                    (PHONE - panel.x1 * scale, (0.5 * (PHONE + panel.x1 * scale), 0.0)),
                    (1.0 - panel.y1 * scale, (0.0, 0.5 * (1.0 + panel.y1 * scale))),
                    (1.0 + panel.y0 * scale, (0.0, -0.5 * (1.0 - panel.y0 * scale))),
                ];
                let (room, middle) = rooms
                    .into_iter()
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .expect("three sides");
                assert!(
                    room >= widgets::FINGER_SIDE,
                    "at interface size {requested} the widest glass beside the pack is {room:.3}, \
                     under a finger of {:.3}",
                    widgets::FINGER_SIDE
                );
                // ...and a tap in the middle of it is read back as off the panel.
                let mut screen = InventoryScreen::new();
                screen.open = true;
                screen.set_cursor(Some(layout.hit(middle, scale)));
                assert_eq!(
                    screen.click(&Inventory::new(), Button::Left, false),
                    Some(Intent::Close),
                    "at interface size {requested} a tap beside the pack did not close it"
                );
            }
        });
    }

    /// **A bigger interface still drops a bandage where the arm is drawn.**
    ///
    /// The invariant `widgets::a_bigger_interface_is_still_clicked_where_it_is_drawn`
    /// states, walked through the figure: every part authored here is grown
    /// by the frame loop's own `scale_about`, read back through the frame
    /// loop's own `Layout::hit`, and must still be the part a bandage lands
    /// on. A figure whose parts answered half a slot away would look right
    /// and dress the wrong arm.
    #[test]
    fn a_bigger_interface_still_drops_a_bandage_where_the_arm_is_drawn() {
        use primitive_shared::types::BLOCK_BANDAGE;
        let mut pack = Inventory::new();
        pack.put_in_slot(0, primitive_shared::inventory::Stack::new(BLOCK_BANDAGE, 9));
        for aspect in [16.0f32 / 9.0, PHONE] {
            for requested in [1.0f32, 1.5, 2.0, 4.0] {
                let layout = Layout::for_screen(aspect, requested);
                let scale = grow_by(layout);
                for part in Part::ALL {
                    let r = crate::ui::mannequin::part_rect(mannequin_rect(), part);
                    // Where the frame loop puts a point authored at the
                    // middle of the part...
                    let mut drawn = [HotbarVertex {
                        position: [r.centre_x(), r.centre_y()],
                        uv: [0.0, 0.0],
                        tex_layer: 0,
                        tint: [1.0; 4],
                    }];
                    widgets::scale_about(&mut drawn, widgets::anchor::CENTRE(aspect), scale);
                    let [x, y] = drawn[0].position;
                    // ...and what a click there is read back as.
                    let mut screen = InventoryScreen::new();
                    screen.open = true;
                    screen.sync(&pack);
                    let slot = slot_rect(0);
                    let at = (slot.centre_x() * scale, slot.centre_y() * scale);
                    screen.set_cursor(Some(layout.hit(at, scale)));
                    let _ = screen.click(&pack, Button::Left, false);
                    screen.set_cursor(Some(layout.hit((x, y), scale)));
                    assert_eq!(
                        screen.click(&pack, Button::Left, false),
                        Some(Intent::Treat { slot: 0, part }),
                        "at {aspect:.2} and size {requested} a bandage aimed at {part:?} missed it"
                    );
                }
            }
        }
    }

    #[test]
    fn the_health_page_names_what_is_wrong_with_the_room_and_only_that() {
        use primitive_shared::shelter::Reading;
        let field = crate::ui::hud::BodyGauges {
            shelter: Reading { air_c: 12.0, ..Reading::default() },
            ..Default::default()
        };
        let said = shelter_lines(&field, Language::English);
        assert_eq!(said.len(), 1, "a field said more than its air: {said:?}");
        assert!(said[0].0.contains("12°C"), "the air is not written in degrees: {said:?}");

        let hut = crate::ui::hud::BodyGauges {
            shelter: Reading { air_c: 4.0, indoors: true, draught: 0.5, keeps_out: 0.55, roof_open: true },
            smoke: 0.6,
            ..Default::default()
        };
        for language in Language::ALL {
            let said: Vec<String> = shelter_lines(&hut, *language).into_iter().map(|(text, _)| text).collect();
            for msg in [
                Msg::ShelterSmoky,
                Msg::ShelterDraughty,
                Msg::ShelterHoleTakesHeat,
                Msg::ShelterWallsThin,
            ] {
                assert!(said.iter().any(|line| line == language.text(msg)), "{language:?} never said {msg:?}: {said:?}");
            }
        }
    }

    #[test]
    fn the_pack_never_grows_off_the_window() {
        for aspect in [16.0f32 / 9.0, PHONE, 1.0] {
            for requested in [1.0f32, 1.5, 2.0, 4.0] {
                let layout = Layout::for_screen(aspect, requested);
                let scale = grow_by(layout);
                let (half_w, half_h) = extent();
                // A pack already too big for the window at its authored
                // size is clipped either way; what must not happen is
                // growing one past the glass.
                if scale <= 1.0 {
                    continue;
                }
                assert!(
                    half_w * scale <= aspect + 1e-3,
                    "at {aspect:.2}x{requested} the pack is {} wide on a screen {}",
                    half_w * scale * 2.0,
                    aspect * 2.0,
                );
                assert!(
                    half_h * scale <= 1.0 + 1e-3,
                    "at {aspect:.2}x{requested} the pack hangs off the top and bottom",
                );
            }
        }
    }
}
