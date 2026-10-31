//! The in-world heads-up display: health, stack counts, death screen.
//!
//! Everything here emits `HotbarVertex` and goes into the same UI buffer
//! as the hotbar and the menus, so it costs no extra pipeline and stacks
//! in the order it is appended.
//!
//! Coordinates are the UI space described in `ui`: y runs -1..1 and x is
//! divided by the aspect ratio in the shader, so widths are in units of
//! screen *height*.


use crate::ui::hotbar::{slot_centre, HotbarVertex, BOTTOM, SLOT};
use crate::logic::inventory::Inventory;
use crate::engine::texture::FontAtlas;
use crate::ui::widgets::{self, Painter, Piece, Rect, Theme};

// ---- no health bar ----
//
// **Health is not on the HUD.** "убери здоровье как полоску и оставь только
// манекен и общее состояние здоровья во вкладке тело". It was a notched
// gauge with its state written in a well at the end, the widest thing in
// this panel, and it said in a strip what the body page says better: *where*
// it hurts (the mannequin) and how the body is as a whole, in a word beside
// a heart (`inventory_screen::health_page`). Out in the world a player still
// sees it the moment it matters -- the screen's edges close in from two
// thirds of health down (`renderer::vignette`), and a cut that bleeds or a
// bone that is broken is still marked in this panel (`wound_marks`).
// Rejected: a heart and a word on the HUD in the bar's place, which is the
// same strip in a smaller hand.

/// How thick the line round a gauge is.
///
/// One number, because it used to be two -- `0.0035` on the health bar
/// and `0.002` on every strip under it -- and the strips were therefore
/// a hair wider than the gauge they hang beneath.
const BAR_EDGE_WIDTH: f32 = 0.0035;

// ---- the gauges' own panel ----
//
// **The meters are a block of their own now, beside the belt and not on
// it.** "Сделай HUD больше, а то предметы немного не влазят в рамку,
// полоски характеристик перенеси вправо и сделай для них отдельный блок
// интерфейса." They were a stack exactly as wide as the hotbar, hung over
// it -- which made the belt and six meters one tall tower in the middle of
// the bottom edge, and left the belt no room to grow: every hundredth the
// slots took was a hundredth the meters' columns of marks had to find
// above them. Three ways were weighed:
//
// * **Keep the stack, shrink it** -- the belt grows, the tower gets
//   taller and narrower over it, and still covers the middle of the view.
// * **Lay each meter out by hand at its new place** -- every function
//   below names `BAR_LEFT` and the bands, and a second set of numbers
//   beside the first is two layouts that can disagree.
// * **One panel, the stack inside it, moved as a whole** (chosen). The
//   meters are still authored against one floor and one left edge, so
//   every relation the tests hold them to -- no meter on another, marks
//   clear of each other, the degrees inside their gap -- holds inside the
//   panel unchanged; where the panel *is* is decided once
//   (`gauge_panel`), by the style sheet (`hud.gauges`) and by the glass.
//
// The panel sits to the right of the belt, its floor level with the
// belt's, on a desktop -- and in the top-left corner on a phone, because
// the bottom right of a phone is the thumbs' (`settings::TouchLayout`):
// at 1280x720 at the default interface size there are 160 pixels between
// the belt and JUMP, and the meters need twice that. See
// `the_gauge_panel_is_clear_of_every_thumb_button_on_both_phones`.

/// Air between the edge of the gauge panel and anything drawn in it.
const PANEL_PAD: f32 = 0.016;
/// Air between the belt's backdrop and the panel beside it.
const PANEL_GAP: f32 = 0.030;
/// The panel's left edge where it is authored: right of the belt.
const PANEL_LEFT: f32 = crate::ui::hotbar::RIGHT + PANEL_GAP;
/// ...and its floor: the belt's own, backdrop included, so the two
/// blocks stand on one line.
const PANEL_BOTTOM: f32 = crate::ui::hotbar::BOTTOM - crate::ui::hotbar::PAD;

/// Width of every gauge here.
///
/// It was the hotbar's, exactly, while the meters hung over the hotbar --
/// "put the strips over *all* the quick slots" -- and that tied the
/// meters' length to the belt's: a belt grown to hold its pictures made
/// every meter longer with it, for nothing. In a panel of their own they
/// are as long as a health gauge of ten segments and its figure need to
/// read at a glance, and no longer.
const BAR_WIDTH: f32 = 0.56;

/// ...and on a phone, half as long before growing, and grown more than
/// twice as much: the strips come out longer than they were and thicker
/// by more again. See [`PHONE_STRIP_DP`].
///
/// **The shape had to change, not only the size.** Grown whole until a
/// strip was a thickness a thumb's owner can read, the desktop's panel
/// came to half the width of a phone held sideways: its strips are forty
/// times as long as they are thick, which reads well across a monitor and
/// is a long thin line on a phone. Twenty times keeps "how much is left"
/// a length and makes the strip a band.
const PHONE_BAR_WIDTH: f32 = 0.28;

/// How long a meter is on this pointer's screen.
fn bar_width_for(touch: bool) -> f32 {
    if touch {
        PHONE_BAR_WIDTH
    } else {
        BAR_WIDTH
    }
}

/// How long a meter is where the game draws it.
fn bar_width() -> f32 {
    bar_width_for(widgets::touch_layout())
}

/// How thick a meter is on a phone, in dp: about 1.2 mm, against 4 dp
/// (0.7 mm) when the panel was grown by the interface size like the rest.
///
/// **Between two complaints from the owner, both looked at on his
/// phone.** First «полоски слишком маленькие и нужно вглядываться»: they
/// were 4 dp -- a hairline -- with marks of 9 dp beside them, because the
/// panel was grown by the setting, 1.5, from the size it was cut at on a
/// 1080-line monitor. Then, at 10 dp with 21 dp marks in a framed panel,
/// «виджет с полосками слишком массивный и большой»: six meters that
/// thick took a third of the glass's height. 7.5 dp makes a strip a band
/// and its mark (twice a strip's height, `ICON_SIZE`) 16 dp, a picture
/// rather than a speck, and on a phone the panel is drawn without its
/// slab (`build_into`), so what stands on the world is the meters and
/// their marks and no frame round empty room.
const PHONE_STRIP_DP: f32 = 7.5;

/// How big a belt square is on a phone, in dp: what a finger presses to
/// pick what is in hand, so never under `widgets::MIN_TARGET_DP`.
const PHONE_SLOT_DP: f32 = 46.0;

/// The growth that puts `dp` under a length authored at `authored`, on
/// the published glass, with the setting multiplied on top the way
/// `widgets::Layout::with_touch` multiplies it -- or `scale` itself,
/// where the glass has not said what a dp is or a mouse is the pointer.
fn phone_growth(scale: f32, touch: bool, authored: f32, dp: f32) -> f32 {
    match widgets::display_unit_dp() {
        Some(unit) if touch && unit > 0.0 => {
            dp / (authored * unit) * (scale / widgets::PHONE_DEFAULT_SIZE).max(1.0)
        }
        _ => scale,
    }
}

/// What the gauges' panel is grown by at interface size `scale`, before
/// it gives way to anything: on a phone, a strip [`PHONE_STRIP_DP`] thick.
pub fn gauge_scale(scale: f32, touch: bool) -> f32 {
    phone_growth(scale, touch, STAMINA_HEIGHT, PHONE_STRIP_DP)
}

/// What the belt is grown by at interface size `scale`, before it gives
/// way to anything: on a phone, a square [`PHONE_SLOT_DP`] across.
pub fn belt_scale(scale: f32, touch: bool) -> f32 {
    phone_growth(scale, touch, crate::ui::hotbar::SLOT, PHONE_SLOT_DP)
}

/// Left edge of every gauge: inside the panel, past the column of marks
/// that labels each meter (`band_mark`).
const BAR_LEFT: f32 = PANEL_LEFT + PANEL_PAD + ICON_SIZE + ICON_GAP;

/// The right edge of the panel: the meters, and room after them for the
/// two marks a wounded body carries (`wound_marks`).
const PANEL_RIGHT: f32 = BAR_LEFT + BAR_WIDTH + 2.0 * (ICON_GAP + ICON_SIZE) + PANEL_PAD;

// The gauges are hung over the hotbar, so they have to fit on it, and
// now they fit it exactly. All three are relations between constants,
// which makes the build the right place for them to fail rather than
// the test suite -- the same argument `hotbar` makes about its own two.
//
// They are about the panel now: the meters start past its column of
// marks and end inside it, the figures included -- the marks alone
// fitting says nothing about whether the number at the end hangs off it.
const _: () = assert!(BAR_LEFT - ICON_SIZE - ICON_GAP >= PANEL_LEFT + PANEL_PAD - 1e-6);
const _: () = assert!(BAR_LEFT + BAR_WIDTH + BAR_EDGE_WIDTH <= PANEL_RIGHT - PANEL_PAD + 1e-6);
/// The seam the strips below and the strips above meet at -- where the
/// health gauge stood until it left the HUD, and still the one line
/// everything else here is placed from.
///
/// **Derived rather than chosen, and that is the fix.** It used to be
/// `BOTTOM + SLOT + 0.052` -- a number picked by eye against the top of
/// the *slots*, which is not where the hotbar ends: its backdrop reaches
/// a further [`hotbar::PAD`] past them. With two strips hung under the
/// gauge the lower one landed four thousandths above the slots and ten
/// thousandths *inside* the backdrop, so the hunger bar was drawn on the
/// bar it was supposed to be sitting over. The guard test did not catch
/// it because it measured against the same wrong line.
///
/// So the gauge is now placed by what has to fit under it: the strips,
/// their gaps, and a clearance that reads as a gap rather than as two
/// things touching. Add a third strip below and this moves up on its
/// own.
const BAR_Y: f32 = HOTBAR_TOP
    + CLEARANCE
    + STAMINA_HEIGHT
    + (BANDS_BELOW as f32) * (STAMINA_HEIGHT + STAMINA_GAP)
    - STAMINA_HEIGHT;

/// Air between the lowest strip and the top of the hotbar.
const CLEARANCE: f32 = 0.012;

/// The rim round a strip: the dark of a cut groove. It was a pale sand
/// hairline, which on the stone panel drew each meter as a box outlined
/// in chalk -- the one edge in the interface lighter than what it framed.
const BAR_EDGE: [f32; 4] = [0.10, 0.085, 0.07, 0.95];
/// Air left: a pale cyan, near enough white to read as a bubble and far
/// enough from [`WATER_FILL`] that the two strips cannot be swapped.
///
/// It used to say "blue, because it is the one gauge that is about
/// water, and nothing else on this screen is that colour" -- which was
/// true of a HUD with three meters on it and stopped being true without
/// anybody editing the line. The thirst bar arrived in the same blue,
/// directly under it.
pub const BREATH_FILL: [f32; 4] = [0.60, 0.92, 0.98, 0.95];
// ---- stamina ----
//
// A plain strip under the health gauge rather than a second notched
// bar. Stamina is continuous and nobody needs to read an exact figure
// off it -- what matters is whether there is any left, and the eye gets
// that from a length. Making it look different from health is also the
// point: two identical gauges side by side get confused for each other.

pub(crate) const STAMINA_HEIGHT: f32 = 0.014;
/// Air between one strip and the next.
///
/// **Wider since the health gauge left**, and spent on the marks: a mark
/// cannot be taller than a strip and its gap (`ICON_SIZE`), and at a
/// hundredth the marks were held to twelve pixels on a 1080-line screen.
/// The gauge's band paid for this and the stack is no taller than it was.
const STAMINA_GAP: f32 = 0.018;

// ---- where the thin meters go ----
//
// **Every strip is now placed by one of these two functions, and that is
// a fix rather than a tidy-up.** Each meter used to spell out its own
// offset -- `BAR_Y - GAP - HEIGHT - GAP`, and the next one down added
// two more terms -- so adding a fourth strip below the health gauge put
// it *inside the hotbar*, which is exactly what happened when the water
// bar arrived. An arithmetic expression written out four times is four
// chances to be off by one strip, and nothing catches it but looking.
//
// Bands are numbered outward from the seam (`BAR_Y`), where the health
// gauge stood: band 0 is the first
// strip on that side, band 1 the next, and so on. The test below asserts
// that nothing lands on the hotbar and that no two strips overlap.

/// The strip `n` places *below* the seam, going down.
const fn band_below(n: usize) -> (f32, f32) {
    let top = BAR_Y - STAMINA_GAP - (n as f32) * (STAMINA_HEIGHT + STAMINA_GAP);
    (top - STAMINA_HEIGHT, top)
}

/// ...and `n` places *above* it, going up. The first starts at the seam
/// itself: a strip's gap above the top strip below, the same pitch as
/// every other pair, now that no gauge stands between them.
const fn band_above(n: usize) -> (f32, f32) {
    let bottom = BAR_Y + (n as f32) * (STAMINA_HEIGHT + STAMINA_GAP);
    (bottom, bottom + STAMINA_HEIGHT)
}

/// The floor of the stack, which nothing it draws may cross.
///
/// It was the top of the hotbar while the stack stood on the hotbar
/// (see [`hotbar::TOP`] for the story of the version written down twice).
/// It is the panel's floor now, inside its pad: [`CLEARANCE`] above this
/// is where the lowest strip begins, and that is `PANEL_PAD` above the
/// panel's edge.
const HOTBAR_TOP: f32 = PANEL_BOTTOM + PANEL_PAD - CLEARANCE;

/// How many strips hang under the seam.
///
/// Two: stamina and hunger. A third would push the whole assembly up by
/// itself now (see [`BAR_Y`]) rather than being quietly drawn on the
/// hotbar, which is what happened to the second one.
const BANDS_BELOW: usize = 2;

/// ...and how many sit above it.
///
/// Four: water, breath, the temperature scale and tiredness.
/// Named for the same reason `BANDS_BELOW` is -- the guard test
/// used to write `0..3` in its own body, so a band added above
/// would have been checked by a test that did not know it
/// existed. Tiredness is that band, and this line is where the
/// test was told.
const BANDS_ABOVE: usize = 4;

// ---- what each strip is
//
// **The complaint this answers, in the player's words: "что за полоска
// под температурой".** They were looking at the water bar. Of the six
// meters exactly one said what it was -- temperature, because degrees
// are written beside it -- and health half said so with a figure. Four
// coloured strips carried no letter, no mark, and no explanation
// anywhere in the game.
//
// **Why a pictogram and not a word.** A word beside every strip is four
// labels glued to the corner of the screen for the whole of a session,
// in a HUD whose entire design is that it keeps quiet and gets out of
// the way -- it fades out altogether when nothing is wrong (see
// `Attention`). A mark is a fifth of the width, has no language, and is
// the thing this genre already teaches: a heart is health and a drop is
// water before anybody explains it. The two that are not obvious -- the
// bolt and the thermometer -- are named on the pause screen, which is
// where a player who is confused already goes. See `GAUGE_LEGEND`.
//
// **Why five by five and not something prettier.** Because of the room
// there is, which is a fact rather than a taste: a thin strip is
// `STAMINA_HEIGHT` tall with `STAMINA_GAP` under it, so a mark beside
// one cannot be taller than their sum without touching the mark on the
// strip above. That is twelve pixels at 1080p, about two and a half per
// cell at five cells across -- coarser than the font's own glyphs at
// this size, and the most that fits.

/// How many cells across (and down) a mark is.
const ICON_GRID: usize = 5;

/// A mark beside a meter, as rows of cells read from the top.
///
/// Five bits per row, most significant leftmost -- so the picture in the
/// source is the picture on the screen, which is the only thing that
/// makes these readable as source at all.
///
/// Public because the pause screen draws the same six beside their
/// names. **One table rather than two pictures**: a legend drawn from
/// its own copy of the artwork is a legend that stops being true the
/// first time a mark is redrawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon(pub [u8; ICON_GRID]);

