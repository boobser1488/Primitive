# Primitive: Stone to Iron — 1.5.2

Выпуск о земле. Планета стала шаром, и всё, что на ней лежит, теперь
сделано тем, что делает землю на самом деле: вода прорезает долины и
сходится в реки, лёд оставляет фьорды и морены, плиты поднимают вулканы,
течения решают, где берег тёплый, а где пустыня тумана. Вокруг этого —
зима, которая видна, звери, которые слышат выстрел, бой, в котором важно,
куда пришёлся удар, и сервер, к которому больше нельзя войти чужим именем.

## Главное

- **Планета — шар.** Каждый новый планетный мир — сфера, а не цилиндр:
  каждый ряд чанков длиной своей параллели, площадь на любой широте
  настоящая, льды и тундра больше не раздуваются в половину карты. Ряды
  сходятся на шве под открытым морем, от льда до льда; переплыть его
  можно, ни один берег через него не идёт.
- **Реки — сеть стока.** Ручьи сливаются, ниже слияния река шире, и каждое
  русло доходит до моря или до великой реки; великие реки — сток материка,
  а не одна волна через всю планету. **Долины прорезаны водой**: ущелья в
  горах, пойма на равнине, а водоразделы — то, что ни одна долина не
  срезала.
- **Дельты и эстуарии.** Великая река с водой для этого выносит в море
  веер сырой земли с тремя–пятью рукавами, остальные большие реки
  открываются в море воронкой.
- **Страна, которую сделал лёд**: троги, кары с озёрами, фьорды, морены,
  валуны и озёрный край там, где когда-то лежал ледник.
- **Вулканы**: стратовулканы на дугах с кратерными озёрами, щиты на
  океанских островах, лавовые поля и шлаковые конусы; вершины дуги —
  андезит и базальт, а не гранит.
- **Климат с течениями и покровом**: тёплый восточный берег и холодный
  западный с пустыней тумана, лес вдоль рек, сухие водоразделы, болота в
  замкнутых котловинах, камень по истории плит, озёра у истоков. Мир стал
  высотой 384 блока.
- **Земля движется сама**: оползни, просадки и землетрясения — у каждого
  читаемая причина и предупреждение, которое приходит всегда и всегда
  первым; частота — строка формы нового мира. Засуха приходит по
  календарю и кусает место по его сухости.
- **Год на земле**: осенью луг желтеет, зимой дубы голые, на елях снег.
  Снег ложится восьмыми до целого блока, вязнет и держит следы; лёд
  растёт пластами от берега, и тонкий проваливается.
- **Звери**: девять новых видов — белка, черепаха, шесть змей и страус, у
  каждого свой вопрос к игроку; все звери нарисованы заново; стадо слышит
  выстрел и уходит от лучника, птица раскрывает крылья до взлёта.
- **Бой**: куда пришёлся удар, решает луч, а не кубик; щит, лук со
  стрелами и яд на стрелах, двухметровое копьё с броском, бросок на
  зажатой Q, неточный и стоящий дыхания.
- **Тело и движение**: свист (H; на телефоне — удержанная кнопка ЧАТ),
  чтобы друга находили по слуху, а олень убегал; присед на C — ниже,
  медленнее и тише; падение в воду уходит вглубь и звучит по силе удара;
  пловец лежит вдоль воды; тело от первого лица — как в моде
  FirstPersonModel.
- **Огонь и вода**: деревья горят и обугливаются, у костра каменное
  кольцо; вода заливает костёр и факел; два факела — травяной на пару
  минут и просмолённый на вечер; вода стоит в одной клетке с дуплистым
  бревном, плитой и стеной.
- **Пещеры и камень**: в известняке — соломинки, занавеси, натёки, гуры и
  колонны, из которых выходит известь; капельник и в гротах, на
  травертине и в карсте; руда — в своей породе.
- **Небо и вода**: облака объёмные и кучевые; отражения в воде — небо и
  мир, в четыре ступени; вода — поверхность над толщей, а не подкрашенное
  стекло; млечный путь, солнце в глазу и вторая карта теней вокруг
  игрока.
- **Ремесло и дом**: тайник в земле и печать на кувшине; сад — трава
  косится, растение выкапывают с корнем, горшок кормят и носят с собой;
  стол мясника и тесак; предметы, одежда и броня стали объёмными.
- **Сервер и моды**: соединение зашифровано (Noise), у сервера свой ключ и
  пароль на входе; ServerGui+ — сервер в окне; Rust-моды получают
  настоящие структуры игры; движок уходит из игры в Bad Engine под MIT.

## Совместимость

- Протокол изменился: теперь он **89** (в выпуске 30 сентября был 58). Новый клиент не
  подключается к серверу 1.5.x, и наоборот.
- **Старые миры не меняются.** Издание генератора записано в файле
  происхождения мира, и мир, начатый раньше, дорисовывает неразведанные
  чанки своим генератором до блока: река не обрывается на границе того,
  где игрок уже был. Сохранения 1.5 открываются.
- **Новые планетные миры — шар.** Кому нужен прежний генератор, может
  сделать новый мир с `PRIMITIVE_EDITION=catchments` (цилиндр) или
  `PRIMITIVE_EDITION=waves` (самое старое издание); на выделенном сервере —
  `world_edition` в его настройках.

## Скачать

- `primitive_win64.zip` — Windows, 64 бита.
- `primitive_server_win64.zip` — выделенный сервер для Windows отдельно,
  с ServerGui+.
- `primitive_linux64.tar.gz` — Linux, 64 бита.
- `primitive_macos.zip` — macOS, один архив для Intel и Apple Silicon.
- `primitive-1.5.2-android-arm64.apk` — Android 64 бита (arm64). Ставится
  поверх прошлой версии без потери миров.

