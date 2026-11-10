//! Playing without a keyboard.
//!
//! ## What this is not
//!
//! It is not a second control scheme. Everything below turns fingers
//! into exactly the state a mouse and keyboard would have produced --
//! the movement stick fills the same `InputState` that W and S fill, a
//! drag on the right of the screen accumulates the same look delta a
//! mouse does, and the dig button sets the same `breaking` flag the
//! left mouse button sets. Nothing downstream of `InputState` knows a
//! phone exists, which is the only way a control scheme for a platform
//! nobody can test daily stays working.
//!
//! ## Why the stick is analogue and the keys are not
//!
//! A keyboard has four directions and one speed. A thumb has every
//! direction and every speed, and flattening it back to four booleans
//! throws away the half of it that makes a stick feel like a stick --
//! there would be no way to walk quietly up to a deer, only to run at
//! it. So `InputState` carries an optional stick vector beside the
//! keys, and `wish_direction` prefers it when a thumb is on the glass.
//! On a desktop it is always `None` and the keys are read exactly as
//! they always were.
//!
//! ## Why the layout is in fractions of the screen
//!
//! Phones differ by a factor of three in pixel density and by a factor
//! of two in aspect. A stick placed at "160 pixels from the corner" is
//! under the thumb on one device and out of reach on the next. Placed
//! at a fraction of the *shorter* side, it lands in the same place
//! relative to the hand holding it, which is what a thumb actually
//! cares about.

use super::{Size, TouchId, TouchPhase};

/// A button drawn on the glass.
///
/// Deliberately few. Every one of these costs a piece of the world the
/// player cannot see past, and a phone screen is mostly thumb already.
/// Anything that is not needed *while moving* -- the settings, the
/// world list -- stays on the menus, where there is room and nothing to
/// aim at.
/// One of the buttons on the glass, by position in the arrangement.
///
/// **A number, not a meaning.** These used to be `Dig`, `Place`, `Jump`
/// and `Inventory` -- an enum this layer understood -- and that was the
/// thing standing between a player and a button that does what they
/// want. What a button does is now a key it carries (see
/// `settings::Emits`), so this layer's whole job is to say *which*
/// button a thumb landed on and let the game look up the rest. The
/// platform layer is not supposed to know what the game means by a
/// press; see the note on `platform` in CLAUDE.md.
pub type Slot = usize;

/// What one touch did to the buttons.
///
/// Both edges, not just the press. A button emulates a key, and a key
/// that is pressed and never released is a key stuck down -- the game
/// would keep mining, keep running, keep holding whatever it was until
/// something else happened to clear it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Pressed(Slot),
    Released(Slot),
    Nothing,
}

/// One finger, and where it is.
#[derive(Debug, Clone, Copy)]
struct Finger {
    id: TouchId,
    /// Where it went down. The stick measures from here, so the stick
    /// centres itself wherever the thumb happened to land rather than
    /// making the thumb find a painted circle.
    origin: (f32, f32),
    at: (f32, f32),
    /// When it went down, for the finger in the look area: the
    /// difference between placing and mining is how long it stays. See
    /// [`Hand`].
    down_at: Option<std::time::Instant>,
    /// Whether it has travelled far enough to be a camera drag.
    ///
    /// Once true it stays true, so a finger that wandered and came back
    /// is still a drag and does not place a block on the way up.
    dragged: bool,
    /// Whether the left button is currently down because of it.
    mining: bool,
}

/// Where everything sits, in pixels, for one screen size.
#[derive(Debug, Clone, Copy, Default)]
pub struct Layout {
    pub size: Size,
    /// The movement thumb: middle, and the half-extents a fully-pushed
    /// thumb is measured against.
    pub stick: Placed,
    /// One per slot, in arrangement order: the shipped buttons, then the
    /// player's own (`settings::TouchLayout::placement`). An empty slot of
    /// the player's is here too, switched off, so a slot number means the
    /// same button in the arrangement and on the glass.
    pub buttons: [Placed; crate::settings::TouchLayout::SLOTS],
    /// The arrangement these numbers were worked out from. Kept so
    /// `resize` can tell "same screen, same arrangement" -- which is
    /// every frame -- from "the player just moved a button", which the
    /// editor does while they watch and which must be seen at once.
    arrangement: crate::settings::TouchLayout,
    /// Whether the wheel was open when these numbers were worked out.
    ///
    /// Part of the layout rather than only of [`Touch`], because it is
    /// what decides whether the members are on the glass -- and the
    /// drawing and the hit-testing both read the answer from here, so
    /// they cannot disagree about it. See [`Layout::for_size`].
    wheel_open: bool,
    /// What the act button was when these numbers were worked out -- the
    /// bow, the careful dig, or off the glass (`settings::Emits::Act`).
    /// Part of the layout for the wheel's reason: the drawing, the label
    /// and the hit-testing all read the same answer from here.
    act: ActOnGlass,
}

/// One control's box on the glass, in pixels.
#[derive(Debug, Clone, Copy, Default)]
pub struct Placed {
    pub centre: (f32, f32),
    /// Half the width and half the height. Halves rather than the
    /// whole, because every question asked of this -- is the finger
    /// inside, how far is it pushed, where does the border go -- is
    /// asked from the middle outward.
    pub half: (f32, f32),
    pub shown: bool,
    /// What this button sends, carried through from the arrangement so
    /// that drawing it needs nothing but the layout. The alternative --
    /// handing the settings to the painter as well -- is two sources
    /// for one answer, and the drawing and the pressing then disagree
    /// the first time one of them is passed a stale copy.
    pub emits: crate::settings::Emits,
}

impl Placed {
    /// Whether a point in pixels is inside this control, allowing it
    /// `slack` pixels of reach past its own edge on every side.
    ///
    /// The one definition of "inside a control", so the generous
    /// version the game presses with and the exact version a test asks
    /// about cannot drift apart. A control that is switched off is
    /// inside nothing: that is what being off means, and saying it here
    /// saves every caller from remembering.
    pub fn contains(&self, x: f32, y: f32, slack: f32) -> bool {
        self.shown
            && (x - self.centre.0).abs() <= self.half.0 + slack
            && (y - self.centre.1).abs() <= self.half.1 + slack
    }

    /// The shorter half-extent, which is what a *radius* means for a
    /// control that need not be square: how far a thumb can be pushed
    /// in the direction that runs out first.
    pub fn radius(&self) -> f32 {
        self.half.0.min(self.half.1)
    }

    /// How far a point lies outside this control, in pixels; zero
    /// anywhere inside it.
    ///
    /// Measured to the nearest point of the rectangle rather than to
    /// the middle, which is what lets [`Layout::button_at`] compare two
    /// controls of different sizes fairly -- see the argument there.
    fn distance_outside(&self, x: f32, y: f32) -> f32 {
        let over_x = ((x - self.centre.0).abs() - self.half.0).max(0.0);
        let over_y = ((y - self.centre.1).abs() - self.half.1).max(0.0);
        over_x.hypot(over_y)
    }
}

/// How far the thumb buttons have to rise to clear the hotbar.
///
/// ## Why the bar has to be consulted at all
///
/// Because the two are laid out in different units and only one of them
/// answers to INTERFACE SIZE. A thumb control is a fraction of the
/// screen's shorter side and is deliberately *not* scaled -- it is
/// already the size of a finger, and a finger does not grow when a
/// player asks for bigger writing (see `hud::touch_controls`). The
/// hotbar is authored in interface units and *is* scaled, about the
/// bottom edge, by exactly that setting.
///
/// So the gap between them is not a constant, and a layout checked at
/// one setting is not checked at another. On the phone this was found
/// on, at INTERFACE SIZE 1.5, the bar reached 120 pixels further than
/// the arrangement expected: the tenth slot was drawn *underneath* the
/// sneak button, and tapping the slot pressed the button. No choice of
/// numbers avoids it, because at the top of the size range the bar is
/// wider than the screen leaves beside it.
///
/// ## Why one lift for the whole block
///
/// Because lifting each button by what *it* needs closes the gaps
/// between them. Only the bottom row of the block sits on the bar; move
/// that row alone and it rises into the row above -- measured, at 1.5
/// they ended up overlapping by 35 pixels, which trades a covered slot
/// for two buttons that cannot be told apart. One lift for every
/// control that shares the bar's span keeps the arrangement the shape
/// the player sees, and simply puts it higher.
///
/// ## Why the buttons and not the stick
///
/// The buttons are one block and have to stay one: lifting only the
/// column that happens to overlap leaves a stepped, ragged arrangement
/// that reads as a mistake -- which is what the first version of this
/// did, and it looked worse than the bug it fixed. So the worst
/// overlap decides one lift and every button takes it.
///
/// The stick is not a button and is left alone. It sits in the
/// bottom-left corner, clear of a centred bar, and taking the corner a
/// left thumb rests in would cost something and buy nothing.
fn lift_clear_of_the_bar(buttons: &mut [Placed], size: Size, ui_scale: f32) {
    use crate::ui::hotbar;

    let size = size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    // Interface units to pixels: y spans -1..1 over the height, and x is
    // in units of height measured from the middle.
    let per_unit = h / 2.0;
    let scale = if ui_scale.is_finite() && ui_scale > 0.0 { ui_scale } else { 1.0 };

    // The bar as it is actually drawn: grown about the bottom edge, the
    // way `scale_about` with `anchor::BOTTOM` grows it.
    let grown = |y: f32| -1.0 + (y + 1.0) * scale;
    let half_width = hotbar::RIGHT * scale * per_unit;
    let bar_left = w / 2.0 - half_width;
    let bar_right = w / 2.0 + half_width;
    // Pixels run down the screen and interface units run up it.
    let bar_top = (1.0 - grown(hotbar::TOP)) * per_unit;

    let over_the_bar = |control: &Placed| {
        let (left, right) = (control.centre.0 - control.half.0, control.centre.0 + control.half.0);
        right > bar_left && left < bar_right
    };

    // The worst offender decides the lift...
    let mut lift: f32 = 0.0;
    for button in buttons.iter() {
        if !button.shown || !over_the_bar(button) || button.centre.1 <= h / 2.0 {
            continue;
        }
        let bottom = button.centre.1 + button.half.1;
        lift = lift.max(bottom - bar_top);
    }
    if lift <= 0.0 {
        return;
    }
    // ...and every button *in the bottom half* takes it, so the block
    // down there keeps its shape while the row along the top edge stays
    // where it was put. Lifting those too would march them off the
    // glass to solve a collision they were never in.
    let bottom_half = |button: &Placed| button.centre.1 > h / 2.0;
    for button in buttons.iter_mut().filter(|b| bottom_half(b)) {
        // Never off the top of the glass: a covered slot is a nuisance
        // and an unreachable button is a dead control.
        button.centre.1 = (button.centre.1 - lift).max(button.half.1);
    }
}

/// Keeps a control inside the glass.
///
/// A control wider than the glass cannot be kept inside it, and
/// clamping one anyway would pin it to the left edge and look like the
/// arrangement was ignored. Centre it instead: that is visibly "too
/// big", which is the truth.
///
/// A free function rather than a closure inside `for_size` because the
/// wheel needs it too, and a second copy of a clamp is a second answer
/// to "is this on screen".
fn keep_inside(value: f32, span: f32, half: f32) -> f32 {
    if half * 2.0 >= span {
        span / 2.0
    } else {
        value.clamp(half, span - half)
    }
}

/// Where one control goes, in pixels, given how it is written down.
///
/// **Lifted out of `Layout::for_size` so that it can be inverted.** The
/// editor drags a control to a point on the glass and has to write down
/// an arrangement that puts it back at that same point; a conversion
/// that is off by anything at all is a button that jumps out from under
/// the finger the moment it is let go. Having one function for the
/// forward direction means [`placement_for`] has something exact to be
/// the inverse of, and there is a test that round-trips the pair.
fn place_one(placement: &crate::settings::Placement, size: Size) -> Placed {
    let size = size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    let short = w.min(h);
    let (half_w, half_h) = half_px(placement, size);
    let (in_x, in_y) = (placement.inset.0 * short, placement.inset.1 * short);

    // The inset counts inward from the placement's own corner, so which
    // edge it counts from is part of the arrangement rather than a rule
    // about where buttons go.
    let x = if placement.corner.counts_from_left() { in_x } else { w - in_x };
    let y = if placement.corner.counts_from_top() { in_y } else { h - in_y };

    Placed {
        centre: (keep_inside(x, w, half_w), keep_inside(y, h, half_h)),
        half: (half_w, half_h),
        shown: placement.shown,
        emits: placement.emits,
    }
}

/// Half a control's width and height in pixels on a window of `size`:
/// its share of the short side, and never under half of
/// `widgets::MIN_TARGET_DP` where the glass has said what a dp is.
///
/// **A share of the short side alone is not a size.** The modifier key is
/// 0.116 of it across, which on the owner's phone is 47 dp and on a
/// 720-line phone at twice a dp a pixel is 42 -- under the floor, on the
/// cheaper phone, with nothing to say so but the `[touch]` line at
/// startup. Floored in dp, the arrangement a player made is kept
/// everywhere it was big enough and grows only where it was not.
///
/// Worked out from the *published* glass's dp an interface unit, as a
/// share of the short side, rather than from `size` and a density: the
/// thumbs are also laid out on a stand-in window a thousand pixels tall
/// (`hud::thumbs_on_glass`), whose pixels are not the glass's, and a floor
/// in pixels would be a different control there. One function for
/// `place_one` and `placement_for`, so the pair stays an exact inverse.
fn half_px(placement: &crate::settings::Placement, size: Size) -> (f32, f32) {
    let size = size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    let short = w.min(h);
    let (half_w, half_h) = placement.half();
    let floor = match crate::ui::widgets::display_unit_dp() {
        // The short side in interface units is the height (two) or the
        // width (2 * aspect), whichever is shorter.
        Some(unit) if unit > 0.0 => {
            let short_units = 2.0f32.min(2.0 * w / h);
            crate::ui::widgets::MIN_TARGET_DP / 2.0 / (short_units * unit)
        }
        _ => 0.0,
    };
    (half_w.max(floor) * short, half_h.max(floor) * short)
}