/// Health: a heart, which is what a heart has meant in this genre for
/// forty years.
pub const ICON_HEALTH: Icon = Icon([0b01010, 0b11111, 0b11111, 0b01110, 0b00100]);
/// Stamina: a bolt. Not obvious on its own, and named in the legend.
pub const ICON_STAMINA: Icon = Icon([0b00011, 0b00110, 0b01111, 0b00100, 0b01000]);
/// Hunger: a bowl with something in it.
///
/// **Wide at the top and narrow at the bottom, which is the whole
/// reason it is a bowl and not a haunch.** The first cut of this was a
/// joint of meat, and at five cells a joint is a blob with a stem --
/// which is also what a drop is, and what a thermometer is. Three of
/// the six marks were the same picture. A bowl is the drop turned
/// upside down, and two silhouettes that are inverses of each other
/// cannot be confused at any size.
pub const ICON_FOOD: Icon = Icon([0b00000, 0b10001, 0b11111, 0b11111, 0b01110]);
/// Thirst: a drop.
pub const ICON_WATER: Icon = Icon([0b00100, 0b00100, 0b01110, 0b11111, 0b01110]);
/// Hunger's and thirst's marks as the owner asked for them: a stomach
/// and a drop of water, sixteen by sixteen (`tools/textures/draw_vital_icons.py`).
///
/// **Pictures where the other five are cells**, because these two are
/// the meters a player watches every minute of a game and the ones whose
/// five-cell marks were the weakest: hunger had to be a bowl at five
/// cells (see `ICON_FOOD`), and a bowl is what you eat *from*, not what
/// is empty. A stomach is the thing itself, and it needs sixteen texels
/// to be one. The others stay cells -- a heart, a bolt, a moon read at
/// five -- and the thermometer is drawn on its own grid.
pub const PICTURE_FOOD: Option<Piece> = Some(Piece::Stomach);
pub const PICTURE_WATER: Option<Piece> = Some(Piece::Drop);
/// ...and health's, a heart drawn by the same tool, for the body page --
/// the one place health is shown now (`inventory_screen::health_page`).
pub const PICTURE_HEALTH: Option<Piece> = Some(Piece::Heart);
/// ...and the other four, drawn by the same tool so the six meters are
/// one set: "сделай текстуры для всех иконок что нету". The five-cell
/// stamps stay as what a picture falls back to (`draw_mark`).
pub const PICTURE_STAMINA: Option<Piece> = Some(Piece::Stamina);
pub const PICTURE_AIR: Option<Piece> = Some(Piece::Air);
pub const PICTURE_REST: Option<Piece> = Some(Piece::Rest);
pub const PICTURE_WARMTH: Option<Piece> = Some(Piece::Warmth);

/// Air: a bubble with a smaller one leaving it. **Hollow on purpose** --
/// a filled circle at this size is a dot, and a dot is not a bubble.
pub const ICON_AIR: Icon = Icon([0b01100, 0b10010, 0b10010, 0b01100, 0b00001]);
/// Rest: a crescent moon. **Not a bed** -- a bed at five pixels
/// across is a grey smudge, and the one thing every player already
/// reads as sleep is the moon.
pub const ICON_REST: Icon = Icon([0b01110, 0b11100, 0b11000, 0b11100, 0b01110]);
/// Temperature: a thermometer, tube and bulb.
pub const ICON_WARMTH: Icon = Icon([0b00100, 0b01010, 0b01010, 0b11111, 0b01110]);

/// One meter, everywhere it is drawn: its mark, its name and its hue.
///
/// **The hue joined this table after an audit that laid the screens side
/// by side.** It used to live only in the file that painted the strip,
/// and the price of that shows up in two places at once. On the HUD,
/// stamina, breath, water and rest had all drifted into the same blue
/// and food, the thirst warning and the warmth drift into the same
/// brown -- seven strips, four of them indistinguishable from their
/// neighbours, which is what turned the stack into a barcode rather
/// than an instrument. And the health page of the pack drew the same
/// seven gauges in a language of its own -- green above half, amber,
/// pink below a quarter -- so the blue strip on the HUD and the pink
/// bar on the page were the same thirst and nothing said so.
///
/// One table, read by the strip, by the page and by the pause screen's
/// key, is the only arrangement in which those three can *agree*. See
/// rule 3 in `widgets`.
#[derive(Debug, Clone, Copy)]
pub struct Gauge {
    pub icon: Icon,
    pub name: crate::ui::lang::Msg,
    /// What this meter looks like when there is plenty of it.
    ///
    /// The colour a player is meant to learn. A meter in trouble has a
    /// second colour -- see [`HUNGRY_FILL`] and [`PARCHED_FILL`] -- and
    /// every one of those is the same hue held back rather than a
    /// different one, so a low meter still reads as *that* meter.
    pub ink: [f32; 4],
    /// A picture drawn in place of `icon` wherever the skin is on: the
    /// stomach for hunger and the drop for thirst (`draw_mark`). The
    /// five-cell `icon` stays as what a painter with no pictures draws,
    /// which is every test, and as the drop the bleeding mark borrows.
    pub picture: Option<Piece>,
}

/// The six meters, **in the order they are stacked on screen**, top
/// first. Health is not one of them: it left the HUD for the body page.
///
/// The order is a fact about the layout -- `band_above(2)` down to
/// `band_below(1)` -- and it is written out here because the pause
/// screen prints this list and a player reading it has to be able to
/// lay it against what they can see. A legend in a different order from
/// the thing it explains is worse than no legend at all.
pub const GAUGE_LEGEND: &[Gauge] = &[
    Gauge { icon: ICON_WARMTH, name: crate::ui::lang::Msg::GaugeWarmth, ink: WARMING_FILL, picture: PICTURE_WARMTH },
    Gauge { icon: ICON_REST, name: crate::ui::lang::Msg::GaugeRest, ink: RESTED_FILL, picture: PICTURE_REST },
    Gauge { icon: ICON_AIR, name: crate::ui::lang::Msg::GaugeAir, ink: BREATH_FILL, picture: PICTURE_AIR },
    Gauge { icon: ICON_WATER, name: crate::ui::lang::Msg::GaugeWater, ink: WATER_FILL, picture: PICTURE_WATER },
    Gauge { icon: ICON_STAMINA, name: crate::ui::lang::Msg::GaugeStamina, ink: STAMINA_FILL, picture: PICTURE_STAMINA },
    Gauge { icon: ICON_FOOD, name: crate::ui::lang::Msg::GaugeFood, ink: FED_FILL, picture: PICTURE_FOOD },
];

/// How tall -- and wide -- a mark beside a meter is drawn.
///
/// **Sixteen pixels on a 1080-line screen, which is one pixel a texel** for
/// the pictures (`PICTURE_FOOD`, `PICTURE_WATER`): "поработай над размером
/// иконок". It was 0.022, twelve pixels for sixteen texels, so the stomach's
/// fold and the drop's glint were averaged into their neighbours and the
/// five-cell marks were two and a half pixels a cell -- coarser than the
/// font beside them. One size for every mark in the column, on a desktop and
/// on a phone alike (the panel grows as a whole, `GaugesDrawn::growth`).
///
/// Still less than the pitch of the strips, `STAMINA_HEIGHT + STAMINA_GAP`,
/// so the mark on one strip does not touch the mark on the next.
pub(crate) const ICON_SIZE: f32 = 16.0 / 540.0;

/// Air between a mark and the meter it belongs to.
const ICON_GAP: f32 = 0.009;

// The two things that can go wrong with a column of marks, asserted
// where the numbers are rather than in a test: they can touch each
// other, and the lowest can reach the hotbar.
const _: () = assert!(ICON_SIZE < STAMINA_HEIGHT + STAMINA_GAP);
const _: () = assert!(CLEARANCE + STAMINA_HEIGHT / 2.0 - ICON_SIZE / 2.0 > 0.0);

/// The pale half of a mark, and the dark half under it.
///
/// **A drop shadow rather than one colour**, on exactly the terms
/// `stack_counts` uses for the numbers on the hotbar: a mark sits over
/// the world -- there is no track behind it the way there is behind a
/// strip -- and one stroke has one brightness while the world has all of
/// them. A pale stroke disappears into snow and a dark one into a cave;
/// the pair cannot both.
const ICON_INK: [f32; 4] = [0.90, 0.90, 0.88, 0.95];
const ICON_SHADOW: [f32; 4] = [0.02, 0.02, 0.03, 0.85];

/// Draws one mark, centred on a point.
///
/// Public because the pause screen's legend draws the same marks. A run
/// of set cells in a row becomes one quad rather than one per cell,
/// which is most of the difference between a mark costing five quads and
/// twenty-five.
pub fn draw_icon(painter: &mut Painter, icon: Icon, centre: (f32, f32), size: f32) {
    draw_icon_inked(painter, icon, centre, size, ICON_INK);
}

/// A meter's mark: its picture where it has one and the painter has the
/// skin, and its five cells in `ink` otherwise.
///
/// The picture is drawn in its own colours, without the cells' shadow:
/// it carries its own dark outline, which is what the shadow is for.
pub fn draw_mark(painter: &mut Painter, icon: Icon, picture: Option<Piece>, centre: (f32, f32), size: f32, ink: [f32; 4]) {
    if let Some(piece) = picture {
        let rect = Rect::new(centre.0 - size / 2.0, centre.1 - size / 2.0, centre.0 + size / 2.0, centre.1 + size / 2.0);
        if painter.mark(rect, piece) {
            return;
        }
    }
    draw_icon_inked(painter, icon, centre, size, ink);
}

/// ...in a colour of its own, over the same shadow. For the two marks that
/// are *about* colour -- a drop of blood is red, and a drop of water drawn
/// in the same pale ink as it would say "thirsty".
pub fn draw_icon_inked(painter: &mut Painter, icon: Icon, centre: (f32, f32), size: f32, ink: [f32; 4]) {
    let cell = size / ICON_GRID as f32;
    let left = centre.0 - size / 2.0;
    let top = centre.1 + size / 2.0;
    // The whole shadow first and the whole mark over it, rather than
    // both per row: interleaved, the dark half of one row is drawn on
    // top of the pale half of the row above it.
    // Half a cell, not a whole one. A whole cell at the size a mark is
    // actually drawn -- twelve pixels for five cells -- offsets the
    // shadow by two and a half of them, and what the eye reads is not a
    // shadow but a second, blurred copy of the mark.
    let shadow = cell * 0.5;
    for (ink, offset) in [(ICON_SHADOW, shadow), (ink, 0.0)] {
        for (row, bits) in icon.0.iter().enumerate() {
            let y1 = top - cell * row as f32 - offset;
            let y0 = y1 - cell;
            let mut column = 0;
            while column < ICON_GRID {
                if bits & (1 << (ICON_GRID - 1 - column)) == 0 {
                    column += 1;
                    continue;
                }
                let start = column;
                while column < ICON_GRID && bits & (1 << (ICON_GRID - 1 - column)) != 0 {
                    column += 1;
                }
                painter.quad(
                    Rect::new(
                        left + cell * start as f32 + offset,
                        y0,
                        left + cell * column as f32 + offset,
                        y1,
                    ),
                    ink,
                );
            }
        }
    }
}

/// ...and where a meter's own mark goes: left of the stack, centred on
/// the strip.
///
/// **Drawn by the function that draws the meter**, which is the rule
/// this whole file is built on and matters most here: breath and
/// temperature come and go, and a mark for a strip that is not on screen
/// would be a picture of nothing, pointing at nothing.
/// `ink` is **what the meter is drawing right now**, not a colour of its
/// own. A mark is twelve pixels at 1080p and its five-by-five picture is
/// two and a half pixels a cell -- coarser than the font, and coarser
/// than the eye can resolve at a glance. What a glance *can* resolve at
/// that size is a hue, so the mark is drawn in the strip's own: a violet
/// crescent beside a violet strip is one thing seen twice, and the
/// column of marks stops being a column of identical grey smudges.
///
/// It costs nothing -- the dark half underneath is what makes a mark
/// legible over snow or a cave, and it is unchanged -- and it is the
/// same move the pause screen's key makes, for the same reason.
///
/// **Its picture where the meter has one**, which is every meter beside a
/// strip now (`PICTURE_FOOD` and the rest), in the meter's own colours
/// rather than the strip's: a stomach is pink and a bolt is amber whatever
/// the strip is saying, and the strip beside it is where "running low" is
/// said.
fn band_mark(painter: &mut Painter, track: Rect, icon: Icon, picture: Option<Piece>, ink: [f32; 4]) {
    draw_mark(painter, icon, picture, (BAR_LEFT - ICON_GAP - ICON_SIZE / 2.0, track.centre_y()), ICON_SIZE, ink);
}

/// A drop of blood, while a cut is bleeding. The water's drop, in red --
/// see `draw_icon_inked` for why one shape can say both.
const ICON_BLEEDING: Icon = ICON_WATER;
const BLEEDING_INK: [f32; 4] = [0.90, 0.14, 0.12, 0.98];
/// A bone, while one is broken: two knuckles and a shaft, on the diagonal.
const ICON_BROKEN: Icon = Icon([0b11000, 0b11100, 0b01110, 0b00111, 0b00011]);

/// What is wrong with the body that is still costing something, as marks
/// to the right of the strips, at the seam where the health bar stood.
///
/// **Two marks, and only while they are true.** The mannequin in the pack
/// is where a player reads their wounds; out in the world the question is
/// only "is something happening to me that I have to stop" -- a cut that
/// bleeds, a bone that slows the walk or the swing. A bruise, a light burn
/// and a dressed cut are none of those, and a HUD that marked every one of
/// them would be a HUD a player learns to ignore before the mark that
/// matters arrives.
///
/// To the *right* of the strips because their left is the column of meter marks,
/// and a mark for a state drawn in the column of marks for meters would be
/// read as the label of a meter that is not there.
pub fn wound_marks(painter: &mut Painter, injuries: &primitive_shared::injury::Injuries) {
    let y = BAR_Y - STAMINA_GAP / 2.0;
    let mut x = BAR_LEFT + bar_width() + ICON_GAP + ICON_SIZE / 2.0;
    if injuries.is_bleeding() {
        draw_icon_inked(painter, ICON_BLEEDING, (x, y), ICON_SIZE, BLEEDING_INK);
        x += ICON_SIZE + ICON_GAP;
    }
    if injuries.leg_broken() || injuries.arm_broken() {
        draw_icon(painter, ICON_BROKEN, (x, y), ICON_SIZE);
    }
}

/// How far above -- and below -- the temperature's strip its thermometer
/// reaches: the bulb, which is a meter's mark wide and so a mark tall,
/// against a strip that is thinner than a mark.
///
/// It was the well the degrees were written in, which stood proud by
/// more; the thermometer has no figure (see `temperature_gauge`).
const THERMOMETER_PROUD: f32 = (ICON_SIZE - STAMINA_HEIGHT) / 2.0;

// The bulb is a mark, so it clears its neighbours exactly as the marks
// do (`ICON_SIZE < STAMINA_HEIGHT + STAMINA_GAP`, asserted with them) --
// and the tube is inside its strip.
const _: () = assert!(THERMOMETER_PROUD > 0.0 && THERMOMETER_PROUD < STAMINA_GAP);

/// The top of everything the meters draw.
///
/// The highest strip plus the figure standing proud of it. Anything
/// that has to stay clear of the gauges measures from here rather than
/// from a number somebody once looked at, which is what
/// [`NOTICE_Y`] used to do.
const STACK_TOP: f32 = band_above(BANDS_ABOVE - 1).1 + THERMOMETER_PROUD;

/// The gauge panel as it is authored: right of the belt, round the
/// whole stack. Everything in it is drawn here and moved as one.
pub const GAUGE_PANEL: Rect = Rect { x0: PANEL_LEFT, y0: PANEL_BOTTOM, x1: PANEL_RIGHT, y1: STACK_TOP + PANEL_PAD };

/// How far in from the corner of the glass the panel stands on a phone.
const PHONE_CORNER: f32 = 0.04;
/// ...and from the right edge on a desktop, level with the belt's floor.
const DESKTOP_CORNER: f32 = 0.04;

/// Where the gauge panel is on this screen, in the interface's own space
/// before INTERFACE SIZE, and the point INTERFACE SIZE grows it about.
/// `None` for the rectangle when the style sheet hides it.
///
/// **On a desktop, in the bottom-right corner**, on the belt's floor and
/// grown about that corner. It was authored beside the belt, and the owner
/// asked for it further right ("на пк перенеси правее"): beside the belt it
/// read as a second belt, and a wide window left it hanging in the middle
/// of the glass with half a screen of nothing to its right. In the corner
/// it stays there at every width and every INTERFACE SIZE. **On a phone,
/// in the top-left corner**, grown about that corner:
/// the bottom right is the thumbs' (see the note at `PANEL_PAD`), the
/// bottom left the stick's, the top right the wheel and the map, and the
/// top middle the sail and the compass.
///
/// Then the style sheet's `hud.gauges`, through `style::place`, which is
/// what the interface editor drags: one answer for where it is drawn and
/// where it is outlined.
pub fn gauge_panel(aspect: f32, touch: bool) -> (Option<Rect>, (f32, f32)) {
    let (base, anchor) = if touch {
        // Narrower by what a phone's meter is shorter (`PHONE_BAR_WIDTH`).
        let (w, h) = (GAUGE_PANEL.width() - (BAR_WIDTH - PHONE_BAR_WIDTH), GAUGE_PANEL.height());
        let (x0, y1) = (-aspect + PHONE_CORNER, 1.0 - PHONE_CORNER);
        (Rect::new(x0, y1 - h, x0 + w, y1), (-aspect, 1.0))
    } else {
        let (w, h) = (GAUGE_PANEL.width(), GAUGE_PANEL.height());
        let x1 = aspect - DESKTOP_CORNER;
        (Rect::new(x1 - w, GAUGE_PANEL.y0, x1, GAUGE_PANEL.y0 + h), (aspect, -1.0))
    };
    crate::ui::style::set_scope("hud");
    let at = crate::ui::style::place("gauges", base);
    crate::ui::style::set_scope("");
    (at, anchor)
}

