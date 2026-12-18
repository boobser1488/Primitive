//! The making page of the pack: sections across the top, a grid of large
//! pictures under them, and a card beside the grid for the recipe chosen.
//!
//! ## Why it was rebuilt
//!
//! **«Переделай меню крафта, так как оно мелкое и листать туда-сюда
//! неудобно»** -- the owner, after a friend who played could not find
//! things in it. What it was: a column of four rows beside the pack's
//! squares on a desktop (a picture 0.05 across and a name), the same list
//! on a page of its own on a phone, every recipe the pack could make in one
//! list in table order, and a wheel to get through it. A pack with the
//! makings of thirty things was eight screens of four, and a recipe was
//! found by reading names one at a time.
//!
//! Asked to choose, the owner picked **large pictures in a grid, tabs by
//! section, and a card beside the grid** for the chosen recipe -- what it
//! takes, with pictures and counts, what is missing in red, and MAKE. That
//! is what this is, on both shapes of the pack: a page of its own on a
//! desktop now too (`inventory_screen::Tab::Make`), because the grid needs
//! the panel's whole width and a column beside the squares was the "мелкое"
//! of the complaint.
//!
//! Rejected:
//!
//! * **The grid in the column beside the squares.** 0.56 across holds three
//!   pictures of the size the owner asked for, and four rows of three is
//!   twelve -- the list's four rows again, in a different shape.
//! * **A search field.** The recipe book has one (`ui::recipe_book`), on a
//!   desktop, because typing is the fast way through four hundred rows when
//!   there are keys. A phone has no keys worth the half of the glass its
//!   keyboard covers, and a friend who cannot find the axe does not know
//!   what word to type either; a section with a picture of an axe on it is
//!   what they were looking for.
//! * **Sections by station** -- hands, bench, mason's block, wheel,
//!   currier's bench. That is how the table is *written* (`crafting/`, a
//!   file a station) and it answers "where", which is not what a player
//!   looking for a tunic asks. The book filters by station, for the player
//!   who asks that.
//!
//! ## What the grid shows
//!
//! **What the pack can make, first, and then what the player knows how to
//! make and cannot yet.** The list used to be only the first half
//! (`inventory_screen::offered`), which is why there was never anything red
//! on it: a recipe short of a stick was simply not there, and a player
//! short of a stick could not find out what they were short of without the
//! book. "Knows how" is the book's own rule (`discovery`): every ingredient
//! has been in the pack at some time. Hidden recipes stay hidden -- the
//! book's leads are the place for "there is one more thing".
//!
//! Two groups rather than one order: what can be made is what a player
//! opens this page for nine times in ten, and it is always at the top-left
//! of its section where the eye starts. Inside each group the table's own
//! order, which keeps a wood's rows and a tool's ages together.
//!
//! Not shown: the hearths' rows (loaded into a fire, not made from the
//! pack -- `Station::is_hearth`), the retired rows, and the hones that have
//! nothing blunt to hone. A hone is a row per tool, thirty of them, and one
//! the pack cannot run is a sharp axe drawn in grey -- noise in the Tools
//! section of every veteran.
//!
//! ## Hit-testing
//!
//! Every rectangle here is a function of the band the page is given and
//! nothing else, and the drawing and the clicking both ask it: see the
//! note on hit-testing in `CLAUDE.md`. The tests in `craft_menu_tests`
//! press the middle of every tab, every cell and both buttons at several
//! sizes, on a desktop and on glass.

use primitive_shared::crafting::{has_ingredients, is_retired, is_rework, Recipe, RECIPES};
use primitive_shared::discovery::{Discovered, Knowledge};
use primitive_shared::inventory::Inventory;
use primitive_shared::types::{self as t, block_kind, BlockId};

use crate::engine::texture::FaceLayers;
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};

// ---- the sections ----

