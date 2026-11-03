//! The map: the land this player has seen, from above.
//!
//! ## North is up, and it does not turn
//!
//! The map could rotate with the player, the way a car's navigation
//! does. It does not, because what a map in this game is *for* is the
//! walk back -- to a bag, to a base, to the spawn -- and a walk back is
//! planned against landmarks that stay where they are: the lake is north
//! of the hill whichever way you were facing when you looked. The arrow
//! turns instead. There is no compass on the HUD any more to answer "which
//! way do I turn now" (see the note in `journal`): that is read off this
//! map, against the land -- with north found off the sky, or off a water
//! compass in the hand once there is iron (`logic::bearing`).
//!
//! ## What is drawn, and where it is drawn
//!
//! A sketch on paper: the land in ink and wash, cut into tiles that are
//! drawn once and kept (`map_sketch`), laid over a sheet of paper that
//! moves with them. This file decides only *where*: which tiles the view
//! wants ([`wanted`]), where each lands on the page, and the marks, the
//! walk and the buttons drawn over them. A tile is placed through
//! [`MapView::to_screen`], the same function every mark and every
//! hit-test goes through, so the land under the cursor is the land the
//! drag and the wheel think is there --
//! `a_tile_is_drawn_where_its_ground_is` holds the two to each other.
//!
//! It was flat colour once: a quad for every run of one ground along a
//! row of cells, laid out again on every frame the map moved. Cells are
//! still **a power of two of blocks, lined up with the world's own grid,
//! and drawn from the column at their corner** once a block is smaller
//! than a texel, for the reason they were then: any other sampling makes
//! the coast boil as the map is dragged.
//!
//! ## On a globe the map is the walked grid, and that is the projection
//!
//! A planet of the `Globe` edition closes each chunk row round its own
//! parallel (`wrap::Wrap::rings_about_home`), so the paper laid flat under
//! a block a column is **a sinusoidal projection centred on home**: true
//! underfoot, true north-south everywhere, and leaning by λ·sin φ the
//! further east or west of home the ground is. Nothing here reprojects it.
//! The map is for the walk back, and a walk is made in blocks: a chart
//! bent to some other projection would draw a lake beside the path where
//! the path does not pass it. Every row is wrapped by its own ring --
//! the tiles' columns (`ExploredMap::sample`), the walk, the marks and the
//! question whether a tile was walked at all (`ExploredMap::walked_any`) --
//! so across the server's range edge, half a ring from home, the ground
//! runs on as it does underfoot. The one line where neighbouring rows meet
//! out of step is the seam, and it is under open sea (`worldgen::seam`).
//!
//! ## Buttons *and* a pinch, and why the old argument stopped holding
//!
//! This used to say "buttons and not a pinch", and the reason given was
//! that two fingers were already spoken for: `touch::Pointer` reads the
//! second one as the shift modifier, so a pinch would have been a third
//! meaning for one gesture. That argument was about a screen the journal
//! is not on. The map is dragged in two directions and `Pointer` hands
//! out vertical scrolls only, so the journal never went through it -- it
//! reads the raw finger itself (see `journal::Journal::touch`), and a
//! second finger there was *dropped on the floor*. Nothing is being taken
//! away from anything by giving it the meaning every map on the phone
//! already has.
//!
//! `+`, `-` and the wheel stay exactly as they were: a pinch is not
//! available to a mouse, and a player who wants one step of zoom should
//! not have to make a gesture to get it.
//!
//! ## Why the pinch does not rotate the map
//!
//! Two fingers can say "turn", and this one refuses to hear it, because
//! north is up and stays up (see the top of this file). What it reads is
//! the two numbers a map needs: how far apart the fingers are, and where
//! the middle of them is. See [`Pinch`].

use crate::logic::map::{ExploredMap, Landmarks};
use crate::ui::hotbar::{HotbarVertex, UNTEXTURED};
use crate::ui::map_sketch::{self, Sketchbook, TileKey};
use primitive_shared::trail::MarkKind;

use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};

/// Where the map is centred when it is following, and whether that is
/// the player.
///
/// **Two meanings in one struct, on purpose.** When `known` is true this
/// is the player: `x`, `z` and `yaw` are theirs, the `ME` button comes
/// back to them, and the arrow is drawn. When it is false the player does
/// not know where they are (see `Journal::placed`), and `x` and `z` are
/// the map's *home* instead -- the last mark they made, or the spawn.
///
/// Doing it this way rather than passing a second point everywhere keeps
/// one rule in one place: everything that centres, drags, zooms and
/// hit-tests already goes through this one struct, and a map with two
/// candidate centres threaded through six methods is a map that gets one
/// of them wrong and stops responding where it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerMark {
    pub x: f32,
    pub z: f32,
    /// The camera's yaw: forward is `(cos yaw, sin yaw)` on the ground.
    pub yaw: f32,
    /// Whether `x` and `z` are the player rather than the map's home.
    pub known: bool,
}