/// Where the panel's pixels are on a screen of `width` x `height` at
/// interface size `scale`: [`gauge_panel`], grown the way the frame grows
/// it. In pixels, y down, as `platform::touch::Layout` places the thumbs.
#[cfg(test)]
pub fn gauge_panel_pixels(width: u32, height: u32, scale: f32, touch: bool) -> Option<Rect> {
    let aspect = width as f32 / height as f32;
    let (at, (ax, ay)) = gauge_panel(aspect, touch);
    let at = at?;
    let grow = |x: f32, y: f32| (ax + (x - ax) * scale, ay + (y - ay) * scale);
    let (x0, y0) = grow(at.x0, at.y0);
    let (x1, y1) = grow(at.x1, at.y1);
    let px = |x: f32| (x + aspect) / (2.0 * aspect) * width as f32;
    let py = |y: f32| (1.0 - y) / 2.0 * height as f32;
    Some(Rect::new(px(x0), py(y1), px(x1), py(y0)))
}
const STAMINA_TRACK: [f32; 4] = [0.05, 0.05, 0.06, 0.85];

// ---- one hue per meter ----
//
// **The state this replaced, which is the whole reason the rule
// exists.** Every colour below was chosen beside the one or two strips
// that happened to be on screen when it was written, and each of those
// choices was defensible on its own. Laid out together they were not:
// stamina `[0.40, 0.72, 0.92]`, breath `[0.45, 0.72, 0.95]`, water
// `[0.38, 0.66, 0.86]` and rest `[0.62, 0.70, 0.90]` were four blues no
// eye can tell apart at twelve pixels tall, and food `[0.80, 0.62,
// 0.28]`, the thirst warning `[0.74, 0.56, 0.28]` and the warmth drift
// `[0.68, 0.46, 0.22]` were three browns. The comment on the food bar
// still claimed "three bars in three unrelated colours"; it was true
// when there were three bars.
//
// The result was a stack of seven hairlines that read as a barcode:
// the shape said nothing (they are all the same strip), the position
// said nothing (they are all the same width, stacked), so the colour
// was carrying the whole of the identification and four of the seven
// had given it away.
//
// So the hues are now chosen *against each other* and checked:
// `no_two_meters_are_drawn_in_colours_a_player_could_confuse`. Health
// is exempt from that check and only health, because it is the one
// instrument here with a shape of its own -- notches and a figure in a
// well -- so it cannot be mistaken for a plain strip whatever colour
// its ramp is passing through.
//
// A meter in trouble keeps its hue and loses its brightness, rather
// than borrowing somebody else's: see `HUNGRY_FILL` and
// `PARCHED_FILL`. A low meter that changed hue would be a meter that
// stopped being identifiable exactly when it started mattering.

/// Stamina: a bright lime. It was a blue and is the one meter with no
/// natural colour of its own -- blood is red, water is blue, food is
/// ochre, night is violet -- so it takes the gap the others leave.
pub const STAMINA_FILL: [f32; 4] = [0.86, 0.90, 0.34, 1.0];
/// Spent, and locked out until enough comes back. Red, because the
/// sprint key not working needs a visible reason.
///
/// The one place a meter *does* leave its hue, and it is a different
/// thing being said: the others darken to mean "running low", this one
/// turns to mean "a key you just pressed did nothing".
const STAMINA_SPENT: [f32; 4] = [0.85, 0.35, 0.25, 1.0];
/// A fed player: a warm ochre.
pub const FED_FILL: [f32; 4] = [0.86, 0.60, 0.22, 1.0];
/// ...and a hungry one, past the line where wounds stop closing. Dulled
/// rather than reddened: red is what damage means everywhere else on
/// this HUD, and hunger is not damage until it is.
const HUNGRY_FILL: [f32; 4] = [0.62, 0.44, 0.18, 1.0];

/// The water bar: the blue, and the only one. Breath is a much paler
/// cyan and rest has gone violet, so the drop owns this hue.
pub const WATER_FILL: [f32; 4] = [0.38, 0.66, 0.86, 1.0];
/// Rested, and worn out. The pair is one hue turning: a night's
/// sleep is pale violet, and what is left of it when there has
/// been none is the same violet gone dim -- the direction reads
/// without the legend. Rested was a pale *blue*, a hairline away from
/// the water bar four strips below it, and weary was so grey that a
/// tired player's strip sat nearer the water's blue than its own
/// violet: `no_two_meters_are_drawn_in_colours_a_player_could_confuse`
/// measures exactly that and used to fail on it.
pub const RESTED_FILL: [f32; 4] = [0.72, 0.54, 0.94, 1.0];
pub const WEARY_FILL: [f32; 4] = [0.60, 0.42, 0.82, 1.0];
/// Thirst running out: the water's own blue, drained. It was an ochre,
/// which is to say it was the food bar -- so the one moment the thirst
/// meter had something urgent to say, it said it in the colour of the
/// meter below it.
const PARCHED_FILL: [f32; 4] = [0.26, 0.42, 0.60, 1.0];

/// The temperature gauge, at its four notable states.
///
/// Two ends of one axis rather than four unrelated colours: cold is
/// blue and colder is whiter-blue, hot is orange and hotter is nearer
/// red. A player should be able to read the *direction* without reading
/// the bar.
const COLD_FILL: [f32; 4] = [0.44, 0.66, 0.92, 1.0];
const FREEZING_FILL: [f32; 4] = [0.76, 0.88, 1.0, 1.0];
const HOT_FILL: [f32; 4] = [0.92, 0.60, 0.24, 1.0];
const SCORCHING_FILL: [f32; 4] = [0.96, 0.32, 0.18, 1.0];
/// Drifting out of the comfortable band, either way: the same two hues
/// held back, because this is the warning and the four above it are the
/// thing being warned about. A drift that looked as loud as freezing
/// would teach a player to ignore both.
const COOLING_FILL: [f32; 4] = [0.34, 0.48, 0.66, 1.0];
const WARMING_FILL: [f32; 4] = [0.68, 0.46, 0.22, 1.0];

/// The mercury of a body inside the comfortable band: silver, which is
/// what mercury is. Only the pack's body page ever shows it -- the strip
/// over the hotbar is not drawn while a player is comfortable -- and there
/// it sits between the blues and the oranges as the colour of "neither".
const COMFORT_FILL: [f32; 4] = [0.80, 0.82, 0.80, 1.0];

/// The thermometer's glass: the rim of the bulb and the tube, and the
/// two notches either side of the comfortable band.
///
/// Pale and cool, so the glass reads as glass against the gauge panel's
/// dark leather and the mercury inside it is the only warm or cold thing
/// in the picture.
const GLASS: [f32; 4] = [0.74, 0.78, 0.82, 1.0];
/// The glint on the bulb, one cell up and to the left of its middle.
const GLINT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// The tube where the mercury has not reached: the strips' own track.
const TUBE_EMPTY: [f32; 4] = STAMINA_TRACK;

const COUNT_SCALE: f32 = 0.62;
const COUNT_TEXT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const COUNT_SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.85];

/// Health's colour wherever health is still drawn: the heart's fallback
/// ink on the body page when there is no picture, and the green the old
/// gauge drew a whole body in.
pub const HEALTH_FILL: [f32; 4] = [0.30, 0.78, 0.32, 1.0];

/// A meter's fill, lit: a shade brighter along its top and a shade darker
/// along its foot, in the one quad a flat fill cost.
///
/// **The strips were the last flat paint on the screen**: a slab of colour
/// in a pale hairline, over a panel of carved stone and beside a belt of
/// cells cut into it. Lit from above like every picture in the game, a
/// fill reads as a bead of something lying in its groove; flat, it read
/// as a bar chart pasted on the stone. The middle is the meter's own
/// colour, so every contrast measured against it still holds.
fn lit_fill(painter: &mut Painter, rect: Rect, colour: [f32; 4]) {
    let by = |k: f32| [(colour[0] * k).min(1.0), (colour[1] * k).min(1.0), (colour[2] * k).min(1.0), colour[3]];
    painter.vgradient(rect, by(1.18), by(0.82));
}