/// A tab of the making page: which recipes the grid shows.
///
/// **Sorted by what the thing made is *for*, not by where it is made.**
/// Each recipe is in exactly one section ([`section_of`]) and every one is
/// in `All`.
///
/// The owner named six -- tools, fire, building, food, clothing, weapons --
/// and three more were needed for what is left over:
///
/// * **Healing**, because a bandage is what a bleeding player opens this
///   page for, in a hurry, and it is neither clothing nor food.
/// * **Materials**, for what is made to be made into something else --
///   boards, sticks, cord, flakes, cloth -- and for anything no other
///   section claims. A catch-all with a name a player can guess.
/// * **All**, first, for the player who does not yet know which section a
///   thing is in. It is where the page opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Section {
    #[default]
    All,
    Tools,
    Weapons,
    Fire,
    Building,
    Food,
    Clothing,
    Healing,
    Materials,
}

/// The tabs, left to right. The owner's six in the order of the first
/// evening -- a tool, then something to hunt with, a fire, a roof, a meal,
/// a coat -- and the two that are not on that list after them.
pub const SECTIONS: [Section; 9] = [
    Section::All,
    Section::Tools,
    Section::Weapons,
    Section::Fire,
    Section::Building,
    Section::Food,
    Section::Clothing,
    Section::Healing,
    Section::Materials,
];

impl Section {
    pub fn label(self) -> Msg {
        match self {
            Section::All => Msg::SectionAll,
            Section::Tools => Msg::SectionTools,
            Section::Weapons => Msg::SectionWeapons,
            Section::Fire => Msg::SectionFire,
            Section::Building => Msg::SectionBuilding,
            Section::Food => Msg::SectionFood,
            Section::Clothing => Msg::SectionClothing,
            Section::Healing => Msg::SectionHealing,
            Section::Materials => Msg::SectionMaterials,
        }
    }

    /// The picture on the tab: a thing every player has seen in that
    /// section by the end of the first day, so the tab is recognised before
    /// its word is read.
    pub fn icon(self) -> BlockId {
        match self {
            Section::All => t::BLOCK_CHEST,
            Section::Tools => t::BLOCK_STONE_AXE,
            Section::Weapons => t::BLOCK_FLINT_SPEAR,
            Section::Fire => t::BLOCK_CAMPFIRE,
            Section::Building => t::BLOCK_DOOR,
            Section::Food => t::BLOCK_BOWL,
            Section::Clothing => t::BLOCK_LEATHER_TUNIC,
            Section::Healing => t::BLOCK_BANDAGE,
            Section::Materials => t::BLOCK_CORD,
        }
    }

    /// Whether this tab shows `recipe`.
    pub fn holds(self, recipe: &Recipe) -> bool {
        self == Section::All || section_of(recipe) == self
    }

    /// The tab `steps` along from this one, round the end.
    pub fn step(self, steps: i32) -> Section {
        let at = SECTIONS.iter().position(|&s| s == self).unwrap_or(0) as i32;
        SECTIONS[(at + steps).rem_euclid(SECTIONS.len() as i32) as usize]
    }
}

