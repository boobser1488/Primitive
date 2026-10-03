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
use crate::ui::widgets::{self, Painter, Piece, Rect};

// ---- health bar ----
//
// Built around one idea, which solves a problem twenty separate
// hearts do not. Its bar is a single notched gauge lying across the
// top of the hotbar with the exact figure written in a well at the end
// of it, so it answers two different questions at once: the fill
// answers "how bad is it" without being read, and the number answers
// "how much exactly" when that matters. Neither requires counting
// icons.
//
// The notches are the part worth copying. An unbroken strip is hard to
// judge -- half and two thirds look much the same at this size -- and
// discrete segments turn it back into something countable at a glance
// without spending twenty icons' worth of screen.

/// Segments the gauge is divided into.
const SEGMENTS: usize = 10;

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

/// Left edge of every gauge: inside the panel, past the column of marks
/// that labels each meter (`band_icon`).
const BAR_LEFT: f32 = PANEL_LEFT + PANEL_PAD + ICON_SIZE + ICON_GAP;

/// The right edge of the panel: the meters, and room after the health
/// gauge for the two marks a wounded body carries (`wound_marks`).
const PANEL_RIGHT: f32 = BAR_LEFT + BAR_WIDTH + 2.0 * (ICON_GAP + ICON_SIZE) + PANEL_PAD;

const BAR_HEIGHT: f32 = 0.034;
/// Gap between segments, as a fraction of one segment's pitch.
const SEGMENT_GAP: f32 = 0.16;
/// Air between the marked part of a meter and the well at its end.
const READOUT_GAP: f32 = 0.020;

/// The column at the right-hand end of the stack that the figures live
/// in, and which no meter marks itself in.
///
/// **A fixed reserve rather than the width of today's number.** The
/// figure is written from the left edge of this column, so measuring
/// the string and right-aligning it instead would move the number every
/// time health crossed from 9 to 10 -- a heads-up display that twitches
/// when you are hurt, which is the one moment it has to be still.
///
/// Wide enough for `20/20` at the readout's own scale with room to
/// breathe either side, and *checked* rather than trusted: see
/// `the_room_kept_for_the_readout_actually_holds_it`. A server with a
/// larger maximum no longer has spare width to run into -- the stack
/// ends at the end of the hotbar -- so its figure is lettered smaller
/// instead, once, against the widest string that maximum can produce.
///
/// A thousandth wider since the font went to sixteen by sixteen: the
/// advance is what it was, but the blank column a measurement leaves off
/// the last letter is a new font pixel now, three fifths of an old one,
/// so `20/20` measures 0.1223 where it measured 0.1206 -- and the room was
/// 0.122.
const READOUT_RESERVE: f32 = 0.135;

/// Air inside a well, left and right of the figure.
const READOUT_PAD: f32 = 0.006;

/// ...and above and below it.
///
/// Small, and it has to be. The degrees are written on a strip only
/// `STAMINA_HEIGHT` tall, so their well stands proud of it and eats
/// into the gap to the next strip; a generous pad here is the
/// temperature reading drawn on the breath meter. See
/// `a_figure_stays_inside_the_gap_around_its_strip`.
const WELL_PAD: f32 = 0.002;

/// Left edge of that column, which is also where every meter's own
/// marks stop.
const READOUT_LEFT: f32 = BAR_LEFT + BAR_WIDTH - READOUT_RESERVE;

/// How much of the width a meter's marks get: everything but the
/// readout column and the air before it.
const METER_SPAN: f32 = BAR_WIDTH - READOUT_RESERVE - READOUT_GAP;

/// The ground a figure is printed on.
///
/// **Opaque, and that is the whole reason it exists.** The figures used
/// to be written over the world with a one-pixel drop shadow, which is
/// what [`widgets::Painter::label_in_two_tones`] does for thumb
/// controls -- and that argument holds for *large* marks at 3:1, not
/// for a five-character number at 4.5:1. Measured on the composite: the
/// pale glyphs over snow come to 1.06:1 and the shadow is doing all of
/// the work, which is the trick working; what the trick cannot do is
/// the middle of the range, where neither stroke is far from the world.
/// Over grass the better of the two is 3.96:1 and over a mid-tone stone
/// it bottoms out at about 3.4:1 -- both short of the floor, and both
/// in the colours a player actually stands on.
///
/// A solid plate measures 9.63:1 whatever is behind it. The same colour
/// as the track, so on the health gauge it is invisible: it is the
/// recess the segments already sit in, merely not letting the world
/// through. See
/// `a_figure_is_printed_on_something_it_can_be_read_on`.
const READOUT_WELL: [f32; 4] = [0.05, 0.05, 0.06, 1.0];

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
// ...and the readout column cannot be allowed to eat the meter.
const _: () = assert!(METER_SPAN > BAR_WIDTH / 2.0);
/// Where the health gauge sits, and with it everything else here.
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

/// The recess the segments sit in.
const BAR_TRACK: [f32; 4] = [0.05, 0.05, 0.06, 0.88];
const BAR_EDGE: [f32; 4] = [0.55, 0.50, 0.42, 0.95];
/// An unfilled segment: present, but clearly spent.
const SEGMENT_EMPTY: [f32; 4] = [0.13, 0.11, 0.11, 0.90];
/// A highlight along the top of a filled segment.
const SEGMENT_GLOSS: [f32; 4] = [1.0, 1.0, 1.0, 0.18];
/// Air left: a pale cyan, near enough white to read as a bubble and far
/// enough from [`WATER_FILL`] that the two strips cannot be swapped.
///
/// It used to say "blue, because it is the one gauge that is about
/// water, and nothing else on this screen is that colour" -- which was
/// true of a HUD with three meters on it and stopped being true without
/// anybody editing the line. The thirst bar arrived in the same blue,
/// directly under it.
pub const BREATH_FILL: [f32; 4] = [0.60, 0.92, 0.98, 0.95];
/// The ghost of health just lost, drained away over a moment.
const BAR_RECENT: [f32; 4] = [0.95, 0.83, 0.30, 0.80];

const HEALTH_TEXT_SCALE: f32 = 0.80;
const HEALTH_TEXT: [f32; 4] = [0.94, 0.92, 0.86, 1.0];

/// Writes a figure into the well at the right-hand end of a meter.
///
/// One function for both readings, for the reason `band_above` and
/// `band_below` are one function each: the two figures have to sit in
/// the same column, and two pieces of code spelling out the same left
/// margin are two chances for it to stop being the same. Both used to
/// write out `track.x1 + READOUT_GAP` and a baseline of their own, and
/// they agreed only because the two tracks happened to end at the same
/// x -- which they no longer would if one meter were ever shortened.
///
/// `widest` is the longest string this reading can ever produce, and
/// the size is fitted to *that* rather than to `label`. Fitting the
/// label itself would letter `9/20` bigger than `10/20` and the number
/// would change size as the player was hurt -- the same twitch
/// [`READOUT_RESERVE`] exists to prevent, arriving by the other door.
fn readout(painter: &mut Painter, track: Rect, wanted: f32, widest: &str, label: &str) {
    let scale = widgets::fitted_scale(
        widest,
        wanted,
        READOUT_RESERVE - 2.0 * READOUT_PAD,
        // Half rather than `widgets`' two thirds: this is a number, not
        // a word, and a small number is still readable where a small
        // label has stopped being one. It only bites on a server whose
        // maximum health runs to three digits.
        0.5,
    );
    // Centred on the cap height, not the cell: two of the nine rows are
    // descender space, empty in every string that reaches here, and
    // counting them sits the figure visibly low in its well.
    let cap = widgets::PIXEL * scale * crate::engine::font::CAP_HEIGHT as f32;
    // As tall as the meter it belongs to, and taller only where that is
    // not enough. On the health gauge the writing is a shade shorter
    // than the track: a well sized to the writing alone would lay its
    // hairline four ten-thousandths inside the track's own -- no
    // doubled edge at any pixel density anyone has, but a rectangle
    // that is *almost* the track, which is the near-miss that becomes a
    // visible one the first time either number is touched. Taking the
    // larger makes them the same rectangle by construction. The
    // temperature strip is the other case: too thin for its own
    // degrees, so that well stands proud of it.
    let centre_y = track.centre_y();
    let half = (cap / 2.0 + WELL_PAD).max(track.height().abs() / 2.0);
    let well = Rect::new(
        READOUT_LEFT,
        centre_y - half,
        READOUT_LEFT + READOUT_RESERVE,
        centre_y + half,
    );
    painter.track(well, READOUT_WELL);
    // The same hairline every track carries, so the well reads as one
    // more piece of the same instrument rather than as a black sticker
    // laid over it. Without this the degrees -- whose well stands proud
    // of the strip it belongs to -- looked like a label from a
    // different program.
    painter.border(well, BAR_EDGE_WIDTH, BAR_EDGE);
    painter.text(
        label,
        well.x0 + READOUT_PAD,
        centre_y + cap / 2.0,
        scale,
        HEALTH_TEXT,
    );
}

// ---- stamina ----
//
// A plain strip under the health gauge rather than a second notched
// bar. Stamina is continuous and nobody needs to read an exact figure
// off it -- what matters is whether there is any left, and the eye gets
// that from a length. Making it look different from health is also the
// point: two identical gauges side by side get confused for each other.

const STAMINA_HEIGHT: f32 = 0.014;
const STAMINA_GAP: f32 = 0.010;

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
// Bands are numbered outward from the health gauge: band 0 is the first
// strip on that side, band 1 the next, and so on. The test below asserts
// that nothing lands on the hotbar and that no two strips overlap.

/// The strip `n` places *below* the health gauge, going down.
const fn band_below(n: usize) -> (f32, f32) {
    let top = BAR_Y - STAMINA_GAP - (n as f32) * (STAMINA_HEIGHT + STAMINA_GAP);
    (top - STAMINA_HEIGHT, top)
}