/// Interface units per block, closest and furthest.
///
/// Out to a block about a pixel across on a 720-line window, which shows
/// a walk of a kilometre and a half end to end; in to a block the size of
/// a finger tip, which is close enough to count the trees on a ridge.
pub const MIN_SCALE: f32 = 0.0025;
pub const MAX_SCALE: f32 = 0.08;
/// What a fresh map opens at: about a hundred and forty blocks top to
/// bottom, which is the view distance and then some.
const DEFAULT_SCALE: f32 = 0.012;
/// How much one press of `+` or one line of the wheel zooms.
const ZOOM_STEP: f32 = 1.5;

// The colours drawn over the paper, in the linear light the interface's
// numbers are (`widgets::contrast`). Sepia ink, as the tiles' own
// strokes are (`map_sketch::INK`), a red-brown for the walk, and yellow
// for the arrow.
/// The pen: sRGB 66, 47, 32.
const INK: [f32; 4] = [0.0545, 0.0284, 0.0144, 1.0];
/// The pen, lighter, for a line of help written on the paper.
const FADED_INK: [f32; 4] = [0.155, 0.102, 0.061, 0.95];
const FRAME: [f32; 4] = INK;
const FRAME_FINE: [f32; 4] = [0.0545, 0.0284, 0.0144, 0.55];
/// The arrow: sRGB 240, 196, 40, in an ink outline.
///
/// **Yellow again.** It was yellow before the map was paper, and the paper
/// made it the walk's red-brown, "the same hand's" -- and the owner, who had
/// known it as the yellow arrow, looked for it and reported it gone. A
/// brown arrow on a sepia sheet over a red-brown line ending under it is
/// an arrow the eye has to hunt for; this is the one thing on the page a
/// player looks for first. A saturated yellow, not the old pale one,
/// because the old one was drawn on a dark map and the sheet is the colour
/// of sand.
const PLAYER: [f32; 4] = [0.871, 0.552, 0.021, 1.0];
const OUTLINE: [f32; 4] = [0.0545, 0.0284, 0.0144, 0.95];
/// The walk: sRGB 150, 52, 36, a red-brown pen line.
const WALK: [f32; 4] = [0.305, 0.034, 0.018, 0.9];
/// What a cairn's name is written on: a slip of paper a shade paler than
/// the sheet, so it reads over a wood and over the sea alike.
const LABEL_PLATE: [f32; 4] = [0.871, 0.791, 0.610, 0.88];
/// How big a cairn's name is written: a note about something else on
/// the page, which is what `size::note()` is. It was 0.7, a size nothing
/// else in the game used.
fn label_scale() -> f32 {
    widgets::size::note()
}

/// A button laid over the corner of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    ZoomIn,
    ZoomOut,
    /// Back to following the player.
    Centre,
}

pub const CONTROLS: [Control; 3] = [Control::ZoomIn, Control::ZoomOut, Control::Centre];

/// Where one of the map's buttons is, inside the area the map is drawn
/// in. One definition, for the drawing and the hit-test both.
pub fn control_rect(control: Control, body: Rect) -> Rect {
    let side = widgets::tappable(0.10);
    let gap = 0.016;
    let index = CONTROLS.iter().position(|c| *c == control).unwrap_or(0) as f32;
    let x1 = body.x1 - gap;
    let y1 = body.y1 - gap - index * (side + gap);
    Rect::new(x1 - side, y1 - side, x1, y1)
}

/// Which button a point is over.
pub fn control_at(at: (f32, f32), body: Rect) -> Option<Control> {
    CONTROLS
        .into_iter()
        .find(|control| control_rect(*control, body).contains(at.0, at.1))
}

/// Which way the player's arrow points on the map, as a unit vector in
/// interface space: x to the right, y up the screen.
///
/// Screen x is world x and screen up is world *north*, which is -z -- so
/// the ground's forward `(cos yaw, sin yaw)` is drawn as `(cos, -sin)`.
pub fn heading(yaw: f32) -> (f32, f32) {
    (yaw.cos(), -yaw.sin())
}