/// Draws the stamina strip, the top one of the two under the seam.
pub fn stamina_bar(painter: &mut Painter, fraction: f32, exhausted: bool) {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fill = if exhausted { STAMINA_SPENT } else { STAMINA_FILL };
    let (y0, y1) = band_below(0);
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + bar_width(), y1);
    painter.track(track, STAMINA_TRACK);

    if fraction > 0.0 {
        lit_fill(
            painter,
            Rect::new(
                track.x0,
                track.y0,
                track.x0 + bar_width() * fraction,
                track.y1,
            ),
            fill,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_mark(painter, track, ICON_STAMINA, PICTURE_STAMINA, fill);
}

/// Draws the breath meter, above the seam.
///
/// **Only while it is running out.** A meter that is always on screen
/// and always full is a meter nobody reads, and this one is full for
/// almost the whole game: the interesting thing about air is the moment
/// it starts to go. It appears when the first second is gone and
/// disappears the moment the player surfaces, which is also exactly
/// when they stop needing it.
pub fn breath_bar(painter: &mut Painter, fraction: f32) {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if fraction >= 1.0 {
        return;
    }
    let (y0, y1) = band_above(1);
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + bar_width(), y1);
    painter.track(track, STAMINA_TRACK);
    if fraction > 0.0 {
        lit_fill(
            painter,
            Rect::new(track.x0, track.y0, track.x0 + bar_width() * fraction, track.y1),
            BREATH_FILL,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_mark(painter, track, ICON_AIR, PICTURE_AIR, BREATH_FILL);
}

/// Draws the hunger bar, directly under the stamina strip.
///
/// **Always on screen, unlike the breath meter**, and the difference is
/// the reason each one is where it is. Air is full for almost the whole
/// game and the interesting thing about it is the moment it starts to
/// go, so its meter appears then and vanishes again. Hunger is a slope
/// a player is always somewhere on, and the decision it drives -- is it
/// worth going back for the meat -- is one they make while it is still
/// half full. A bar you have to open a screen to see is a bar nobody
/// plans around.
///
/// Below the stamina strip rather than above the health gauge, so the
/// three read downwards in the order they matter: what is killing you,
/// what you can spend right now, and what you will need this evening.
pub fn nourishment_bar(painter: &mut Painter, fraction: f32) {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fill = if fraction < primitive_shared::food::REGEN_THRESHOLD {
        HUNGRY_FILL
    } else {
        FED_FILL
    };
    let (y0, y1) = band_below(1);
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + bar_width(), y1);
    painter.track(track, STAMINA_TRACK);

    if fraction > 0.0 {
        lit_fill(
            painter,
            Rect::new(track.x0, track.y0, track.x0 + bar_width() * fraction, track.y1),
            // Two colours rather than a gradient, and the line between
            // them is exactly where wounds stop closing (see
            // `food::REGEN_THRESHOLD`). That is the one thing about
            // hunger a player has to be able to see coming, so the bar
            // *changes colour* at it rather than merely getting shorter.
            fill,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_mark(painter, track, ICON_FOOD, PICTURE_FOOD, fill);
}

/// Writes the stack size into each occupied hotbar slot.
///
/// Only the count: the icon and the frame come from `hotbar`, which
/// reads the same inventory. An empty slot gets nothing at all -- its
/// frame is already drawn and is the whole of what "empty" looks like.
pub fn stack_counts(painter: &mut Painter, inventory: &Inventory) {
    let count = crate::ui::hotbar::MAX_SLOTS;
    for index in 0..count {
        let Some(stack) = inventory.slots().get(index).copied().flatten() else {
            continue;
        };
        // **A jug prints what is in it, not the one jug that it is.**
        // A jug stacks to one (see `types::stack_limit`), so its own
        // count is a "1" that says nothing, and the number a player
        // wants off the bar is how much grain is left. This is the
        // whole of the jug's appearance on the bar -- the corner mark
        // the inventory screen draws needs room the bar has not got.
        let held = match primitive_shared::seal::goods_inside(&stack) {
            Some((_, units)) => units,
            None => stack.count,
        };
        if held == 0 {
            continue;
        }
        let label = held.to_string();
        // **Inside the floor the slot's picture leaves**, which is not
        // where this used to put it: a fixed six thousandths in from the
        // slot's own right edge, chosen when a belt slot was a flat
        // gradient with no lip at all. A cell is a picture now and its
        // lip is four of that picture's thirty-two texels, so `41` on
        // the belt was drawn with its last digit standing on the raised
        // edge of the square -- the same fault the pack's counts had,
        // and the one a player photographed on a phone. See
        // `widgets::cell_inner` and
        // `a_stack_count_on_the_belt_stands_in_the_floor_of_its_slot`.
        let inner = widgets::cell_inner(belt_slot(index, count));
        // A one-pixel drop shadow, because the count sits on top of a
        // block texture that may be any colour -- and it is drawn down
        // and to the right, so it is the copy that reaches the lip
        // first and the pad has to hold *it*.
        let shadow = widgets::PIXEL * COUNT_SCALE;
        let pad = shadow * 2.0;
        let left = (inner.x1 - pad - widgets::ink_width(&label, COUNT_SCALE)).max(inner.x0);
        let top = (inner.y0 + pad + widgets::cell_height(COUNT_SCALE)).min(inner.y1);
        painter.text(&label, left + shadow, top - shadow, COUNT_SCALE, COUNT_SHADOW);
        painter.text(&label, left, top, COUNT_SCALE, COUNT_TEXT);
    }
}

/// Where one square of the belt is drawn.
///
/// **The same rectangle `hotbar::build_into` draws the slot on**, and it
/// is here because this module writes the number into it: two places
/// spelling out "centre, minus half a slot" are two places that can stop
/// agreeing, and when they do the count is in the next square along.
fn belt_slot(index: usize, count: usize) -> Rect {
    let centre = slot_centre(index, count);
    Rect::new(centre - SLOT / 2.0, BOTTOM, centre + SLOT / 2.0, BOTTOM + SLOT)
}

/// Everything the HUD draws, in one call.
///
/// The death screen used to be part of this and is now
/// [`crate::ui::death`]: it is a screen with buttons and a state of its
/// own rather than one more thing drawn over the bars, and the moment it
/// needed a cursor it stopped belonging to the heads-up display.
///
/// What the world is doing to the player, as the server last said.
///
/// One struct rather than three more arguments, because the three
/// numbers arrive in one message and are drawn as one group -- and
/// because `build_into` already takes nine parameters and the tenth
/// would have been the one somebody passed in the wrong order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyGauges {
    /// Skin temperature, in the degrees `body` measures in.
    pub temperature_c: f32,
    /// What that reads as. Derived on the server so the thresholds
    /// cannot drift between the two sides.
    pub comfort: primitive_shared::body::Comfort,
    /// Water left, 0..1.
    pub hydration: f32,
    /// How tired, 0 (fresh) .. 1 (finished).
    ///
    /// Here rather than beside health because it arrives in the same
    /// message as the other two and is drawn with them -- see
    /// `ServerMessage::Body`.
    pub fatigue: f32,
    /// Every wound on the body, as the server last said.
    ///
    /// It was one flag, "a leg is broken", and the note on it said a mark
    /// beside the rest strip would carry it -- a mark nothing ever drew.
    /// The set lives here because it arrives beside the gauges and is read
    /// by everything they are: the HUD's marks beside the health bar
    /// (`wound_marks`), the pace the client predicts, and the mannequin in
    /// the pack.
    pub injuries: primitive_shared::injury::Injuries,
    /// How wet, 0 (dry) .. 1 (soaked).
    ///
    /// **Drawn nowhere on the HUD, and here anyway.** These last four
    /// are read by the pack screen's health page
    /// (`inventory_screen::health_page`), which is a page the player
    /// opens rather than a gauge that is always on screen -- so they
    /// ride the struct that already carries everything
    /// `ServerMessage::Body` says, instead of a second struct that would
    /// arrive in the same message and be threaded through the same
    /// call.
    pub wetness: f32,
    /// How filthy, 0 (clean) .. 1 (caked).
    pub grime: f32,
    /// How fast stamina comes back, as a multiplier -- which is what the
    /// hidden comfort is *worth*. See the health page for why the page
    /// shows this and not comfort itself.
    pub recovery: f32,
    /// How many food groups the recent diet has in it, 0..4.
    pub diet_groups: u8,
    /// The place the body is in, as the server last said
    /// (`ServerMessage::Shelter`): read by the health page to say *why*
    /// the warmth is going where it is.
    pub shelter: primitive_shared::shelter::Reading,
    /// The smoke at the eyes, 0..1 (`ServerMessage::Smoke`), kept here as
    /// well as in the fog so the same page can say what it is doing to
    /// the room.
    pub smoke: f32,
    /// On the ground, and the clock, as the server last said
    /// (`ServerMessage::Downed`) and counted down since by the frame.
    ///
    /// Here for the reason the wounds are: it arrives about the body and is
    /// read by everything the body is -- the pace the client predicts, the
    /// eye's height, what the hands may do, and the red at the edges of the
    /// screen (`ui::downed`).
    pub downed: Option<primitive_shared::downed::Down>,
    /// ...and the red and the vignette as they are on the screen, eased
    /// toward what the body says and held through a death (`ui::downed::Red`).
    pub red: crate::ui::downed::Red,
}

impl Default for BodyGauges {
    fn default() -> Self {
        Self {
            temperature_c: primitive_shared::body::NEUTRAL_C,
            comfort: primitive_shared::body::Comfort::Comfortable,
            hydration: 1.0,
            fatigue: 0.0,
            injuries: primitive_shared::injury::Injuries::default(),
            wetness: 0.0,
            grime: 0.0,
            recovery: 1.0,
            diet_groups: 0,
            shelter: primitive_shared::shelter::Reading {
                air_c: primitive_shared::body::NEUTRAL_C,
                ..Default::default()
            },
            smoke: 0.0,
            downed: None,
            red: crate::ui::downed::Red::default(),
        }
    }
}

/// What to tell a player whose warmth has just crossed into another band,
/// if anything. The heat's half only.
///
/// **Only on a crossing, and only on the crossings that ask something of
/// the player.** The gauge already shows where the body is; a line of text
/// is for the moment something changed. Getting hot asks for shade or
/// water, heatstroke asks for it *now*, and cooling off tells a player the
/// shade worked -- which is worth saying once, because the gauge that says
/// it drifts over half a minute and the player is deciding whether to
/// leave the tree. Scorching easing to Warm says nothing: it is still hot,
/// and "too hot" said a second time on the way *down* reads as the heat
/// getting worse.
///
/// Cold has no lines here. Not an oversight: the night already has its
/// own warnings in the order the cold arrives (the gauge, the shiver in
/// the hunger, the first point of damage), and a cold that talked would
/// talk every single evening.
pub fn heat_notice(
    was: primitive_shared::body::Comfort,
    now: primitive_shared::body::Comfort,
) -> Option<crate::ui::lang::Msg> {
    use crate::ui::lang::Msg;
    use primitive_shared::body::Comfort::{Scorching, Warm};
    match (was, now) {
        (Scorching, Scorching) | (Scorching, Warm) | (Warm, Warm) => None,
        (_, Scorching) => Some(Msg::HeatStroke),
        (_, Warm) => Some(Msg::HeatRising),
        (Warm | Scorching, _) => Some(Msg::HeatEased),
        _ => None,
    }
}

/// How long one heat line holds off the next, in seconds.
///
/// **The body can sit on a line.** Its temperature closes on its target
/// without arriving, and a player at the edge of a tree's shade at noon
/// can walk the skin back and forth across Warm every few seconds -- which
/// without this was "too hot", "cooler now", "too hot" in turn, for as
/// long as they stood there. Twenty seconds is longer than any step in or
/// out of the shade and shorter than it takes the heat to become a
/// different problem.
///
/// Heatstroke is never held back. It is the line that costs health, and
/// the player who is about to be hurt is owed it even if they were told
/// "too hot" a moment ago.
pub const HEAT_NOTICE_QUIET_SECS: f32 = 20.0;

/// Whether a heat line may go up, given what the notice strip is showing.
///
/// Reads the strip rather than keeping a clock of its own, deliberately:
/// the strip is already the one place a line lives, and a second record
/// of "when did we last say something hot" is a record that can disagree
/// with what is on screen -- a heat line pushed off by a refusal from the
/// server is gone, and the next heat line should be allowed.
pub fn heat_notice_allowed(
    line: crate::ui::lang::Msg,
    showing: Option<&(String, std::time::Instant)>,
    language: crate::ui::lang::Language,
    now: std::time::Instant,
) -> bool {
    use crate::ui::lang::Msg;
    if line == Msg::HeatStroke {
        return true;
    }
    let Some((text, at)) = showing else {
        return true;
    };
    let recent = now.saturating_duration_since(*at).as_secs_f32() < HEAT_NOTICE_QUIET_SECS;
    let hot = [Msg::HeatRising, Msg::HeatStroke, Msg::HeatEased]
        .into_iter()
        .any(|msg| language.text(msg) == text);
    !(recent && hot)
}

/// Draws the water bar, **above** the seam.
///
/// Always on screen, like hunger and unlike breath, and for the same
/// reason: thirst is a slope a player is always somewhere on, and the
/// decision it drives -- do I fill the jug before I leave the river --
/// is one they make while it is still half full.
///
/// **Above rather than below**, which is not where it belongs by
/// meaning. Hunger and thirst are the two slow meters and reading as a
/// pair would be better -- but there are only two strips' worth of room
/// under the gauge before the hotbar starts, and the first cut of this
/// put the water bar straight through the top row of slots. Given a
/// choice between "in the right group" and "on top of the hotbar", the
/// group loses.
pub fn hydration_bar(painter: &mut Painter, fraction: f32) {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fill = if fraction < primitive_shared::body::PARCHED {
        PARCHED_FILL
    } else {
        WATER_FILL
    };
    let (y0, y1) = band_above(0);
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + bar_width(), y1);
    painter.track(track, STAMINA_TRACK);
    if fraction > 0.0 {
        lit_fill(
            painter,
            Rect::new(track.x0, track.y0, track.x0 + bar_width() * fraction, track.y1),
            // The same two-colour trick the hunger bar uses, at the
            // threshold that actually means something: below `PARCHED`
            // the player is losing water faster than they can ignore.
            fill,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_mark(painter, track, ICON_WATER, PICTURE_WATER, fill);
}

/// The tiredness strip, above the water bar.
///
/// **It shows what is left rather than what is spent**, like every other
/// strip here: health, water and food all drain toward the left, and one
/// meter that filled the other way would be read backwards by everybody
/// on their first night. So a rested player has a full bar.
///
/// The colour changes at `body::TIRED_AT`, which is where tiredness
/// starts costing pace and healing (see `survival::tiredness_factor`):
/// up to there it is the pale blue of a night's sleep, past it the
/// muddy violet of one you did not get. A player should be able to see
/// that the thing has started to matter without reading a number,
/// because the cost itself -- walking slightly slower, healing slightly
/// worse -- is exactly the kind of change nobody notices as it happens.
pub fn rest_bar(painter: &mut Painter, fatigue: f32) {
    let fatigue = if fatigue.is_finite() {
        fatigue.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let left = 1.0 - fatigue;
    let fill = if fatigue > primitive_shared::body::TIRED_AT {
        WEARY_FILL
    } else {
        RESTED_FILL
    };
    let (y0, y1) = band_above(2);
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + bar_width(), y1);
    painter.track(track, STAMINA_TRACK);
    if left > 0.0 {
        lit_fill(
            painter,
            Rect::new(track.x0, track.y0, track.x0 + bar_width() * left, track.y1),
            fill,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_mark(painter, track, ICON_REST, PICTURE_REST, fill);
}

/// How tired a player has to be before the strip appears at all.
///
/// A quarter of the scale -- about a third of a day awake. Tiredness
/// belongs with breath and the temperature scale rather than with
/// hunger and thirst: those two are slopes a player is always somewhere
/// on, and this one is *nothing at all* until the day has gone on, so a
/// bar sitting there full from dawn would be a bar that says nothing
/// six mornings out of seven.
///
/// Well before it costs anything (`body::TIRED_AT` is three quarters),
/// because the point of showing it is that the player sees it coming.
const REST_SHOWS_AT: f32 = 0.25;

/// Whether the tiredness strip has anything to say.
fn rest_is_worth_showing(fatigue: f32) -> bool {
    !fatigue.is_finite() || fatigue > REST_SHOWS_AT
}

/// The span the temperature gauge draws, end to end.
///
/// The whole range that means anything: below the first the cold is
/// doing damage, and the same at the other end. Fixing the ends to the
/// *harm* thresholds rather than to the comfort band is what lets a
/// position on the track be read as an absolute reading -- "a third of
/// the way to freezing" -- instead of only as a distance from
/// somewhere.
const SCALE_LOW: f32 = primitive_shared::body::FREEZING;
const SCALE_HIGH: f32 = primitive_shared::body::SCALDING;

/// Where a temperature falls along that span, 0..1.
fn temperature_at(celsius: f32) -> f32 {
    ((celsius - SCALE_LOW) / (SCALE_HIGH - SCALE_LOW)).clamp(0.0, 1.0)
}

/// Whether the gauge is on screen at this temperature at all.
///
/// **The comfort band, not the harm thresholds, and that is the fix.**
/// It used to appear when the server called the player Cold or Warm --
/// past `CHILLED` at 22 degrees -- while the *length* it drew was
/// measured from `COMFORT_LOW` at 26. So it arrived already 29% full,
/// jumping onto the screen a third of the way along, and the four
/// degrees of drift before that showed nothing at all.
///
/// Those four degrees are the entire point of the mechanic. `body`'s
/// own words: a player who walks into a snowfield does not become
/// cold, they *start* becoming cold, and they have the length of that
/// drift to do something about it. A gauge that waits until the drift
/// has finished reports the emergency instead of the warning.
fn temperature_is_worth_showing(celsius: f32) -> bool {
    use primitive_shared::body;
    celsius.is_finite() && !(body::COMFORT_LOW..=body::COMFORT_HIGH).contains(&celsius)
}

/// Draws the temperature gauge -- **only when it matters**.
///
/// Hidden while the player is comfortable, on the breath meter's terms
/// rather than the hunger bar's: hunger and thirst are slopes a player
/// is always somewhere on, and temperature is somewhere they are not
/// for most of a game. A gauge that read "fine" all evening would be a
/// gauge nobody looks at on the one night it says otherwise.
///
/// ## A thermometer, because the owner asked for one
///
/// It was a strip of five tones -- freezing, the drift, comfort, the
/// drift, scalding -- with a marker on it and the degrees written in a
/// well at its end. That carried both of a cold player's questions ("how
/// bad", "how far before it hurts"), and it carried them as a diagram
/// that had to be learned. A thermometer is the one picture of a
/// temperature everybody already reads: the bulb sits where the meter's
/// mark sits, the tube runs along the strip, and the mercury climbs it.
/// The two questions are still answered -- how far up the tube is how
/// warm, and the two notches on the glass are the edges of comfort, so
/// mercury short of the first is cold and past the second is hot -- and
/// the colour of the mercury says which way and how badly, blue whitening
/// towards freezing and orange reddening towards scalding (the state the
/// server names, `Comfort`, and the drift before it, held back).
///
/// **No figure any more.** The degrees in their well were the one number
/// on the HUD a player glanced at rather than read, and the thermometer
/// says the same at a glance; the exact reading is on the pack's body
/// page, beside the same thermometer. What the figure was *for* -- seeing
/// that a coat is helping -- the mercury shows as it moves.
///
/// The alarm is the one every meter that is doing damage gets
/// (`hurting`): past either harm line the strip flashes, over the tube.
pub fn temperature_gauge(painter: &mut Painter, body: BodyGauges) {
    if !temperature_is_worth_showing(body.temperature_c) {
        return;
    }
    let (y0, y1) = band_above(3);
    // As long as the strips under it, the sealed end and all: with no
    // figure of its own the thermometer has no reason to stop short of
    // the readout column the way the strip with the degrees once did.
    let cell = ICON_SIZE / BULB_CELLS as f32;
    thermometer(
        painter,
        (BAR_LEFT - ICON_GAP - ICON_SIZE / 2.0, (y0 + y1) / 2.0),
        ICON_SIZE,
        (BAR_LEFT, BAR_LEFT + bar_width() - 2.0 * cell),
        body.temperature_c,
        body.comfort,
    );
}

/// The mercury's colour: which way the body is going, and how far.
///
/// Two ends of one axis rather than unrelated colours: cold is blue and
/// colder is whiter-blue, hot is orange and hotter is nearer red, and the
/// drift out of comfort before the server names it is the same two hues
/// held back. A drift that looked as loud as freezing would teach a
/// player to ignore both.
pub fn mercury(celsius: f32, comfort: primitive_shared::body::Comfort) -> [f32; 4] {
    use primitive_shared::body::{self, Comfort};
    match comfort {
        Comfort::Freezing => FREEZING_FILL,
        Comfort::Cold => COLD_FILL,
        Comfort::Scorching => SCORCHING_FILL,
        Comfort::Warm => HOT_FILL,
        Comfort::Comfortable if celsius < body::COMFORT_LOW => COOLING_FILL,
        Comfort::Comfortable if celsius > body::COMFORT_HIGH => WARMING_FILL,
        Comfort::Comfortable => COMFORT_FILL,
    }
}

/// How many cells across -- and down -- the bulb is.
const BULB_CELLS: usize = 9;

/// The bulb, a row of cells at a time: `#` glass, `o` mercury, `*` the
/// glint. Nine across so it has a middle row for the tube to leave from,
/// round enough at nine to read as a bulb and not as a square with its
/// corners off.
const BULB: [&str; BULB_CELLS] = [
    "...###...",
    ".##ooo##.",
    ".#o*ooo#.",
    "#ooooooo#",
    "#ooooooo#",
    "#ooooooo#",
    ".#ooooo#.",
    ".##ooo##.",
    "...###...",
];

/// The tube is five cells deep: glass, three of mercury, glass -- the
/// middle five rows of the bulb, so the two are one piece of glass.
const TUBE_CELLS: usize = 5;

/// Draws a thermometer lying on its side: the bulb centred on `bulb_at`,
/// `bulb` across, and a tube from it to the right end of `scale` -- which
/// is where `FREEZING` and `SCALDING` fall -- with the mercury run up the
/// tube to `celsius`.
///
/// **Public because the pack's body page draws the same one**, beside the
/// exact degrees. One drawing in two places, for the reason
/// `GAUGE_LEGEND` gives: two pictures of one instrument stop agreeing the
/// first time one of them is touched.
///
/// Pixel art at the size it is drawn, the way the meters' marks are: a
/// grid of cells a ninth of the bulb, every edge on that grid, so at any
/// size it is the same picture made of bigger or smaller squares.
pub fn thermometer(
    painter: &mut Painter,
    bulb_at: (f32, f32),
    bulb: f32,
    scale: (f32, f32),
    celsius: f32,
    comfort: primitive_shared::body::Comfort,
) {
    use primitive_shared::body;
    let fill = mercury(celsius, comfort);
    let cell = bulb / BULB_CELLS as f32;
    let (cx, cy) = bulb_at;
    let left = cx - bulb / 2.0;
    let top = cy + bulb / 2.0;
    let tube_top = cy + cell * TUBE_CELLS as f32 / 2.0;
    let tube_bottom = cy - cell * TUBE_CELLS as f32 / 2.0;
    // Where a temperature falls along the scale, kept inside the tube.
    let at = |c: f32| scale.0 + (scale.1 - scale.0) * temperature_at(c);
    let end = scale.1 + cell;

    // The tube first, so the bulb's glass is laid over its left end and
    // the two read as one piece: the empty bore, the mercury in it from
    // the bulb's middle up to the reading, and the glass above and below.
    painter.quad(Rect::new(cx, tube_bottom + cell, end, tube_top - cell), TUBE_EMPTY);
    let level = at(celsius).max(cx);
    painter.quad(Rect::new(cx, tube_bottom + cell, level, tube_top - cell), fill);
    painter.quad(Rect::new(cx, tube_top - cell, end, tube_top), GLASS);
    painter.quad(Rect::new(cx, tube_bottom, end, tube_bottom + cell), GLASS);
    // The sealed end.
    painter.quad(Rect::new(end, tube_bottom, end + cell, tube_top), GLASS);

    // The comfortable band, as two notches through the glass and a cell
    // past it either way: inside them is comfort, and which side of them
    // the mercury stops on is which way the body is going.
    for edge in [body::COMFORT_LOW, body::COMFORT_HIGH] {
        let x = at(edge);
        painter.quad(Rect::new(x - cell / 2.0, tube_top - cell, x + cell / 2.0, tube_top + cell), GLASS);
        painter.quad(Rect::new(x - cell / 2.0, tube_bottom - cell, x + cell / 2.0, tube_bottom + cell), GLASS);
    }

    // The bulb, a run of cells at a time. Always full: the bulb is where
    // the mercury lives, and an empty one would be a broken thermometer.
    for (row, cells) in BULB.iter().enumerate() {
        let y1 = top - cell * row as f32;
        let bytes = cells.as_bytes();
        let mut column = 0;
        while column < BULB_CELLS {
            let what = bytes[column];
            let start = column;
            while column < BULB_CELLS && bytes[column] == what {
                column += 1;
            }
            let ink = match what {
                b'#' => GLASS,
                b'o' => fill,
                b'*' => GLINT,
                _ => continue,
            };
            painter.quad(Rect::new(left + cell * start as f32, y1 - cell, left + cell * column as f32, y1), ink);
        }
    }
}

// ## Why the controls are frames and not slabs
//
// A filled button is legible and costs a piece of the world for every
// one of them, and a phone screen is mostly thumb already. Drawn as
// frames they cost the width of two hairlines.
//
// What makes that possible is that every line is a *pair* -- a dark
// stroke and a pale one, side by side. One line has a brightness and
// the world has all of them: measured on the composite, a pale
// hairline over snow is 1.02:1, which is not a faint line but no line,
// and a dark one vanishes into a lit cave just as completely. Two
// lines at opposite ends of the range cannot both disappear into a
// colour that lies between them. See `widgets::hairline_frame` and
// `every_thumb_control_shows_an_edge_against_any_world`.
//
// Brightness carries state, because there is no fill left to carry it:
// a resting control is drawn at the quiet tier and a pressed one at the
// bright tier. The dark companion does not change -- it is what makes
// both of them visible, not what distinguishes them.

/// How thick a thumb control's frame is, as a fraction of its own
/// radius.
///
/// Sized to the control rather than fixed, so a button the player has
/// made small gets a frame in proportion instead of a slab.
const FRAME_THICKNESS: f32 = 0.06;

/// How far outside its own box a control's frame is actually drawn, in
/// whatever unit `radius` is in.
///
/// **Two thicknesses, not one, and that is the number that was
/// missing.** `Painter::hairline_frame` draws the pale line around the
/// box and the dark line around *that*, so what a player sees is wider
/// than what is hit-tested by twice the stroke on every side.
///
/// A player reported the top row of buttons overlapping at INTERFACE
/// SIZE 1.45. Their boxes were 33 px apart -- no overlap at all by the
/// arithmetic every layout test in this repository was doing -- and the
/// frames ate 13 px of that from each side, leaving six pixels of air
/// between two drawn rectangles on a 2712-pixel-wide screen. Six pixels
/// is not a gap; it is two buttons that look like one, with the word on
/// one of them running into the frame of the next.
///
/// So the guard measures this, and the arrangement is spaced against
/// it. See `no_two_controls_are_drawn_on_top_of_one_another_at_any_interface_size`.
pub fn frame_overhang(radius: f32) -> f32 {
    radius * FRAME_THICKNESS * 2.0
}

// ---- the sail's dial ----
//
// **The one control in this game whose position cannot be read off the
// world.** Everything else a player sets is a thing they can look at: the
// block in hand is drawn in the hand, the fire is lit or it is not. The sail
// has an angle, and the angle only means anything *against the wind* -- and
// the wind is invisible. A player braces the yard, sees the yard move, and
// still cannot tell whether they have just caught the wind or spilled it.
//
// So this draws the three things the decision is made out of, in one place
// and in the raft's own frame: the raft (always pointing up, because a person
// steering does not think of themselves as turning), the yard across it, and
// where the wind is going and how hard. Nothing is written in words, which is
// not a saving on letters -- it is that this has to be read in the half
// second between two gusts, and a legend is not read at all.
//
// Rejected: putting it on the sail itself, as a coloured tell on the hide.
// It is on the sail that the player is already looking, which is the argument
// for it -- and it is also the thing the sail is *behind* when the raft is
// running before the wind, which is exactly when the trim is most wrong.

/// How big the dial is, from the middle to an edge of its plate.
const SAIL_DIAL_HALF: f32 = 0.082;
/// Where the middle of it sits: near the top of the screen, clear of the
/// crosshair and clear of everything that grows upward from the hotbar.
const SAIL_DIAL_Y: f32 = 1.0 - SAIL_DIAL_HALF - 0.055;
const SAIL_DIAL_BG: [f32; 4] = [0.05, 0.07, 0.10, 0.62];
const SAIL_DIAL_EDGE: [f32; 4] = [0.55, 0.58, 0.62, 0.80];
/// The raft under the yard: dim, because it is the frame of reference and
/// not a reading.
const SAIL_DIAL_HULL: [f32; 4] = [0.62, 0.55, 0.42, 0.85];
/// The yard, in the hide's own colour, and brighter under a hand.
const SAIL_DIAL_YARD: [f32; 4] = [0.92, 0.86, 0.68, 0.95];
const SAIL_DIAL_YARD_HELD: [f32; 4] = [1.0, 0.97, 0.80, 1.0];
/// The wind: cold, so it cannot be mistaken for a rope.
const SAIL_DIAL_WIND: [f32; 4] = [0.58, 0.80, 1.0, 0.95];

/// A bar through a dial: `angle` radians clockwise from straight up,
/// reaching from `from` to `to` out of the middle, `half_width` thick.
///
/// Two triangles pushed by hand, because [`Painter::quad`] is
/// axis-aligned and everything on this dial is at an angle -- which is the
/// whole point of the dial.
fn spoke(
    painter: &mut Painter,
    centre: (f32, f32),
    angle: f32,
    from: f32,
    to: f32,
    half_width: f32,
    colour: [f32; 4],
) {
    // Straight up is the bow, and a positive angle goes to starboard, which
    // is to the right of the screen: the same hand a player turns the mouse
    // with to brace the yard that way.
    let (sin, cos) = angle.sin_cos();
    let (dir, side) = ((sin, cos), (cos, -sin));
    let at = |along: f32, across: f32| {
        [
            centre.0 + dir.0 * along + side.0 * across,
            centre.1 + dir.1 * along + side.1 * across,
        ]
    };
    let (a, b, c, d) = (
        at(from, -half_width),
        at(to, -half_width),
        at(to, half_width),
        at(from, half_width),
    );
    for position in [a, b, c, a, c, d] {
        painter.vertices.push(HotbarVertex {
            position,
            uv: [0.0, 0.0],
            tex_layer: crate::ui::hotbar::UNTEXTURED,
            tint: colour,
        });
    }
}

/// The sail's dial: the raft bow-up, the yard braced across it, and the
/// wind.
///
/// `relative_wind` is where the wind is blowing *toward*, in radians off the
/// bow; `angle` is the yard's (`raft::Body::sail_angle`); `strength` is the
/// wind's, 0..1. `held` is whether the player's hand is on the sheets this
/// instant, which is the only feedback there is that the drag has taken --
/// the yard also moves, but a yard at the angle it was already at does not.
pub fn sail_gauge(painter: &mut Painter, relative_wind: f32, angle: f32, strength: f32, held: bool) {
    let centre = (0.0, SAIL_DIAL_Y);
    let plate = Rect::centred(centre.0, centre.1, SAIL_DIAL_HALF * 2.0, SAIL_DIAL_HALF * 2.0);
    painter.quad(plate, SAIL_DIAL_BG);
    painter.border(plate, 0.0025, SAIL_DIAL_EDGE);

    let r = SAIL_DIAL_HALF;
    // The raft: a bar fore and aft with a wider stroke at the bow, so which
    // end is the bow is a shape and not a colour. Always pointing up --
    // everything else on the dial is measured against the raft, and a dial
    // that turned under the player would be a compass, which is a different
    // instrument answering a different question.
    spoke(painter, centre, 0.0, -r * 0.62, r * 0.62, r * 0.055, SAIL_DIAL_HULL);
    spoke(painter, centre, 0.0, r * 0.44, r * 0.62, r * 0.14, SAIL_DIAL_HULL);

    // The wind, from the rim toward the middle: an arrow that arrives at the
    // raft, because what matters is which side of the raft it is coming from.
    // Its length is how hard it blows, so a calm is a stub and a squall
    // reaches the rim -- the same number that decides whether the sail is
    // worth setting at all.
    let from = relative_wind + std::f32::consts::PI;
    let reach = r * (0.30 + 0.62 * strength.clamp(0.0, 1.0));
    spoke(painter, centre, from, r * 0.30, reach, r * 0.05, SAIL_DIAL_WIND);
    // ...with a head, two short bars swept back from where it points.
    let head = (centre.0 + from.sin() * r * 0.30, centre.1 + from.cos() * r * 0.30);
    for sweep in [2.4f32, -2.4] {
        spoke(painter, head, from + sweep, 0.0, r * 0.22, r * 0.045, SAIL_DIAL_WIND);
    }

    // The yard, across the raft and braced round by the angle: the same
    // rotation `raft_model` turns it by and the same one the rules measure
    // the wind against. A quarter turn is added because the yard lies
    // *across* the hull when it is square.
    let ink = if held { SAIL_DIAL_YARD_HELD } else { SAIL_DIAL_YARD };
    let across = angle + std::f32::consts::FRAC_PI_2;
    spoke(painter, centre, across, -r * 0.76, r * 0.76, r * 0.07, ink);
}

/// How far right of the middle the compass sits while the sail's dial has
/// the middle: beside it, a gap apart, so a sailor reads both at once.
pub const COMPASS_BESIDE_SAIL: f32 = SAIL_DIAL_HALF * 2.0 + 0.03;
/// The needle's north end: the red a lodestone needle's marked end is
/// painted, so which end is north is a colour *and* a length.
const COMPASS_NORTH: [f32; 4] = [0.90, 0.26, 0.20, 1.0];
const COMPASS_SOUTH: [f32; 4] = [0.82, 0.82, 0.80, 0.9];
/// The mark at the top of the plate: where the player is looking.
const COMPASS_LUBBER: [f32; 4] = [0.95, 0.86, 0.55, 0.9];

/// **The water compass** (`types::BLOCK_WATER_COMPASS`), while one is in
/// the hand: the sail dial's plate, with the top of it the way the player
/// faces and a needle to north. `needle` is `logic::bearing::needle` --
/// radians clockwise from the top of the dial -- and `x` is where the
/// middle of the dial sits across the top of the screen.
///
/// **The top is where the player looks, not north.** A dial with north up
/// and an arrow for the player is the map, which the journal already is;
/// this answers the question the map cannot while it is shut -- "where is
/// the map's top from where I am standing" -- the way a real compass in a
/// hand does. It never points at a bag (see `types::BLOCK_WATER_COMPASS`).
pub fn compass_dial(painter: &mut Painter, needle: f32, x: f32) {
    let centre = (x, SAIL_DIAL_Y);
    let plate = Rect::centred(centre.0, centre.1, SAIL_DIAL_HALF * 2.0, SAIL_DIAL_HALF * 2.0);
    painter.quad(plate, SAIL_DIAL_BG);
    painter.border(plate, 0.0025, SAIL_DIAL_EDGE);
    let r = SAIL_DIAL_HALF;
    spoke(painter, centre, 0.0, r * 0.74, r * 0.92, r * 0.05, COMPASS_LUBBER);
    // The needle: a long red half to north and a short pale half behind.
    spoke(painter, centre, needle, 0.0, r * 0.72, r * 0.075, COMPASS_NORTH);
    spoke(painter, centre, needle + std::f32::consts::PI, 0.0, r * 0.5, r * 0.06, COMPASS_SOUTH);
}

/// Where the sky's hint is written: under the dials' row, so a player
/// with a compass in hand who looks up has both and neither covers the
/// other.
const SKY_HINT_TOP: f32 = SAIL_DIAL_Y - SAIL_DIAL_HALF - 0.035;
const SKY_HINT_SCALE: f32 = 0.85;

/// **What the sky says about north** (`logic::bearing::read_sky`), one
/// line near the top of the view while the player is looking at the thing
/// it is read off. Plain words on a plate, and gone the moment they look
/// away: it is a reading, not an instrument (that is the compass above).
/// `alpha` is how far it has come in (`Attention::sky_hint`).
pub fn sky_hint(painter: &mut Painter, text: &str, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let dim = |c: [f32; 4]| [c[0], c[1], c[2], c[3] * alpha.min(1.0)];
    // Never under a pixel a font pixel, for the first minute's reason (see
    // `first_minute_line`); hanging down from where it starts, which is
    // the dials' row it is placed against.
    let scale = painter.legible(SKY_HINT_SCALE);
    line_on_a_plate(painter, text, SKY_HINT_TOP, scale, dim(SAIL_DIAL_BG), dim(widgets::ink::text()));
}

/// One line of words centred on a plate of its own, `top` being the line's
/// cap line as `Painter::text` takes it: what the sky's hint and the first
/// minute's line both are.
fn line_on_a_plate(painter: &mut Painter, text: &str, top: f32, scale: f32, plate: [f32; 4], ink: [f32; 4]) {
    let width = widgets::ink_width(text, scale);
    let cell = widgets::cell_height(scale);
    painter.quad(Rect::new(-width / 2.0 - 0.014, top - cell - 0.004, width / 2.0 + 0.014, top + 0.012), plate);
    painter.text_centred(text, 0.0, top, scale, ink);
}

/// The caption size, fixed here rather than read from the style sheet:
/// the HUD is placed by constants derived from its text sizes (see
/// `NOTICE_Y`), and a sheet that could move a size under a constant
/// would put this line across the gauges it was derived to clear.
const FIRST_MINUTE_SCALE: f32 = 0.80;
/// Air between the notice's plate and this one.
const FIRST_MINUTE_CLEARANCE: f32 = 0.022;
/// **One fact about the world, for a player who has nothing at all.**
///
/// The player said the progression was completely unclear, and the worst
/// of that is the first two minutes: a meadow, empty hands, and no reason
/// to touch anything in particular. The first answer was three prompts in
/// a row, phrased as instructions, and his verdict on them was "что за
/// тупые подсказки". Both halves of that were fair. What is drawn now is
/// **one** line, once, and it is a statement rather than an order --
/// "камни лежат прямо на земле" and not "подберите камень". The
/// difference is not politeness: a fact leaves the player deciding what
/// to do with it, and an instruction does not.
///
/// When it is drawn at all is `journal::Journal::first_minute`, which is
/// stricter than the old rule by two clauses. Everything else a new
/// player might want to be told is on the pack's path tab
/// (`ui::ladder_screen`), behind a key they press anyway.
///
/// A line over the belt and not a modal: a box that has to be dismissed
/// is a tutorial, and a tutorial was the thing asked against. Drawn in
/// the belt's own ink on the belt's own plate, because that is where the
/// answer to the line is -- the stone it mentions lands in the slot
/// underneath it.
///
/// **Never under a screen pixel a font pixel** (`Painter::legible`). On a
/// 640 by 360 window this line was a font pixel to 0.45 of a screen one,
/// and it read `thsrs ars stonss lying on ths grcund`; it is the one line a
/// new player is meant to read, and the row it stands in has the whole
/// width of the view to grow into. Grown **upward**, its foot where it was:
/// the clearance over the notice and the gauges below is what
/// `FIRST_MINUTE_TOP` was derived to keep.
pub fn first_minute_line(painter: &mut Painter, text: &str) {
    let scale = painter.legible(FIRST_MINUTE_SCALE);
    let top = FIRST_MINUTE_TOP - widgets::cell_height(FIRST_MINUTE_SCALE) + widgets::cell_height(scale);
    line_on_a_plate(painter, text, top, scale, SAIL_DIAL_BG, widgets::ink::text());
}

/// What the first minutes' line is grown by: the belt's growth
/// ([`belt_growth`]), or less where that would carry it under a thumb
/// control at its height. `drawn` is the line as the frame has already
/// grown it by the belt's growth about the bottom of the glass.
///
/// **The belt and the line used to be one growth**, and on a phone the
/// belt is now a finger a square (`belt_scale`) while the line about the
/// recipe book is a long sentence: grown alike, it ran under the stick at
/// one end and into PACK at the other on the owner's phone.
pub fn first_minute_growth(aspect: f32, scale: f32, touch: bool, drawn: &[crate::ui::hotbar::HotbarVertex]) -> f32 {
    let belt = belt_growth(aspect, scale, touch);
    if !touch || drawn.is_empty() {
        return belt;
    }
    let bottom = widgets::anchor::BOTTOM(aspect);
    let half = drawn.iter().map(|v| (v.position[0] - bottom.0).abs()).fold(0.0f32, f32::max);
    let (lo, hi) = drawn.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v.position[1]), hi.max(v.position[1])));
    let thumbs = thumbs_on_glass(aspect, scale);
    let mut grown = belt;
    for _ in 0..60 {
        // Shrunk about the bottom of the glass, as the frame shrinks it.
        let k = grown / belt;
        let at = |y: f32| bottom.1 + (y - bottom.1) * k;
        let (y0, y1) = (at(lo), at(hi));
        let room = thumbs
            .iter()
            .filter(|t| t.y0 < y1 && t.y1 > y0)
            .map(|t| if t.centre_x() < bottom.0 { bottom.0 - t.x1 } else { t.x0 - bottom.0 } - PANEL_GAP)
            .fold(f32::MAX, f32::min);
        if half * k <= room {
            break;
        }
        grown *= 0.98;
    }
    grown
}

/// The top of the first two minutes' line, which is what `Painter::text`
/// takes: the glyphs hang *below* it by a whole cell, descenders and all
/// (`font::CAP_HEIGHT` against `GLYPH_HEIGHT`), which is why a whole cell
/// and the plate's own lip are added here -- `отщепы` hangs a good way
/// further than `flakes` does.
///
/// **Above the notice, which is above the gauges** -- derived from both
/// rather than chosen, for the reason `NOTICE_Y` gives at length. It was
/// `hotbar::TOP + 0.055` first, a number picked by eye as "just over the
/// belt", and the snapshot of the HUD showed it printed straight across
/// the stamina strip and the breath gauge: the strip nothing else uses is
/// not over the belt, because three gauges live there. The notice and this
/// can be up at once -- a refusal while a new player is being prompted --
/// so this clears the plate rather than sharing its row.
const FIRST_MINUTE_TOP: f32 = NOTICE_Y
    + NOTICE_HALF_HEIGHT
    + widgets::cell_height(FIRST_MINUTE_SCALE)
    + 0.004
    + FIRST_MINUTE_CLEARANCE;

/// The dark half of every pair. Near-black, and the same behind a
/// frame, a letter and the stick's ring.
const EDGE_DARK: [f32; 4] = [0.03, 0.03, 0.04, 0.92];
/// The pale half at rest: the quiet tier, at about half brightness.
///
/// Half rather than two thirds, and the difference is measured. At
/// `0.66` a pressed control differed from a resting one by 1.47:1
/// against grass -- a change a palette shows and an eye does not. The
/// two tiers have to be far enough apart to be told apart *through* the
/// world behind them, which is a stronger demand than looking different
/// side by side.
///
/// **The interface's own edge now** -- the warm grey a pack tab or a
/// menu button is framed in when a pointer is over it
/// (`Theme::CHARCOAL.edge_hover`), where it was a neutral grey of its own.
/// The owner's words: «кнопки управления на андройд адаптируй под цвет
/// игры». The controls were the one part of the interface in another
/// palette, and they are the part on the glass the whole time.
const EDGE_IDLE: [f32; 4] = with_alpha(Theme::CHARCOAL.edge_hover, 0.92);
/// ...and under a thumb: the bright tier, the interface's own cream
/// (`Theme::CHARCOAL.ink`). Not its amber: amber over grass differs from
/// the resting edge by 1.4:1, which a palette shows and an eye through
/// the world does not (`a_pressed_control_is_told_apart_from_a_resting_one`).
const EDGE_PRESSED: [f32; 4] = Theme::CHARCOAL.ink;

/// The face of a thumb control, and of the ring a thumb lands in: the
/// interface's button (`Theme::CHARCOAL.button`), as a menu button or a
/// pack tab is faced.
///
/// **Its alpha is the point**: two thirds, so the control reads as
/// one of the game's buttons and the ground still shows through it --
/// see the note in `touch_controls`. It was a neutral grey at a third,
/// chosen because "a brown wash over grass reads as dirt on the glass";
/// the button's brown is near enough black that it reads as a shade
/// rather than as a colour, which the pictures by day and by night bear
/// out.
const CONTROL_FACE: [f32; 4] = with_alpha(Theme::CHARCOAL.button, 0.68);
/// ...and while it is held: the amber's brown a chosen tab is faced in
/// (`Theme::CHARCOAL.row_selected`), and less see-through, because a held
/// control is one a finger is already covering.
const CONTROL_FACE_DOWN: [f32; 4] = with_alpha(Theme::CHARCOAL.row_selected, 0.85);

/// A key's name on a control at rest: the interface's own cream. Its
/// quieter ink was tried first, and against a noon sky through the face it
/// read as a smudge -- the pictures by day are what chose this.
const CONTROL_INK: [f32; 4] = Theme::CHARCOAL.ink;
/// ...and under a thumb: the accent, as the word on a chosen tab is.
const CONTROL_INK_DOWN: [f32; 4] = Theme::CHARCOAL.accent;

const fn with_alpha(colour: [f32; 4], alpha: f32) -> [f32; 4] {
    [colour[0], colour[1], colour[2], alpha]
}

/// The walking thumb's knob, as a fraction of the stick's half-extent:
/// big enough to show past the pad of the thumb on it, small enough to
/// travel visibly inside the ring.
const STICK_KNOB: f32 = 0.42;

/// The controls a thumb uses, drawn over the world.
///
/// Only on a platform that has no keyboard -- see `platform::Window`'s
/// `is_touch_primary`. On a desktop this is never called and costs
/// nothing.
///
/// ## Why they are drawn faintly
///
/// Every pixel of a control on a phone is a pixel of the world the
/// player cannot see past, and they are looking at a world for a
/// living. The buttons are drawn dark and half-transparent so a thumb
/// can find them without the game becoming a picture of its own
/// interface -- and the one that is *held* brightens, which is the only
/// feedback there is when a finger is covering the thing it pressed.
///
/// ## Why the stick is drawn under the thumb, and at rest in its corner
///
/// **It used to be drawn in its corner always**, on the argument that a
/// ring jumping round the screen is no reminder of anything. The stick
/// itself never stayed there: it centres on wherever the thumb lands
/// (`platform::touch`), so the painted ring was a picture of a control
/// that did not exist -- a player aimed at it, took it for the whole of
/// where walking could start, and read the control zone as "tied to the
/// joystick", which is what they reported.
///
/// So the stick is drawn where it is. With no thumb on it, the ring rests
/// where the arrangement puts it, as the sign that the corner walks; with
/// a thumb on it, the ring is under the spot the thumb came down on and a
/// knob follows the thumb to the rim, so a push is seen as well as felt.
// ---------------------------------------------------------------------------
// The line
// ---------------------------------------------------------------------------
//
// **Two readings on one bar, under the crosshair**: how far the rod is wound
// back, and how near the line is to parting. They never happen at once -- a
// rod being wound back has no line in the water -- so one bar says both, and
// the colour is what tells them apart.
//
// **Why a bar at all, in a mechanic whose whole argument is that the
// information is in the world.** The float says everything about the *water*
// -- how lively it is, when a fish has the bait -- and a player reads it by
// looking at it. The strain on a line is not a thing anybody can see from
// behind their own hands: in life it is felt through the rod, and the two
// ways to put a feeling on a screen are a number or a picture of the rod
// bending. A rod that bent would be right and is a model change in the hand
// for a state that lasts eight seconds; this is the cheap honest version of
// it, and it carries no digits.
const LINE_BAR_HALF: f32 = 0.11;
/// Under the crosshair and clear of it: the eye is on the float, not here.
const LINE_BAR_Y: f32 = -0.085;
const LINE_BAR_THICK: f32 = 0.011;
const LINE_BAR_BACK: [f32; 4] = [0.05, 0.07, 0.10, 0.55];
/// Winding up: the cord's own colour.
const LINE_BAR_WIND: [f32; 4] = [0.86, 0.78, 0.56, 0.95];
/// A line under strain: green while it is safe, red as it goes.
const LINE_BAR_SAFE: [f32; 4] = [0.45, 0.82, 0.48, 0.95];
const LINE_BAR_GONE: [f32; 4] = [0.92, 0.35, 0.28, 1.0];

/// The mark on a throw's gauge where a hold stops being a drop.
const LINE_BAR_NOTCH: [f32; 4] = [0.96, 0.94, 0.88, 0.95];
/// Half the notch's width, and how far it stands over the bar's edges.
const LINE_BAR_NOTCH_HALF: f32 = 0.0035;
const LINE_BAR_NOTCH_PROUD: f32 = 0.006;

/// **What the gauge at the crosshair reads on this frame** -- the one value
/// the frame both draws from and keys the interface's rebuild on
/// (`UiKey::line_gauge` in `lib.rs`), so that what is on the screen can never
/// be older than what the hand is doing.
///
/// **It was not on the key**, and that was the whole of "полоска силы при
/// замахе лагает и не всегда появляется". The overlay is laid out again only
/// when its key changes, and a throw wound back changes nothing else on it:
/// the breath is *held* while the arm is cocked (`Stamina::hold_breath`), so
/// at full breath -- or with breath coming back, which the hold stops -- the
/// key stood still for the whole of the hold and the gauge was never drawn
/// at all; and when something else did move it (a breath report from the
/// server, a step of the health's ghost) the gauge appeared at that frame's
/// fill and stood there. A bow happened to work because a full draw *spends*
/// breath every frame, which moved the key for it.
///
/// Rejected: the gauge as a vertex list of its own, rebuilt every frame and
/// drawn over the rest. Cheaper while a hold lasts, but the overlay is one
/// list because its order is its stacking -- the chat and the screens lie
/// over the crosshair -- and a second list would need that order kept by
/// hand. A hold is a second; laying the overlay out sixty times in it is
/// what the anvil's running bar already pays.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LineGauge {
    /// How far something is wound back, 0..1: the rod, the bow's string, or
    /// a throw on the drop key.
    pub winding: Option<f32>,
    /// A fish on the line, 0..1. Read over the wind-up when both are there.
    pub strain: Option<f32>,
    /// **Where on a throw's gauge the hold stops being a drop**
    /// (`throwing::DROPS_BELOW`), marked on the bar while a throw is wound
    /// back. The gauge used to stay off the screen until the hold was past
    /// it -- a seventh of a second of a hold with nothing on the screen, on
    /// the argument that a tap is a drop and there is nothing to show -- and
    /// "не всегда появляется" was partly that: a short throw was a hold the
    /// gauge never answered. Now the bar is up from the first frame of the
    /// hold and the mark says which side of the line the hold is on, so a
    /// tap that dropped the stone is seen to have stopped short of it.
    pub drops_below: Option<f32>,
}

impl LineGauge {
    /// The gauge from what is wound back this frame: the rod's cast, the
    /// bow's draw, a throw on the drop key (only one of them ever is), and
    /// the strain of a fish being fought.
    pub fn reading(rod: Option<f32>, bow: Option<f32>, throw: Option<f32>, strain: Option<f32>) -> Self {
        Self {
            winding: rod.or(bow).or(throw),
            strain,
            drops_below: (rod.is_none() && bow.is_none() && throw.is_some())
                .then_some(primitive_shared::throwing::DROPS_BELOW),
        }
    }

    /// Whether there is anything to draw, which is nearly never.
    pub fn is_drawn(&self) -> bool {
        self.winding.is_some() || self.strain.is_some()
    }
}

/// The wind-up, or the strain: `winding` is the rod, the string or the
/// throw being drawn back (0..1), `strain` is a fish on the line (0..1).
/// Nothing is drawn when both are `None`, which is nearly always.
pub fn line_gauge(painter: &mut Painter, gauge: LineGauge) {
    let LineGauge { winding, strain, drops_below } = gauge;
    let (fraction, colour) = match (winding, strain) {
        (_, Some(strain)) => {
            let hot = strain.clamp(0.0, 1.0);
            let mix = |a: f32, b: f32| a + (b - a) * hot * hot;
            (
                hot,
                [
                    mix(LINE_BAR_SAFE[0], LINE_BAR_GONE[0]),
                    mix(LINE_BAR_SAFE[1], LINE_BAR_GONE[1]),
                    mix(LINE_BAR_SAFE[2], LINE_BAR_GONE[2]),
                    1.0,
                ],
            )
        }
        (Some(winding), None) => (winding.clamp(0.0, 1.0), LINE_BAR_WIND),
        (None, None) => return,
    };
    painter.quad(
        Rect {
            x0: -LINE_BAR_HALF,
            y0: LINE_BAR_Y - LINE_BAR_THICK,
            x1: LINE_BAR_HALF,
            y1: LINE_BAR_Y + LINE_BAR_THICK,
        },
        LINE_BAR_BACK,
    );
    painter.quad(
        Rect {
            x0: -LINE_BAR_HALF,
            y0: LINE_BAR_Y - LINE_BAR_THICK,
            x1: -LINE_BAR_HALF + LINE_BAR_HALF * 2.0 * fraction,
            y1: LINE_BAR_Y + LINE_BAR_THICK,
        },
        colour,
    );
    if let Some(floor) = drops_below.filter(|_| strain.is_none()) {
        let x = -LINE_BAR_HALF + LINE_BAR_HALF * 2.0 * floor.clamp(0.0, 1.0);
        painter.quad(
            Rect {
                x0: x - LINE_BAR_NOTCH_HALF,
                y0: LINE_BAR_Y - LINE_BAR_THICK - LINE_BAR_NOTCH_PROUD,
                x1: x + LINE_BAR_NOTCH_HALF,
                y1: LINE_BAR_Y + LINE_BAR_THICK + LINE_BAR_NOTCH_PROUD,
            },
            LINE_BAR_NOTCH,
        );
    }
}

/// Where the pick-up line hangs from: under the gauge at the crosshair and
/// clear of its notch, because the two can be up at once -- a bow drawn
/// with the crosshair on an arrow in a tree is both a draw and a thing a
/// hand can take.
const PICK_UP_HINT_TOP: f32 = LINE_BAR_Y - LINE_BAR_THICK - LINE_BAR_NOTCH_PROUD - 0.03;
/// Smaller than the sky's line: it is read in passing, beside the thing,
/// and a plate as big as the first minute's under the crosshair would be a
/// box over the very stone it names.
const PICK_UP_HINT_SCALE: f32 = 0.7;

/// **«E — поднять»: what the hand would do with the thing in the
/// crosshair**, while the crosshair is on one (`interact::pick_up_hint`
/// says when). A drop lying in the grass took a key nobody was told about
/// -- E, since things stopped being walked up (`items` on the server) --
/// and a player who had never read the controls screen walked over the
/// stones they had just knocked off a rock and found nothing happened.
///
/// **Under the crosshair, not in the banner over the belt.** The banner is
/// where the server's refusals go, and it holds a line for seconds; this
/// comes and goes with the look, every time, so it is drawn where the look
/// is -- and on the gauge's plate, so the two read as one family of things
/// said at the crosshair. The key's name and not a picture of a key: it is
/// whatever the player bound, and the font prints every name the controls
/// screen does.
///
/// Never on a phone: there the act button is PICK UP itself
/// (`touch::ActOnGlass::PickUp`), and a line naming a key under it would
/// be an instruction for hardware the player has not got.
pub fn pick_up_hint(painter: &mut Painter, text: &str) {
    // Never under a pixel a font pixel, for the first minute's reason.
    let scale = painter.legible(PICK_UP_HINT_SCALE);
    line_on_a_plate(painter, text, PICK_UP_HINT_TOP, scale, LINE_BAR_BACK, widgets::ink::text());
}

pub fn touch_controls(
    painter: &mut Painter,
    layout: &crate::platform::touch::Layout,
    held: impl Fn(crate::platform::touch::Slot) -> bool,
    thumb: Option<crate::platform::touch::StickThumb>,
    language: crate::ui::lang::Language,
) {

    // Pixels to the space the interface is authored in. The same
    // conversion the cursor goes through, so a button drawn here is
    // exactly where `Layout` hit-tests it.
    let size = (layout.size.width, layout.size.height);
    // **Unscaled, and that is not an oversight.** These are the one
    // part of the interface that is already the right physical size:
    // `Layout` sizes a thumb control as a fraction of the screen's
    // shorter side, which is what a thumb actually cares about, and a
    // finger is the same width on every phone. What they need is not to
    // be made bigger but to land exactly where `Layout::button_at`
    // tests them -- which works in pixels, so the drawing has to come
    // back to the same pixels and no others.
    let to_ui = |(x, y): (f32, f32)| {
        crate::ui::widgets::cursor_to_ui((x as f64, y as f64), size, 1.0)
    };
    // A length is not a point, so it converts by scale alone: the y
    // axis spans 2.0 over the window's height.
    let to_len = |pixels: f32| pixels * 2.0 / size.1.max(1) as f32;



    /// The box a control occupies, in interface units.
    ///
    /// Written once and used for the ring and the buttons, because the
    /// one thing they must agree on is exactly this rectangle -- it is
    /// also what `platform::touch::Layout` hit-tests against.
    fn box_of(
        placed: &crate::platform::touch::Placed,
        to_ui: impl Fn((f32, f32)) -> (f32, f32),
        to_len: impl Fn(f32) -> f32,
    ) -> Rect {
        let (cx, cy) = to_ui(placed.centre);
        Rect::centred(
            cx,
            cy,
            to_len(placed.half.0) * 2.0,
            to_len(placed.half.1) * 2.0,
        )
    }

    if layout.stick.shown {
        // Under the thumb while one walks, in its corner while none does.
        let placed = match thumb {
            Some(thumb) => crate::platform::touch::Placed {
                centre: thumb.origin,
                ..layout.stick
            },
            None => layout.stick,
        };
        let ring = box_of(&placed, to_ui, to_len);
        let stroke = to_len(layout.stick.radius()) * 0.05;
        // The recess a thumb is meant to land in: a faint flat face. See
        // `CONTROL_FACE`.
        painter.quad(ring, if thumb.is_some() { CONTROL_FACE_DOWN } else { CONTROL_FACE });
        painter.hairline_frame(
            ring,
            stroke,
            EDGE_DARK,
            if thumb.is_some() { EDGE_PRESSED } else { EDGE_IDLE },
        );
        if let Some(thumb) = thumb {
            // The knob, held to the rim the way the push is: a thumb
            // dragged past it is a full push, not a longer one (see
            // `Touch::stick`), and a knob that followed it off the ring
            // would say otherwise.
            let rim = layout.stick.radius();
            let (dx, dy) = (thumb.at.0 - thumb.origin.0, thumb.at.1 - thumb.origin.1);
            let reach = dx.hypot(dy);
            let keep = if reach > rim { rim / reach } else { 1.0 };
            let knob = crate::platform::touch::Placed {
                centre: (thumb.origin.0 + dx * keep, thumb.origin.1 + dy * keep),
                half: (rim * STICK_KNOB, rim * STICK_KNOB),
                ..layout.stick
            };
            let knob = box_of(&knob, to_ui, to_len);
            painter.quad(knob, CONTROL_FACE_DOWN);
            painter.hairline_frame(knob, stroke, EDGE_DARK, EDGE_PRESSED);
        }
    }

    for (slot, placed) in layout.buttons.into_iter().enumerate() {
        // A control the player switched off is not drawn and is not
        // pressed -- `Placed::contains` already refuses it -- so the
        // two agree by construction rather than by both remembering.
        if !placed.shown {
            continue;
        }
        let rect = box_of(&placed, to_ui, to_len);
        let down = held(slot);
        // The face a thumb presses: flat and faint, because every pixel
        // of a control is a pixel of the world a player cannot see past
        // -- and stronger while held, because the only feedback a finger
        // gets is from the part of the button it is not covering.
        painter.quad(rect, if down { CONTROL_FACE_DOWN } else { CONTROL_FACE });
        // The hairline over it: it is what a control is found by at a
        // glance, and it is the whole of one where there is no skin.
        painter.hairline_frame(
            rect,
            to_len(placed.radius()) * FRAME_THICKNESS,
            EDGE_DARK,
            if down { EDGE_PRESSED } else { EDGE_IDLE },
        );
        // **The key's own name, not a picture of what it does.** A
        // button carries a key now, and a key can be any of fifty --
        // there is no glyph for most of them, and the font has no
        // symbols to invent one out of. `SPACE`, `F3`, `G`: what is
        // printed on the key being emulated, which is the one name the
        // player already knows.
        //
        // Sized to the box rather than by a constant, because the name
        // is not a known length: see `widgets::scale_to_fit`. Four
        // fifths of the button, so the letters do not touch the border
        // and it still reads as a button rather than as a word.
        // In the player's language where it is a word -- see
        // `Emits::label_in` -- and the act button by what it is now
        // (`Emits::label_as`), so BOW and DIG UP are one place with the
        // name of whichever it will do.
        let label = placed.emits.label_as(layout.act(), language);
        let scale = crate::ui::widgets::scale_to_fit(rect, label, 0.8);
        painter.label_in_two_tones(
            rect,
            label,
            scale,
            EDGE_DARK,
            if down { CONTROL_INK_DOWN } else { CONTROL_INK },
        );
    }
}
// ---- when the gauges are worth the screen they cost ----
//
// **A meter that is always full is a meter nobody reads.** That
// sentence is already in this file twice, above `breath_bar` and above
// `temperature_gauge`, and both of those hide themselves on it. The
// four that did not -- health, stamina, hunger, thirst -- are the four
// a player spends most of the game at the top of, and on a 2712x1220
// phone they hold a band 900 px wide across the bottom of the world
// for the privilege of saying that nothing is wrong.
//
// What stopped the same rule being applied to them is that hunger and
// thirst carry an argument for *staying*: they are slopes a player is
// always somewhere on, and the decision they drive -- is it worth going
// back for the meat -- is made while the bar is still half full. That
// argument is untouched here. A bar is hidden only while it is
// **completely** full, which for hunger and thirst is the one state in
// which there is no slope to be somewhere on.

/// How long the gauges stay up after the last thing they had to say.
///
/// Long enough to read the end of what just happened -- a wound
/// closing, a meal landing -- and short enough that a player who has
/// stopped to look at the view is looking at the view.
const GAUGES_LINGER: std::time::Duration = std::time::Duration::from_secs(3);

/// ...and how long they take to go once they start going.
///
/// A fade rather than a cut, because the eye is caught by a change and
/// there is nothing here worth catching it: something vanishing from
/// the bottom of the screen is read as something *happening*, and
/// nothing has. Long enough to be a fade and not a flicker.
const GAUGES_FADE: std::time::Duration = std::time::Duration::from_millis(700);

/// How long the stack has been saying nothing.
///
/// ## Why one clock for the four of them
///
/// Because they are one object. Fading each on its own timer leaves a
/// comb with teeth missing -- the bands are at fixed heights, so a
/// hidden middle strip is a gap rather than a closing-up -- and worse,
/// it answers the wrong question. A player who looks down because they
/// have been hurt is asking *how am I doing*, and the answer to that
/// includes what they have eaten. So anything worth saying brings the
/// whole stack back.
///
/// ## What counts as worth saying
///
/// Not full, in any of them, plus the two that already decide for
/// themselves: air that is going and a temperature outside comfort.
/// Both of those are warnings, and **a warning is never faded** -- it
/// is the reason the fade is driven from the same values the gauges
/// are drawn from, in the same function, rather than from a flag
/// somebody has to remember to set.
#[derive(Debug, Clone, Copy, Default)]
pub struct Attention {
    /// When the gauges last had something to say. `None` until the
    /// first frame: a session opens with them on screen, because a
    /// player arriving in a world should see what the game gives them
    /// before it takes it away again.
    spoke_at: Option<std::time::Instant>,
    /// Since when the look has rested on a sky that can be read. See
    /// [`Attention::sky_hint`].
    sky_since: Option<std::time::Instant>,
}

/// How long the look has to rest on the sky before the sky's line comes.
///
/// **It came the instant the head went up** -- "плашка по звёздам/облакам
/// выходит сразу, как поднимаешь голову -- сделай спустя время, нужно время
/// осознать". A player glancing up at a sunset was handed a bearing they had
/// not asked for, and the line flicked on and off as the look swept past the
/// sky. Reading north off the sun is a thing a person does by stopping and
/// looking; two and a half seconds is a look rather than a glance.
pub const SKY_HINT_DWELL: std::time::Duration = std::time::Duration::from_millis(2500);
/// ...and how long it takes to come in once it does: a fade, not a pop.
const SKY_HINT_FADE: std::time::Duration = std::time::Duration::from_millis(600);

impl Attention {
    /// How visible the stack should be, and remembers why.
    pub fn alpha(&mut self, now: std::time::Instant, worth_saying: bool) -> f32 {
        if worth_saying || self.spoke_at.is_none() {
            self.spoke_at = Some(now);
            return 1.0;
        }
        let since = now.duration_since(self.spoke_at.unwrap_or(now));
        if since <= GAUGES_LINGER {
            return 1.0;
        }
        let going = (since - GAUGES_LINGER).as_secs_f32() / GAUGES_FADE.as_secs_f32();
        (1.0 - going).clamp(0.0, 1.0)
    }

    /// How visible the sky's line is: nothing until the look has rested on
    /// a readable sky for [`SKY_HINT_DWELL`], then fading in, and gone --
    /// the clock with it -- the frame the look leaves it. Asked every frame
    /// (`frame::interface`), so a look away between two rebuilds still
    /// starts the wait again.
    ///
    /// The clock runs while the *sky* is being read, not while one reading
    /// holds: a head turning along the horizon at dusk changes which side
    /// north is on and is still the same long look.
    pub fn sky_hint(&mut self, now: std::time::Instant, readable: bool) -> f32 {
        if !readable {
            self.sky_since = None;
            return 0.0;
        }
        let since = now.duration_since(*self.sky_since.get_or_insert(now));
        let coming = since.saturating_sub(SKY_HINT_DWELL).as_secs_f32() / SKY_HINT_FADE.as_secs_f32();
        coming.clamp(0.0, 1.0)
    }
}

/// Whether the gauges have anything to say about these readings.
///
/// Beside [`Attention`] and not inside it, because it is a statement
/// about the *drawing*: every clause here is a gauge that would put
/// something on the screen. Kept where a change to one can be seen
/// against the other.
// One argument per reading, deliberately: this is the same list
// `build_into` is handed, in the same order, and it has to be -- the
// whole point is that the decision to fade is made from exactly the
// numbers the gauges are drawn from, in the same call. Gathering them
// into a struct to please a lint would put a second copy of the list
// between the two.
#[allow(clippy::too_many_arguments)]
fn gauges_are_worth_showing(
    stamina: f32,
    exhausted: bool,
    breath: f32,
    nourishment: f32,
    body: BodyGauges,
) -> bool {
    // A gauge with a NaN in it draws *something*, so an unreadable
    // reading counts as worth showing rather than as full: the one
    // thing worse than a bar that will not go away is a bar that
    // vanishes when the numbers stop making sense.
    let full = |value: f32| value.is_finite() && value >= 1.0;
    // **Not health**: it has no meter here any more, and a panel that came
    // up because a player was scratched would come up to show them six
    // full strips and nothing about the scratch. The edges of the screen
    // say it (`renderer::vignette`), and the wounds that are doing
    // something are below.
    !full(stamina)
        || exhausted
        || !full(breath)
        || !full(nourishment)
        || !full(body.hydration)
        || temperature_is_worth_showing(body.temperature_c)
        // ...and a wound that is doing something: the marks at the
        // seam would otherwise fade out with the gauges while a cut
        // went on bleeding, which is the one moment they exist for.
        || body.injuries.is_bleeding()
        || body.injuries.leg_broken()
        || body.injuries.arm_broken()
}

/// Multiplies the alpha of everything drawn since `from`.
///
/// The gauges are faded by dimming what they drew rather than by being
/// handed an alpha each, and that is deliberate: seven functions each
/// threading a fade through every colour they use is seven chances for
/// one border or one figure to stay solid while the rest goes. One pass
/// over the vertices cannot miss a piece.
fn fade_from(vertices: &mut [HotbarVertex], alpha: f32) {
    if alpha >= 1.0 {
        return;
    }
    for vertex in vertices {
        vertex.tint[3] *= alpha;
    }
}

/// The `Vec`-returning form, kept for the tests: they assert on one
/// widget's output in isolation, which is exactly what appending into a
/// shared list is designed not to produce.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn build(
    font: FontAtlas,
    stamina: f32,
    exhausted: bool,
    breath: f32,
    nourishment: f32,
    body: BodyGauges,
    inventory: &Inventory,
    // What the server last refused, and how visible it still is.
    notice: Option<(&str, f32)>,
) -> Vec<HotbarVertex> {
    let mut out = Vec::new();
    // A fresh clock, so a test sees the gauges as a player sees them on
    // the first frame of a session: all of them, at full strength.
    let mut attention = Attention::default();
    build_into(
        font,
        stamina,
        exhausted,
        breath,
        nourishment,
        body,
        inventory,
        notice,
        &mut attention,
        std::time::Instant::now(),
        16.0 / 9.0,
        &mut out,
    );
    out
}

