//! **The player's own body, seen from inside it.**
//!
//! "Сделай так, чтобы было видно тело от первого лица": a look down used to
//! find the grass under an eye with nothing beneath it -- no legs, no
//! boots, the iron greaves just bought nowhere to be seen. Now it finds the
//! figure everybody else sees: the same boxes (`player_model`), the same
//! clocks (`player_pose::Animator`), the same skin and clothes, walking,
//! crouching to a dig, sitting, astride, swimming, lying in bed, crawling --
//! the legs, and the chest over them while upright
//! (`player_model::drawn_in_first_person` says why and how).
//!
//! ## Three ways it could have been done
//!
//! * *A model of its own for the first person*, legs and a belly built for
//!   the view. Rejected: a second figure is a second answer to "what am I
//!   wearing", and the first garment added to one and not the other is a
//!   body that disagrees with itself.
//! * *The whole figure, head and arms and all.* Rejected: the eye is in the
//!   head. The arms are drawn, but not as the others' hang: held out, with
//!   what is held in the right fist (`OwnBody::build_hands_into`) and moved
//!   by the hand's clocks, so there is one pair and it holds the tool. See
//!   `player_model::drawn_in_first_person`.
//! * **The other players' figure, less the head and the arms, put under the
//!   eye (chosen).** Dressed and postured from the player's own line as the
//!   others are sent it (`ServerMessage::YourFigure`,
//!   `RemotePlayers::own_state`) -- the skin is the server's to give, and
//!   nothing else on the client knows it; moved by the client's own
//!   prediction, which is where the eye is. Placed by `player_model::first_person_feet`, which says why it
//!   is a little behind the eye and never above it.
//!
//! ## What it is not drawn for
//!
//! A camera that is not the player's: the menu's backdrop, a death, a
//! placed eye (`PRIMITIVE_EYE`) -- and the switch, «ТЕЛО ОТ ПЕРВОГО ЛИЦА»
//! (`ClientSettings::first_person_body`), with
//! `PRIMITIVE_FIRST_PERSON_BODY=0/1` over it for a before-and-after taken
//! without a menu. The game has no third-person camera, so there is no view
//! in which this and a whole figure of the same player could both be drawn.

use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::{DVec3, Vec2, Vec3};

use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::{PlayerState, Posture};

use crate::logic::player_pose::{Animator, Drive, Pose, Rig};
use crate::net::remote_players::ActorVertex;

/// **A step this long in one frame is a jump of the body, not a walk**, in
/// blocks a second: a respawn, a teleport, the server putting a sleeper in
/// a bed. Ten times a sprint. Read as a walk it would be a stride clock
/// spun a dozen times in one frame.
const NOT_A_WALK: f64 = 60.0;

/// How far above the feet the body is lit from: the chest, as another
/// player is (`remote_players::CHEST`).
const CHEST: f64 = 0.9;

/// What one frame tells the body.
#[derive(Clone, Copy)]
pub struct Moment<'a> {
    /// Where the physics has the feet, and where the eye is drawn from.
    pub feet: DVec3,
    pub eye: DVec3,
    /// Where the eye looks.
    pub look_yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    /// The player's own line as the others are sent it
    /// (`ServerMessage::YourFigure`), or nothing before the first.
    pub own: Option<&'a PlayerState>,
    /// The horse under them as this client predicts it, if any: its yaw.
    pub horse_yaw: Option<f32>,
    /// **The world under the feet**: the top of the highest floor in a box,
    /// min and max corners (`physics::ground_under`), or nothing where
    /// nobody can say -- a test, a photograph of open grass.
    pub ground: Option<&'a dyn Fn(DVec3, DVec3) -> Option<f64>>,
    /// Looking about without turning (`logic::free_look`), and the way the
    /// keys steer meanwhile: the body turns to that, not to the look.
    pub free_look: Option<f32>,
}

/// How far the chest the sun sees bows from the hips looking straight
/// down, in radians (`build_shadow_into`).
const BOW: f32 = 0.35;