/// Two fingers on the map, as the only two numbers a pinch is made of.
///
/// Not the two points: a pair of points also carries an angle, and this
/// map does not turn (see the module docs). Reducing them here means the
/// view cannot accidentally be handed one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pinch {
    /// Half way between the fingers, in interface units.
    pub mid: (f32, f32),
    /// How far apart they are.
    pub span: f32,
}

impl Pinch {
    pub fn between(one: (f32, f32), two: (f32, f32)) -> Self {
        Self {
            mid: ((one.0 + two.0) / 2.0, (one.1 + two.1) / 2.0),
            span: (one.0 - two.0).hypot(one.1 - two.1),
        }
    }
}

/// How close two fingers may be and still be two fingers.
///
/// A hundredth of the interface's own height. Below that the span is
/// mostly the noise of two fingertips rolling, and the ratio of two
/// noises is a zoom that jumps about by a factor of three between
/// frames -- which is what a pinch reads as when it starts from a
/// double-tap that did not quite land as one.
const MIN_SPAN: f32 = 0.01;

/// What the map is looking at, and how closely.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapView {
    /// The world point in the middle of the map, or `None` to follow the
    /// player -- which is where it opens, and where `ME` puts it back.
    centre: Option<(f32, f32)>,
    scale: f32,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            centre: None,
            scale: DEFAULT_SCALE,
        }
    }
}

impl MapView {
    pub fn centre(&self, player: PlayerMark) -> (f32, f32) {
        self.centre.unwrap_or((player.x, player.z))
    }

    #[cfg(test)]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn is_following(&self) -> bool {
        self.centre.is_none()
    }

    /// Where a world point is drawn.
    pub fn to_screen(self, body: Rect, player: PlayerMark, world: (f32, f32)) -> (f32, f32) {
        let (cx, cz) = self.centre(player);
        (
            body.centre_x() + (world.0 - cx) * self.scale,
            body.centre_y() - (world.1 - cz) * self.scale,
        )
    }

    /// Where on the ground a point on the map is.
    pub fn to_world(self, body: Rect, player: PlayerMark, at: (f32, f32)) -> (f32, f32) {
        let (cx, cz) = self.centre(player);
        (
            cx + (at.0 - body.centre_x()) / self.scale,
            cz - (at.1 - body.centre_y()) / self.scale,
        )
    }

    /// Moves the land with a pointer that moved by `(dx, dy)`.
    ///
    /// The land follows the finger, the way paper does. It stops following
    /// the player the moment it is dragged: a map that snapped back to the
    /// player every frame could never be used to look at anywhere else.
    pub fn drag_by(&mut self, dx: f32, dy: f32, player: PlayerMark) {
        let (cx, cz) = self.centre(player);
        self.centre = Some((cx - dx / self.scale, cz + dy / self.scale));
    }

    /// Zooms by `factor`, keeping the ground under `about` where it is.
    ///
    /// About the pointer rather than the middle, because the thing a player
    /// zooms towards is the thing they are pointing at; zooming about the
    /// middle slides that thing off towards the edge and makes them chase
    /// it. With no pointer -- a button, a key -- the middle is what there is.
    pub fn zoom(&mut self, factor: f32, about: Option<(f32, f32)>, body: Rect, player: PlayerMark) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let about = about.unwrap_or((body.centre_x(), body.centre_y()));
        let anchored = self.to_world(body, player, about);
        let scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        if (scale - self.scale).abs() < f32::EPSILON {
            return;
        }
        self.scale = scale;
        // Only move the centre if it had been moved already, or the zoom
        // was about somewhere other than the middle: zooming a map that is
        // following the player about the player keeps it following.
        if self.centre.is_some() || about != (body.centre_x(), body.centre_y()) {
            self.centre = Some((
                anchored.0 - (about.0 - body.centre_x()) / scale,
                anchored.1 + (about.1 - body.centre_y()) / scale,
            ));
        }
    }

    /// What pressing a button does.
    pub fn press(&mut self, control: Control, body: Rect, player: PlayerMark) {
        match control {
            Control::ZoomIn => self.zoom(ZOOM_STEP, None, body, player),
            Control::ZoomOut => self.zoom(1.0 / ZOOM_STEP, None, body, player),
            Control::Centre => self.centre = None,
        }
    }

    /// The wheel, about the pointer.
    pub fn wheel(&mut self, lines: f32, about: Option<(f32, f32)>, body: Rect, player: PlayerMark) {
        // **Away from the player is closer in, and it used to be the
        // other way round.** The sign was taken from a comment that said
        // "wheel away from the player is negative", and that is simply
        // not what arrives: `platform::Event::MouseWheel` says positive
        // is away, the backend passes winit's line delta through
        // untouched, and the hotbar's own handler reads exactly the same
        // convention two arms further up (`forward = lines < 0.0`). So
        // one notch away from the player zoomed *out*, against every
        // other map anybody has used, and the player asked for it back.
        //
        // Clamped because a trackpad can report a dozen lines in one
        // event, and a dozen steps of 1.5 is the whole zoom range in one
        // flick.
        self.zoom(ZOOM_STEP.powf(lines.clamp(-4.0, 4.0)), about, body, player);
    }

    /// Two fingers moved: the land follows both of them.
    ///
    /// ## What a pinch is allowed to say
    ///
    /// Two fingers on a plane say four things -- move, scale, turn, and
    /// shear -- and this map hears the first two. Turning is refused
    /// because north is up (see the top of this file) and shear is not a
    /// gesture. So a pinch is read as the two numbers in [`Pinch`]: the
    /// distance between the fingers, which is the scale, and the point
    /// half way between them, which is where that scale happens.
    ///
    /// ## Why the middle is the anchor
    ///
    /// Because with rotation refused, *both* fingers can only be kept on
    /// the ground they started on while the line between them keeps its
    /// direction -- and a real hand turns it by a few degrees on every
    /// pinch. Something has to give, and what gives is the ends: the
    /// ground under the middle of the fingers is exactly where it was,
    /// and the two fingers slide by whatever the turn was worth. The
    /// alternative -- anchoring one finger and letting the other take the
    /// whole error -- makes the map lurch under whichever finger the
    /// player happened to move second.
    ///
    /// A pinch stops the map following the player, for the reason
    /// [`drag_by`](Self::drag_by) gives: it is a drag as well as a zoom,
    /// and a map that snapped back to the player could not be used to
    /// look anywhere else.
    pub fn pinch(&mut self, before: Pinch, after: Pinch, body: Rect, player: PlayerMark) {
        // Two fingers on the same spot have no distance to scale by, and
        // dividing by it would put a NaN in the centre -- which is a map
        // that never draws again, for the rest of the session.
        if !(before.span > MIN_SPAN && after.span > MIN_SPAN) {
            return;
        }
        // The ground under the old middle, read through the same
        // inverse the drawing uses, before the scale changes under it.
        let anchored = self.to_world(body, player, before.mid);
        let scale = (self.scale * after.span / before.span).clamp(MIN_SCALE, MAX_SCALE);
        if !scale.is_finite() {
            return;
        }
        self.scale = scale;
        self.centre = Some((
            anchored.0 - (after.mid.0 - body.centre_x()) / scale,
            anchored.1 + (after.mid.1 - body.centre_y()) / scale,
        ));
    }

    /// A fingerprint of what the view would draw.
    pub fn key(&self) -> (Option<(u32, u32)>, u32) {
        (
            self.centre.map(|(x, z)| (x.to_bits(), z.to_bits())),
            self.scale.to_bits(),
        )
    }
}