/// The same HUD, appended to a list the caller keeps between frames --
/// so a rebuild reuses the allocation instead of making a fresh one.
#[allow(clippy::too_many_arguments)]
pub fn build_into(
    font: FontAtlas,
    stamina: f32,
    exhausted: bool,
    breath: f32,
    nourishment: f32,
    body: BodyGauges,
    inventory: &Inventory,
    notice: Option<(&str, f32)>,
    attention: &mut Attention,
    now: std::time::Instant,
    aspect: f32,
    out: &mut Vec<HotbarVertex>,
) -> GaugesDrawn {
    // The counts belong to the hotbar rather than to the gauges: they
    // say what is in a slot, and a slot the player is about to spend
    // does not become less interesting because nobody is bleeding.
    let mut painter = Painter::onto(font, std::mem::take(out));
    stack_counts(&mut painter, inventory);
    *out = painter.into_vertices();

    let alpha = attention.alpha(
        now,
        gauges_are_worth_showing(
            stamina,
            exhausted,
            breath,
            nourishment,
            body,
        ),
    );
    // A refusal is not a gauge. It is the game answering something the
    // player just did, it is on screen for three seconds, and fading it
    // on a rule about *health* would be the game deciding a player who
    // is well does not need to be told why their craft failed.
    if let Some((text, fade)) = notice {
        let mut painter = Painter::onto(font, std::mem::take(out));
        self::notice(&mut painter, text, fade);
        *out = painter.into_vertices();
    }

    // The gauges last, so they are one run of vertices at the end that
    // the frame can grow about their own corner (`GaugesDrawn`).
    let (placed, anchor) = gauge_panel(aspect, widgets::touch_layout());
    let from = out.len();
    if let (true, Some(at)) = (alpha > 0.0, placed) {
        let mut painter = Painter::onto(font, std::mem::take(out));
        // The belt's own face, so the two blocks read as one interface:
        // a flat fill and a hairline (`Painter::slab`).
        //
        // **Not on a phone.** There the panel is in a corner of the world
        // on its own, not beside the belt, and the slab was a frame round
        // the meters' padding and the room kept for two wound marks --
        // "слишком массивный", in the owner's word. Every strip has its own
        // dark track and rim, which is what reads against a bright sky.
        if !widgets::touch_layout() {
            painter.slab(GAUGE_PANEL, crate::ui::hotbar::backdrop());
        }
        stamina_bar(&mut painter, stamina, exhausted);
        nourishment_bar(&mut painter, nourishment);
        hydration_bar(&mut painter, body.hydration);
        if rest_is_worth_showing(body.fatigue) {
            rest_bar(&mut painter, body.fatigue);
        }
        breath_bar(&mut painter, breath);
        temperature_gauge(&mut painter, body);
        wound_marks(&mut painter, &body.injuries);
        alarms(&mut painter, nourishment, breath, body, now);
        *out = painter.into_vertices();
        fade_from(&mut out[from..], alpha);
        // Authored at `GAUGE_PANEL`, drawn where `gauge_panel` says.
        let (dx, dy) = (at.x0 - GAUGE_PANEL.x0, at.y0 - GAUGE_PANEL.y0);
        for v in &mut out[from..] {
            v.position[0] += dx;
            v.position[1] += dy;
        }
    }
    // On a desktop the panel's left edge, for `GaugesDrawn::growth`.
    let left = (!widgets::touch_layout()).then_some(placed.map(|at| at.x0)).flatten();
    GaugesDrawn { range: from..out.len(), anchor, left }
}

