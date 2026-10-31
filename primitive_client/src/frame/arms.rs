//! **The arms: a shield held up, a bow drawn and let go, and what a blow
//! just did to the one holding them.**
//!
//! Where it sits: before the hands (`frame::hands`), because whether a blow
//! may start depends on whether the shield is up and the head is clear, and
//! after the body, because an arrow leaves from where the eye now is. The
//! scenario harness runs this same function, for the reason it runs the
//! hands': a copy of the bow for tests is a bow the game does not have.

use std::time::Instant;

use crate::audio::{self, Audio};
use crate::engine::camera::Camera;
use crate::logic::arms::{self as arms_mod, Arms, Order, Wants};
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::inventory::Inventory;
use crate::logic::{hand, stamina};
use crate::net::network;
use crate::settings::ClientSettings;
use crate::ui::debug::DebugStats;
use crate::ui::{input, keybinds};

/// What the glass is holding for the arms: the shield button, and the act
/// button while it is the bow (`settings::Emits::Guard`, `Emits::Act`), as
/// levels.
#[derive(Debug, Clone, Copy, Default)]
pub struct Thumbs {
    pub guard: bool,
    pub draw: bool,
    /// The act button held as the throw (`touch::ActOnGlass::Throw`): the
    /// drop key's hold under a thumb, charged as long as it is held.
    pub throw: bool,
}