/// Which tiles the view wants, and at which level: the level whose texels
/// are nearest the screen's pixels (`map_sketch::level_for`), unless that
/// would be more tiles than are kept, in which case the next one up.
///
/// One function for the drawing and for `Journal::prepare_map`, which
/// draws what this asks for: two copies of "which tiles are on the page"
/// would be a page with holes where they disagree.
pub fn wanted(view: &MapView, player: PlayerMark, body: Rect, pixels_per_unit: f32) -> Vec<TileKey> {
    let nw = view.to_world(body, player, (body.x0, body.y1));
    let se = view.to_world(body, player, (body.x1, body.y0));
    let rect = (nw.0, nw.1, se.0, se.1);
    let mut level = map_sketch::level_for(view.scale * pixels_per_unit);
    loop {
        let keys = map_sketch::tiles_over(level, rect);
        // Three quarters of the room, so the tiles that just left the page
        // are still there when a drag brings them back.
        if keys.len() <= map_sketch::SLOTS * 3 / 4 || level + 1 >= map_sketch::LEVELS {
            return keys;
        }
        level += 1;
    }
}

/// The paper under the whole page: one texel a screen pixel, anchored to
/// the world's origin so it moves with the land when the map is dragged
/// -- it is the sheet being moved, not a window over it.
fn paper(p: &mut Painter, view: &MapView, player: PlayerMark, body: Rect, pixels_per_unit: f32) {
    let (cx, cz) = view.centre(player);
    let side = map_sketch::TILE as f64 / f64::from(pixels_per_unit);
    // Where the world's origin is on the screen, in f64: a planet's far
    // side puts it thousands of units away, and the share of a sheet a
    // point is at is a small difference of two large numbers.
    let origin_x = f64::from(body.centre_x()) - f64::from(cx) * f64::from(view.scale);
    let origin_y = f64::from(body.centre_y()) + f64::from(cz) * f64::from(view.scale);
    let u0 = (f64::from(body.x0) - origin_x) / side;
    let v0 = (origin_y - f64::from(body.y1)) / side;
    // Brought back near zero by whole sheets, which the sampler's repeat
    // makes the same picture.
    let (u0, v0) = (u0 - u0.floor(), v0 - v0.floor());
    let u1 = u0 + f64::from(body.width()) / side;
    let v1 = v0 + f64::from(body.height()) / side;
    p.picture(body, map_sketch::MAP_BASE + map_sketch::PAPER_LAYER, (u0 as f32, v0 as f32, u1 as f32, v1 as f32), [1.0; 4]);
}