// **The chest the eye sees stands upright on the hips, whatever the look.**
// It used to lean back from them by a third of a right angle as the look
// went down (`RECLINE`, 0.6 rad), so that a box's front -- the lacing, the
// belt -- faced an eye over it rather than a plate of its top. The owner
// saw what that cost: "корпус неестественно выгибается назад и проходит
// сквозь блоки". A chest twelve units tall leaned that far puts its top
// four tenths of a block behind the hips, which is past the collider's
// back -- through the wall a player stands against, into the bank behind
// a player looking down into a pit -- and a person looking at their feet
// bows, they never arch. Upright, the chest is the figure everybody else
// sees, it stands over the hips the collider holds
// (`the_first_person_chest_never_leaves_the_collider`), and what the eye
// finds looking down is the top of a chest and the boots ahead of it, the
// way a look down at one's own front finds it.

/// **How far forward of the hips the legs stand under a look down**, in
/// radians at the hip, for the first-person body on its feet.
///
/// Straight legs straight under the eye are two squares looking down -- the
/// tops of the thighs, the boots hidden under them -- and set ahead of the
/// eye, two slabs of their own backs. A person sees the fronts of their
/// shins and the toes of their boots, because their feet are a little ahead
/// of their hips. A fifth of a radian was enough while the hips stood under
/// the eye; set back behind it for the chest (`player_model::EYE_OVER_CHEST`),
/// the knees and the boots' toes show past the belt at a third, and every
/// sole is still over the collider (the toes end 0.23 ahead of its middle,
/// against its 0.3).
///
/// **And a third was two boxes standing out in front of the body** ("ноги
/// тоже неправильные"): the legs of somebody bracing, not standing. With the
/// body the eye sees thinned (`player_model::FIRST_PERSON_DEPTH`) the
/// boots' toes and the knees show past its front with the legs nearly under the hips, as the figure
/// everybody else sees stands.
const STANCE: f32 = 0.12;

/// **Where the first-person fists rest**, in blocks from each shoulder: how
/// far ahead across the ground, looking level and looking straight down; how
/// far up, the same two; and how far in towards the middle. The arms held
/// out in front, nearly level and straight ahead of each shoulder -- seen
/// from the eye they come up from the bottom corners of the frame, the right
/// hand low on the right with the tool going on from it, the middle of the
/// frame clear -- and lowered in front of the belt as the look goes down.
/// Fists placed from the eye instead put the forearms under it, pointing at
/// it: two squares of fist; drawn in towards the middle, a look down found
/// the two arms meeting over the boots like a roof.
const FIST_AHEAD: (f32, f32) = (0.46, 0.42);
const FIST_RISE: (f32, f32) = (0.10, -0.24);
const FIST_IN: f32 = 0.0;

/// **A drawn bow, as the eye sees its own** (`player_model::append_bow_at_the_eye`):
/// the left fist reaches this far along the look, this far left of it and
/// this far under it -- the arm stops short where it cannot reach, and the
/// bow is put where the fist got to -- the stave this tall, leaned this far
/// off the view's upright.
const BOW_AHEAD: f32 = 0.50;
const BOW_LEFT: f32 = 0.07;
const BOW_LOW: f32 = 0.10;
const BOW_HEIGHT: f32 = 0.52;
const BOW_CANT: f32 = 0.18;
const ARROW_REST: f32 = 0.09;

/// How far down a look goes, as a share of straight down, before the upper
/// arms are left out of it (`build_hands_into`).
const STEEP: f32 = 0.72;

/// What `OwnBody::build_hands_into` builds: the arms, in the figures'
/// format; what the fist holds in the terrain's (a block, a model, a torch);
/// and in the dropped items' (a tool, a bow). All three are drawn in the
/// hand's slice of the depth range.
#[derive(Default)]
pub struct FirstPersonHands {
    pub arms: (Vec<ActorVertex>, Vec<u32>),
    pub held: (Vec<crate::engine::mesh::Vertex>, Vec<u32>),
    pub items: (Vec<crate::engine::item_model::ItemVertex>, Vec<u32>),
}

impl FirstPersonHands {
    pub fn clear(&mut self) {
        self.arms.0.clear();
        self.arms.1.clear();
        self.held.0.clear();
        self.held.1.clear();
        self.items.0.clear();
        self.items.1.clear();
    }
}

/// How far round a sole the ground is looked for, in blocks: half a foot's
/// length, so a foot half over the edge of a slab still stands on it.
const SOLE: f64 = 2.0 / 16.0;