/// The gauges' run of vertices at the end of what [`build_into`] wrote, and
/// the point the frame grows them about. Everything before them is the
/// belt's and grows about the bottom of the screen; the panel grows about
/// its own corner (`gauge_panel`), which on a phone is not the bottom.
pub struct GaugesDrawn {
    pub range: std::ops::Range<usize>,
    pub anchor: (f32, f32),
    /// The panel's left edge before growing, on a desktop, where it stands
    /// in the corner the belt grows toward. `None` on a phone.
    pub left: Option<f32>,
}

impl GaugesDrawn {
    /// How much to grow the panel at INTERFACE SIZE `scale`: as much as
    /// everything else, unless that would put it on the belt.
    ///
    /// **The belt grows about the bottom middle and the panel about the
    /// right corner, so a big enough interface walks them into each
    /// other** -- on a 16:9 window from about 1.4. Beside the belt, where
    /// it was authored, the panel had the same trouble the other way: it
    /// ran off the glass. Held to the room that is left, the panel stays a
    /// whole panel on the glass and clear of the belt at every size, a
    /// little smaller than the rest only where there is no room.
    ///
    /// **...and the belt gives way too**, which it did not: the panel was
    /// floored at half size, so past the floor -- a 4:3 window from size
    /// two -- the belt grew into it anyway. Now the two shrink together
    /// to what fits across the bottom of the glass ([`belt_growth`]), and
    /// the panel takes the room the belt leaves, which is never less than
    /// the belt's own growth.
    pub fn growth(&self, scale: f32) -> f32 {
        match self.left {
            Some(x0) => {
                let room = self.anchor.0 - x0;
                let belt = scale.min(desktop_bottom_fits(self.anchor.0, room));
                let most = (self.anchor.0 - crate::ui::hotbar::RIGHT * belt - PANEL_GAP) / room;
                scale.min(most)
            }
            None => phone_gauges_growth(-self.anchor.0, scale),
        }
    }
}