/// The one section a recipe is in, read off what it makes.
///
/// **Questions the shared crate already answers, asked in order**, and no
/// list of recipe names: a new row lands in a section by being a tool, a
/// garment or a food, the way it already has to be to pass
/// `crafting_tests`' "every made thing is for something". The order is
/// the order of the more particular answer first -- a poisoned spear is a
/// tool with a durability as well as a weapon, a lit kiln gives light as
/// well as being a building, and the weapon and the fire are what the
/// player is looking for.
///
/// The few named kinds below are the ones no predicate claims, each in
/// the section a player would look in; anything still unclaimed is
/// `Materials`, which is the section that says "made to be made into
/// something else".
pub fn section_of(recipe: &Recipe) -> Section {
    let made = recipe.output.0;
    let kind = block_kind(made);
    if primitive_shared::injury::Treatment::of(made).is_some() {
        return Section::Healing;
    }
    if t::is_weapon(made) || primitive_shared::arms::ALL.contains(&kind) {
        return Section::Weapons;
    }
    if primitive_shared::equipment::is_wearable(made) {
        return Section::Clothing;
    }
    if t::is_torch(made) || t::light_emission(made) > 0 || matches!(kind, t::BLOCK_CAMPFIRE | t::BLOCK_KILN | t::BLOCK_BLOOMERY) {
        return Section::Fire;
    }
    // The kitchen as well as the meal: a pot, a jug and a bowl are what
    // food is cooked, carried and eaten in, and a raw one is the same
    // thing before the fire. A must and a cheese working on their own are
    // food on its way (`ferment`), and a salt pan is a kitchen left on the
    // shore.
    if primitive_shared::food::is_food(made)
        || t::is_vessel(made)
        || primitive_shared::ferment::is_working(made)
        || primitive_shared::saltpan::is_pan(made)
        || matches!(kind, t::BLOCK_FLOUR | t::BLOCK_DOUGH | t::BLOCK_VESSEL_RAW | t::BLOCK_JUG_RAW | t::BLOCK_BOWL_RAW | t::BLOCK_BOWL | t::BLOCK_EGG)
    {
        return Section::Food;
    }
    // Everything held in the hand to do something with: the tiered tools,
    // the hoe and the rod, the hammer and the chisel, the compass and the
    // map, a horse's tack and a raft, and the traps set and left.
    if primitive_shared::blocks::definition(made).tool.is_some()
        || t::tool_durability(made).is_some()
        || t::is_implement(made)
        || t::is_workshop_tool(made)
        || t::is_instrument(made)
        || t::is_tack(made)
        || primitive_shared::fishing::Bait::of_block(made).is_some()
        || primitive_shared::snare::is_snare(made)
        || matches!(
            kind,
            t::BLOCK_FISHING_ROD
                | t::BLOCK_FISH_TRAP
                | t::BLOCK_WHETSTONE
                | t::BLOCK_HONING_STONE
                | t::BLOCK_MOULD_RAW
                | t::BLOCK_RAFT
                | t::BLOCK_OAR
                | t::BLOCK_SAIL
                | t::BLOCK_PIT_COVER
        )
    {
        return Section::Tools;
    }
    // What is put down and stays: furniture, the workshops, walls, roofs,
    // steps and the rest. **Placeable is not enough on its own** -- a board
    // and a heap of sand are placeable too, and a player looking for boards
    // looks under materials -- so a placeable thing that other recipes take
    // is materials, unless it is one of the named pieces of a house.
    let furniture = t::is_wooden_furniture(made)
        || t::is_bed(made)
        || t::is_door(made)
        || t::is_seat(made)
        || t::is_step(made)
        || t::is_lattice(made)
        || t::is_stake(made)
        || t::is_barrel(made)
        || primitive_shared::build::is_laid(made)
        || primitive_shared::lean_to::is_lean_to(made)
        || primitive_shared::rack::is_rack(made)
        || primitive_shared::butchery::is_table(made)
        || primitive_shared::crafting::Station::of_workshop(made).is_some()
        || matches!(
            kind,
            t::BLOCK_CHEST
                | t::BLOCK_FRAME
                | t::BLOCK_SANDSTONE_BRICKS
                | t::BLOCK_TILE_ROOF
                | t::BLOCK_THATCH_SLAB
                | t::BLOCK_THATCH_ROOF
                | t::BLOCK_BRANCH_SLAB
                | t::BLOCK_BRANCH_ROOF
                | t::BLOCK_PROP
                | t::BLOCK_PLANTER
                | t::BLOCK_CAIRN
                | t::BLOCK_SAWHORSE
                | t::BLOCK_HAYSTACK
                | t::BLOCK_HIDE_FRAME
                | t::BLOCK_STRAW_BED
        );
    let feeds_a_recipe = RECIPES
        .iter()
        .filter(|r| !is_retired(r))
        .any(|r| r.inputs.iter().any(|&(b, _)| block_kind(b) == kind));
    if furniture || (t::is_placeable(made) && !t::is_item(made) && !feeds_a_recipe) {
        return Section::Building;
    }
    Section::Materials
}

