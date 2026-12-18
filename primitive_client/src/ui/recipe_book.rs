//! The recipe book: what this player knows how to make, and what they are
//! one find away from.
//!
//! ## Its own screen, not a tab of the pack
//!
//! The pack's crafting grid answers "what can I make *now*" -- it lists
//! only what the player has the ingredients for (see
//! `inventory_screen::offered`), and that is right for a screen a player
//! opens with their hands full. The book answers the other question,
//! "what is this for, and what do I need", which is asked with empty
//! hands, by somebody deciding where to walk tomorrow. Two questions, two
//! screens: a tab inside the pack would have had to be both at once, in a
//! panel already three columns wide. It lives beside the map instead,
//! because the two are read together -- the book says there is a second
//! metal, the map says where the hills are.
//!
//! ## What a row shows, and what it does not
//!
//! A known recipe shows everything: what it makes, what it takes and how
//! much of each the pack holds, where it has to be done, **how hot the
//! fire has to be** (in the colour a smith reads -- see `hearth::Glow`),
//! what is still in the way that a list of ingredients cannot say (a tool,
//! a hone with nothing blunt left, a full pack), what comes back, and
//! **what the thing made is itself good for** -- the book read backwards
//! (`crafting::uses`), which is the question a player holding their first
//! flint actually has.
//! A lead (see `primitive_shared::discovery`) shows the thing it makes and
//! the ingredients that have been held, and draws the one that has not as
//! a question mark. **The search never matches that ingredient**, or a
//! player could type every block name in turn and read the answer off
//! which rows appear.
//!
//! ## Search on a keyboard, filters for a finger
//!
//! Typing is the fast way through a long list, and a desktop has a
//! keyboard. A phone's keyboard covers half the glass and this screen is
//! the other half; so the stations are a row of buttons, which work on
//! both, and the search field is drawn only where there are keys to type
//! into it with.

use primitive_shared::crafting::{count_for, feasibility, Feasibility, Heat, Recipe, Shortfall, Station, RECIPES};
use primitive_shared::discovery::{Discovered, Knowledge};
use primitive_shared::inventory::Inventory;
use primitive_shared::types::{block_kind, block_name, BlockId, BLOCK_BLOOMERY, BLOCK_CAMPFIRE, BLOCK_KILN};

use crate::engine::texture::FaceLayers;
use crate::ui::inventory_screen::item_picture;
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};

/// Which stations the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Filter {
    #[default]
    All,
    Hands,
    Fire,
    Kiln,
    Bloomery,
    /// All four workshops under one chip. See `Msg::RecipesWorkshops`.
    Workshops,
}

pub const FILTERS: [Filter; 6] =
    [Filter::All, Filter::Hands, Filter::Workshops, Filter::Fire, Filter::Kiln, Filter::Bloomery];

impl Filter {
    fn label(self) -> Msg {
        match self {
            Filter::All => Msg::RecipesAll,
            Filter::Hands => Msg::RecipesHands,
            Filter::Fire => Msg::Campfire,
            Filter::Kiln => Msg::Kiln,
            Filter::Bloomery => Msg::Bloomery,
            Filter::Workshops => Msg::RecipesWorkshops,
        }
    }

    fn admits(self, station: Station) -> bool {
        match self {
            Filter::All => true,
            Filter::Hands => station == Station::Hands,
            Filter::Fire => station == Station::Heat,
            Filter::Kiln => station == Station::Forge,
            Filter::Bloomery => station == Station::Bloomery,
            Filter::Workshops => Station::WORKSHOPS.contains(&station),
        }
    }
}

/// One row of the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Into `RECIPES`.
    pub index: usize,
    pub knowledge: Knowledge,
}

/// Whether `query` finds `recipe`, without looking at `hidden`.
fn matches(recipe: &Recipe, query: &str, hidden: Option<BlockId>) -> bool {
    if query.is_empty() {
        return true;
    }
    // Against the name as it is printed, in any of the languages, as well
    // as the identifier: "copper ingot" and "медный слиток" both find
    // what the screen calls one. See `names::block_found`.
    crate::ui::names::recipe_found(recipe.name, query)
        || crate::ui::names::block_found(block_name(recipe.output.0), query)
        || recipe
            .inputs
            .iter()
            .filter(|&&(block, _)| Some(block_kind(block)) != hidden)
            .any(|&(block, _)| crate::ui::names::block_found(block_name(block), query))
}