/// One frame of the shield and the bow.
#[allow(clippy::too_many_arguments)]
pub fn step(
    dt: f32,
    now: Instant,
    can_act: bool,
    settings: &ClientSettings,
    input: &input::InputState,
    thumbs: Thumbs,
    inventory: &Inventory,
    chunks: &ChunkManager,
    wind: (f32, f32),
    net: &network::NetworkHandle,
    audio: &Audio,
    camera: &mut Camera,
    stamina: &mut stamina::Stamina,
    strikes: &mut hand::Strikes,
    hand: &mut hand::Hand,
    arms: &mut Arms,
    notice: &mut Option<(String, Instant)>,
    debug_stats: &mut DebugStats,
) {
    let held = inventory.block_in(input.hotbar_slot);
    let bow = held.filter(|&b| primitive_shared::arms::is_bow(b));
    let shield_in_hand = held.is_some_and(primitive_shared::arms::is_shield);
    let use_down = input.using && input.mouse_grabbed;
    let wants = Wants {
        guard: can_act
            && (input.action_down(&settings.keybinds, keybinds::Action::Guard) || thumbs.guard || (use_down && shield_in_hand)),
        draw: can_act && bow.is_some() && (use_down || thumbs.draw),
        shield: arms_mod::shield_in_belt(inventory),
        bow,
        arrow: arms_mod::arrow_to_loose(inventory),
        swinging: strikes.swinging(now),
        throwable: held.filter(|&b| primitive_shared::throwing::throwable(b).is_some()),
        holding: held.is_some(),
        slot: input.hotbar_slot,
        drop_held: can_act && input.action_down(&settings.keybinds, keybinds::Action::Drop),
        whole_stack: input.action_down(&settings.keybinds, keybinds::Action::Sprint),
        throw_held: can_act && thumbs.throw,
    };
    // **A hold the hands were taken from is no throw**: a pause, the pack
    // opened, a body gone down. Without this the release that `can_act`
    // going false looks like would throw what was being wound back.
    if !can_act {
        arms.let_down_throw();
    }
    // **A blow that got through loses the wind-up under way** -- the
    // client's half of the server's rule (`fight::Fighter::lands`), so the
    // arm is seen to falter and no message is sent for a blow the server
    // would refuse.
    if arms.take_fresh_blow() {
        strikes.interrupt();
    }
    // **A bow with nothing to put on the string says so**, once a press,
    // in the player's language: a draw that did nothing and said nothing
    // reads as a button that is broken.
    if wants.draw && wants.bow.is_some() && wants.arrow.is_none() && arms.take_empty_press(true) {
        *notice = Some((settings.language.text(crate::ui::lang::Msg::NoArrows).to_string(), now));
    } else if !wants.draw {
        arms.take_empty_press(false);
    }
    // **What the server says a blow or a throw cost**, out of the tank the
    // bar draws (`ServerMessage::Exerted`), before anything this frame reads
    // the tank.
    stamina.spend(arms.take_exerted());
    let power = arms.draw_power();
    let sway_before = arms.sway();
    let jolt_before = arms.jolt_offset();
    let orders = arms.step(dt, now, wants, stamina);
    // The tremble, as a turn of the view: the point wanders because the
    // arms do. Applied as the change since last frame, so it never walks
    // the aim off by itself. ...and the jolt of a blow taken, on the same
    // terms: the head knocked aside and back to where it was looking.
    let sway = arms.sway();
    let jolt = arms.jolt_offset();
    camera.yaw += sway.0 - sway_before.0 + jolt.0 - jolt_before.0;
    camera.pitch += sway.1 - sway_before.1 + jolt.1 - jolt_before.1;
    let look = camera.forward();
    for order in orders {
        if order == Order::Loose {
            if let (Some(bow), Some(arrow)) = (wants.bow, wants.arrow) {
                // **From the bow the eye sees**: the body's, in its left
                // fist, when the body holds what is held; the corner view
                // model's otherwise.
                let drawn_from = if hand.body_holds() {
                    crate::logic::own_body::eye_arrow_tip(camera.fov_y_radians) + glam::Vec3::Z * primitive_shared::archery::NOCK_AHEAD
                } else {
                    hand::loosed_from()
                };
                arms.loosed(camera.position, look, bow, power.unwrap_or(1.0), arrow, drawn_from);
                heard(audio, Heard::String, None);
                hand.loose();
            }
        }
        // **A throw flies here at once**, from the hand, as the arrow does
        // from the bow -- and the arm goes over as a blow's does. What it is
        // worth and where it lands are the server's (`fight::throw`).
        if let Order::Throw(power) = order {
            if let Some(thing) = wants.throwable {
                let from_hand = if primitive_shared::types::is_weapon(thing) { hand::spear_let_go_from() } else { hand::loosed_from() };
                arms.thrown(camera.position, look, thing, power, stamina.current(), from_hand);
                heard(audio, Heard::Throw, None);
                // **A spear is thrown, not thrust** (`Hand::hurl`): the arm
                // whips over from the wind-up and the hand opens. It was the
                // blow every throw sends the arm through, which for a spear
                // is the lunge.
                if primitive_shared::types::is_weapon(thing) {
                    hand.hurl();
                } else {
                    hand.strike(Some(thing));
                }
            }
        }
        // ...and a tap of the key is what it always was: the thing let fall,
        // heard leaving the hand and landing.
        if let Order::Drop { slot, .. } = order {
            dropped(audio, inventory.block_in(slot));
        }
        net.send(order.message(look));
        debug_stats.network_messages_out_this_second += 1;
    }
    // A blow taken on the shield shakes it, and the arm behind it pays for
    // the blow out of the same tank the hold is billed to.
    if arms.take_fresh_block() {
        hand.shield_struck();
        if let Some(shield) = wants.shield.and_then(primitive_shared::arms::shield) {
            stamina.spend(shield.block_cost);
        }
    }
    // A throw wound back holds the breath, as a full draw does.
    if arms.is_charging() {
        stamina.hold_breath();
    }
    // ...and a spear wound back is drawn back (`Hand::wind_throw`).
    let spear_wound = arms.throw_charge().filter(|_| wants.throwable.is_some_and(primitive_shared::types::is_weapon));
    hand.wind_throw(spear_wound, dt);
    // ...and the tank, told to the server: it holds every blow to the
    // smaller of this and its own copy (`fight::Fighter::breath_said`).
    if let Some(report) = arms.report_breath(now, stamina.current()) {
        net.send(report);
        debug_stats.network_messages_out_this_second += 1;
    }
    hand.nock(wants.arrow);
    hand.set_arms(arms.draw_power(), wants.shield.filter(|_| arms.is_guarding()), dt);
    arms.fly(dt, wind, |x, y, z| chunks.block_at(x, y, z));
    // What the arrows went into, heard where they went into it.
    for (at, into) in std::mem::take(&mut arms.impacts) {
        let sound = match into {
            0 => Heard::IntoWood,
            2 => Heard::IntoFlesh,
            3 => Heard::OnShield,
            4 => Heard::Breaks,
            _ => Heard::IntoGround,
        };
        heard(audio, sound, Some(at.as_dvec3()));
    }
}

/// The sound of something let fall out of the pack: the hand opening, and
/// what it was landing.
///
/// `Sfx::Drop` is the hand -- the same every time -- and what the player is
/// actually listening for is the thing hitting the ground. An ingot and a
/// handful of berries left the hand identically before the second half,
/// which made throwing something away feel like pressing a key rather than
/// like putting it down. One function for the drop key in the world
/// (`Order::Drop`) and over a square of an open screen
/// (`frame::events`), so the two cannot come to sound different.
pub fn dropped(audio: &Audio, thing: Option<primitive_shared::types::BlockId>) {
    audio.play(audio::Sfx::Drop);
    if let Some(thing) = thing {
        audio.play_flat(audio::Sfx::Material(audio::bank::Impact::Place, audio::bank::Material::of(thing)), 0.5, 1.0);
    }
}