/// The tiles on the page: the page the view wants, if every tile of it is
/// drawn; otherwise the last whole page there was, at its own level,
/// stretched or squeezed to the view -- never a mix of the two, and never
/// the new page a square at a time (see "A page is shown whole" in
/// `map_sketch`).
pub fn on_the_page(view: &MapView, player: PlayerMark, body: Rect, sketch: &Sketchbook, pixels_per_unit: f32) -> Vec<(TileKey, u32)> {
    let keys = wanted(view, player, body, pixels_per_unit);
    let whole = keys.iter().all(|&key| sketch.is_blank(key) || sketch.shown_layer(key).is_some());
    if whole {
        return keys.into_iter().filter_map(|key| sketch.shown_layer(key).map(|layer| (key, layer))).collect();
    }
    sketch.page_level().map_or_else(Vec::new, |level| sketch.shown_at(level))
}

/// One tile onto the page, cut to the frame.
fn tile(p: &mut Painter, view: &MapView, player: PlayerMark, body: Rect, key: TileKey, layer: u32) {
    let uv = (0.0, 0.0, 1.0, 1.0);
    let (x0, z0) = key.origin();
    let b = map_sketch::blocks_across(key.level) as f32;
    let nw = view.to_screen(body, player, (x0 as f32, z0 as f32));
    let se = view.to_screen(body, player, (x0 as f32 + b, z0 as f32 + b));
    let clipped = Rect::new(nw.0.max(body.x0), se.1.max(body.y0), se.0.min(body.x1), nw.1.min(body.y1));
    if clipped.x1 <= clipped.x0 || clipped.y1 <= clipped.y0 {
        return;
    }
    // The cut's share of the tile, carried into the tile's own share of
    // whichever picture is standing for it.
    let (w, h) = (se.0 - nw.0, nw.1 - se.1);
    let share = |x: f32, y: f32| ((x - nw.0) / w, (nw.1 - y) / h);
    let (a, b) = (share(clipped.x0, clipped.y1), share(clipped.x1, clipped.y0));
    let (du, dv) = (uv.2 - uv.0, uv.3 - uv.1);
    p.picture(
        clipped,
        map_sketch::MAP_BASE + layer,
        (uv.0 + a.0 * du, uv.1 + a.1 * dv, uv.0 + b.0 * du, uv.1 + b.1 * dv),
        [1.0; 4],
    );
}

/// One mark off the ink sheet, centred on `at`, `size` across.
pub fn stamp(p: &mut Painter, index: usize, at: (f32, f32), size: f32) {
    p.picture(
        Rect::centred(at.0, at.1, size, size),
        map_sketch::MAP_BASE + map_sketch::INK_LAYER,
        map_sketch::ink_uv(index),
        [1.0; 4],
    );
}