/// The rows a player sees, in the order they see them.
///
/// **Known first, then leads**, each in table order. Table order is kept
/// within each, for the reason the pack's grid keeps it: two rows never
/// swap places, so a recipe that was above another is still above it the
/// next time both are listed.
pub fn entries(discovered: &Discovered, filter: Filter, query: &str) -> Vec<Entry> {
    let query = query.trim().to_lowercase();
    let mut known = Vec::new();
    let mut leads = Vec::new();
    for (index, recipe) in RECIPES.iter().enumerate() {
        if !filter.admits(recipe.station) {
            continue;
        }
        let knowledge = discovered.of(recipe);
        let hidden = match knowledge {
            Knowledge::Hidden => continue,
            Knowledge::Lead { missing } => Some(missing),
            Knowledge::Known => None,
        };
        if !matches(recipe, &query, hidden) {
            continue;
        }
        let entry = Entry { index, knowledge };
        if hidden.is_some() {
            leads.push(entry);
        } else {
            known.push(entry);
        }
    }
    known.extend(leads);
    known
}

// ---- layout ----
//
// Everything is placed inside the `body` the journal hands over, and
// every rectangle comes from one function used by both the drawing and the
// hit-testing.

const GAP: f32 = 0.014;

fn chip_height() -> f32 {
    widgets::tappable(0.075)
}

/// Height of an illustrated index tile.
pub fn row_height() -> f32 {
    widgets::tappable(0.19)
}

/// Where a filter button is.
pub fn filter_rect(filter: Filter, body: Rect) -> Rect {
    let index = FILTERS.iter().position(|f| *f == filter).unwrap_or(0) as f32;
    let n = FILTERS.len() as f32;
    let search = if widgets::touch_layout() { 0.0 } else { (body.width() * 0.26).max(0.34) };
    let width = (body.width() - search - GAP * (n - 1.0)) / n;
    let x0 = body.x0 + index * (width + GAP);
    Rect::new(x0, body.y1 - chip_height(), x0 + width, body.y1)
}

/// Where the search field is: the rest of the filter row.
pub fn search_rect(body: Rect) -> Rect {
    let last = FILTERS[FILTERS.len() - 1];
    let x0 = filter_rect(last, body).x1 + GAP * 2.0;
    Rect::new(x0.min(body.x1), body.y1 - chip_height(), body.x1, body.y1)
}

/// The column the rows are in.
pub fn list_rect(body: Rect) -> Rect {
    let width = (body.width() * 0.46).clamp(0.8, 1.6).min(body.width());
    Rect::new(body.x0, body.y0, body.x0 + width, body.y1 - chip_height() - GAP)
}

/// The pane that reads out the chosen recipe.
pub fn detail_rect(body: Rect) -> Rect {
    let list = list_rect(body);
    Rect::new(list.x1 + GAP * 2.0, body.y0, body.x1, list.y1)
}

fn columns(body: Rect) -> usize {
    ((list_rect(body).width() - 0.10) / 0.38).floor().max(1.0) as usize
}

pub(super) fn turn_rect(body: Rect, next: bool) -> Rect {
    let page = list_rect(body);
    let width = (page.width() * 0.24).clamp(0.16, 0.32);
    let x = if next { page.x1 - width - 0.04 } else { page.x0 + 0.04 };
    Rect::new(x, page.y0 + 0.035, x + width, page.y0 + 0.035 + chip_height())
}

/// Number of illustrated recipes per page.
pub fn visible_rows(body: Rect) -> usize {
    let height = list_rect(body).y1 - turn_rect(body, false).y1 - 0.05;
    columns(body) * ((height / row_height()).floor() as usize).max(1)
}