/// **The sound of a thing taken up off the ground**, where it lay
/// (`ServerMessage::PickedUp`): the hand closing on it, and the thing itself
/// lifted off what it lay on -- a stone's knock, a stick's rattle, a hide's
/// slither -- quieter and a little higher than the same thing set down
/// (`dropped`), because a lift is the end of a contact and a drop the start
/// of one.
///
/// Recordings the bank already has (`audio::recorded`): the hand is
/// `Sfx::Pickup` -- leather and cloth handled, never a note -- and the thing
/// is its material's own setting-down, moved. What a player listens for is
/// what they picked up; a pick-up that sounded the same for an ingot and a
/// handful of berries is the button-press `dropped` was written to stop.
/// Played by whoever is near enough to hear it, not only the one who bent
/// down: a stone taken up beside you is a sound in your world too.
pub fn picked_up(audio: &Audio, thing: primitive_shared::types::BlockId, at: glam::DVec3) {
    audio.play_at(audio::Sfx::Pickup, at, 0.8, 1.0);
    audio.play_at(audio::Sfx::Material(audio::bank::Impact::Place, audio::bank::Material::of(thing)), at, 0.35, 1.15);
}

/// What the arms sound like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// The string let go: the snap of it, and the arrow leaving.
    String,
    /// An arrow going past.
    Whistle,
    /// A throw: the arm's own rush of air, a little lower than a swing's.
    Throw,
    /// A blow taken on a shield.
    OnShield,
    /// An arrow into wood, earth or flesh, and one that broke.
    IntoWood,
    IntoGround,
    IntoFlesh,
    Breaks,
}

/// Plays one of the arms' sounds, at a place or in the player's own ears.
///
/// **Recordings the bank already has, moved in pitch and level**, and not a
/// new sound drawn for the occasion: the bank is recordings only, CC0, with
/// a line in `SOURCES.md` for each (`audio::recorded`), and a string and an
/// arrow are things *disturbed* -- the rule the whole bank is held to, which
/// a synthesised twang would break the moment it rang on a note. So:
///
/// * **the string** is the swing's rush of air taken down to a heavy
///   whoosh, with the cloth's soft slap an octave up over it -- the string
///   hitting the bracer, which is most of what a bow sounds like to the one
///   holding it;
/// * **a passing arrow** is the same rush taken up and thinned out: a short
///   hiss, not a whistle on a note;
/// * **a blow on a shield** is wood broken, taken down, under the flesh
///   hit: the boards took it, and a body behind them felt it;
/// * **into wood** is a block of wood set down, sharp and high -- the thunk
///   of a point going in -- and **into earth** a spade's first bite;
/// * **into flesh** is the hit the fist already makes; **broken** is wood
///   breaking, high and quiet: a shaft snapping, not a tree.
pub fn heard(audio: &Audio, sound: Heard, at: Option<glam::DVec3>) {
    use audio::{Impact, Material, Sfx};
    let parts: &[(Sfx, f32, f32)] = match sound {
        Heard::String => &[(Sfx::Swing, 0.9, 0.62), (Sfx::Material(Impact::Place, Material::Cloth), 0.6, 1.9)],
        Heard::Whistle => &[(Sfx::Swing, 0.35, 1.8)],
        Heard::Throw => &[(Sfx::Swing, 0.8, 0.85)],
        Heard::OnShield => &[(Sfx::Material(Impact::Break, Material::Wood), 1.0, 0.72), (Sfx::Hit, 0.45, 0.8)],
        Heard::IntoWood => &[(Sfx::Material(Impact::Place, Material::Wood), 0.9, 1.3)],
        Heard::IntoGround => &[(Sfx::Material(Impact::Dig, Material::Dirt), 0.8, 1.25)],
        Heard::IntoFlesh => &[(Sfx::Hit, 0.9, 1.1)],
        Heard::Breaks => &[(Sfx::Material(Impact::Break, Material::Wood), 0.5, 1.7)],
    };
    for &(sfx, gain, pitch) in parts {
        match at {
            Some(at) => audio.play_at(sfx, at, gain, pitch),
            None => audio.play_flat(sfx, gain, pitch),
        }
    }
}
