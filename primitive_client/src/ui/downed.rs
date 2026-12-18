//! The red a downed player's screen goes, and what is said on it.
//!
//! **Three things, in the order a player needs them**: that something has
//! changed (the eye drops to the ground and the edges go red), how long is
//! left (the number, and a red that closes in as it runs down -- steadily,
//! never beating: see [`Red`]), and what to
//! do about it (what put you here, and what gets you up). The last is the
//! one that matters and the one this screen exists for -- a clock with no
//! instruction under it is a countdown to a death screen, and the point of
//! being down is that it asks a question. See `primitive_shared::downed`.
//!
//! **Under the gauges, over the world**, for `ui::sleep`'s reason: the
//! health bar, the belt with the bandage in it and on a phone the thumb
//! controls are what a downed player is reaching for, so they are drawn on
//! top of the red and not behind it.
//!
//! **The centre stays clear.** The red is a band round the edges and the
//! dim over the middle is light: a downed player still has to see where
//! they are crawling to, and a screen that went dark would make the crawl
//! a guess.

use crate::engine::texture::FontAtlas;
use crate::ui::hotbar::HotbarVertex;
use crate::ui::lang::{by_input, Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};
use primitive_shared::downed::{Cause, Down, Rescue};

/// How many rings the red is drawn in, and how deep they reach in from each
/// edge, in interface units. Rings rather than one soft quad because the
/// interface pipeline has one colour a quad; eight steps is past where the
/// eye sees the bands.
const RINGS: usize = 8;
const RING_DEPTH: f32 = 0.045;
/// The red at the edge, at its strongest.
const EDGE_RED: [f32; 4] = [0.55, 0.02, 0.02, 0.85];
/// The dim over everything: faint with the whole clock left, heavier as it
/// runs out -- the world going away is the clock the eye reads first.
const DIM_FRESH: f32 = 0.12;
const DIM_SPENT: f32 = 0.45;
/// How strong the red at the edges is with the whole clock left, and with
/// none: it closes in as the clock runs, and never beats.
const EDGE_FRESH: f32 = 0.7;
const EDGE_SPENT: f32 = 1.0;
/// How long the red takes to come in and to go, as the time constant of an
/// exponential ease: about two thirds of the way in that time, all of it in
/// four. Slower out than in, because going down is a blow and getting up is
/// a relief.
const RED_IN_SECONDS: f32 = 0.25;
const RED_OUT_SECONDS: f32 = 0.6;

/// **The red as it is on the screen**, eased frame by frame toward what the
/// body says, and held through a death.
///
/// "когда стекаешь кровью и при смерти экран моргает красным". Three things
/// blinked, and each one was a decision that was right on paper:
///
/// * **A heartbeat.** The edges swelled and fell once a beat, from once a
///   second to two and a half as the clock ran down -- `cos³`, a flare and
///   a long floor. On a screen that is a strobe at 1-2.4 Hz, for as long as
///   the player is down, and it is the one thing a crawling player cannot
///   look away from. The urgency is kept, as a red that closes in steadily
///   with the clock ([`EDGE_FRESH`] to [`EDGE_SPENT`]) and a world that dims.
/// * **The death cut the red off in one frame.** `ServerMessage::Died`
///   clears the clock, and the red and the dim went with it the frame before
///   the death screen's black came in -- the bright world for a frame
///   between the red and the black. Now a dead body *holds* what it had, and
///   the black closes over it.
/// * **The vignette followed every health reading.** It is drawn from the
///   bar (`renderer::vignette`), and a body that is bleeding and healing at
///   once has a bar that ticks down and up. Eased here, a tick is a drift.
///
/// Rejected: *a slower, gentler pulse.* Any beat is a light that goes on and
/// off at the edge of the eye, and the clock already says how long is left
/// in figures. Rejected too: *easing in the renderer*, which has no clock and
/// no idea a death is a reason to hold.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Red {
    /// How much of the red and the dim is on the screen, 0..1.
    pub shown: f32,
    /// How far the clock had run, 0..1, eased like the rest: the dim and the
    /// edge are drawn from it, and a server reading that moves the clock
    /// must not move them in one frame.
    pub spent: f32,
    /// The vignette's darkness (`renderer::vignette`), 0..1, eased.
    pub hurt: f32,
    /// Where `shown` was heading, the last frame: so the interface knows
    /// whether it is still moving on time alone.
    target: f32,
}

