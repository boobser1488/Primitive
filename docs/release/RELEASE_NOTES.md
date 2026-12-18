# Primitive: Stone to Iron — 1.5.3

## Что нового

- В книге рецептов появились текстуры страниц и переплёт. Исправлены подсчёт подходящих ингредиентов, подсветка доступных рецептов и перелистывание свайпом.
- На Android уменьшены стартовые графические буферы и ограничена фоновая генерация. Если после сбоя доступен отчёт, при следующем запуске его можно скопировать.
- На macOS исправлены рельеф, тени, листва и позы игрока. В одном архиве — версии для Intel и Apple Silicon.

- Ищите в дикой природе морковь, лук и репу, чтобы начать огород. Исправлена работа мотыги и обновлены подсказки по земледелию.
- В инвентаре появилась отдельная вкладка создания предметов. Обновлены книга рецептов, ручная обработка материалов и управление на телефоне.
- У 11 видов животных изменились походка и переходы между шагом и бегом. У зайца появился прыжок, а копыта при ходьбе меньше скользят по земле.
- Доработаны руки от первого лица, хват глины и крицы, движения при еде и питье. Обновлены модели инструментов и растительность.
- Улучшена производительность на телефонах. Выделенный сервер умеет регистрироваться в каталоге Primitive Launcher.

**Сетевая игра:** обновите и клиент, и сервер до 1.5.3. На выделенном сервере по умолчанию включены публикация в каталоге и отправка аналитики раз в минуту, включая имена игроков онлайн. Чтобы отключить их, задайте `enabled = false` в секциях `[directory]` и `[analytics]` файла `server-settings.toml` и перезапустите сервер.

## What's new

- The recipe book has textured pages and a new binding. Fixed ingredient counts, crafting availability highlights and swipe navigation.
- Android now uses smaller initial graphics buffers and limits background generation. When a crash report is available, you can copy it on the next launch.
- Fixed terrain, shadows, foliage and player poses on macOS. The universal archive supports both Intel and Apple Silicon.

- Find wild carrots, onions and turnips to start a garden. The hoe works again, and farming hints are clearer.
- Crafting has its own inventory tab. The recipe book, material shaping and touch controls have been updated.
- Eleven animal species have new walking cycles and smoother transitions into a run. Hares hop and hooves slide less as animals walk.
- First-person hands, clay and iron bloom grips, eating and drinking animations, tool models and vegetation have been revised.
- Improved mobile performance and added dedicated server listings in Primitive Launcher.

**Multiplayer:** update both client and server to 1.5.3. Dedicated servers enable public listing and once-per-minute analytics, including online player names, by default. Set `enabled = false` in `[directory]` and `[analytics]` in `server-settings.toml` and restart the server to disable both.

## Скачать / Downloads

| Платформа / Platform | Игра / Game | Выделенный сервер / Dedicated server |
| --- | --- | --- |
| Windows x64 | `primitive_win64.zip` | `primitive_server_win64.zip` |
| Linux x64 | `primitive_linux64.tar.gz` | `primitive_server_linux64.tar.gz` |
| macOS Intel + Apple Silicon | `primitive_macos.zip` | В архиве / Included |
| Android ARM64 | `primitive-1.5.3-android-arm64.apk` | — |

[itch.io](https://primitivesurvival.itch.io/primitive) · [Changelog](https://github.com/boobser1488/Primitive/blob/v1.5.3/CHANGELOG.md)