/// What the grid shows on `section`, by index into `RECIPES`: what the pack
/// can make, then what this player knows and cannot make yet. See the
/// module note.
///
/// `known` may be empty -- a test, or the moment before the server's list
/// of what has been held arrives -- and then the grid is what the pack can
/// make, which is what it was before it knew anything else.
pub fn shown(inventory: &Inventory, known: &Discovered, section: Section) -> Vec<usize> {
    let mut now = Vec::new();
    let mut later = Vec::new();
    for (index, recipe) in RECIPES.iter().enumerate() {
        if recipe.station.is_hearth() || is_retired(recipe) || !section.holds(recipe) {
            continue;
        }
        if has_ingredients(inventory, recipe) {
            now.push(index);
        } else if !is_rework(recipe) && known.of(recipe) == Knowledge::Known {
            later.push(index);
        }
    }
    now.extend(later);
    now
}

// ---- layout ----
//
// The page is given its band -- the panel under the pack's own tabs, inside
// its padding -- and cuts it three ways: the row of sections across the
// top, the card down the right, and the grid in what is left, with the
// strip for RECIPES and MAP under it.

/// Air between the page's blocks.
const AIR: f32 = 0.014;
/// Air between two tabs of the row of sections.
const SECTION_GAP: f32 = 0.008;
/// Air between two cells of the grid.
const CELL_GAP: f32 = 0.012;
/// **The smallest a cell is drawn**, and a finger's square on glass
/// (`widgets::FINGER_SIDE`): three times the picture a row of the old list
/// had, which is the "large icons" the owner chose. The grid takes as many
/// columns of at least this as fit and shares what is left between them.
const CELL_MIN: f32 = 0.150;
/// The lane at the grid's right for its scroll bar.
const SCROLL_LANE: f32 = 0.020;
/// How big a section's picture is, and the air round its word.
const SECTION_ICON: f32 = 0.044;
const SECTION_PAD: f32 = 0.008;

/// How tall the row of sections is: a picture over a word, a finger on glass.
fn section_height() -> f32 {
    widgets::tappable(0.094)
}

/// How tall the strip under the grid is, where RECIPES and MAP stand: the
/// pack's tab height, so they are the same buttons they were under the list.
pub fn foot_height() -> f32 {
    widgets::tappable(0.072)
}

/// How tall the card's two buttons are.
fn button_height() -> f32 {
    widgets::tappable(0.072)
}

/// How wide the card is: a third of the page, and never so narrow that a
/// name and a count of three digits do not fit beside an ingredient's
/// picture, nor so wide the grid loses a column it could have had.
fn card_width(band: Rect) -> f32 {
    (band.width() * 0.32).clamp(0.52, 0.68)
}

/// The row of sections, across the top of the band.
pub fn sections_row(band: Rect) -> Rect {
    Rect::new(band.x0, band.y1 - section_height(), band.x1, band.y1)
}

/// The `index`th section's tab, from the left.
pub fn section_rect(index: usize, band: Rect) -> Rect {
    let row = sections_row(band);
    let count = SECTIONS.len() as f32;
    let width = (row.width() - SECTION_GAP * (count - 1.0)) / count;
    let x0 = row.x0 + index as f32 * (width + SECTION_GAP);
    Rect::new(x0, row.y0, x0 + width, row.y1)
}

/// Which section's tab a point is on.
pub fn section_at(at: (f32, f32), band: Rect) -> Option<Section> {
    (0..SECTIONS.len()).find(|&i| section_rect(i, band).contains(at.0, at.1)).map(|i| SECTIONS[i])
}

/// The card: down the right of the band, under the row of sections.
pub fn card_rect(band: Rect) -> Rect {
    let top = sections_row(band).y0 - AIR;
    Rect::new(band.x1 - card_width(band), band.y0, band.x1, top)
}

/// The grid's column: left of the card, under the sections -- the grid and
/// the strip under it.
fn column(band: Rect) -> Rect {
    let card = card_rect(band);
    Rect::new(band.x0, band.y0, card.x0 - AIR, card.y1)
}

/// The strip at the foot of the grid's column: RECIPES and MAP at its
/// right end (`inventory_screen::journal_button_rect`), how far down the
/// grid is at its left.
pub fn foot_rect(band: Rect) -> Rect {
    let column = column(band);
    Rect::new(column.x0, column.y0, column.x1, column.y0 + foot_height())
}