/// How to write down a control that has been dragged to a point.
///
/// **The exact inverse of [`place_one`]**, and it has to be exact: the
/// editor moves a control with a finger and the game then draws it from
/// the arrangement, so any drift at all is a control that jumps when it
/// is released.
///
/// The corner is chosen by which quarter of the glass the control
/// landed in, and that is the whole reason a corner is part of a
/// placement at all (see `settings::Corner`): a button dropped on the
/// right is measured from the right, so it stays on the right when the
/// phone is turned. Dropping it across the middle re-corners it, which
/// is what a player moving a button from one thumb to the other means.
///
/// Clamped here rather than left to `place_one`, so that what the
/// arrangement says and where the control ends up are the same point: a
/// control dragged off the edge settles against the edge, which is
/// where it was being dragged, rather than snapping back.
pub fn placement_for(
    centre: (f32, f32),
    size: Size,
    was: crate::settings::Placement,
) -> crate::settings::Placement {
    use crate::settings::Corner;
    let size = size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    let short = w.min(h);
    let (half_w, half_h) = half_px(&was, size);
    let x = keep_inside(centre.0, w, half_w);
    let y = keep_inside(centre.1, h, half_h);
    let corner = match (x * 2.0 <= w, y * 2.0 <= h) {
        (true, true) => Corner::TopLeft,
        (false, true) => Corner::TopRight,
        (true, false) => Corner::BottomLeft,
        (false, false) => Corner::BottomRight,
    };
    crate::settings::Placement {
        corner,
        inset: (
            if corner.counts_from_left() { x } else { w - x } / short,
            if corner.counts_from_top() { y } else { h - y } / short,
        ),
        ..was
    }
}

/// The least air there may be between two controls, as a fraction of
/// the screen's shorter side.
///
/// **Between what a player sees, not between what is hit-tested.** A
/// control's frame is drawn a stroke and a half outside its own box on
/// every side (`hud::frame_overhang`), and the arrangement used to be
/// spaced without knowing that: the buttons along the top edge stood 33
/// px apart on the phone this is played on and the frames closed all
/// but six of it. Six pixels on a 2712-pixel screen is not a gap. The
/// player's picture showed three buttons reading as one bar, with the
/// word on one running into the line of the next.
///
/// A hundredth of the shorter side, which on that phone is 12 px and on
/// any phone is about the width of the strokes it is separating.
const CLEARANCE: f32 = 0.01;

/// How much room a control takes on the glass, frame and all.
fn drawn_half(placed: &Placed) -> (f32, f32) {
    let over = crate::ui::hud::frame_overhang(placed.radius());
    (placed.half.0 + over, placed.half.1 + over)
}

/// Whether two controls are close enough to read as one.
///
/// The one definition, so the rule that spaces the wheel, the rule that
/// takes a button off the glass and the test that says neither of them
/// missed anything are all asking the same question.
fn crowds(one: &Placed, two: &Placed, short: f32) -> bool {
    let (one_x, one_y) = drawn_half(one);
    let (two_x, two_y) = drawn_half(two);
    let air = short * CLEARANCE;
    (one.centre.0 - two.centre.0).abs() < one_x + two_x + air
        && (one.centre.1 - two.centre.1).abs() < one_y + two_y + air
}

/// Where a control being dragged may be put, so that it is never drawn
/// through another one.
///
/// ## Why the editor needs a rule at all
///
/// Because two controls in one place is a control that cannot be
/// pressed. [`Layout::button_at`] answers with the button whose *drawn*
/// box the thumb is inside, and when two of those boxes are the same
/// box the lower slot wins every touch -- so a player who drops PACK
/// squarely on JUMP has not made an awkward arrangement, they have made
/// a button that does nothing, with no way of telling which one it was.
///
/// ## Why it pushes rather than refuses
///
/// A drag that stops dead when it meets a neighbour is a drag the
/// player has to undo by feel. Pushed out to the nearest side of
/// whatever it met, the control slides around it and carries on
/// following the thumb -- which is what a hand does with two counters
/// on a table.
///
/// ## Why all four sides are tried, and not the shallowest
///
/// **Because of the edge of the glass**, which the first cut of this
/// forgot. Pushed out along the axis it was least deep in, a button
/// dropped on the one beside the right-hand edge was sent off the
/// screen, and `keep_inside` -- the rule that no control may leave the
/// glass -- put it straight back on top of the button it was pushed
/// off: measured, JUMP came to rest 73 px from PACK, which is a third
/// of one of them. So every side is worked out, clamped to the glass
/// first, and the nearest one that is *actually* clear afterwards wins.
///
/// Four passes, because clearing one neighbour can walk into the next,
/// and then it gives up and returns what it has: an arrangement a
/// little tight is the player's to fix, and a control that has been
/// flung across the glass is not.
pub fn clear_of_the_others(
    wanted: (f32, f32),
    moving: &Placed,
    others: &[Placed],
    size: Size,
) -> (f32, f32) {
    let size = size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    let air = size.shorter() as f32 * CLEARANCE;
    let (mine_x, mine_y) = drawn_half(moving);
    let clear_of = |at: (f32, f32), other: &Placed| {
        let (their_x, their_y) = drawn_half(other);
        (at.0 - other.centre.0).abs() >= mine_x + their_x + air - 0.5
            || (at.1 - other.centre.1).abs() >= mine_y + their_y + air - 0.5
    };
    let mut at = wanted;
    for _ in 0..4 {
        let mut pushed = false;
        for other in others.iter().filter(|other| other.shown) {
            if clear_of(at, other) {
                continue;
            }
            let (their_x, their_y) = drawn_half(other);
            let (need_x, need_y) = (mine_x + their_x + air, mine_y + their_y + air);
            let sides = [
                (other.centre.0 - need_x, at.1),
                (other.centre.0 + need_x, at.1),
                (at.0, other.centre.1 - need_y),
                (at.0, other.centre.1 + need_y),
            ];
            let landed = sides
                .into_iter()
                .map(|(x, y)| {
                    (
                        keep_inside(x, w, moving.half.0),
                        keep_inside(y, h, moving.half.1),
                    )
                })
                .filter(|side| clear_of(*side, other))
                .min_by(|a, b| {
                    let far = |p: &(f32, f32)| (p.0 - at.0).hypot(p.1 - at.1);
                    far(a).total_cmp(&far(b))
                });
            // Nowhere to go -- a control wider than the room beside its
            // neighbour -- leaves it where it is. Better a tight
            // arrangement than one that jumps somewhere the thumb is
            // not.
            if let Some(side) = landed {
                at = side;
                pushed = true;
            }
        }
        if !pushed {
            return at;
        }
    }
    at
}

/// Whether `moving`, put at `at`, is clear of every one of `others` by the
/// rule [`clear_of_the_others`] pushes by: what a caller asks of the place
/// that rule settled on, since after its four passes it may still be tight.
pub fn clear_of_all(at: (f32, f32), moving: &Placed, others: &[Placed], size: Size) -> bool {
    let short = size.non_zero().shorter() as f32;
    let there = Placed { centre: at, ..*moving };
    others.iter().filter(|other| other.shown).all(|other| !crowds(other, &there, short))
}

/// How big one of the player's own buttons is when it is added, as a
/// fraction of the screen's shorter side.
///
/// **Between the modifier and a full button**: 0.14 across against SHIFT's
/// 0.116 and JUMP's 0.18. Smaller than JUMP because it is an extra, and
/// eight of them have to find room on a glass the shipped eleven already
/// stand on (`settings::TouchLayout::CUSTOM`); bigger than SHIFT because it
/// has no band to squeeze into and a short word to carry. Floored in dp
/// like every other control (`half_px`), so on a dense small phone it
/// grows to a finger rather than shrinking under one.
pub const NEW_BUTTON_SIDE: f32 = 0.14;

/// Where a new button of the player's own can stand: the placement for
/// it, or `None` when there is nowhere on the glass it would not crowd
/// something.
///
/// ## Why it is looked for, and not dropped in the middle
///
/// Dropped anywhere fixed, a second new button lands on the first, and
/// two controls in one place is one control that can never be pressed
/// ([`clear_of_the_others`] says why). Pushing it off with that rule was
/// the other candidate, and it pushes by the nearest side -- which, from
/// the middle of a crowded glass, can be under the title or across the
/// hotbar. So the candidates are walked instead, nearest the middle of
/// the glass first, and the first one where the button, *as the game
/// will lay it out* (`Layout::for_arranging`, lift and all), crowds
/// nothing is the answer.
///
/// `below` is how far down, in pixels, the button's drawn top must stay:
/// the arrangement screen's title and its RESET, + BUTTON and DONE stand
/// above it, and a control under DONE would be grabbed by the finger that
/// meant to press DONE (`Menu::arranging_touch` asks the controls first).
pub fn room_for(
    arrangement: &crate::settings::TouchLayout,
    size: Size,
    ui_scale: f32,
    below: f32,
    emits: crate::settings::Emits,
) -> Option<crate::settings::Placement> {
    room_for_clear_of(arrangement, size, ui_scale, below, emits, &[])
}

/// [`room_for`], kept clear of `also` as well: the gauges' panel, which the
/// arrangement screen lets the player put among the buttons and which is not
/// one of them.
pub fn room_for_clear_of(
    arrangement: &crate::settings::TouchLayout,
    size: Size,
    ui_scale: f32,
    below: f32,
    emits: crate::settings::Emits,
    also: &[Placed],
) -> Option<crate::settings::Placement> {
    use crate::settings::{Corner, Placement};
    let size = size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    let short = w.min(h);
    let template = Placement {
        corner: Corner::BottomRight,
        inset: (0.5, 0.5),
        width: NEW_BUTTON_SIDE,
        height: NEW_BUTTON_SIDE,
        shown: true,
        emits,
        in_wheel: false,
    };
    let mut trial = *arrangement;
    let slot = trial.add_custom(template)?;
    let (half_w, half_h) = half_px(&template, size);
    let over = crate::ui::hud::frame_overhang(half_w.min(half_h));
    // A grid a button and its air apart, over everything the button may
    // stand on, tried nearest a point a little under the middle first: the
    // middle of the glass is the one place no shipped control is, and a
    // little under it is where a thumb reaching in from either edge lands.
    let (step_x, step_y) = ((half_w + over) * 2.0 + short * CLEARANCE, (half_h + over) * 2.0 + short * CLEARANCE);
    let top = (below + over + half_h).max(half_h);
    let anchor = (w / 2.0, (h * 0.55).max(top));
    let mut candidates = Vec::new();
    let columns = (w / step_x * 0.5).ceil() as i32;
    let rows = (h / step_y * 0.5).ceil() as i32 + 1;
    for column in -columns..=columns {
        for row in -rows..=rows {
            let at = (anchor.0 + column as f32 * step_x, anchor.1 + row as f32 * step_y);
            if at.1 >= top && at.1 <= h - half_h && at.0 >= half_w && at.0 <= w - half_w {
                candidates.push(at);
            }
        }
    }
    candidates.sort_by(|a, b| {
        let far = |p: &(f32, f32)| (p.0 - anchor.0).hypot(p.1 - anchor.1);
        far(a).total_cmp(&far(b))
    });
    for at in candidates {
        *trial.placement_mut(slot) = placement_for(at, size, template);
        let laid = Layout::for_arranging(size, trial, ui_scale);
        let placed = laid.buttons[slot];
        // Where it *ends up*: the lift clear of the bar runs after the
        // placement, and a button that would be lifted under the title is
        // as much in the way as one put there.
        let landed_below = placed.centre.1 - placed.half.1 - over >= below;
        if placed.shown && landed_below && laid.others_than(slot).iter().chain(also).all(|other| !crowds(other, &placed, short)) {
            return Some(*trial.placement(slot));
        }
    }
    None
}

/// The smallest a button may be made across, as a fraction of the shorter
/// side, before the dp floor: a little under SHIFT's 0.116.
///
/// **The floor that binds is a finger, not this.** Every control is floored
/// at `widgets::MIN_TARGET_DP` where it is drawn (`half_px`), so on most
/// phones a button stops shrinking there first; this is for a glass that
/// has not said what a dp is, where a share is all there is. The editor
/// stops SMALLER at whichever is bigger ([`smallest_side`]), because a step
/// the floor swallows is a press that does nothing the player can see.
pub const SMALLEST_BUTTON_SIDE: f32 = 0.08;

/// The biggest a button may be made across: the stick's ring, 0.32. A
/// button bigger than the thing a whole thumb walks with is a piece of the
/// world the size of a hand, and the eleven of them have to share a glass.
pub const LARGEST_BUTTON_SIDE: f32 = 0.32;

/// What one press of SMALLER or BIGGER multiplies a button's sides by:
/// six steps from SHIFT's size to the stick's, about a millimetre a step
/// on the owner's phone -- a size a player can stop at, not one between
/// two that both are wrong.
pub const BUTTON_SIZE_STEP: f32 = 1.15;

/// The smallest side a button may be made on this glass, as a fraction of
/// the shorter side: [`SMALLEST_BUTTON_SIDE`] or a finger, whichever is
/// bigger.
pub fn smallest_side(size: Size) -> f32 {
    let size = size.non_zero();
    let (w, h) = (size.width as f32, size.height as f32);
    let finger = match crate::ui::widgets::display_unit_dp() {
        Some(unit) if unit > 0.0 => crate::ui::widgets::MIN_TARGET_DP / (2.0f32.min(2.0 * w / h) * unit),
        _ => 0.0,
    };
    SMALLEST_BUTTON_SIDE.max(finger)
}

