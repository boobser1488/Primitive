//! The animals, for a rule: find them, ask about them, move, hurt, tame
//! and frighten them. From `g.animals()`, an event's `e.animal`, or
//! `Target::Animal`.
//!
//! **An [`Animal`] is a name for one animal, not the animal.** It holds the
//! id and the species and nothing that changes; every question takes the
//! animals' lock for itself and lets go before it answers, exactly as
//! [`super::Player`] does with a player's state. So a rule can keep one for
//! the length of the rule, ask it anything in any order, and call any other
//! `g.…` in between -- and an animal that died meanwhile is simply one whose
//! answers are `None` and whose verbs do nothing.
//!
//! The rejected shape was a reference into `logic::animals::Animals` handed
//! to the rule. It is the guard the module note of `game` warns about: a
//! rule holding the animals while it spawned a sheep would lock them twice
//! on one thread and hang the server.

use std::sync::Arc;

use primitive_shared::animals::Species;
use primitive_shared::protocol::EntityId;

use super::{rules, Pos};
use crate::Context;

/// All the animals. From `g.animals()`.
pub struct Animals<'a> {
    pub(super) ctx: &'a Arc<Context>,
}

impl Animals<'_> {
    /// Все живые животные. / Every animal alive: `for a in g.animals().all() { ... }`.
    pub fn all(&self) -> Vec<Animal> {
        let ids = self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).ids();
        ids.into_iter().filter_map(|id| Animal::find(self.ctx, id)).collect()
    }

    /// Животные ближе `radius` блоков. / The animals within `radius` blocks of a point.
    pub fn near(&self, at: impl Into<Pos>, radius: f32) -> Vec<Animal> {
        if !radius.is_finite() || radius < 0.0 {
            return Vec::new();
        }
        let ids = self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).within(at.into().narrow(), radius);
        ids.into_iter().filter_map(|id| Animal::find(self.ctx, id)).collect()
    }

    /// Поставить животное. / Puts one into the world: `g.animals().spawn("sheep", pos)`.
    ///
    /// The same as `g.spawn`, answering with the animal rather than a yes.
    pub fn spawn(&self, species: &str, at: impl Into<Pos>) -> Option<Animal> {
        let kind = species_named(species)?;
        let at = at.into().narrow();
        // Spawned and the lock let go before anybody is told: see `G::spawn`.
        let id = self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).spawn_at(kind, at)?;
        crate::entity_appeared(self.ctx, id, at, true);
        Some(Animal::known(self.ctx, id, kind))
    }

    /// Животное по номеру. / One animal by its id, if it is alive.
    pub fn get(&self, id: EntityId) -> Option<Animal> {
        Animal::find(self.ctx, id)
    }

    /// Сколько животных. / How many there are.
    pub fn count(&self) -> usize {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

/// The species a name stands for, said on the console if none does.
pub(super) fn species_named(name: &str) -> Option<Species> {
    let found = Species::ALL.iter().copied().find(|s| s.name().eq_ignore_ascii_case(name.trim()));
    if found.is_none() {
        rules::complain_once(
            &format!("species {name}"),
            &format!("there is no animal called \"{name}\" -- the names are in primitive_shared/src/creatures/animals.rs, Species::name"),
        );
    }
    found
}

/// One animal. See the module note for what it holds.
#[derive(Clone)]
pub struct Animal {
    ctx: Arc<Context>,
    id: EntityId,
    species: Species,
}

impl std::fmt::Debug for Animal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Animal({} #{})", self.species.name(), self.id)
    }
}