/// Where the row in `place` on screen is.
pub fn row_rect(place: usize, body: Rect) -> Rect {
    let list = list_rect(body);
    let cols = columns(body);
    let width = (list.width() - 0.10) / cols as f32;
    let x = list.x0 + 0.045 + (place % cols) as f32 * width;
    let y1 = list.y1 - 0.04 - (place / cols) as f32 * row_height();
    Rect::new(x, y1 - row_height() + GAP, x + width - GAP, y1)
}

/// Which row on screen a point is over.
pub fn row_at(at: (f32, f32), body: Rect) -> Option<usize> {
    (0..visible_rows(body)).find(|&place| row_rect(place, body).contains(at.0, at.1))
}

/// Which filter a point is over.
pub fn filter_at(at: (f32, f32), body: Rect) -> Option<Filter> {
    FILTERS.into_iter().find(|f| filter_rect(*f, body).contains(at.0, at.1))
}

/// What the book is showing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecipeBook {
    filter: Filter,
    pub(super) query: super::field::TextField,
    scroll: usize,
    /// Into `RECIPES`. `None` reads out the first row.
    selected: Option<usize>,
    /// Whether a row's odds are a percentage or a word (`ui::words`,
    /// `ClientSettings::detailed_numbers`). Set by the journal every frame.
    pub detailed: bool,
}

/// The longest search worth typing. Past this the field would run under
/// the edge of the window, and no recipe name is this long.
const QUERY_LIMIT: usize = 24;

impl RecipeBook {
    #[cfg(test)]
    pub fn query(&self) -> &str {
        self.query.text()
    }

    pub fn type_char(&mut self, c: char) {
        if c.is_control() || (self.query.chars() >= QUERY_LIMIT && self.query.selection().is_none()) {
            return;
        }
        self.query.insert(c);
        self.scroll = 0;
    }

    pub(super) fn edit_query(&mut self, edit: super::menu::Edit) {
        let len = self.query.text().len();
        edit.apply(&mut self.query);
        if self.query.text().len() != len { self.scroll = 0; }
    }

    /// Each wheel gesture turns one page.
    pub fn scroll_by(&mut self, rows: i32, discovered: &Discovered, body: Rect) {
        let total = entries(discovered, self.filter, self.query.text()).len();
        let last = total.saturating_sub(1) / visible_rows(body);
        self.scroll = (self.scroll.min(last) as i64 + i64::from(rows)).clamp(0, last as i64) as usize;
    }

    /// A press at `at`. Answers whether it changed anything.
    pub fn click(&mut self, at: (f32, f32), discovered: &Discovered, body: Rect) -> bool {
        if let Some(filter) = filter_at(at, body) {
            let changed = filter != self.filter || self.scroll != 0;
            self.filter = filter;
            self.scroll = 0;
            return changed;
        }
        for next in [false, true] {
            if turn_rect(body, next).contains(at.0, at.1) {
                let old = self.scroll;
                self.scroll_by(if next { 1 } else { -1 }, discovered, body);
                return old != self.scroll;
            }
        }
        if let Some(place) = row_at(at, body) {
            let rows = entries(discovered, self.filter, self.query.text());
            let size = visible_rows(body);
            let page = self.scroll.min(rows.len().saturating_sub(1) / size);
            if let Some(entry) = rows.get(page * size + place) {
                let changed = self.selected != Some(entry.index);
                self.selected = Some(entry.index);
                return changed;
            }
        }
        false
    }

