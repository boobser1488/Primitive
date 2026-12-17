//! `Animals`, the herd as a whole: making them, stepping them, striking
//! them, and forgetting the ones nobody can see.
//!
//! This is the half of `impl Animals` the tick loop drives -- `step`,
//! `strike`, `survey`, `populate` -- and the bookkeeping it reports back
//! (births, deaths, the fallen, the staked). What one animal *decides*
//! is in `mind`, and how its body moves is in `motion`; this is where
//! all of them are handled at once, which is where the costs are.

use super::*;
use primitive_shared::wrap::Row;

/// Give both the distance check and the following steering decision the
/// same nearby copy; wrapping only the distance aims a chase the long way.
pub(super) fn beside(wrap: primitive_shared::wrap::Wrap, at: (f32, f32, f32), x: f32) -> (f32, f32, f32) {
    (wrap.near(at.0.into(), Row::of(at.2), x.into()) as f32, at.1, at.2)
}

impl Animals {
    pub fn new() -> Self {
        Self {
            wrap: primitive_shared::wrap::Wrap::PLANE,
            animals: Vec::new(),
            next_ordinal: 0,
            next_spawn: SPAWN_INTERVAL,
            births_held: false,
            spawned: 0,
            killed: 0,
            despawned: 0,
            rng: Rng::from_clock(),
            births: Vec::new(),
            deaths: Vec::new(),
            fallen: Vec::new(),
            staked: Vec::new(),
            falling: Vec::new(),
            calendar: None,
            days_pending: 0.0,
            season: primitive_shared::season::Season::Spring,
            fire_bearers: Vec::new(),
            signs: Vec::new(),
            guards: Vec::new(),
            tracks: Vec::new(),
            wind: (0.0, 0.0),
            parked: Vec::new(),
            dung: Vec::new(),
            hay_eaten: Vec::new(),
            manger_clock: 0,
            raided: None,
            found_sleeper: None,
            sleeper_dice: None,
            spilled: Vec::new(),
            thefts: Vec::new(),
            raining: false,
            meat_lying: Vec::new(),
            running_water: Vec::new(),
            edits: Vec::new(),
            holds: Vec::new(),
            meat_taken: Vec::new(),
            #[cfg(test)]
            rays_cast: 0,
            #[cfg(test)]
            full_neighbour_scans: 0,
        }
    }

    /// Who a python has hold of, and where: the tick loop keeps each of them
    /// there (`GRIP_HOLD`). Drained every tick.
    pub fn take_holds(&mut self) -> Vec<snakes::Held> {
        std::mem::take(&mut self.holds)
    }

    /// `who` pulled against a python's hold and was put back: it counts
    /// toward the python letting go (`snakes::STRUGGLE`).
    pub fn struggle(&mut self, who: PlayerId) {
        for animal in &mut self.animals {
            if animal.grip.is_some_and(|grip| grip.who == who) {
                snakes::struggled(animal);
            }
        }
    }

    /// Every python holding `who` lets go of them: they died in its coils,
    /// or were put somewhere else (`hold_the_held`). Without this a python
    /// held the dead, and the respawned player was pulled back into it.
    pub fn let_go_of(&mut self, who: PlayerId) {
        for animal in &mut self.animals {
            if animal.grip.is_some_and(|grip| grip.who == who) {
                snakes::release(animal);
            }
        }
    }

    /// Tells the animals who is carrying a lit torch.
    ///
    /// **A setter rather than a lookup**, for the reason `step` takes a
    /// list of positions instead of the registry: this file must not be
    /// able to open a player's inventory. The tick loop, which already
    /// holds every player's state to build `where_everyone_is`, calls
    /// this with the ids whose held slot is `BLOCK_TORCH_LIT` (see
    /// `types::is_lit_torch`) just before `step`; a placed fire needs no
    /// telling, because it is in the world and `lit_fire_near` finds it
    /// there. Until the loop calls this, held torches are simply not
    /// known about and only placed fires keep the wolves off.
    ///
    /// The list is replaced rather than merged, so a torch that goes
    /// out or is put away stops counting the tick it does.
    pub fn carrying_fire(&mut self, bearers: Vec<PlayerId>) {
        self.fire_bearers = bearers;
    }

    /// Tells the animals what each player is doing that an ear or an eye
    /// would notice: which way they face, whether they are working, in the
    /// air, sitting or lying, hurt. Replaced, not merged, every tick. See
    /// `PlayerSign`.
    pub fn player_signs(&mut self, signs: Vec<PlayerSign>) {
        self.signs = signs;
    }

    /// Tells the animals the wind, as `raft::Wind::vector` gives it: (x, z)
    /// toward where it blows, as long as it is strong.
    ///
    /// **The rafts' wind and the wildfire's, not a third one**: a hunter who
    /// has watched the smoke lean knows which way to come at a deer from.
    pub fn feel_wind(&mut self, wind: (f32, f32)) {
        self.wind = if wind.0.is_finite() && wind.1.is_finite() { wind } else { (0.0, 0.0) };
    }

    /// Tells the animals the world's day count (`Clock::world_days`), which is
    /// what the young grow by and the season births come in.
    ///
    /// **Days rather than the tick's seconds**, because the day length is a
    /// server setting and "a fawn is grown in four days" has to be four days
    /// on a server with twenty-minute days and on one with an hour. Only
    /// forward time counts: a clock set back (`/time`) grows nobody younger.
    /// A night slept through is days that went by, and the young grow over it.
    pub fn calendar(&mut self, world_days: f32) {
        if !world_days.is_finite() {
            return;
        }
        if let Some(last) = self.calendar {
            self.days_pending += (world_days - last).max(0.0);
        }
        self.calendar = Some(world_days);
        self.season = primitive_shared::season::Season::at(world_days);
    }

    pub fn seeded(seed: u64) -> Self {
        Self {
            rng: Rng::seeded(seed),
            ..Self::new()
        }
    }

    pub fn len(&self) -> usize {
        self.animals.len()
    }

    pub fn is_empty(&self) -> bool {
        self.animals.is_empty()
    }

    /// Spawned, killed, forgotten -- for `/stats`.
    pub fn stats(&self) -> (u64, u64, u64) {
        (self.spawned, self.killed, self.despawned)
    }

    /// Everything that appeared since this was last asked, and where.
    ///
    /// Drained rather than read, so a tick with nobody listening costs
    /// one `mem::take` of an empty vector.
    pub fn take_births(&mut self) -> Vec<(EntityId, (f32, f32, f32))> {
        std::mem::take(&mut self.births)
    }

    /// ...and everything that went, killed or forgotten alike. A mod
    /// that wants to tell the two apart watches what lands on the
    /// ground.
    pub fn take_deaths(&mut self) -> Vec<EntityId> {
        std::mem::take(&mut self.deaths)
    }

    /// What died this step of something nobody swung -- and so what the
    /// tick loop has to lay a carcass for, exactly as a spear's kill gets
    /// one (`lay_carcass`). Drained like the other two lists, and for the
    /// same reason: laying a body takes the item lock and broadcasts, and
    /// this structure's lock is held while the step runs.
    pub fn take_fallen(&mut self) -> Vec<Death> {
        std::mem::take(&mut self.fallen)
    }

    /// Where bodies were driven onto sharpened stakes since this was last
    /// asked. See the field.
    pub fn take_staked(&mut self) -> Vec<(f64, f64, f64)> {
        std::mem::take(&mut self.staked)
    }

    // ---- what a mod may ask about one animal ----
    //
    // Four accessors and two verbs, added for `logic::api_impl`. They
    // are here rather than as a `pub` field because the whole reason the
    // mod API exists is that a mod should not be holding this
    // structure's internals -- it asks by id and is told, and the day
    // the storage changes shape nothing outside has to move.

    /// Where one is, if it is still alive.
    pub fn position(&self, id: EntityId) -> Option<(f32, f32, f32)> {
        self.animals.iter().find(|a| a.id == id).map(|a| a.at())
    }

    /// How much of it is left.
    pub fn health(&self, id: EntityId) -> Option<f32> {
        self.animals.iter().find(|a| a.id == id).map(|a| a.health)
    }

    /// What it is, as an index into `Species::ALL` -- which is what
    /// crosses the mod boundary, because an enum discriminant is not a
    /// stable thing to promise across a compiler version.
    pub fn species_index(&self, id: EntityId) -> Option<u32> {
        let animal = self.animals.iter().find(|a| a.id == id)?;
        primitive_shared::animals::Species::ALL
            .iter()
            .position(|&s| s == animal.species)
            .map(|i| i as u32)
    }

    /// Every animal alive, in the order they were spawned.
    pub fn ids(&self) -> Vec<EntityId> {
        self.animals.iter().map(|a| a.id).collect()
    }

    /// Puts health back, never above what the species has.
    ///
    /// **Clamped rather than trusted.** There is no `set_health` beside
    /// it for the same reason: a boar with forty health is not a boar,
    /// it is a number two mods would disagree about and a fight the
    /// player cannot win with the weapon the game gave them for it.
    pub fn heal(&mut self, id: EntityId, amount: f32) -> bool {
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        animal.health = (animal.health + amount).min(animal.species.health());
        true
    }

    /// Puts one somewhere else, standing still -- for the owner's rules
    /// (`game::Animal::teleport`).
    ///
    /// **Its way of moving is stopped with it.** A deer put down mid-bolt
    /// with its old velocity would slide out of the place it was put in the
    /// first tick, and one put down mid-charge would charge at where the
    /// player *used* to be from somewhere it never ran from.
    pub fn teleport(&mut self, id: EntityId, to: (f64, f64, f64)) -> bool {
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        animal.position = to;
        animal.velocity = (0.0, 0.0, 0.0);
        animal.charge_at = None;
        true
    }

    /// Makes one bolt away from `from`, as a wolf's bite does
    /// (`settle_bites`): running, facing away, and remembering the place as
    /// a reason to graze elsewhere. For the owner's rules ("a fire lit
    /// scares the animals near it", `game::Animal::flee_from`).
    ///
    /// **Not for an animal that fights.** A boar is not frightened off by a
    /// rule any more than by a spear while it is still standing (`strike`);
    /// a scare that turned it would be a way to make the one animal that
    /// stands its ground run, and the rule would read as working on
    /// everything when it only ever worked on prey. Answers whether it ran.
    pub fn scare(&mut self, id: EntityId, from: (f32, f32, f32)) -> bool {
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        if animal.fights() {
            return false;
        }
        let from = beside(self.wrap, from, animal.at().0);
        let (ax, az) = (animal.at().0 - from.0, animal.at().2 - from.2);
        if ax != 0.0 || az != 0.0 {
            animal.wants_yaw = az.atan2(ax);
            animal.yaw = animal.wants_yaw;
            animal.turn_rate = 0.0;
        }
        animal.mind = Mind::Flee;
        animal.next_thought = FLEE_SECONDS;
        animal.remember_danger((from.0, from.2));
        // Wary of the place, as a struck animal is (`strike`, and
        // `mind::hold_off` for why): a fright with no one it noticed behind it
        // is otherwise forgotten at the end of the run.
        animal.threat_at = Some((from.0, from.2));
        animal.wary_for = animal.wary_for.max(WARY_SECONDS);
        true
    }

    /// **Everything that hears a sharp noise at `from` and runs from it**: a
    /// whistle (`whistle::LOUDNESS_TO_AN_ANIMAL`), heard by each animal at
    /// its own ears' reach times `loudness` (`Species::hearing`, the same
    /// reach a footstep is judged by) and answered as `scare` answers -- so
    /// a boar or a wolf that fights does not run, and a deer, a hare or a
    /// sheep within earshot does. Answers who ran.
    ///
    /// **Ears, not a radius.** A radius would frighten a sheep chewing at
    /// forty blocks as surely as a hare, and the hare is the one that hears
    /// everything: a whistle is a sound, and each animal has been given its
    /// own ears for sounds.
    ///
    /// Named for the sound and not plain `startle`: that is one animal told
    /// of one fright (`fright`'s `Animals::startle`), and a whistle is a
    /// noise many animals hear, each by its own ears.
    pub fn startle_by_sound(&mut self, from: (f32, f32, f32), loudness: f32) -> Vec<EntityId> {
        let near = self.within(from, primitive_shared::whistle::REACH_OF_A_STARTLE);
        let mut ran = Vec::new();
        for id in near {
            let Some(animal) = self.animals.iter().find(|a| a.id == id) else { continue };
            let from = beside(self.wrap, from, animal.at().0);
            let (dx, dz) = (animal.at().0 - from.0, animal.at().2 - from.2);
            if dx.hypot(dz) > animal.species.hearing() * loudness {
                continue;
            }
            if self.scare(id, from) {
                ran.push(id);
            }
        }
        ran
    }

    /// Whether one is running from something: a test of `scare`, and a
    /// scenario's question of whether a deer noticed a stalker
    /// (`Server::animal_is_fleeing`).
    pub fn is_fleeing(&self, id: EntityId) -> bool {
        self.animals.iter().any(|a| a.id == id && a.mind == Mind::Flee)
    }

