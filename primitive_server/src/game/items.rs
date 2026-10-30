//! What things are, and what can be made: `g.items()` reads the game's own
//! tables about an item, `g.recipes()` switches recipes off and on.
//!
//! **Read from the tables the game decides by, never copied.** A weight
//! is `types::block_weight`, the number a fall is charged by; a food value
//! is `food::nutrition`, the number the stomach is filled by. A rule that
//! asks "how heavy is this" gets the answer the body will feel, and the day
//! a row changes the rule changes with it.

use std::sync::Arc;

use primitive_shared::blocks::{self, Tier};
use primitive_shared::crafting::{Recipe, RECIPES};
use primitive_shared::types::{self, BlockId};

use super::{rules, What};
use crate::Context;

/// The tables about things. From `g.items()`.
pub struct Items;

impl Items {
    /// Всё о предмете по имени. / One thing's facts, by name: `g.items().get("stone")`.
    /// `None` -- said on the console -- for a name nobody knows.
    pub fn get(&self, item: impl What) -> Option<Item> {
        item.resolve().map(Item)
    }
}

/// One kind of thing, and what the game's tables say about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item(pub BlockId);

impl Item {
    fn def(self) -> &'static blocks::BlockDef {
        blocks::definition(self.0)
    }

    /// Имя для правил: `"stone"`. / Its name in `ALL_BLOCK_IDS`.
    pub fn name(self) -> &'static str {
        types::block_name(self.0)
    }

    /// Имя по-английски, как в `blocks.rs`. / Its English name, as the block table has it.
    ///
    /// **The Russian name is the client's**, in `ui::names`, because the
    /// server never draws a word and four languages of names would be four
    /// columns compiled into a binary that prints none of them
    /// (`ui::names`' own note). A rule that wants to *say* the name to a
    /// player says it on the client: `crate::game::item_name("stone")` in
    /// `my_client.rs` answers in the player's language.
    pub fn name_en(self) -> &'static str {
        self.def().name
    }

    /// Вес одной штуки, кг. / What one weighs, in kilograms -- what a fall is charged by.
    pub fn weight(self) -> f32 {
        types::block_weight(self.0)
    }

    /// Сколько сытости даёт; `None` — не еда. / How much it feeds, fresh; `None` if it is not food.
    pub fn food_value(self) -> Option<f32> {
        primitive_shared::food::nutrition(self.0)
    }

    /// Еда ли. / Whether it can be eaten.
    pub fn is_food(self) -> bool {
        primitive_shared::food::is_food(self.0)
    }

    /// Сколько ударов выдержит инструмент; `None` — не инструмент. / How many swings a tool survives.
    pub fn durability(self) -> Option<u32> {
        self.def().durability
    }

    /// Инструмент ли. / Whether it is a tool.
    pub fn is_tool(self) -> bool {
        self.def().tool.is_some()
    }

    /// Ступень инструмента: `"hand"`, `"stone"`, `"flint"`, `"copper"`, `"bronze"`, `"iron"`.
    /// / The tool's tier; `"hand"` for anything that is not a tool.
    pub fn tier(self) -> &'static str {
        tier_name(self.def().tool.unwrap_or(Tier::Hand))
    }

    /// Кирка ли (работает по камню). / Whether it is a pick: a tool for rock.
    pub fn is_pickaxe(self) -> bool {
        self.is_tool() && self.def().work == blocks::Work::Stone
    }

    /// Топор ли (валит деревья). / Whether it is an axe: a tool for standing timber.
    pub fn is_axe(self) -> bool {
        self.is_tool() && self.def().work == blocks::Work::Wood
    }

    /// Сколько влезает в одну ячейку. / How many fit in one slot.
    pub fn stack(self) -> u32 {
        self.def().stack
    }

    /// Можно ли поставить. / Whether it can be put down as a block.
    pub fn is_placeable(self) -> bool {
        types::is_placeable(self.0)
    }
}

fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Hand => "hand",
        Tier::Stone => "stone",
        Tier::Flint => "flint",
        Tier::Copper => "copper",
        Tier::Bronze => "bronze",
        Tier::Iron => "iron",
    }
}

// ------------------------------------------------------------ recipes

/// The recipes. From `g.recipes()`.
///
/// ## Switching one off, and why the book still shows it
///
/// A recipe switched off is refused **on the server, where every craft is
/// decided** (`craft_for`), with the words it was switched off with, in
/// the banner like any refusal. The client's book is not told: the book is
/// drawn from the recipe table compiled into the client
/// (`crafting::RECIPES`), and there is no message for "the server's table
/// is shorter than yours". So the row is still there and still clickable,
/// and the click is answered with the reason -- which is the same thing a
/// player already sees for a recipe they are standing in the wrong place
/// for. Hiding it would need a message on the wire and a filter in two
/// screens; the refusal needs neither and cannot be got round.
pub struct Recipes<'a> {
    pub(super) ctx: &'a Arc<Context>,
}