/// The room the cells and the scroll bar share.
pub fn grid_rect(band: Rect) -> Rect {
    let column = column(band);
    Rect::new(column.x0, foot_rect(band).y1 + AIR, column.x1, column.y1)
}

/// How many columns of cells the grid has.
pub fn columns(band: Rect) -> usize {
    let room = grid_rect(band).width() - SCROLL_LANE;
    (((room + CELL_GAP) / (CELL_MIN + CELL_GAP)).floor() as usize).max(1)
}

/// A cell's side: the room shared between the columns, and never more than
/// the grid's height holds a row of.
pub fn cell_side(band: Rect) -> f32 {
    let grid = grid_rect(band);
    let n = columns(band) as f32;
    ((grid.width() - SCROLL_LANE - CELL_GAP * (n - 1.0)) / n).min(grid.height()).max(0.0)
}

/// How many rows of cells are on screen at once; the rest scroll.
pub fn rows(band: Rect) -> usize {
    let side = cell_side(band);
    (((grid_rect(band).height() + CELL_GAP) / (side + CELL_GAP)).floor() as usize).max(1)
}

/// How many cells are on screen at once.
pub fn visible(band: Rect) -> usize {
    rows(band) * columns(band)
}

/// How many rows a list of `count` recipes takes.
pub fn rows_of(count: usize, band: Rect) -> usize {
    count.div_ceil(columns(band))
}

/// The furthest the grid can be scrolled, in rows, for a list of `count`.
pub fn last_scroll(count: usize, band: Rect) -> usize {
    rows_of(count, band).saturating_sub(rows(band))
}

/// Where the `place`th recipe of the list is drawn, with the grid scrolled
/// down `scroll` rows. Rows above the window come out above the grid --
/// they are drawn by nobody and hit by nothing (`cell_at` asks only the
/// places on screen).
pub fn cell_rect(place: usize, scroll: usize, band: Rect) -> Rect {
    let grid = grid_rect(band);
    let side = cell_side(band);
    let n = columns(band);
    let column = (place % n) as f32;
    let row = (place / n) as f32 - scroll as f32;
    let x0 = grid.x0 + column * (side + CELL_GAP);
    let y1 = grid.y1 - row * (side + CELL_GAP);
    Rect::new(x0, y1 - side, x0 + side, y1)
}

/// The places of a list of `count` that are on screen with the grid
/// scrolled `scroll` rows.
pub fn on_screen(count: usize, scroll: usize, band: Rect) -> std::ops::Range<usize> {
    let first = (scroll * columns(band)).min(count);
    first..(first + visible(band)).min(count)
}

/// Which place of a list of `count` a point is on.
pub fn cell_at(at: (f32, f32), count: usize, scroll: usize, band: Rect) -> Option<usize> {
    on_screen(count, scroll, band).find(|&place| cell_rect(place, scroll, band).contains(at.0, at.1))
}

/// The card's two buttons, side by side at its foot: MAKE at the left, in
/// the accent, and MAKE ALL at the right.
pub fn button_rect(choice: crate::ui::split_bar::Choice, band: Rect) -> Rect {
    let card = card_rect(band);
    let pad = 0.014;
    let (y0, y1) = (card.y0 + pad, card.y0 + pad + button_height());
    let half = (card.width() - pad * 3.0) / 2.0;
    match choice {
        crate::ui::split_bar::Choice::All => Rect::new(card.x1 - pad - half, y0, card.x1 - pad, y1),
        _ => Rect::new(card.x0 + pad, y0, card.x0 + pad + half, y1),
    }
}

// ---- drawing ----

/// Everything the page draws from, in one argument: the drawing function
/// would otherwise take eleven.
pub struct Page<'a> {
    pub band: Rect,
    pub inventory: &'a Inventory,
    pub list: &'a [usize],
    pub section: Section,
    pub scroll: usize,
    /// The recipe under the pointer, if any: shown on the card ahead of the
    /// chosen one, so a mouse reads a recipe by resting on it.
    pub hovered: Option<usize>,
    /// The recipe chosen, or the one the card falls back to.
    pub chosen: Option<usize>,
    pub cursor: Option<(f32, f32)>,
    pub heat: primitive_shared::crafting::Heat,
    pub language: Language,
    /// Numbers rather than words, where the settings asked for them.
    pub detailed: bool,
}