/// ...and `n` places *above* it, going up.
const fn band_above(n: usize) -> (f32, f32) {
    let bottom = BAR_Y + BAR_HEIGHT + STAMINA_GAP + (n as f32) * (STAMINA_HEIGHT + STAMINA_GAP);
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

/// How many strips hang under the health gauge.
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
/// and a drop of water, sixteen by sixteen (`tools/draw_vital_icons.py`).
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

/// The seven meters, **in the order they are stacked on screen**, top
/// first.
///
/// The order is a fact about the layout -- `band_above(2)` down to
/// `band_below(1)` -- and it is written out here because the pause
/// screen prints this list and a player reading it has to be able to
/// lay it against what they can see. A legend in a different order from
/// the thing it explains is worse than no legend at all.
pub const GAUGE_LEGEND: &[Gauge] = &[
    Gauge { icon: ICON_WARMTH, name: crate::ui::lang::Msg::GaugeWarmth, ink: WARMING_FILL, picture: None },
    Gauge { icon: ICON_REST, name: crate::ui::lang::Msg::GaugeRest, ink: RESTED_FILL, picture: None },
    Gauge { icon: ICON_AIR, name: crate::ui::lang::Msg::GaugeAir, ink: BREATH_FILL, picture: None },
    Gauge { icon: ICON_WATER, name: crate::ui::lang::Msg::GaugeWater, ink: WATER_FILL, picture: PICTURE_WATER },
    Gauge { icon: ICON_HEALTH, name: crate::ui::lang::Msg::GaugeHealth, ink: HEALTH_FILL, picture: None },
    Gauge { icon: ICON_STAMINA, name: crate::ui::lang::Msg::GaugeStamina, ink: STAMINA_FILL, picture: None },
    Gauge { icon: ICON_FOOD, name: crate::ui::lang::Msg::GaugeFood, ink: FED_FILL, picture: PICTURE_FOOD },
];

/// How tall -- and wide -- a mark beside a meter is drawn.
///
/// The pitch of the thin strips, less a hair. Any larger and the mark on
/// one strip touches the mark on the next: they are stacked at
/// `STAMINA_HEIGHT + STAMINA_GAP` and each is centred on its own strip.
const ICON_SIZE: f32 = 0.022;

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
fn band_icon(painter: &mut Painter, track: Rect, icon: Icon, ink: [f32; 4]) {
    band_mark(painter, track, icon, None, ink);
}

/// ...or its picture, for the two meters that have one (`PICTURE_FOOD`,
/// `PICTURE_WATER`). In the meter's own colours rather than the strip's:
/// a stomach is pink and a drop is blue whatever the strip is saying,
/// and the strip beside it is where "running low" is said.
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
/// to the right of the health bar.
///
/// **Two marks, and only while they are true.** The mannequin in the pack
/// is where a player reads their wounds; out in the world the question is
/// only "is something happening to me that I have to stop" -- a cut that
/// bleeds, a bone that slows the walk or the swing. A bruise, a light burn
/// and a dressed cut are none of those, and a HUD that marked every one of
/// them would be a HUD a player learns to ignore before the mark that
/// matters arrives.
///
/// To the *right* of the bar because its left is the column of meter marks,
/// and a mark for a state drawn in the column of marks for meters would be
/// read as the label of a meter that is not there.
pub fn wound_marks(painter: &mut Painter, injuries: &primitive_shared::injury::Injuries) {
    let y = BAR_Y + BAR_HEIGHT / 2.0;
    let mut x = BAR_LEFT + BAR_WIDTH + ICON_GAP + ICON_SIZE / 2.0;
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
        let (w, h) = (GAUGE_PANEL.width(), GAUGE_PANEL.height());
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

/// The fill colour at a given fraction of full health.
///
/// Green through amber to red. The colour is the part a player reads
/// without looking directly at the bar, so it has to carry the warning
/// on its own -- a bar that is only ever red tells you nothing until it
/// is nearly empty.
/// What a full health gauge looks like: the top of [`fill_colour`]'s
/// ramp, written down so the pause screen's key and the health page can
/// print the same green the bar prints.
///
/// It is a *sample* of the ramp rather than its source, and that is the
/// honest shape for it: health is the one meter whose colour is a
/// reading rather than a name, so anything that shows health outside
/// the bar has to pick a point on the ramp to stand for it, and "full"
/// is the only point that is not arbitrary. There is a test that the
/// two have not drifted.
pub const HEALTH_FILL: [f32; 4] = [0.30, 0.78, 0.32, 1.0];

fn fill_colour(fraction: f32) -> [f32; 4] {
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.5 {
        // Green to amber over the top half.
        let t = (1.0 - f) * 2.0;
        [0.30 + 0.65 * t, 0.78 - 0.10 * t, 0.32 - 0.20 * t, 1.0]
    } else {
        // Amber to red over the bottom half.
        let t = 1.0 - f * 2.0;
        [0.95, 0.68 - 0.52 * t, 0.12 - 0.02 * t, 1.0]
    }
}

/// Draws the health bar.
///
/// `recent` is a value that lags `current` downward, so a hit leaves a
/// bright strip that drains away over the next moment. It is what makes
/// damage legible: the bar shrinking by a tenth is easy to miss, the
/// strip draining is not.
#[cfg(test)]
pub fn health_bar(painter: &mut Painter, current: f32, max: f32, recent: f32) {
    health_bar_in(painter, current, max, recent, None);
}

/// The health bar, its well written in `words`' language as a state
/// ("hurt", "dying") rather than as a figure, unless `words` is `None`.
pub fn health_bar_in(
    painter: &mut Painter,
    current: f32,
    max: f32,
    recent: f32,
    words: Option<crate::ui::lang::Language>,
) {
    // These three numbers come off the wire, so none of them is this
    // module's to trust. A NaN in particular is not merely ugly: it
    // makes `clamp` panic, so a malformed `Health` message would take
    // the client down rather than draw a wrong bar.
    let max = if max.is_finite() && max > 0.0 { max } else { 1.0 };
    let current = if current.is_finite() {
        current.clamp(0.0, max)
    } else {
        0.0
    };
    let recent = if recent.is_finite() {
        recent.clamp(current, max)
    } else {
        current
    };

    let track = Rect::new(
        BAR_LEFT,
        BAR_Y,
        BAR_LEFT + BAR_WIDTH,
        BAR_Y + BAR_HEIGHT,
    );
    painter.track(track, BAR_TRACK);
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    // **The one mark that keeps the pale ink**, and health is the
    // reason the rule is worth stating: the other six are strips that
    // look alike, so their marks are inked to tell them apart. This one
    // is notched, carries a figure in a well and already runs green to
    // red as it drains -- it is the most distinguishable object on the
    // HUD before a mark is drawn at all. A heart that changed colour
    // with the bar under it would be the same fact drawn a third time,
    // and a heart fixed at full green would say "well" over an orange
    // gauge. Neutral is the only thing it can honestly be.
    band_icon(painter, track, ICON_HEALTH, ICON_INK);

    // How much health each segment stands for, and how full each one is.
    //
    // Over `METER_SPAN` rather than the whole track: the last stretch of
    // it is the readout column, and notches drawn under a figure are
    // notches nobody can count.
    let per_segment = max / SEGMENTS as f32;
    let pitch = METER_SPAN / SEGMENTS as f32;
    let gap = pitch * SEGMENT_GAP;
    let inset = 0.004;
    let colour = fill_colour(current / max);

    for index in 0..SEGMENTS {
        let x0 = track.x0 + pitch * index as f32 + gap / 2.0;
        let x1 = x0 + pitch - gap;
        let cell = Rect::new(x0, track.y0 + inset, x1, track.y1 - inset);
        painter.quad(cell, SEGMENT_EMPTY);

        let floor = index as f32 * per_segment;
        // A partly-drained segment is drawn partly filled rather than
        // rounded off, or the last point of health vanishes a whole
        // segment early.
        let filled = ((current - floor) / per_segment).clamp(0.0, 1.0);
        let ghost = ((recent - floor) / per_segment).clamp(0.0, 1.0);

        if ghost > filled {
            painter.quad(
                Rect::new(
                    cell.x0 + (cell.x1 - cell.x0) * filled,
                    cell.y0,
                    cell.x0 + (cell.x1 - cell.x0) * ghost,
                    cell.y1,
                ),
                BAR_RECENT,
            );
        }
        if filled > 0.0 {
            let lit = Rect::new(
                cell.x0,
                cell.y0,
                cell.x0 + (cell.x1 - cell.x0) * filled,
                cell.y1,
            );
            painter.quad(lit, colour);
            painter.quad(
                Rect::new(lit.x0, lit.y1 - (lit.y1 - lit.y0) * 0.34, lit.x1, lit.y1),
                SEGMENT_GLOSS,
            );
        }
    }

    // The exact figure, in the well at the end of the track rather than
    // over the segments: there it would have to fight whatever colour
    // they are, and they are every colour between green and red.
    //
    // **Or the state, in a word**, which is what the game says unless the
    // numbers were asked for (`ui::words`): "20/20" is a gauge on a
    // machine, and a body knows it is hurt, not that it has fourteen
    // points of twenty. The short forms (`words::health_short`), no wider
    // than the figure was, and fitted against the longest of the four in
    // this language so the writing does not change size as the state does.
    let maximum = max.round() as i32;
    match words {
        Some(language) => {
            use crate::ui::lang::Msg;
            let widest = [Msg::HudWhole, Msg::HudHurt, Msg::HudBadlyHurt, Msg::HudDying]
                .into_iter()
                .map(|msg| language.text(msg))
                .max_by_key(|text| text.chars().count())
                .unwrap_or("");
            let label = language.text(crate::ui::words::health_short(current / max));
            readout(painter, track, HEALTH_TEXT_SCALE, widest, label);
        }
        None => {
            let label = format!("{}/{}", current.ceil() as i32, maximum);
            readout(painter, track, HEALTH_TEXT_SCALE, widest_reading(maximum), &label);
        }
    }
}

/// The longest string `{current}/{max}` can come to at this maximum.
///
/// Returned as nines of the right *length*, which is all the fitting
/// reads: every glyph in this font is one cell wide, so a string's
/// width is its character count and nothing else. The obvious
/// `format!("{max}/{max}")` would be a heap allocation per frame in a
/// function that runs every frame to ask a question about a length --
/// the same reason `build_into` is handed a `Vec` to refill rather than
/// making one.
fn widest_reading(maximum: i32) -> &'static str {
    const NINES: &str = "99999999999999999999999";
    // `ilog10` is undefined at zero, and a server may well send one:
    // `max` is only guaranteed finite and positive, and anything under
    // a half rounds to nothing here.
    let digits = if maximum <= 0 {
        1
    } else {
        maximum.ilog10() as usize + 1
    };
    &NINES[..(2 * digits + 1).min(NINES.len())]
}

/// Draws the stamina strip, directly under the health gauge.
pub fn stamina_bar(painter: &mut Painter, fraction: f32, exhausted: bool) {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fill = if exhausted { STAMINA_SPENT } else { STAMINA_FILL };
    let (y0, y1) = band_below(0);
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + BAR_WIDTH, y1);
    painter.track(track, STAMINA_TRACK);

    if fraction > 0.0 {
        painter.quad(
            Rect::new(
                track.x0,
                track.y0,
                track.x0 + BAR_WIDTH * fraction,
                track.y1,
            ),
            fill,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_icon(painter, track, ICON_STAMINA, fill);
}

/// Draws the breath meter, above the health gauge.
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
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + BAR_WIDTH, y1);
    painter.track(track, STAMINA_TRACK);
    if fraction > 0.0 {
        painter.quad(
            Rect::new(track.x0, track.y0, track.x0 + BAR_WIDTH * fraction, track.y1),
            BREATH_FILL,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_icon(painter, track, ICON_AIR, BREATH_FILL);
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
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + BAR_WIDTH, y1);
    painter.track(track, STAMINA_TRACK);

    if fraction > 0.0 {
        painter.quad(
            Rect::new(track.x0, track.y0, track.x0 + BAR_WIDTH * fraction, track.y1),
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

/// Draws the water bar, **above** the health gauge.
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
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + BAR_WIDTH, y1);
    painter.track(track, STAMINA_TRACK);
    if fraction > 0.0 {
        painter.quad(
            Rect::new(track.x0, track.y0, track.x0 + BAR_WIDTH * fraction, track.y1),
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
    let track = Rect::new(BAR_LEFT, y0, BAR_LEFT + BAR_WIDTH, y1);
    painter.track(track, STAMINA_TRACK);
    if left > 0.0 {
        painter.quad(
            Rect::new(track.x0, track.y0, track.x0 + BAR_WIDTH * left, track.y1),
            fill,
        );
    }
    painter.border(track, BAR_EDGE_WIDTH, BAR_EDGE);
    band_icon(painter, track, ICON_REST, fill);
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
        (BAR_LEFT, BAR_LEFT + BAR_WIDTH - 2.0 * cell),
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
pub fn sky_hint(painter: &mut Painter, text: &str) {
    let ink = widgets::ink_width(text, SKY_HINT_SCALE);
    let cap = widgets::cell_height(SKY_HINT_SCALE);
    painter.quad(
        Rect::new(-ink / 2.0 - 0.014, SKY_HINT_TOP - cap - 0.004, ink / 2.0 + 0.014, SKY_HINT_TOP + 0.012),
        SAIL_DIAL_BG,
    );
    painter.text_centred(text, 0.0, SKY_HINT_TOP, SKY_HINT_SCALE, widgets::ink::text());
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
pub fn first_minute_line(painter: &mut Painter, text: &str) {
    let ink = widgets::ink_width(text, FIRST_MINUTE_SCALE);
    let cell = widgets::cell_height(FIRST_MINUTE_SCALE);
    painter.quad(
        Rect::new(-ink / 2.0 - 0.014, FIRST_MINUTE_TOP - cell - 0.004, ink / 2.0 + 0.014, FIRST_MINUTE_TOP + 0.012),
        SAIL_DIAL_BG,
    );
    painter.text_centred(text, 0.0, FIRST_MINUTE_TOP, FIRST_MINUTE_SCALE, widgets::ink::text());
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
const EDGE_IDLE: [f32; 4] = [0.52, 0.52, 0.50, 0.92];
/// ...and under a thumb: the bright tier.
const EDGE_PRESSED: [f32; 4] = [0.97, 0.96, 0.90, 1.0];

/// The face of a thumb control, and of the ring a thumb lands in.
///
/// A grey rather than the stone's warm brown, because these sit on the
/// world rather than on a panel and a brown wash over grass reads as
/// dirt on the glass. The alpha is the point: about a third, so the
/// picture gives the control a face and a grain while the ground stays
/// visible through it -- see the note in `touch_controls`.
const CONTROL_FACE: [f32; 4] = [0.30, 0.30, 0.32, 0.36];
/// ...and while it is held: brighter, and a good deal less see-through,
/// because a held control is one a finger is already covering.
const CONTROL_FACE_DOWN: [f32; 4] = [0.60, 0.59, 0.55, 0.58];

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
/// ## Why the stick ring is where the layout says and not where the
/// thumb is
///
/// The stick centres itself on wherever the thumb landed, so drawing it
/// under the thumb would mean drawing a ring that jumps around the
/// screen. The painted ring is a *reminder of where to put a thumb*,
/// not a picture of the stick's state, and a reminder that stays still
/// is the only kind worth having.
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

/// The wind-up, or the strain: `winding` is the rod being drawn back (0..1),
/// `strain` is a fish on the line (0..1). Nothing is drawn when both are
/// `None`, which is nearly always.
pub fn line_gauge(painter: &mut Painter, winding: Option<f32>, strain: Option<f32>) {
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
}

pub fn touch_controls(
    painter: &mut Painter,
    layout: &crate::platform::touch::Layout,
    held: impl Fn(crate::platform::touch::Slot) -> bool,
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
        let ring = box_of(&layout.stick, to_ui, to_len);
        // The recess a thumb is meant to land in, out of the same
        // pictures the pack's wells are cut from. See `CONTROL_FACE`.
        let _ = painter.nine(ring, crate::ui::widgets::Piece::Well, CONTROL_FACE, None);
        painter.hairline_frame(
            ring,
            to_len(layout.stick.radius()) * 0.05,
            EDGE_DARK,
            EDGE_IDLE,
        );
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
        // The board a thumb presses, out of the interface's own
        // pictures -- and the *pressed* board while it is held.
        //
        // **This was nothing at all**, and a photograph of the game on a
        // phone is what said so: SHIFT, JUMP, PACK and MAP were four
        // empty rectangles with a hairline round them, beside a belt and
        // a pack made of tanned hide and cut cells. The reply to "the
        // skin has not been applied to the touch layer" is not a second
        // set of pictures; it is these controls going through the same
        // ones as everything else.
        //
        // **Faint, and that is the argument above kept rather than
        // abandoned**: every pixel of a control is a pixel of the world
        // a player cannot see past. The picture is drawn at about a
        // third, so the button has a face and a grain and still shows
        // the ground through it -- and the held one is both a different
        // picture and a stronger one, because the only feedback a finger
        // gets is from the part of the button it is not covering.
        let _ = painter.nine(
            rect,
            if down {
                crate::ui::widgets::Piece::ButtonDown
            } else {
                crate::ui::widgets::Piece::Button
            },
            if down { CONTROL_FACE_DOWN } else { CONTROL_FACE },
            None,
        );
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
            if down { EDGE_PRESSED } else { EDGE_IDLE },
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
}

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
    health: f32,
    max_health: f32,
    recent_health: f32,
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
    let unhurt = max_health.is_finite()
        && max_health > 0.0
        && health.is_finite()
        && health >= max_health
        // The strip left behind by a hit drains after the bar has
        // already refilled, and it is the part a player actually sees.
        && (!recent_health.is_finite() || recent_health <= health);

    !unhurt
        || !full(stamina)
        || exhausted
        || !full(breath)
        || !full(nourishment)
        || !full(body.hydration)
        || temperature_is_worth_showing(body.temperature_c)
        // ...and a wound that is doing something: the marks beside the
        // health bar would otherwise fade out with the gauges while a cut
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
    health: f32,
    max_health: f32,
    recent_health: f32,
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
        health,
        max_health,
        recent_health,
        stamina,
        exhausted,
        breath,
        nourishment,
        body,
        inventory,
        notice,
        None,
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
    health: f32,
    max_health: f32,
    recent_health: f32,
    stamina: f32,
    exhausted: bool,
    breath: f32,
    nourishment: f32,
    body: BodyGauges,
    inventory: &Inventory,
    notice: Option<(&str, f32)>,
    // The health well in words, in this language (`ui::words::health`);
    // `None` is the figure, for the player who asked for numbers.
    health_words: Option<crate::ui::lang::Language>,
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
            health,
            max_health,
            recent_health,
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
        // The belt's own backdrop, so the two blocks read as one
        // interface: the same picture, the same tint, the same tiling.
        if !painter.nine(GAUGE_PANEL, widgets::Piece::Panel, crate::ui::hotbar::BACKDROP, Some(widgets::FIELD_TILE)) {
            painter.quad(GAUGE_PANEL, crate::ui::hotbar::BACKDROP);
        }
        health_bar_in(&mut painter, health, max_health, recent_health, health_words);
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
    pub fn growth(&self, scale: f32) -> f32 {
        match self.left {
            Some(x0) => {
                let room = self.anchor.0 - x0;
                let most = (self.anchor.0 - crate::ui::hotbar::RIGHT * scale - PANEL_GAP) / room;
                scale.min(most).max(0.5)
            }
            None => scale,
        }
    }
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
    let band = |(y0, y1): (f32, f32)| Rect::new(BAR_LEFT, y0, BAR_LEFT + BAR_WIDTH, y1);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// [`super::build_into`], with the gauges put back where they are
    /// authored (`GAUGE_PANEL`).
    ///
    /// **Most of these tests are about the stack's own layout** -- strips
    /// inside the panel, marks in their column, the notice above the belt
    /// -- and were written against the authored rectangle. Where the panel
    /// then stands on the glass is `gauge_panel`'s business and has tests
    /// of its own; moving it into the desktop's corner must not be what
    /// turns twenty layout tests red. Shadowing the glob import keeps every
    /// call site as it was.
    #[allow(clippy::too_many_arguments)]
    fn build_into(
        font: FontAtlas,
        health: f32,
        max_health: f32,
        recent_health: f32,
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
        let drawn = super::build_into(
            font, health, max_health, recent_health, stamina, exhausted, breath, nourishment, body, inventory,
            notice, None, attention, now, aspect, out,
        );
        if let (Some(at), _) = gauge_panel(aspect, widgets::touch_layout()) {
            let (dx, dy) = (GAUGE_PANEL.x0 - at.x0, GAUGE_PANEL.y0 - at.y0);
            for v in &mut out[drawn.range.clone()] {
                v.position[0] += dx;
                v.position[1] += dy;
            }
        }
        drawn
    }
    use primitive_shared::types::BLOCK_STONE;

    #[test]
    fn a_player_is_told_when_the_heat_turns_and_not_every_time_it_wavers() {
        use crate::ui::lang::{Language, Msg};
        use primitive_shared::body::Comfort::*;
        use std::time::{Duration, Instant};

        // The crossings that ask something, and the ones that do not.
        assert_eq!(heat_notice(Comfortable, Warm), Some(Msg::HeatRising));
        assert_eq!(heat_notice(Warm, Scorching), Some(Msg::HeatStroke));
        assert_eq!(heat_notice(Comfortable, Scorching), Some(Msg::HeatStroke));
        assert_eq!(heat_notice(Warm, Comfortable), Some(Msg::HeatEased));
        assert_eq!(heat_notice(Scorching, Comfortable), Some(Msg::HeatEased));
        assert_eq!(
            heat_notice(Scorching, Warm),
            None,
            "easing from heatstroke said 'too hot' again, which reads as worse"
        );
        assert_eq!(heat_notice(Warm, Warm), None);
        for (was, now) in [(Comfortable, Cold), (Cold, Freezing), (Freezing, Cold), (Cold, Comfortable)] {
            assert_eq!(heat_notice(was, now), None, "the cold talked: {was:?} -> {now:?}");
        }

        // A body sitting on the line at the edge of a tree's shade.
        let language = Language::English;
        let said = Instant::now();
        let showing = (language.text(Msg::HeatRising).to_string(), said);
        let moments_later = said + Duration::from_secs(5);
        let a_while_later = said + Duration::from_secs_f32(HEAT_NOTICE_QUIET_SECS + 1.0);
        assert!(
            !heat_notice_allowed(Msg::HeatEased, Some(&showing), language, moments_later),
            "a body wavering on the line made the strip chatter"
        );
        assert!(
            heat_notice_allowed(Msg::HeatStroke, Some(&showing), language, moments_later),
            "heatstroke was held back behind 'too hot'"
        );
        assert!(heat_notice_allowed(Msg::HeatEased, Some(&showing), language, a_while_later));
        // Whatever else is on the strip does not silence the heat.
        let refusal = ("you cannot reach that".to_string(), said);
        assert!(heat_notice_allowed(Msg::HeatRising, Some(&refusal), language, moments_later));
        assert!(heat_notice_allowed(Msg::HeatRising, None, language, moments_later));
    }

    fn painter() -> Painter {
        Painter::new(FontAtlas::for_test())
    }

    /// The yard's own vertices, as offsets from the middle of the dial.
    fn yard_of(relative_wind: f32, angle: f32, strength: f32) -> Vec<(f32, f32)> {
        let mut painter = painter();
        sail_gauge(&mut painter, relative_wind, angle, strength, false);
        painter
            .vertices
            .iter()
            .filter(|v| v.tint == SAIL_DIAL_YARD)
            .map(|v| (v.position[0], v.position[1] - SAIL_DIAL_Y))
            .collect()
    }

    #[test]
    fn the_dial_lays_the_yard_where_the_sail_is_braced_and_never_outside_its_own_plate() {
        // The dial is the only way a player can see what their own hand did
        // to the sail -- the sail itself is a rectangle of hide seen edge-on
        // half the time -- so a yard drawn at the wrong angle here is a lie
        // about the one thing this instrument exists to say.
        //
        // A square yard lies *across* the raft, and the raft always points up
        // the dial: it is wide and it is not tall.
        let square = yard_of(0.0, 0.0, 1.0);
        let widest = square.iter().map(|p| p.0.abs()).fold(0.0f32, f32::max);
        let tallest = square.iter().map(|p| p.1.abs()).fold(0.0f32, f32::max);
        assert!(widest > tallest * 5.0, "a square yard is {widest} wide and {tallest} tall");

        // ...and bracing it round turns it about the middle of the dial by
        // exactly the angle asked for. Asked as a turn of the whole yard
        // rather than as the bearing of one end, because a yard has two ends
        // and a corner of a bar is not on the line through it.
        for step in -6..=6 {
            let angle = step as f32 / 6.0 * primitive_shared::raft::SAIL_MAX_ANGLE;
            let (sin, cos) = angle.sin_cos();
            let braced = yard_of(0.0, angle, 0.6);
            assert_eq!(braced.len(), square.len(), "a braced yard is a different shape");
            for (from, to) in square.iter().zip(&braced) {
                // Clockwise from straight up, which is how everything on this
                // dial is measured: see `spoke`.
                let turned = (from.0 * cos + from.1 * sin, from.1 * cos - from.0 * sin);
                assert!(
                    (turned.0 - to.0).abs() < 1e-4 && (turned.1 - to.1).abs() < 1e-4,
                    "the yard braced to {angle} put a corner at {to:?} where turning it puts {turned:?}"
                );
            }
        }

        // ...and nothing on it hangs off the plate it is drawn on, at any
        // trim and in any wind: a dial whose needle leaves the face is a
        // needle over the world, and half of it is then unreadable.
        for step in 0..32 {
            let angle = (step as f32 / 31.0 * 2.0 - 1.0) * primitive_shared::raft::SAIL_MAX_ANGLE;
            let toward = step as f32 / 32.0 * std::f32::consts::TAU;
            for strength in [0.0f32, 0.5, 1.0] {
                let mut painter = painter();
                sail_gauge(&mut painter, toward, angle, strength, true);
                for vertex in &painter.vertices {
                    let (x, y) = (vertex.position[0], vertex.position[1] - SAIL_DIAL_Y);
                    assert!(
                        x.abs() <= SAIL_DIAL_HALF + 0.004 && y.abs() <= SAIL_DIAL_HALF + 0.004,
                        "the dial drew ({x}, {y}) outside its own {SAIL_DIAL_HALF} plate at trim {angle}, wind {toward}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_dials_wind_arrow_comes_from_where_the_wind_comes_from_and_grows_with_it() {
        // The wind blows *toward* `relative_wind`, so the arrow has to start
        // from the opposite side of the dial: a player reads "it is coming at
        // me from over there", which is what decides which way to brace.
        let arrow = |toward: f32, strength: f32| {
            let mut painter = painter();
            sail_gauge(&mut painter, toward, 0.0, strength, false);
            painter
                .vertices
                .iter()
                .filter(|v| v.tint == SAIL_DIAL_WIND)
                .map(|v| (v.position[0], v.position[1] - SAIL_DIAL_Y))
                .fold((0.0f32, 0.0f32), |far, p| if p.0.hypot(p.1) > far.0.hypot(far.1) { p } else { far })
        };
        // A wind blowing toward the bow comes from astern, so the arrow is
        // drawn below the middle of the dial.
        let astern = arrow(0.0, 1.0);
        assert!(astern.1 < -0.01, "a following wind was drawn ahead of the raft: {astern:?}");
        let ahead = arrow(std::f32::consts::PI, 1.0);
        assert!(ahead.1 > 0.01, "a head wind was drawn astern: {ahead:?}");
        // ...and a squall reaches further out of the dial than a calm.
        let calm = arrow(0.0, 0.0);
        assert!(
            astern.0.hypot(astern.1) > calm.0.hypot(calm.1) + 0.01,
            "a gale's arrow is no longer than a calm's: {astern:?} against {calm:?}"
        );
    }

    /// Every thumb control shows an edge against any world.
    ///
    /// **The property changed with the drawing, and the old one was the
    /// weaker of the two.** The controls used to be filled slabs, and
    /// what was asserted was that the fill was opaque enough to be the
    /// label's own ground. They are frames now -- no fill at all, which
    /// gives the player back the piece of world every button was
    /// standing on -- so there is nothing to measure a label against
    /// except the terrain.
    ///
    /// What holds instead is that every line is a *pair*: a dark stroke
    /// and a pale one, side by side. A single line has one brightness
    /// and the world has all of them -- a pale hairline over snow is
    /// 1.02:1, which is no line at all -- but two strokes at opposite
    /// ends of the range cannot both vanish into a colour that lies
    /// between them.
    ///
    /// So: for every world, and for both states, at least one of the
    /// two tones reaches the floor. Not both, and demanding both is
    /// what would force the fill back.
    #[test]
    fn every_thumb_control_shows_an_edge_against_any_world() {
        use crate::ui::widgets::{contrast, over};

        /// Large marks -- a frame and letters filling a thumb-sized box
        /// -- so the same threshold `widgets` holds its quiet tier to.
        const FLOOR: f32 = 3.0;

        for (world, colour) in [
            ("cave", [0.02, 0.02, 0.025, 1.0]),
            ("grass", [0.25, 0.42, 0.16, 1.0]),
            ("sand", [0.76, 0.70, 0.50, 1.0]),
            ("snow", [0.85, 0.87, 0.90, 1.0]),
            ("sky", [0.45, 0.62, 0.90, 1.0]),
            // The two ends, so the sweep is not only of colours that
            // happen to be in the game today.
            ("black", [0.0, 0.0, 0.0, 1.0]),
            ("white", [1.0, 1.0, 1.0, 1.0]),
        ] {
            let dark = contrast(over(EDGE_DARK, colour), colour);
            for (state, pale) in [("resting", EDGE_IDLE), ("pressed", EDGE_PRESSED)] {
                let light = contrast(over(pale, colour), colour);
                assert!(
                    dark.max(light) >= FLOOR,
                    "{world}, {state}: neither stroke shows -- dark {dark:.2}:1,                      pale {light:.2}:1",
                );
            }
        }
    }

    /// A pressed control looks different from a resting one.
    ///
    /// With the fill gone, brightness is the only thing left to say it
    /// with, so it has to say it loudly enough to be seen against the
    /// world rather than only in a palette.
    #[test]
    fn a_pressed_control_is_told_apart_from_a_resting_one() {
        use crate::ui::widgets::{contrast, over};

        for (world, colour) in [
            ("cave", [0.02, 0.02, 0.025, 1.0]),
            ("grass", [0.25, 0.42, 0.16, 1.0]),
            ("snow", [0.85, 0.87, 0.90, 1.0]),
        ] {
            let resting = over(EDGE_IDLE, colour);
            let pressed = over(EDGE_PRESSED, colour);
            let change = contrast(resting, pressed);
            assert!(
                change >= 1.5,
                "{world}: pressing changes the line by {change:.2}:1, which is not a change",
            );
        }
    }

    /// The y extent of everything drawn, so tests can check the HUD
    /// stays where it belongs.
    fn horizontal_extent(vertices: &[HotbarVertex]) -> (f32, f32) {
        vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.position[0]), hi.max(v.position[0]))
        })
    }

    fn vertical_extent(vertices: &[HotbarVertex]) -> (f32, f32) {
        vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.position[1]), hi.max(v.position[1]))
        })
    }

    /// Total width of everything drawn in the health-fill colour.
    ///
    /// Summed rather than measured end to end, because the gauge is cut
    /// into segments with gaps between them: the lit part is several
    /// quads, and what "half health" means is that half the lit area is
    /// there.
    ///
    /// Picked out by colour rather than by size, because the track and
    /// the border both span the whole gauge whatever the health is.
    fn lit_width(vertices: &[HotbarVertex], fraction: f32) -> f32 {
        let want = fill_colour(fraction);
        vertices
            .chunks(6)
            .filter(|quad| quad[0].tint == want)
            .map(|quad| {
                let (lo, hi) = quad.iter().fold((f32::MAX, f32::MIN), |(l, h), v| {
                    (l.min(v.position[0]), h.max(v.position[0]))
                });
                hi - lo
            })
            .sum()
    }

    /// How many segments have any fill in them at all.
    fn lit_segments(vertices: &[HotbarVertex], fraction: f32) -> usize {
        let want = fill_colour(fraction);
        vertices.chunks(6).filter(|q| q[0].tint == want).count()
    }

    /// The horizontal extent of everything drawn.
    fn total_extent(vertices: &[HotbarVertex]) -> (f32, f32) {
        vertices.iter().fold((f32::MAX, f32::MIN), |(l, h), v| {
            (l.min(v.position[0]), h.max(v.position[0]))
        })
    }

    #[test]
    fn only_the_meter_that_is_taking_health_flashes() {
        // "игрок не понимает от чего умирает": the empty one says so.
        let calm = BodyGauges::default();
        assert!(hurting(0.5, 1.0, calm).is_empty(), "a flash with nothing hurting");
        assert!(hurting(0.05, 1.0, calm).is_empty(), "a low meter is a warning, not an alarm");
        assert_eq!(hurting(0.0, 1.0, calm).len(), 1, "starving did not flash");
        let parched = BodyGauges { hydration: 0.0, ..calm };
        assert_eq!(hurting(0.0, 1.0, parched).len(), 2, "starving and parched are two alarms");
        let frozen = BodyGauges { temperature_c: primitive_shared::body::FREEZING - 1.0, ..calm };
        assert_eq!(hurting(1.0, 1.0, frozen).len(), 1, "freezing did not flash");
        assert_eq!(hurting(1.0, 0.0, calm).len(), 1, "drowning did not flash");
    }

    #[test]
    fn the_bar_fills_in_proportion_to_health() {
        let mut full = painter();
        health_bar(&mut full, 20.0, 20.0, 20.0);
        let mut half = painter();
        health_bar(&mut half, 10.0, 20.0, 10.0);
        let mut empty = painter();
        health_bar(&mut empty, 0.0, 20.0, 0.0);

        let full_width = lit_width(&full.vertices, 1.0);
        let half_width = lit_width(&half.vertices, 0.5);
        assert!(
            (half_width - full_width / 2.0).abs() < 0.01,
            "half health lit {half_width} against a full {full_width}"
        );
        assert_eq!(
            lit_segments(&full.vertices, 1.0),
            SEGMENTS,
            "full health should light every segment"
        );
        assert_eq!(
            lit_segments(&half.vertices, 0.5),
            SEGMENTS / 2,
            "half health should light half the segments"
        );
        assert_eq!(
            lit_segments(&empty.vertices, 0.0),
            0,
            "an empty bar still lit something"
        );
    }

    #[test]
    fn a_part_spent_segment_is_drawn_part_full() {
        // Rounding to whole segments would make the last point of health
        // disappear a segment early, which is the one place the bar has
        // to be exactly right.
        let mut p = painter();
        health_bar(&mut p, 19.0, 20.0, 19.0);
        let fraction = 19.0 / 20.0;
        assert_eq!(
            lit_segments(&p.vertices, fraction),
            SEGMENTS,
            "the part-spent segment vanished instead of shrinking"
        );
        let full_segment = METER_SPAN / SEGMENTS as f32 * (1.0 - SEGMENT_GAP);
        let lit = lit_width(&p.vertices, fraction);
        assert!(
            lit < full_segment * SEGMENTS as f32,
            "nineteen of twenty drew a completely full bar"
        );
    }

    #[test]
    fn the_health_bar_sits_inside_its_panel_and_on_screen() {
        let mut p = painter();
        health_bar(&mut p, 20.0, 20.0, 20.0);
        let (lo, hi) = vertical_extent(&p.vertices);
        assert!(lo > GAUGE_PANEL.y0 && hi < GAUGE_PANEL.y1, "the bar spans {lo}..{hi}, outside its panel {GAUGE_PANEL:?}");
        assert!(hi < 1.0 && lo > -1.0, "the bar runs off the screen");
        let (left, right) = total_extent(&p.vertices);
        assert!(left > GAUGE_PANEL.x0 && right < GAUGE_PANEL.x1, "the gauge runs from {left} to {right}");
    }

    #[test]
    fn the_colour_warns_before_the_bar_is_nearly_gone() {
        // The point of colouring it at all: a player reads the colour
        // peripherally, long before they look at the length.
        let healthy = fill_colour(1.0);
        let hurt = fill_colour(0.5);
        let dying = fill_colour(0.1);
        assert!(healthy[1] > healthy[0], "full health should read green");
        assert!(dying[0] > dying[1], "low health should read red");
        assert!(
            hurt[0] > healthy[0] && hurt[1] > dying[1],
            "the middle should be amber, between the two"
        );
    }

    /// The gauge arrives when the drift starts, not when it bites.
    ///
    /// **It used to arrive a third of the way along.** Whether it was
    /// drawn was decided by `Comfort`, which turns Cold at 22 degrees,
    /// and how full it was drawn was measured from `COMFORT_LOW` at 26
    /// -- two different pairs of thresholds, four degrees apart. So the
    /// bar popped onto the screen already 29% filled and the four
    /// degrees before that, which are the ones a player can still do
    /// something about, showed nothing at all.
    #[test]
    fn the_temperature_gauge_appears_where_it_starts_filling() {
        use primitive_shared::body;

        assert!(
            !temperature_is_worth_showing(body::NEUTRAL_C),
            "a comfortable player is being shown a gauge that says so",
        );
        assert!(
            !temperature_is_worth_showing(body::COMFORT_LOW)
                && !temperature_is_worth_showing(body::COMFORT_HIGH),
            "the edges of the band are still inside it",
        );
        assert!(
            temperature_is_worth_showing(body::COMFORT_LOW - 0.1)
                && temperature_is_worth_showing(body::COMFORT_HIGH + 0.1),
            "the drift out of the band drew nothing, which is the warning missed",
        );

        // ...and it arrives at its own edge rather than part-filled:
        // the run drawn is measured from the same degree that decides
        // whether to draw at all.
        let on_arrival =
            temperature_at(body::COMFORT_LOW) - temperature_at(body::COMFORT_LOW - 0.1);
        assert!(
            on_arrival < 0.02,
            "the gauge appears {:.0}% along its own track",
            on_arrival * 100.0,
        );
    }

    /// A degree is drawn where it falls on the scale.
    ///
    /// The point of an absolute track: the marker's position answers
    /// "how much further before this hurts", which is the question a
    /// bar measured from the middle could not be asked.
    #[test]
    fn a_degree_is_drawn_where_it_falls_on_the_scale() {
        use primitive_shared::body;

        assert_eq!(temperature_at(body::FREEZING), 0.0);
        assert_eq!(temperature_at(body::SCALDING), 1.0);
        // Past either end reads as the end, not as a marker off the bar.
        assert_eq!(temperature_at(-40.0), 0.0);
        assert_eq!(temperature_at(200.0), 1.0);
        // The comfortable band straddles the middle, which is what makes
        // "which way am I drifting" readable without a legend.
        let neutral = temperature_at(body::NEUTRAL_C);
        assert!(
            (0.4..0.7).contains(&neutral),
            "the comfortable middle sits at {neutral} of the track",
        );
        // Monotone, or the marker would walk backwards as it got colder.
        let mut previous = -1.0;
        let mut c = body::FREEZING;
        while c <= body::SCALDING {
            let here = temperature_at(c);
            assert!(here >= previous, "the scale doubles back at {c}");
            previous = here;
            c += 0.5;
        }
    }

    /// The gauge is hidden when it has nothing to say, and drawn when it
    /// has.
    #[test]
    fn a_comfortable_player_is_shown_no_temperature_gauge() {
        use primitive_shared::body::{self, Comfort};

        let mut comfortable = painter();
        temperature_gauge(&mut comfortable, BodyGauges::default());
        assert!(
            comfortable.vertices.is_empty(),
            "a comfortable player got a gauge telling them so",
        );

        let mut drifting = painter();
        temperature_gauge(
            &mut drifting,
            BodyGauges {
                temperature_c: body::COMFORT_LOW - 1.0,
                // Still `Comfortable` at this temperature -- the server
                // does not name it until `CHILLED`. Drawing it anyway is
                // the whole change.
                comfort: Comfort::Comfortable,
                ..Default::default()
            },
        );
        assert!(
            !drifting.vertices.is_empty(),
            "a player already leaving the band was shown nothing",
        );
    }

    /// The thermometer is as long as the strips it is stacked with, and
    /// no longer.
    ///
    /// It used to stop short of the readout column, where its degrees
    /// were written; with no figure it runs the strips' full width -- and
    /// a tube past their right end would be the one meter sticking out of
    /// the panel. Drawn, not reasoned about: at `SCALDING` the mercury is
    /// as long as it gets.
    #[test]
    fn the_thermometer_is_as_long_as_the_strips_under_it() {
        let mut p = painter();
        temperature_gauge(
            &mut p,
            BodyGauges {
                temperature_c: primitive_shared::body::SCALDING,
                comfort: primitive_shared::body::Comfort::of(primitive_shared::body::SCALDING),
                ..Default::default()
            },
        );
        let right = p.vertices.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max);
        let strips_end = BAR_LEFT + BAR_WIDTH;
        assert!(
            (right - strips_end).abs() < 1e-5,
            "the thermometer ends at {right}, the strips at {strips_end}",
        );
    }

    /// The mercury climbs as the body warms, and is the colour of where
    /// it is.
    #[test]
    fn the_mercury_climbs_with_the_temperature_and_says_which_way() {
        use primitive_shared::body::{self, Comfort};
        let level = |c: f32| {
            let mut p = painter();
            temperature_gauge(&mut p, BodyGauges { temperature_c: c, comfort: Comfort::of(c), ..Default::default() });
            let fill = mercury(c, Comfort::of(c));
            // The mercury in the tube: the quad of its colour that is
            // longer than the bulb is wide.
            p.vertices
                .chunks(6)
                .filter(|q| q[0].tint == fill)
                .map(|q| q.iter().fold(f32::MIN, |m, v| m.max(v.position[0])))
                .fold(f32::MIN, f32::max)
        };
        let mut previous = f32::MIN;
        for c in [body::FREEZING, body::CHILLED, body::COMFORT_LOW - 0.5, body::COMFORT_HIGH + 0.5, body::OVERHEATED, body::SCALDING] {
            let here = level(c);
            assert!(here > previous, "at {c} degrees the mercury stands at {here}, not above {previous}");
            previous = here;
        }
        // Cold is blue and hot is not, and the alarm states are the loud ends.
        let blue = |c: [f32; 4]| c[2] > c[0];
        assert!(blue(mercury(body::FREEZING - 1.0, Comfort::Freezing)) && blue(mercury(body::COMFORT_LOW - 0.5, Comfort::Comfortable)));
        assert!(!blue(mercury(body::SCALDING + 1.0, Comfort::Scorching)) && !blue(mercury(body::COMFORT_HIGH + 0.5, Comfort::Comfortable)));
        assert_ne!(mercury(body::FREEZING, Comfort::Freezing), mercury(body::CHILLED, Comfort::Cold), "freezing looks like merely cold");
    }

    /// The bulb is a round thing with a middle, and its middle five rows
    /// are the tube's: one piece of glass, not a disc with a pipe stuck on.
    #[test]
    fn the_bulb_is_round_and_the_tube_leaves_it_from_the_middle() {
        assert!(BULB.iter().all(|row| row.len() == BULB_CELLS));
        // Glass all the way round: every row starts and ends in glass.
        for row in BULB {
            let ink = row.trim_matches('.');
            assert!(ink.starts_with('#') && ink.ends_with('#'), "the bulb's rim is broken on {row:?}");
        }
        // Widest across the middle rows, which are where the tube attaches.
        let width = |row: &str| row.trim_matches('.').len();
        let middle = BULB_CELLS / 2;
        let tube = (middle - TUBE_CELLS / 2)..=(middle + TUBE_CELLS / 2);
        const { assert!(BULB_CELLS % 2 == 1 && TUBE_CELLS % 2 == 1, "a tube on an even grid has no middle row to leave from") };
        assert!(tube.clone().all(|r| width(BULB[r]) >= width(BULB[0]) + 2), "the tube leaves the bulb where it is narrow");
    }

    /// Hunger and thirst are marked with the stomach and the drop wherever
    /// the pictures are on, in the HUD and in the pause screen's key alike,
    /// and with their five cells where they are not.
    #[test]
    fn hunger_and_thirst_are_marked_with_a_stomach_and_a_drop() {
        const SKIN: u32 = 300;
        let skin = widgets::Skin::at(SKIN);
        let layers = |draw: &dyn Fn(&mut Painter)| {
            let mut p = widgets::with_skin(SKIN, painter);
            draw(&mut p);
            p.into_vertices().iter().filter_map(|v| skin.piece_of(v.tex_layer)).collect::<Vec<_>>()
        };
        assert!(layers(&|p| nourishment_bar(p, 0.5)).contains(&Piece::Stomach), "hunger's strip has no stomach");
        assert!(layers(&|p| hydration_bar(p, 0.5)).contains(&Piece::Drop), "thirst's strip has no drop");
        let key: Vec<_> = GAUGE_LEGEND.iter().filter_map(|g| g.picture).collect();
        assert_eq!(key, vec![Piece::Drop, Piece::Stomach], "the key draws other pictures than the strips");
        // Without the skin, the cells: a mark is never simply missing.
        let mut bare = painter();
        nourishment_bar(&mut bare, 0.5);
        assert!(bare.into_vertices().iter().all(|v| v.tex_layer == crate::ui::hotbar::UNTEXTURED));
    }

    #[test]
    fn recent_damage_leaves_a_draining_strip() {
        let mut settled = painter();
        health_bar(&mut settled, 12.0, 20.0, 12.0);
        let mut just_hit = painter();
        health_bar(&mut just_hit, 12.0, 20.0, 19.0);
        assert!(
            just_hit.vertices.len() > settled.vertices.len(),
            "a fresh hit drew no ghost strip"
        );
    }

    /// The room kept for the figure actually holds it.
    ///
    /// `READOUT_RESERVE` is a number, and a number written beside a
    /// font is a number that stops being true when the font, the scale
    /// or the format changes. Everything the meters draw stops at this
    /// column, so being wrong is either a number over a gauge or a
    /// stretch of empty bar.
    #[test]
    fn the_room_kept_for_the_readout_actually_holds_it() {
        let room = READOUT_RESERVE - 2.0 * READOUT_PAD;
        let usual = widgets::ink_width("20/20", HEALTH_TEXT_SCALE);
        assert!(
            usual <= room,
            "the usual reading is {usual} wide against {room} of room",
        );
        // A server with a bigger maximum used to overflow into spare
        // width to the right of the bar; there is none now, because the
        // stack ends where the hotbar does. It is lettered smaller
        // instead, and the point of the test is that it still fits.
        // Up to four digits, which is where the floor takes over: a
        // five-digit maximum would have to be lettered at under a third
        // of the health figure's size to fit, and an unreadable number
        // inside the bar is worse than a small one overflowing it. That
        // is `fitted_scale`'s own argument and this is where it bites.
        for maximum in [0, 1, 6, 20, 100, 999, 9_999] {
            let widest = widest_reading(maximum);
            // The stand-in has to be the length of the real thing, or
            // it is fitting the wrong string.
            assert_eq!(
                widest.len(),
                format!("{}/{}", maximum.max(1), maximum.max(1)).len(),
                "the stand-in for a maximum of {maximum} is the wrong length",
            );
            let scale = widgets::fitted_scale(widest, HEALTH_TEXT_SCALE, room, 0.5);
            let drawn = widgets::ink_width(widest, scale);
            assert!(
                drawn <= room + 1e-6,
                "a maximum of {maximum} writes {drawn} wide into {room} of well",
            );
        }
    }

    /// A figure is printed on something it can be read on.
    ///
    /// **The reason the wells exist.** The two readings used to be
    /// written straight over the world with a one-pixel drop shadow --
    /// the trick `label_in_two_tones` uses for thumb controls, which is
    /// held to 3:1 because a frame and a capital letter filling a
    /// thumb-sized box are large marks. A five-character number at a
    /// fifth of that size is small text and owes 4.5:1, and over snow
    /// the pale glyphs measured 1.03:1 against what was behind them.
    ///
    /// An opaque plate makes the answer the same whatever the world is
    /// doing, which is what this asserts: the ratio does not depend on
    /// the terrain at all.
    #[test]
    fn a_figure_is_printed_on_something_it_can_be_read_on() {
        use crate::ui::widgets::{contrast, over};

        /// Small text, so the reading threshold rather than the mark
        /// one. See `small_text_is_readable_against_everything_it_is_drawn_on`.
        const FLOOR: f32 = 4.5;

        for (world, colour) in [
            ("cave", [0.02, 0.02, 0.025, 1.0]),
            ("grass", [0.25, 0.42, 0.16, 1.0]),
            ("sand", [0.76, 0.70, 0.50, 1.0]),
            ("snow", [0.85, 0.87, 0.90, 1.0]),
            ("sky", [0.45, 0.62, 0.90, 1.0]),
            ("black", [0.0, 0.0, 0.0, 1.0]),
            ("white", [1.0, 1.0, 1.0, 1.0]),
        ] {
            let ground = over(READOUT_WELL, colour);
            let ratio = contrast(HEALTH_TEXT, ground);
            assert!(
                ratio >= FLOOR,
                "over {world} the figure reads at {ratio:.2}:1",
            );
        }
        // ...and the same figure over the gauge it belongs to, which is
        // where it would land if the well were ever dropped: the
        // brightest a filled segment gets is what it has to beat.
        let bare = contrast(HEALTH_TEXT, fill_colour(1.0));
        assert!(
            bare < FLOOR,
            "the figure reads at {bare:.2}:1 on the segments, so the well is decoration",
        );

        // The rejected answer, measured rather than remembered: the
        // pale glyph with a dark copy one pixel behind it, over the
        // world, which is how these two figures were drawn until now.
        // It works at the ends of the range and fails in the middle,
        // where neither stroke is far from what it is on -- and the
        // middle is grass, stone and dirt.
        const OLD_SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.85];
        for (world, colour) in [
            ("grass", [0.25, 0.42, 0.16, 1.0]),
            ("stone", [0.24, 0.24, 0.24, 1.0]),
        ] {
            let glyph = contrast(HEALTH_TEXT, colour);
            let shadow = contrast(over(OLD_SHADOW, colour), colour);
            let best = glyph.max(shadow);
            assert!(
                best < FLOOR,
                "over {world} the shadowed figure already read at {best:.2}:1, \
                 so the wells bought nothing",
            );
        }
    }

    /// The gauges' panel stands beside the belt, on its floor, and on the
    /// screen.
    ///
    /// It replaces `the_gauges_are_centred_on_the_hotbar`, which held the
    /// meters to the bar they hung over: "полоски характеристик перенеси
    /// вправо и сделай для них отдельный блок". A panel that touched the
    /// belt would read as the belt grown a wing; one off its floor as a
    /// thing floating. And it has to be on a 4:3 window at INTERFACE SIZE
    /// 1, the narrowest a desktop gets -- authored in a space whose width
    /// is the aspect, and grown about the bottom middle with the belt.
    #[test]
    fn the_gauge_panel_stands_in_the_right_corner_on_the_belt_s_floor_clear_of_it() {
        use crate::ui::hotbar;
        let sizes = [1.0f32, 1.25, 1.5, 1.65];
        for aspect in [4.0f32 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
            let (at, anchor) = gauge_panel(aspect, false);
            let at = at.expect("the shipped sheet shows the gauges");
            assert!((at.x1 - (aspect - DESKTOP_CORNER)).abs() < 1e-6, "not in the corner at {aspect}: {at:?}");
            assert!((at.y0 - (hotbar::BOTTOM - hotbar::PAD)).abs() < 1e-6, "off the belt's floor at {aspect}");
            assert_eq!(anchor, (aspect, -1.0), "grown about somewhere other than its corner");
            // Clear of the belt by more than a hairline even on the
            // narrowest desktop, at the largest INTERFACE SIZE -- the belt
            // grows about the bottom middle, the panel about its corner.
            let drawn = GaugesDrawn { range: 0..0, anchor, left: Some(at.x0) };
            for &scale in &sizes {
                let belt_right = hotbar::RIGHT * scale;
                let panel_left = aspect + (at.x0 - aspect) * drawn.growth(scale);
                assert!(panel_left >= belt_right + PANEL_GAP - 1e-5, "the panel is on the belt at {aspect}, size {scale}");
                assert!(drawn.growth(scale) <= scale, "the panel grew past everything else");
            }
        }
    }

    /// **On a phone the panel is clear of every thumb control**, the stick
    /// and the belt, and on the glass -- at both phones the game is
    /// checked on, at the sizes they are played at, with the wheel shut and
    /// open. The bottom right of a phone is the thumbs', which is why the
    /// panel is not there on one (`gauge_panel`); this is what says the
    /// corner it went to instead is free.
    #[test]
    fn the_gauge_panel_is_clear_of_every_thumb_button_on_both_phones() {
        use crate::platform::touch::Layout;
        use crate::platform::Size;
        use crate::ui::hotbar;
        for (w, h) in [(1280u32, 720u32), (2400, 1080)] {
            for scale in [1.0f32, 1.25, 1.5, 1.65] {
                let panel = gauge_panel_pixels(w, h, scale, true).expect("the shipped sheet shows the gauges");
                assert!(
                    panel.x0 >= 0.0 && panel.y0 >= 0.0 && panel.x1 <= w as f32 && panel.y1 <= h as f32,
                    "{w}x{h} at {scale}: the panel {panel:?} is off the glass"
                );
                // The belt, grown about the bottom middle as the frame grows it.
                let per_unit = h as f32 / 2.0;
                let half = hotbar::RIGHT * scale * per_unit;
                let top = (1.0 - (-1.0 + (hotbar::TOP + 1.0) * scale)) * per_unit;
                let belt = Rect::new(w as f32 / 2.0 - half, top, w as f32 / 2.0 + half, h as f32);
                let clear = |a: &Rect, b: &Rect| a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
                assert!(clear(&panel, &belt), "{w}x{h} at {scale}: the panel {panel:?} is on the belt {belt:?}");
                for wheel_open in [false, true] {
                    let layout = Layout::for_size(Size::new(w, h), crate::settings::TouchLayout::default(), scale, wheel_open);
                    for (name, placed) in layout
                        .buttons
                        .iter()
                        .filter(|b| b.shown)
                        .map(|b| (format!("{:?}", b.emits), b))
                        .chain([("stick".to_string(), &layout.stick)])
                    {
                        // The frame is drawn a little outside the box it is
                        // pressed in (`frame_overhang`), so the drawn box.
                        let over = frame_overhang(placed.half.0.min(placed.half.1));
                        let drawn = Rect::new(
                            placed.centre.0 - placed.half.0 - over,
                            placed.centre.1 - placed.half.1 - over,
                            placed.centre.0 + placed.half.0 + over,
                            placed.centre.1 + placed.half.1 + over,
                        );
                        assert!(
                            clear(&panel, &drawn),
                            "{w}x{h} at {scale}, wheel open {wheel_open}: the gauges' panel {panel:?} is under {name} {drawn:?}"
                        );
                    }
                }
            }
        }
    }

    /// The top strip stands exactly as proud as `STACK_TOP` says.
    ///
    /// The thermometer's bulb is a mark tall and its strip is thinner, so
    /// the bulb stands proud of the strip on both sides. That the proud
    /// edge fits the gap is asserted at build time, beside the
    /// constants. What cannot be asserted there is that the thing
    /// actually *drawn* stands exactly that proud -- and it is that
    /// number, through `STACK_TOP`, which everything above the gauges
    /// is placed against.
    #[test]
    fn the_top_strip_stands_exactly_as_proud_as_the_stack_top_says() {
        let mut p = painter();
        temperature_gauge(
            &mut p,
            BodyGauges {
                temperature_c: primitive_shared::body::FREEZING,
                comfort: primitive_shared::body::Comfort::of(primitive_shared::body::FREEZING),
                ..Default::default()
            },
        );
        let (low, high) = vertical_extent(&p.vertices);
        let (strip_low, strip_high) = band_above(BANDS_ABOVE - 1);
        assert!(
            (high - STACK_TOP).abs() < 1e-6
                && (high - strip_high - THERMOMETER_PROUD).abs() < 1e-6,
            "the top strip is drawn {low}..{high} against a band \
             {strip_low}..{strip_high} and a bulb said to stand \
             {THERMOMETER_PROUD} proud",
        );
        // ...and the health figure's well is not proud at all: its
        // gauge is deep enough to hold it, so the well is exactly the
        // track and the two hairlines coincide. A doubled edge a
        // thousandth apart is what this stops.
        let health_cap =
            widgets::PIXEL * HEALTH_TEXT_SCALE * crate::engine::font::CAP_HEIGHT as f32;
        assert!(
            health_cap + 2.0 * WELL_PAD <= BAR_HEIGHT,
            "the health figure's well is taller than the gauge holding it",
        );
    }

    #[test]
    fn a_ghost_below_current_health_is_ignored() {
        // `recent` lags downward only. Healing must not draw a strip
        // hanging off the end of the bar.
        let mut p = painter();
        health_bar(&mut p, 18.0, 20.0, 3.0);
        let (_, right) = p.vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.position[0]), hi.max(v.position[0]))
        });
        // The end of the track, not half the gauge's width. Those were
        // the same number while the gauge was centred on the screen;
        // they stopped being the same when the gauge and its figure
        // were centred *together*, and the bound has to mean "nothing
        // hangs off the end" rather than name a coordinate that used to
        // be the end.
        assert!(
            right <= BAR_LEFT + BAR_WIDTH + BAR_EDGE_WIDTH + 1e-6,
            "something ran past the track: {right} against {}",
            BAR_LEFT + BAR_WIDTH,
        );
    }

    /// A moment `ms` after an arbitrary start.
    ///
    /// The clock is handed to `build_into` rather than read inside it
    /// so that a rule about seconds can be tested without spending
    /// them: a fade that can only be checked by waiting is a fade that
    /// gets checked once.
    fn moment(ms: u64) -> std::time::Instant {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        *START.get_or_init(std::time::Instant::now) + std::time::Duration::from_millis(ms)
    }

    /// The gauges, drawn at one instant, with everything as it is.
    #[allow(clippy::too_many_arguments)]
    fn stack_at(
        attention: &mut Attention,
        now: std::time::Instant,
        health: f32,
        stamina: f32,
        breath: f32,
        nourishment: f32,
        body: BodyGauges,
    ) -> Vec<HotbarVertex> {
        let mut vertices = Vec::new();
        build_into(
            FontAtlas::for_test(),
            health,
            20.0,
            health,
            stamina,
            false,
            breath,
            nourishment,
            body,
            &Inventory::new(),
            None,
            attention,
            now,
            16.0 / 9.0,
            &mut vertices,
        );
        vertices
    }


    /// **Nothing the HUD writes lies across the edge of a groove or a
    /// slot.**
    ///
    /// The second half of the watchdog the pack got, on the surface the
    /// player never closes. Two things are drawn *in* something here --
    /// the reading in its well, the stack count in its square -- and both
    /// are only legible while they are wholly inside it. A figure half on
    /// the gauge is the complaint that started this pass, photographed on
    /// a phone: `20/20` with the green of the bar showing through it.
    ///
    /// The rule is about straddling rather than touching, for the pack's
    /// reason: a reading is *supposed* to be inside its well, and the
    /// well is itself inside the bar's groove, so "inside everything it
    /// overlaps" is the property, not "overlaps nothing".
    ///
    /// The belt is checked at every stack width the game can produce --
    /// one digit, two, three -- because the number that overflows is
    /// never the short one.
    #[test]
    fn nothing_the_hud_writes_sits_on_the_edge_of_a_groove_or_a_slot() {
        use crate::ui::widgets::Furniture;
        // One digit, two and three: the number that overflows a slot is
        // never the short one. `add` fills the belt from the first slot,
        // and a stone stacks to more than a hundred.
        let mut belt = Inventory::new();
        belt.add(primitive_shared::types::BLOCK_STONE, 128);
        belt.add(primitive_shared::types::BLOCK_FLINT, 42);
        belt.add(primitive_shared::types::BLOCK_STICK, 9);
        belt.add(primitive_shared::types::BLOCK_CLAY, 1);
        // Part-full gauges and a wounded body, so every strip, mark and
        // reading the HUD has is on the screen at once.
        let body = BodyGauges {
            hydration: 0.4,
            fatigue: 0.7,
            ..all_well()
        };
        let mut attention = Attention::default();
        let ((_, lines), placed) = crate::ui::widgets::while_recording_furniture(|| {
            crate::ui::widgets::while_recording_text(|| {
                crate::ui::widgets::with_skin(1, || {
                    let mut out = Vec::new();
                    build_into(
                        FontAtlas::for_test(),
                        13.0,
                        20.0,
                        16.0,
                        0.55,
                        false,
                        0.8,
                        0.45,
                        body,
                        &belt,
                        None,
                        &mut attention,
                        moment(0),
                        16.0 / 9.0,
                        &mut out,
                    );
                })
            })
        });

        assert!(!lines.is_empty(), "the HUD wrote nothing, so this checked nothing");
        assert!(
            placed.iter().any(|p| p.what == Furniture::Track),
            "the gauges drew no grooves, so the readings were not checked",
        );
        // **The belt's squares are not in this list**, and that is not an
        // oversight: they are drawn by `hotbar::build_into`, which needs
        // a texture manager and therefore a graphics card. The counts on
        // them are drawn from here, so they are checked from here too --
        // see `a_stack_count_on_the_belt_stands_in_the_floor_of_its_slot`.

        for piece in &placed {
            // A cell's floor is the room its picture leaves; a groove is
            // its own rectangle, because its lip is a texel and a
            // reading is meant to sit against it.
            // A rule is a boundary rather than a place to put a reading
            // in, and the HUD scores none: skipped rather than matched,
            // so that if one ever appears here it appears in the list
            // above instead of being silently treated as a well.
            let inner = match piece.what {
                Furniture::Cell => crate::ui::widgets::cell_inner(piece.rect),
                Furniture::Track => piece.rect,
                Furniture::Rule => continue,
            };
            for line in &lines {
                let touches = line.rect.x0 < piece.rect.x1
                    && line.rect.x1 > piece.rect.x0
                    && line.rect.y0 < piece.rect.y1
                    && line.rect.y1 > piece.rect.y0;
                if !touches {
                    continue;
                }
                // **Slack down the page is the descender rows, and
                // sideways it is a rounding.** A line's box hangs the
                // whole nine-row cell below the top it was given, and
                // the bottom two of those rows are descender space that
                // a figure or a count never puts ink in -- so a reading
                // sitting squarely in the middle of its well still
                // reports a box two rows past the bottom of it. Across
                // is where the overflows were, and across it stays
                // tight.
                let down = crate::ui::widgets::PIXEL
                    * line.scale
                    * (crate::engine::font::GLYPH_HEIGHT - crate::engine::font::CAP_HEIGHT) as f32;
                let across = crate::ui::widgets::PIXEL * 0.1;
                let inside = line.rect.x0 >= inner.x0 - across
                    && line.rect.x1 <= inner.x1 + across
                    && line.rect.y0 >= inner.y0 - down
                    && line.rect.y1 <= inner.y1 + across;
                assert!(
                    inside,
                    "{:?} at {:?} lies across the edge of a {:?} at {:?} (its floor is {inner:?})",
                    line.text, line.rect, piece.what, piece.rect,
                );
            }
        }
    }


    /// **A stack count on the belt stands in the floor of its own
    /// square, not on the lip.**
    ///
    /// The belt's half of the pack's watchdog. It is written out rather
    /// than folded into
    /// `nothing_the_hud_writes_sits_on_the_edge_of_a_groove_or_a_slot`
    /// because the squares themselves are drawn on the other side of a
    /// graphics card (`hotbar::build_into` takes a texture manager) --
    /// so the rectangle is taken from `belt_slot`, which is the very
    /// function that draws them.
    ///
    /// One digit, two and three, because the number that overflows is
    /// never the short one: `128` used to hang its `8` over the edge.
    #[test]
    fn a_stack_count_on_the_belt_stands_in_the_floor_of_its_slot() {
        let mut belt = Inventory::new();
        belt.add(primitive_shared::types::BLOCK_STONE, 128);
        belt.add(primitive_shared::types::BLOCK_FLINT, 42);
        belt.add(primitive_shared::types::BLOCK_STICK, 9);
        let (_, lines) = crate::ui::widgets::while_recording_text(|| {
            let mut painter = Painter::new(FontAtlas::for_test());
            stack_counts(&mut painter, &belt);
        });
        assert_eq!(lines.len(), 6, "three counts, each drawn twice for its shadow");

        let floors: Vec<Rect> = (0..crate::ui::hotbar::MAX_SLOTS)
            .map(|index| {
                crate::ui::widgets::cell_inner(belt_slot(index, crate::ui::hotbar::MAX_SLOTS))
            })
            .collect();
        for line in &lines {
            let home = floors.iter().find(|floor| {
                line.rect.x0 >= floor.x0 - 1e-5 && line.rect.x1 <= floor.x1 + 1e-5
            });
            assert!(
                home.is_some(),
                "{:?} at {:?} is not inside the floor of any belt square",
                line.text,
                line.rect,
            );
            let floor = home.unwrap();
            assert!(
                line.rect.y0 >= floor.y0 - 1e-5 && line.rect.y1 <= floor.y1 + 1e-5,
                "{:?} at {:?} stands on the lip of its square, whose floor is {floor:?}",
                line.text,
                line.rect,
            );
        }
    }

    /// Everything as it is when nothing is wrong.
    fn all_well() -> BodyGauges {
        BodyGauges {
            temperature_c: (primitive_shared::body::COMFORT_LOW
                + primitive_shared::body::COMFORT_HIGH)
                / 2.0,
            comfort: primitive_shared::body::Comfort::of(
                (primitive_shared::body::COMFORT_LOW + primitive_shared::body::COMFORT_HIGH) / 2.0,
            ),
            hydration: 1.0,
            fatigue: 0.0,
            injuries: primitive_shared::injury::Injuries::default(),
            // The four the health page reads and the HUD does not.
            // `..Default::default()` would have been shorter and would
            // also have stopped these tests failing the next time a
            // gauge is added -- which is the one thing they are for.
            wetness: 0.0,
            grime: 0.0,
            recovery: 1.0,
            diet_groups: 0,
            shelter: Default::default(),
            smoke: 0.0,
            downed: None,
        }
    }

    /// The most opaque thing in a drawing, which is what "is this on
    /// screen" comes down to once everything is faded together.
    fn strongest(vertices: &[HotbarVertex]) -> f32 {
        vertices.iter().fold(0.0f32, |most, v| most.max(v.tint[3]))
    }

    /// The gauges go quiet when there is nothing wrong, and come back
    /// the moment there is.
    ///
    /// **What this buys, measured on the phone this is played on**: the
    /// four strips and their figures hold a band about 900 px wide and
    /// 150 tall across the bottom of the world, and for most of a game
    /// every one of them is saying "full". The rule the two meters that
    /// already hid themselves were written to -- a meter that is always
    /// full is a meter nobody reads -- now covers the other four.
    /// Draws the gauge stack, blown up, for looking at.
    ///
    /// ```text
    /// cargo test -p primitive_client --lib -- --ignored dump_the_gauges
    /// ```
    ///
    /// **At three times the size, and that is the point of it.** The
    /// interface snapshot draws this stack authored, into a picture 720
    /// pixels tall -- so one unit of interface space is 360 pixels there
    /// and 540 on the screen it is actually played on, and everything
    /// small in it looks half as legible as it is. The marks beside the
    /// meters are the smallest thing this file draws; judging them from
    /// a picture that under-draws them by a third is how a mark that
    /// works gets thrown away.
    #[test]
    #[ignore = "diagnostic: writes a picture of the gauge stack"]
    fn dump_the_gauges_to_a_png() {
        const WIDTH: u32 = 1600;
        const HEIGHT: u32 = 900;
        let mut vertices = Vec::new();
        build_into(
            FontAtlas::for_test(),
            13.0,
            20.0,
            16.0,
            0.55,
            false,
            0.4,
            0.62,
            BodyGauges {
                temperature_c: 12.0,
                comfort: primitive_shared::body::Comfort::of(12.0),
                hydration: 0.48,
                fatigue: 0.0,
                injuries: primitive_shared::injury::Injuries::default(),
                wetness: 0.0,
                grime: 0.0,
                recovery: 1.0,
                diet_groups: 0,
                shelter: Default::default(),
                smoke: 0.0,
                downed: None,
            },
            &Inventory::new(),
            None,
            &mut Attention::default(),
            std::time::Instant::now(),
            16.0 / 9.0,
            &mut vertices,
        );
        // Grown about the bottom of the glass, exactly as the frame
        // loop grows it -- see the `scale_about` beside `hud::build_into`
        // in `lib.rs`. Three, which is above anything the interface size
        // offers, so that a cell of a mark is several pixels and what is
        // wrong with one is visible.
        widgets::scale_about(
            &mut vertices,
            widgets::anchor::BOTTOM(WIDTH as f32 / HEIGHT as f32),
            3.0,
        );
        let path = std::env::var("PRIMITIVE_UI_DUMP")
            .unwrap_or_else(|_| "target/gauges.png".to_string());
        widgets::dump_to_png(&vertices, WIDTH, HEIGHT, &path);
        println!("wrote {path}");
    }

    #[test]
    fn the_gauges_go_quiet_when_nothing_is_wrong_and_come_back_when_something_is() {
        let mut attention = Attention::default();
        // A session opens with them on screen, whatever the readings:
        // a player arriving in a world should see what the game gives
        // them before it takes it away again.
        let opening = stack_at(&mut attention, moment(0), 20.0, 1.0, 1.0, 1.0, all_well());
        assert_eq!(strongest(&opening), 1.0, "the stack was not there to start with");

        // A few seconds of nothing at all, and it is gone.
        let quiet = stack_at(&mut attention, moment(9_000), 20.0, 1.0, 1.0, 1.0, all_well());
        assert!(
            strongest(&quiet) <= 0.0,
            "the gauges were still on screen with nothing to say: {}",
            strongest(&quiet),
        );

        // ...and one scratch brings the whole stack back at once, in
        // the same frame it happened.
        let hurt = stack_at(&mut attention, moment(9_016), 19.0, 1.0, 1.0, 1.0, all_well());
        assert_eq!(
            strongest(&hurt),
            1.0,
            "the player was hurt and the health bar was still fading out",
        );
    }

    /// A warning is never faded out.
    ///
    /// The brief this was built to says it in as many words: do not
    /// hide what carries a warning. The two that matter are air running
    /// out and a temperature outside the comfort band, and both of them
    /// are *already* hidden while they are fine -- so the failure would
    /// be silent, a meter that appears because a player is drowning and
    /// then fades away while they still are.
    ///
    /// It cannot happen by construction rather than by care, and this
    /// says so: the same readings the gauges are drawn from decide
    /// whether there is anything to say, in the same call.
    #[test]
    fn a_warning_is_never_faded_out_however_long_it_lasts() {
        use primitive_shared::body;
        let freezing = BodyGauges {
            temperature_c: body::FREEZING + 1.0,
            comfort: body::Comfort::of(body::FREEZING + 1.0),
            hydration: 1.0,
            fatigue: 0.0,
            injuries: primitive_shared::injury::Injuries::default(),
            // The four the health page reads and the HUD does not.
            // `..Default::default()` would have been shorter and would
            // also have stopped these tests failing the next time a
            // gauge is added -- which is the one thing they are for.
            wetness: 0.0,
            grime: 0.0,
            recovery: 1.0,
            diet_groups: 0,
            shelter: Default::default(),
            smoke: 0.0,
            downed: None,
        };
        for (name, reading) in [
            ("air running out", (0.3f32, 1.0f32, all_well())),
            ("a cold player", (1.0, 1.0, freezing)),
            ("an empty stomach", (1.0, 0.2, all_well())),
        ] {
            let (breath, nourishment, body) = reading;
            let mut attention = Attention::default();
            // Long enough that anything with a timer on it has run out
            // several times over.
            for minute in 0..5u64 {
                let drawn = stack_at(
                    &mut attention,
                    moment(minute * 60_000),
                    20.0,
                    1.0,
                    breath,
                    nourishment,
                    body,
                );
                assert_eq!(
                    strongest(&drawn),
                    1.0,
                    "{name} was faded out after {minute} minutes",
                );
            }
        }
    }

    /// What is in a slot is not a gauge, and does not go with them.
    ///
    /// A player who is well, fed and watered is exactly the player who
    /// is about to spend what they are carrying, and a count that
    /// vanished because nothing was wrong would be the auto-hiding
    /// taking away the one number that is never about the player at
    /// all.
    #[test]
    fn the_counts_on_the_hotbar_do_not_fade_with_the_gauges() {
        let mut stocked = Inventory::new();
        stocked.add(BLOCK_STONE, 42);
        let mut attention = Attention::default();
        let mut vertices = Vec::new();
        for at in [moment(0), moment(20_000)] {
            vertices.clear();
            build_into(
                FontAtlas::for_test(),
                20.0,
                20.0,
                20.0,
                1.0,
                false,
                1.0,
                1.0,
                all_well(),
                &stocked,
                None,
                &mut attention,
                at,
                16.0 / 9.0,
                &mut vertices,
            );
        }
        assert!(
            !vertices.is_empty() && strongest(&vertices) >= 1.0,
            "the stack count went with the gauges",
        );
        // ...and what is left really is only the count: the gauges are
        // gone rather than merely dim.
        let (lo, hi) = vertical_extent(&vertices);
        assert!(
            lo >= BOTTOM - 0.01 && hi <= BOTTOM + SLOT + 0.01,
            "something other than a stack count survived the fade: {lo}..{hi}",
        );
    }

    #[test]
    fn an_empty_slot_shows_no_count_and_a_stocked_one_does() {
        let empty = Inventory::new();
        let mut p = painter();
        stack_counts(&mut p, &empty);
        assert!(
            p.vertices.is_empty(),
            "an empty hotbar should print no numbers at all"
        );

        let mut stocked = Inventory::new();
        stocked.add(BLOCK_STONE, 5);
        let mut p = painter();
        stack_counts(&mut p, &stocked);
        assert!(!p.vertices.is_empty(), "a stocked slot printed no count");
    }

    #[test]
    fn counts_stay_inside_their_slots() {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 300);
        let mut p = painter();
        stack_counts(&mut p, &inventory);
        let (lo, hi) = vertical_extent(&p.vertices);
        assert!(
            lo >= BOTTOM - 0.01 && hi <= BOTTOM + SLOT + 0.01,
            "a stack count ({lo}..{hi}) escaped its slot"
        );
    }

    /// **The other half of the same bug.** `no_meter_lands_on_the_hotbar`
    /// checks that nothing here overlaps the bar *vertically*; nothing
    /// checked horizontally, and so every strip in this file hung a
    /// sixth of the screen out past the left end of the thing it is
    /// drawn over for as long as it has existed.
    ///
    /// The slack the readout used to be allowed on the right is gone
    /// with the reason for it: the figures are inside the stack now,
    /// and the stack is the bar. Nothing may start left of the bar and
    /// nothing may end right of it.
    #[test]
    fn the_gauges_are_laid_out_inside_their_panel() {
        use crate::ui::hotbar;
        // That the *constants* line up is asserted at build time, beside
        // them. What this checks is that what is actually drawn stays
        // there too, which they only imply: a border is drawn outside
        // the rectangle it is given, and the overhang that produced was
        // the whole of the original bug.
        let mut vertices = Vec::new();
        build_into(
            FontAtlas::for_test(),
            13.0,
            20.0,
            16.0,
            1.0,
            false,
            1.0,
            1.0,
            BodyGauges::default(),
            &Inventory::new(),
            None,
            &mut Attention::default(),
            std::time::Instant::now(),
            16.0 / 9.0,
            &mut vertices,
        );
        let (lo, hi) = horizontal_extent(&vertices);
        // **The marks are the one thing outside the bar's span, and by
        // exactly the column they were given.** Everything else here is
        // still held to the hotbar's own edges -- that was the original
        // bug and it has not stopped being one. What changed is that
        // there is now a column of pictograms to the left of the
        // gauges; see `band_icon`. Written as the column rather than as
        // a slacker bound, so a mark that grew or wandered still fails.
        // In the panel now, marks and all: the panel is the stack's edge.
        let _ = hotbar::RIGHT;
        assert!(lo >= GAUGE_PANEL.x0 - 1e-6, "something is drawn at {lo}, left of the panel at {}", GAUGE_PANEL.x0);
        assert!(hi <= GAUGE_PANEL.x1 + 1e-6, "something is drawn at {hi}, past the panel's right edge at {}", GAUGE_PANEL.x1);
    }

    /// A phone's own aspect and interface size still put the stack on
    /// the screen.
    ///
    /// The HUD is authored as if the window were square and then grown
    /// about the bottom of the screen by whatever INTERFACE SIZE says,
    /// so a stack that is now as wide as the hotbar is a stack that
    /// grows with it: at 1.65 the bar reaches 0.77 either side of the
    /// middle, and a narrow window is where that lands off the edge.
    /// The device this is played on is 2712x1220 at 1.65.
    #[test]
    fn the_stack_stays_on_a_phone_screen_at_the_size_it_is_played_at() {
        let mut vertices = Vec::new();
        build_into(
            FontAtlas::for_test(),
            13.0,
            20.0,
            16.0,
            0.5,
            false,
            0.4,
            0.4,
            BodyGauges {
                temperature_c: 12.0,
                comfort: primitive_shared::body::Comfort::of(12.0),
                hydration: 0.4,
                fatigue: 0.0,
                injuries: primitive_shared::injury::Injuries::default(),
                wetness: 0.0,
                grime: 0.0,
                recovery: 1.0,
                diet_groups: 0,
                shelter: Default::default(),
                smoke: 0.0,
                downed: None,
            },
            &Inventory::new(),
            None,
            &mut Attention::default(),
            std::time::Instant::now(),
            16.0 / 9.0,
            &mut vertices,
        );
        let (aspect, scale) = (2712.0_f32 / 1220.0, 1.65_f32);
        widgets::scale_about(&mut vertices, widgets::anchor::BOTTOM(aspect), scale);
        let (lo, hi) = horizontal_extent(&vertices);
        assert!(
            lo >= -aspect && hi <= aspect,
            "at size {scale} the stack runs {lo}..{hi} across a screen {aspect} wide",
        );
        // ...and upward, where a phone has far less to spare: six
        // strips grown by two thirds is a wall of bars, and the one
        // thing it must not do is reach the crosshair.
        let (_, top) = vertical_extent(&vertices);
        assert!(top < 0.0, "at size {scale} the stack reaches {top}");
    }

    #[test]
    fn no_meter_lands_on_the_hotbar_or_on_another_meter() {
        // **The bug this exists to stop coming back.** Every thin strip
        // used to spell out its own offset from the health gauge, and
        // the fourth one added put itself straight through the top row
        // of hotbar slots -- visible instantly in play and invisible to
        // every test there was, because no test knew where the strips
        // were supposed to be.
        //
        // Now they are placed by `band_below`/`band_above` and this
        // checks the two things that can go wrong with a band: it can
        // reach the hotbar, and it can land on its neighbour.
        let mut used: Vec<(f32, f32)> = Vec::new();
        for n in 0..BANDS_BELOW {
            used.push(band_below(n));
        }
        // Water, breath, temperature.
        for n in 0..BANDS_ABOVE {
            used.push(band_above(n));
        }
        for &(y0, y1) in &used {
            assert!(
                y0 > HOTBAR_TOP,
                "a meter at {y0}..{y1} is drawn over the hotbar (top {HOTBAR_TOP})"
            );
            assert!(y1 > y0, "a meter with no height");
        }
        // ...and the health gauge itself is nobody's band.
        let gauge = (BAR_Y, BAR_Y + BAR_HEIGHT);
        used.push(gauge);
        for (i, &a) in used.iter().enumerate() {
            for &b in used.iter().skip(i + 1) {
                assert!(
                    a.1 <= b.0 || b.1 <= a.0,
                    "two meters overlap: {a:?} and {b:?}"
                );
            }
        }
    }

    /// Which bands have a mark beside them, by the middle of the band.
    ///
    /// Found by looking in the column the marks are drawn in rather
    /// than by counting quads: a mark is several quads and the count
    /// depends on the picture, which is not what any of this is about.
    fn marked_bands(vertices: &[HotbarVertex]) -> Vec<f32> {
        let right = BAR_LEFT - ICON_GAP;
        let left = right - ICON_SIZE - ICON_SIZE / ICON_GRID as f32;
        // **Every vertex is snapped to the nearest band**, rather than
        // grouped around whichever one the loop happened to see first.
        //
        // The first version did the latter and was quietly fragile: a
        // mark is `ICON_SIZE` tall and the bands are only a hair
        // further apart than that, so the top row of one mark and the
        // bottom row of the mark above it are less than a band apart --
        // and which of them became "the centre" decided whether the two
        // were counted as one. It gave the right answer for six meters
        // and the wrong one for seven, which is the worst way for a
        // helper to be wrong: it reads as the feature being broken.
        let bands: Vec<f32> = (0..BANDS_BELOW)
            .map(band_below)
            .chain((0..BANDS_ABOVE).map(band_above))
            .chain(std::iter::once((BAR_Y, BAR_Y + BAR_HEIGHT)))
            .map(|(y0, y1)| (y0 + y1) * 0.5)
            .collect();
        let mut centres: Vec<f32> = Vec::new();
        for v in vertices {
            if v.position[0] < left - 1e-4 || v.position[0] > right + 1e-4 {
                continue;
            }
            let y = v.position[1];
            let Some(&band) = bands
                .iter()
                .min_by(|a, b| (*a - y).abs().partial_cmp(&(*b - y).abs()).unwrap())
            else {
                continue;
            };
            if !centres.iter().any(|c: &f32| (c - band).abs() < 1e-6) {
                centres.push(band);
            }
        }
        centres.sort_by(|a, b| a.partial_cmp(b).unwrap());
        centres
    }

    /// Every meter on screen carries its own mark, and a meter that is
    /// not on screen carries none.
    ///
    /// **The second half is the one worth a test.** Breath and
    /// temperature come and go, and a mark left behind for a strip that
    /// is not drawn would be a picture of nothing, floating in the gap
    /// where a bar used to be. That cannot happen while each mark is
    /// drawn by the function that draws its meter -- which is what this
    /// is really asserting, from the outside.
    #[test]
    fn a_meter_is_marked_exactly_when_it_is_on_screen() {
        // Cold, thirsty and *tired*: all seven meters have something to
        // say, which is what the first half of this test is about.
        // Tiredness has to be past `REST_SHOWS_AT` for the same reason
        // the body has to be cold -- a meter with nothing to say is not
        // drawn, and a fixture that forgot that would be asserting the
        // wrong number.
        let cold = BodyGauges {
            temperature_c: 12.0,
            comfort: primitive_shared::body::Comfort::of(12.0),
            hydration: 0.5,
            fatigue: 0.6,
            injuries: primitive_shared::injury::Injuries::default(),
            // The four the health page reads and the HUD does not.
            // `..Default::default()` would have been shorter and would
            // also have stopped these tests failing the next time a
            // gauge is added -- which is the one thing they are for.
            wetness: 0.0,
            grime: 0.0,
            recovery: 1.0,
            diet_groups: 0,
            shelter: Default::default(),
            smoke: 0.0,
            downed: None,
        };
        let everything = stack_at(
            &mut Attention::default(),
            std::time::Instant::now(),
            13.0,
            0.5,
            0.4,
            0.5,
            cold,
        );
        let marks = marked_bands(&everything);
        assert_eq!(
            marks.len(),
            BANDS_ABOVE + BANDS_BELOW + 1,
            "not every meter on screen has a mark: {marks:?}",
        );

        // Air full, the body comfortable and the player rested: three
        // meters gone, and their three marks with them.
        let quiet = stack_at(
            &mut Attention::default(),
            std::time::Instant::now(),
            13.0,
            0.5,
            1.0,
            0.5,
            all_well_but_thirsty(),
        );
        let quiet_marks = marked_bands(&quiet);
        assert_eq!(
            quiet_marks.len(),
            BANDS_ABOVE + BANDS_BELOW + 1 - 3,
            "a mark was drawn beside a meter that is not there: {quiet_marks:?}",
        );
    }

    /// Comfortable, breathing, and short of water -- so the stack is up
    /// and two of its six meters are not.
    fn all_well_but_thirsty() -> BodyGauges {
        BodyGauges {
            hydration: 0.5,
            ..all_well()
        }
    }

    /// No two marks touch, and the lowest clears the hotbar.
    ///
    /// Asserted at build time as a relation between constants, and here
    /// against what is actually drawn -- which is the half that can go
    /// wrong on its own, because a mark is centred on its strip and the
    /// strips are placed by two different functions.
    #[test]
    fn the_marks_beside_the_meters_touch_neither_each_other_nor_the_hotbar() {
        let vertices = stack_at(
            &mut Attention::default(),
            std::time::Instant::now(),
            13.0,
            0.5,
            0.4,
            0.5,
            BodyGauges {
                temperature_c: 12.0,
                comfort: primitive_shared::body::Comfort::of(12.0),
                hydration: 0.5,
                fatigue: 0.0,
                injuries: primitive_shared::injury::Injuries::default(),
                wetness: 0.0,
                grime: 0.0,
                recovery: 1.0,
                diet_groups: 0,
                shelter: Default::default(),
                smoke: 0.0,
                downed: None,
            },
        );
        let right = BAR_LEFT - ICON_GAP;
        let left = right - ICON_SIZE - ICON_SIZE / ICON_GRID as f32;
        let mut lowest = f32::MAX;
        for v in &vertices {
            if v.position[0] >= left - 1e-4 && v.position[0] <= right + 1e-4 {
                lowest = lowest.min(v.position[1]);
            }
        }
        assert!(
            lowest > HOTBAR_TOP,
            "the lowest mark reaches {lowest}, over a hotbar whose top is {HOTBAR_TOP}",
        );

        // Six marks at six band centres, each one no taller than the
        // pitch it is stacked at -- which is what stops it touching its
        // neighbour.
        let centres = marked_bands(&vertices);
        for pair in centres.windows(2) {
            assert!(
                pair[1] - pair[0] >= ICON_SIZE,
                "two marks at {} and {} are closer than a mark is tall",
                pair[0],
                pair[1],
            );
        }
    }

    /// Every mark is a picture rather than a blank or a full square.
    ///
    /// **A mark with no cells set draws nothing and a mark with all of
    /// them draws a box**, and both look exactly like a bug in the
    /// stack rather than like an icon. Cheap to state and it is the one
    /// thing about the artwork a test can actually judge.
    #[test]
    fn no_mark_is_empty_and_none_is_a_solid_block() {
        for gauge in GAUGE_LEGEND {
            let (icon, msg) = (gauge.icon, gauge.name);
            let set: u32 = icon.0.iter().map(|row| row.count_ones()).sum();
            let cells = (ICON_GRID * ICON_GRID) as u32;
            assert!(
                set > 3 && set < cells - 3,
                "{msg:?} sets {set} of {cells} cells, which is a blank or a block",
            );
            for row in icon.0 {
                assert!(
                    row < (1 << ICON_GRID),
                    "{msg:?} has a row {row:#07b} wider than the grid",
                );
            }
        }
        // ...and no two of them are the same picture, which is the one
        // way a legend of six can be a legend of five.
        for (index, a) in GAUGE_LEGEND.iter().enumerate() {
            for b in GAUGE_LEGEND.iter().skip(index + 1) {
                assert_ne!(a.icon, b.icon, "two meters share a mark ({:?})", b.name);
            }
        }
    }

    /// The colour half of the same property, and it is the half that
    /// actually failed.
    ///
    /// Seven strips of identical shape, identical width and identical
    /// spacing carry their whole identity in a hue. Four of them had
    /// quietly become the same blue and three the same brown, each for
    /// a good local reason, over the releases that took the stack from
    /// three meters to seven. Nothing could catch that but laying the
    /// colours side by side, which is what this does.
    ///
    /// **Manhattan distance in straight RGB, not a perceptual space.**
    /// A proper one would be better and is not worth a dependency for a
    /// table of seven: what is being asked is "are these two obviously
    /// different", and at a third of a unit summed across the channels
    /// they always are. The number was set against the failures it has
    /// to catch -- the old stamina and breath came to 0.10 between them
    /// and the old food and thirst warning to 0.14.
    ///
    /// **Two meters are left out, and it is the same reason twice:
    /// neither is a plain coloured strip.** Health is notched into ten
    /// segments with a figure in a well at the end of it, and warmth is
    /// a zoned track with a marker and a temperature written along it.
    /// Both are recognised by shape before their colour is looked at,
    /// and neither *has* a colour -- health's is a reading on a
    /// green-to-red ramp and warmth's is one of six points on a scale,
    /// so what stands for them in [`GAUGE_LEGEND`] is the nearest
    /// single thing for the key and the health page rather than a name.
    /// The five this does check are strips and nothing else, which is
    /// exactly where the confusion was. Leaving warmth in would have
    /// meant holding the food bar away from a temperature that is
    /// *supposed* to be warm-coloured, and the whole stack would have
    /// been pushed around by a comparison that no eye ever makes.
    #[test]
    fn no_two_meters_are_drawn_in_colours_a_player_could_confuse() {
        const CONFUSABLE: f32 = 0.30;
        let apart = |a: [f32; 4], b: [f32; 4]| {
            (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f32>()
        };
        let shaped = |gauge: &&Gauge| {
            matches!(
                gauge.name,
                crate::ui::lang::Msg::GaugeHealth | crate::ui::lang::Msg::GaugeWarmth
            )
        };
        let strips = || GAUGE_LEGEND.iter().filter(|g| !shaped(g));
        assert_eq!(strips().count(), 5, "a meter arrived or left without this test being told");
        for (index, a) in strips().enumerate() {
            for b in strips().skip(index + 1) {
                let distance = apart(a.ink, b.ink);
                assert!(
                    distance > CONFUSABLE,
                    "{:?} and {:?} are {distance:.2} apart: {:?} against {:?}",
                    a.name,
                    b.name,
                    a.ink,
                    b.ink,
                );
            }
        }
        // The low-on-it colour of a meter is the *same* meter held
        // back, never a hue somebody else owns. Thirst running out used
        // to be drawn in the food bar's ochre, which is the worst
        // possible moment for a meter to look like its neighbour.
        for (low, full, name) in [
            (PARCHED_FILL, WATER_FILL, "thirst"),
            (HUNGRY_FILL, FED_FILL, "hunger"),
            (WEARY_FILL, RESTED_FILL, "tiredness"),
        ] {
            for other in strips().filter(|g| apart(g.ink, full) > 1e-6) {
                assert!(
                    apart(low, other.ink) > apart(low, full),
                    "a low {name} bar is nearer {:?} than it is to its own hue",
                    other.name,
                );
            }
        }
        // ...and the green the key and the health page print is still
        // the green the bar draws when the player is unhurt.
        assert_eq!(HEALTH_FILL, fill_colour(1.0), "the health key drifted off its own ramp");
    }

    #[test]
    fn the_breath_meter_is_only_there_while_the_air_is_going() {
        // A gauge that is always on screen and always full is a gauge
        // nobody reads -- and this one is full for almost the whole
        // game.
        let inventory = Inventory::new();
        let hud = |breath| {
            build(
                FontAtlas::for_test(),
                20.0,
                20.0,
                20.0,
                1.0,
                false,
                breath,
                // how full: irrelevant to what this test asserts
                1.0,
                // ...and so are the two the world drives.
                BodyGauges::default(),
                &inventory,
                None,
            )
        };
        let dry = hud(1.0).len();
        assert!(hud(0.5).len() > dry, "no meter while the air is running out");
        assert_eq!(hud(1.0).len(), dry);
        // An empty one still draws its track: "no air left" has to look
        // different from "no meter".
        assert!(hud(0.0).len() > dry);
        // Nonsense from the wire reads as full rather than as drowning.
        assert_eq!(hud(f32::NAN).len(), dry);
    }

    #[test]
    fn a_notice_is_drawn_while_it_lasts_and_not_after() {
        let inventory = Inventory::new();
        let hud = |notice| {
            build(
                FontAtlas::for_test(),
                20.0,
                20.0,
                20.0,
                1.0,
                false,
                1.0,
                // how full: irrelevant to what this test asserts
                1.0,
                BodyGauges::default(),
                &inventory,
                notice,
            )
        };
        let quiet = hud(None);
        assert!(
            hud(Some(("you are not carrying that", 1.0))).len() > quiet.len(),
            "a refusal drew nothing"
        );
        assert_eq!(
            hud(Some(("faded away", 0.0))).len(),
            quiet.len(),
            "a spent notice was still drawn"
        );
        assert_eq!(hud(Some(("", 1.0))).len(), quiet.len(), "an empty notice drew a plate");
    }

    #[test]
    fn the_line_gauge_is_drawn_only_while_there_is_a_line_to_read() {
        let mut painter = Painter::new(FontAtlas::for_test());
        line_gauge(&mut painter, None, None);
        assert!(painter.vertices.is_empty(), "the gauge was drawn with no rod in anybody's hand");
        line_gauge(&mut painter, Some(0.5), None);
        let winding = painter.vertices.len();
        assert!(winding > 0, "a rod being wound back showed nothing");
        // A fish on the line reads as strain whatever the wind-up says, and
        // the two are different colours: one bar, two readings.
        let mut fighting = Painter::new(FontAtlas::for_test());
        line_gauge(&mut fighting, Some(0.5), Some(0.5));
        assert_eq!(fighting.vertices.len(), winding, "the two readings are not the same bar");
        let wind_colour = painter.vertices.last().expect("drawn").tint;
        let strain_colour = fighting.vertices.last().expect("drawn").tint;
        assert!(wind_colour != strain_colour, "the wind-up and the strain look the same");
    }

    #[test]
    fn a_notice_sits_clear_of_the_hotbar_and_the_crosshair() {
        // Over the bar it hides the thing the message is usually about;
        // over the middle of the screen it is in the way of aiming.
        let mut p = painter();
        notice(&mut p, "no room for that", 1.0);
        let (low, high) = vertical_extent(&p.vertices);
        assert!(low > BOTTOM + SLOT, "the notice overlaps the hotbar");
        assert!(high < 0.0, "the notice reaches the crosshair");
    }

    /// ...and clear of the gauges, which is the half nobody checked.
    ///
    /// **The notice was drawn across the temperature scale.** Its
    /// height was a chosen offset from the health gauge, fixed when
    /// there was one strip above it; there are three now, and the
    /// plate's lower edge had ended up below the top of them. Both
    /// bounds it did have were satisfied the whole time -- above the
    /// hotbar, below the crosshair -- which is the shape of a guard
    /// test that guards the wrong two things.
    ///
    /// Measured on what is drawn rather than on the offset, because the
    /// offset was the thing that was wrong. That `STACK_TOP` is where
    /// the gauges really end is `a_figure_stays_inside_the_gap_around_its_strip`'s
    /// to say.
    #[test]
    fn a_notice_is_not_printed_across_the_gauges() {
        let mut p = painter();
        notice(&mut p, "you are not carrying that", 1.0);
        // The gauges are beside the belt now, so "not across them" is a
        // question about both directions: the plate and the panel may
        // share a row or a column, never both.
        let (bottom, top) = vertical_extent(&p.vertices);
        let (left, right) = total_extent(&p.vertices);
        let apart = bottom >= GAUGE_PANEL.y1 || top <= GAUGE_PANEL.y0 || left >= GAUGE_PANEL.x1 || right <= GAUGE_PANEL.x0;
        assert!(apart, "the notice spans {left}..{right} x {bottom}..{top}, over the gauges' panel {GAUGE_PANEL:?}");
    }

    /// **...and neither is the first minute's line**, which is the
    /// same mistake made again one row up.
    ///
    /// It was placed "just over the belt" -- `hotbar::TOP + 0.055` -- and
    /// the HUD snapshot showed it printed straight across the stamina
    /// strip and the breath gauge, because the strip nothing else uses is
    /// not over the belt. Measured on what is drawn, against the notice's
    /// plate as well as the gauges: the two can be up at once, and a
    /// refusal while a new player is being told to pick up a stone must
    /// not land on the same row.
    ///
    /// In every language, because the plate is as wide as its words and
    /// the words are not the same length twice: `there are stones lying
    /// on the ground` is the English of a line Polish spells half again
    /// longer, and a plate wider than the belt is a plate lying on the
    /// world.
    #[test]
    fn the_first_minutes_line_clears_the_gauges_the_notice_and_the_belt() {
        for language in crate::ui::lang::Language::ALL.iter().copied() {
            let mut p = painter();
            first_minute_line(&mut p, language.text(crate::ui::lang::Msg::StepStone));
            let (low, high) = vertical_extent(&p.vertices);
            assert!(low > STACK_TOP, "{language:?}: the line starts at {low}, over gauges reaching {STACK_TOP}");
            assert!(
                low > NOTICE_Y + NOTICE_HALF_HEIGHT,
                "{language:?}: the line starts at {low}, on the notice's plate which reaches {}",
                NOTICE_Y + NOTICE_HALF_HEIGHT,
            );
            assert!(high < 0.0, "{language:?}: the line reaches the crosshair");
            // ...and its plate fits the window at its narrowest, which
            // is the square one -- the belt is 0.93 across and a line
            // wider than the glass is a line on the world.
            let widest = p
                .vertices
                .iter()
                .fold(0.0f32, |so_far, v| so_far.max(v.position[0].abs()));
            assert!(widest < 1.0, "{language:?}: the plate is {widest} from the middle, past a square window's edge");
        }
    }

    #[test]
    fn a_server_with_a_different_maximum_still_gets_a_sane_bar() {
        // `max` comes off the wire, so it is not this module's to trust.
        for max in [1.0, 6.0, 20.0, 100.0] {
            let mut p = painter();
            health_bar(&mut p, max, max, max);
            assert!(!p.vertices.is_empty(), "max {max} drew nothing");
            assert_eq!(
                lit_segments(&p.vertices, 1.0),
                SEGMENTS,
                "max {max} did not fill the gauge"
            );
        }
    }

    #[test]
    fn nonsense_health_does_not_panic_or_overflow_the_bar() {
        for (current, max, recent) in [
            (-5.0, 0.0, 0.0),
            (1e9, 20.0, 1e9),
            (20.0, -1.0, 20.0),
            (f32::NAN, 20.0, 20.0),
        ] {
            let mut p = painter();
            health_bar(&mut p, current, max, recent);
            let (lo, hi) = vertical_extent(&p.vertices);
            assert!(lo.is_finite() && hi.is_finite(), "({current}, {max}) broke the bar");
            let (left, right) = total_extent(&p.vertices);
            // The mark beside the gauge is the leftmost thing drawn --
            // see `the_gauges_are_laid_out_against_the_hotbar`.
            assert!(
                left >= BAR_LEFT - ICON_GAP - ICON_SIZE - 0.01 && right <= GAUGE_PANEL.x1,
                "({current}, {max}) drew from {left} to {right}"
            );
        }
    }
}