/// How much the gauges' panel grows on a phone: as asked, unless that
/// would hang it down over a thumb control.
///
/// **It hangs from the top-left corner and grows down and right**, and
/// the thumbs' SHIFT stands under it on the left edge: at size three the
/// panel covered half the glass and SHIFT with it. Narrowed until it is
/// clear of every control, which on the phones this was cut for is about
/// size two.
fn phone_gauges_growth(aspect: f32, scale: f32) -> f32 {
    let (Some(at), anchor) = gauge_panel(aspect, true) else {
        return scale;
    };
    let thumbs = thumbs_on_glass(aspect, scale);
    // The thumbs where the setting puts them; the panel at its own phone
    // size (`gauge_scale`), which is in dp rather than a share of the glass.
    let mut grown = gauge_scale(scale, true);
    for _ in 0..90 {
        let g = |x: f32, y: f32| (anchor.0 + (x - anchor.0) * grown, anchor.1 + (y - anchor.1) * grown);
        let ((x0, y1), (x1, y0)) = (g(at.x0, at.y1), g(at.x1, at.y0));
        let clear = thumbs
            .iter()
            .all(|t| !(t.x0 < x1 + PANEL_GAP && t.x1 > x0 - PANEL_GAP && t.y0 < y1 + PANEL_GAP && t.y1 > y0 - PANEL_GAP));
        if clear {
            break;
        }
        // In steps of two percent: at six, a phone's meters came out up to
        // half a dp thinner than the room over SHIFT allowed.
        grown *= 0.98;
    }
    grown
}