/// The body's clocks, and the moment they were last stepped to.
#[derive(Debug, Default)]
pub struct OwnBody {
    animator: Animator,
    rig: Rig,
    /// The pose to draw, or nothing: before the server has said who this
    /// player is, and while they lie dead.
    pose: Option<Pose>,
    last_feet: Option<DVec3>,
    feet: DVec3,
    eye: DVec3,
    look_yaw: f32,
    pitch: f32,
    /// Where the soles were drawn last frame, right then left, in the world:
    /// where the ground under each foot is looked for this one.
    soles: Option<[DVec3; 2]>,
    /// How far down the look is, eased, 0..1: what bows the shadow's chest
    /// and sets the legs forward.
    down: f32,
}

/// The setting, or what `PRIMITIVE_FIRST_PERSON_BODY` (`0` or `1`) says
/// over it -- a phone cannot be driven through a menu, and a measurement
/// with the body and without it has to differ in this one thing.
pub fn wanted(setting: bool) -> bool {
    static FORCED: OnceLock<Option<bool>> = OnceLock::new();
    FORCED
        .get_or_init(|| match std::env::var("PRIMITIVE_FIRST_PERSON_BODY").as_deref() {
            Ok("0") => Some(false),
            Ok("1") => Some(true),
            _ => None,
        })
        .unwrap_or(setting)
}

/// **Which way the body faces when that is not the look's to say**, as the
/// others are shown it: astride, the horse's way, at once -- a body easing
/// round behind a turning horse is legs through its flanks; in bed, along
/// the bed with the head on the pillow (the snapshot's yaw is the head's
/// way, `RemotePlayer::follow`), however the sleeper looks about.
fn fixed_facing(own: &PlayerState, horse_yaw: Option<f32>) -> Option<f32> {
    match own.posture {
        Posture::Mounted => Some(horse_yaw.unwrap_or(own.yaw)),
        Posture::Lying => Some(own.yaw + PI),
        _ => None,
    }
}

impl OwnBody {
    pub fn new() -> Self {
        Self::default()
    }

    /// One frame of the body's clocks. Stepped whether it is drawn or not,
    /// so switching it on mid-walk shows a walk and not a figure starting
    /// from rest.
    pub fn step(&mut self, dt: f32, moment: &Moment) {
        let dt = dt.max(0.0);
        let Some(own) = moment.own.filter(|own| own.posture != Posture::Fallen) else {
            // Dead or not yet anybody: nothing drawn, and the clocks start
            // over, so the body that gets up is not easing out of a death.
            *self = OwnBody::default();
            return;
        };
        // How fast the feet are going, out of where they were: the
        // physics zeroes a rider's own velocity and a deck carries a
        // standing one, and the stride is what the ground covered says.
        let moved = self.last_feet.map_or(DVec3::ZERO, |last| moment.feet - last);
        let velocity = if dt > 0.0 && moved.length() < NOT_A_WALK * f64::from(dt) {
            (moved / f64::from(dt)).as_vec3()
        } else {
            Vec3::ZERO
        };
        self.last_feet = Some(moment.feet);
        let facing = fixed_facing(own, moment.horse_yaw);
        let arms = primitive_shared::protocol::Arms::from_wire(own.arms);
        let look_yaw = match own.posture {
            // A seat faces its own way (`players::snapshot`'s
            // `seat_facing`), and the body sits facing it whatever the eye
            // turns to.
            Posture::Sitting => own.yaw,
            _ => facing.unwrap_or(moment.look_yaw),
        };
        let drive = Drive {
            look_yaw,
            pitch: moment.pitch,
            velocity: Vec2::new(velocity.x, velocity.z),
            rise: velocity.y,
            on_ground: moment.on_ground,
            posture: own.posture,
            outfit: own.outfit,
            working: own.gesture.digging,
            guard: arms.guard,
            shield: arms.shield(),
            draw: arms.draw,
            limp: f32::from(own.limp) / 255.0,
            limp_left: own.limp_left,
            // The one crouch the game has, by the rule another player's is
            // drawn by (`RemotePlayer::follow`): down at work at the feet.
            crouch: own.gesture.digging && moment.pitch < -0.95,
            skin: own.skin,
            ground: self.ground_under_soles(moment, own.posture),
            free_look: moment.free_look.is_some() && facing.is_none(),
            steer: moment.free_look,
        };
        self.animator.step(dt, &drive);
        self.rig = self.animator.shown(dt);
        let down = ((-moment.pitch - 0.5) / 0.9).clamp(0.0, 1.0);
        self.down = down * down * (3.0 - 2.0 * down);
        if own.posture == Posture::Standing {
            // **The legs a little forward from the hips** under a look down
            // (`STANCE`); the chest bows for the sun when it is drawn
            // (`build_shadow_into`) and stands upright for the eye.
            for hip in &mut self.rig.hip {
                hip[0] += STANCE * self.down;
            }
        }
        let mut pose = Pose {
            outfit: own.outfit,
            posture: own.posture,
            skin: own.skin,
            limp: drive.limp,
            limp_left: own.limp_left,
            ..self.animator.pose()
        };
        if let Some(yaw) = facing {
            pose.yaw = yaw;
        }
        self.pose = Some(pose);
        self.feet = moment.feet;
        self.eye = moment.eye;
        self.look_yaw = moment.look_yaw;
        self.pitch = moment.pitch;
        self.soles = self.pose.as_ref().map(|pose| {
            let eye = moment.eye.as_vec3();
            let at = crate::logic::player_model::first_person_feet(
                pose,
                &self.rig,
                Vec3::ZERO,
                eye - moment.feet.as_vec3(),
                moment.look_yaw,
                moment.pitch,
            );
            crate::logic::player_model::soles(pose, &self.rig, at).map(|sole| moment.feet + sole.as_dvec3())
        });
    }