    /// Everything `paint` reads that belongs to the book.
    pub fn key(&self) -> impl std::hash::Hash + '_ {
        (self.filter, self.query.text(), self.query.caret(), self.query.selection(), self.scroll, self.selected)
    }

    /// Draws the book into `body`.
    #[allow(clippy::too_many_arguments)] // a book, its pictures, a pack, the knowledge, a place, a pointer, a language
    pub fn paint(
        &self,
        p: &mut Painter,
        layers: &FaceLayers,
        inventory: &Inventory,
        discovered: &Discovered,
        body: Rect,
        cursor: Option<(f32, f32)>,
        language: Language,
    ) {
        let hovered = |rect: Rect| cursor.is_some_and(|(x, y)| rect.contains(x, y));

        for filter in FILTERS {
            let rect = filter_rect(filter, body);
            let active = self.filter == filter;
            p.quad(rect, if active { [0.34, 0.085, 0.034, 1.0] } else if hovered(rect) {
                [0.24, 0.124, 0.055, 1.0]
            } else { [0.115, 0.057, 0.026, 1.0] });
            p.border(rect, 0.004, if active { [0.92, 0.55, 0.17, 1.0] } else { [0.42, 0.24, 0.10, 1.0] });
            let (name, size) = widgets::fit_line(language.text(filter.label()), widgets::size::caption(), rect.width() - 0.018);
            p.label_in(rect, &name, size, [1.0, 0.86, 0.58, 1.0]);
        }
        // **Inside the wells the writing is on a dark material**, whatever
        // the page is. The book lies on paper (`style::Surface::Reading`),
        // so every ink asked for below came out in the paper's dark inks --
        // brown names on a near-black well, a count nobody could read
        // ("в рецептах проблемы с цветом элементов"). The buttons above are
        // drawn on the paper and keep its inks; the paper's state is put
        // back for whatever the page draws after the book.
        let on_paper = crate::ui::style::writing_on_light();
        crate::ui::style::writing_on(false);
        if !widgets::touch_layout() {
            let field = search_rect(body);
            if field.width() > 0.2 {
                p.text_field(field, &self.query, language.text(Msg::RecipesSearch), true, true);
            }
        }
        crate::ui::style::writing_on(true);
        self.paint_wells(p, layers, inventory, discovered, body, cursor, language);
        crate::ui::style::writing_on(on_paper);
    }

    #[allow(clippy::too_many_arguments)] // `paint`'s own arguments
    fn paint_wells(
        &self,
        p: &mut Painter,
        layers: &FaceLayers,
        inventory: &Inventory,
        discovered: &Discovered,
        body: Rect,
        cursor: Option<(f32, f32)>,
        language: Language,
    ) {
        let hovered = |rect: Rect| cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let rows = entries(discovered, self.filter, self.query.text());
        let list = list_rect(body);
        let pane = detail_rect(body);
        let size = visible_rows(body);
        let pages = rows.len().div_ceil(size).max(1);
        let page = self.scroll.min(pages - 1);
        let rows = &rows[page * size..rows.len().min((page + 1) * size)];
        crate::ui::style::writing_on(true);
        for (leaf, texture) in [(list, widgets::Piece::BookLeft), (pane, widgets::Piece::BookRight)] {
            if !p.mark(leaf, texture) {
                p.quad(leaf, [0.82, 0.70, 0.49, 1.0]);
            }
            p.border(leaf, 0.008, [0.23, 0.095, 0.032, 1.0]);
        }
        p.quad(Rect::new(list.x1, list.y0, pane.x0, list.y1), [0.13, 0.064, 0.028, 1.0]);
        for fraction in [0.14, 0.36, 0.64, 0.86] {
            let y = list.y0 + list.height() * fraction;
            p.quad(Rect::new(list.x1 - 0.016, y - 0.006, pane.x0 + 0.016, y + 0.006), [0.62, 0.37, 0.13, 1.0]);
        }
        let prev = turn_rect(body, false);
        let next = turn_rect(body, true);
        for (rect, label, enabled) in [(prev, "<", page > 0), (next, ">", page + 1 < pages)] {
            if enabled {
                p.quad(rect, if hovered(rect) { HOVER } else { CHOSEN });
            }
            p.border(rect, 0.004, if enabled { HEADING } else { [0.41, 0.29, 0.15, 0.45] });
            p.label_in(rect, label, widgets::size::body(), if enabled { HEADING } else { widgets::ink::faded() });
        }
        p.label_in(Rect::new(prev.x1, prev.y0, next.x0, prev.y1), &format!("{} / {pages}", page + 1), widgets::size::body(), HEADING);
        if rows.is_empty() {
            let (x, y) = (pane.centre_x(), pane.centre_y());
            let _ = p.mark(Rect::new(x - 0.15, y - 0.15, x + 0.15, y + 0.15), widgets::Piece::BookOpen);
            let message = if discovered.is_empty() { Msg::RecipesEmpty } else { Msg::RecipesNoMatch };
            let lines = widgets::wrap(language.text(message), ((list.width() - 0.08) / widgets::measure("m", widgets::size::body())).max(8.0) as usize);
            for (n, line) in lines.iter().enumerate() {
                p.text(line, list.x0 + 0.04, list.y1 - 0.06 - n as f32 * 0.06, widgets::size::body(), widgets::ink::faded());
            }
        }
        let chosen = self
            .selected
            .and_then(|index| rows.iter().find(|entry| entry.index == index))
            .or_else(|| rows.first())
            .copied();
        for (place, entry) in rows.iter().enumerate() {
            let rect = row_rect(place, body);
            let recipe = &RECIPES[entry.index];
            let lead = matches!(entry.knowledge, Knowledge::Lead { .. });
            if Some(entry.index) == chosen.map(|c| c.index) {
                p.quad(rect, CHOSEN);
                p.border(rect, 0.005, HEADING);
                p.quad(Rect::new(rect.x0, rect.y0, rect.x0 + 0.012, rect.y1), BAD);
            } else if hovered(rect) {
                p.quad(rect, HOVER);
            } else {
                p.quad(rect, [1.0, 0.86, 0.55, 0.24]);
                p.border(rect, 0.002, [0.32, 0.16, 0.06, 0.36]);
            }
            let half = rect.height().min(rect.width()) * 0.32;
            let icon = Rect::new(rect.centre_x() - half, rect.y1 - 0.01 - half * 2.0, rect.centre_x() + half, rect.y1 - 0.01);
            item_picture(p, icon, layers, recipe.output.0, tint(recipe.output.0, lead));
            let makeable = !lead && feasibility(inventory, recipe, EVERYWHERE) == Feasibility::Ready;
            let count = if lead { "?".to_string() } else { format!("x{}", recipe.output.1) };
            let count_rect = Rect::new(icon.x1, icon.y0, rect.x1, icon.y1);
            p.label_in(count_rect, &count, widgets::size::note(), if makeable { GOOD } else { widgets::ink::faded() });
            let caption = Rect::new(rect.x0, rect.y0, rect.x1, icon.y0);
            let name = crate::ui::names::recipe(recipe.name, language);
            let (label, scale) = widgets::fit_line(&name, widgets::size::note(), caption.width() - 0.018);
            p.label_in(caption, &label, scale, if makeable { GOOD } else { widgets::ink::text() });
        }

        if pane.width() < 0.4 {
            return;
        }
        if let Some(entry) = chosen {
            read_out(p, layers, inventory, discovered, &RECIPES[entry.index], entry.knowledge, pane, language, self.detailed);
        }
    }
}