/// Makes one button a step bigger or smaller, keeping it clear of every
/// other control and of `also_clear_of` (the gauges' panel, on the
/// arrangement screen): whether it changed.
///
/// ## Why the size is the arrangement's and not a setting
///
/// Because it is one button's: a player who wants JUMP bigger under the
/// thumb that jumps does not want PACK bigger with it, and the one number
/// INTERFACE SIZE already is does not reach the thumbs at all (see
/// [`lift_clear_of_the_bar`]). `Placement` always had a width and a height
/// -- the shipped buttons are not all one size -- and nothing wrote them.
///
/// **The hit area is the drawn area because both are the placement's
/// size**: `place_one` makes one `Placed` out of it, the drawing frames
/// exactly that box (`hud::touch_controls`) and `Layout::button_at` asks it
/// with no slack first. Nothing here has a second idea of how big a button
/// is.
///
/// ## Why it grows in place, then steps aside, then refuses
///
/// Grown about its middle it may reach a neighbour; pushed out by the rule
/// a drag is (`clear_of_the_others`) it slides round it, which is what a
/// player sees a dragged button do already. Where even that leaves it
/// crowding something -- a full corner -- it stays the size it was: two
/// controls drawn through each other are one control nobody can press.
pub fn resize_in(
    arrangement: &mut crate::settings::TouchLayout,
    slot: Slot,
    bigger: bool,
    size: Size,
    ui_scale: f32,
    also_clear_of: &[Placed],
) -> bool {
    if slot >= crate::settings::TouchLayout::SLOTS {
        return false;
    }
    let was = *arrangement.placement(slot);
    let (low, high) = (smallest_side(size), LARGEST_BUTTON_SIDE);
    let (narrow, wide) = (was.width.min(was.height), was.width.max(was.height));
    if narrow <= 0.0 {
        return false;
    }
    // One factor for both sides, so a wide button stays as wide a shape;
    // held so its narrow side is never under the floor nor its wide one
    // over the top.
    let wanted = if bigger { BUTTON_SIZE_STEP } else { 1.0 / BUTTON_SIZE_STEP };
    let (least, most) = (low / narrow, high / wide);
    // A shape too long to fit between the two at all (a hand-edited file)
    // is left alone rather than handed to a clamp with its ends crossed.
    if least > most {
        return false;
    }
    let factor = wanted.clamp(least, most);
    // ...and a step only ever goes the way it was asked: SMALLER on a
    // button already under the floor is not a press that grows it.
    if (bigger && factor <= 1.0 + 1e-4) || (!bigger && factor >= 1.0 - 1e-4) {
        return false;
    }
    let resized = crate::settings::Placement { width: was.width * factor, height: was.height * factor, ..was };
    let short = size.non_zero().shorter() as f32;
    let crowded = |arrangement: &crate::settings::TouchLayout| {
        let laid = Layout::for_arranging(size, *arrangement, ui_scale);
        let placed = laid.buttons[slot];
        let others: Vec<Placed> = laid.others_than(slot).into_iter().chain(also_clear_of.iter().copied()).collect();
        (placed, others.iter().any(|other| crowds(other, &placed, short)), others)
    };
    *arrangement.placement_mut(slot) = resized;
    let (placed, crowding, others) = crowded(arrangement);
    if !crowding {
        return true;
    }
    let at = clear_of_the_others(placed.centre, &placed, &others, size);
    *arrangement.placement_mut(slot) = placement_for(at, size, resized);
    if !crowded(arrangement).1 {
        return true;
    }
    *arrangement.placement_mut(slot) = was;
    false
}

/// Air between the wheel's hub and the ring of members around it, as a
/// fraction of the screen's shorter side.
///
/// Enough that hub and member do not touch -- two frames sharing an
/// edge read as one shape -- and no more, because every pixel further
/// out is a member further from the thumb that opened the wheel.
const WHEEL_GAP: f32 = 0.03;

/// Arranges the wheel's members around the button that opens it.
///
/// ## Why they are placed here and not by the player
///
/// Everything else on the glass is where the arrangement says. A wheel
/// member is not: what makes a wheel readable is that its members sit
/// evenly around one middle, and an arrangement that let three of them
/// be dragged apart would be an arrangement that could make the wheel
/// stop looking like one. So the member keeps its size and loses its
/// place. See `settings::Placement::in_wheel`.
///
/// ## Why the arc points inward
///
/// The hub sits in a corner -- that is the whole point of it, being
/// out of the way of the two thumbs -- so half of any ring drawn round
/// it would be off the glass. The quarter turn from "along the near
/// edge" to "straight into the screen" is the only quarter that is
/// entirely on it, whichever corner the hub is in, and the corner is
/// something the placement already knows.
///
/// **With no hub there is no wheel.** If the player has switched the
/// `...` button off, its members go back to being ordinary buttons at
/// their own insets rather than becoming unreachable -- a control that
/// exists, is switched on and can never be pressed is the worst of the
/// three states it could be in.
fn arrange_the_wheel(
    buttons: &mut [Placed],
    arrangement: &crate::settings::TouchLayout,
    size: Size,
    open: bool,
) {
    let (w, h) = (size.width as f32, size.height as f32);
    let short = w.min(h);

    let Some(hub) = (0..buttons.len()).find(|slot| {
        buttons[*slot].shown && matches!(buttons[*slot].emits, crate::settings::Emits::More)
    }) else {
        return;
    };
    let members: Vec<usize> = (0..buttons.len())
        .filter(|slot| arrangement.placement(*slot).in_wheel && buttons[*slot].shown)
        .collect();
    if members.is_empty() {
        return;
    }

    // The ring clears the widest member, so the members sit on a circle
    // rather than each at its own distance -- which is what a wheel
    // with one big button on it would otherwise look like.
    let widest = members
        .iter()
        .map(|slot| buttons[*slot].radius())
        .fold(0.0f32, f32::max);
    // Every distance here is between *drawn* edges: what has to not
    // touch is what a player can see. See [`CLEARANCE`].
    let hub_reach = buttons[hub].radius() + crate::ui::hud::frame_overhang(buttons[hub].radius());
    let member_reach = widest + crate::ui::hud::frame_overhang(widest);
    let air = short * WHEEL_GAP;

    // A lone member sits on the diagonal; with more than one they span
    // the quarter turn end to end, so the first lies along the edge and
    // the last points straight into the screen.
    let angle_of = |index: usize| {
        let t = if members.len() == 1 {
            0.5
        } else {
            index as f32 / (members.len() - 1) as f32
        };
        t * std::f32::consts::FRAC_PI_2
    };

    // Wide enough to clear the hub -- and **divided by how much of the
    // ring each direction actually buys**, which the first cut of this
    // missed. Two boxes miss each other when they are far enough apart
    // on either axis, and a member on the diagonal is only `cos 45` of
    // the ring away from the hub on each of them: it sat nine pixels
    // inside the button that had opened it.
    let hub_factor = (0..members.len())
        .map(|index| {
            let angle = angle_of(index);
            angle.cos().max(angle.sin())
        })
        .fold(f32::INFINITY, f32::min);
    let clear_of_the_hub = if hub_factor.is_finite() && hub_factor > 0.0 {
        (hub_reach + member_reach + air) / hub_factor
    } else {
        hub_reach + member_reach + air
    };

    // ...and wide enough that the members clear *each other*, which is
    // a different sum and the one that usually binds.
    //
    // **Clearing the hub is not enough, and the first cut of this got
    // it wrong.** Three buttons 220 px across, on a ring only wide
    // enough to miss the hub, are 196 px apart along the arc: they
    // overlapped by a quarter of their width, so the middle of the
    // wheel was two frames drawn through one another and a tap in the
    // overlap belonged to whichever `button_at` reached first.
    //
    // The controls are rectangles, so the sum is a rectangle's: two of
    // them miss each other when they are far enough apart on *either*
    // axis, which is why this takes the larger of the two differences
    // rather than the distance between the centres. Solved for the
    // closest adjacent pair, which for an arc that starts on the edge
    // is the pair nearest the diagonal.
    let closest = (1..members.len())
        .map(|index| {
            let (a, b) = (angle_of(index - 1), angle_of(index));
            (a.cos() - b.cos()).abs().max((a.sin() - b.sin()).abs())
        })
        .fold(f32::INFINITY, f32::min);
    let clear_of_each_other = if closest.is_finite() && closest > 0.0 {
        (member_reach * 2.0 + air) / closest
    } else {
        0.0
    };
    let ring = clear_of_the_hub.max(clear_of_each_other);

    // Into the screen, away from whichever corner the hub is measured
    // from. Pixels run down the glass, so "counted from the top" and
    // "downward" are the same sign.
    let corner = arrangement.placement(hub).corner;
    let inward_x = if corner.counts_from_left() { 1.0 } else { -1.0 };
    let inward_y = if corner.counts_from_top() { 1.0 } else { -1.0 };

    let (cx, cy) = buttons[hub].centre;
    for (index, slot) in members.iter().enumerate() {
        let angle = angle_of(index);
        let (half_w, half_h) = buttons[*slot].half;
        buttons[*slot].centre = (
            keep_inside(cx + inward_x * ring * angle.cos(), w, half_w),
            keep_inside(cy + inward_y * ring * angle.sin(), h, half_h),
        );
        // **Drawn and pressed by the same flag.** A member hit-tested
        // while invisible would be a button that opens the chat box out
        // of an empty corner, which is exactly the mis-aimed swing the
        // arrangement is laid out to avoid.
        buttons[*slot].shown = open;
    }
}

/// Takes off the glass anything an open wheel is standing on.
///
/// ## The failure, which a player found before a test did
///
/// The buttons along the top edge were drawn overlapping on a phone at
/// INTERFACE SIZE 1.45: one frame across another, and a word cut off by
/// the frame standing on it. That particular row is inside the wheel
/// now, and the *shape* of the fault is not: the wheel reaches inward
/// from a corner, and INTERFACE SIZE moves the permanent buttons --
/// `lift_clear_of_the_bar` pushes them up as the hotbar grows. At the
/// top of the setting's range the two meet, measured: JUMP lifted to
/// 734 px and the wheel's last member reaching down to 655, thirty
/// pixels of one drawn through the other.
///
/// ## Why the wheel wins and the button goes
///
/// Because one of them is a menu the player has just opened and the
/// other is a control for a game they are not, at that moment, playing.
/// A wheel that shuffled its members out of the way instead would be a
/// wheel whose members are somewhere different depending on the
/// interface size, which is the one thing a menu you aim at by feel
/// must not be.
///
/// Nothing is lost: what is hidden is not drawn and not pressed -- the
/// same flag, so they cannot disagree -- and it is back the instant the
/// wheel is dismissed, which is one touch anywhere.
fn yield_to_the_wheel(
    buttons: &mut [Placed],
    arrangement: &crate::settings::TouchLayout,
    short: f32,
) {
    let members: Vec<Placed> = (0..buttons.len())
        .filter(|slot| arrangement.placement(*slot).in_wheel && buttons[*slot].shown)
        .map(|slot| buttons[slot])
        .collect();
    if members.is_empty() {
        return;
    }
    for (slot, button) in buttons.iter_mut().enumerate() {
        if arrangement.placement(slot).in_wheel || !button.shown {
            continue;
        }
        if members.iter().any(|member| crowds(member, button, short)) {
            button.shown = false;
        }
    }
}

impl Layout {
    /// Lays the controls out for a screen.
    ///
    /// Everything is a fraction of the *shorter* side. A phone held
    /// sideways is much wider than it is tall, and sizing a thumb
    /// control against the long side makes it enormous.
    ///
    /// The arrangement arrives from the player, through the editor or
    /// through a hand-edited file, so this is also the last place that
    /// can refuse a control which would land off the glass. It refuses
    /// by clamping rather than by falling back to the default: a button
    /// dragged a little too far should end up against the edge, which
    /// is where it was being dragged, and not jump back to where it
    /// started.
    pub fn for_size(
        size: Size,
        arrangement: crate::settings::TouchLayout,
        ui_scale: f32,
        wheel_open: bool,
    ) -> Self {
        Self::for_size_in(size, arrangement, ui_scale, wheel_open, ActOnGlass::Either)
    }

    /// [`Layout::for_size`], and what the act button is now.
    ///
    /// **The act button is on the glass only as the bow or the dig**
    /// (`settings::Emits::Act`), and off it is taken off here, first, as a
    /// button the player switched off would be: not drawn, not pressed,
    /// and no obstacle to anything else -- the same one flag, so the three
    /// cannot disagree. First, so that the lift and the wheel, which are
    /// rules about what is standing where, see it as not standing at all.
    pub fn for_size_in(
        size: Size,
        arrangement: crate::settings::TouchLayout,
        ui_scale: f32,
        wheel_open: bool,
        act: ActOnGlass,
    ) -> Self {
        let mut buttons: [Placed; crate::settings::TouchLayout::SLOTS] =
            std::array::from_fn(|index| place_one(arrangement.placement(index), size));
        if act == ActOnGlass::Off {
            for button in buttons.iter_mut().filter(|b| matches!(b.emits, crate::settings::Emits::Act)) {
                button.shown = false;
            }
        }
        let stick = place_one(&arrangement.stick, size);

        // Before the lift, because the lift is a rule about where a
        // button ended up and a wheel member has not ended up anywhere
        // until the wheel has put it there.
        arrange_the_wheel(&mut buttons, &arrangement, size, wheel_open);

        // Then the lift, because it is a rule about where the buttons
        // ended up rather than about where they were asked to go.
        lift_clear_of_the_bar(&mut buttons, size, ui_scale);

        // And last of all, because it is the only rule that needs every
        // other one to have finished: it is about what is standing
        // where, and the lift is the thing that moves buttons after
        // they have been placed.
        yield_to_the_wheel(
            &mut buttons,
            &arrangement,
            (size.width.min(size.height)) as f32,
        );

        Self {
            size,
            stick,
            buttons,
            arrangement,
            wheel_open,
            act,
        }
    }

