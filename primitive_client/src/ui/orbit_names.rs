//! **Where the names of the planet are written**, so that none of them
//! crosses a line it should not.
//!
//! The first chart wrote every name centred on the point `placenames` chose
//! for it and skipped one only if it hit an earlier name. So a desert's
//! name ran off the rim of the globe, a land's name sat astride its own
//! coast, a sea's name lay across the shore it was named for, and two
//! names touched ("HORNAVEI" on a sea's) -- the owner's picture of it is
//! the before of this module.
//!
//! ## The rule
//!
//! Every frame the names facing the eye are placed **greedily, most
//! important first** -- continents, then seas, then ranges, then the
//! named countries, the bigger before the smaller -- each at the first of
//! a few **candidate places** that passes every test, or not at all:
//!
//! 1. on the glass and off what the screen keeps clear (the hint's plate,
//!    the buttons in the globe's corner, the landing cross);
//! 2. **inside the rim**: all four corners of its box within a share of
//!    the disc's radius, so no name is ever cut by the edge of the ball;
//! 3. **over no coast and no river**: no piece of the inked coast
//!    (`Orbit::coast`, the lines the chart draws) or of a great river
//!    (`Orbit::rivers`) meets its box, with a margin round it -- and
//!    a box no coast meets is all land or all sea, so this also keeps an
//!    island out from under a sea's name;
//! 4. **on its own side**: a sea's name on water, a land's on land
//!    (the middle of the box read off the overview) -- and a range's or a
//!    named country's over its own ground if any candidate is, its middle
//!    and both ends, before it settles for any land;
//! 5. **over no other name**: its box, with air round it, meets no box
//!    already placed.
//!
//! The candidates are the name where it was put, then nudged round it,
//! nearest first, out to three lines up and down and most of its width
//! either way (`NUDGES`); and if none of those fits, the same again **shortened** to its root --
//! "Nerissa" for "Nerissa Sea", the land's name a size smaller. A name
//! that fits nowhere is dropped; a planet turned a little further will
//! have room for it.
//!
//! ## Hysteresis
//!
//! The same tests every frame of a turning globe would flick a name on and
//! off as its box grazed a coast or the rim, frame after frame. So a name
//! that was written last frame is **placed before any new one** -- so a
//! name coming round the rim never pushes out one already there, which
//! is the one place the order of importance gives way -- and **kept on
//! easier terms than a new one is let in**: it stays until a corner is nearer the rim than `RIM_KEEP`
//! (against `RIM_ADMIT` to come in), and a coast has to touch its box
//! rather than come within `COAST_ADMIT` of it; and it tries the place it
//! had first, so it does not hop between candidates. A name let in fades in
//! over a few tenths of a second, and one nearing the rim fades out before
//! it is dropped, so neither end of a name's life is a blink. And a name
//! dropped waits `COOL` before it may come back, so whatever grazed it has
//! moved on or it stays out. A test turns the globe half a degree a frame
//! the whole way round and holds every name to runs of at least a few
//! frames written and a few not.
//!
//! ## Rejected
//!
//! * **Placing the names once, on the sphere**, as the marks are. A name is
//!   written upright on the glass whatever the turn, so its box on the
//!   sphere changes with the view; laid out once it would be over a coast
//!   at one turn and clear at another.
//! * **Simulated annealing or a force layout** -- the cartographer's best
//!   answers. Both move names around while the globe turns, and a name
//!   that slides is worse than one that is dropped; both cost far more
//!   than a frame on a phone has.
//! * **A plate under each name**, the first fix for unreadable names and
//!   refused by the owner on the space globe: stickers on a map. The paper
//!   outline the chart writes in is kept.
//! * **Testing the land under every pixel of the box** instead of the inked
//!   coast. What the eye sees as the coast is the line, and the line is
//!   traced between cell centres, half a cell off the cells' own edges: a
//!   box clear of every cell of sea could still sit on the ink.

use std::cell::RefCell;

use primitive_shared::placenames::{Kind, Label};
use primitive_shared::worldgen::Biome;

use super::{chart, pick, project, Disc, NameInk, Orbit, Painter, Rect, View};
use crate::ui::lang::Language;

/// How near the rim a corner of a name's box may come, as a share of the
/// disc's radius: to be let in, and to stay.
pub(super) const RIM_ADMIT: f32 = 0.90;
pub(super) const RIM_KEEP: f32 = 0.96;
/// How far a coast must stay from a name's box, in interface units: to be
/// let in, and to stay.
pub(super) const COAST_ADMIT: f32 = 0.012;
pub(super) const COAST_KEEP: f32 = 0.0;
/// The air kept between two names.
pub(super) const AIR: f32 = 0.01;
/// How long a name takes to come in, in seconds of the globe's clock.
const FADE_IN: f32 = 0.3;
/// How long a dropped name waits before it may be let back in: whatever
/// grazed it -- a coast, the rim, another name moving -- has moved on by
/// then, or the name stays out.
pub(super) const COOL: f32 = 0.4;