/// One line of "what is missing", in this player's language.
///
/// **Here rather than in either screen**, because both the book and the
/// pack's crafting list say it and they must say it the same way: two
/// wordings of the same refusal is two different games to learn, and the
/// one in the pack is read in a hurry against the one in the book that is
/// read carefully. See `crafting::Shortfall`.
pub fn shortfall_text(short: Shortfall, language: Language) -> String {
    use crate::ui::names;
    match short {
        Shortfall::Ingredient { block, have, need } => {
            format!("{} {}/{}", names::block(block, language), have, need)
        }
        // The tool is named and the count is not, because any rung of its
        // ladder will do: "1/1 bronze chisel" to a player who could knap a
        // flint one would send them to the wrong age entirely.
        Shortfall::Tool(block) => {
            format!("{} {}", language.text(Msg::RecipeNeedTool), names::block(block, language))
        }
        Shortfall::NothingToWork(_) => language.text(Msg::RecipeNothingToWork).to_string(),
        Shortfall::Station(station) => language.text(station_msg(station)).to_string(),
        Shortfall::NoRoom => language.text(Msg::NoRoom).to_string(),
    }
}

/// Where a row is done, as a sentence.
fn station_msg(station: Station) -> Msg {
    match station {
        Station::Hands => Msg::RecipeByHand,
        Station::Heat => Msg::RecipeAtFire,
        Station::Forge => Msg::RecipeAtKiln,
        Station::Bloomery => Msg::RecipeAtBloomery,
        Station::Bench => Msg::RecipeAtBench,
        Station::Mason => Msg::RecipeAtMason,
        Station::Wheel => Msg::RecipeAtWheel,
        Station::Leather => Msg::RecipeAtLeatherBench,
    }
}