    /// What the act button is on this glass, for its label
    /// (`settings::Emits::label_as`).
    pub fn act(&self) -> ActOnGlass {
        self.act
    }

    /// The same controls, laid out for the screen that *arranges* them.
    ///
    /// **The wheel is shut here, and that one word is the whole of it.**
    /// The editor used to hold it open, on the reasonable-sounding
    /// ground that a control nobody can see is a control nobody can
    /// move -- and it bought three controls that cannot be moved
    /// anyway at the price of two that can.
    ///
    /// A wheel member has no place of its own: the ring works its
    /// position out from the hub every time the layout is built (see
    /// [`arrange_the_wheel`]), so dragging one wrote a number nothing
    /// reads. Measured on the 2712x1220 phone at INTERFACE SIZE 1.5,
    /// MENU dragged from (2164, 183) to (678, 366) was drawn back at
    /// (2164, 183) -- it simply would not move, which is what the
    /// player reported.
    ///
    /// And an open wheel takes off the glass whatever it stands on
    /// ([`yield_to_the_wheel`]), which is right in play -- the player
    /// has opened a menu and the button under it is not what they are
    /// aiming at -- and ruinous here: PACK and MAP were both drawn
    /// nowhere on the screen that exists to move them, at every
    /// interface size, so the two buttons the wheel covers were the two
    /// that could not be arranged out from under it.
    ///
    /// Shut, the editor draws exactly the controls the game draws while
    /// nobody is holding the wheel open, every one of them is where the
    /// game will put it, and every one of them can be dragged. The
    /// three inside the wheel travel with the `...` that holds them,
    /// which is the only place they have ever been.
    ///
    /// **...and the act button is on it, as both** (`ActOnGlass::Either`),
    /// which the game shows only with a bow in the hand or a plant in the
    /// crosshair (`for_size_in`): a button the editor did not draw would be
    /// a button nobody could move, and one row labelled BOW/DIG UP says
    /// that moving it moves both.
    pub fn for_arranging(
        size: Size,
        arrangement: crate::settings::TouchLayout,
        ui_scale: f32,
    ) -> Self {
        Self::for_size_in(size, arrangement, ui_scale, false, ActOnGlass::Either)
    }

    /// Which slot opens the wheel, if the player has one.
    fn hub(&self) -> Option<Slot> {
        (0..self.buttons.len()).find(|slot| {
            self.buttons[*slot].shown
                && matches!(self.buttons[*slot].emits, crate::settings::Emits::More)
        })
    }

    /// Whether this slot is one of the wheel's members.
    ///
    /// Asked of the arrangement rather than of the placed control,
    /// because a member that is closed is not on the glass and still
    /// has to be recognised as the thing that closes the wheel when a
    /// finger comes off it.
    fn is_wheel_member(&self, slot: Slot) -> bool {
        slot < crate::settings::TouchLayout::SLOTS
            && self.arrangement.placement(slot).in_wheel
            && self.hub().is_some()
    }

    /// The controls a dragged one has to stay clear of.
    ///
    /// Everything on the glass except the one in the hand. A control
    /// that is not shown is not an obstacle: it is not drawn, so
    /// nothing can be drawn through it.
    pub fn others_than(&self, moving: Slot) -> Vec<Placed> {
        (0..self.buttons.len())
            .filter(|slot| *slot != moving && self.buttons[*slot].shown)
            .map(|slot| self.buttons[slot])
            .chain(std::iter::once(self.stick).filter(|stick| stick.shown))
            .collect()
    }

    /// The same list for the stick, which is in no wheel and is nobody's
    /// hub.
    pub fn others_than_the_stick(&self) -> Vec<Placed> {
        self.buttons.iter().copied().filter(|b| b.shown).collect()
    }

    /// Which button is under a point, if any.
    ///
    /// Hit-tested larger than it is drawn. A thumb is about ten
    /// millimetres wide and cannot see what is under it; a button that
    /// is exactly as big as it looks is a button that gets missed.
    ///
    /// The reach is added to each half-extent rather than multiplied
    /// in, so a control the player has made small still gains a whole
    /// finger's worth of slack instead of a quarter of not very much.
    ///
    /// ## Why the nearest one and not the first one
    ///
    /// Because the reach makes neighbours overlap, and this used to
    /// answer with whichever of them had the lower slot number.
    ///
    /// In the default arrangement the buttons in a column stand
    /// `0.207` of the short side apart and are `0.18` across, leaving
    /// `0.027` of bare gap; each side of that gap then grows `0.022`
    /// of reach toward the other, so the two claims overlap by `0.017`
    /// of the short side. On the phone this was measured on that is a
    /// band 21 pixels tall between every pair, and `find` gave all of
    /// it to the lower slot -- which is *mine*, sitting under *place*.
    /// A thumb aimed at the bottom of place, nearer to place than to
    /// mine, dug the block out instead of putting one down.
    ///
    /// So: a button hit inside its own drawn edges is that button and
    /// no argument, and only a touch that missed every button is given
    /// to the nearest one still reaching for it. Distance is measured
    /// to the button's *edge* rather than to its centre, because the
    /// controls are not all one size -- a wide button's centre is far
    /// away even when the thumb is resting on its border.
    pub fn button_at(&self, x: f32, y: f32) -> Option<Slot> {
        // Drawn-size first, with no slack at all: what a player can see
        // they are touching outranks what a neighbour can reach for.
        if let Some(slot) = (0..self.buttons.len())
            .find(|slot| self.buttons[*slot].contains(x, y, 0.0))
        {
            return Some(slot);
        }
        let slack = self.size.non_zero().shorter() as f32 * REACH;
        (0..self.buttons.len())
            .filter(|slot| self.buttons[*slot].contains(x, y, slack))
            .min_by(|a, b| {
                self.buttons[*a]
                    .distance_outside(x, y)
                    .total_cmp(&self.buttons[*b].distance_outside(x, y))
            })
    }

    /// Whether a thumb landing here is walking: the low corner of the
    /// glass on the stick's side.
    ///
    /// ## A piece of the screen, not a piece of the stick
    ///
    /// **It used to be "the half opposite the look area"**, and the look
    /// area was "the half opposite the stick" -- the whole left half, top
    /// to bottom, with the ring painted in its corner. Two things went
    /// wrong with that, and the player reported both as one: "the zone is
    /// tied to the joystick". The ring sat still in the corner while the
    /// stick actually centred itself wherever the thumb came down, so the
    /// picture said "put your thumb *here*" about a control that did not
    /// care -- and the top of the left side, where no walking thumb ever
    /// goes, walked, while a thumb reaching up there to turn and look
    /// found it could not.
    ///
    /// Now the zone is a fixed piece of the glass: the lower
    /// [`STICK_ZONE_TALL`] of it, across [`STICK_ZONE_WIDE`] from the
    /// stick's own edge. Anywhere in it the stick is born under the
    /// thumb (and drawn there, `hud::touch_controls`); everything else
    /// that is not a button or the bar turns the camera.
    ///
    /// **Which side is still the stick's**, decided by the middle of its
    /// placement, so a player who dragged the ring to the right in the
    /// editor gets the zone on the right with it -- the one thing the
    /// placement is still allowed to decide, because a fixed left would
    /// put the walking thumb of a left-handed arrangement on the camera.
    /// A stick dragged exactly to the centre line falls on the right;
    /// either answer is arbitrary there, and having one is not.
    ///
    /// Rejected: **the zone as a circle round the ring**, which is what
    /// "tied to the joystick" literally was and what a fixed stick would
    /// need. It makes a thumb that lands a centimetre outside the circle
    /// turn the camera instead of walking -- the miss the floating stick
    /// exists to forgive.
    fn is_stick_zone(&self, x: f32, y: f32) -> bool {
        let size = self.size.non_zero();
        let (w, h) = (size.width as f32, size.height as f32);
        if y < h * (1.0 - STICK_ZONE_TALL) {
            return false;
        }
        if self.stick.centre.0 < w / 2.0 {
            x < w * STICK_ZONE_WIDE
        } else {
            x >= w * (1.0 - STICK_ZONE_WIDE)
        }
    }

    /// Whether a thumb landing here turns the camera: everything the
    /// stick's zone is not (buttons and the bar are asked before either).
    fn is_look_area(&self, x: f32, y: f32) -> bool {
        !self.is_stick_zone(x, y)
    }
}

/// How far up the glass the stick's zone reaches, as a fraction of its
/// height from the bottom edge.
///
/// Two thirds, near enough, and the reason is the hand: a phone held
/// sideways in two hands has the left thumb pivoting from the bottom
/// corner, and on the 2712x1220 phone this was cut for the screen is
/// 69 mm tall, so the lower 45 mm is everywhere a walking thumb lands
/// without letting go of the phone. Above that the thumb has had to
/// reach, and a thumb that reaches is aiming at something -- which is
/// the camera's business.
const STICK_ZONE_TALL: f32 = 0.65;

/// ...and how far across from its own edge: half the glass. The other
/// half is the aiming thumb's, and the two must not overlap -- one
/// finger, one owner (see `Touch::down`).
const STICK_ZONE_WIDE: f32 = 0.5;

/// Where the walking thumb is, for drawing the stick under it.
///
/// Handed to `hud::touch_controls` beside the layout rather than kept in
/// it: the layout is worked out afresh from the screen and the
/// arrangement, and a finger is neither.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickThumb {
    /// Where it came down: the middle the push is measured from.
    pub origin: (f32, f32),
    /// Where it is now.
    pub at: (f32, f32),
}

/// The smallest touch target every platform's own guidance agrees on,
/// in density-independent pixels.
///
/// Android, iOS and the web all name a number between 44 and 48 dp;
/// this is the smallest of them, so a control that clears it clears all
/// three. It is about seven millimetres, which is the width of the pad
/// of a thumb rather than of the whole thumb -- the part that actually
/// decides where a press lands.
pub const MIN_TARGET_DP: f32 = 44.0;

/// What the controls on this screen come to in dp, and which of them
/// are too small.
///
/// ## Why it is still printed, now that it is a rule
///
/// The layout was written in fractions of the screen, and a fraction is
/// not a size: `widgets::FINGER`, 0.075 of the shorter side, came to
/// 30 dp on the phone this game is tested on, under every platform's
/// floor, and nobody knew, because the game had no way of saying what a
/// dp was. It has one now (`widgets::publish_display`) and the controls
/// and the menus are floored in dp (`half_px`, `Layout::finger`), with
/// tests that say so on two phones. This line is the same numbers off
/// whatever phone the game is actually on, printed once at startup with
/// anything under the floor named -- a number from the device beats a
/// test's guess at one.
pub fn dp_report(layout: &Layout, scale_factor: f32) -> Vec<String> {
    let per_dp = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let size = layout.size.non_zero();
    let mut lines = vec![format!(
        "[touch] {}x{} px at {per_dp:.2} px/dp = {:.0}x{:.0} dp; smallest honest target {MIN_TARGET_DP:.0} dp",
        size.width,
        size.height,
        size.width as f32 / per_dp,
        size.height as f32 / per_dp,
    )];
    let mut say = |name: String, side_px: f32| {
        let dp = side_px / per_dp;
        lines.push(format!(
            "[touch] {name}: {side_px:.0} px = {dp:.0} dp{}",
            if dp + 0.5 < MIN_TARGET_DP {
                " -- UNDER THE FLOOR"
            } else {
                ""
            },
        ));
    };
    for button in layout.buttons.iter().filter(|button| button.shown) {
        say(
            format!("{:?}", button.emits),
            button.radius() * 2.0,
        );
    }
    if layout.stick.shown {
        say("stick".to_string(), layout.stick.radius() * 2.0);
    }
    // ...and the menus' floor: a settings row is one finger tall
    // (`Layout::finger`), in the interface's units, two to the height.
    let aspect = size.width as f32 / size.height as f32;
    let finger = crate::ui::widgets::Layout::for_screen(aspect, 1.0).with_touch(true).finger();
    say("a menu row (Layout::finger)".to_string(), finger * size.height as f32 / 2.0);
    lines
}

/// What the hand in the look area asked for.
///
/// ## Why the hands are a gesture and not two buttons
///
/// They were two buttons, `MINE` and `PLACE`, and they cost a quarter
/// of the right-hand side of the glass to say something the finger
/// already knew. A thumb in the look area is *pointing at the
/// crosshair* -- that is what the look area is -- so what it does to
/// the block under the crosshair does not need naming somewhere else.
///
/// The three answers are the three a mouse gives, and the split is by
/// time and distance rather than by place:
///
/// * moved  -> the camera turned, and nothing was touched;
/// * short  -> the right button: put a block down, open a chest;
/// * held   -> the left button, down and staying down: mine, or hit.
///
/// **The block is the one under the crosshair, never the one under the
/// finger.** In a perspective view a finger does not point at a block,
/// it points at a direction, and "tap the cube you want" is a stream of
/// near misses. Every point in the look area does the same thing.
/// How long a finger must rest before it is mining rather than placing.
///
/// **Long enough not to fire on a tap, short enough not to feel stuck.**
/// A tap on this screen measures about 90 ms; a player waiting to mine
/// is holding on purpose and does not count the milliseconds. A quarter
/// of a second sits between the two with room either side.
const HOLD_TO_MINE: std::time::Duration = std::time::Duration::from_millis(250);

