//! A player's pack, what they wear and their body: `player.inventory()`,
//! `player.equipment()`, `player.body()`.
//!
//! **The pack and the clothes are copies, taken when asked.** A rule reads
//! them and changes the pack with `player.give` / `player.take`, which go
//! through the paths that tell the client and weigh the load. A live view
//! that held the player's lock while the rule read it is the guard the
//! module note of `game` warns about, and one that let a rule write into
//! slots directly would be a pack the client is never told about.
//!
//! **The body is set through the vitals and then told**, the same two steps
//! the game takes after a meal or a drink: the number is clamped where the
//! game clamps it (`Vitals::set_*`), and the client is sent the gauge, so
//! the bar on the screen moves with it.

use std::sync::Arc;

use primitive_shared::equipment::Slot;
use primitive_shared::inventory::HOTBAR_SLOTS;
use primitive_shared::types::BLOCK_AIR;

use super::{Block, What};
use crate::net::players::PlayerHandle;

// ------------------------------------------------------------ the pack

/// The pack, as it was when asked. From `player.inventory()`.
#[derive(Debug, Clone)]
pub struct Inventory {
    slots: Vec<Option<(Block, u32)>>,
    selected: usize,
}

impl Inventory {
    pub(super) fn of(handle: &PlayerHandle) -> Inventory {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Inventory {
            slots: state.inventory.slots().iter().map(|s| s.map(|s| (Block(s.block), s.count))).collect(),
            selected: state.selected_slot,
        }
    }

    /// Все ячейки по порядку: первые 10 — хотбар. / Every slot in order,
    /// the hotbar's ten first: `Some((block, count))` or `None` for empty.
    pub fn slots(&self) -> &[Option<(Block, u32)>] {
        &self.slots
    }

    /// Только хотбар. / The hotbar's slots alone.
    pub fn hotbar(&self) -> &[Option<(Block, u32)>] {
        &self.slots[..HOTBAR_SLOTS.min(self.slots.len())]
    }

    /// Сколько всего такого. / How many of something, over every slot.
    pub fn count(&self, item: impl What) -> u32 {
        let Some(id) = item.resolve() else { return 0 };
        let kind = primitive_shared::types::block_kind(id);
        self.slots
            .iter()
            .flatten()
            .filter(|(b, _)| primitive_shared::types::block_kind(b.0) == kind)
            .map(|(_, n)| n)
            .sum()
    }

    /// Первая пустая ячейка; `None` — рюкзак полон. / The first empty slot; `None` when the pack is full.
    pub fn first_empty(&self) -> Option<usize> {
        self.slots.iter().position(Option::is_none)
    }

    /// Номер выбранной ячейки хотбара. / Which hotbar slot is selected.
    pub fn selected(&self) -> usize {
        self.selected
    }
}

// ------------------------------------------------------------ the clothes

/// What a player has on, as it was when asked. From `player.equipment()`.
#[derive(Debug, Clone)]
pub struct Equipment {
    worn: Vec<Block>,
    /// The clothing under the outer layer, by `SLOT_NAMES` (air past the
    /// four places that have one): a rule asking `wears("wool_tunic")` of
    /// somebody with a tunic under a cuirass has to hear yes.
    under: Vec<Block>,
}

/// The slot names a rule asks by, in `equipment::Slot` order.
const SLOT_NAMES: [(&str, Slot); 7] = [
    ("head", Slot::Head),
    ("chest", Slot::Chest),
    ("legs", Slot::Legs),
    ("feet", Slot::Feet),
    ("back", Slot::Back),
    ("hands", Slot::Hands),
    ("shoulders", Slot::Shoulders),
];

impl Equipment {
    pub(super) fn of(handle: &PlayerHandle) -> Equipment {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        Equipment {
            worn: SLOT_NAMES
                .iter()
                .map(|&(_, slot)| Block(state.equipment.in_slot(slot).map_or(BLOCK_AIR, |s| s.block)))
                .collect(),
            under: SLOT_NAMES
                .iter()
                .map(|&(_, slot)| Block(state.equipment.under_in(slot).map_or(BLOCK_AIR, |s| s.block)))
                .collect(),
        }
    }

    /// Что надето на место сверху: `"head"`, `"chest"`, `"legs"`, `"feet"`,
    /// `"back"`, `"hands"`, `"shoulders"`; воздух — ничего. / What is worn in
    /// a slot, the outer layer; air for nothing.
    pub fn worn(&self, slot: &str) -> Block {
        let wanted = slot.trim().to_ascii_lowercase();
        match SLOT_NAMES.iter().position(|(name, _)| *name == wanted) {
            Some(i) => self.worn[i],
            None => {
                super::rules::complain_once(
                    &format!("slot {slot}"),
                    &format!("there is no slot called \"{slot}\" -- the slots are head, chest, legs, feet, back, hands, shoulders"),
                );
                Block::AIR
            }
        }
    }

    /// Надето ли что-то такое. / Whether this is worn anywhere: `eq.wears("wool_tunic")`.
    pub fn wears(&self, item: impl What) -> bool {
        item.resolve().is_some_and(|id| self.worn.iter().chain(&self.under).any(|b| b.is(id)))
    }

