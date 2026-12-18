//! # Правила игры владельца — этот файл и есть место для них
//!
//! Здесь пишутся свои механики: «камень иногда даёт гальку», «команда
//! /heal», «ночной дождь холодит». Каждое правило — это функция-замыкание,
//! которую игра вызывает, когда что-то случилось:
//!
//! ```ignore
//! on.block_broken(|g, e| {
//!     if e.block.is("stone") {
//!         g.drop_item("pebble", 1, e.at);
//!     }
//! });
//! ```
//!
//! `g` — это игра (мир, игроки, время, погода, кости), `e` — что именно
//! случилось (кто, где, какой блок). Полный список вызовов и событий —
//! в `docs/player/MECHANICS_RU.md`, а сами вызовы — в `primitive_server/src/game/`.
//!
//! Правила работают везде: в одиночной игре, на сервере и на телефоне.
//! Пустая функция [`rules`] — это игра без изменений.
//!
//! **Примеры ниже выключены** (`EXAMPLES = false`). Чтобы попробовать —
//! поставьте `true`, соберите (`cargo run --release -p primitive_client`)
//! и сломайте камень. Чтобы взять один пример — скопируйте его строку
//! вызова в `rules` над `if EXAMPLES`.
//!
//! ## Почему правила — обычный код, а не мод
//!
//! Мод — это отдельная библиотека через C-интерфейс, и на телефоне модов
//! нет вовсе. Правило отсюда компилируется в саму игру, на всех
//! платформах, и действует теми же путями, что и код игры: выданное
//! кладётся в рюкзак и отправляется клиенту, поставленный блок видят все,
//! удар проходит через броню. Подробнее — в начале `game/mod.rs`.

use crate::game::{allow, refuse, On};

/// Включить восемь примеров ниже. **Выключено**: игра не меняется, пока
/// владелец сам этого не захочет.
pub const EXAMPLES: bool = false;

/// Все правила игры. Сюда — свои; примеры — по флагу.
pub fn rules(on: &mut On) {
    // ↓↓↓ Свои правила — здесь. Например:
    // on.player_joined(|_g, e| e.player.tell("Добро пожаловать!"));

    if EXAMPLES {
        pebbles_from_stone(on);
        heal_command(on);
        cold_rain_at_night(on);
        extra_wool_from_sheep(on);
        bread_heals(on);
        stone_needs_a_pickaxe(on);
        night_berries_are_poison(on);
        campfire_scares_animals(on);
    }
}

/// Сломанный камень в одном случае из четырёх даёт ещё и гальку.
pub fn pebbles_from_stone(on: &mut On) {
    on.block_broken(|g, e| {
        // `is` сравнивает вид блока, так что подходит любой камень.
        if e.block.is("stone") && g.rng().chance(0.25) {
            g.drop_item("pebble", 1, e.at); // падает в середину клетки
        }
    });
}

/// `/heal` — вылечить себя полностью, `/heal 5` — на пять. Только оператору.
pub fn heal_command(on: &mut On) {
    on.chat_command("heal", |_g, player, args| {
        if !player.is_operator() {
            player.tell("Лечить себя командой может только оператор.");
            return;
        }
        // Нет числа или не число — значит «до конца».
        let amount = args.first().and_then(|a| a.parse::<f32>().ok()).unwrap_or(100.0);
        player.heal(amount);
        player.tell(&format!("Здоровье: {:.0}", player.health()));
    });
}

/// Ночью под дождём, без крыши над головой, иногда пробирает холод.
pub fn cold_rain_at_night(on: &mut On) {
    on.every_second(|g| {
        if !(g.weather().is_raining() && g.time().is_night()) {
            return;
        }
        for player in g.players() {
            let (x, y, z) = player.cell();
            // Над головой (y + 1) ничего нет — значит, мокнет.
            if g.world().open_to_sky(x, y + 1, z) && g.rng().chance(0.1) {
                player.tell("Холодный ночной дождь пробирает до костей.");
                player.hurt(0.5, "froze in the night rain");
            }
        }
    });
}

/// Убитая овца оставляет ещё один клок шерсти.
pub fn extra_wool_from_sheep(on: &mut On) {
    on.animal_died(|g, e| {
        if e.species == "sheep" {
            g.drop_item("wool", 1, e.at);
        }
    });
}

/// Хлеб не только кормит, но и чуть лечит.
pub fn bread_heals(on: &mut On) {
    on.ate(|_g, e| {
        if e.food.is("bread") {
            e.player.heal(1.0);
            e.player.tell("Свежий хлеб: +1 к здоровью.");
        }
    });
}

/// Камень руками не взять: и скалу, и булыжник ломают только киркой.
///
/// `before_break` спрашивают **до** того, как блок сломан: ответ
/// `refuse("...")` — блок остаётся на месте, а игрок видит причину.
pub fn stone_needs_a_pickaxe(on: &mut On) {
    on.before_break(|g, e| {
        let rock = e.block.is("stone") || e.block.is("cobblestone");
        // `e.holding` — что в руке; пустая рука — это воздух, не кирка.
        let pick = g.items().get(e.holding).is_some_and(|item| item.is_pickaxe());
        if rock && !pick {
            return refuse("Камень руками не взять — нужна кирка.");
        }
        allow()
    });
}

/// Ягоды, съеденные ночью, — отрава: немного ранят и сушат горло.
pub fn night_berries_are_poison(on: &mut On) {
    on.ate(|g, e| {
        if e.food.is("berries") && g.time().is_night() {
            e.player.hurt(1.0, "was poisoned by berries picked in the dark");
            let body = e.player.body();
            body.set_thirst(body.thirst() + 0.2); // жажда 0..1, больше — хуже
            e.player.tell("В темноте не разобрать ягод — эти были ядовитые.");
        }
    });
}

/// Разожжённый костёр пугает зверей вокруг: все, кто ближе 12 блоков,
/// убегают от огня (кабан и волк — нет, они не из пугливых).
pub fn campfire_scares_animals(on: &mut On) {
    on.fire_lit(|g, e| {
        for animal in g.animals().near(e.at, 12.0) {
            animal.flee_from(e.at);
        }
    });
}

// ---------------------------------------------------------------------
// Проверки: каждый пример включается сам по себе на настоящем сервере и
// проходит через тот же путь, что и в игре. Запуск:
//     cargo test -p primitive_server rules
// ---------------------------------------------------------------------
#[cfg(test)]
#[path = "my_rules_tests.rs"]
mod tests;