/// How far past its own edge a button still answers, as a fraction of
/// the screen's shorter side.
///
/// An eighth of a thumb. It used to be a quarter added to the radius,
/// which came to the same thing while every button was the same size;
/// once a player could make one small, a proportional reach shrank with
/// it and the smallest buttons became the hardest to hit -- exactly
/// backwards.
const REACH: f32 = 0.022;
/// What a finger on a screen the player is *reading* turned out to mean.
///
/// ## Why a screen needs its own answer
///
/// The controls above are for a player looking at the world: every
/// button is held, and a press is a press the moment it lands. A menu
/// is the other thing. Its lists are longer than the panel they are in,
/// and the only way a finger has ever scrolled one is by dragging it --
/// so a touch cannot be turned into a click when it *lands*, because at
/// that moment nobody knows yet whether it is a click.
///
/// That is the bug this exists for. A finger could tap and could never
/// scroll, on every list in the game: the settings, the worlds, the
/// servers. Mapping a press straight through to a mouse button
/// foreclosed the decision before the information arrived.
///
/// So the decision is made at the *end*: a finger that stayed put was a
/// tap, and a finger that travelled was a drag and was never a tap at
/// all. **Never both** -- a scroll that also presses whatever it started
/// on is worse than a list that does not scroll, because the player
/// cannot even see what they did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// The finger is down and somewhere; whatever is under it should
    /// light up, and nothing has been decided yet.
    Moved,
    /// A scroll, in the units `Event::MouseWheel` already carries, so
    /// the lists do not need to learn a second way to be scrolled.
    Scrolled(f32),
    /// A press, at the point the finger came **up**, and which of the
    /// three presses a mouse and keyboard can make it was.
    Tapped(Chord),
    /// The finger left without meaning anything: it was a drag, it was
    /// the modifier letting go, or the system took it away.
    Nothing,
}

/// Which press a tap turned out to be.
///
/// ## The hole this fills
///
/// A mouse has three ways to touch a stack of things and a phone had
/// one. Shift-click sends a whole stack across; the right button takes
/// half of one. Neither existed on glass, so moving forty pieces of
/// flint out of a chest was forty taps -- the exact chore the game's
/// own design rule forbids, sitting in the one place a player spends
/// their evenings.
///
/// ## Why a second finger, and why a rest
///
/// **A modifier is a finger already on the glass.** That is what a
/// modifier key *is* -- held down before the thing it modifies -- and
/// making the gesture mean the same thing costs nothing, because a
/// second finger meant nothing here before: `Pointer` used to ignore
/// one outright so that a palm could not steal a drag. Nothing else on
/// a menu is being given up.
///
/// It is the cheap gesture and it goes to the common action, which is
/// the argument `hotbar::HOLD_TO_EAT` already makes in the other
/// direction: unloading a pack into a chest is what a player does for
/// minutes at a time, and splitting a stack is what they do to divide
/// seeds between two fields.
///
/// So the rest -- the same press, held -- is the rarer one. Half a
/// second, which is what Android calls a long press everywhere else on
/// the phone, so it is a length the player's hand already knows.
///
/// ## Why the younger finger is the one that acts
///
/// Because both fingers are down and only one of them is pointing at
/// anything, and the order they landed in is the only thing that tells
/// them apart. The finger that was already there is the modifier; the
/// one that arrived after it is the click. A player who lifts the
/// modifier first has simply changed their mind, and gets nothing --
/// which is better than a click landing wherever their other thumb
/// happened to be resting, and off the panel is where "cancel" lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chord {
    /// The left button on its own.
    Plain,
    /// The right button: one finger, rested.
    Secondary,
    /// The left button with the modifier held: two fingers.
    Quick,
}

impl Gesture {
    /// Whether the finger is somewhere worth pointing at.
    ///
    /// **A method rather than a `matches!` at the call site**, because
    /// the call site got it wrong and the interface went dead. A tap is
    /// delivered when the finger comes *up*, so the obvious reading --
    /// "the finger has gone, clear the pointer" -- clears it on the one
    /// event that then sends the click, and every screen in this game
    /// works out what was pressed from where its pointer is. Taps
    /// registered and nothing happened.
    ///
    /// The list of variants that mean "there is a point here" belongs
    /// next to the variants, where changing one makes you look at the
    /// other.
    pub fn carries_a_point(self) -> bool {
        matches!(self, Gesture::Moved | Gesture::Tapped(_))
    }

// **There is no `is_click` any more, and its absence is the point.**
// It answered "was that a press", which used to be the whole question:
// a tap became the left mouse button and there was nothing else it
// could have been. A tap carries a [`Chord`] now, and what a chord is
// worth depends on which screen is up -- the two that hold stacks of
// things use all three, and a menu has no use for a right button at
// all. A caller that only asked "was it a press" would be a caller
// throwing that away silently, so the match is left in the open at the
// one place that knows which screen is up: the touch arm in `lib.rs`.
}

/// One finger on a screen that is being read.
#[derive(Debug, Clone, Copy)]
struct OnGlass {
    id: TouchId,
    /// Where it went down, which is what "has it travelled" is measured
    /// against.
    origin: (f32, f32),
    /// Where it was when the last whole line of scroll was handed out.
    scrolled_to: f32,
    /// When it went down: a rest is a press that outlasts
    /// [`HOLD_FOR_SECONDARY`].
    down_at: std::time::Instant,
    /// Whether it has travelled far enough to stop being a tap.
    ///
    /// One way only. A finger that has become a drag cannot go back to
    /// being a tap by wandering home again -- the player has already
    /// scrolled the list, and pressing whatever ends up under their
    /// thumb is exactly the surprise this whole type exists to prevent.
    dragging: bool,
    /// Whether its part in the gesture is already over.
    ///
    /// Set on the finger left behind when the other one produced the
    /// tap, so that a two-finger press is one click and not two. The
    /// same trick `hotbar::Gestures` plays for the same reason.
    spent: bool,
}

/// The fingers on a screen that is being read.
///
/// Deliberately two, and no more. One is the pointer and the other is
/// the modifier it is held with; a third has nothing left to mean, and
/// deciding what three simultaneous drags are worth is a question with
/// no good answer and no player asking it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pointer {
    /// The finger that arrived first. It owns the scrolling, and while
    /// a second one is on the glass it is the modifier.
    first: Option<OnGlass>,
    /// The one that arrived while the first was there.
    second: Option<OnGlass>,
}

/// How far a finger may wander and still have been a tap.
///
/// A fraction of the screen's shorter side, for the reason the module
/// header gives: in pixels this is four times bigger on one phone than
/// on another, and it has to be the same *distance* on both. A finger
/// pressing firmly rolls a millimetre or two, which on the screen this
/// was cut for is about twenty pixels.
const TAP_SLOP: f32 = 0.02;

/// How far the finger drags for one line of scroll.
///
/// A list row, near enough. Larger and the list crawls behind the
/// thumb; smaller and it outruns it -- and a list that moves further
/// than the finger did is one the player stops trusting to stay where
/// they put it.
const SCROLL_LINE: f32 = 0.055;

/// How long a finger must rest before its lift is the *other* button.
///
/// Half a second, which is what Android has called a long press since
/// there were Androids: `ViewConfiguration`'s own default. A number the
/// player's hand already knows is worth more than a better number it
/// does not, and on a screen full of small squares the cost of getting
/// it wrong is a stack split when a stack was meant to move.
///
/// Long enough, too, that a deliberate but unhurried tap is still a
/// tap: the slow end of a real tap on this screen measures about 200 ms.
const HOLD_FOR_SECONDARY: std::time::Duration = std::time::Duration::from_millis(500);

impl OnGlass {
    fn new(id: TouchId, at: (f32, f32), now: std::time::Instant) -> Self {
        Self {
            id,
            origin: at,
            scrolled_to: at.1,
            down_at: now,
            dragging: false,
            spent: false,
        }
    }

    /// Whether this finger has travelled far enough to have stopped
    /// being a tap, and remembers the answer.
    fn note_travel(&mut self, x: f32, y: f32, short: f32) {
        if !self.dragging
            && (x - self.origin.0).hypot(y - self.origin.1) > TAP_SLOP * short
        {
            self.dragging = true;
        }
    }
}

impl Pointer {
    /// Reads one touch event.
    ///
    /// `size` is passed each time rather than stored because a phone
    /// can rotate between two events of the same gesture, and a
    /// threshold measured against the old screen is a threshold
    /// measured against nothing.
    ///
    /// `now` likewise arrives from the caller: whether a press was a
    /// rest is a rule about elapsed time, and a rule about time that
    /// can only be tested by sleeping is a rule that gets tested once.
    pub fn handle(
        &mut self,
        size: Size,
        id: TouchId,
        phase: TouchPhase,
        x: f32,
        y: f32,
        now: std::time::Instant,
    ) -> Gesture {
        let short = {
            let size = size.non_zero();
            (size.width.min(size.height)) as f32
        };
        match phase {
            TouchPhase::Started => {
                // **A finger cannot land twice.** A number the pointer
                // still holds belongs to a finger whose lift went to the
                // world instead -- the screen shut under it -- and the
                // phone gives the next finger the lowest number free,
                // which is that one. Kept, the stale finger was the
                // "first" of every later tap: refused as the same finger
                // landing again, and the first tap on the next screen
                // came to nothing. (`frame::events::settle_the_glass`
                // drops it at the frame as well; this is the guard for
                // the frame that has not come yet.)
                if self.first.is_some_and(|f| f.id == id) {
                    self.first = self.second.take();
                } else if self.second.is_some_and(|f| f.id == id) {
                    self.second = None;
                }
                if self.first.is_none() {
                    self.first = Some(OnGlass::new(id, (x, y), now));
                } else if self.second.is_none()
                    // **Not once the first has become a drag.** A finger
                    // landing half way through a scroll is a palm, not a
                    // modifier, and letting it become one would turn the
                    // end of every drag into a press.
                    && self.first.is_some_and(|f| f.id != id && !f.dragging)
                {
                    self.second = Some(OnGlass::new(id, (x, y), now));
                }
                Gesture::Moved
            }
            TouchPhase::Moved => {
                // The modifier is followed but never scrolls: two
                // fingers each handing out lines would move a list twice
                // as far as either of them travelled.
                if let Some(finger) = self.second.as_mut().filter(|f| f.id == id) {
                    finger.note_travel(x, y, short);
                    return Gesture::Moved;
                }
                let Some(finger) = self.first.as_mut().filter(|f| f.id == id) else {
                    return Gesture::Moved;
                };
                finger.note_travel(x, y, short);
                if !finger.dragging {
                    return Gesture::Moved;
                }
                // Whole lines only, with the remainder left on the
                // finger: handing out a fraction of a line every event
                // and rounding it away is a list that refuses to move
                // however far it is dragged.
                let travelled = y - finger.scrolled_to;
                let lines = (travelled / (SCROLL_LINE * short)).trunc();
                if lines == 0.0 {
                    return Gesture::Moved;
                }
                finger.scrolled_to += lines * SCROLL_LINE * short;
                // **The content follows the finger**, the way a sheet of
                // paper does: dragging up moves the list up, which shows
                // what was below it. `MouseWheel` counts a scroll
                // towards the end of a list as negative -- see the
                // handler in `lib.rs` -- and a finger moving up is a
                // decreasing y, so the sign already agrees and must not
                // be "corrected".
                Gesture::Scrolled(lines)
            }
            TouchPhase::Ended => self.lift(id, now),
            TouchPhase::Cancelled => {
                // The system taking a finger away is not a click, even
                // if it never moved: a notification pulled down over the
                // screen must not press the button underneath it. And
                // the finger left behind is spent with it -- one of the
                // two was taken, so whatever the pair was going to mean
                // is no longer available to mean it.
                self.forget(id);
                Gesture::Nothing
            }
        }
    }

    /// Lets go of a finger, and says what it did.
    fn lift(&mut self, id: TouchId, now: std::time::Instant) -> Gesture {
        // The younger finger first: while two are down it is the one
        // that is pointing at something. See [`Chord`].
        if let Some(finger) = self.second.filter(|f| f.id == id) {
            self.second = None;
            let modifier = self.first;
            if finger.spent
                || finger.dragging
                || modifier.is_some_and(|f| f.dragging)
            {
                return Gesture::Nothing;
            }
            // The hand that is left cannot also be a click: two fingers
            // pressed once, not twice.
            if let Some(first) = self.first.as_mut() {
                first.spent = true;
            }
            return Gesture::Tapped(match modifier {
                Some(_) => Chord::Quick,
                // Its partner has already gone, so there was nothing
                // holding it: an ordinary press, decided by how long it
                // stayed like any other.
                None => Self::alone(finger, now),
            });
        }

        let Some(finger) = self.first.filter(|f| f.id == id) else {
            return Gesture::Nothing;
        };
        self.first = None;
        // The elder finger going while a younger one is still down is
        // the modifier letting go, not a press. The younger one is
        // promoted: it is the only finger on the glass now, and it is
        // still on whatever it was pointing at, so it can still be a
        // click of its own.
        if let Some(younger) = self.second.take() {
            self.first = Some(younger);
            return Gesture::Nothing;
        }
        if finger.spent || finger.dragging {
            return Gesture::Nothing;
        }
        Gesture::Tapped(Self::alone(finger, now))
    }

    /// What a single finger's lift was, by how long it stayed.
    fn alone(finger: OnGlass, now: std::time::Instant) -> Chord {
        if now.duration_since(finger.down_at) >= HOLD_FOR_SECONDARY {
            Chord::Secondary
        } else {
            Chord::Plain
        }
    }

    /// Drops one finger and spends the other.
    fn forget(&mut self, id: TouchId) {
        if self.first.is_some_and(|f| f.id == id) {
            self.first = self.second.take();
        } else if self.second.is_some_and(|f| f.id == id) {
            self.second = None;
        } else {
            return;
        }
        if let Some(left) = self.first.as_mut() {
            left.spent = true;
        }
    }

    /// Forgets whatever was in progress.
    ///
    /// For the moments the screen underneath changes out from under the
    /// finger -- a menu opening, a world loading -- where carrying the
    /// gesture over would land a tap on a screen it was never aimed at.
    pub fn release(&mut self) {
        self.first = None;
        self.second = None;
    }
}