impl Red {
    /// One frame of `dt` seconds. `down` is the body on the ground, `dead`
    /// whether the death screen is up, and `hurt` the vignette the health
    /// bar asks for this frame.
    pub fn step(&mut self, down: Option<Down>, dead: bool, hurt: f32, dt: f32) {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
        let hurt = if hurt.is_finite() { hurt.clamp(0.0, 1.0) } else { 0.0 };
        // Dead holds everything where it was: the black closes over it.
        if dead {
            self.target = self.shown;
            return;
        }
        self.target = if down.is_some() { 1.0 } else { 0.0 };
        self.shown = ease(self.shown, self.target, dt);
        if let Some(down) = down {
            self.spent = ease(self.spent, 1.0 - down.fraction_left(), dt);
        }
        self.hurt = ease(self.hurt, hurt, dt);
    }

    /// Is the red still on its way somewhere, with no event behind it?
    pub fn is_moving(&self) -> bool {
        self.shown != self.target
    }

    /// The red wholly in, for a body down with `spent` of its clock gone:
    /// what a screen that has been down a while settles on.
    #[cfg(test)]
    pub fn settled(spent: f32) -> Red {
        Red { shown: 1.0, spent, hurt: 1.0, target: 1.0 }
    }
}

/// `shown` moved toward `target` by one frame of an exponential ease --
/// never past it, so a run of frames toward one target is monotonic -- and
/// put on it once it is too close to see.
fn ease(shown: f32, target: f32, dt: f32) -> f32 {
    let seconds = if target > shown { RED_IN_SECONDS } else { RED_OUT_SECONDS };
    let next = shown + (target - shown) * (1.0 - (-dt / seconds).exp());
    if (next - target).abs() < 1e-3 {
        target
    } else {
        next
    }
}

const TITLE_SCALE: f32 = 1.25;
const CLOCK_SCALE: f32 = 2.0;
const LINE_SCALE: f32 = 0.86;
const CLOCK_TOP: f32 = 0.62;
const TITLE_TOP: f32 = 0.46;
const FIRST_LINE_TOP: f32 = 0.35;
const LINE_GAP: f32 = 0.03;

