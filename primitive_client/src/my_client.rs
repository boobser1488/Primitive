//! # Своё на стороне клиента — только показать и озвучить
//!
//! Клиент ничего не решает: что правда в мире (блоки, рюкзак, здоровье),
//! решает сервер, и свои механики пишутся в
//! `primitive_server/src/my_rules.rs`. Здесь — только то, что видно и
//! слышно этому игроку: строка над хотбаром, звук, строка в чате.
//!
//! [`every_frame`] вызывается каждый кадр. `view` — что кадр знает: где
//! игрок, на что смотрит, его здоровье, что в руке, выносливость,
//! настройки, язык. Ниже — события: удар по блоку ([`on_blow`]), сервер
//! подтвердил слом или постановку, урон, смена предмета в руке. Писать —
//! через `crate::game::hud` и `crate::game::sound`. Вызовы — в
//! `primitive_client/src/game.rs`, руководство — в `docs/player/MECHANICS_RU.md`.

use primitive_shared::types::BlockId;

use crate::game::View;

/// Каждый кадр. Пустая функция — игра без изменений.
///
/// Пример (раскомментируйте): назвать блок, на который смотрит игрок,
/// когда это сундук.
///
/// ```ignore
/// if let Some(looked) = view.looking_at() {
///     if looked.name == "chest" {
///         crate::game::hud::notice("Сундук");
///     }
/// }
/// ```
pub fn every_frame(view: &View) {
    let _ = view;
}

/// Удар инструментом пришёлся по блоку — в тот же миг, что и звук удара.
/// / A swing landed on a block, at the very moment its knock is heard.
///
/// Пример: `if block_name(block) == "stone" { crate::game::sound::play("hit"); }`
/// (`use primitive_shared::types::block_name;` наверху файла).
pub fn on_blow(cell: (i32, i32, i32), block: BlockId) {
    let _ = (cell, block);
}

/// Сервер подтвердил: блок, который ломал игрок, сломан; `old` — что там было.
/// / The server confirmed the block this player broke is gone; `old` is what it was.
///
/// Пример: `crate::game::hud::notice(&format!("Сломано: {}", crate::game::item_name(block_name(old))));`
pub fn on_break_confirmed(cell: (i32, i32, i32), old: BlockId) {
    let _ = (cell, old);
}

/// Сервер подтвердил: блок, который ставил игрок, стоит.
/// / The server confirmed the block this player put down is there.
pub fn on_place_confirmed(cell: (i32, i32, i32), block: BlockId) {
    let _ = (cell, block);
}

/// Здоровье упало на `amount` (по слову сервера). Почему — знает сервер:
/// `on.player_hurt` с `e.cause` в `my_rules.rs`.
/// / Health went down by `amount`. Why is the server's to say: `player_hurt`'s `e.cause`.
pub fn on_damage(amount: f32) {
    let _ = amount;
}

/// В руке теперь другое: другая ячейка хотбара или в ней другой предмет.
/// / What is in the hand changed: another slot, or another thing in it.
pub fn on_hotbar_changed(slot: usize, item: BlockId) {
    let _ = (slot, item);
}