/// Everything the fingers are currently doing.
#[derive(Default)]
pub struct Touch {
    layout: Layout,
    /// What INTERFACE SIZE was when the layout was last worked out.
    /// See [`Touch::resize`].
    ui_scale: f32,
    /// The finger on the movement stick.
    stick: Option<Finger>,
    /// The finger turning the camera.
    look: Option<Finger>,
    /// Which button each held finger is on.
    ///
    /// A list rather than a set of flags because a finger has to be
    /// tracked back to the button it went down on: a thumb that slides
    /// off the jump button must stop jumping, and the only way to know
    /// which button to release is to remember which one it took.
    held: Vec<(TouchId, Slot)>,
    /// Look movement since the last frame drained it.
    look_delta: (f32, f32),
    /// A short tap in the look area, waiting to be collected.
    ///
    /// A flag rather than a queue: at most one finger is in the look
    /// area, and two taps between two frames are two blocks the player
    /// could not have aimed separately anyway.
    place: bool,
    /// Whether the wheel's members are out.
    ///
    /// **Here and not in the layout's own hands**, even though the
    /// layout carries a copy: the layout is worked out afresh from a
    /// screen size and an arrangement, and a value that survives that
    /// has to be owned by something that survives it too. The copy in
    /// the layout is what the drawing and the hit-testing read, and it
    /// is written from here.
    wheel_open: bool,
    /// Whether the crosshair is on something that can be dug up whole, as
    /// the game last said (`set_uproot_here`). Owned here for the wheel's
    /// reason; the layout's copy of what it makes of the act button is what
    /// is drawn and pressed.
    uproot_here: bool,
    /// Whether there is a horse at hand, as the game last said
    /// (`set_horse_here`), for the wheel's reason.
    horse_here: HorseAtHand,
    /// Whether the crosshair is on a thing a hand can take, as the game last
    /// said (`set_pick_up_here`), for the wheel's reason.
    pick_up_here: bool,
    /// Whether the crosshair is on a butcher's table the cleaver can go into
    /// or come out of, as the game last said (`set_cleaver_here`), for the
    /// wheel's reason.
    cleaver_here: bool,
    /// Whether the crosshair is on something worked by holding the use
    /// button -- a pestle, a dasher, a spit -- with the
    /// hands right for it, as the game last said (`set_work_here`), for the
    /// wheel's reason.
    work_here: bool,
    /// The finger on the act button and the role it pressed, held until it
    /// lifts. See [`Touch::act_now`].
    act_hold: Option<(TouchId, ActOnGlass)>,
    /// What the hands hold that has a button of its own: a shield in the
    /// belt, a bow in the hand. See [`Touch::set_holding`].
    holding: Holding,
    /// The fingers holding an aiming button, and where each last was. See
    /// [`aims`].
    aiming: Vec<(TouchId, (f32, f32))>,
    /// **The thumb on CHAT, and since when** -- a short tap opens the chat,
    /// a hold whistles (`WHISTLE_HOLD`). See [`Touch::take_whistle`].
    chat_hold: Option<ChatHold>,
}

/// How long the chat button is held before it whistles instead, in seconds.
///
/// **A hold on CHAT and not a button of its own** -- "придумай как сделать
/// на андройд". The glass has no room for one more button that is wanted a
/// few times an hour (`settings::TouchLayout::default` says where every one
/// went and why), and a whistle is the same act as a line in the chat: a
/// word to the others. Half a second is longer than any tap (a tap is a
/// tenth to a quarter) and short enough that a player who means to whistle
/// is not waiting for it. While the thumb is down past it the button says
/// WHISTLE (`Touch::whistle_hold`), so a player who meant to chat and held
/// too long sees why the box did not open.
pub const WHISTLE_HOLD: f32 = 0.5;

/// The thumb on CHAT: which finger, which slot, since when, and whether it
/// has whistled yet.
#[derive(Debug, Clone, Copy)]
struct ChatHold {
    id: TouchId,
    slot: Slot,
    since: std::time::Instant,
    whistled: bool,
}

/// What the game says is in the hands, for the buttons that only mean
/// something with it there.
///
/// **Two booleans handed down, and not the pack.** This layer is not
/// supposed to know what a shield is (see `platform` in CLAUDE.md); the game
/// says "there is one" and this layer hides the button that raises it when
/// there is not -- so the glass carries SHIELD while a shield is in the belt
/// and BOW while a bow is in the hand, and is clear of both the rest of the
/// time. A phone screen is mostly thumb already, and a button for a thing the
/// player is not holding is a piece of the world they cannot see past for
/// nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Holding {
    pub shield: bool,
    pub bow: bool,
    /// Something in the hand a hand can throw (`throwing::throwable`): the
    /// act button is THROW when nothing else wants it (`act_for`).
    pub throw: bool,
    /// In the saddle: CROUCH is off the glass, where the act button is the
    /// rein (`settings::Emits::Crouch`).
    pub riding: bool,
    /// The world keeps no recipe book (`journal::Pages`), so RECIPES is not
    /// on the glass: the one condition the button has, and not one about
    /// the hands -- but the same gate, because it is the same question of
    /// what is shown. Negative so that the default is the book.
    pub no_book: bool,
}

/// What the one act button is (`settings::Emits::Act`, which says why there
/// is one and not two).
///
/// **`Either` is the editor's**, where the button has to be drawn and moved
/// whatever is in the hands, and the default of a layout nobody has told
/// anything yet -- the game itself only ever lays out `Bow`, `Uproot` or
/// `Off` (`Touch::act_now`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ActOnGlass {
    /// Nothing to draw and nothing to dig: off the glass.
    Off,
    /// A bow in the hand: held draws, lifted looses, slid aims.
    Bow,
    /// No bow, and the crosshair on something that comes up whole: held,
    /// a careful dig.
    Uproot,
    /// Both at once, which only the editor means.
    #[default]
    Either,
    /// **In the saddle: the rein**, which is the rein key (C on a keyboard,
    /// `keybinds::Action::Rein`) under a thumb. Held with the stick pushed,
    /// a walk; tapped with the horse standing, down off it.
    ///
    /// A phone had no rein at all, and so a rider on glass could neither
    /// walk a horse nor ever get off one: the rein key was the only way down
    /// (`frame::body`), and there is no C on a phone. A player who sat on a
    /// horse on a phone was on it until they quit the game.
    Rein,
    /// **On foot, the crosshair on a horse wearing saddlebags: the bags.**
    /// A tap is the rein key held and the right click at once, which is
    /// what opens them on a keyboard (`interact::right_click_on_an_animal`)
    /// -- one thumb, because a phone's two would be the stick and this.
    Bags,
    /// **Something in the hand that flies, and nothing else at hand: the
    /// throw.** Held, it is the drop key held under a thumb
    /// (`frame::arms::Thumbs::throw`): the arm goes back for as long as the
    /// thumb stays, the gauge at the crosshair fills as the bow's does, and
    /// lifting it throws -- further the longer it was held, a whole throw
    /// at a second (`throwing::charge`). A tap is the drop at the feet, as
    /// the key's tap is.
    ///
    /// **Last, and not a button of its own.** A stone, a stick or a knife is
    /// in the hand most of the time, so a THROW button would stand on the
    /// glass most of the time -- one more circle of the world behind glass
    /// beside JUMP, PACK and SHIELD, on a screen whose right-hand edge is
    /// already spoken for (`settings::Emits::Act` says how full it is). The
    /// act button is the one place there that is empty exactly when nothing
    /// else is at hand, and every role before this one is a thing the player
    /// went to on purpose -- a bow drawn, a horse ridden, a plant aimed at --
    /// where a stone in the hand is often only what was picked up last.
    Throw,
    /// **The crosshair on a thing lying, or an arrow in a tree: PICK UP.** A
    /// tap is the pick-up key's press (`frame::events::act_on_the_glass`),
    /// so it goes down the one path the key goes down
    /// (`interact::pick_up_aimed`).
    ///
    /// A tap in the look area on the thing already took it
    /// (`interact::right_click_on_a_thing_lying`), and that is not a reason
    /// to leave this off: nothing on the glass *said* so. On a keyboard the
    /// line under the crosshair says it (`hud::pick_up_hint`); on a phone
    /// the line would name a key nobody has, so the act button is the line
    /// -- a word where the thumb already looks, there exactly while there is
    /// something to take.
    PickUp,
    /// **The crosshair on a butcher's table, with the cleaver in hand or one
    /// standing in it: CLEAVER.** A tap is the modifier and the click at
    /// once, which is what drives the cleaver in and takes it out on a
    /// keyboard (`interact::cleaver_at_table`) -- the bags' arrangement, one
    /// thumb for both. The SHIFT button and a tap on the table do the same,
    /// and nothing on the glass said so.
    Cleaver,
    /// **The crosshair on something worked by holding: WORK.** Held, it is
    /// the use button held (`InputState::working`): the pestle pounds, the
    /// dasher churns, for as long as the thumb stays.
    ///
    /// A phone had no way to hold the use button at all: a press on glass
    /// is a tap and nothing else (`frame::events::use_button`), so a mortar
    /// took its handfuls on a phone and was never pounded -- a tap at a bowl
    /// of raw handfuls is the pestle's, and the pestle is the held button's.
    /// Rejected: **a tap a stroke.** Forty taps for a churn of milk is the
    /// chore the hold is there to spare a mouse hand, and a thumb tapping
    /// the look area also turns the view a little each time.
    ///
    /// **Before everything but the bow and the horse**, for the cleaver's
    /// reason: a churn or a mortar is a thing walked up to on purpose, and
    /// nothing lies in its cell to be picked up.
    Work,
}

/// Which of the horse's two roles the act button has, if either: the game's
/// answer to "is there a horse at hand", handed down the way the hands are
/// (`Holding`), because this layer does not know what a horse is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HorseAtHand {
    #[default]
    None,
    /// The player is riding one.
    Riding,
    /// On foot, looking at one that wears saddlebags.
    Bags,
}

/// What the act button is for what is at hand: the bow first, because a
/// bow in the hand is a choice the player made and a plant in the crosshair
/// is only where they happen to be looking -- and a careful dig with a bow
/// in the hand would be a dig with no hand free for it.
///
/// **The horse before the plant**: a rider cannot dig, and a horse in the
/// crosshair is nearer the hand than the fern under its hooves. **The throw
/// after all of them** (`ActOnGlass::Throw` says why).
///
/// **The thing lying before the plant**, for the order a right click is
/// tried in on a keyboard (`interact::right_click_on_a_thing_lying` comes
/// before anything the ground is asked): a stone dropped in a meadow lies in
/// a tuft's cell as often as not, and DIG UP over it would tear up the tuft
/// the player was not looking at. **After the horse**: the rein is the only
/// way off one, and the bags are a thing the player walked up to on purpose.
pub fn act_for(bow: bool, horse: HorseAtHand, pick_up_here: bool, uproot_here: bool, throw: bool) -> ActOnGlass {
    act_for_at(bow, horse, false, pick_up_here, uproot_here, throw)
}

/// [`act_for`], told also whether the crosshair is on a butcher's table the
/// cleaver goes into or out of (`ActOnGlass::Cleaver`).
///
/// **After the horse and before the thing lying**: a table is a thing the
/// player walked up to with the cleaver on purpose, and nothing lies in a
/// table's cell to be taken -- what lies *on* it is in the cell above, which
/// the crosshair at the table is not on. **Before the throw**, because the
/// cleaver in the hand at its table is a cleaver to put away, not to throw.
pub fn act_for_at(
    bow: bool,
    horse: HorseAtHand,
    cleaver_here: bool,
    pick_up_here: bool,
    uproot_here: bool,
    throw: bool,
) -> ActOnGlass {
    if !bow && horse == HorseAtHand::None && cleaver_here {
        return ActOnGlass::Cleaver;
    }
    if bow {
        ActOnGlass::Bow
    } else if horse == HorseAtHand::Riding {
        ActOnGlass::Rein
    } else if horse == HorseAtHand::Bags {
        ActOnGlass::Bags
    } else if pick_up_here {
        ActOnGlass::PickUp
    } else if uproot_here {
        ActOnGlass::Uproot
    } else if throw {
        ActOnGlass::Throw
    } else {
        ActOnGlass::Off
    }
}

/// Whether a button is on the glass for what the hands hold: every button is,
/// except the shield's without a shield. (The act button answers to more than
/// the hands, and is taken off in `Layout::for_size_in`.)
///
/// **There was a map's too, and there is no map button now.** MAP stood on
/// the glass only while a map was in the pack, which made it the one way to
/// the journal a phone had -- and so the recipe book was out of reach of
/// every player who had not made a map. The book and the map are buttons in
/// the pack's title band (`inventory_screen::journal_button_rect`), reached
/// with or without a map, and the thumb button went: see
/// `settings::laid_over_the_shipped` for what a saved arrangement that still
/// names it comes out as.
///
/// **RECIPES stands where MAP stood, and on no condition**: the book is worth
/// opening with nothing in the hands, so there is no state in which it is
/// the dead button MAP was without a map. See the spot in
/// `settings::TouchLayout::default`.
fn wanted_for(emits: crate::settings::Emits, holding: Holding) -> bool {
    match emits {
        crate::settings::Emits::Guard => holding.shield,
        crate::settings::Emits::Crouch => !holding.riding,
        crate::settings::Emits::Key(crate::platform::Key::KeyB) => !holding.no_book,
        _ => true,
    }
}

/// Takes off the glass what the hands do not hold. After everything else,
/// because it is a rule about what is shown and every other rule is about
/// where.
fn gate(layout: &mut Layout, holding: Holding) {
    for button in layout.buttons.iter_mut() {
        if !wanted_for(button.emits, holding) {
            button.shown = false;
        }
    }
}