/// Paints the page.
pub fn paint(p: &mut Painter, layers: &FaceLayers, page: &Page) {
    paint_sections(p, layers, page);
    paint_grid(p, layers, page);
    paint_card(p, layers, page);
}

fn paint_sections(p: &mut Painter, layers: &FaceLayers, page: &Page) {
    let note = widgets::size::note();
    for (index, &section) in SECTIONS.iter().enumerate() {
        let rect = section_rect(index, page.band);
        let picked = section == page.section;
        let hovered = page.cursor.is_some_and(|(x, y)| rect.contains(x, y));
        p.well(rect, if picked { p.theme().row_selected } else { p.theme().row });
        if picked {
            p.flat_box(rect, [0.0; 4], widgets::ink::accent());
        } else if hovered {
            p.flat_box(rect, [0.0; 4], p.theme().edge_hover);
        }
        // A picture over a word, both centred. **Over, not beside**: nine
        // tabs across the pack leave a fifth of a unit each, and a picture
        // beside «ЛЕЧЕНИЕ» left the word a room it could only be written in
        // too small to read on a phone (`widgets::MIN_CAP_DP`).
        let word_height = widgets::cap_height(note);
        let stack = SECTION_ICON + SECTION_PAD + word_height;
        let top = rect.centre_y() + stack / 2.0;
        let icon = Rect::new(rect.centre_x() - SECTION_ICON / 2.0, top - SECTION_ICON, rect.centre_x() + SECTION_ICON / 2.0, top);
        crate::ui::inventory_screen::item_picture(p, icon, layers, section.icon(), [1.0; 4]);
        let (word, scale) = widgets::fit_line(page.language.text(section.label()), note, rect.width() - SECTION_PAD * 2.0);
        let width = widgets::ink_width(&word, scale);
        let ink = if picked { widgets::ink::accent() } else { widgets::ink::text() };
        p.text(&word, rect.centre_x() - width / 2.0, icon.y0 - SECTION_PAD, scale, ink);
    }
}

fn paint_grid(p: &mut Painter, layers: &FaceLayers, page: &Page) {
    use primitive_shared::crafting::feasibility;
    let band = page.band;
    let grid = grid_rect(band);
    p.well(Rect::new(grid.x0 - 0.006, grid.y0 - 0.006, grid.x1 + 0.006, grid.y1 + 0.006), p.theme().tray);
    let count = page.list.len();
    if count == 0 {
        // One quiet line where the cells would be, wrapped rather than cut.
        let room = grid.width() - 0.04;
        let mut y = grid.y1 - 0.03;
        for line in widgets::wrap_to(page.language.text(Msg::NothingInSection), widgets::size::note(), room) {
            p.text(&line, grid.x0 + 0.02, y, widgets::size::note(), widgets::ink::faded());
            y -= widgets::line_height(widgets::size::note());
        }
        return;
    }
    let scroll = page.scroll.min(last_scroll(count, band));
    for place in on_screen(count, scroll, band) {
        let index = page.list[place];
        let Some(recipe) = RECIPES.get(index) else { continue };
        let cell = cell_rect(place, scroll, band);
        p.cell(cell, p.theme().well);
        if page.chosen == Some(index) {
            p.cell_ring(cell, crate::ui::inventory_screen::HIGHLIGHT_SOURCE_RING);
        } else if page.hovered == Some(index) {
            p.cell_ring(cell, crate::ui::inventory_screen::HIGHLIGHT_HOVER_GLOW);
        }
        // **Grey when it cannot be made here and now**, whatever the reason:
        // the card says which, in red. Drawn whole rather than left out, so
        // the thing a player is looking for is on the page with what it is
        // short of a click away.
        let ready = feasibility(page.inventory, recipe, page.heat).is_ready();
        let tint = if ready { crate::ui::hotbar::icon_tint(recipe.output.0, [1.0; 4]) } else { crate::ui::inventory_screen::GHOST };
        crate::ui::inventory_screen::item_icon(p, cell, layers, recipe.output.0, tint);
        // How many one making gives, in the slot's own corner and hand.
        if recipe.output.1 > 1 {
            let label = recipe.output.1.to_string();
            let (x, y) = crate::ui::inventory_screen::count_origin(cell, &label);
            crate::ui::inventory_screen::count_text(p, &label, x, y);
        }
    }
    // The scroll bar, when there is more than one window of cells.
    let total = rows_of(count, band);
    if total > rows(band) {
        let track = Rect::new(grid.x1 - SCROLL_LANE + 0.006, grid.y0, grid.x1 - 0.002, grid.y1);
        p.track(track, p.theme().well);
        let span = track.height();
        let fraction = rows(band) as f32 / total as f32;
        let travel = span * (1.0 - fraction);
        let offset = travel * scroll as f32 / last_scroll(count, band).max(1) as f32;
        p.quad(Rect::new(track.x0, track.y1 - offset - span * fraction, track.x1, track.y1 - offset), p.theme().ink_dim);
    }
    // ...and in words, at the left of the strip under the grid: "9-16 of 40".
    if total > rows(band) {
        let shown = on_screen(count, scroll, band);
        let words = format!("{}-{} {} {}", shown.start + 1, shown.end, page.language.text(Msg::Of), count);
        let foot = foot_rect(band);
        p.label_left(Rect::new(foot.x0, foot.y0, foot.x0 + foot.width() * 0.4, foot.y1), &words, 0.004, widgets::size::note(), widgets::ink::faded());
    }
}