На компьютере распакуйте и запустите `primitive_client`. Руководство игрока —
`docs/player/GUIDE.md` в архиве. Полная история изменений с замерами —
`CHANGELOG.md` в репозитории.

---

# Primitive: Stone to Iron — 1.5.2

A release about the land. The planet is now a globe, and what lies on it is
made by what makes land in earnest: water cuts valleys and gathers into
rivers, ice leaves fjords and moraines, plates raise volcanoes, and ocean
currents decide which coast is warm and which is a fog desert. Around that:
a winter you can see, animals that hear the shot, combat where it matters
where the blow lands, and a server nobody can enter under someone else's
name.

## Highlights

- **The planet is a globe.** Every new planet world is a sphere, not a
  cylinder: each ring of chunks is as long as its parallel, the area at
  every latitude is true, and ice and tundra no longer swell to half the
  map. The rings meet at a seam under open sea, from ice to ice; it can be
  sailed or swum across, and no coast runs through it.
- **Rivers are a drainage network.** Streams join, a river is wider below
  each confluence, and every channel reaches the sea or a great river; the
  great rivers drain their continent instead of running as one wave across
  the planet. **Valleys are cut by water**: gorges in the mountains, a
  floodplain on the lowland, and watersheds are simply what no valley cut.
- **Deltas and estuaries.** A great river with the water for it builds a
  fan of wet land into the sea with three to five distributaries; the other
  large rivers open into the sea as a funnel.
- **Country shaped by ice**: troughs, cirques with tarns, fjords, moraines,
  boulders and lake country where a glacier once lay.
- **Volcanoes**: stratovolcanoes on arcs with crater lakes, shields on
  ocean islands, lava fields and cinder cones; arc summits are andesite and
  basalt, not granite.
- **A climate with currents and cover**: a warm eastern coast and a cold
  western one with a fog desert, forest along rivers, dry watersheds, bogs
  in closed basins, rock laid by plate history, lakes at the headwaters.
  The world is 384 blocks tall.
- **The ground moves on its own**: landslides, subsidence and earthquakes,
  each with a cause that can be read and a warning that always comes, and
  always first; how often is a line on the new-world form. Drought comes by
  the calendar and bites a place by how dry it is.
- **A year on the land**: the meadow yellows in autumn, oaks stand bare in
  winter, snow sits on the spruces. Snow settles in eighths up to a whole
  block, drags at the feet and holds tracks; ice grows in sheets from the
  shore, and thin ice gives way.
- **Animals**: nine new species — a squirrel, a tortoise, six snakes and an
  ostrich, each asking the player its own question; every animal redrawn;
  a herd hears the shot and flees the archer, and a bird opens its wings
  before it takes off.
- **Combat**: a ray, not a dice roll, decides where a blow lands; a shield,
  a bow with arrows and poisoned arrows, a two-metre spear that can be
  thrown, and a throw on a held Q that is inaccurate and costs breath.
- **Body and movement**: a whistle (H; on a phone, the CHAT button held) so
  friends find each other by ear and a deer bolts; crouching on C — lower,
  slower and quieter; a fall into water sinks and sounds by how hard it
  hit; a swimmer lies along the water; the first-person body works like the
  FirstPersonModel mod.
- **Fire and water**: trees burn and char, a campfire has a ring of stones;
  water douses a fire and a torch; two torches — a grass one for a couple
  of minutes and a pitch one for the evening; water stands in the same cell
  as a hollow log, a slab or a wall.
- **Caves and stone**: limestone grows straws, curtains, flowstone, rimstone
  pools and columns, and lime comes from them; dripstone in grottoes, on
  travertine and in karst too; ore sits in its own rock.
- **Sky and water**: clouds are volumetric cumulus; water reflects the sky
  and the world, in four steps; water is a surface over a depth rather than
  tinted glass; a Milky Way, sun glare, and a second shadow map around the
  player.
- **Craft and home**: a cache in the ground and a seal on a jar; a garden —
  grass is mown, a plant dug up with its roots, a pot fed and carried; a
  butcher's table and cleaver; items, clothing and armour now have volume.
- **Server and mods**: the connection is encrypted (Noise), the server has
  its own key and a password at the door; ServerGui+ puts the server in a
  window; Rust mods get the game's real structures; the engine is leaving
  the game as Bad Engine, under MIT.

## Compatibility

- The protocol changed: it is now **89** (the September 30 release shipped 58). The new client
  does not connect to a 1.5.x server, nor the other way round.
- **Old worlds do not change.** The generator's edition is written in each
  world's origin file, and a world begun earlier draws its unexplored
  chunks with its own generator to the block, so a river does not stop at
  the edge of where the player has been. Saves from 1.5 open.
- **New planet worlds are globes.** Anyone who wants the previous generator
  can make a new world with `PRIMITIVE_EDITION=catchments` (the cylinder)
  or `PRIMITIVE_EDITION=waves` (the oldest edition); on a dedicated server,
  `world_edition` in its settings.

## Download

- `primitive_win64.zip` — Windows, 64-bit.
- `primitive_server_win64.zip` — the dedicated server for Windows on its
  own, with ServerGui+.
- `primitive_linux64.tar.gz` — Linux, 64-bit.
- `primitive_macos.zip` — macOS, one archive for Intel and Apple Silicon.
- `primitive-1.5.2-android-arm64.apk` — Android 64-bit (arm64). Installs
  over the previous version without losing worlds.

On a computer, unpack and run `primitive_client`. The player's guide is
`docs/player/GUIDE.md` in the archive. The full history of changes, with
measurements, is `CHANGELOG.md` in the repository.