    /// Everything within `radius` of a point.
    pub fn within(&self, of: (f32, f32, f32), radius: f32) -> Vec<EntityId> {
        let squared = radius * radius;
        self.animals
            .iter()
            .filter(|a| {
                let of = beside(self.wrap, of, a.at().0);
                let (dx, dy, dz) = (
                    a.at().0 - of.0,
                    a.at().1 - of.1,
                    a.at().2 - of.2,
                );
                dx * dx + dy * dy + dz * dz <= squared
            })
            .map(|a| a.id)
            .collect()
    }

    /// Hurts one without anybody having swung at it.
    ///
    /// `Some(death)` when the blow killed it, and the caller decides
    /// what it leaves -- the same contract `strike` has, and for the
    /// same reason: what a death *does* is the tick loop's business and
    /// not the animal's.
    pub fn hurt(&mut self, id: EntityId, amount: f32) -> Option<Death> {
        let index = self.animals.iter().position(|a| a.id == id)?;
        let animal = &mut self.animals[index];
        animal.health -= amount;
        if animal.health > 0.0 {
            return None;
        }
        Some(self.fell(index))
    }

    /// Takes a killed animal off the living and starts it falling: see
    /// `FALL_SECONDS`. Answers with the death as it stands at the blow -- what
    /// died and where it was hit -- for the caller that wants to know; the body
    /// itself, and where it ends up, arrive through `take_fallen` when the fall
    /// is done, and *that* is what the carcass is laid by.
    ///
    /// **One function for every way to die**, so a spear, a fall, a fire, a
    /// mod's `entity_kill` and a collapsing roof all fall the same way. A
    /// swimmer does not fall -- it has nowhere to fall to, and a fish rolling
    /// over in the water for a second before it is a heap on the surface is a
    /// fish dying twice -- so it goes straight to `fallen`.
    /// What a fox had in its jaws, put on the ground where it was hit: a kill
    /// goes down as the body it was (`lay_carcass`, through `fallen`), a piece
    /// of meat as the piece. See `woods::struck`.
    pub(super) fn drop_carried(&mut self, dropped: Option<woods::Carried>, at: (f32, f32, f32), position: (f64, f64, f64)) {
        match dropped {
            Some(woods::Carried::Kill(prey)) => {
                self.fallen.push(Death { species: prey, at, growth: youth::GROWN, shorn: false, yaw: 0.0, body: None });
            }
            Some(woods::Carried::Meat(block)) => self.spilled.push((position, vec![(block, 1, 0)])),
            None => {}
        }
    }

    pub(super) fn fell(&mut self, index: usize) -> Death {
        // Whatever a fox was carrying falls with it, however it died.
        let dropped = self.animals[index].carrying.take();
        let (at, position) = (self.animals[index].at(), self.animals[index].position);
        self.drop_carried(dropped, at, position);
        let mut body = self.animals.remove(index);
        self.unlink(&body);
        self.killed += 1;
        let death = Death { species: body.species, at: body.at(), growth: body.growth, shorn: body.shorn(), yaw: body.yaw, body: Some(body.id) };
        // **A horse's saddle and load go down with it**, where it fell, for
        // the tick loop to throw on the ground: see `horse::Gear::left_behind`
        // for why all of it. The rider is put off by the tick loop, which
        // finds the horse gone (`horses::tick`).
        body.ride = None;
        if let Some(gear) = body.gear.take() {
            let left = gear.left_behind();
            if !left.is_empty() {
                self.spilled.push((body.position, left));
            }
        }
        if body.species.swims() {
            self.deaths.push(body.id);
            self.fallen.push(death);
            return death;
        }
        body.health = 0.0;
        body.dying_for = FALL_SECONDS;
        body.mind = Mind::Idle;
        body.attitude = primitive_shared::protocol::Attitude::Dying;
        body.hurt_for = HURT_SECONDS;
        self.falling.push(body);
        death
    }

    /// The bodies going down, a tick on; the ones that have landed leave the
    /// list, and their deaths go into `fallen` where they came to rest.
    pub(super) fn settle_the_falling(&mut self, world: &dyn BlockWorld, dt: f32) {
        if self.falling.is_empty() {
            return;
        }
        for body in &mut self.falling {
            lie_still(body, world, dt);
            body.dying_for -= dt;
            body.hurt_for = (body.hurt_for - dt).max(0.0);
        }
        let (down, going): (Vec<Animal>, Vec<Animal>) =
            std::mem::take(&mut self.falling).into_iter().partition(|body| body.dying_for <= 0.0);
        self.falling = going;
        for body in down {
            self.deaths.push(body.id);
            self.fallen.push(Death { species: body.species, at: body.at(), growth: body.growth, shorn: body.shorn(), yaw: body.yaw, body: Some(body.id) });
        }
    }

    /// Whether `id` is a body still going down (`fell`): the arrows in it
    /// stay in it until it lies (`Arrows::into_carcass`), rather than falling
    /// out onto the grass the moment it was killed.
    pub fn is_falling(&self, id: EntityId) -> bool {
        self.falling.iter().any(|body| body.id == id)
    }

    /// How many bodies are still going down. Tests and `/stats`.
    pub fn falling_count(&self) -> usize {
        self.falling.len()
    }

    /// Everybody's mother and young, where they are this tick. `None` when
    /// nobody alive has either -- almost every tick of a world with no young
    /// in it -- so the price of the mechanic to such a world is one pass over
    /// the list looking at two fields.
    pub(super) fn family(&self) -> Option<Vec<Family>> {
        if !self.animals.iter().any(|a| a.mother.is_some() || a.young.is_some()) {
            return None;
        }
        let kin = |id: Option<EntityId>, x: f32| {
            let other = self.animals.iter().find(|a| Some(a.id) == id)?;
            Some(Kin {
                at: beside(self.wrap, other.at(), x),
                fleeing: other.mind == Mind::Flee,
                fighting: matches!(other.mind, Mind::Charge | Mind::Chase | Mind::Watch | Mind::Recover)
                    && other.fights(),
                heading: other.velocity.2.atan2(other.velocity.0),
                run: other.species.run_speed() * youth::speed(other.growth) * other.pace,
            })
        };
        Some(
            self.animals
                .iter()
                .map(|a| Family { mother: kin(a.mother, a.at().0), young: kin(a.young, a.at().0) })
                .collect(),
        )
    }

    /// The young grow by the days that have gone by, and the calm adults
    /// give birth: see `primitive_shared::youth`.
    pub(super) fn raise_young(&mut self, days: f32) {
        if days <= 0.0 {
            return;
        }
        // **The milk is the lamb's.** A lamb whose mother was milked within
        // the day grows at `husbandry::MILKED_LAMB_GROWTH`: see
        // `husbandry::MILK_EVERY_DAYS` for the decision that is.
        let short: Vec<(EntityId, f32)> = self
            .animals
            .iter()
            // The meter has already advanced to the end of this step. If
            // sleep skipped past the last milk-poor hour, count that hour.
            .filter_map(|a| Some((a.young?, (husbandry::MILK_EVERY_DAYS + days - a.keep?.since_milked).clamp(0.0, days))))
            .collect();
        let mut grown_up = Vec::new();
        for animal in &mut self.animals {
            animal.birth_rest = (animal.birth_rest - days).max(0.0);
            if !youth::is_young(animal.growth) {
                continue;
            }
            let before = youth::strength(animal.growth);
            let missed = short.iter().find(|(id, _)| *id == animal.id).map_or(0.0, |&(_, time)| time);
            let growth_days = days - missed * (1.0 - husbandry::MILKED_LAMB_GROWTH);
            animal.growth = (animal.growth + growth_days / youth::GROWN_DAYS).min(youth::GROWN);
            // A bigger body has more to lose: the health grows with it, by
            // the difference, so a fawn that was hurt is still that much hurt.
            animal.health += animal.species.health() * (youth::strength(animal.growth) - before);
            if !youth::is_young(animal.growth) {
                animal.mother = None;
                grown_up.push(animal.id);
            }
        }
        // Grown is its own animal, and the mother is free of it.
        for animal in &mut self.animals {
            if animal.young.is_some_and(|young| grown_up.contains(&young)) {
                animal.young = None;
            }
        }

        // **Births.** A chance a day, per calm adult, drawn against the days
        // that went by -- so a server with long days and one with short ones
        // fill out their herds at the same rate per day.
        let mut mothers = Vec::new();
        for animal in self.animals.iter().filter(|_| !self.births_held) {
            if !youth::breeds(animal.species)
                || animal.stallion
                || youth::is_young(animal.growth)
                || animal.birth_rest > 0.0
                || self.has_young(animal)
            {
                continue;
            }
            // **A kept animal breeds on its keeper's terms, not the
            // meadow's**: both of a pair tame and thriving -- fed, on a rich
            // ration, in condition (`Keeping::thriving`) -- and the season's
            // rate with a partner. Grass alone keeps a flock; grain grows it.
            if let Some(keep) = animal.keep.filter(|k| k.tame) {
                let partner = keep.thriving()
                    && self.animals.iter().any(|other| {
                        other.id != animal.id
                            && other.species == animal.species
                            && !youth::is_young(other.growth)
                            && other.keep.is_some_and(|k| k.thriving())
                            && (beside(self.wrap, other.at(), animal.at().0).0 - animal.at().0).hypot(other.at().2 - animal.at().2)
                                <= youth::PARTNER_RANGE
                    });
                if partner && self.rng.range(0.0, 1.0) < youth::births_per_day(self.season, true) * days {
                    mothers.push(animal.id);
                }
                continue;
            }
            // Safe and fed: nothing it is running from or remembers being hurt
            // near, not on edge, and not parched.
            let calm = matches!(animal.mind, Mind::Idle | Mind::Wander | Mind::Drink)
                && animal.dangers.is_empty()
                && animal.wary_for <= 0.0
                && animal.thirst < THIRSTY_AT;
            if !calm {
                continue;
            }
            let partner = self.animals.iter().any(|other| {
                other.id != animal.id
                    && other.species == animal.species
                    && !youth::is_young(other.growth)
                    && (beside(self.wrap, other.at(), animal.at().0).0 - animal.at().0).hypot(other.at().2 - animal.at().2) <= youth::PARTNER_RANGE
            });
            let chance = youth::births_per_day(self.season, partner) * days;
            if self.rng.range(0.0, 1.0) < chance {
                mothers.push(animal.id);
            }
        }
        for mother in mothers {
            let _ = self.bear_young(mother);
        }
    }

    /// A young one for the animal `mother`, beside her, if she can have one:
    /// an adult of a species that breeds, with no young already, and room
    /// under the ceiling. What the births in the world go through, and what a
    /// test or a mod asks for directly.
    pub fn bear_young(&mut self, mother: EntityId) -> Option<EntityId> {
        let parent = self.find(mother)?;
        if !youth::breeds(parent.species)
            || parent.stallion
            || youth::is_young(parent.growth)
            || self.has_young(parent)
        {
            return None;
        }
        let (species, at, yaw, parent_keep) = (parent.species, parent.at(), parent.yaw, parent.keep);
        // At her flank, a body's width to the side: a newborn put *in* her
        // would be two animals in one cell, which `unstack` would then shove
        // apart on the next tick anyway.
        let side = yaw + std::f32::consts::FRAC_PI_2;
        let beside = (at.0 + side.cos() * species.width(), at.1, at.2 + side.sin() * species.width());
        let kept = parent_keep.is_some_and(|k| k.tame);
        let id = self.spawn_as(species, beside, kept)?;
        let young = self.animals.last_mut().expect("just spawned");
        young.growth = 0.0;
        young.health = species.health() * youth::strength(0.0);
        young.yaw = yaw;
        young.wants_yaw = yaw;
        young.mother = Some(mother);
        // Born to a kept mother, kept: see `Keeping::born_to`.
        young.keep = parent_keep.filter(|k| k.tame).map(|k| husbandry::Keeping::born_to(&k));
        if let Some(parent) = self.animals.iter_mut().find(|a| a.id == mother) {
            parent.young = Some(id);
            parent.birth_rest = youth::BIRTH_REST_DAYS;
        }
        Some(id)
    }

    /// How grown one is, 0 to `youth::GROWN`. Tests and mods.
    pub fn growth(&self, id: EntityId) -> Option<f32> {
        self.find(id).map(|a| a.growth)
    }

    /// Its mother, if it is young and she is alive.
    pub fn mother_of(&self, id: EntityId) -> Option<EntityId> {
        let mother = self.find(id)?.mother?;
        self.find(mother).map(|m| m.id)
    }

    /// Takes one out of the world without killing it.
    ///
    /// What a mod uses to clean up something it spawned. Distinct from
    /// `hurt` on purpose: this leaves nothing behind, and a mod tidying
    /// up its own entities should not be showering the ground in meat.
    pub fn forget(&mut self, id: EntityId) -> bool {
        let Some(index) = self.animals.iter().position(|a| a.id == id) else {
            return false;
        };
        let removed = self.animals.remove(index);
        self.unlink(&removed);
        self.despawned += 1;
        self.deaths.push(id);
        true
    }