/// The walk, dotted: the way this player actually went with a map on them,
/// as their own client watched them go (`ExploredMap::walked_to`).
///
/// **The newest stretch is left off while the player does not know where
/// they are.** The pen line ends where the feet are, and a line that always
/// ended at the player would be the arrow under another name -- the very
/// thing `Journal::placed` keeps off the paper until a mark of their own is
/// in sight. A sight's length of it goes missing instead, which is about
/// what the cleared ground round it already gives away and no more.
fn walk(p: &mut Painter, view: &MapView, map: &ExploredMap, player: PlayerMark, body: Rect, pixels_per_unit: f32) {
    let points = map.walk();
    if points.is_empty() {
        return;
    }
    let pixel = 1.0 / pixels_per_unit.max(1.0);
    let (dash, gap, half) = (7.0 * pixel, 5.0 * pixel, 0.9 * pixel);
    let wrap = map.wrap();
    // How much of the end to leave off, in blocks of path.
    let mut hidden = if player.known { 0.0 } else { primitive_shared::trail::SIGHT as f32 };
    let mut end = points.len();
    while hidden > 0.0 && end >= 2 {
        let (a, b) = (points[end - 2], points[end - 1]);
        if a == BREAK || b == BREAK {
            end -= 1;
            continue;
        }
        hidden -= ((a.0 - b.0) as f32).hypot((a.1 - b.1) as f32);
        end -= 1;
    }
    let mut last: Option<(f32, f32)> = None;
    let mut previous_world: Option<f64> = None;
    let mut phase = 0.0f32;
    for &point in &points[..end] {
        if point == BREAK {
            last = None;
            previous_world = None;
            continue;
        }
        // Each point a lap away from the one before it never, whichever
        // side of the date line the walk crossed (`Wrap::near`).
        let x = wrap.near(f64::from(point.0) + 0.5, primitive_shared::wrap::Row::of_block(point.1), previous_world.unwrap_or(f64::from(player.x)));
        previous_world = Some(x);
        let here = view.to_screen(body, player, (x as f32, point.1 as f32 + 0.5));
        let Some(from) = last else {
            last = Some(here);
            continue;
        };
        // Points closer than three pixels are one point: a walk zoomed
        // out is thousands of them on a few hundred pixels.
        let length = (here.0 - from.0).hypot(here.1 - from.1);
        if length < 3.0 * pixel {
            continue;
        }
        last = Some(here);
        let Some((a, b)) = clip(from, here, body) else {
            phase = (phase + length) % (dash + gap);
            continue;
        };
        // The dashes run on along the whole walk rather than starting
        // afresh at every point, or a walk sampled every few blocks would
        // be a row of equal stubs, one a point.
        let period = dash + gap;
        let s0 = (a.0 - from.0).hypot(a.1 - from.1);
        let s1 = s0 + (b.0 - a.0).hypot(b.1 - a.1);
        let dir = ((here.0 - from.0) / length, (here.1 - from.1) / length);
        let side = (-dir.1 * half, dir.0 * half);
        let mut k = ((phase + s0) / period).floor();
        loop {
            let begin = k * period - phase;
            if begin >= s1 {
                break;
            }
            ink_dash(p, from, dir, side, begin.max(s0), (begin + dash).min(s1));
            k += 1.0;
        }
        phase = (phase + length) % period;
    }
}

/// Where a walk is broken -- a death, a bed slept in far away, a teleport
/// -- so the pen lifts instead of ruling a line across the country.
pub use crate::logic::map::WALK_BREAK as BREAK;

fn ink_dash(p: &mut Painter, from: (f32, f32), dir: (f32, f32), side: (f32, f32), start: f32, stop: f32) {
    if stop <= start {
        return;
    }
    let a = (from.0 + dir.0 * start, from.1 + dir.1 * start);
    let b = (from.0 + dir.0 * stop, from.1 + dir.1 * stop);
    let corners = [
        (a.0 + side.0, a.1 + side.1),
        (b.0 + side.0, b.1 + side.1),
        (b.0 - side.0, b.1 - side.1),
        (a.0 - side.0, a.1 - side.1),
    ];
    triangle(p, corners[0], corners[1], corners[2], WALK);
    triangle(p, corners[0], corners[2], corners[3], WALK);
}

/// A segment cut to a rectangle (Liang and Barsky), or `None` if none of
/// it is inside.
fn clip(a: (f32, f32), b: (f32, f32), r: Rect) -> Option<((f32, f32), (f32, f32))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-dx, a.0 - r.x0), (dx, r.x1 - a.0), (-dy, a.1 - r.y0), (dy, r.y1 - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 < t1).then_some(((a.0 + dx * t0, a.1 + dy * t0), (a.0 + dx * t1, a.1 + dy * t1)))
}

/// One triangle, counter-clockwise whatever order it was given in -- the
/// interface pipeline is set up for the winding its quads have, and a
/// triangle wound the other way is a triangle that might not be there.
fn triangle(p: &mut Painter, a: (f32, f32), b: (f32, f32), c: (f32, f32), tint: [f32; 4]) {
    let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
    let (b, c) = if area < 0.0 { (c, b) } else { (b, c) };
    for point in [a, b, c] {
        p.vertices.push(HotbarVertex {
            position: [point.0, point.1],
            uv: [0.0, 0.0],
            tex_layer: UNTEXTURED,
            tint,
        });
    }
}

