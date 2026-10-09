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
const COUNT_FULL: [f32; 4] = crate::ui::widgets::ACCENT;

/// A recipe the player cannot run: the cell is drawn as any other and
/// then veiled, rather than being given a colour scheme of its own.
///
/// The veil is over the *whole* cell, icon included, so an unavailable
/// recipe recedes as one thing. Dimming the icon alone leaves a bright
/// frame around a grey picture, which reads as a slot with a problem
/// rather than as a recipe that is not yet possible.
const RECIPE_VEIL: [f32; 4] = crate::ui::widgets::SCRIM;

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
        // The tab's own mark where there is a skin; the block icon it wore
        // before, where there is none (a test painter, `Skin::NONE`).
        if !p.mark_tinted(icon, tab_mark(tab), tint) {
            textured(p, icon, icon_layer(layers, tab_icon(tab)), tint);
        }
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
const HIGHLIGHT_SOURCE: [f32; 4] = [ACCENT_RGB[0], ACCENT_RGB[1], ACCENT_RGB[2], 0.45];
/// The accent's colour, for the washes that carry an alpha of their own.
const ACCENT_RGB: [f32; 4] = crate::ui::widgets::ACCENT;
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
const HIGHLIGHT_SOURCE_RING: [f32; 4] = crate::ui::widgets::ACCENT;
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

/// The mark a tab is drawn with: the interface's own picture of what the
/// page holds -- a body, a bundle, a rucksack, three steps up -- rather
/// than a block icon standing in for it. See `tools/draw_vital_icons.py`
/// for why the rail stopped borrowing an iron ingot to say "path".
fn tab_mark(tab: Tab) -> widgets::Piece {
    match tab {
        Tab::Health => widgets::Piece::TabBody,
        Tab::Pack => widgets::Piece::TabBundle,
        Tab::Backpack => widgets::Piece::TabRucksack,
        Tab::Learn => widgets::Piece::TabPath,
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
#[path = "inventory_screen_tests.rs"]
mod tests;


#[cfg(test)]
#[path = "inventory_screen_touch_layout_tests.rs"]
mod touch_layout_tests;