    fn has_young(&self, parent: &Animal) -> bool {
        parent.young.is_some_and(|id| self.animals.iter().chain(self.parked.iter().map(|(a, _)| a))
            .any(|a| a.id == id && youth::is_young(a.growth)))
    }

    /// Parking preserves family bonds; a permanent removal must release
    /// both ends, even if one relative is waiting in an unloaded chunk.
    fn unlink(&mut self, removed: &Animal) {
        if removed.young.is_some() || removed.mother.is_some() {
            for a in self.animals.iter_mut().chain(self.parked.iter_mut().map(|(a, _)| a)) {
                if a.young == Some(removed.id) { a.young = None; }
                if a.mother == Some(removed.id) { a.mother = None; }
            }
        }
    }

    /// Puts one in the world at a point, ignoring the spawn rules.
    ///
    /// `spawn` is the world's own path and applies the conditions --
    /// light, ground, distance from a player. This is the mod's, and it
    /// applies only the cap: a mod that asked for an animal somewhere
    /// specific meant it, and second-guessing that would make the call
    /// useless for the thing anybody wants it for.
    pub fn spawn_at(
        &mut self,
        species: primitive_shared::animals::Species,
        at: (f32, f32, f32),
    ) -> Option<EntityId> {
        if !at.0.is_finite() || !at.1.is_finite() || !at.2.is_finite() {
            return None;
        }
        self.spawn(species, at)
    }

    /// Where every animal of one species is, and how many there are.
    ///
    /// **Off the live list rather than a tally kept beside it**, for the
    /// reason `spawn` counts its own ceiling that way: a number somebody
    /// remembers to increment is a number that goes wrong the first time
    /// something else kills one. Written for `logic::vermin`, which needs
    /// both -- where the rats are, to raid the chests beside them, and how
    /// many, to know whether to make another.
    pub fn where_the(&self, species: Species) -> Vec<(f32, f32, f32)> {
        self.animals
            .iter()
            .filter(|a| a.species == species)
            .map(|a| primitive_shared::geometry::narrow(a.position))
            .collect()
    }

    /// Where every living animal heavy enough to break a pit's cover is
    /// standing (`pitfall::breaks_through`). Asked once a tick, after the
    /// step, by the server's `collapse_pit_covers`.
    pub fn heavy_feet(&self) -> Vec<(f32, f32, f32)> {
        self.animals
            .iter()
            .filter(|a| primitive_shared::pitfall::breaks_through(a.species))
            .map(|a| primitive_shared::geometry::narrow(a.position))
            .collect()
    }

    /// Everything to draw: the living, and the dead still going down.
    pub fn states(&self) -> Vec<EntityState> {
        self.animals.iter().chain(&self.falling).map(|a| a.state()).collect()
    }

    /// **Every living animal's feet**, for the prints they leave
    /// (`logic::tracks`): which animal, what it is, how grown, where it
    /// stands and whether it is standing on anything. The dying are left
    /// out -- a body coming down is not walking -- and so are the parked,
    /// which are nowhere anybody is.
    pub fn walkers(&self) -> Vec<Walking> {
        self.animals
            .iter()
            .map(|a| Walking { id: a.id, species: a.species, growth: a.growth, feet: a.position, on_ground: a.on_ground })
            .collect()
    }

    /// Turns an animal to a stated heading. Tests only: which way one
    /// is facing is the simulation's business, and every test that cares
    /// about the hit box has to be able to say which way it is pointing.
    ///
    /// Not test-only: a scenario on the client stands a horse along its
    /// strip of field with it (`Server::face_animal`).
    /// Gives an ostrich a share of the nest at `nest`: the day's watch or the
    /// night's. What the spawner does for the first two of a flock it lays a
    /// scrape for (`populate`), as a door for a scenario that has built its
    /// own scrape and wants a bird on it.
    pub fn give_nest(&mut self, id: EntityId, nest: (i32, i32, i32), by_day: bool) {
        // The parked as well: the test world's bird is put down parked
        // (`park_kept`) and handed its nest before anybody is near it.
        let mut all = self.animals.iter_mut().chain(self.parked.iter_mut().map(|(a, _)| a));
        if let Some(bird) = all.find(|a| a.id == id && a.species == Species::Ostrich) {
            bird.nest = Some(ostrich::Watch { nest, by_day });
        }
    }

    /// **A kept animal put straight into the parked list**, as if somebody
    /// had kept it there and walked away on world day `day`: what the test
    /// world's paddock and menagerie are stocked with
    /// (`stock_the_test_world_animals`).
    ///
    /// Parked rather than spawned because the server stocks the world before
    /// any chunk is loaded, and an animal put into the simulation over an
    /// unloaded chunk falls through it. `unpark` already waits for the
    /// ground and for somebody to come near, which is exactly the rule
    /// wanted -- and the herd file saves it with the rest.
    pub fn park_kept(
        &mut self,
        species: Species,
        at: (f32, f32, f32),
        yaw: f32,
        keep: husbandry::Keeping,
        gear: Option<horse::Gear>,
        day: f32,
    ) -> EntityId {
        let mut animal = self.make(species, at);
        animal.yaw = yaw;
        animal.wants_yaw = yaw;
        animal.keep = Some(keep);
        animal.gear = gear.map(Box::new);
        let id = animal.id;
        self.parked.push((animal, if day.is_finite() { day } else { 0.0 }));
        id
    }

    /// How many animals of `species` somebody keeps, in the world and parked.
    pub fn kept_of(&self, species: Species) -> usize {
        self.animals
            .iter()
            .chain(self.parked.iter().map(|(a, _)| a))
            .filter(|a| a.species == species && a.keep.is_some())
            .count()
    }