/// The red and its lines, appended to the overlay. The red is drawn at
/// `red`, eased ([`Red`]); the words only while the body is on the ground.
/// Nothing at all once the red has gone.
#[allow(clippy::too_many_arguments)]
pub fn build_into(
    font: FontAtlas,
    down: Option<Down>,
    red: Red,
    language: Language,
    aspect: f32,
    ui_scale: f32,
    out: &mut Vec<HotbarVertex>,
) {
    let shown = if red.shown.is_finite() { red.shown.clamp(0.0, 1.0) } else { 0.0 };
    if shown <= 0.0 {
        return;
    }
    let spent = red.spent.clamp(0.0, 1.0);
    let mut p = Painter::onto(font, std::mem::take(out));
    p.scrim([0.08, 0.0, 0.0, (DIM_FRESH + (DIM_SPENT - DIM_FRESH) * spent) * shown]);
    let strength = (EDGE_FRESH + (EDGE_SPENT - EDGE_FRESH) * spent) * shown;
    for (x0, y0, x1, y1, alpha) in rings(aspect) {
        p.quad(Rect::new(x0, y0, x1, y1), [EDGE_RED[0], EDGE_RED[1], EDGE_RED[2], EDGE_RED[3] * alpha * strength]);
    }
    let Some(down) = down else {
        *out = p.into_vertices();
        return;
    };

    let text_from = p.vertices.len();
    let seconds = down.left.max(0.0).ceil() as i32;
    let clock = seconds.to_string();
    let centred = |p: &mut Painter, text: &str, top: f32, scale: f32, colour: [f32; 4]| {
        let width = widgets::ink_width(text, scale);
        p.text(text, -width / 2.0, top, scale, colour);
    };
    centred(&mut p, &clock, CLOCK_TOP, CLOCK_SCALE, [1.0, 0.35, 0.30, 1.0]);
    centred(&mut p, language.text(Msg::DownedTitle), TITLE_TOP, TITLE_SCALE, widgets::ink::text());
    for (index, (msg, colour)) in lines(down).into_iter().enumerate() {
        let top = FIRST_LINE_TOP - index as f32 * (widgets::cell_height(LINE_SCALE) + LINE_GAP);
        centred(&mut p, language.text(msg), top, LINE_SCALE, colour);
    }
    // Inside the grown block, with the words: `give_up_rect` is authored
    // at the size the words are, and the finger is taken back through the
    // same growth (`GiveUpButton::handle`'s caller).
    if widgets::touch_layout() {
        p.button(give_up_rect(ui_scale), language.text(Msg::DownedGiveUpButton), false, true);
    }
    *out = p.into_vertices();
    // The words grow with the interface size; the red is already at every
    // edge of every window, and scaling it would push it off them.
    widgets::scale_about(&mut out[text_from..], widgets::anchor::CENTRE(aspect), ui_scale);
}

/// **Where a phone's give-up button is**, in the authored space the words
/// are drawn in -- before `scale_about(CENTRE, ui_scale)` grows them.
///
/// Under the three lines, centred, above the crosshair. At least a finger
/// tall *after* the growth, which is why it takes the scale: at an
/// interface size of one, a button authored for one and a half would be
/// too small to hit on purpose.
pub fn give_up_rect(ui_scale: f32) -> Rect {
    let lines_end = FIRST_LINE_TOP - 3.0 * (widgets::cell_height(LINE_SCALE) + LINE_GAP);
    let height = (widgets::FINGER_SIDE / ui_scale.max(0.1)).max(0.10);
    let top = lines_end - LINE_GAP;
    Rect::new(-0.26, top - height, 0.26, top)
}

/// A finger on the downed overlay's give-up button.
///
/// ## Why a phone has one
///
/// Giving up was the respawn key and nothing else, and a phone has no
/// keys: a downed player on a phone could only wait out the whole clock,
/// face down, however hopeless it was. The keyboard's way out is a key;
/// the phone's is this button.
///
/// ## Why on the lift, and only for a finger that started on it
///
/// Every other button in the game acts on the tap. This one ends a life,
/// and it sits in the look area, where a thumb that lands to turn the
/// camera and drags away has pressed nothing -- so it gives up only when
/// the finger that *went down* on it also *comes up* on it. A drag that
/// began there is claimed and swallowed rather than turning the view,
/// because a button that turned the camera when pressed would be a
/// button that seemed not to be there.
#[derive(Debug, Default)]
pub struct GiveUpButton {
    finger: Option<crate::platform::TouchId>,
}

/// What [`GiveUpButton::handle`] made of a touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiveUpTap {
    /// Not ours: the thumb controls and the look area have it.
    Ignored,
    /// Ours, and nothing decided yet.
    Held,
    /// Lifted on the button: send the give-up.
    GiveUp,
}