fn paint_card(p: &mut Painter, layers: &FaceLayers, page: &Page) {
    use primitive_shared::crafting::feasibility;
    let band = page.band;
    let card = card_rect(band);
    p.well(card, p.theme().tray);
    let Some(index) = page.hovered.or(page.chosen) else {
        // Nothing to show: the grid says why, and the buttons are drawn dead
        // so the page has the same shape whatever is on it.
        paint_buttons(p, page, false);
        return;
    };
    let Some(recipe) = RECIPES.get(index) else { return };
    let language = page.language;
    let pad = 0.015;
    let big = 0.100;
    let picture = Rect::new(card.x0 + pad, card.y1 - pad - big, card.x0 + pad + big, card.y1 - pad);
    item_picture_tinted(p, picture, layers, recipe.output.0);
    let room = card.x1 - picture.x1 - pad * 2.0;
    let (name, scale) = widgets::fit_line(&crate::ui::names::recipe(recipe.name, language), crate::ui::style::size(crate::ui::style::Text::Heading), room);
    p.text(&name, picture.x1 + pad, picture.y1 - 0.004, scale, widgets::ink::accent());
    let made = format!("x{}", recipe.output.1);
    p.text(&made, picture.x1 + pad, picture.y1 - 0.012 - widgets::cell_height(scale), widgets::size::note(), widgets::ink::faded());

    let lines = card_lines(page.inventory, recipe, page.heat, language, page.detailed);
    let mut y = picture.y0 - 0.014;
    let buttons_top = button_rect(crate::ui::split_bar::Choice::One, band).y1 + 0.012;
    // Closer together, never fewer: a card that hides what it needs is a
    // card that lies about why MAKE is dead.
    let line = (widgets::line_height(widgets::size::note()).max(0.044)).min((y - buttons_top) / lines.len().max(1) as f32);
    let note = widgets::size::note().min(line / widgets::line_height(1.0));
    for written in &lines {
        let mut x = card.x0 + pad;
        if let Some(block) = written.block {
            let icon = Rect::new(x, y - line + 0.004, x + line - 0.008, y - 0.004);
            item_picture_tinted(p, icon, layers, block);
            x = icon.x1;
        }
        let row = Rect::new(x, y - line, card.x1 - pad, y);
        let (text, s) = widgets::fit_line(&written.words, note, row.width() - 0.012);
        p.label_left(row, &text, 0.010, s, if written.enough { widgets::ink::good() } else { widgets::ink::danger() });
        y -= line;
    }
    paint_buttons(p, page, feasibility(page.inventory, recipe, page.heat).is_ready());
}