    /// Что надето под верхним слоем: рубаха под кирасой. / What is worn
    /// under the outer layer in a slot -- a shirt under a cuirass; air for
    /// nothing, and always for the back, the hands and the shoulders.
    pub fn under(&self, slot: &str) -> Block {
        let wanted = slot.trim().to_ascii_lowercase();
        SLOT_NAMES.iter().position(|(name, _)| *name == wanted).map_or(Block::AIR, |i| self.under[i])
    }

    /// Всё надетое: `[("head", block), ...]`. / Every slot and what is in it.
    pub fn all(&self) -> Vec<(&'static str, Block)> {
        SLOT_NAMES.iter().zip(&self.worn).map(|(&(name, _), &b)| (name, b)).collect()
    }
}

// ------------------------------------------------------------ the body

/// A player's body: hunger, thirst, warmth, tiredness, wet. From
/// `player.body()`.
///
/// **Every meter reads 0 for well**: no hunger, no thirst, rested, dry --
/// so `> 0.8` is bad on every one of them, and a rule never has to remember
/// which way round a bar runs. Temperature is the one in degrees: 37 is well.
///
/// **Stamina is not here, because the server does not keep the tank.** It
/// is spent and refilled on the client, frame by frame, from what the
/// server says the body is worth (`ServerMessage::Body`'s recovery); a
/// server number for it would be a second copy a frame behind. Read it in
/// `my_client.rs`: `view.stamina()`. (The server keeps only a ceiling on
/// it, for the breath a blow and a throw cost -- `fight::Fighter::exert` --
/// which is the fight's and not a rule's to set.)
pub struct Body {
    pub(super) handle: Arc<PlayerHandle>,
}

impl Body {
    fn vitals<R>(&self, read: impl FnOnce(&mut crate::logic::survival::Vitals) -> R) -> R {
        let mut state = self.handle.state.lock().unwrap_or_else(|e| e.into_inner());
        read(&mut state.vitals)
    }

    /// Голод 0..1 (0 — сыт). / Hunger, 0 (fed) to 1 (starving).
    pub fn hunger(&self) -> f32 {
        1.0 - self.vitals(|v| v.nourishment_fraction())
    }

    /// Поставить голод 0..1. / Sets hunger, 0 (fed) to 1 (starving), and tells the client.
    pub fn set_hunger(&self, hunger: f32) {
        if !hunger.is_finite() {
            return;
        }
        let full = primitive_shared::food::MAX_NOURISHMENT;
        self.vitals(|v| v.set_nourishment((1.0 - hunger.clamp(0.0, 1.0)) * full));
        crate::send_nourishment(&self.handle);
    }

    /// Жажда 0..1 (0 — напился). / Thirst, 0 (watered) to 1 (parched).
    pub fn thirst(&self) -> f32 {
        1.0 - self.vitals(|v| v.hydration_fraction())
    }

    /// Поставить жажду 0..1. / Sets thirst, 0 (watered) to 1 (parched), and tells the client.
    pub fn set_thirst(&self, thirst: f32) {
        if !thirst.is_finite() {
            return;
        }
        let full = primitive_shared::body::MAX_HYDRATION;
        self.vitals(|v| v.set_hydration((1.0 - thirst.clamp(0.0, 1.0)) * full));
        crate::send_body(&self.handle);
    }

    /// Температура тела, °C (37 — норма). / Body temperature in degrees; 37 is well.
    pub fn temperature(&self) -> f32 {
        self.vitals(|v| v.temperature())
    }

    /// Поставить температуру тела, °C. / Sets the body's temperature, within
    /// what a body can be (`body::MIN_BODY_C`..`MAX_BODY_C`), and tells the client.
    pub fn set_temperature(&self, degrees: f32) {
        if !degrees.is_finite() {
            return;
        }
        self.vitals(|v| {
            let wet = v.wetness();
            v.set_warmth(degrees, wet);
        });
        crate::send_body(&self.handle);
    }

    /// Усталость 0..1 (0 — бодр). / Tiredness, 0 (rested) to 1 (spent).
    pub fn fatigue(&self) -> f32 {
        self.vitals(|v| v.fatigue())
    }

    /// Поставить усталость 0..1. / Sets tiredness, 0..1, and tells the client.
    pub fn set_fatigue(&self, fatigue: f32) {
        if !fatigue.is_finite() {
            return;
        }
        self.vitals(|v| v.set_fatigue(fatigue));
        crate::send_body(&self.handle);
    }

    /// Насколько промок 0..1 (0 — сухой). / How wet, 0 (dry) to 1 (soaked).
    pub fn wetness(&self) -> f32 {
        self.vitals(|v| v.wetness())
    }

    /// Поставить промокание 0..1. / Sets how wet, 0..1, and tells the client.
    pub fn set_wetness(&self, wetness: f32) {
        if !wetness.is_finite() {
            return;
        }
        self.vitals(|v| {
            let warm = v.temperature();
            v.set_warmth(warm, wetness);
        });
        crate::send_body(&self.handle);
    }
}