    /// **The ground under each foot**, in model units over the floor the
    /// collider stands on, for `Pose::ground`: looked for round where each
    /// sole was drawn last frame, from a half block over the collider's floor
    /// to a half block under it. Nothing there -- the foot is over a ledge,
    /// or nobody handed over a world -- is nought, the collider's own floor:
    /// a body on the edge of a drop stands on the edge.
    fn ground_under_soles(&self, moment: &Moment, posture: Posture) -> [f32; 2] {
        let (Some(ground), Some(soles)) = (moment.ground, self.soles) else {
            return [0.0; 2];
        };
        if !moment.on_ground || posture != Posture::Standing {
            return [0.0; 2];
        }
        let reach = f64::from(crate::logic::player_pose::GROUND_REACH) / 16.0;
        soles.map(|sole| {
            let low = DVec3::new(sole.x - SOLE, moment.feet.y - reach, sole.z - SOLE);
            let high = DVec3::new(sole.x + SOLE, moment.feet.y + reach, sole.z + SOLE);
            ground(low, high).map_or(0.0, |top| ((top - moment.feet.y) * 16.0) as f32)
        })
    }

    /// The deck under the feet turned by `turn` this frame: the body turns
    /// with it (`player_pose::Animator::carried_round`).
    pub fn carried_round(&mut self, turn: f32) {
        self.animator.carried_round(turn);
    }

    /// The pose last stepped to, if there is a body to draw: what the tests
    /// and the scenarios ask; the frame only draws it.
    #[cfg(test)]
    pub fn pose(&self) -> Option<&Pose> {
        self.pose.as_ref()
    }

    /// The rig the eye's figure is drawn in: the chest upright on the hips,
    /// neither bowed nor leaned back (see above `STANCE`).
    ///
    /// **Not even the lean the animator gives it.** A bow forward carried
    /// the chest out ahead of the boots in a crouch at a dig, a trough of
    /// tunic floating in the view; a lean back -- a blow's recoil, a swing's
    /// follow-through -- swung its top behind the collider and into the
    /// block there. The eye's view jolts with a blow on its own
    /// (`logic::arms`), so nothing the eye needs is lost with it.
    fn seen_by_the_eye(&self) -> Rig {
        Rig { lean: 0.0, ..self.rig }
    }