impl GiveUpButton {
    /// `at` is the finger taken back into the words' authored space
    /// (`widgets::unscale_about` about the centre by `ui_scale`), the exact
    /// inverse of the `scale_about` the drawing does.
    pub fn handle(
        &mut self,
        id: crate::platform::TouchId,
        phase: crate::platform::TouchPhase,
        at: (f32, f32),
        downed: bool,
        ui_scale: f32,
    ) -> GiveUpTap {
        use crate::platform::TouchPhase;
        if !downed {
            self.finger = None;
            return GiveUpTap::Ignored;
        }
        let on = give_up_rect(ui_scale).contains(at.0, at.1);
        match phase {
            TouchPhase::Started if on && self.finger.is_none() => {
                self.finger = Some(id);
                GiveUpTap::Held
            }
            _ if self.finger != Some(id) => GiveUpTap::Ignored,
            TouchPhase::Started | TouchPhase::Moved => GiveUpTap::Held,
            TouchPhase::Ended => {
                self.finger = None;
                if on {
                    GiveUpTap::GiveUp
                } else {
                    GiveUpTap::Held
                }
            }
            TouchPhase::Cancelled => {
                self.finger = None;
                GiveUpTap::Held
            }
        }
    }
}

/// The rings of red, outermost first: `(x0, y0, x1, y1, alpha)`, four
/// quads a ring. The outermost reaches past the window so no sliver of
/// world shows at an edge the aspect rounded.
fn rings(aspect: f32) -> Vec<(f32, f32, f32, f32, f32)> {
    let mut quads = Vec::with_capacity(RINGS * 4);
    for ring in 0..RINGS {
        let inner = (ring + 1) as f32 * RING_DEPTH;
        let outer = if ring == 0 { -1.0 } else { ring as f32 * RING_DEPTH };
        let fade = 1.0 - ring as f32 / RINGS as f32;
        let alpha = fade * fade;
        let (ax, ay) = (aspect - outer, 1.0 - outer);
        let (bx, by) = (aspect - inner, 1.0 - inner);
        // Top and bottom run the whole width of the ring; the sides fill in
        // between them, so no corner is drawn twice and darker than the rest.
        quads.push((-ax, by, ax, ay, alpha));
        quads.push((-ax, -ay, ax, -by, alpha));
        quads.push((-ax, -by, -bx, by, alpha));
        quads.push((bx, -by, ax, by, alpha));
    }
    quads
}

/// What the red says under the title: what put you here, what gets you up,
/// and how to let go.
fn lines(down: Down) -> Vec<(Msg, [f32; 4])> {
    let cause = match down.cause {
        Cause::Wound => Msg::DownedWound,
        Cause::Bleeding => Msg::DownedBleeding,
        Cause::Fall => Msg::DownedFall,
        Cause::Burn => Msg::DownedBurn,
        Cause::Cold => Msg::DownedCold,
        Cause::Heat => Msg::DownedHeat,
        Cause::Hunger => Msg::DownedHunger,
        Cause::Thirst => Msg::DownedThirst,
        Cause::Sickness => Msg::DownedSickness,
        Cause::Smoke => Msg::DownedSmoke,
        // Never down for these (`Cause::profile`), and said as a wound if a
        // server ever sends one: the rescue line under it is still right.
        Cause::Drowned | Cause::Crushed => Msg::DownedWound,
    };
    let saves = match down.rescue() {
        Rescue::Dressing => Msg::SavedByDressing,
        Rescue::Splint => Msg::SavedBySplint,
        Rescue::Warmth => Msg::SavedByWarmth,
        Rescue::Cooling => Msg::SavedByCooling,
        Rescue::Food => Msg::SavedByFood,
        Rescue::Water => Msg::SavedByWater,
        Rescue::Air => Msg::SavedByAir,
    };
    vec![
        (cause, widgets::ink::faded()),
        (saves, widgets::ink::text()),
        // **No give-up on a phone.** The key is the respawn key, which a
        // phone has not got until the death screen gives it a button; what a
        // phone is told instead is the one thing still true there.
        (by_input(Msg::DownedGiveUp, Msg::DownedGiveUpTouch), widgets::ink::faded()),
    ]
}

#[cfg(test)]
#[path = "downed_tests.rs"]
mod tests;