impl Animal {
    /// The animal with this id, if it is alive.
    pub(crate) fn find(ctx: &Arc<Context>, id: EntityId) -> Option<Animal> {
        let index = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).species_index(id)?;
        let species = *Species::ALL.get(index as usize)?;
        Some(Animal { ctx: Arc::clone(ctx), id, species })
    }

    /// An animal whose species is already known -- one a blow has just
    /// killed is no longer anywhere to look it up.
    pub(crate) fn known(ctx: &Arc<Context>, id: EntityId, species: Species) -> Animal {
        Animal { ctx: Arc::clone(ctx), id, species }
    }

    fn animals(&self) -> std::sync::MutexGuard<'_, crate::logic::animals::Animals> {
        self.ctx.animals.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Номер животного. / Its id, the same one the client draws it by.
    pub fn id(&self) -> EntityId {
        self.id
    }

    /// Вид: `"sheep"`, `"deer"`. / What it is -- `Species::name`.
    pub fn kind(&self) -> &'static str {
        self.species.name()
    }

    /// Этого ли вида. / Whether it is one of these: `animal.is("wolf")`.
    pub fn is(&self, species: &str) -> bool {
        self.species.name().eq_ignore_ascii_case(species.trim())
    }

    /// Живо ли ещё. / Whether it is still alive.
    pub fn is_alive(&self) -> bool {
        self.health().is_some()
    }

    /// Здоровье; `None` — уже мертво. / How much health is left; `None` once it is dead.
    pub fn health(&self) -> Option<f32> {
        self.animals().health(self.id)
    }

    /// Где стоит; `None` — уже мертво. / Where its feet are; `None` once it is dead.
    pub fn pos(&self) -> Option<Pos> {
        self.animals().position(self.id).map(Pos::from)
    }

    /// Ранить. / Hurts it, as a blow nobody swung: `animal.hurt(3.0)`.
    ///
    /// **Through `Animals::hurt`**, the mods' `entity_damage`: a blow that
    /// kills starts the body falling, and the tick loop lays the carcass
    /// where it lands -- and `animal_died` is heard there, as for a spear.
    /// The rules' `animal_hurt` is heard here, after the lock is let go.
    pub fn hurt(&self, amount: f32) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        let (was_alive, killed) = {
            let mut animals = self.animals();
            let alive = animals.health(self.id).is_some();
            (alive, alive && animals.hurt(self.id, amount).is_some())
        };
        if was_alive {
            rules::animal_hurt(&self.ctx, None, self.id, self.species, amount, killed);
        }
    }

    /// Вылечить (не выше нормы вида). / Gives health back, never past what the species has.
    pub fn heal(&self, amount: f32) {
        if amount.is_finite() && amount > 0.0 {
            self.animals().heal(self.id, amount);
        }
    }

    /// Убить. / Kills it: the carcass falls where it stands, as for a spear.
    pub fn kill(&self) {
        self.hurt(f32::MAX);
    }

    /// Ручное ли. / Whether a person has tamed it.
    pub fn is_tame(&self) -> bool {
        self.animals().keeping(self.id).is_some_and(|keep| keep.tame)
    }

    /// Приручить: доверяет, дом — где стоит. / Tames it: it trusts people,
    /// and where it stands is home.
    ///
    /// **The keeping a player earns by feeding, given whole** -- trust full
    /// and a home -- through `put_keeping`, the call the scenarios use to
    /// set up a kept animal. What it is not is fed: a tamed animal still
    /// gets hungry and has to be looked after (`husbandry`), because a rule
    /// that made it tame should not also make it immortal.
    pub fn tame(&self) -> bool {
        let mut animals = self.animals();
        let Some(at) = animals.position(self.id) else { return false };
        let gear = animals.gear(self.id);
        let keep = animals.keeping(self.id).unwrap_or_else(primitive_shared::husbandry::Keeping::wild);
        let keep = primitive_shared::husbandry::Keeping { trust: 1.0, tame: true, home: Some(at), ..keep };
        animals.put_keeping(self.id, keep, gear);
        true
    }

    /// Перенести. / Moves it, standing still, to a point: `animal.teleport((10, 70, 3))`.
    pub fn teleport(&self, to: impl Into<Pos>) -> bool {
        let to = to.into();
        if !(to.x.is_finite() && to.y.is_finite() && to.z.is_finite()) {
            return false;
        }
        self.animals().teleport(self.id, (to.x, to.y, to.z))
    }

    /// Убежать от точки. / Makes it bolt away from a point, as from a
    /// wolf. Prey only: a boar or a wolf stands its ground. Answers whether it ran.
    pub fn flee_from(&self, from: impl Into<Pos>) -> bool {
        // Refused like `teleport`'s: a NaN point passes `scare`'s "not on top
        // of it" check (NaN is not 0), its heading becomes NaN, and the
        // animal runs off along it -- a position nobody can draw or save.
        let from = from.into();
        if !(from.x.is_finite() && from.y.is_finite() && from.z.is_finite()) {
            return false;
        }
        self.animals().scare(self.id, from.narrow())
    }
}