    /// The body, appended to the actor mesh, measured from `origin` and lit
    /// where it stands -- `build_actor_mesh_into`'s terms for everybody else.
    pub fn build_into(&self, origin: Vec3, light: &LightMap, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let Some(pose) = self.pose.as_ref() else {
            return;
        };
        let first = vertices.len();
        let origin = origin.as_dvec3();
        let rig = self.seen_by_the_eye();
        crate::logic::player_model::append_first_person(
            pose,
            &rig,
            (self.feet - origin).as_vec3(),
            (self.eye - origin).as_vec3(),
            self.look_yaw,
            self.pitch,
            vertices,
            indices,
        );
        let (sky, block) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in &mut vertices[first..] {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
    }

    /// **The arms, and what the right hand holds in its fist**
    /// (`player_model::append_first_person_arms`, `append_held_on`), into
    /// meshes of their own: the frame draws them in the hand's slice of the
    /// depth range (`renderer::HAND_DEPTH_SLICE`), so a wall the player
    /// stands against cuts neither the arm nor the tool in it.
    ///
    /// **Where the fists are** is the body's, not the view model's: a little
    /// ahead of the chest and low, either side (`FIST_AHEAD`, `FIST_DOWN`,
    /// `FIST_OUT`), lower and nearer the body the further down the look --
    /// so a look down finds the hands in front of the belt and not in the
    /// chest -- and carried from there by what the hand is doing
    /// (`Hand::body_motion`): the blow's arc and the stride's bob, the
    /// shield up. A bow is held out along the look in the left fist and drawn
    /// back by the right to beside the cheek (`BOW_AHEAD`, `STRING_BACK`),
    /// as somebody else's is (`player_model::drawn_bow_frame`).
    ///
    /// `to_world` is the camera's view space to the world less `origin`
    /// (`Camera::view_to_world_about`); `held` what the selected slot holds.
    #[allow(clippy::too_many_arguments)]
    pub fn build_hands_into(
        &self,
        origin: Vec3,
        light: &LightMap,
        to_world: glam::Mat4,
        motion: crate::logic::hand::BodyMotion,
        held: Option<primitive_shared::types::BlockId>,
        layers: &crate::engine::texture::FaceLayers,
        models: Option<&crate::engine::texture::TextureManager>,
        out: &mut FirstPersonHands,
    ) {
        let Some(pose) = self.pose.as_ref() else {
            return;
        };
        let eye = to_world.transform_point3(Vec3::ZERO);
        let (right_of_view, up_of_view) = (to_world.transform_vector3(Vec3::X), to_world.transform_vector3(Vec3::Y));
        let look = -to_world.transform_vector3(Vec3::Z);
        let ahead = Vec3::new(self.look_yaw.cos(), 0.0, self.look_yaw.sin());
        let right = ahead.cross(Vec3::Y);
        let down = (-self.pitch / std::f32::consts::FRAC_PI_2).clamp(0.0, 1.0);
        let origin_d = origin.as_dvec3();
        let rig = self.seen_by_the_eye();
        let (feet, body_eye) = ((self.feet - origin_d).as_vec3(), (self.eye - origin_d).as_vec3());
        let shoulders = crate::logic::player_model::first_person_shoulders(pose, &rig, feet, body_eye, self.look_yaw, self.pitch);
        let reach = FIST_AHEAD.0 + (FIST_AHEAD.1 - FIST_AHEAD.0) * down;
        let rise = FIST_RISE.0 + (FIST_RISE.1 - FIST_RISE.0) * down;
        let rest = |side: usize, sign: f32| shoulders[side] + ahead * reach - right * (FIST_IN * sign) + Vec3::Y * rise;
        let mut fists = [Some(rest(0, 1.0) + to_world.transform_vector3(motion.swing)), (!motion.shield).then(|| rest(1, -1.0))];
        let mut pose = Pose { outfit: primitive_shared::protocol::Outfit { holding: held.unwrap_or(primitive_shared::types::BLOCK_AIR), ..pose.outfit }, ..*pose };
        pose.draw = 0.0;
        pose.nocked = false;
        // A drawn bow is held out by the left fist at the height of the
        // crosshair, left of it (`BOW_AHEAD`, `BOW_LEFT`); the right arm is
        // off the frame by the cheek and not drawn.
        let drawn = motion.bow.filter(|bow| bow.raised > 0.5);
        if drawn.is_some() {
            fists = [None, Some(eye + look * BOW_AHEAD - right_of_view * BOW_LEFT - up_of_view * BOW_LOW)];
        } else if held.is_some_and(primitive_shared::arms::is_bow) {
            // Carried, in the left fist, as the axe is in the right.
            fists = [Some(rest(0, 1.0)), Some(rest(1, -1.0) + to_world.transform_vector3(motion.swing))];
        }
        if held.is_some_and(|block| !crate::logic::hand::body_can_hold(block)) {
            fists[0] = None;
        }
        let Some(figure) =
            crate::logic::player_model::first_person_arm_figure(&pose, &rig, feet, body_eye, self.look_yaw, self.pitch, fists)
        else {
            return;
        };
        let first = out.arms.0.len();
        // **What of the arms is drawn.** Not the drawing arm of a drawn bow:
        // its fist is at the cheek, and the forearm to it from under the eye
        // was a slab over the stave and the arrow. And not the upper arms
        // under a look nearly straight down: the shoulders are under the eye,
        // and the upper arms were two boxes filling the edges of the frame
        // over the forearms, the hands, the chest and the feet the look was
        // for (`STEEP`).
        let uppers = down < STEEP;
        let right_arm = drawn.is_none();
        let shown = [uppers && right_arm, right_arm, uppers, true];
        crate::logic::player_model::append_figure_arms(&figure, &pose, shown, &mut out.arms.0, &mut out.arms.1);
        let (sky, block) = crate::logic::entities::sampled_light(self.feet + DVec3::Y * CHEST, light);
        let word = crate::engine::mesh::pack_light(sky, block, 3, 0);
        for vertex in &mut out.arms.0[first..] {
            vertex.light = word | (vertex.light & crate::net::remote_players::SKIN_BITS);
        }
        match (drawn, held, models) {
            (Some(bow), Some(block), Some(textures)) => {
                // The bow at the left fist where the arm got to, upright with
                // the view and leaned a little, the shot along the look.
                // The arrow rests on the knuckles, not through them: the bow
                // a fist's half height above the fist's middle, its handle
                // still in the hand.
                let grip = crate::logic::player_model::fist_of(&figure, crate::logic::player_pose::Side::Left) + up_of_view * ARROW_REST;
                let up = glam::Quat::from_axis_angle(look, BOW_CANT) * up_of_view;
                crate::logic::player_model::append_bow_at_the_eye(
                    block,
                    bow.arrow,
                    grip,
                    look,
                    up,
                    BOW_HEIGHT,
                    bow.draw,
                    origin,
                    layers,
                    light,
                    textures,
                    &mut out.items.0,
                    &mut out.items.1,
                );
            }
            _ if held.is_some_and(crate::logic::hand::body_can_hold) => {
                crate::logic::player_model::append_held_on(
                    &pose,
                    &figure,
                    crate::logic::player_model::HeldFor::OWN_EYE,
                    origin,
                    layers,
                    light,
                    models,
                    &mut out.held.0,
                    &mut out.held.1,
                    &mut out.items.0,
                    &mut out.items.1,
                );
            }
            _ => {}
        }
    }

    /// **The body the sun sees**: the whole figure, head and arms and pack,
    /// for the shadow map alone. The eye is in the head, so the head is never
    /// drawn to it; the shadow on the ground has one, as a person's does
    /// ("добавь тень от игрока").
    ///
    /// **Standing where `build_into` stands the legs**, not on the physics'
    /// feet: the legs the eye sees are set a little ahead of it
    /// (`player_model::first_person_back`), and a shadow cast from the
    /// physics' feet left each boot a sixth of a block off its own shadow.
    /// The head's shadow moves by as much, which on the ground nobody can
    /// tell from a lean.
    pub fn build_shadow_into(&self, origin: Vec3, vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
        let Some(pose) = self.pose.as_ref() else {
            return;
        };
        let origin = origin.as_dvec3();
        let placed = crate::logic::player_model::first_person_feet(
            pose,
            &self.rig,
            (self.feet - origin).as_vec3(),
            (self.eye - origin).as_vec3(),
            self.look_yaw,
            self.pitch,
        );
        let bow = if pose.posture == Posture::Standing { BOW * self.down } else { 0.0 };
        let rig = Rig { lean: self.rig.lean + bow, ..self.rig };
        // ...bowed into the look down, as a person's chest is (`BOW`).
        crate::logic::player_model::append_rigged(pose, &rig, placed, [1.0; 3], vertices, indices);
    }
}

#[cfg(test)]
#[path = "own_body_tests.rs"]
mod tests;