/// An arrow at `at` pointing along `dir`, with an ink copy behind it so it
/// reads over snow and over forest alike.
///
/// **Notched, not a plain triangle.** It was a triangle first, and a
/// picture of it at the size it is drawn settled that: a triangle whose
/// three corners are nearly equally far apart has no front, and the eye
/// reads whichever corner is on top as the point -- so a player facing
/// south-east saw an arrow pointing north. A notch in the back leaves one
/// corner that can only be the tip.
pub fn arrow(p: &mut Painter, at: (f32, f32), dir: (f32, f32), size: f32, tint: [f32; 4]) {
    let side = (-dir.1, dir.0);
    let point = |along: f32, across: f32, grow: f32| {
        (
            at.0 + (dir.0 * along + side.0 * across) * size * grow,
            at.1 + (dir.1 * along + side.1 * across) * size * grow,
        )
    };
    for (grow, colour) in [(1.35, OUTLINE), (1.0, tint)] {
        let tip = point(1.0, 0.0, grow);
        let notch = point(-0.3, 0.0, grow);
        triangle(p, tip, point(-0.75, 0.62, grow), notch, colour);
        triangle(p, tip, notch, point(-0.75, -0.62, grow), colour);
    }
}

/// Draws the map into `body`: the paper, the tiles over it, the walk, the
/// marks and the buttons.
#[allow(clippy::too_many_arguments)] // a view, the land and its drawing, three marks, a place, a pointer, a language, the pixels
pub fn paint(
    p: &mut Painter,
    view: &MapView,
    map: &ExploredMap,
    sketch: &Sketchbook,
    player: PlayerMark,
    landmarks: &Landmarks,
    body: Rect,
    cursor: Option<(f32, f32)>,
    language: Language,
    pixels_per_unit: f32,
) {
    paper(p, view, player, body, pixels_per_unit);
    if map.surveyed() > 0 {
        for (key, layer) in on_the_page(view, player, body, sketch, pixels_per_unit) {
            tile(p, view, player, body, key, layer);
        }
    }
    walk(p, view, map, player, body, pixels_per_unit);

    // Marks are kept inside the frame: a bag off the edge of the map is
    // drawn at the edge, smaller, on the line towards it -- which is more
    // use than not drawing it at all.
    let inset = 0.03;
    let place = |world: (f32, f32)| -> ((f32, f32), bool) {
        // The copy beside the player on a planet: a mark is kept in the
        // server's range, and a player a lap east of it is still beside it.
        let world = (map.wrap().near(f64::from(world.0), primitive_shared::wrap::Row::of(world.1), f64::from(player.x)) as f32, world.1);
        let (x, y) = view.to_screen(body, player, world);
        let inside = x > body.x0 + inset && x < body.x1 - inset && y > body.y0 + inset && y < body.y1 - inset;
        (
            (x.clamp(body.x0 + inset, body.x1 - inset), y.clamp(body.y0 + inset, body.y1 - inset)),
            inside,
        )
    };
    if let Some(spawn) = landmarks.spawn {
        let (at, inside) = place((spawn.0 as f32 + 0.5, spawn.2 as f32 + 0.5));
        stamp(p, map_sketch::cell::SPAWN, at, if inside { 0.06 } else { 0.04 });
    }
    for bag in &landmarks.bags {
        let (at, inside) = place((bag.0 as f32 + 0.5, bag.2 as f32 + 0.5));
        stamp(p, map_sketch::cell::BAG, at, if inside { 0.065 } else { 0.045 });
    }
    // **The marks, only where they are on the map.** A bag off the edge
    // is drawn at the edge because it is the one place a player must get
    // back to; marks are many -- a road is blazed a dozen trees at a time
    // -- and a frame lined with every one of them is a frame nobody can
    // read. A cairn is drawn as its own heap of stones and a blaze as a
    // trunk with a stripe down it, so the two are told apart without
    // reading anything. Named ones carry their name beside them, on a
    // slip of paper, clipped at the frame.
    for mark in map.marks() {
        let (at, inside) = place((mark.at.0 as f32 + 0.5, mark.at.2 as f32 + 0.5));
        if !inside {
            continue;
        }
        match mark.kind {
            MarkKind::Cairn => stamp(p, map_sketch::cell::CAIRN, at, 0.06),
            MarkKind::Blaze => stamp(p, map_sketch::cell::BLAZE, at, 0.055),
        }
        if mark.name.is_empty() {
            continue;
        }
        let left = at.0 + 0.032;
        let text = widgets::fit(&mark.name, label_scale(), (body.x1 - inset - left).max(0.0));
        if text.is_empty() {
            continue;
        }
        let cap = widgets::PIXEL * label_scale() * crate::engine::font::CAP_HEIGHT as f32;
        let ink = widgets::ink_width(&text, label_scale());
        p.quad(Rect::new(left - 0.006, at.1 - cap / 2.0 - 0.008, left + ink + 0.006, at.1 + cap / 2.0 + 0.008), LABEL_PLATE);
        p.text(&text, left, at.1 + cap / 2.0, label_scale(), INK);
    }
    // **The arrow is drawn only when the player knows where they are.**
    // What decides that is `Journal::placed`: a mark of their own within
    // sight. A map that always said "you are here" would be a compass, a
    // sextant and a clock in one, made of a hide and a lump of charcoal --
    // and it would take the one thing this whole feature is for out of the
    // game, which is looking at the land and recognising it.
    if player.known {
        let (at, _) = place((player.x, player.z));
        arrow(p, at, heading(player.yaw), 0.034, PLAYER);
    }

    // **Two different empties, and they need two different sentences.**
    // A trail with nothing in it is a hide that has not been carried
    // anywhere yet, which is the thing a new map owner has to be told;
    // an empty survey with a trail is a client that has not been sent the
    // chunks back yet, which fixes itself. Telling a player "walk and it
    // fills in" while they stand on ground they walked yesterday would be
    // the game lying about its own rule.
    if map.trail().is_empty() {
        let text = widgets::fit(language.text(Msg::MapNoWalk), widgets::size::body(), body.width() - 0.3);
        p.text_centred(&text, body.centre_x(), body.centre_y() + 0.1, widgets::size::body(), FADED_INK);
    } else if map.surveyed() == 0 {
        let text = widgets::fit(language.text(Msg::MapUnexplored), widgets::size::body(), body.width() - 0.3);
        p.text_centred(&text, body.centre_x(), body.centre_y() + 0.1, widgets::size::body(), FADED_INK);
    }

    for control in CONTROLS {
        let rect = control_rect(control, body);
        let hovered = cursor.is_some_and(|(x, y)| rect.contains(x, y));
        let label = match control {
            Control::ZoomIn => "+",
            Control::ZoomOut => "-",
            Control::Centre => language.text(Msg::MapCentre),
        };
        // The follow button is lit while the map is following, so it says
        // what state the map is in as well as offering to change it.
        let lit = hovered || (control == Control::Centre && view.is_following());
        p.button(rect, label, lit, true);
    }

    // The sheet's edge: a ruled line and a finer one inside it, the frame
    // a map drawn by hand is given.
    p.border(body, 0.006, FRAME);
    let inner = Rect::new(body.x0 + 0.012, body.y0 + 0.012, body.x1 - 0.012, body.y1 - 0.012);
    p.border(inner, 0.002, FRAME_FINE);
}