/// Which of a name's candidate places it took.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Choice {
    short: bool,
    nudge: usize,
    /// The globe's clock when it was let in.
    since: f32,
}

/// **What was written last frame**: per label (by its place in
/// `Orbit::labels`), the candidate it took. Kept in the orbit behind a
/// `RefCell` because drawing takes the orbit by reference, and the memory
/// is the drawing's own business.
#[derive(Debug, Default)]
pub(super) struct Memory {
    shown: Vec<Option<Choice>>,
    /// Per label, the globe's clock when it was last dropped: a name is not
    /// let back in until `COOL` after.
    gone: Vec<f32>,
    /// Whether there have been names to place yet: the first frame's come
    /// in whole, so a single picture (a snapshot, a photograph) has them.
    started: bool,
}

pub(super) type Remembered = RefCell<Memory>;

/// A name placed for this frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Placed {
    /// Its label's place in `Orbit::labels`.
    pub label: usize,
    pub text: String,
    pub size: f32,
    /// The box it takes, air not included: what the marks and the
    /// hatching keep out of, and what the tests measure.
    pub rect: Rect,
    pub colour: [f32; 3],
    pub alpha: f32,
}

/// The nudges tried, nearest first, in units of the name's own line height
/// (`y`) and width (`x`): a name looks for open water or open land round
/// the point it was given, never further than a few lines from it -- a
/// name a hand's width from its place is a name of somewhere else.
const NUDGES: [(f32, f32); 19] = [
    (0.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (-0.34, 0.0),
    (0.34, 0.0),
    (-0.34, 1.0),
    (0.34, 1.0),
    (-0.34, -1.0),
    (0.34, -1.0),
    (0.0, 2.0),
    (0.0, -2.0),
    (-0.6, 0.0),
    (0.6, 0.0),
    (-0.6, 2.0),
    (0.6, 2.0),
    (-0.6, -2.0),
    (0.6, -2.0),
    (0.0, 3.0),
    (0.0, -3.0),
];

/// The inked coast as it lands on the glass this frame, in a coarse grid of
/// bins so a box asks only the pieces near it.
struct CoastOnGlass {
    pieces: Vec<((f32, f32), (f32, f32))>,
    bins: Vec<Vec<u32>>,
    origin: (f32, f32),
    cell: f32,
    side: usize,
}

impl CoastOnGlass {
    const SIDE: usize = 24;

    fn new(orbit: &Orbit, view: View, disc: Disc) -> Self {
        let side = Self::SIDE;
        let origin = (disc.cx - disc.r, disc.cy - disc.r);
        let cell = 2.0 * disc.r / side as f32;
        let mut pieces = Vec::new();
        let mut bins = vec![Vec::new(); side * side];
        for &[a, b] in orbit.coast.iter().chain(&orbit.rivers) {
            let (ea, eb) = (super::to_eye(view, a), super::to_eye(view, b));
            if ea[2] <= 0.0 || eb[2] <= 0.0 {
                continue;
            }
            let (ga, gb) = (super::draw::on_glass(disc, ea), super::draw::on_glass(disc, eb));
            let index = pieces.len() as u32;
            pieces.push((ga, gb));
            let bin = |v: f32, o: f32| (((v - o) / cell).floor().max(0.0) as usize).min(side - 1);
            for by in bin(ga.1.min(gb.1), origin.1)..=bin(ga.1.max(gb.1), origin.1) {
                for bx in bin(ga.0.min(gb.0), origin.0)..=bin(ga.0.max(gb.0), origin.0) {
                    bins[by * side + bx].push(index);
                }
            }
        }
        Self { pieces, bins, origin, cell, side }
    }

    /// Whether any piece of coast meets `rect`.
    fn meets(&self, rect: Rect) -> bool {
        let bin = |v: f32, o: f32| ((v - o) / self.cell).floor();
        let (bx0, bx1) = (bin(rect.x0, self.origin.0), bin(rect.x1, self.origin.0));
        let (by0, by1) = (bin(rect.y0, self.origin.1), bin(rect.y1, self.origin.1));
        let last = self.side as f32 - 1.0;
        if bx1 < 0.0 || by1 < 0.0 || bx0 > last || by0 > last {
            return false;
        }
        let clamp = |v: f32| v.clamp(0.0, last) as usize;
        for by in clamp(by0)..=clamp(by1) {
            for bx in clamp(bx0)..=clamp(bx1) {
                for &i in &self.bins[by * self.side + bx] {
                    let (a, b) = self.pieces[i as usize];
                    if chart::segment_meets(rect, a, b) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

fn grown(r: Rect, by: f32) -> Rect {
    Rect::new(r.x0 - by, r.y0 - by, r.x1 + by, r.y1 + by)
}

fn meets(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// How far out toward the rim a box's farthest corner is, as a share of
/// the disc's radius.
pub(crate) fn rim_reach(disc: Disc, r: Rect) -> f32 {
    [(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)]
        .iter()
        .map(|&(x, y)| (x - disc.cx).hypot(y - disc.cy) / disc.r)
        .fold(0.0, f32::max)
}

/// The ground a range or a named country is of, as `placenames` found it:
/// what its name would rather be written over.
fn own_ground(kind: Kind) -> Option<fn(Biome) -> bool> {
    use primitive_shared::placenames::Country;
    Some(match kind {
        Kind::Range => |b| matches!(b, Biome::Mountains | Biome::SnowyPeaks),
        Kind::Region(Country::Desert) => |b| b == Biome::Desert,
        Kind::Region(Country::Ice) => |b| b == Biome::IceSheet,
        Kind::Region(Country::Forest) => |b| matches!(b, Biome::Taiga | Biome::Forest),
        Kind::Region(Country::Marsh) => |b| matches!(b, Biome::Swamp | Biome::Bog),
        _ => return None,
    })
}

/// Which side of the coast a label belongs on: `Some(true)` land,
/// `Some(false)` water.
fn side_of(orbit: &Orbit, label: &Label) -> Option<bool> {
    match label.kind {
        Kind::Sea => Some(false),
        Kind::Continent | Kind::Range => Some(true),
        // A named country -- a desert, a forest, an ice -- belongs where
        // its own point is, which for an ice can be frozen sea.
        _ => orbit.cell_at(label.latitude, label.longitude).map(|c| c.land),
    }
}

/// **The names to write this frame**, placed by the rule in the module's
/// head, and remembered for the next.
#[allow(clippy::too_many_arguments)]
pub(crate) fn place(
    orbit: &Orbit,
    view: View,
    disc: Disc,
    area: Rect,
    language: Language,
    scale: f32,
    mark: Option<(f32, f32)>,
    ink: &NameInk,
    clock: f32,
) -> Vec<Placed> {
    let mut memory = orbit.names.borrow_mut();
    if memory.shown.len() != orbit.labels.len() {
        memory.shown = vec![None; orbit.labels.len()];
        memory.gone = vec![f32::MIN; orbit.labels.len()];
    }
    let coast = CoastOnGlass::new(orbit, view, disc);
    let mut taken: Vec<Rect> = orbit.keep_clear.clone();
    if let Some((x, y)) = mark {
        let s = 0.06 * scale.max(0.8);
        taken.push(Rect::new(x - s, y - s, x + s, y + s * 2.6));
    }
    let rank = |l: &Label| match l.kind {
        Kind::Continent => 0,
        Kind::Sea => 1,
        Kind::Range => 2,
        _ => 3,
    };
    let mut order: Vec<usize> = (0..orbit.labels.len()).collect();
    order.sort_by(|&a, &b| {
        let (la, lb) = (&orbit.labels[a], &orbit.labels[b]);
        rank(la).cmp(&rank(lb)).then(lb.area.total_cmp(&la.area))
    });
    let tongue = language.tongue();
    let mut next: Vec<Option<Choice>> = vec![None; orbit.labels.len()];
    let mut placed = Vec::new();
    // Three passes, each in order of importance: the names written last
    // frame where they were; those of them that no longer fit there,
    // anywhere else they fit on the easier terms; then the new names, on
    // the hard ones. So a new name never pushes out one already written,
    // and a written name that has to move never pushes out one that did
    // not.
    for pass in 0..3 {
        for &index in &order {
            let before = memory.shown[index];
            let due = match pass {
                0 | 1 => before.is_some(),
                _ => before.is_none() && clock - memory.gone[index] >= COOL,
            };
            if !due || next[index].is_some() {
                continue;
            }
            let label = &orbit.labels[index];
            let Some(((x, y), facing)) = project(disc, view, label.latitude, label.longitude) else { continue };
            if facing < 0.2 {
                continue;
            }
            let Some(side) = side_of(orbit, label) else { continue };
            let kept = before.is_some();
            let (rim, clearance) = if kept { (RIM_KEEP, COAST_KEEP) } else { (RIM_ADMIT, COAST_ADMIT) };
            let (size, colour) = match label.kind {
                Kind::Continent => (scale * super::style::CONTINENT_SIZE, ink.continent),
                Kind::Sea => (scale * super::style::SEA_SIZE, ink.sea),
                Kind::Range => (scale * super::style::OTHER_SIZE, ink.range),
                _ => (scale * super::style::OTHER_SIZE, ink.country),
            };
            let upper = |t: String| if label.kind == Kind::Continent { t.to_uppercase() } else { t };
            let forms = [
                (upper(label.name(tongue)), size),
                (
                    upper(primitive_shared::placenames::root_name(label.kind, label.index, tongue)),
                    if label.kind == Kind::Continent { size * 0.8 } else { size },
                ),
            ];
            // The candidates: on the first pass only the one it had; else a
            // named country tries them all over its own ground before it
            // settles for any ground on its side of the coast.
            let own = own_ground(label.kind);
            let mut tries: Vec<(bool, usize, bool)> = Vec::with_capacity(NUDGES.len() * 4);
            match (pass, before) {
                (0, Some(c)) => tries.push((c.short, c.nudge, false)),
                _ => {
                    for strict in if own.is_some() { &[true, false][..] } else { &[false][..] } {
                        for short in [false, true] {
                            for nudge in 0..NUDGES.len() {
                                tries.push((short, nudge, *strict));
                            }
                        }
                    }
                }
            }
            for (short, nudge, strict) in tries {
                let (text, size) = &forms[usize::from(short)];
                if text.is_empty() {
                    continue;
                }
                let width = crate::ui::widgets::measure(text, *size);
                let height = crate::ui::widgets::line_height(*size);
                let pad = 0.012 * size;
                let (nx, ny) = NUDGES[nudge];
                let (cx, cy) = (x + nx * width, y + ny * height);
                let rect = Rect::new(cx - width / 2.0 - pad, cy - height / 2.0 - pad, cx + width / 2.0 + pad, cy + height / 2.0 + pad);
                if rect.x0 < area.x0 || rect.x1 > area.x1 || rect.y0 < area.y0 || rect.y1 > area.y1 {
                    continue;
                }
                let reach = rim_reach(disc, rect);
                if reach > rim || taken.iter().any(|t| meets(grown(*t, AIR), rect)) || coast.meets(grown(rect, clearance)) {
                    continue;
                }
                let on_side =
                    pick(disc, view, (cx, cy)).and_then(|(lat, lon)| orbit.cell_at(lat, lon)).is_some_and(|c| c.land == side);
                if !on_side {
                    continue;
                }
                // Its own ground under its middle and both its ends.
                if strict {
                    let ground =
                        |at: (f32, f32)| pick(disc, view, at).and_then(|(lat, lon)| orbit.cell_at(lat, lon)).map(|c| c.biome);
                    let wanted = own.expect("only a country is strict");
                    if ![(cx, cy), (rect.x0 + pad, cy), (rect.x1 - pad, cy)].iter().all(|&at| ground(at).is_some_and(wanted)) {
                        continue;
                    }
                }
                let since = match before {
                    Some(c) => c.since,
                    None if !memory.started => clock - FADE_IN,
                    None => clock,
                };
                // Faded out toward the rim before it is dropped there; a
                // name only just let in is at full strength, so the fade
                // is a kept name's alone.
                let rim_fade = if kept { 1.0 - super::draw::smoothstep(RIM_ADMIT, RIM_KEEP, reach) } else { 1.0 };
                let alpha = ((clock - since) / FADE_IN).clamp(0.0, 1.0) * rim_fade;
                next[index] = Some(Choice { short, nudge, since });
                taken.push(rect);
                placed.push(Placed { label: index, text: text.clone(), size: *size, rect, colour, alpha });
                break;
            }
        }
    }
    for (index, now) in next.iter().enumerate() {
        if memory.shown[index].is_some() && now.is_none() {
            memory.gone[index] = clock;
        }
    }
    memory.shown = next;
    // Started once there were names to place: the planet is read before it
    // is named, and the names that arrive with the last rows are the
    // globe's first, written whole -- which is also the frame a
    // photograph of the formed planet is taken on.
    memory.started |= !orbit.labels.is_empty();
    placed
}

/// The placed names, each outlined a font pixel all round in the ink's
/// outline so it reads over any ground.
pub(crate) fn paint(p: &mut Painter, placed: &[Placed], ink: &NameInk) {
    for name in placed {
        let width = crate::ui::widgets::measure(&name.text, name.size);
        let pad = 0.012 * name.size;
        let left = (name.rect.x0 + name.rect.x1) / 2.0 - width / 2.0;
        let top = name.rect.y1 - pad;
        let one = crate::ui::widgets::PIXEL * name.size;
        let edge = [ink.outline[0], ink.outline[1], ink.outline[2], ink.outline[3] * name.alpha];
        for (dx, dy) in [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
            p.text(&name.text, left + dx * one, top + dy * one, name.size, edge);
        }
        let c = name.colour;
        p.text(&name.text, left, top, name.size, [c[0], c[1], c[2], name.alpha]);
    }
}