// Dark inks on the two parchment leaves.
const CHOSEN: [f32; 4] = [0.80, 0.52, 0.20, 1.0];
const HOVER: [f32; 4] = [0.95, 0.85, 0.62, 1.0];
const GOOD: [f32; 4] = [0.028, 0.14, 0.025, 1.0];
const BAD: [f32; 4] = [0.32, 0.025, 0.012, 1.0];
const HEADING: [f32; 4] = [0.21, 0.075, 0.018, 1.0];

/// The tint an icon is drawn in: the garment's material where it has one
/// (see `hotbar::icon_tint`), and greyed for a lead, whose picture is a
/// promise rather than a thing in hand.
fn tint(block: BlockId, lead: bool) -> [f32; 4] {
    let colour = crate::ui::hotbar::icon_tint(block, [1.0, 1.0, 1.0, 1.0]);
    if lead {
        [colour[0] * 0.55, colour[1] * 0.55, colour[2] * 0.55, colour[3]]
    } else {
        colour
    }
}

/// The right-hand pane: one recipe, read out in full.
#[allow(clippy::too_many_arguments)] // a page, its pictures, a pack, the knowledge, a row, a place, a language
fn read_out(
    p: &mut Painter,
    layers: &FaceLayers,
    inventory: &Inventory,
    discovered: &Discovered,
    recipe: &Recipe,
    knowledge: Knowledge,
    pane: Rect,
    language: Language,
    detailed: bool,
) {
    let missing = match knowledge {
        Knowledge::Lead { missing } => Some(missing),
        _ => None,
    };
    let left = pane.x0 + 0.09;
    let room = pane.width() - 0.13;
    let mut top = pane.y1 - 0.06;

    // What it makes.
    let big = 0.12;
    item_picture(p, Rect::new(left, top - big, left + big, top), layers, recipe.output.0, tint(recipe.output.0, false));
    let title = format!("{} x{}", crate::ui::names::recipe(recipe.name, language), recipe.output.1);
    let (title, scale) = widgets::fit_line(&title, widgets::size::title(), room - big - 0.03);
    p.text(&title, left + big + 0.03, top - 0.03, scale, HEADING);
    if missing.is_some() {
        p.text(
            &widgets::fit(language.text(Msg::RecipeLead), widgets::size::note(), room - big - 0.03),
            left + big + 0.03,
            top - 0.085,
            widgets::size::note(),
            widgets::ink::faded(),
        );
    }
    top -= big + 0.04;
    p.quad(Rect::new(left, top + 0.015, pane.x1 - 0.04, top + 0.020), HEADING);

    let line = 0.072;
    let heading = |p: &mut Painter, text: Msg, top: &mut f32| {
        let (label, size) = widgets::fit_line(language.text(text), widgets::size::caption(), room);
        p.text(&label, left, *top, size, HEADING);
        *top -= 0.055;
    };

    // Everything standing between this pack and this row, worked out once:
    // the list below is coloured by it and the section further down names
    // what a list of ingredients cannot say.
    //
    // Asked of a player standing at every fire at once, because the book is
    // read with empty hands in a field: a book that opened with "you are
    // not at a kiln" for every metal row would be saying what the WHERE
    // line two inches below already says.
    let short: Vec<Shortfall> = if missing.is_some() {
        Vec::new()
    } else {
        primitive_shared::crafting::shortfall(inventory, recipe, EVERYWHERE)
            .into_iter()
            .filter(|s| !matches!(s, Shortfall::Station(_)))
            .collect()
    };

    heading(p, Msg::RecipeMadeFrom, &mut top);
    for &(block, need) in recipe.inputs {
        let icon = Rect::new(left, top - line + 0.012, left + line - 0.012, top);
        if Some(block_kind(block)) == missing {
            p.border(icon, 0.003, BAD);
            p.label_in(icon, "?", widgets::size::body(), BAD);
            let (text, size) = widgets::fit_line(language.text(Msg::RecipeNotFound), widgets::size::body(), room - line - 0.025);
            p.text(&text, icon.x1 + 0.025, top - 0.018, size, widgets::ink::faded());
        } else {
            item_picture(p, icon, layers, block, tint(block, false));
            // **A tool counts at any rung of its ladder.** Counted by the
            // id in the row, a player who had replaced their flint chisel
            // with a bronze one read "flint chisel 0/1" in red and was
            // being told to go back to the stone age. `shortfall` asks the
            // question the craft path asks (`tool_slot`), so the two agree.
            // Count accepted variants and substitutes even for a lead, where
            // the shortfall list is deliberately hidden.
            let have = count_for(inventory, recipe, block);
            let tally = format!("{have}/{need}");
            let tally_width = widgets::measure(&tally, widgets::size::body());
            let (name, scale) = widgets::fit_line(&crate::ui::names::block(block, language), widgets::size::body(), room - line - tally_width - 0.06);
            p.text(&name, icon.x1 + 0.025, top - 0.018, scale, widgets::ink::text());
            p.text(&tally, pane.x1 - 0.04 - tally_width, top - 0.018, widgets::size::body(), if have >= need { GOOD } else { BAD });
        }
        top -= line;
    }
    top -= 0.02;

    // Where it is made, while the pane has room for the heading and its
    // row -- which a pane grown to a phone's size (`Journal::set_growth`)
    // does not always, and wrote the row over its own floor.
    if top - 0.055 - line > pane.y0 {
        heading(p, Msg::RecipeWhere, &mut top);
        let station_block = match recipe.station {
            Station::Hands => None,
            Station::Heat => Some(BLOCK_CAMPFIRE),
            Station::Forge => Some(BLOCK_KILN),
            Station::Bloomery => Some(BLOCK_BLOOMERY),
            Station::Bench | Station::Mason | Station::Wheel | Station::Leather => recipe.station.workshop_block(),
        };
        let mut text_left = left;
        if let Some(block) = station_block {
            let icon = Rect::new(left, top - line + 0.012, left + line - 0.012, top);
            item_picture(p, icon, layers, block, tint(block, false));
            text_left = icon.x1 + 0.025;
        }
        p.text(&widgets::fit(language.text(station_msg(recipe.station)), widgets::size::body(), pane.x1 - 0.04 - text_left), text_left, top - 0.018, widgets::size::body(), widgets::ink::text());
        top -= line + 0.02;
    }

    // **How hot, said in the colour a smith reads.** "In a lit kiln" is
    // where to stand and not how far to push the fire, and a player whose
    // kiln is at a dark red and whose ore wants a white heat was being told
    // nothing at all -- they could see the row, see the kiln, load it and
    // watch nothing happen. The word is `hearth::Glow`'s, for the reason
    // the note above `Msg::GlowCold` gives: the font has no degree sign,
    // and a colour is what a fire actually shows you.
    if let Some(degrees) = primitive_shared::hearth::needs_degrees(recipe) {
        if recipe.station.is_hearth() && top - 0.05 > pane.y0 {
            let glow = primitive_shared::hearth::Glow::of(degrees);
            let text = format!(
                "{} {}",
                language.text(Msg::RecipeHeat),
                language.text(crate::ui::chest_screen::glow_msg(glow)),
            );
            p.text(&widgets::fit(&text, widgets::size::body(), room), left, top, widgets::size::body(), widgets::ink::faded());
            top -= 0.06;
        }
    }

    // **What a list of ingredients cannot say.** The counts are already
    // above, in red, where they belong; what has nowhere else to go is the
    // tool (which any rung of its ladder satisfies, so it has no count),
    // the hone with nothing blunt left to hone, and the pack with no room.
    // A row refused for want of a tool has no missing *ingredient* at all,
    // and used to reach the player as the single word "no".
    let rest: Vec<&Shortfall> = short.iter().filter(|s| !matches!(s, Shortfall::Ingredient { .. })).collect();
    if !rest.is_empty() && top - 0.105 > pane.y0 {
        heading(p, Msg::RecipeMissing, &mut top);
        for item in rest {
            if top - 0.05 < pane.y0 {
                break;
            }
            p.text(&widgets::fit(&shortfall_text(*item, language), widgets::size::body(), room), left, top, widgets::size::body(), BAD);
            top -= 0.05;
        }
        top -= 0.02;
    }

    // Room for the heading *and* its row: asked for the row alone, a
    // pane grown to a phone's size (`Journal::set_growth`) wrote the
    // heading and then the row under the pane's own floor.
    if !recipe.returns.is_empty() && top - 0.055 - line > pane.y0 {
        heading(p, Msg::RecipeKept, &mut top);
        let cell = room / recipe.returns.len() as f32;
        for (index, &(block, _)) in recipe.returns.iter().enumerate() {
            let x = left + index as f32 * cell;
            let icon = Rect::new(x, top - line + 0.012, x + line - 0.012, top);
            item_picture(p, icon, layers, block, tint(block, false));
            let name = crate::ui::names::block(block, language);
            let (name, scale) = widgets::fit_line(&name, widgets::size::body(), cell - line - 0.025);
            p.text(&name, icon.x1 + 0.02, top - 0.018, scale, widgets::ink::text());
        }
        top -= line + 0.02;
    }

    if recipe.failure > 0.0 && top - 0.05 > pane.y0 {
        // The odds in a word unless the numbers were asked for: "can go
        // wrong: down to luck" is what a knapper knows. See `ui::words`.
        let text = if detailed {
            format!("{} ({}%)", language.text(Msg::RecipeMayFail), (recipe.failure * 100.0).round() as u32)
        } else {
            format!("{}: {}", language.text(Msg::RecipeMayFail), language.text(crate::ui::words::chance(recipe.failure)))
        };
        p.text(&widgets::fit(&text, widgets::size::note(), room), left, top, widgets::size::note(), BAD);
        top -= 0.06;
    }

    // **The book read backwards.** A player holding their first flint is
    // not looking up a recipe called flint -- there is none -- and until
    // this line the only way to learn that flint is a knife, a spear and a
    // striker was to read four hundred rows looking for one. See
    // `crafting::uses`.
    //
    // Only rows this player would be shown anyway (`Knowledge::Hidden` is
    // skipped), for the reason the whole book exists: knowing what a thing
    // is for is knowledge, and printing the iron age on the first evening
    // turns the ladder into a shopping list.
    if top - 0.11 <= pane.y0 {
        return;
    }
    heading(p, Msg::RecipeUsedFor, &mut top);
    let mut named = 0;
    for (_, into) in primitive_shared::crafting::uses(recipe.output.0) {
        if top - 0.05 < pane.y0 {
            break;
        }
        if matches!(discovered.of(into), Knowledge::Hidden) {
            continue;
        }
        let icon = Rect::new(left, top - 0.05, left + 0.044, top - 0.006);
        item_picture(p, icon, layers, into.output.0, tint(into.output.0, false));
        p.text(
            &widgets::fit(&crate::ui::names::recipe(into.name, language), widgets::size::body(), room - 0.07),
            icon.x1 + 0.02,
            top,
            widgets::size::body(),
            widgets::ink::text(),
        );
        top -= 0.055;
        named += 1;
    }
    if named == 0 {
        p.text(&widgets::fit(language.text(Msg::RecipeUsedForNothing), widgets::size::body(), room), left, top, widgets::size::body(), widgets::ink::faded());
    }
}

/// A player standing at every hearth and every workshop at once.
///
/// What the book's "still missing" list is read against: the page is read
/// in a field, and telling somebody planning tomorrow that they are not
/// standing at a kiln is telling them what the WHERE line above already
/// says. See `read_out`.
const EVERYWHERE: Heat = Heat { fire: true, kiln: true, bloomery: true, workshops: 0b1111 };

#[cfg(test)]
#[path = "recipe_book_tests.rs"]
mod tests;