    pub fn face_for_test(&mut self, id: EntityId, yaw: f32) {
        if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
            animal.yaw = yaw;
            animal.wants_yaw = yaw;
        }
    }

    /// A new animal of `species` standing at `at`, with its own id, and not
    /// yet anywhere: `spawn` puts it in the world, and `load_herd` puts a
    /// kept one back into `parked` with what the save file says of it.
    pub(super) fn make(&mut self, species: Species, at: (f32, f32, f32)) -> Animal {
        self.next_ordinal += 1;
        self.spawned += 1;
        let id = entity_id(EntitySource::Animal, self.next_ordinal);
        let yaw = self.rng.range(0.0, std::f32::consts::TAU);
        Animal {
            id,
            species,
            position: primitive_shared::geometry::wide(at),
            velocity: (0.0, 0.0, 0.0),
            yaw,
            wants_yaw: yaw,
            health: species.health(),
            // **From the id, not from the generator.** Drawing them
            // here would consume two numbers per spawn out of the same
            // stream every other decision comes from, which changes what
            // a seeded world does -- the animals are deterministic on
            // purpose, and a fixture that hunts a particular deer should
            // keep hunting it. A hash of the id gives every animal its
            // own pace and its own bend, repeatably.
            // Seven per cent either way. Wider was tried at fifteen and
            // it is too much: the margin between a wolf's run and a
            // deer's is a *designed* number, and a spread that can
            // invert it turns a hunt into a procession. This is enough
            // to break the lockstep and not enough to change who
            // catches whom.
            pace: 0.93 + spread(self.next_ordinal, 0x51ED_2701) * 0.14,
            drift: (spread(self.next_ordinal, 0x9E37_79B9) - 0.5) * 0.5,
            mind: Mind::Idle,
            // Nothing on it yet: an animal is poisoned by a spear, and
            // a spawned one has not met a hunter.
            poison_for: 0.0,
            wounds: wounds::Wounds::default(),
            next_thought: self.rng.range(0.0, THINK_INTERVAL),
            target: None,
            hurt_for: 0.0,
            gore_cooldown: 0.0,
            biting_player: None,
            stole_from: None,
            charge_at: None,
            angry_for: 0.0,
            fed_for: 0.0,
            quarry: None,
            on_ground: false,
            fall_peak_y: None,
            breath: crate::logic::survival::BREATH_SECONDS,
            cover: None,
            hidden_for: 0.0,
            // Staggered from the id, not the generator, for the reason
            // `pace` is: it must not move the decision stream.
            looks: (self.next_ordinal % LOOK_EVERY as u64) as u8,
            dodge: 1.0,
            dangers: Vec::new(),
            // **Staggered, from the id, for the reason `pace` is.** A
            // herd is spawned in one call; if every animal in it started
            // at zero thirst they would all cross `THIRSTY_AT` in the
            // same second and walk to the river shoulder to shoulder,
            // which reads as a scripted event rather than as six animals
            // that each got thirsty. Up to a full interval of head start,
            // drawn from the ordinal so it does not move the decision
            // stream a seeded world depends on.
            thirst: spread(self.next_ordinal, 0x2545_F491) * THIRSTY_AT,
            water: None,
            next_water_scan: 0.0,
            home: None,
            bound_for: None,
            flight_ceiling: f32::NEG_INFINITY,
            // **Staggered from the ordinal, for the reason `thirst` is.**
            // A covey is spawned in one call; if every bird in it looked
            // for a nest on the same tick they would all find the same
            // tree in the same second and fly to it in formation, which
            // is a flock of one bird drawn three times. Up to a full
            // interval of head start, drawn from the id so it does not
            // move the decision stream a seeded world depends on.
            next_home_scan: spread(self.next_ordinal, 0x1B87_3593) * NEST_SCAN_INTERVAL,
            stamina: species.stamina_seconds(),
            flank_to: None,
            dive_for: 0.0,
            homing_for: 0.0,
            // Where it was put: a fish spawned mid-water holds that depth
            // until its first thought picks another.
            swim_depth: at.1,
            wary_for: 0.0,
            threat_at: None,
            turn_rate: 0.0,
            // Spread over the cycle from the ordinal, for the reason
            // `next_home_scan` is: a covey spawned in one call must not beat
            // and glide in unison. See `Animal::air_phase`.
            air_phase: spread(self.next_ordinal, 0x9E37_79B9) * AIR_CYCLE,
            spreading: 0.0,
            wet: false,
            attitude: primitive_shared::protocol::Attitude::Easy,
            growth: youth::GROWN,
            mother: None,
            young: None,
            birth_rest: 0.0,
            speed_cap: f32::INFINITY,
            dying_for: 0.0,
            keep: None,
            stallion: false,
            gear: None,
            ride: None,
            settle_for: 0.0,
            afloat: false,
            rising_for: 0.0,
            freeze_for: 0.0,
            carrying: None,
            under_for: 0.0,
            dam_for: 0.0,
            denned: false,
            groggy_for: 0.0,
            guard_for: 0.0,
            warned_for: 0.0,
            grip: None,
            grip_rest: 0.0,
            nest: None,
            watching: false,
            caches: 0,
            cache_for: 0.0,
            peek_for: 0.0,
            fright: None,
            alarmed_for: 0.0,
            safe_at: 0.0,
        }
    }

    /// Puts one in the world at a stated place. What the spawner uses,
    /// and what a test or a plugin can call directly.
    pub fn spawn(&mut self, species: Species, at: (f32, f32, f32)) -> Option<EntityId> {
        self.spawn_as(species, at, false)
    }

    /// `spawn`, for one that will be kept (`kept`: a tame mother's young) or
    /// wild.
    pub(super) fn spawn_as(&mut self, species: Species, at: (f32, f32, f32), kept: bool) -> Option<EntityId> {
        // **Each class against its own ceiling.** The sea's animals and the
        // land's are capped separately (`MAX_FISH`, `MAX_ANIMALS`): one
        // list, one wire, two budgets -- a coast full of schools must not be
        // why a mod's deer refuses to appear, and a crowded meadow must not
        // empty the river. The kept are a third (`MAX_KEPT`), and the land's
        // cap counts only the wild: see `MAX_KEPT` for the rule and the herd
        // that used to empty the world.
        let (class, ceiling) = if kept {
            (self.animals.iter().filter(|a| is_kept(a)).count(), MAX_KEPT)
        } else if species.swims() {
            (self.animals.iter().filter(|a| a.species.swims()).count(), MAX_FISH)
        } else {
            (self.animals.iter().filter(|a| !a.species.swims() && !is_kept(a)).count(), MAX_ANIMALS)
        };
        if class >= ceiling {
            return None;
        }
        let animal = self.make(species, at);
        let id = animal.id;
        self.births.push((id, at));
        self.animals.push(animal);
        // **A bear's den is where it was first found.** See
        // `TERRITORY_RADIUS`: the ground it keeps is round this.
        if species.keeps_territory() {
            if let Some(bear) = self.animals.last_mut() {
                bear.home = Some((at.0, at.2));
            }
        }
        Some(id)
    }

    /// One tick of everything alive.
    ///
    /// `players` is where everybody is, sampled once by the tick loop --
    /// the same list the interest grid is built from. Handing it in
    /// rather than reaching for the registry keeps this file unable to
    /// touch a player's inventory, health or connection, which is worth
    /// more than the parameter costs.
    ///
    /// Returns the blows landed on players: who was hit, how hard, and
    /// **what hit them** -- for the caller to apply through the same
    /// path a fall does.
    ///
    /// The species is carried rather than assumed. It was assumed while
    /// the boar was the only thing that could hit anybody, and the death
    /// message was the literal string "was gored by a boar"; the first
    /// animal to join it would have killed players by goring them with
    /// tusks it does not have.
    pub fn step(
        &mut self,
        world: &dyn BlockWorld,
        players: &[(primitive_shared::protocol::PlayerId, (f32, f32, f32))],
        dt: f32,
        time_of_day: f32,
    ) -> Vec<Blow> {
        let mut blows = Vec::new();
        self.wrap = world.wrap();
        // **On a planet, every player near the date line twice**: once where
        // they are, once a lap over (`Wrap::with_copies_over_the_line`, which
        // says why). Everything below that measures an animal against a
        // player then finds the copy beside it, whichever end of the range
        // the animal is at -- the horse that crossed the line under its
        // rider stays his horse. Not the spawners, which count players to
        // set the meadow's allowance and must not count one twice
        // (`everybody`).
        let copies = world.wrap().with_copies_over_the_line(
            players,
            f64::from(DESPAWN_DISTANCE) + 32.0,
            |p| (f64::from(p.1 .0), Row::of(p.1 .2)),
            |p, x| (p.0, (x as f32, p.1 .1, p.1 .2)),
        );
        let (everybody, players) = (players, &*copies);
        // A kept flock somebody has just walked back to is in the world
        // before anything looks at it. See `parked`.
        self.unpark(world, players);
        // What each animal can see of its own kind, worked out before
        // anything moves.
        //
        // A snapshot rather than a look at the live list, because a herd
        // read while it is being walked is a herd where the first deer
        // sees where everyone was and the last sees where half of them
        // now are -- which is a difference nobody can debug and
        // everybody can see, as a line of animals that drifts. See
        // `Neighbours`.
        let (seen, _full_scans) = self.survey(dt);
        // ...and every mother and young, the same way. See `keep_family`.
        let family = self.family();
        #[cfg(test)]
        {
            self.full_neighbour_scans += _full_scans;
        }
        // How every player looks and sounds this tick, worked out once for
        // everybody rather than once per animal that asks.
        // A line copy is another place to perceive the same gait, not
        // another footstep: stepping its track twice reset it as a teleport.
        let mut figures = self.figures(world, everybody, dt, is_night(time_of_day));
        for &(who, at) in &players[everybody.len()..] {
            if let Some(&original) = figures[..everybody.len()].iter().find(|f| f.who == who) {
                figures.push(Figure { at, ..original });
            }
        }
        let wind = self.wind;
        let mut rays = RAYS_PER_TICK;
        let mut bites = Vec::new();
        // Gathered here and appended after the loop, for `bites`' reason:
        // nothing may touch `self` while the animals are being walked.
        let mut thefts: Vec<(PlayerId, EntityId)> = Vec::new();
        // ...and who the pythons hold, for the tick loop (`take_holds`).
        let mut holds: Vec<snakes::Held> = Vec::new();
        // **What the world itself does to an animal, this tick.** Three
        // things a player already answers to (`logic::survival`) and
        // nothing here ever did: a fall from height, standing in fire,
        // and a head that stays under water too long. Collected here
        // rather than applied in place for the same reason bites are --
        // `hurt`, which does the actual damage-and-maybe-death, needs
        // `&mut self` and this loop is already holding `&mut animal`
        // out of `self.animals`.
        let mut hazards: Vec<(EntityId, f32)> = Vec::new();
        self.forget_running_water(dt);
        let running: Vec<(i32, i32, i32)> = self.running_water.iter().map(|&(cell, _)| cell).collect();
        let mut wild = woods::Wild {
            season: self.season,
            meat: &self.meat_lying,
            running: &running,
            edits: &mut self.edits,
            taken: &mut self.meat_taken,
        };
        for (index, animal) in self.animals.iter_mut().enumerate() {
            // Wounds and poison belong to the body: swimmers and mounts
            // skip the land animal's thought loop, but time still passes.
            wounds::tick(animal, dt);
            if animal.poison_for > 0.0 {
                let spent = dt.min(animal.poison_for);
                animal.poison_for -= spent;
                animal.health -= POISON_PER_SECOND * spent;
            }
            // **A swimmer thinks and moves down its own path** -- see the
            // module doc for why that is two functions rather than a
            // `swims` test in every rule of `think` and `walk`. What the
            // world does to it is one thing, and it is the opposite of what
            // it does to everything else: air.
            // **Ridden, it goes where the reins say** and thinks nothing of its
            // own: see `Ride`. What the world does to a body still does it --
            // a fire, a roof falling in -- and a wolf can still bite it.
            let hazard = if animal.ride.is_some() {
                carry(animal, world, dt);
                landing_damage(animal, world, false) + burn(animal, world, dt) + suffocate(animal, world, dt)
            } else if animal.species.swims() {
                think_fish(animal, players, &seen[index], world, &mut self.rng, dt);
                swim(animal, world, dt);
                gasp(animal, world, dt)
            } else {
                think(
                    animal,
                    players,
                    &mut Senses { figures: &figures, wind, rays: &mut rays },
                    &self.fire_bearers,
                    &seen[index],
                    world,
                    &mut self.rng,
                    dt,
                    time_of_day,
                    &mut wild,
                );
                keep_family(animal, family.as_ref().map(|f| f[index]).unwrap_or_default());
                let fallen = walk(animal, world, dt);
                let burned = burn(animal, world, dt);
                let suffocated = suffocate(animal, world, dt);
                fallen + burned + suffocated
            };
            let staked = if animal.species.swims() { 0.0 } else { stakes(animal, world) };
            if staked > 0.0 {
                // Without the flinch a body pushed along the fence would
                // be cut, and heard being cut, twenty times a second.
                animal.hurt_for = HURT_SECONDS;
                let (x, y, z) = animal.position;
                self.staked.push((x, y + f64::from(animal.frame().height * 0.5), z));
            }
            let hazard = hazard + staked;
            // ...and a body the poison has already taken below nothing, with
            // no damage of its own to add: the poison wears down above and
            // asks no question about death, and `hurt` is where that
            // question lives. Without this a beaten lion that the paste
            // finished walked on at minus three and was forgotten, carcass
            // and all.
            if hazard > 0.0 || animal.health <= 0.0 {
                hazards.push((animal.id, hazard));
            }
            if let Some(blow) = gore(animal, players, &self.guards, dt) {
                blows.push(blow);
            }
            // **A python's hold**, worked on the tick and not the thought: a
            // squeeze when it is due, and where the one held is kept.
            let (squeeze, held) = snakes::hold(animal, players, dt);
            blows.extend(squeeze);
            holds.extend(held);
            if let Some(bite) = bite(animal, &seen[index]) {
                bites.push(bite);
            }
            animal.hurt_for = (animal.hurt_for - dt).max(0.0);
            animal.settle_for = (animal.settle_for - dt).max(0.0);
            if let Some(who) = animal.stole_from.take() {
                thefts.push((who, animal.id));
            }
        }
        self.thefts.append(&mut thefts);
        self.holds = holds;
        #[cfg(test)]
        {
            self.rays_cast += u64::from(RAYS_PER_TICK - rays);
        }
        self.unstack(world);
        // **Back into the world's range, after everything that moves them**
        // (`primitive_shared::wrap`): an animal that trotted over the date
        // line this tick is at the west end of the range, as every other
        // thing the server keeps is. What it decides next tick it decides
        // against players kept in the same range. The identity on a plane.
        //
        // What is not moved with it: the places it remembers -- where it was
        // hurt, where its home is, where it was going -- stay where they
        // were put, so an animal that crosses the line with a memory on the
        // far side of it heads for that memory the long way round until it
        // forgets it. A walk of a minute, at one meridian of the planet, and
        // the cost of not carrying a lap through every memory an animal has.
        let wrap = world.wrap();
        //
        // A ridden horse's body with it: the ride is where the animal is put
        // from every tick (`carry`), and the rider's position is read off its
        // saddle (`horses::tick`), so a body left a lap out would put the
        // rider there too.
        if wrap.is_planet() {
            for animal in &mut self.animals {
                animal.position.0 = wrap.wrap(animal.position.0, Row::of(animal.position.2));
                if let Some(ride) = animal.ride.as_mut() {
                    ride.body.x = wrap.wrap(ride.body.x, Row::of(ride.body.z));
                }
            }
        }
        self.settle_bites(bites);
        self.settle_hazards(hazards);
        // The dead from earlier ticks go on down -- after this tick's deaths,
        // so a body killed this tick has its whole `FALL_SECONDS` still ahead
        // of it less one tick.
        self.settle_the_falling(world, dt);
        // The days that went by, once, for both uses: the kept animals'
        // belly and fleece, and the young growing and being born.
        let days = std::mem::take(&mut self.days_pending);
        self.keep_the_kept(world, days);
        self.raise_young(days);
        self.forget_the_distant(players);
        self.next_spawn -= dt;
        if self.next_spawn <= 0.0 {
            self.next_spawn = SPAWN_INTERVAL;
            self.populate(world, everybody, is_night(time_of_day));
            // ...and, on a night, whatever comes for the pens.
            self.raid_the_pens(world, is_night(time_of_day));
            // ...and the water, on the same clock and its own cap. One
            // attempt each, for the reason `populate` gives: a player in the
            // middle of a desert costs one failed search for water and no
            // more.
            self.populate_water(world, everybody);
            // ...and the coast, the same way: a player nowhere near the sea
            // pays a few biome lookups and nothing else (`COAST_BEARINGS`).
            self.populate_shore(world, everybody, is_night(time_of_day));
            self.populate_banks(world, everybody, is_night(time_of_day));
        }
        blows
    }

    /// Every player as the animals take them this tick: their gait off the
    /// last `GAIT_WINDOW` of movement, and everything `PlayerSign`, the torch
    /// list and the ground under them add to how loud and how plain they are.
    ///
    /// Two block reads a player for the cover, and nothing else touches the
    /// world: the per-animal part of seeing is `perceive`.
    pub(super) fn figures(
        &mut self,
        world: &dyn BlockWorld,
        players: &[(PlayerId, (f32, f32, f32))],
        dt: f32,
        night: bool,
    ) -> Vec<Figure> {
        self.tracks.retain(|t| players.iter().any(|&(id, _)| id == t.who));
        let mut figures = Vec::with_capacity(players.len());
        for &(who, at) in players {
            let track = match self.tracks.iter_mut().find(|t| t.who == who) {
                Some(track) => track,
                None => {
                    self.tracks.push(Track { who, anchor: at, age: 0.0, speed: 0.0, by_fire: false, fire_look_in: 0.0 });
                    self.tracks.last_mut().expect("just pushed")
                }
            };
            track.age += dt;
            // **Is there a fire lit beside them?** Only asked after dark,
            // which is the only time the answer changes anything, and only
            // once a `FIRE_LOOK_EVERY`. By day the answer is dropped, so the
            // first look of the evening is a fresh one.
            if night {
                track.fire_look_in -= dt;
                if track.fire_look_in <= 0.0 {
                    track.fire_look_in = FIRE_LOOK_EVERY;
                    track.by_fire = lit_fire_near(world, at, FIRE_RADIUS).is_some();
                }
            } else {
                track.by_fire = false;
                track.fire_look_in = 0.0;
            }
            let east = world.wrap().kept_east_of(f64::from(track.anchor.0), Row::of(track.anchor.2), f64::from(at.0), Row::of(at.2));
            let moved = (east as f32).hypot(at.2 - track.anchor.2);
            if moved > TELEPORT + RUNNING_ABOVE * track.age {
                // Put somewhere, not moving: the window starts again from
                // here -- and the fire is looked for again, since the
                // person is somewhere else now.
                *track = Track { who, anchor: at, age: 0.0, speed: 0.0, by_fire: false, fire_look_in: 0.0 };
            } else if track.age >= GAIT_WINDOW {
                track.speed = moved / track.age;
                track.anchor = at;
                track.age = 0.0;
            }
            let gait = Gait::of_speed(track.speed);
            let sign = self.signs.iter().find(|s| s.who == who);
            let mut loudness = gait.loudness();
            let mut visibility = gait.visibility();
            if let Some(sign) = sign {
                if sign.working {
                    loudness = loudness.max(WORKING_LOUDNESS);
                }
                if sign.airborne {
                    loudness = loudness.max(AIRBORNE_LOUDNESS);
                }
                if sign.low {
                    loudness *= LOW_POSTURE;
                    visibility *= LOW_POSTURE;
                }
            }
            // In cover: the cell the feet are in or the one over it -- a tuft
            // round the legs, a bush, the edge of a canopy.
            let (x, y, z) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
            let hidden = (y..=y + 1).any(|y| {
                world.block(x, y, z).is_some_and(|b| is_cover(b) || primitive_shared::types::is_foliage(b))
            });
            if hidden {
                visibility *= IN_COVER;
            }
            if night {
                // The brightest light they are in decides it: a fire on the
                // ground outshines a torch in the hand, and either outshines
                // the dark. See `FIRE_SEEN_AT_NIGHT` for what that costs.
                visibility *= if track.by_fire {
                    FIRE_SEEN_AT_NIGHT
                } else if self.fire_bearers.contains(&who) {
                    TORCH_AT_NIGHT
                } else {
                    DARKNESS
                };
            }
            figures.push(Figure {
                who,
                at,
                loudness,
                visibility,
                facing: sign.map(|s| s.facing),
                wounded: sign.is_some_and(|s| s.wounded),
                asleep: sign.is_some_and(|s| s.asleep),
                held: sign.and_then(|s| s.held),
                reek: sign.map_or(1.0, |s| s.reek.clamp(1.0, primitive_shared::equipment::TAR_REEK)),
                mounted: self.animals.iter().any(|a| a.ride.as_ref().is_some_and(|ride| ride.rider == who)),
            });
        }
        figures
    }

    /// A player swung at an entity. Works out whether they hit, and what
    /// that did.
    ///
    /// The reach check is the caller's -- it is the same one a punch
    /// against a player uses, and it belongs where the other one is. What
    /// is checked here is that the entity exists and that the swing
    /// actually reached the animal's box, which is a question only this
    /// file can answer.
    /// The same blow, with fly agaric on the point.
    ///
    /// Split from `strike` rather than folded into it because every
    /// other caller of `strike` -- a falling block, a mod, a test --
    /// has nothing to say about poison, and a fifth parameter on the
    /// common path would be `0.0` at all of them.
    pub fn strike_poisoned(
        &mut self,
        id: EntityId,
        from: (f32, f32, f32),
        reach: f32,
        damage: f32,
        poison_seconds: f32,
    ) -> Struck {
        let struck = self.strike(id, from, reach, damage);
        // **Only a blow that landed poisons anything.** A miss that
        // still smeared the paste onto an animal would be the one way
        // to poison something from across a field.
        if !matches!(struck, Struck::Missed) && poison_seconds > 0.0 {
            if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
                // The longer of the two rather than the sum, on the
                // argument sickness makes: being poisoned twice is
                // still being poisoned, and a sum would make a second
                // thrust worth more than the first.
                animal.poison_for = animal.poison_for.max(poison_seconds);
            }
        }
        struck
    }


    pub fn strike(&mut self, id: EntityId, from: (f32, f32, f32), reach: f32, damage: f32) -> Struck {
        let Some(index) = self.animals.iter().position(|a| a.id == id) else {
            return Struck::Missed;
        };
        let animal = &mut self.animals[index];
        // Reach is measured to the animal's *box*, not to a point inside
        // it: a swing that lands on the far end of a deer is a swing
        // that landed. See `distance_to_box`.
        let from = beside(self.wrap, from, animal.at().0);
        if animal.distance_to_box(from) > reach {
            return Struck::Missed;
        }

        // **A blow on a turning boar's back lands harder.** Applied
        // here rather than where the damage is worked out, because only
        // this file knows which way the animal is facing and what it is
        // in the middle of doing -- and because it has to be read
        // *before* the flinch below turns the animal to face the blow,
        // or the back would never be exposed to the hit that found it.
        // See `Animal::exposed_back` and `BACKSTAB`.
        let damage = if animal.exposed_back(from) {
            damage.max(0.0) * BACKSTAB
        } else {
            damage.max(0.0)
        };
        // **And then the hide takes its share**, which is what stops a
        // player beating a boar to death with their fists. Applied
        // after the backstab, because a blow on the shoulder of a
        // turning animal is still a blow on its shoulder: the bonus is
        // about where you hit and the armour is about what you hit it
        // through. See `Species::hide_armour` for the arithmetic and
        // the reason it is a subtraction.
        let dropped = woods::struck(animal, from);
        // ...and a turtle in its shell takes the blow on the shell
        // (`hoard::HIDDEN_BLOW`), before its hide is counted.
        let damage = hoard::blow_through_shell(animal, damage);
        let damage = animal.species.hurt_by(damage);
        animal.health -= damage;
        // A python holding somebody counts it toward letting go.
        snakes::struck(animal, damage);
        animal.hurt_for = HURT_SECONDS;
        // Whatever it was making for, the plan was wrong: the next bolt
        // picks cover afresh, from where it now is.
        animal.cover = None;
        // **A hit is what starts a fight.** Everything flinches -- the
        // boar included, for one thought -- and what separates the two
        // is what happens at the thought after: a deer keeps running,
        // and a boar has a grudge to work off. See
        // `Species::grudge_seconds`.
        animal.angry_for = animal.species.grudge_seconds();
        animal.charge_at = None;

        // **What being hit does depends on what was hit.**
        //
        // It used to turn *everything* round: `Flee`, facing away, for a
        // third of a second, after which a boar thought again, found it
        // was angry, and turned back. Hit it again and it did the whole
        // thing over -- so a fight with a boar was watching it pirouette
        // between every blow, which is the single most stupid-looking
        // thing an animal in this world could do and was exactly what
        // "the animals are stupid" meant.
        //
        // A boar that is not beaten does what a boar does: it takes the
        // blow, is shoved back by it, and turns *toward* whoever landed
        // it. Prey runs, and so does anything that has had enough (see
        // `BREAKS_OFF_BELOW`) -- a fight to the death every time is the
        // other way to make them stupid.
        let (ax, az) = (animal.at().0 - from.0, animal.at().2 - from.2);
        let away = if ax != 0.0 || az != 0.0 {
            az.atan2(ax)
        } else {
            animal.yaw
        };
        // **A mother with young does not break off.** Everything else that
        // fights gives up at `BREAKS_OFF_BELOW` and runs, which is what makes
        // a boar fair; a sow with a piglet at her side stands, because running
        // would be leaving it. See `primitive_shared::youth` for why that is
        // the decision the young are for.
        let beaten = animal.health <= animal.species.health() * youth::strength(animal.growth) * BREAKS_OFF_BELOW
            && animal.young.is_none();
        if animal.species == Species::Wolf && animal.biting_player.is_some() && damage <= 2.0 {
            animal.next_thought = 0.0;
        } else if animal.fights() && !beaten {
            // Rocked, not routed: it stands where it is for the length
            // of the flinch, facing the blow, and comes again on the
            // thought after. `Recover` is the state a charge already
            // ends into, so nothing new has to know about this.
            animal.mind = Mind::Recover;
            animal.next_thought = FLINCH_SECONDS;
            animal.wants_yaw = away + std::f32::consts::PI;
            animal.yaw = animal.wants_yaw;
            // ...and shoved. The knock is what the old spin was standing
            // in for: a blow that moved nothing read as a blow that
            // missed, and this is that feedback without the animal
            // giving up its ground.
            let (sin, cos) = away.sin_cos();
            animal.velocity.0 += cos * KNOCKBACK;
            animal.velocity.2 += sin * KNOCKBACK;
        } else {
            animal.mind = Mind::Flee;
            // **A beaten wolf hops; everything else bolts.** A full
            // bolt is two and a half seconds, which at a wolf's run is
            // nineteen blocks -- past its own awareness, so the wolf
            // `shadow` was written for had lost you before it ever got
            // to shadow you. A short run puts a few blocks between you
            // and hands the decision to the next thought, which is where
            // the falling-back lives.
            // (`Species::falls_back_when_hurt`: the wolf's alone -- a beaten
            // lion leaves, like a boar.)
            animal.next_thought = if animal.species.falls_back_when_hurt() {
                0.6
            } else {
                FLEE_SECONDS
            };
            // Snapped rather than turned: a flinch is not a considered
            // turn, and an animal that eased round after being speared
            // reads as one that did not notice.
            animal.wants_yaw = away;
            animal.yaw = away;
            // **...and it knows where the blow came from, for a while.** A
            // struck deer used to run its burst and then, with nobody it had
            // *noticed* to run from (`strike` is told where, not who), go back
            // to its day as if nothing had happened -- and its day was its
            // herd and its fawn, which were back the way it had come. So it
            // turned on the spot at the end of the run and walked back toward
            // the person, was frightened afresh, bolted, and walked back: the
            // owner's doe "darting from side to side" when hit. Wary of the
            // place, it drifts on away from it instead (`graze`'s wary rule).
            animal.threat_at = Some((from.0, from.2));
            animal.wary_for = animal.wary_for.max(WARY_SECONDS);
        }
        // A snap is a snap: whatever turn it was in the middle of is gone.
        animal.turn_rate = 0.0;
        // **A struck turtle on land goes into its shell**, whatever the blow
        // sent it to do: that is the whole of its answer to anything.
        if animal.species == Species::Turtle && !animal.afloat && animal.health > 0.0 {
            hoard::hide(animal);
        }
        let species = animal.species;
        let at = animal.at();
        let position = animal.position;
        self.drop_carried(dropped, at, position);

        // **The herd remembers where this happened.** Everything of the
        // same kind within sight of the blow -- the struck animal
        // included -- writes the place down, so it is the *meadow* that
        // empties and not one deer that learns. Before the death check
        // on purpose: a kill is the strongest reason of all to avoid the
        // spot, and the animal that could have remembered is about to
        // be removed. See `Animal::remember_danger` and `graze`.
        let here = (at.0, at.2);
        for other in &mut self.animals {
            if other.species != species {
                continue;
            }
            let (dx, dz) = (other.at().0 - at.0, other.at().2 - at.2);
            if dx * dx + dz * dz <= HERD_RADIUS * HERD_RADIUS {
                other.remember_danger(here);
            }
        }

        // **...and a young one's mother comes for whoever hit it**, if she is
        // one that fights: angry, as though she had been struck herself, which
        // sends her at the nearest person (`think_hunter`'s grudge). A doe is
        // not told anything here -- she was already told by the herd's memory
        // above, and what a doe does about it is run, with the fawn.
        if let Some(mother) = self.animals[index].mother {
            if let Some(mother) = self.animals.iter_mut().find(|a| a.id == mother) {
                let (dx, dz) = (mother.at().0 - at.0, mother.at().2 - at.2);
                if mother.fights() && dx * dx + dz * dz <= HERD_RADIUS * HERD_RADIUS {
                    mother.angry_for = mother.species.grudge_seconds();
                    mother.next_thought = 0.0;
                }
            }
        }

        if self.animals[index].health > 0.0 {
            return Struck::Hurt;
        }
        self.fell(index);
        Struck::Killed { species, at }
    }

    /// What every animal can see of its own kind, one entry per animal
    /// in the order they are stored.
    ///
    /// **Two different costs, split apart.** `alarm` has to be current
    /// for *every* animal on *every* tick -- `think` reads it before it
    /// even asks whether this is a tick it gets to think on, because a
    /// panic has to be noticed the instant it happens (see
    /// `Neighbours::alarm`). The other three -- herd centre, quarry,
    /// threat -- are read nowhere else: `think` returns before touching
    /// them unless `next_thought` says this animal's thought is due,
    /// which happens on one tick in about twenty (`THINK_INTERVAL` is a
    /// second; the server ticks a good deal faster than that). This used
    /// to compute all four for every animal on every tick regardless,
    /// which made the full O(n) neighbour scan -- not just the *n* of
    /// it, the *whole* inner loop, hunts-checks and all -- the price of
    /// a single alarm lookup, paid nineteen times out of twenty for
    /// nothing that was ever read. Gating the expensive three on the
    /// same condition `think` itself uses (computed here *before*
    /// `think` subtracts `dt` from `next_thought`, so the two agree
    /// exactly) turns most of a tick's cost from `O(animals^2)` into
    /// `O(animals * awake)`, where `awake` is the handful about to
    /// think.
    ///
    /// `alarm` still has to look at every animal to be current every
    /// tick -- but only ever against the ones that are actually
    /// fleeing, gathered once up front, which is the empty list on
    /// almost every ordinary tick and never more than the population.
    ///
    /// Still no spatial grid: `MAX_ANIMALS` is a hundred and twenty, the
    /// inner test is two subtractions and a compare, and a grid
    /// maintained every tick to save less time than it costs was never
    /// the fix -- doing the expensive part less *often* was. See
    /// `a_crowded_flock_only_pays_the_full_neighbour_scan_when_it_actually_thinks`.
    pub(super) fn survey(&self, dt: f32) -> (Vec<Neighbours>, u64) {
        // Gathered once rather than filtered out of the full population
        // inside every animal's own pass: on the ordinary tick where
        // nothing is fleeing this is empty, and the loop below costs one
        // pointer chase per animal instead of one per pair.
        let fleeing: Vec<(EntityId, Species, (f32, f32), f32)> = self
            .animals
            .iter()
            .filter(|a| a.mind == Mind::Flee && a.target.is_some())
            .map(|a| (a.id, a.species, (a.at().0, a.at().2), a.wants_yaw))
            .collect();

        let mut full_scans = 0u64;
        let mut seen = Vec::with_capacity(self.animals.len());
        for animal in &self.animals {
            let mut alarm: Option<(f32, f32)> = None;
            // **As far as it can hear one of its own go.** A bolting animal is
            // a running one, and a herd hears that through the trees and round
            // the rock the rest of it is grazing behind -- which is how a deer
            // that never saw you and could not have leaves with the one that
            // did. Never less than `ALARM_RADIUS`, for the animals whose
            // hearing is short because they are busy eating.
            //
            // **A herd of horses goes as one, stallion and all**: as far as
            // the stallion ranges, so a mare grazing at the edge of the herd
            // is off with the rest of it rather than left standing to be
            // walked up to.
            let alarm_reach = if animal.species == Species::Horse {
                STALLION_RANGE
            } else {
                animal.species.hearing().max(ALARM_RADIUS)
            };
            for &(id, species, (px, pz), heading) in &fleeing {
                if id == animal.id || species != animal.species {
                    continue;
                }
                let px = beside(self.wrap, (px, 0.0, pz), animal.at().0).0;
                let (dx, dz) = (px - animal.at().0, pz - animal.at().2);
                let distance_sq = dx * dx + dz * dz;
                if distance_sq <= alarm_reach * alarm_reach {
                    match alarm {
                        Some((_, best)) if best <= distance_sq => {}
                        _ => alarm = Some((heading, distance_sq)),
                    }
                }
            }

            // Exactly `think`'s own gate (`next_thought -= dt; if
            // next_thought > 0.0 { return }`), checked here before that
            // subtraction happens rather than after, so this predicts
            // precisely the tick on which `think` would have gone on to
            // read `centre`/`quarry`/`threat`/`company` -- not
            // approximately, since both read the same `dt` and nothing
            // between this call and that animal's own `think` call
            // touches its `next_thought`.
            let (centre, quarry, threat, company, packmate, leader, straggler) = if animal.next_thought <= dt {
                full_scans += 1;
                let mut sum = (0.0f32, 0.0f32);
                let mut count = 0usize;
                let mut quarry: Option<(EntityId, (f32, f32, f32), f32)> = None;
                let mut threat: Option<((f32, f32, f32), f32)> = None;
                let mut packmate: Option<(EntityId, (f32, f32, f32), f32)> = None;
                let mut leader: Option<(EntityId, Leader)> = None;
                let mut straggler: Option<((f32, f32), f32)> = None;
                let keeps_herd = animal.stallion && !animal.keep.is_some_and(|k| k.tame);
                let follows = matches!(animal.species.grouping(), Grouping::Herd | Grouping::Pack);
                // A fed wolf is not hunting, so it does not need to be
                // told where dinner is -- and, more to the point, the
                // deer beside it should be able to graze.
                let hungry = animal.fed_for <= 0.0;
                for other in &self.animals {
                    if other.id == animal.id {
                        continue;
                    }
                    let at = beside(self.wrap, other.at(), animal.at().0);
                    let (dx, dz) = (at.0 - animal.at().0, at.2 - animal.at().2);
                    let distance_sq = dx * dx + dz * dz;

                    // ---- something to eat, and something to run from ----
                    if hungry
                        && animal.species.hunts(other.species)
                        && distance_sq <= animal.species.awareness() * animal.species.awareness()
                    {
                        match quarry {
                            Some((_, _, best)) if best <= distance_sq => {}
                            _ => quarry = Some((other.id, at, distance_sq)),
                        }
                    }
                    // Prey notices a hunter at its *own* awareness rather
                    // than at the hunter's: a wolf that could be seen as
                    // far as it can see is a wolf that never gets near
                    // anything. And it only counts a hunter that is
                    // actually hunting.
                    //
                    // **...and a bird goes up off anything that means harm,
                    // hunting it or not.** Nothing here hunts a grouse or a
                    // gull, so until this a covey sat in the grass while a
                    // wolf walked through it -- and a bird that tells nobody
                    // anything is a bird that is scenery. A flock going up
                    // with no person near it is now something coming: a
                    // warning a player can read from across a valley, and
                    // one that costs a compare, because this loop already
                    // looks at every animal.
                    let flushes = animal.species.flies() && other.species.is_hostile();
                    // **A frog goes quiet for anything that means harm**, not
                    // only for what eats frogs: a wolf passing the marsh stops
                    // the chorus on that side as surely as a fox does, and
                    // further off than the frog would ever run from it
                    // (`woods::FROG_HUSHES_FOR`). That silence is the frog's
                    // whole worth alive -- a pond gone quiet in the dark with
                    // nobody near it is a wolf the player has not seen yet.
                    let hushes = animal.species == Species::Frog
                        && (other.species.is_hostile() || other.species.is_predator())
                        && distance_sq <= woods::FROG_HUSHES_FOR * woods::FROG_HUSHES_FOR;
                    if hushes
                        || ((other.species.hunts(animal.species) && other.fed_for <= 0.0) || flushes)
                            && distance_sq <= animal.species.awareness() * animal.species.awareness()
                    {
                        match threat {
                            Some((_, best)) if best <= distance_sq => {}
                            _ => threat = Some((at, distance_sq)),
                        }
                    }

                    if other.species != animal.species {
                        continue;
                    }
                    // The mare furthest out, for a stallion, if one is out
                    // past `STRAY` -- and not one somebody has tamed, which is
                    // no longer his.
                    if keeps_herd
                        && distance_sq > STRAY * STRAY
                        && distance_sq <= STALLION_RANGE * STALLION_RANGE
                        && !other.keep.is_some_and(|k| k.tame)
                        && other.ride.is_none()
                    {
                        match straggler {
                            Some((_, far)) if far >= distance_sq => {}
                            _ => straggler = Some(((at.0, at.2), distance_sq)),
                        }
                    }
                    if distance_sq <= HERD_RADIUS * HERD_RADIUS {
                        sum.0 += at.0;
                        sum.1 += at.2;
                        count += 1;
                        match packmate {
                            Some((_, _, best)) if best <= distance_sq => {}
                            _ => packmate = Some((other.id, at, distance_sq)),
                        }
                        if follows && other.id < animal.id && leader.is_none_or(|(best, _)| other.id < best) {
                            leader = Some((
                                other.id,
                                Leader {
                                    at,
                                    heading: other.wants_yaw,
                                    moving: other.mind == Mind::Wander,
                                },
                            ));
                        }
                    }
                }
                (
                    (count > 0).then(|| (sum.0 / count as f32, sum.1 / count as f32)),
                    quarry.map(|(id, at, _)| (id, at)),
                    threat.map(|(at, _)| at),
                    count,
                    packmate.map(|(id, at, _)| (id, at)),
                    leader.map(|(_, leader)| leader),
                    straggler.map(|(at, _)| at),
                )
            } else {
                (None, None, None, 0, None, None, None)
            };

            seen.push(Neighbours {
                centre,
                company,
                alarm: alarm.map(|(yaw, _)| yaw),
                quarry,
                threat,
                packmate,
                leader,
                straggler,
            });
        }
        (seen, full_scans)
    }

    /// Pushes apart any two animals standing in each other.
    ///
    /// **Two deer could occupy the same block, and they did.** Nothing in
    /// this file ever made one body take up room from another's point of
    /// view: `fits` asks the *world* whether an animal can be somewhere and
    /// has never heard of other animals, and the herd's `PERSONAL_SPACE` is a
    /// steering rule on a thought -- so an idle deer with six seconds to run
    /// on its next thought simply stood there while another walked into it
    /// and through it. Measured on
    /// `a_herd_left_alone_for_five_minutes_stays_together_and_never_stands_in_itself`:
    /// five deer, five minutes, closest approach four hundredths of a block.
    /// What a player saw was one animal drawn twice.
    ///
    /// **A position correction, not a force.** A repulsion added to the
    /// velocity is a spring, and a spring between five animals that are also
    /// steering toward each other is a herd that hums; moving the overlap out
    /// resolves it in the tick it happened and adds nothing to what the
    /// animal thinks it is doing. Each of the pair takes half, so neither is
    /// privileged by its position in the list.
    ///
    /// **`O(n*n)`, and that is the cheap part of this file.** The inner test
    /// is two subtractions and a compare -- the same argument `survey` makes
    /// for not keeping a spatial grid -- and it only ever touches animals
    /// with their feet on the ground: a bird in the air has the whole sky to
    /// be in and a fish already schools by steering, and neither wants a
    /// solid body.
    ///
    /// Nothing moves into a place `fits` refuses, so an animal in a doorway
    /// is crowded rather than shoved through the wall.
    pub(super) fn unstack(&mut self, world: &dyn BlockWorld) {
        for i in 0..self.animals.len() {
            for j in (i + 1)..self.animals.len() {
                let (a, b) = (&self.animals[i], &self.animals[j]);
                // A fish schools by steering and a bird in the air has the
                // whole sky; neither wants a solid body. Everything with its
                // feet on something does -- and the test is "is it flying"
                // rather than `on_ground`, because an animal half way up a
                // step is off the ground for a tick and a body that stops
                // being solid while it scrambles is a body two others walk
                // into.
                let airborne = |x: &Animal| x.species.flies() && !x.on_ground;
                if a.species.swims() || b.species.swims() || airborne(a) || airborne(b) {
                    continue;
                }
                // Feet in the same column are not contact across floors;
                // the footprint is the same growing box that fits() walks.
                let (af, bf) = (a.frame(), b.frame());
                if a.position.1 + f64::from(af.height) <= b.position.1 || b.position.1 + f64::from(bf.height) <= a.position.1 { continue; }
                let want = (af.width + bf.width) * 0.5;
                let dx = self.wrap.near(b.position.0, Row::of(b.position.2), a.position.0) - a.position.0;
                let dz = b.position.2 - a.position.2;
                let gap = (dx * dx + dz * dz).sqrt() as f32;
                if gap >= want {
                    continue;
                }
                // Exactly on top of each other: no line to push along, so one
                // is nudged along its own nose and the pair sort themselves
                // out on the next tick. It happens when two are spawned on
                // one spot and essentially never otherwise.
                let (ux, uz) = if gap > 1e-4 {
                    (dx / f64::from(gap), dz / f64::from(gap))
                } else {
                    let (sin, cos) = self.animals[i].yaw.sin_cos();
                    (f64::from(cos), f64::from(sin))
                };
                let push = f64::from((want - gap) * 0.5);
                let apart = [(i, -push), (j, push)];
                for (index, by) in apart {
                    let animal = &self.animals[index];
                    let moved = (
                        animal.position.0 + ux * by,
                        animal.position.1,
                        animal.position.2 + uz * by,
                    );
                    if fits(world, moved, animal.frame()) {
                        self.animals[index].position = moved;
                        // The reins otherwise put the ridden horse back
                        // inside its neighbour on the next tick.
                        if let Some(ride) = self.animals[index].ride.as_mut() {
                            ride.body.x = moved.0;
                            ride.body.z = moved.2;
                        }
                    }
                }
            }
        }
    }

    /// Applies what the hunters landed on the hunted.
    ///
    /// After the loop rather than inside it, because the animal being
    /// bitten is in the same list as the one biting -- see `Bite`.
    ///
    /// **What dies here leaves nothing.** A deer a wolf pulled down is a
    /// deer the wolf is eating, and dropping its meat and hide on the
    /// ground would mean the best way to hunt in this world is to follow
    /// a pack about and rob it. That is a fine mechanic and it is not
    /// this one: what the player gets out of the ecosystem is that the
    /// world has one, and what the wolf gets is four minutes of not
    /// being hungry.
    pub(super) fn settle_bites(&mut self, bites: Vec<Bite>) {
        for bite in bites {
            let Some(index) = self.animals.iter().position(|a| a.id == bite.at) else {
                continue; // already eaten by something else this tick
            };
            let animal = &mut self.animals[index];
            animal.health -= bite.damage;
            animal.hurt_for = HURT_SECONDS;
            if animal.health > 0.0 {
                // Bolt, and *keep* bolting: prey that stood still after
                // the first bite would be prey that dies to one wolf
                // standing next to it.
                let from = beside(self.wrap, bite.from, animal.at().0);
                let (ax, az) = (
                    animal.at().0 - from.0,
                    animal.at().2 - bite.from.2,
                );
                if ax != 0.0 || az != 0.0 {
                    animal.wants_yaw = az.atan2(ax);
                    animal.yaw = animal.wants_yaw;
                    animal.turn_rate = 0.0;
                }
                animal.mind = Mind::Flee;
                animal.next_thought = FLEE_SECONDS;
                // A wolf's teeth are a reason to graze elsewhere, the
                // same as a spear is. Only the bitten animal, not its
                // herd: the herd saw the wolf, and the wolf moves on.
                animal.remember_danger((animal.at().0, animal.at().2));
                continue;
            }
            // The predator eats the body, not its tack. Clients still need
            // the removal event even though no carcass is laid.
            let mut victim = self.animals.remove(index);
            self.unlink(&victim);
            let prey = victim.species;
            shed_the_tack(&mut victim, &mut self.spilled);
            self.deaths.push(victim.id);
            let hunter = self.find(bite.by).map(|a| a.species);
            self.killed += 1;
            // **A fox carries its kill away** rather than eating it where it
            // fell (`Species::Fox`): the body goes off in its jaws, and comes
            // back to the ground only if somebody stops it on the way.
            if let Some(fox) = self.animals.iter_mut().find(|a| a.id == bite.by && a.species == Species::Fox) {
                fox.carrying = Some(woods::Carried::Kill(prey));
            }
            // Everything that was hunting it stops, and whatever was
            // near enough to have made the kill is fed. Fed by proximity
            // rather than by whose bite landed last, because a pack eats
            // together -- and because otherwise two of three wolves stay
            // hungry and immediately start on the next deer.
            let at = bite.from;
            for other in &mut self.animals {
                if other.quarry == Some(bite.at) {
                    other.quarry = None;
                }
                let near = beside(self.wrap, at, other.at().0);
                let (dx, dz) = (other.at().0 - near.0, other.at().2 - near.2);
                if Some(other.species) == hunter && dx * dx + dz * dz <= HERD_RADIUS * HERD_RADIUS {
                    other.fed_for = other.species.fed_seconds();
                    other.mind = Mind::Idle;
                    other.next_thought = 1.0;
                }
            }
        }
    }

    /// Applies what the world did to an animal this tick -- a fall, a
    /// fire, a held breath -- through the same path a mod's `hurt` call
    /// uses. After the loop for the reason `settle_bites` is: `hurt`
    /// needs `&mut self` and the loop that found these is holding `&mut
    /// Animal` borrowed out of it.
    pub(super) fn settle_hazards(&mut self, hazards: Vec<(EntityId, f32)>) {
        for (id, amount) in hazards {
            // **The death is kept, not thrown away.** `hurt` answers with
            // it so that whoever dealt the damage can lay the body -- a mod
            // does, a spear does -- and this was the one caller that
            // dropped the answer, so a deer run off a cliff or into a fire
            // simply stopped existing. See `take_fallen`.
            //
            // ...and now it is the *fall* that keeps it: `hurt` starts the body
            // going down (`fell`), and `settle_the_falling` hands the death on
            // from where it came to rest. Pushing it here as well was a second
            // carcass.
            let _ = self.hurt(id, amount);
        }
    }

    /// Forgets anything nobody is near.
    ///
    /// The counterpart of the spawner, and the reason the world does not
    /// fill up behind a walking player. Comfortably past the interest
    /// radius, so nothing is despawned while somebody can still see it --
    /// an animal that pops out of existence at the edge of vision is
    /// worse than one that was never there.
    pub(super) fn forget_the_distant(&mut self, players: &[(primitive_shared::protocol::PlayerId, (f32, f32, f32))]) {
        if self.animals.is_empty() {
            return;
        }
        // **The rule, written down: a wild animal nobody is near is forgotten;
        // a kept one is parked.** "Kept" is anything with a `Keeping` -- fed
        // once, tamed, penned, or born to a kept mother -- and a parked animal
        // is saved with the world (`save_herd`) and comes back when somebody
        // does (`unpark`). A wild deer eighty blocks off is still simply let
        // go: the meadow makes another, and saving every animal ever seen
        // would be a save file that grows as the player explores.
        let day = self.calendar.unwrap_or(0.0);
        let far = |a: &Animal| {
            let at = a.at();
            !players.iter().any(|&(_, p)| (p.0 - at.0).hypot(p.2 - at.2) <= DESPAWN_DISTANCE)
        };
        // Taken apart only when there is somebody to park: this runs every
        // tick, and a world with no flock in it should not pay for one.
        let (kept, wild): (Vec<Animal>, Vec<Animal>) = if self.animals.iter().any(|a| a.keep.is_some() && far(a)) {
            std::mem::take(&mut self.animals).into_iter().partition(|a| a.keep.is_some())
        } else {
            (Vec::new(), std::mem::take(&mut self.animals))
        };
        self.animals = wild;
        for animal in kept {
            let at = animal.at();
            let near = players
                .iter()
                .any(|&(_, p)| (p.0 - at.0).hypot(p.2 - at.2) <= DESPAWN_DISTANCE);
            if near {
                self.animals.push(animal);
            } else {
                self.deaths.push(animal.id);
                self.parked.push((animal, day));
            }
        }
        if self.animals.is_empty() {
            return;
        }
        let before = self.animals.len();
        // Nobody online: everything goes. A world ticking over with no
        // players in it should not be simulating a herd.
        if players.is_empty() {
            self.deaths.extend(self.animals.iter().map(|a| a.id));
            self.animals.clear();
            self.despawned += before as u64;
            return;
        }
        let deaths = &mut self.deaths;
        self.animals.retain(|animal| {
            // Kept animals were sorted out above, and are all near somebody.
            if animal.keep.is_some() {
                return true;
            }
            // A fish is forgotten nearer, because it is born nearer
            // (`FISH_SPAWN_MAX`) and seen nearer: the underwater fog closes
            // at eighteen blocks, so a school sixty blocks off is a school
            // nobody can see from anywhere they could be.
            let limit = if animal.species.swims() {
                FISH_DESPAWN_DISTANCE
            } else {
                DESPAWN_DISTANCE
            };
            let limit_sq = limit * limit;
            let kept = players.iter().any(|&(_, at)| {
                let (dx, dz) = (animal.at().0 - at.0, animal.at().2 - at.2);
                dx * dx + dz * dz <= limit_sq
            });
            if !kept {
                deaths.push(animal.id);
            }
            kept
        });
        self.despawned += (before - self.animals.len()) as u64;
    }

    /// Tries to put something new in the world near somebody.
    /// One species, drawn against `Species::spawn_weight`.
    ///
    /// A ladder of thresholds rather than a shuffled bag: four species
    /// and one roll, which is as much machinery as a weighted pick of
    /// this size is worth. `None` only if every weight is zero, which no
    /// table this code ships has -- but a plugin could, and a zero total
    /// must be "nothing spawns" rather than a division by it.
    ///
    /// **Drawn among the animals that live in `biome` and no others**
    /// (`Species::lives_in`). The other way -- draw from all ten, and give
    /// up when the answer does not live here -- is how the bear is kept to
    /// the woods (`needs_trees`), and it is cheap only because the bear is
    /// one in twenty. Across two countries it throws away a third of every
    /// meadow's attempts on lions and zebra and most of a savanna's on deer
    /// and sheep, so the country with fewer species of its own would fill at
    /// a fraction of the other's rate, for a reason no player could see.
    ///
    /// The draw is one roll either way, so a meadow's sequence is the one it
    /// always was: its animals and their weights are exactly the old table.
    pub(super) fn pick_species(&mut self, night: bool, biome: primitive_shared::worldgen::Biome) -> Option<Species> {
        // The land's animals only: a fish "lives" in every biome that has
        // water in it, and drawn here it would be a school spawned on turf.
        // Not the gull either: it lives on a beach, and a beach can have turf
        // on it, but it arrives from `populate_shore` or not at all.
        // Nor the water's three, which come from the bank (`woods::populate_banks`).
        // ...and nothing that is underground for the winter
        // (`Species::sleeps_through_winter`).
        let winter = self.season == primitive_shared::season::Season::Winter;
        let here = |species: &&Species| {
            !species.swims()
                && !species.soars()
                && !woods::from_the_bank(**species)
                && species.lives_in(biome)
                && !(winter && species.sleeps_through_winter())
        };
        let total: u32 = Species::ALL.iter().filter(here).map(|s| s.spawn_weight_in(night, biome)).sum();
        if total == 0 {
            return None;
        }
        let mut roll = self.rng.range(0.0, total as f32);
        let mut last = None;
        for &species in Species::ALL.iter().filter(here) {
            roll -= species.spawn_weight_in(night, biome) as f32;
            last = Some(species);
            if roll <= 0.0 {
                return Some(species);
            }
        }
        last
    }

    pub(super) fn populate(
        &mut self,
        world: &dyn BlockWorld,
        players: &[(primitive_shared::protocol::PlayerId, (f32, f32, f32))],
        night: bool,
    ) {
        // The land's animals against the land's cap: a school in the river
        // beside the meadow is not a deer the meadow has already had.
        // Neither the sea's nor the shore's: a flock of gulls over the beach
        // is counted against its own allowance (`populate_shore`), and must
        // not use up the three a player meets in the meadow behind it.
        // ...and never the kept: a flock in a pen is not the meadow's three
        // (`MAX_KEPT`).
        let on_land = self
            .animals
            .iter()
            .filter(|a| !a.species.swims() && !a.species.soars() && !is_kept(a))
            .count();
        if players.is_empty() || on_land >= MAX_ANIMALS {
            return;
        }
        let cap = (players.len() * MAX_ANIMALS_PER_PLAYER).min(MAX_ANIMALS);
        if on_land >= cap {
            return;
        }
        let Some(&(_, origin)) = self.rng.pick(players) else {
            return;
        };

        // One attempt per call, not a loop until it succeeds. A loop is
        // what turns a spawner into a hang the first time somebody
        // stands in a place where nothing can spawn -- the middle of an
        // ocean, the bottom of a mine -- and the cost of failing is
        // simply that the world fills up a little more slowly there,
        // which is also the truth about those places.
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(SPAWN_MIN, SPAWN_MAX);
        let x = origin.0 + angle.cos() * distance;
        let z = origin.2 + angle.sin() * distance;

        let Some(ground) = surface_under(world, x, origin.1 + 16.0, z) else {
            return;
        };
        // Grass, or the shore's own sand: an animal standing on a rock
        // face, in a desert or on a cave floor is one that came from
        // nowhere. `can_grow_on` is asked with a tuft, because "would a
        // plant grow here" is exactly the question -- and it is one function
        // rather than a second list of what counts as pasture.
        //
        // **Asked twice, cheaply then properly.** Which floors count depends
        // on the species (`spawn_ground`), and the species is not picked
        // until the country is known a dozen lines below; so this first ask
        // is "could *anything* stand here", which throws out the rock face
        // and the cave without doing the work, and the species' own answer
        // comes after it.
        let Some(under) = world.block(x.floor() as i32, ground - 1, z.floor() as i32) else {
            return;
        };
        if !Species::ALL.iter().any(|&species| spawn_ground(species, under)) {
            return;
        }

        // **Which country this is**, asked of the world's generator rather
        // than read off the ground: a savanna's turf is a meadow's turf (see
        // `Species::lives_in`, and `BlockWorld::biome` for a world that
        // cannot say).
        let country = |x: f32, z: f32| world.biome(x.floor() as i32, z.floor() as i32).unwrap_or(UNKNOWN_COUNTRY);
        let Some(species) = self.pick_species(night, country(x, z)) else {
            return;
        };
        // **A bear belongs in the woods.** Asked of the world rather
        // than of the generator, because this file has a `BlockWorld`
        // and nothing else -- and because a wood a player planted is a
        // wood. See `Species::needs_trees`.
        if !spawn_ground(species, under) {
            return;
        }
        if species.needs_trees() && !wooded(world, x, ground, z) {
            return;
        }
        // Room to stand up in. An animal spawned into a one-block gap is
        // an animal wedged in the ceiling.
        if !fits(world, (f64::from(x), f64::from(ground as f32), f64::from(z)), species) {
            return;
        }
        // **A bear in winter is a bear in its den**: under a roof of rock or
        // roots and asleep (`woods::hibernate`), or nowhere. A winter wood has
        // no bears walking in it, and a cave mouth in winter is the one place
        // a player should look twice before going in.
        let denning = species == Species::Bear && self.season == primitive_shared::season::Season::Winter;
        if denning && !roofed(world, (x, ground as f32, z)) {
            return;
        }
        self.spawn(species, (x, ground as f32, z));
        if denning {
            if let Some(bear) = self.animals.last_mut() {
                bear.denned = true;
                bear.attitude = primitive_shared::protocol::Attitude::Resting;
                bear.home = Some((x, z));
            }
            return;
        }

        // **The rest of the group.** Everything these animals do
        // together -- a herd that bolts as one, a pack that will not
        // come in until there are two of them -- needs there to *be* a
        // group, and one spawn at a time from a random bearing is how
        // you get a world of solitary deer with herd code behind them.
        //
        // The companions are placed around the first one and each is
        // checked exactly as it was: same ground, same headroom, same
        // caps. A spot that will not take one is simply skipped, so a
        // group at the edge of a wood comes out as however many of it
        // fit in the wood.
        //
        // **Whole, against the hard cap only.** The per-player allowance was
        // checked before every companion, so no group was ever larger than
        // three and a wolf pack was always a pair. It is checked once, above,
        // for whether a group may *start*; the group is then what it is
        // (`animals::MAX_GROUP`), and nothing more arrives until the player's
        // allowance is free again. One herd is one meeting.
        let (low, high) = primitive_shared::animals::group_size(species);
        let wanted = low + self.rng.below(high - low + 1);
        // The last of a herd of horses to arrive is its stallion: see
        // `Animal::stallion`. Marked when the loop is done, however it ends.
        let mut last = None;
        for _ in 1..wanted {
            if self.animals.iter().filter(|a| !is_kept(a)).count() >= MAX_ANIMALS {
                break;
            }
            let bearing = self.rng.range(0.0, std::f32::consts::TAU);
            let spread = self.rng.range(1.5, GROUP_SPREAD);
            let (cx, cz) = (x + bearing.cos() * spread, z + bearing.sin() * spread);
            let Some(ground) = surface_under(world, cx, origin.1 + 16.0, cz) else {
                continue;
            };
            let Some(under) = world.block(cx.floor() as i32, ground - 1, cz.floor() as i32) else {
                continue;
            };
            // ...and the same country: a herd of zebra spawned on the edge
            // of the savanna stops at the edge, rather than putting its last
            // animal among the deer a few blocks over the line.
            if !spawn_ground(species, under)
                || !species.lives_in(country(cx, cz))
                || !fits(world, (f64::from(cx), f64::from(ground as f32), f64::from(cz)), species)
            {
                continue;
            }
            last = self.spawn(species, (cx, ground as f32, cz)).or(last);
        }
        if species == Species::Horse {
            if let Some(stallion) = last.and_then(|id| self.animals.iter_mut().find(|a| a.id == id)) {
                stallion.stallion = true;
            }
        }
        // **A flock in the breeding months has a nest**: a scrape where the
        // first of it arrived, and the first two of it a pair that takes turns
        // on it (`ostrich`). Laid through an edit like a beaver's stick, so the
        // tick loop writes it (`Edit::Nest`).
        if species == Species::Ostrich
            && matches!(self.season, primitive_shared::season::Season::Spring | primitive_shared::season::Season::Summer)
            && self.rng.chance(OSTRICH_NESTS)
        {
            let cell = (x.floor() as i32, ground, z.floor() as i32);
            if world.block(cell.0, cell.1, cell.2) == Some(primitive_shared::types::BLOCK_AIR) {
                let (low, high) = ostrich::CLUTCH;
                let eggs = low + self.rng.below(u32::from(high - low) + 1) as u8;
                self.edits.push(woods::Edit::Nest(cell, eggs));
                let pair: Vec<EntityId> =
                    self.animals.iter().rev().filter(|a| a.species == Species::Ostrich).take(2).map(|a| a.id).collect();
                for (k, id) in pair.into_iter().enumerate() {
                    if let Some(bird) = self.animals.iter_mut().find(|a| a.id == id) {
                        bird.nest = Some(ostrich::Watch { nest: cell, by_day: k == 0 });
                    }
                }
            }
        }
    }

    /// Tries to put a school -- or a cod -- in the water near somebody.
    ///
    /// **`populate` for the sea, and every rule of that one turned round.**
    /// Not on grass but in liquid, and in liquid *deep enough for the kind*
    /// (`needs_depth`), because a school in a puddle is a school lying on the
    /// bottom of one. Nearer the player (`FISH_SPAWN_MIN`..`FISH_SPAWN_MAX`),
    /// because what can be seen under water ends at the fog. At any depth in
    /// the column rather than on its floor, and the cod in the bottom third
    /// of it. Against the sea's own cap. And a group placed round the first
    /// is checked exactly as the first was, so a school at the edge of a
    /// pond is however many of it fit in the pond.
    ///
    /// **Asked of the blocks, not of the generator**, for the bear's reason:
    /// a pond a player dug and flooded is water, and fish in it are right.
    /// What the generator is asked is only which sea this is
    /// (`BlockWorld::biome`), because a cod belongs to the open ocean and a
    /// deep lake is not one.
    pub(super) fn populate_water(
        &mut self,
        world: &dyn BlockWorld,
        players: &[(primitive_shared::protocol::PlayerId, (f32, f32, f32))],
    ) {
        if players.is_empty() {
            return;
        }
        let cap = (players.len() * MAX_FISH_PER_PLAYER).min(MAX_FISH);
        let swimming = |animals: &[Animal]| animals.iter().filter(|a| a.species.swims()).count();
        if swimming(&self.animals) >= cap {
            return;
        }
        let Some(&(_, origin)) = self.rng.pick(players) else {
            return;
        };
        // **A few looks for water, not one.** Land animals take one attempt
        // per call because nearly everywhere a player stands is land; water
        // is the rarer thing, and a pond fifteen blocks across inside a ring
        // of thirty-six fills one attempt in thirty -- a pond that is empty
        // for six minutes after a player sits down beside it. A failed look
        // is at most forty-eight block reads straight down, so four of them
        // every `SPAWN_INTERVAL` is nothing a desert notices.
        let found = (0..WATER_LOOKS).find_map(|_| {
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let distance = self.rng.range(FISH_SPAWN_MIN, FISH_SPAWN_MAX);
            let x = origin.0 + angle.cos() * distance;
            let z = origin.2 + angle.sin() * distance;
            water_surface_under(world, x, origin.1 + 16.0, z).map(|cell| (x, z, cell))
        });
        let Some((x, z, surface_cell)) = found else {
            return;
        };
        let Some((floor, surface)) = water_column(world, x, surface_cell as f32 + 0.5, z) else {
            return;
        };
        let country = world.biome(x.floor() as i32, z.floor() as i32).unwrap_or(UNKNOWN_COUNTRY);
        let Some(species) = self.pick_swimmer(country, surface - floor) else {
            return;
        };
        let (low, high) = primitive_shared::animals::group_size(species);
        let wanted = low + self.rng.below(high - low + 1);
        for i in 0..wanted {
            if swimming(&self.animals) >= cap {
                return;
            }
            let (cx, cz) = if i == 0 {
                (x, z)
            } else {
                let bearing = self.rng.range(0.0, std::f32::consts::TAU);
                let spread = self.rng.range(0.8, SCHOOL_SPREAD);
                (x + bearing.cos() * spread, z + bearing.sin() * spread)
            };
            let Some((floor, surface)) = water_column(world, cx, surface_cell as f32 + 0.5, cz) else {
                continue;
            };
            if surface - floor < needs_depth(species) {
                continue;
            }
            let (bottom, top) = swimming_band(species, floor, surface);
            if top < bottom {
                continue;
            }
            let y = self.rng.range(bottom, top);
            let at = (cx, y, cz);
            if !fits(world, primitive_shared::geometry::wide(at), species) || !in_water(world, primitive_shared::geometry::wide(at), species) {
                continue;
            }
            self.spawn(species, at);
        }
    }

    /// One swimmer, drawn against `Species::spawn_weight` among the kinds
    /// that live in this water and fit in this depth of it.
    pub(super) fn pick_swimmer(&mut self, biome: primitive_shared::worldgen::Biome, depth: f32) -> Option<Species> {
        let here = |species: &&Species| species.swims() && species.lives_in(biome) && needs_depth(**species) <= depth;
        let total: u32 = Species::ALL.iter().filter(here).map(|s| s.spawn_weight(false)).sum();
        if total == 0 {
            return None;
        }
        let mut roll = self.rng.range(0.0, total as f32);
        let mut last = None;
        for &species in Species::ALL.iter().filter(here) {
            roll -= species.spawn_weight(false) as f32;
            last = Some(species);
            if roll <= 0.0 {
                return Some(species);
            }
        }
        last
    }

    /// Puts a flock of gulls over the coast near somebody, if there is coast
    /// near anybody.
    ///
    /// **The coast is found by asking the generator at fixed bearings before
    /// anything is drawn**, and the three shapes weighed were these. Rolling
    /// a spot and checking it, as `populate` does, spends random draws on
    /// every player everywhere -- and a meadow's seeded animals would then do
    /// something different because gulls exist, for a reason no test about
    /// deer could name. Reading the blocks for sand and sea is the bear's way
    /// (`wooded`) and fails here: a beach's sand is a desert's sand, and a
    /// lake is water. The biome at `COAST_BEARINGS` bearings is sixteen noise
    /// lookups, no block read, and no draw at all unless one of them is
    /// coast.
    ///
    /// Then one attempt, as `populate` makes: over the water a flock arrives
    /// soaring, `SOAR_HEIGHT` up; on the shore it arrives standing, never in
    /// a canopy. Against its own allowance (`MAX_SEABIRDS_PER_PLAYER`) and the
    /// land's hard ceiling.
    pub(super) fn populate_shore(
        &mut self,
        world: &dyn BlockWorld,
        players: &[(PlayerId, (f32, f32, f32))],
        night: bool,
    ) {
        let wild = |animals: &[Animal]| animals.iter().filter(|a| !is_kept(a)).count();
        if players.is_empty() || wild(&self.animals) >= MAX_ANIMALS {
            return;
        }
        let Some(species) = Species::ALL.iter().copied().find(|s| s.soars()) else {
            return;
        };
        let cap = (players.len() * MAX_SEABIRDS_PER_PLAYER).min(MAX_ANIMALS);
        let soaring = |animals: &[Animal]| animals.iter().filter(|a| a.species.soars()).count();
        if soaring(&self.animals) >= cap {
            return;
        }
        let mut coast: Vec<(f32, f32, f32)> = Vec::new();
        for &(_, at) in players {
            for bearing in 0..COAST_BEARINGS {
                let angle = bearing as f32 / COAST_BEARINGS as f32 * std::f32::consts::TAU;
                for distance in [SPAWN_MIN, SPAWN_MAX] {
                    let (x, z) = (at.0 + angle.cos() * distance, at.2 + angle.sin() * distance);
                    if world
                        .biome(x.floor() as i32, z.floor() as i32)
                        .is_some_and(|biome| species.lives_in(biome))
                    {
                        coast.push((x, z, at.1));
                    }
                }
            }
        }
        if coast.is_empty() {
            return;
        }
        // Fewer arrive after dark (`Species::spawn_weight`), out of the
        // gull's own table of four.
        if !self.rng.chance(species.spawn_weight(night) as f32 / 4.0) {
            return;
        }
        let Some(&(bx, bz, from_y)) = self.rng.pick(&coast) else {
            return;
        };
        let (x, z) = (bx + self.rng.range(-6.0, 6.0), bz + self.rng.range(-6.0, 6.0));
        let Some(floor) = sea_or_ground_under(world, x, from_y + 24.0, z) else {
            return;
        };
        let Some(under) = world.block(x.floor() as i32, floor - 1, z.floor() as i32) else {
            return;
        };
        if !species.lives_in(world.biome(x.floor() as i32, z.floor() as i32).unwrap_or(UNKNOWN_COUNTRY))
            || primitive_shared::types::is_leafy(under)
        {
            return;
        }
        let over_the_sea = is_liquid(under);
        let (low, high) = primitive_shared::animals::group_size(species);
        let wanted = low + self.rng.below(high - low + 1);
        for i in 0..wanted {
            if soaring(&self.animals) >= cap || wild(&self.animals) >= MAX_ANIMALS {
                return;
            }
            let (cx, cz) = if i == 0 {
                (x, z)
            } else {
                let bearing = self.rng.range(0.0, std::f32::consts::TAU);
                let spread = self.rng.range(1.5, GROUP_SPREAD);
                (x + bearing.cos() * spread, z + bearing.sin() * spread)
            };
            let Some(floor) = sea_or_ground_under(world, cx, from_y + 24.0, cz) else {
                continue;
            };
            let y = if over_the_sea { floor as f32 + SOAR_HEIGHT } else { floor as f32 };
            if !fits(world, (f64::from(cx), f64::from(y), f64::from(cz)), species) {
                continue;
            }
            if self.spawn(species, (cx, y, cz)).is_some() {
                if let Some(gull) = self.animals.last_mut() {
                    // One shore for the flock, so it circles and lands as one.
                    gull.home = Some((x, z));
                    if over_the_sea {
                        gull.mind = Mind::Soar;
                        gull.bound_for = Some((x, z));
                    }
                }
            }
        }
    }

    #[cfg(test)]
    /// The same, mutable, **for tests only**.
    ///
    /// Nothing in the game moves an animal by hand -- that is what
    /// `step` is for -- but a test that wants a hare *here* rather than
    /// wherever two seconds of wandering put it has no other way to say
    /// so, and a fixture that strikes at where the animal used to be is
    /// a test that fails for a reason nobody can read.
    #[cfg(test)]
    pub fn find_mut_for_test(&mut self, id: EntityId) -> Option<&mut Animal> {
        self.animals.iter_mut().find(|a| a.id == id)
    }

    /// One animal by id, read-only.
    ///
    /// Only tests asked, once: everything in the game that wanted an animal
    /// wanted to change it. The young are the first thing that reads one by
    /// id -- a mother, a newborn's parent -- so it is no longer test-only.
    pub(super) fn find(&self, id: EntityId) -> Option<&Animal> {
        self.animals.iter().find(|a| a.id == id)
    }
}