/// One recipe, as the table has it.
#[derive(Debug, Clone, Copy)]
pub struct RecipeInfo {
    recipe: &'static Recipe,
}

impl RecipeInfo {
    /// Имя рецепта: `"planks"`. / Its name in the table.
    pub fn name(self) -> &'static str {
        self.recipe.name
    }

    /// Что нужно: `[("log", 1)]`. / What it takes, by name and count.
    pub fn inputs(self) -> Vec<(&'static str, u32)> {
        self.recipe.inputs.iter().map(|&(id, n)| (types::block_name(id), n)).collect()
    }

    /// Что выходит: `("planks", 4)`. / What comes out, by name and count.
    pub fn output(self) -> (&'static str, u32) {
        (types::block_name(self.recipe.output.0), self.recipe.output.1)
    }

    /// Где делается: `"hands"`, `"heat"`, `"kiln"`, ... / Where it is made:
    /// the `crafting::Station` it names, in lower case.
    pub fn station(self) -> String {
        // `Debug` rather than a second table of names: the variant is the
        // name, and a station added tomorrow has one here without an edit.
        format!("{:?}", self.recipe.station).to_ascii_lowercase()
    }
}

impl Recipes<'_> {
    /// Рецепт по имени. / One recipe by name, if the table has one: `g.recipes().get("planks")`.
    pub fn get(&self, name: &str) -> Option<RecipeInfo> {
        let found = RECIPES.iter().find(|r| r.name.eq_ignore_ascii_case(name.trim()));
        if found.is_none() {
            rules::complain_once(
                &format!("recipe {name}"),
                &format!("there is no recipe called \"{name}\" -- the names are in primitive_shared/src/craft/crafting/, one file a station"),
            );
        }
        found.map(|recipe| RecipeInfo { recipe })
    }

    /// Все рецепты, что дают этот предмет. / Every recipe that makes this thing.
    ///
    /// Never a retired row (`crafting::is_retired`): asked how a log is
    /// got, this used to answer with six beams nobody can make.
    pub fn making(&self, item: impl What) -> Vec<RecipeInfo> {
        let Some(id) = item.resolve() else { return Vec::new() };
        RECIPES
            .iter()
            .filter(|r| !primitive_shared::crafting::is_retired(r))
            .filter(|r| types::block_kind(r.output.0) == types::block_kind(id))
            .map(|recipe| RecipeInfo { recipe })
            .collect()
    }

    /// Выключить рецепт, с причиной для игрока. / Switches a recipe off;
    /// a player who tries it is shown `why`: `g.recipes().disable("planks", "Доски — только на верстаке")`.
    /// False if there is no recipe of that name.
    pub fn disable(&self, name: &str, why: &str) -> bool {
        let Some(info) = self.get(name) else { return false };
        let on = Arc::clone(&self.ctx.rules.read().unwrap_or_else(|e| e.into_inner()));
        let why = if why.trim().is_empty() { "—" } else { why.trim() };
        on.disabled_recipes.lock().unwrap_or_else(|e| e.into_inner()).insert(info.name().to_string(), why.to_string());
        true
    }

    /// Включить обратно. / Switches it back on. False if it was not off.
    pub fn enable(&self, name: &str) -> bool {
        let on = Arc::clone(&self.ctx.rules.read().unwrap_or_else(|e| e.into_inner()));
        let mut off = on.disabled_recipes.lock().unwrap_or_else(|e| e.into_inner());
        let key = off.keys().find(|k| k.eq_ignore_ascii_case(name.trim())).cloned();
        key.is_some_and(|key| off.remove(&key).is_some())
    }

    /// Включён ли. / Whether it is on (false too for a name nobody knows,
    /// and for a retired row, which is kept for its index and never made --
    /// `crafting::is_retired`; "on" for it was a promise `craft_for` breaks).
    pub fn is_enabled(&self, name: &str) -> bool {
        self.get(name).is_some_and(|info| {
            !primitive_shared::crafting::is_retired(info.recipe) && disabled_reason(self.ctx, info.name()).is_none()
        })
    }
}

/// Why a recipe is off, if a rule switched it off. Read by `rules::may_craft`.
pub(crate) fn disabled_reason(ctx: &Arc<Context>, name: &str) -> Option<String> {
    let on = Arc::clone(&ctx.rules.read().unwrap_or_else(|e| e.into_inner()));
    let off = on.disabled_recipes.lock().unwrap_or_else(|e| e.into_inner());
    off.get(name).cloned()
}