/// Whether a thumb on this button also aims: the shield's, and the act
/// button while it is the bow. A finger that slides while it holds one turns
/// the camera, as a finger in the look area does -- so one thumb draws, aims
/// and looses, and one holds the shield up and turns it to the wolf -- and
/// sliding off the button does not let it go.
///
/// **Not the act button as the dig.** A careful dig is aimed before it is
/// pressed and held still while it works, and it is the one hold on this
/// side that a thumb must be able to abandon by sliding off -- the way every
/// other button here is let go of -- rather than only by lifting.
fn aims(emits: crate::settings::Emits, act: ActOnGlass) -> bool {
    match emits {
        crate::settings::Emits::Guard => true,
        crate::settings::Emits::Act => act == ActOnGlass::Bow,
        _ => false,
    }
}

/// What CHAT sends: Enter, the one key on the glass that opens the box
/// (`settings::Emits::label`).
fn chat_key() -> crate::settings::Emits {
    crate::settings::Emits::Key(crate::platform::Key::Enter)
}

impl Touch {
    /// Tells the glass what the hands hold, and puts on or takes off the
    /// buttons that go with it. Cheap when nothing changed, which is every
    /// frame but the one the bow comes out.
    ///
    /// It used to re-lay with [`Layout::for_size`], which knows nothing of
    /// the crosshair -- harmless while the dig had a button of its own and
    /// the next `resize` put it back, and wrong once the bow and the dig
    /// were one button: putting the bow away at a fern would have taken the
    /// button off for the frame in which it should have become DIG UP.
    pub fn set_holding(&mut self, holding: Holding) {
        if self.holding == holding {
            return;
        }
        self.holding = holding;
        self.relayout();
    }

    /// What the act button is now: **the role the thumb on it pressed, for
    /// as long as it stays down**, and otherwise what is at hand
    /// ([`act_for`]).
    ///
    /// Held, because the two roles are held gestures and what is at hand
    /// changes under them. A drawn bow swung across a fern would become a
    /// careful dig of the fern in mid-draw -- the arrow dropped, the fern
    /// dug with the bow hand, and the button's label changing under the
    /// thumb -- and a dig whose plant came up would turn into nothing and
    /// vanish from under the thumb that is still on it. The role changes
    /// when the thumb lifts, which is the one moment the player is not
    /// relying on it.
    pub fn act_now(&self) -> ActOnGlass {
        match self.act_hold {
            Some((_, role)) => role,
            // WORK, ahead of the rest of `act_for_at`'s order and behind the
            // bow and the horse (`ActOnGlass::Work`).
            None if self.work_here && !self.holding.bow && self.horse_here == HorseAtHand::None => ActOnGlass::Work,
            None => act_for_at(
                self.holding.bow,
                self.horse_here,
                self.cleaver_here,
                self.pick_up_here,
                self.uproot_here,
                self.holding.throw,
            ),
        }
    }

    /// Lays the controls out again for everything this layer was last told.
    /// The one place that does it, so that no caller can forget the act
    /// button's role or the hands (it was two places that each remembered
    /// one of them).
    fn relayout(&mut self) {
        self.layout = Layout::for_size_in(
            self.layout.size,
            self.layout.arrangement,
            self.ui_scale,
            self.wheel_open,
            self.act_now(),
        );
        gate(&mut self.layout, self.holding);
    }

    /// Whether a thumb is drawing the bow: the act button held in the role
    /// of the bow.
    pub fn is_drawing(&self) -> bool {
        self.act_now() == ActOnGlass::Bow && self.act_held()
    }

    /// Whether a thumb is on the act button as the throw: a level, held
    /// for the charge and let go for the throw (`frame::arms::Thumbs::throw`).
    pub fn is_throwing(&self) -> bool {
        self.act_now() == ActOnGlass::Throw && self.act_held()
    }

    /// Whether a thumb is on the act button, whatever it is.
    fn act_held(&self) -> bool {
        self.held_slots()
            .any(|slot| matches!(self.layout.buttons.get(slot).map(|b| b.emits), Some(crate::settings::Emits::Act)))
    }

    /// Tells the controls how big the screen is.
    ///
    /// Cheap, and called every frame rather than on resize only: a
    /// phone rotating is a resize the game may not have been told about
    /// yet, and laying out four circles is arithmetic.
    pub fn resize(
        &mut self,
        size: Size,
        arrangement: crate::settings::TouchLayout,
        ui_scale: f32,
    ) {
        // The scale is compared too, because the bar the controls are
        // kept clear of grows with it -- see `lift_clear_of_the_bar`.
        // Left out, a player moving INTERFACE SIZE would widen the
        // hotbar under buttons that never moved.
        let scale_changed = self.ui_scale != ui_scale;
        if self.layout.size != size
            || !self.layout.arrangement.same_as(&arrangement)
            || scale_changed
            || self.layout.wheel_open != self.wheel_open
            || self.layout.act != self.act_now()
        {
            self.ui_scale = ui_scale;
            self.layout = Layout::for_size_in(size, arrangement, ui_scale, self.wheel_open, self.act_now());
            gate(&mut self.layout, self.holding);
        }
    }

    /// Tells the glass whether the crosshair is on something that can be
    /// dug up whole, and re-lays the controls at once if that changed --
    /// with no bow in the hand the act button comes and goes with it
    /// (`settings::Emits::Act`). At once for `set_wheel`'s reason: a
    /// button drawn a frame late is a first tap that lands on the world.
    ///
    /// **A thumb already on the button keeps it**, and keeps it as DIG UP
    /// (`act_now`): the finger is tracked to the slot it went down on
    /// (`held`), and its lift still releases it. What stops the held button
    /// digging on at whatever the crosshair moves to next is the caller,
    /// which counts it only while this is true (`Touch::is_uprooting`).
    pub fn set_uproot_here(&mut self, here: bool) {
        if self.uproot_here == here {
            return;
        }
        self.uproot_here = here;
        self.relayout();
    }

    /// Tells the glass whether there is a horse at hand (`HorseAtHand`), and
    /// re-lays the controls at once if that changed, for `set_uproot_here`'s
    /// reason.
    pub fn set_horse_here(&mut self, horse: HorseAtHand) {
        if self.horse_here == horse {
            return;
        }
        self.horse_here = horse;
        self.relayout();
    }

    /// Tells the glass whether the crosshair is on a thing a hand can take
    /// (`interact::aimed_pickup`), and re-lays the controls at once if that
    /// changed, for `set_uproot_here`'s reason.
    pub fn set_pick_up_here(&mut self, here: bool) {
        if self.pick_up_here == here {
            return;
        }
        self.pick_up_here = here;
        self.relayout();
    }

    /// Tells the glass whether the crosshair is on something worked by
    /// holding the use button, with the hands right for it
    /// (`logic::mortar::worked_by_holding`), and re-lays the controls at once
    /// if that changed, for `set_uproot_here`'s reason.
    pub fn set_work_here(&mut self, here: bool) {
        if self.work_here == here {
            return;
        }
        self.work_here = here;
        self.relayout();
    }

    /// Whether a thumb is holding the act button as WORK **and** the
    /// crosshair is still on something it works -- `is_uprooting`'s
    /// reason: the button outlives the churn of milk it was pressed at, and
    /// the moment the butter has come the crosshair is on a churn a held
    /// button must not go on sending strokes to.
    pub fn is_working(&self) -> bool {
        self.work_here && self.act_now() == ActOnGlass::Work && self.act_held()
    }

    /// Tells the glass whether the crosshair is on a butcher's table the
    /// cleaver can go into or come out of (`interact::cleaver_at_table`), and
    /// re-lays the controls at once if that changed, for `set_uproot_here`'s
    /// reason.
    pub fn set_cleaver_here(&mut self, here: bool) {
        if self.cleaver_here == here {
            return;
        }
        self.cleaver_here = here;
        self.relayout();
    }

    /// Whether a thumb is on the act button as the rein or the bags: the
    /// rein key, held (`frame::events::act_on_the_glass`).
    pub fn is_reining(&self) -> bool {
        matches!(self.act_now(), ActOnGlass::Rein | ActOnGlass::Bags) && self.act_held()
    }

    /// Whether a thumb is holding the act button as the careful dig **and**
    /// the crosshair is on something it digs up. Both, because the button
    /// outlives the plant: the moment the plant comes up the crosshair is
    /// on the turf under it, and a held button that went on counting would
    /// mow the turf and then dig the earth out from under the next plant.
    pub fn is_uprooting(&self) -> bool {
        self.uproot_here && self.act_now() == ActOnGlass::Uproot && self.act_held()
    }

    /// Opens or closes the wheel, and re-lays the controls at once.
    ///
    /// **At once, and not at the next `resize`.** The layout is what
    /// both the drawing and the hit-testing read, and the touch that
    /// opens the wheel is followed by touches -- and by a frame --
    /// before anything calls `resize` again. Leaving it until then
    /// would mean one frame in which the members are out and cannot be
    /// pressed, which reads as a wheel that ignores the first tap.
    fn set_wheel(&mut self, open: bool) {
        if self.wheel_open == open {
            return;
        }
        self.wheel_open = open;
        self.relayout();
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// A fingerprint of everything `hud::touch_controls` draws from: which
    /// buttons are on the glass and where, which are held, what the act
    /// button is called, and where the walking thumb is.
    ///
    /// ## The bug it closes, which a player found
    ///
    /// The interface is laid out again only when its key changes
    /// (`UiKey` in `lib.rs`), and the glass was not in the key. So the
    /// controls were *pressed* from the live layout and *drawn* from
    /// whatever the last rebuild happened to see. A tap on `...` opened
    /// the wheel -- MENU, CHAT and F3 out and answering -- and the
    /// picture still showed it shut, because nothing on the key had
    /// moved; the player's next jump spent stamina, the key changed, and
    /// the members appeared. "После нажатия кнопки Меню остальные кнопки
    /// становятся невидимыми, хотя работают. Появляются после нажатия
    /// прыжка." The held brightening and the stick's knob were stale in
    /// the same way, for the same reason, and nobody had said so.
    ///
    /// **The thumb to the whole pixel**, so a resting thumb that the
    /// platform reports as wandering by a fraction does not rebuild the
    /// interface; a thumb pushing the stick does, once a frame, which is
    /// what a knob that follows it costs.
    ///
    /// Rejected: **a vertex list of the glass's own, rebuilt every frame
    /// and drawn after the cached one.** Cheaper while walking, and wrong
    /// in its order: the chat's log is drawn over the controls (it sits
    /// over the stick's corner), and the controls under the log would
    /// become the controls over it.
    pub fn ui_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let pixel = |(x, y): (f32, f32)| (x.round() as i32, y.round() as i32);
        let placed = |p: &Placed, h: &mut std::collections::hash_map::DefaultHasher| {
            p.shown.hash(h);
            pixel(p.centre).hash(h);
            pixel(p.half).hash(h);
            p.emits.hash(h);
        };
        placed(&self.layout.stick, &mut h);
        for (slot, button) in self.layout.buttons.iter().enumerate() {
            placed(button, &mut h);
            self.is_held(slot).hash(&mut h);
        }
        self.layout.act.hash(&mut h);
        self.whistle_hold().hash(&mut h);
        self.stick_thumb().map(|thumb| (pixel(thumb.origin), pixel(thumb.at))).hash(&mut h);
        h.finish()
    }

    /// **The whistle, once, when CHAT has been held [`WHISTLE_HOLD`]**.
    /// Asked every frame, for `is_mining`'s reason: a thumb resting still
    /// sends no events, and the moment a tap becomes a hold arrives while
    /// the platform has nothing to say.
    pub fn take_whistle(&mut self, now: std::time::Instant) -> bool {
        match self.chat_hold.as_mut() {
            Some(hold) if !hold.whistled && now.saturating_duration_since(hold.since).as_secs_f32() >= WHISTLE_HOLD => {
                hold.whistled = true;
                true
            }
            _ => false,
        }
    }

    /// The thumb on CHAT, if one is there: its slot, and whether it has
    /// whistled -- what the button is labelled while it is held.
    pub fn whistle_hold(&self) -> Option<(Slot, bool)> {
        self.chat_hold.map(|hold| (hold.slot, hold.whistled))
    }

    /// Whether a button is currently held down.
    pub fn is_held(&self, slot: Slot) -> bool {
        self.held.iter().any(|(_, held)| *held == slot)
    }