/// One line of the card under the recipe's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLine {
    /// The ingredient drawn at the line's left, if the line is about one.
    pub block: Option<BlockId>,
    pub words: String,
    /// Green when true; **red when false** -- short of it, or in the way.
    pub enough: bool,
}

/// What the card says under a recipe's name: a line an ingredient, then a
/// line for everything else in the way. Its own function so the colour of
/// every line can be asked without a picture.
pub fn card_lines(inventory: &Inventory, recipe: &Recipe, heat: primitive_shared::crafting::Heat, language: Language, detailed: bool) -> Vec<CardLine> {
    use primitive_shared::crafting::{shortfall, Shortfall};
    let short = shortfall(inventory, recipe, heat);
    // What it needs, a line an ingredient: the picture, the name, and
    // have / need -- **in red when it is short**, green when it is there.
    // Short is the server's own answer (`crafting::shortfall`), which counts
    // a birch board for a row that names oak and a bronze chisel for one
    // that names flint: `inventory.count` of the named block alone drew
    // "0/4" in red over a pack full of birch boards.
    let mut lines = Vec::new();
    for &(block, amount) in recipe.inputs {
        let missing = short.iter().find_map(|s| match *s {
            Shortfall::Ingredient { block: b, have, .. } if b == block => Some(Some(have)),
            Shortfall::Tool(b) if b == block => Some(None),
            _ => None,
        });
        let have = match missing {
            Some(Some(have)) => have,
            Some(None) => 0,
            None => primitive_shared::crafting::count_for(inventory, recipe, block),
        };
        let words = format!("{}  {have}/{amount}", crate::ui::names::block(block, language));
        lines.push(CardLine { block: Some(block), words, enough: missing.is_none() });
    }
    // ...where it is made, when that is anywhere but the hands: in green
    // while the bench or the wheel is within reach, so a player at one
    // reads that this is the place; and in red, below, when it is not.
    let station = recipe.station;
    if station != primitive_shared::crafting::Station::Hands && heat.allows(station) {
        lines.push(CardLine { block: None, words: crate::ui::recipe_book::shortfall_text(Shortfall::Station(station), language), enough: true });
    }
    // ...and what no count of ingredients says: the station that is not
    // within reach, the hone with nothing blunt, the full pack. In red, in
    // the book's own words (`recipe_book::shortfall_text`).
    for &s in &short {
        if !matches!(s, Shortfall::Ingredient { .. } | Shortfall::Tool(_)) {
            lines.push(CardLine { block: None, words: crate::ui::recipe_book::shortfall_text(s, language), enough: false });
        }
    }
    // ...and the odds of a knapping spending its flint for nothing
    // (`Recipe::failure`), which the note over the old list said in the
    // colour of a refusal: in a word unless the numbers were asked for.
    if recipe.failure > 0.0 {
        let words = if detailed {
            format!("{:.0}%", recipe.failure * 100.0)
        } else {
            language.text(crate::ui::words::chance(recipe.failure)).to_string()
        };
        lines.push(CardLine { block: None, words, enough: false });
    }
    lines
}

/// MAKE in the accent and MAKE ALL beside it, live only when the recipe on
/// the card can be made here and now.
fn paint_buttons(p: &mut Painter, page: &Page, ready: bool) {
    use crate::ui::split_bar::Choice;
    for choice in [Choice::One, Choice::All] {
        let rect = button_rect(choice, page.band);
        let hovered = page.cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let press = if hovered { widgets::Press::Hovered } else { widgets::Press::Idle };
        let label = page.language.text(if choice == Choice::All { Msg::MakeAll } else { Msg::Make });
        if choice == Choice::One {
            p.primary(rect, label, press, ready);
        } else {
            p.pressable(rect, label, press, ready);
        }
    }
}

/// A picture in its garment's colour, the way the pack's squares draw it.
fn item_picture_tinted(p: &mut Painter, rect: Rect, layers: &FaceLayers, block: BlockId) {
    crate::ui::inventory_screen::item_picture(p, rect, layers, block, crate::ui::hotbar::icon_tint(block, [1.0; 4]));
}

#[cfg(test)]
#[path = "craft_menu_tests.rs"]
mod tests;