/// The legend along the bottom of the journal: five marks and their
/// names, left to right from `left`. Answers where the last name ends,
/// so the help line beside it can keep clear of it.
pub fn legend(p: &mut Painter, left: f32, middle: f32, language: Language) -> f32 {
    let scale = widgets::size::note();
    let mut x = left;
    let mut entry = |p: &mut Painter, draw: &dyn Fn(&mut Painter, (f32, f32)), text: &str| {
        draw(p, (x + 0.015, middle));
        let cap = widgets::PIXEL * scale * crate::engine::font::CAP_HEIGHT as f32;
        p.text(text, x + 0.045, middle + cap / 2.0, scale, widgets::ink::faded());
        x += 0.07 + widgets::measure(text, scale);
    };
    entry(p, &|p, at| arrow(p, at, (0.0, 1.0), 0.02, PLAYER), language.text(Msg::MapYou));
    entry(p, &|p, at| stamp(p, map_sketch::cell::BAG, at, 0.045), language.text(Msg::MapBag));
    entry(p, &|p, at| stamp(p, map_sketch::cell::SPAWN, at, 0.045), language.text(Msg::MapSpawn));
    entry(p, &|p, at| stamp(p, map_sketch::cell::CAIRN, at, 0.045), language.text(Msg::MapCairn));
    entry(p, &|p, at| stamp(p, map_sketch::cell::BLAZE, at, 0.045), language.text(Msg::MapBlaze));
    // `x` has run one entry's gap past the last name.
    x - 0.07 + 0.045
}

#[cfg(test)]
#[path = "map_screen_tests.rs"]
mod tests;