    /// Every button with a thumb on it.
    ///
    /// For the one thing that is a level rather than an edge -- mining
    /// -- where the caller has to ask "is any button that means *this*
    /// held", and only the caller knows what a button means.
    pub fn held_slots(&self) -> impl Iterator<Item = Slot> + '_ {
        self.held.iter().map(|(_, slot)| *slot)
    }

    /// Feeds one touch in, and says what it did to the buttons.
    /// `now` is the moment this touch happened, and it is passed in
    /// rather than read here so that the rule deciding place-or-mine is
    /// a pure function of it -- see [`Hand`] and the tests below, which
    /// hand it invented times.
    pub fn handle(
        &mut self,
        id: TouchId,
        phase: TouchPhase,
        x: f32,
        y: f32,
        now: std::time::Instant,
    ) -> Hit {
        match phase {
            TouchPhase::Started => self.down(id, x, y, now),
            TouchPhase::Moved => self.moved(id, x, y),
            // A cancelled touch is a finger the system took away -- a
            // notification pulled down mid-stride. Treated exactly like
            // a lift, because the alternative is a player who comes
            // back to the game still walking, or still mining.
            TouchPhase::Ended | TouchPhase::Cancelled => self.up(id),
        }
    }

    fn down(&mut self, id: TouchId, x: f32, y: f32, now: std::time::Instant) -> Hit {
        // **A finger cannot land twice.** The phone numbers fingers by
        // the lowest number free, so a finger arriving under a number
        // the stick or the camera still holds means the old one's lift
        // went somewhere else -- to the bar, to a screen -- and it has
        // been gone for a while. Kept, it made the look area "busy" for
        // good: one finger at a time is its rule, so every later tap in
        // it was refused, and the tap that opens a workbench did
        // nothing.
        if self.stick.is_some_and(|f| f.id == id) {
            self.stick = None;
        }
        if self.look.is_some_and(|f| f.id == id) {
            self.look = None;
        }
        // Buttons first: they sit inside the look area, and a thumb on
        // the mine button must mine rather than turn the camera.
        if let Some(slot) = self.layout.button_at(x, y) {
            self.held.push((id, slot));
            // CHAT waits to see whether it is a tap or a hold
            // (`WHISTLE_HOLD`): its key goes down on the lift, as a tap, or
            // never, as a whistle.
            if self.layout.buttons.get(slot).is_some_and(|b| b.emits == chat_key()) && self.chat_hold.is_none() {
                self.chat_hold = Some(ChatHold { id, slot, since: now, whistled: false });
                return Hit::Nothing;
            }
            // The act button's role is the one it was drawn with when the
            // thumb landed, and it is kept until the thumb lifts (`act_now`).
            // Only the first thumb on it locks it: a second is on a button
            // that already means something.
            if self.layout.buttons.get(slot).is_some_and(|b| b.emits == crate::settings::Emits::Act)
                && self.act_hold.is_none()
            {
                self.act_hold = Some((id, self.layout.act));
            }
            if self.layout.buttons.get(slot).is_some_and(|b| aims(b.emits, self.act_now())) {
                self.aiming.push((id, (x, y)));
            }
            // The hub opens and closes on the *press* rather than on
            // the lift, because everything else on this glass happens
            // when the thumb lands and a wheel that waited would be the
            // one control in the game that feels slow. Its members are
            // dismissed on the lift instead -- see `up` -- so that a
            // member stays drawn, and drawn as pressed, for as long as
            // the finger is on it.
            if self.layout.hub() == Some(slot) {
                let open = !self.wheel_open;
                self.set_wheel(open);
            }
            return Hit::Pressed(slot);
        }
        // The stick's corner, wherever in it the thumb landed -- and
        // **before the wheel is dismissed**, not after.
        //
        // A thumb landing here is walking, which is the one thing a
        // player does while reaching for the wheel's other side, and it
        // is half the glass away from the wheel. It used to count as "a
        // touch outside the menu" and shut it: a player walking up to a
        // friend opened `...`, adjusted their stride, and the CHAT their
        // other thumb was already on its way to vanished -- so the tap
        // landed in the look area and put a block down instead. The
        // button "did not always work", and it had in fact worked and
        // been taken away.
        if self.layout.is_stick_zone(x, y) {
            // One at a time: a second finger in the corner is a stray
            // palm, not a second player.
            if self.stick.is_none() {
                self.stick = Some(Finger {
                    id,
                    origin: (x, y),
                    at: (x, y),
                    // The stick is not a hand: it never places or mines,
                    // so it has no clock and never becomes a drag.
                    down_at: None,
                    dragged: false,
                    mining: false,
                });
            }
            return Hit::Nothing;
        }
        // **A touch anywhere else puts the wheel away and does nothing
        // else.** Dismissing is what a finger outside an open menu
        // means on every phone there is, and letting the same touch
        // also look or place would make the dismissal cost the player a
        // block in a wall they did not mean to build.
        if self.wheel_open {
            self.set_wheel(false);
            return Hit::Nothing;
        }
        // Everything that is neither a button nor the stick's corner is
        // the look area.
        debug_assert!(self.layout.is_look_area(x, y));
        if self.look.is_none() {
            self.look = Some(Finger {
                id,
                origin: (x, y),
                at: (x, y),
                down_at: Some(now),
                dragged: false,
                mining: false,
            });
        }
        Hit::Nothing
    }

    /// Where the walking thumb is, if one is on the stick: what the stick
    /// is drawn under (`hud::touch_controls`).
    pub fn stick_thumb(&self) -> Option<StickThumb> {
        self.stick.map(|finger| StickThumb {
            origin: finger.origin,
            at: finger.at,
        })
    }

    fn moved(&mut self, id: TouchId, x: f32, y: f32) -> Hit {
        let short = self.layout.size.non_zero().shorter() as f32;
        if let Some(finger) = self.stick.as_mut().filter(|f| f.id == id) {
            finger.at = (x, y);
            return Hit::Nothing;
        }
        if let Some(finger) = self.look.as_mut().filter(|f| f.id == id) {
            // Accumulated rather than assigned: several moves can
            // arrive between two frames, and the camera wants all of
            // them, not the last one.
            self.look_delta.0 += x - finger.at.0;
            self.look_delta.1 += y - finger.at.1;
            finger.at = (x, y);
            // Far enough from where it landed and it is a camera drag,
            // which is neither a place nor a mine. **Not cancelled once
            // mining has started**: a player breaking a block is
            // allowed to look around while they do it, exactly as a
            // mouse held down is.
            if !finger.mining
                && (x - finger.origin.0).hypot(y - finger.origin.1) > TAP_SLOP * short
            {
                finger.dragged = true;
            }
            return Hit::Nothing;
        }
        // A finger that went down on a button and slid off it stops
        // pressing it. Sliding *onto* a button does not press it: that
        // is how a thumb reaching for the stick sets off the inventory.
        //
        // **And it has to say so.** This used to drop the slot out of
        // `held` and answer `Nothing`, which is the same shape of bug
        // the whole `Hit::Released` variant exists to prevent, one
        // level down: the button had stopped being held here and the
        // key it emulates was never released up there. A thumb that
        // pressed JUMP and slid off towards the stick left SPACE down
        // for the rest of the session, and the player bounced across
        // the world until they pressed the button again and let go of
        // it properly.
        if let Some(index) = self.held.iter().position(|(held, _)| *held == id) {
            // **A thumb on the bow or the shield aims as it holds** (`aims`):
            // its movement turns the camera, and it stays held off the
            // button's edge -- the draw is not dropped by the aim.
            let slot = self.held[index].1;
            if self.layout.buttons.get(slot).is_some_and(|b| aims(b.emits, self.act_now())) {
                if let Some(at) = self.aiming.iter_mut().find(|(finger, _)| *finger == id) {
                    self.look_delta.0 += x - at.1 .0;
                    self.look_delta.1 += y - at.1 .1;
                    at.1 = (x, y);
                } else {
                    self.aiming.push((id, (x, y)));
                }
                return Hit::Nothing;
            }
            if self.layout.button_at(x, y).is_none() {
                let (_, slot) = self.held.swap_remove(index);
                self.let_go_of_the_act(id);
                // A thumb that slid off CHAT never pressed its key: nothing
                // to let go of, and no whistle.
                if self.chat_hold.take_if(|hold| hold.id == id).is_some() {
                    return Hit::Nothing;
                }
                return Hit::Released(slot);
            }
        }
        Hit::Nothing
    }

    /// The thumb that locked the act button's role is off it: the role is
    /// what is at hand again, and the button is laid out for it -- which
    /// may be off the glass.
    fn let_go_of_the_act(&mut self, id: TouchId) {
        if self.act_hold.is_some_and(|(finger, _)| finger == id) {
            self.act_hold = None;
            if self.layout.act != self.act_now() {
                self.relayout();
            }
        }
    }

    fn up(&mut self, id: TouchId) -> Hit {
        if self.stick.is_some_and(|f| f.id == id) {
            self.stick = None;
        }
        if let Some(finger) = self.look.filter(|f| f.id == id) {
            self.look = None;
            // What the hand did, decided at the moment it lifts. A
            // finger that mined has already done its work, and one that
            // dragged turned the camera and nothing else.
            self.place = !finger.mining && !finger.dragged;
        }
        // The slot this finger was on, before it is forgotten. The
        // caller needs it to release the key the button emulates; a
        // release that never arrives is a key stuck down.
        let released = self
            .held
            .iter()
            .find(|(held, _)| *held == id)
            .map(|(_, slot)| *slot);
        self.held.retain(|(held, _)| *held != id);
        self.aiming.retain(|(finger, _)| *finger != id);
        self.let_go_of_the_act(id);
        // A member has been chosen, so the wheel has done its job. Closed
        // on the lift rather than on the press for the reason `down`
        // gives: the button has to still be there, and still be drawn
        // as held, while the thumb is on it.
        if released.is_some_and(|slot| self.layout.is_wheel_member(slot)) {
            self.set_wheel(false);
        }
        // CHAT lifted: a tap is its key, pressed now, on the lift -- the
        // chat box opens and takes the glass, and the release has nothing
        // left to reach (`settle_the_glass`). A hold has whistled already,
        // and sends nothing.
        if let Some(hold) = self.chat_hold.take_if(|hold| hold.id == id) {
            return if hold.whistled { Hit::Nothing } else { Hit::Pressed(hold.slot) };
        }
        match released {
            Some(slot) => Hit::Released(slot),
            None => Hit::Nothing,
        }
    }

    /// Whether the hand in the look area is breaking something.
    ///
    /// ## Why the hands are a gesture and not two buttons
    ///
    /// They were two buttons, `MINE` and `PLACE`, and they cost a
    /// quarter of the right-hand side of the glass to say something the
    /// finger already knew. A thumb in the look area is *pointing at
    /// the crosshair* -- that is what the look area is -- so what it
    /// does to the block under the crosshair does not need naming
    /// somewhere else.
    ///
    /// Three answers, split by time and distance rather than by place:
    /// moved turns the camera and touches nothing; a short tap is the
    /// right button; a rested finger is the left button, down and
    /// staying down. **The block is the one under the crosshair, never
    /// the one under the finger** -- in a perspective view a finger
    /// points at a direction, and "tap the cube you want" is a stream
    /// of near misses.
    ///
    /// **Asked every frame, and that is not tidiness.** A finger that
    /// rests without moving produces no touch events at all, so the
    /// moment it stops being a tap and becomes a hold arrives while the
    /// platform has nothing to say. Waiting for the next event would
    /// mean a player could hold still for ever and never start mining
    /// -- which is exactly what holding still means.
    pub fn is_mining(&mut self, now: std::time::Instant) -> bool {
        let Some(finger) = self.look.as_mut() else {
            return false;
        };
        if finger.dragged {
            return false;
        }
        // Latched once it starts, so that looking around while breaking
        // a block does not put the pick down. `moved` stops widening
        // `dragged` for the same reason.
        finger.mining = finger.mining
            || finger.down_at.is_some_and(|at| now.duration_since(at) >= HOLD_TO_MINE);
        finger.mining
    }

    /// Whether the hand asked to place, once.
    ///
    /// An edge where mining is a level, because that is what the two
    /// are: the right mouse button is clicked and the left one is held.
    /// Taken rather than read, so one tap puts down one block however
    /// many times the frame loop asks.
    pub fn take_place(&mut self) -> bool {
        std::mem::take(&mut self.place)
    }

    /// Every finger forgotten.
    ///
    /// Called when the game stops being the thing on screen -- a pause
    /// menu, the activity going away. Touch-up does not arrive for a
    /// finger that was on the glass when the window went, so without
    /// this the player comes back still walking.
    pub fn release_all(&mut self) {
        // A finger that was mining when the world stopped owning the
        // glass has to let go, or the player comes back still breaking
        // the block they were looking at. The same argument the buttons
        // make just below.
        let was_mining = self.look.is_some_and(|f| f.mining);
        self.chat_hold = None;
        self.stick = None;
        self.look = None;
        self.held.clear();
        // The wheel goes away with the fingers. A player who opens
        // their pack and comes back to a wheel they left open two
        // minutes ago has been handed a control they did not choose --
        // and worse, one sitting where they are about to aim.
        self.set_wheel(false);
        self.look_delta = (0.0, 0.0);
        // Nothing left half-done: the level goes with the finger, and a
        // tap nobody collected is not owed to a screen the player has
        // since opened.
        let _ = was_mining;
        self.place = false;
    }

    /// How far the stick is pushed, as a direction and a strength.
    ///
    /// `(0, 0)` when no thumb is on it. X is right, Y is *forward*,
    /// which is up the screen and therefore the negative pixel
    /// direction -- the flip happens here so nothing above has to
    /// remember it.
    pub fn stick(&self) -> (f32, f32) {
        let Some(finger) = self.stick else {
            return (0.0, 0.0);
        };
        let dx = finger.at.0 - finger.origin.0;
        let dy = finger.at.1 - finger.origin.1;
        let radius = self.layout.stick.radius().max(1.0);
        let (mut x, mut y) = (dx / radius, -dy / radius);

        // Clamped as a vector, not per-axis. Dividing each axis
        // separately lets a diagonal push reach 1.41 times the length
        // of a straight one, which is the classic bug that makes
        // running diagonally the fastest way across a world.
        let mut length = (x * x + y * y).sqrt();
        if length > 1.0 {
            x /= length;
            y /= length;
            length = 1.0;
        }

        // A dead zone, because a thumb resting on the glass is not a
        // thumb asking to walk. Rescaled rather than cut off: the
        // strength runs from nothing at the edge of the zone to full at
        // the rim, so the first movement past it starts from a
        // standstill instead of jumping straight to a fifth of walking
        // speed.
        const DEAD_ZONE: f32 = 0.2;
        if length <= DEAD_ZONE {
            return (0.0, 0.0);
        }
        let strength = (length - DEAD_ZONE) / (1.0 - DEAD_ZONE);
        let scale = strength / length;
        (x * scale, y * scale)
    }

    /// The look movement since this was last called, and clears it.
    ///
    /// In the same units a mouse reports -- pixels -- so the player's
    /// existing sensitivity setting means the same thing on both.
    pub fn take_look_delta(&mut self) -> (f32, f32) {
        std::mem::replace(&mut self.look_delta, (0.0, 0.0))
    }
}

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;
