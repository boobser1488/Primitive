# primitive_ui_editor — редактор интерфейса

Окно, в котором любой экран игры нарисован **тем же кодом, что и в игре**,
а `assets/ui/style.toml` правится мышью: щёлкнул кнопку — она выделена,
потащил — сдвинулась, потянул за угол — выросла. Сохранил — запущенная игра
подхватила изменения за полсекунды.

> **Есть редактор на Python** — `tools/ui_editor` (`tools\ui_editor\ui-editor.bat`,
> см. его `README_RU.md`). Его можно менять без сборки Rust; эта программа
> для него только рисует экраны: `primitive_ui_editor --dump <папка>
> [--screen main] [--preset 0] [--lang ru] [style.toml]` пишет на каждый
> экран × пресет × язык картинку `<экран>_<пресет>_<язык>.png` и JSON со
> всеми размещёнными элементами (`src/dump.rs`).

## Запуск

**Отдельная программа.** В папке игры (`Primitive-<версия>`, архив
`primitive_win64.zip`) рядом с `primitive_client.exe` лежит
`primitive_ui_editor.exe` — открыть двойным щелчком. Он правит лист стиля
той игры, что лежит рядом: `assets\ui\style.toml` возле игры; если такого
файла ещё нет, редактор создаёт его из встроенного листа. Запущенная рядом
игра подхватывает каждое сохранение за полсекунды.

Из исходников:

```
tools\ui-editor.bat                 (двойной щелчок)
tools\ui-editor.ps1                 (из PowerShell)
cargo run --release -p primitive_ui_editor
cargo run --release -p primitive_ui_editor -- путь\к\style.toml
```

Без аргумента из исходников редактируется `assets/ui/style.toml` этого
репозитория — тот же файл, который читает игра, запущенная через `cargo run`.

## Что где

* **Слева** — экран игры в выбранном разрешении. Наведение подсвечивает
  элемент, щелчок выделяет (жёлтая рамка и его id), перетаскивание пишет
  `offset`, жёлтые квадраты по углам — `size` (растёт от центра).
* **Справа** — панель (колесо мыши прокручивает):
  * Назад / Вперёд / Сохранить / С диска (перечитать файл, тоже отменяется);
  * экран `<` `>`, разрешение 1920x1080, 1280x720, 2400x1080 или своё
    (Ш± / В±), мышь / палец, язык en / simple / ru / pl, размер UI;
  * выбранный элемент: сдвиг, ширина, высота, масштаб текста, цвет
    (крестик — свой цвет снять; образцы — взять цвет по смыслу; потом
    «править его цвет» и ползунки R G B), скрыть / показать, сбросить;
  * список всех элементов экрана — скрытый можно выбрать только здесь;
  * размеры текста по ролям, ритм строк, отступы;
  * цвета по смыслу на тёмном и на бумаге: щелчок по образцу — его правят
    ползунки R G B;
  * материал каждого вида экрана (stone, dark, paper, leather, metal).
* **Палец**: в режиме «палец» всё нажимаемое меньше пальца
  (`Layout::finger`, тот же порог, что в игре) обведено красным.

## Клавиши

| | |
|---|---|
| стрелки | сдвиг выбранного на один пиксель экрана (Shift — на десять) |
| Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z) | отменить / вернуть |
| Ctrl+S | сохранить |
| Delete | сбросить выбранный элемент |
| H | скрыть / показать |
| PgUp / PgDn | предыдущий / следующий экран |
| Esc | снять выделение |

Закрытие окна с несохранёнными правками **сохраняет** их — потерять сеанс
работы из-за случайного крестика хуже; «С диска» перед закрытием, если
правки не нужны.

## Как это устроено (для того, кто будет его менять)

* Экраны строит `primitive_client::ui::preview` — тот же `Menu::build_into`,
  `InventoryScreen::build_into` и т. д., что в игре, и тот же растеризатор,
  которым `ui::snapshot` рисует PNG. Копии игрового кода в редакторе нет.
* Прямоугольник элемента — это ответ `style::place`, записанный
  `style::while_recording_places`: тот самый, по которому игра и рисует,
  и попадает. Поэтому выделенное в редакторе = нажимаемое в игре.
* Файл правится через `toml_edit`: комментарии, порядок и окончания строк
  (CRLF на Windows) сохраняются, сохранение — это изменённые строки и
  только они. Отмена хранит текст файла целиком, поэтому возвращает его
  байт в байт.
* `--shot out.png [--screen N] [--select id] [--preset N] [--touch]` —
  картинка редактора без окна.

---

# primitive_ui_editor — the interface editor (English)

Every game screen drawn by the game's own building code, with
`assets/ui/style.toml` edited by pointing at it: click an element to select
it, drag to move it (`offset`), drag a corner to resize it (`size`); arrows
nudge one screen pixel; Ctrl+Z / Ctrl+Y / Ctrl+S. The side panel holds the
element's properties and the sheet's type sizes, rhythm, spacing, colours by
meaning and materials. "Палец" (finger) mode outlines in red anything
pressable smaller than the game's finger floor. A running desktop game
reloads the saved sheet within half a second.

It ships as a program of its own: `primitive_ui_editor.exe` sits beside
`primitive_client.exe` in the packaged game and edits the sheet that game
reads (`assets/ui/style.toml` beside it, written out from the built-in sheet
the first time). From the sources:

```
cargo run --release -p primitive_ui_editor [-- path/to/style.toml]
```

Saving goes through `toml_edit`, so comments, order and line endings
survive and the diff is only what changed; undo keeps whole texts, so it
restores the file exactly.