/// The largest growth at which the belt and the gauges' panel, grown
/// alike, both fit across the bottom of a desktop's glass: the belt's
/// right half, the gap, and the panel, up to the corner it stands in.
fn desktop_bottom_fits(corner: f32, panel_width: f32) -> f32 {
    (corner - PANEL_GAP) / (crate::ui::hotbar::RIGHT + panel_width)
}

/// How much the belt -- and everything drawn with it, the stack counts,
/// the notice and the first minute's line -- is grown at interface size
/// `scale` on a window this shape.
///
/// **As asked, unless it would not fit.** It was always `scale`, and the
/// belt is ten slots wide: on a 4:3 window at size two it was wider than
/// the gap the gauges leave, and at three it was wider than the glass.
/// On a desktop it shrinks with the gauges' panel to what fits beside it
/// ([`GaugesDrawn::growth`]); on a phone, where the panel is in the top
/// corner, to the glass less a finger at each side for the thumbs.
///
/// The one function the drawing (`frame::interface`) and the finger on
/// the belt (`frame::events`) both ask, so the belt answers where it is
/// drawn.
pub fn belt_growth(aspect: f32, scale: f32, touch: bool) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    if touch {
        // Between the thumbs: the stick on the left and the buttons on the
        // right stand at the bottom corners, and at a large size a belt
        // grown about the middle walked under both. The belt is narrowed
        // until it is clear of every control whose height it shares.
        use crate::ui::hotbar::{RIGHT, TOP};
        let thumbs = thumbs_on_glass(aspect, scale);
        let mut belt = belt_scale(scale, true).min((aspect - DESKTOP_CORNER) / RIGHT);
        for _ in 0..8 {
            let top = -1.0 + (TOP + 1.0) * belt;
            let room = thumbs
                .iter()
                .filter(|t| t.y0 < top && t.x1 > -RIGHT * belt && t.x0 < RIGHT * belt)
                .map(|t| if t.centre_x() < 0.0 { -t.x1 } else { t.x0 } - PANEL_GAP)
                .filter(|room| *room > 0.0)
                .fold(f32::MAX, f32::min);
            if RIGHT * belt <= room {
                break;
            }
            belt = room / RIGHT;
        }
        return belt;
    }
    match gauge_panel(aspect, false) {
        (Some(at), anchor) => scale.min(desktop_bottom_fits(anchor.0, anchor.0 - at.x0)),
        (None, _) => scale.min((aspect - DESKTOP_CORNER) / crate::ui::hotbar::RIGHT),
    }
}

/// The top of everything that stands over the middle of the belt -- the
/// notice and the first minute's line -- before growing: what the chat,
/// which stands at the bottom-left, has to clear when it reaches across
/// the middle of a narrow window (`chat::placement`).
pub const CENTRE_TOP: f32 = FIRST_MINUTE_TOP + 0.012;

/// The thumb controls a phone draws, on the glass, as the default
/// arrangement places them at interface size `scale`: what the belt and
/// the chat keep clear of.
///
/// **The default arrangement, not the player's.** A player who drags a
/// button onto the belt has put it there; what this keeps from happening
/// is the game putting the belt under a button the player never moved.
/// And it is one answer for the drawing and the hit-test, because both
/// ask it rather than each reading the settings.
pub fn thumbs_on_glass(aspect: f32, scale: f32) -> Vec<Rect> {
    let height = 1000u32;
    let width = (aspect * height as f32).round().max(1.0) as u32;
    let size = crate::platform::Size { width, height };
    let layout = crate::platform::touch::Layout::for_arranging(size, crate::settings::TouchLayout::default(), scale);
    let to_len = |pixels: f32| pixels * 2.0 / height as f32;
    layout
        .others_than_the_stick()
        .into_iter()
        .chain(std::iter::once(layout.stick))
        .filter(|placed| placed.shown)
        .map(|placed| {
            let (cx, cy) = widgets::cursor_to_ui((placed.centre.0 as f64, placed.centre.1 as f64), (width, height), 1.0);
            let (hx, hy) = (to_len(placed.half.0), to_len(placed.half.1));
            Rect::new(cx - hx, cy - hy, cx + hx, cy + hy)
        })
        .collect()
}

/// Where the gauges' panel ends up on the glass at interface size
/// `scale`, grown the way the frame grows it -- for the chat, which has
/// to keep clear of it (`chat::placement`). `None` when the sheet hides it.
pub fn gauges_on_glass(aspect: f32, scale: f32, touch: bool) -> Option<Rect> {
    let (at, anchor) = gauge_panel(aspect, touch);
    let at = at?;
    let drawn = GaugesDrawn { range: 0..0, anchor, left: (!touch).then_some(at.x0) };
    let g = drawn.growth(scale);
    let grow = |x: f32, y: f32| (anchor.0 + (x - anchor.0) * g, anchor.1 + (y - anchor.1) * g);
    let (x0, y0) = grow(at.x0, at.y0);
    let (x1, y1) = grow(at.x1, at.y1);
    Some(Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)))
}

impl GaugesDrawn {
}

// ---- alarms ----

/// How fast a meter that is killing the player flashes, in flashes a
/// second. Two: fast enough to be seen from the corner of the eye while
/// fighting, slow enough not to read as a rendering fault.
const ALARM_HZ: f32 = 2.0;
const ALARM_FILL: [f32; 4] = [0.95, 0.12, 0.08, 0.45];
const ALARM_EDGE: [f32; 4] = [1.0, 0.25, 0.18, 1.0];

/// The tracks of the meters that are taking health right now.
///
/// **The one on the empty end, and only that one.** A meter at zero is the
/// reason the health bar is going down, and the complaint was that nothing
/// said which: "игрок не понимает от чего умирает". Hunger and thirst hurt
/// at empty, air at empty, and the temperature past either harm line
/// (`Comfort::Freezing`, `Comfort::Scorching`). A meter that is merely low
/// keeps its colour change -- that is the warning -- and does not flash,
/// because a warning that flashes is an alarm that has cried wolf.
fn hurting(nourishment: f32, breath: f32, body: BodyGauges) -> Vec<Rect> {
    use primitive_shared::body::Comfort;
    let band = |(y0, y1): (f32, f32)| Rect::new(BAR_LEFT, y0, BAR_LEFT + bar_width(), y1);
    let mut tracks = Vec::new();
    if nourishment.is_finite() && nourishment <= 0.0 {
        tracks.push(band(band_below(1)));
    }
    if body.hydration.is_finite() && body.hydration <= 0.0 {
        tracks.push(band(band_above(0)));
    }
    if breath.is_finite() && breath <= 0.0 {
        tracks.push(band(band_above(1)));
    }
    if matches!(Comfort::of(body.temperature_c), Comfort::Freezing | Comfort::Scorching) {
        tracks.push(band(band_above(3)));
    }
    tracks
}

/// Whether any meter is flashing, which is a reason to rebuild the
/// interface every frame: the flash has no event behind it.
pub fn alarming(nourishment: f32, breath: f32, body: BodyGauges) -> bool {
    !hurting(nourishment, breath, body).is_empty()
}

/// Flashes every meter in [`hurting`], over the meter's own track.
///
/// **Inside the track, never around it**: a border grown outward would
/// cross into the band next to it, and the gauges are tested never to
/// touch. The flash is a red wash over the track and the track's own edge
/// redrawn red, both fading in and out on one clock, so two meters that are
/// both killing the player flash together rather than chasing each other.
fn alarms(painter: &mut Painter, nourishment: f32, breath: f32, body: BodyGauges, now: std::time::Instant) {
    let tracks = hurting(nourishment, breath, body);
    if tracks.is_empty() {
        return;
    }
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let since = now.saturating_duration_since(*EPOCH.get_or_init(|| now)).as_secs_f32();
    let pulse = 0.5 - 0.5 * (since * ALARM_HZ * std::f32::consts::TAU).cos();
    let dim = |c: [f32; 4]| [c[0], c[1], c[2], c[3] * pulse];
    for track in tracks {
        painter.quad(track, dim(ALARM_FILL));
        painter.border(track, BAR_EDGE_WIDTH, dim(ALARM_EDGE));
    }
}

// ---- notice ----
//
// The server refuses things: a placement with nothing in hand, a recipe
// that cannot be made, a throw the world has no room for. Those all used
// to go to stderr, which on a released build is a console nobody has
// open -- so the game simply did nothing and never said why.

/// How long a notice stays up, and how much of that is spent fading.
pub const NOTICE_SECONDS: f32 = 3.0;
pub const NOTICE_FADE_SECONDS: f32 = 0.6;

const NOTICE_SCALE: f32 = 0.86;
/// Half the height of the plate a notice is printed on.
const NOTICE_HALF_HEIGHT: f32 = (widgets::cell_height(NOTICE_SCALE) + 0.026) / 2.0;
/// Air between the top of the gauges and the bottom of that plate.
const NOTICE_CLEARANCE: f32 = 0.024;

/// Above the gauges, below the middle of the screen: in view without
/// sitting over the crosshair.
///
/// **Derived from the top of the stack rather than chosen**, and that
/// is a fix. It used to be `BAR_Y + 0.13` -- a number picked by eye
/// when there was one strip above the health gauge and never revisited
/// when there were three. Measured against what is drawn today, the
/// plate's lower edge sat seventeen thousandths *below* the top strip, so
/// a refusal while a player was cold was printed across the temperature
/// scale. The guard test did not catch it because all it knew was that
/// the notice had to be above the hotbar and below the crosshair, and
/// it was both.
///
/// **Over the belt again**, now that the gauges are a panel beside it
/// (`gauge_panel`): what stands between the belt and the crosshair is
/// this and the first minute's line, and nothing else.
const NOTICE_Y: f32 = crate::ui::hotbar::TOP + NOTICE_CLEARANCE + NOTICE_HALF_HEIGHT;
const NOTICE_BG: [f32; 4] = [0.10, 0.04, 0.05, 0.88];
const NOTICE_EDGE: [f32; 4] = [0.85, 0.35, 0.30, 0.95];

fn notice(painter: &mut Painter, text: &str, fade: f32) {
    let fade = fade.clamp(0.0, 1.0);
    if fade <= 0.0 || text.is_empty() {
        return;
    }
    let dim = |c: [f32; 4]| [c[0], c[1], c[2], c[3] * fade];

    let width = widgets::ink_width(text, NOTICE_SCALE);
    let rect = Rect::centred(0.0, NOTICE_Y, width + 0.048, NOTICE_HALF_HEIGHT * 2.0);
    painter.quad(rect, dim(NOTICE_BG));
    painter.border(rect, 0.0025, dim(NOTICE_EDGE));
    painter.text(
        text,
        -width / 2.0,
        rect.centre_y() + widgets::cell_height(NOTICE_SCALE) / 2.0 - 0.004,
        NOTICE_SCALE,
        dim(widgets::ink::text()),
    );
}

/// One line for the log, on the first real window of a phone: what the
/// things a player squints at and presses come to in dp there -- a square
/// of the pack, a row of the recipe book, a square of the belt and the
/// thickness of a meter.
///
/// **A number off the device beats a picture of one.** The pictures in
/// `ui::snapshot` are laid out exactly as the game lays them out, but on a
/// density the harness is told; this is the density the phone reports,
/// printed where `adb logcat` reads it, with nobody needing to tap.
pub fn phone_sizes_line(aspect: f32, scale: f32) -> String {
    let layout = widgets::Layout::for_screen(aspect, scale);
    crate::ui::inventory_screen::lay_out_for(layout);
    let dp = |units: f32| layout.dp(units).unwrap_or(f32::NAN);
    let square = dp(crate::ui::inventory_screen::slot_rect(0).width() * crate::ui::inventory_screen::grow_by(layout));
    let row = dp(crate::ui::recipe_book::row_height() * crate::ui::journal::growth_for(layout));
    let belt = dp(crate::ui::hotbar::SLOT * belt_growth(aspect, scale, layout.is_touch()));
    let strip = match gauge_panel(aspect, layout.is_touch()) {
        (Some(at), anchor) => {
            let drawn = GaugesDrawn { range: 0..0, anchor, left: (!layout.is_touch()).then_some(at.x0) };
            dp(STAMINA_HEIGHT * drawn.growth(scale))
        }
        (None, _) => f32::NAN,
    };
    format!(
        "[touch] at {:.0} dp a unit: pack square {square:.0} dp, book row {row:.0} dp, belt square {belt:.0} dp, meter {strip:.1} dp thick",
        layout.unit_dp().unwrap_or(f32::NAN),
    )
}

#[cfg(test)]
#[path = "hud_tests.rs"]
mod tests;


