#!/usr/bin/env python
"""Recipe cards for the player wiki: ingredient icons -> result icon.

    python -I tools/wiki/recipe_cards.py            # fill every card, check the rows
    python -I tools/wiki/recipe_cards.py --check    # change nothing, fail if a page is stale

A page asks for a card with an empty pair of comments,

    <!--card:campfire--><!--/card-->

and this script writes the card between them, in the language of the folder
the page is in (`wiki/ru`, `en`, `es`, `pl`). Running it again rewrites the
same text, so a card is never edited by hand: change `CARDS` or `NOTES`
below and run it.

**Why the cards are generated and not typed into each page.** One recipe is
drawn on up to eight pages (four languages, a first-steps page and a crafting
page), and a hand-copied "3 cobblestone + 4 sticks" is exactly the line that
was left behind when the recipe changed. Here the numbers live once, and
each card that names a row of `primitive_shared/src/craft/crafting/*.rs`
(`row=`) is *compared with that row* on every run: a card that says 4
pebbles where the table says 3 stops the script rather than the player.

Names come from `primitive_client/src/ui/names.rs` (English, Russian,
Polish: what the game itself draws); the game has no Spanish, so the Spanish
cards show the Spanish word with the English name the player will actually
see in the game beneath it.

A card whose row is not in this checkout (`row=None`) is written but
reported as unverified. That is for a row that exists only in the
development build -- the pebble campfire was one -- and for things that are
not recipes at all (the firepit is three sticks and a log lying in one
place).
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WIKI = ROOT / "wiki"
ICONS = WIKI / "img" / "items"
CRAFTING = ROOT / "primitive_shared" / "src" / "craft" / "crafting"
NAMES_RS = ROOT / "primitive_client" / "src" / "ui" / "names.rs"
LANGS = ["ru", "en", "es", "pl"]

# (row index in the crafting table or None, station, inputs, output, flags)
# `fails` is checked against `.fails(..)` in the table; `new` marks a row that
# is in the development build only (the wiki's "next update" tag).
CARDS = {
    "firepit":         dict(row=None, station="ground", inputs=[("stick", 3), ("log", 1)], output=("firepit_top", 1)),
    "campfire":        dict(row=55, station="hands", inputs=[("cobblestone", 3), ("stick", 4)], output=("campfire", 1)),
    "campfire_pebble": dict(row=348, station="hands", inputs=[("pebble", 8), ("stick", 4)], output=("campfire", 1), new=True),
    "flakes":          dict(row=18, station="hands", inputs=[("flint", 1)], output=("flint_flake", 3), fails=0.35),
    "sifted_gravel":   dict(row=14, station="hands", inputs=[("gravel", 4)], output=("flint", 1)),
    "worked_stick":    dict(row=19, station="hands", inputs=[("stick", 1), ("flint_flake", 1)], output=("worked_stick", 1)),
    "cord":            dict(row=33, station="hands", inputs=[("fiber", 6)], output=("cord", 1)),
    "reed_fibre":      dict(row=56, station="hands", inputs=[("reeds", 1)], output=("fiber", 2)),
    "axe_head":        dict(row=21, station="hands", inputs=[("pebble", 3)], output=("stone_axe_head", 1)),
    "pick_head":       dict(row=22, station="hands", inputs=[("pebble", 4)], output=("stone_pick_head", 1)),
    "knife_head":      dict(row=20, station="hands", inputs=[("flint_flake", 2)], output=("flint_knife_head", 1), fails=0.5),
    "stone_pick":      dict(row=47, station="hands", inputs=[("stone_pick_head", 1), ("worked_stick", 1), ("cord", 1)], output=("stone_pickaxe", 1)),
    "stone_axe":       dict(row=29, station="hands", inputs=[("stone_axe_head", 1), ("worked_stick", 1), ("cord", 1)], output=("stone_axe", 1)),
    "flint_knife":     dict(row=23, station="hands", inputs=[("flint_knife_head", 1), ("worked_stick", 1), ("cord", 1)], output=("flint_knife", 1)),
    "pegs":            dict(row=34, station="hands", inputs=[("worked_stick", 1)], output=("peg", 4)),
    "wedged_pick":     dict(row=36, station="hands", inputs=[("stone_pickaxe", 1), ("peg", 2)], output=("wedged_pickaxe", 1)),
    "wedged_axe":      dict(row=35, station="hands", inputs=[("stone_axe", 1), ("peg", 2)], output=("wedged_axe", 1)),
    "torch":           dict(row=24, station="hands", inputs=[("stick", 1), ("fiber", 1)], output=("torch", 1)),
}

# Icons that are not a key of the same name in names.rs.
NAME_KEY = {"firepit_top": "firepit"}

# A card says "Log", not "Oak log": names.rs names the block the world
# generates, and a firepit takes any log (the first card to show it was
# labelled "Дубовое бревно", which sent players looking for an oak).
GENERIC = {"log": {"en": "Log", "ru": "Бревно", "pl": "Kłoda", "es": "Tronco"}}

ES = {
    "pebble": "Guijarro", "cobblestone": "Piedra partida", "gravel": "Grava", "fiber": "Fibra",
    "tall_grass": "Hierba alta", "reeds": "Juncos", "flint": "Sílex", "flint_flake": "Lasca de sílex",
    "stick": "Palo", "worked_stick": "Palo trabajado", "cord": "Cuerda", "sinew": "Tendón",
    "peg": "Clavija", "planks": "Tablones", "log": "Tronco", "campfire": "Hoguera", "firepit": "Fogata",
    "torch": "Antorcha", "stone_axe_head": "Cabeza de hacha de piedra",
    "stone_pick_head": "Cabeza de pico de piedra", "flint_knife_head": "Hoja de cuchillo de sílex",
    "flint_knife": "Cuchillo de sílex", "stone_axe": "Hacha de piedra", "stone_pickaxe": "Pico de piedra",
    "wedged_axe": "Hacha acuñada", "wedged_pickaxe": "Pico acuñado",
}

STATION = {
    "hands":  {"ru": "Руками", "en": "By hand", "es": "A mano", "pl": "Ręcznie"},
    "ground": {"ru": "На земле, поджечь кремнём", "en": "On the ground, lit with flint",
               "es": "En el suelo, se enciende con sílex", "pl": "Na ziemi, podpalić krzemieniem"},
}
NEW = {"ru": "в следующем обновлении", "en": "next update", "es": "próxima actualización",
       "pl": "w następnej aktualizacji"}
FAILS = {
    0.35: {"ru": "бывает неудача, примерно 1 из 3", "en": "can fail, about 1 in 3",
           "es": "puede fallar, cerca de 1 de cada 3", "pl": "może się nie udać, mniej więcej raz na trzy"},
    0.5:  {"ru": "бывает неудача, 1 из 2", "en": "can fail, 1 in 2",
           "es": "puede fallar, 1 de cada 2", "pl": "może się nie udać, raz na dwa"},
}

# `{gs}` becomes "" on getting-started.html and "getting-started.html" elsewhere.
NOTES = {
    "firepit": {
        "ru": "Это не рецепт: вещи просто лежат на земле в одном месте. Если чего-то не хватает, игра скажет, сколько палок и брёвен там лежит. Кремень тратится.",
        "en": "Not a recipe: the things just lie on the ground in one spot. If something is missing, the game tells you how many sticks and logs are there. The flint is used up.",
        "es": "No es una receta: los objetos solo tienen que estar en el suelo, en el mismo sitio. Si falta algo, el juego te dice cuántos palos y troncos hay. El sílex se gasta.",
        "pl": "To nie przepis: rzeczy po prostu leżą na ziemi w jednym miejscu. Jeśli czegoś brakuje, gra powie, ile patyków i kłód tam jest. Krzemień się zużywa.",
    },
    "campfire": {
        "ru": "Булыжник годится любой породы, хоть вперемешку. Из камушков он не делается: его выбивают из камня расклиненной киркой (<a href=\"{gs}#cobblestone\">откуда булыжник</a>).",
        "en": "Cobblestone of any rock will do, mixed too. It is not made from pebbles: you break it out of rock with a wedged pickaxe (<a href=\"{gs}#cobblestone\">where cobblestone comes from</a>).",
        "es": "Sirve piedra partida de cualquier roca, incluso mezclada. No se hace con guijarros: se arranca de la roca con un pico acuñado (<a href=\"{gs}#cobblestone\">de dónde sale la piedra partida</a>).",
        "pl": "Bruk może być z dowolnej skały, także mieszany. Nie zrobisz go z kamyków: wybija się go ze skały klinowanym kilofem (<a href=\"{gs}#cobblestone\">skąd się bierze bruk</a>).",
    },
    "campfire_pebble": {
        "ru": "Камушки любой породы, хоть вперемешку; кольцо костра выйдет из той, которой больше. Всё это собирается в первый час, без кирки и без булыжника.",
        "en": "Pebbles of any rock, mixed too; the ring comes out in the rock there was most of. All of it can be gathered in the first hour, with no pickaxe and no cobblestone.",
        "es": "Guijarros de cualquier roca, incluso mezclados; el anillo sale de la roca que más haya. Todo se reúne en la primera hora, sin pico y sin piedra partida.",
        "pl": "Kamyki z dowolnej skały, także pomieszane; krąg wyjdzie ze skały, której było najwięcej. Wszystko zbierzesz w pierwszej godzinie, bez kilofa i bez bruku.",
    },
    "flakes": {
        "ru": "Примерно каждый третий кремень лопается и не даёт ничего.",
        "en": "About one flint in three shatters and gives nothing.",
        "es": "Más o menos uno de cada tres sílex se hace añicos y no da nada.",
        "pl": "Mniej więcej co trzeci krzemień pęka i nie daje nic.",
    },
    "sifted_gravel": {
        "ru": "Когда рядом нет берега с кремнём: гравий просеивается руками.",
        "en": "When there is no flint shore nearby: gravel is sifted by hand.",
        "es": "Cuando no hay una orilla con sílex cerca: la grava se criba a mano.",
        "pl": "Gdy w pobliżu nie ma brzegu z krzemieniem: żwir przesiewa się ręcznie.",
    },
    "worked_stick": {
        "ru": "Это рукоять. Отщеп тратится.",
        "en": "The handle. The flake is used up.",
        "es": "El mango. La lasca se gasta.",
        "pl": "Rękojeść. Odłupek się zużywa.",
    },
    "cord": {
        "ru": "Пучок травы ничего не держит, пока его не скрутишь.",
        "en": "A handful of grass holds nothing until it is twisted.",
        "es": "Un puñado de hierba no sujeta nada hasta que se retuerce.",
        "pl": "Garść trawy niczego nie utrzyma, dopóki jej nie skręcisz.",
    },
    "reed_fibre": {
        "ru": "Камыш растёт у воды и даёт по два волокна.",
        "en": "Reeds grow by the water and give two fibre each.",
        "es": "Los juncos crecen junto al agua y dan dos de fibra cada uno.",
        "pl": "Sitowie rośnie nad wodą i daje po dwa włókna.",
    },
    "axe_head": {
        "ru": "Не ломается никогда.",
        "en": "Never fails.",
        "es": "Nunca falla.",
        "pl": "Zawsze się udaje.",
    },
    "pick_head": {
        "ru": "Не ломается никогда.",
        "en": "Never fails.",
        "es": "Nunca falla.",
        "pl": "Zawsze się udaje.",
    },
    "stone_pick": {
        "ru": "Вместо верёвки годится одна жила с туши. Такая кирка берёт землю и гравий, но не камень: сначала расклиньте её.",
        "en": "One sinew from a carcass can replace the cord. This pickaxe handles earth and gravel but not stone: wedge it first.",
        "es": "Un tendón de un cadáver puede sustituir a la cuerda. Este pico puede con tierra y grava, pero no con piedra: primero acúñalo.",
        "pl": "Sznur możesz zastąpić jednym ścięgnem z tuszy. Ten kilof radzi sobie z ziemią i żwirem, ale nie z kamieniem: najpierw go zaklinuj.",
    },
    "stone_axe": {
        "ru": "Валит валежник и доски, но не стоячее дерево: сначала расклиньте.",
        "en": "Handles deadfall and boards but not a standing tree: wedge it first.",
        "es": "Puede con troncos caídos y tablones, pero no con un árbol en pie: primero acúñalo.",
        "pl": "Radzi sobie z powalonymi pniami i deskami, ale nie z rosnącym drzewem: najpierw go zaklinuj.",
    },
    "pegs": {
        "ru": "Из одного обработанного древка выходит четыре штифта.",
        "en": "One worked stick makes four pegs.",
        "es": "De un palo trabajado salen cuatro clavijas.",
        "pl": "Z jednego obrobionego kija wychodzą cztery kołki.",
    },
    "wedged_pick": {
        "ru": "Первая кирка, которая берёт камень и руду.",
        "en": "The first pickaxe that takes stone and ore.",
        "es": "El primer pico que puede con la piedra y el mineral.",
        "pl": "Pierwszy kilof, który bierze kamień i rudę.",
    },
    "wedged_axe": {
        "ru": "Первый топор, который валит стоящее дерево.",
        "en": "The first axe that fells a standing tree.",
        "es": "El primer hacha que tala un árbol en pie.",
        "pl": "Pierwszy topór, który zetnie rosnące drzewo.",
    },
    "torch": {
        "ru": "Получается незажжённым: зажгите его о горящий огонь.",
        "en": "It comes out unlit: light it at a burning fire.",
        "es": "Sale apagada: enciéndela en un fuego encendido.",
        "pl": "Powstaje niezapalona: zapal ją przy płonącym ogniu.",
    },
}

NAME_RE = re.compile(r'Name \{ id: "(\w+)", en: "([^"]*)", simple: "[^"]*", ru: "([^"]*)", pl: "([^"]*)" \}')
ROW_RE = re.compile(
    r"(?m)^\s*r\(\s*(\d+),\s*\"([^\"]*)\",\s*&\[(.*?)\],\s*\((BLOCK_\w+),\s*(\d+)\)\)\s*(?:\.fails\(([\d.]+)\))?",
    re.S,
)
INPUT_RE = re.compile(r"\((BLOCK_\w+),\s*(\d+)\)")


def load_names() -> dict:
    names = {}
    for m in NAME_RE.finditer(NAMES_RS.read_text(encoding="utf-8")):
        names.setdefault(m.group(1), {"en": m.group(2), "ru": m.group(3), "pl": m.group(4)})
    return names


def load_rows() -> dict:
    rows = {}
    for path in sorted(CRAFTING.glob("*.rs")):
        for m in ROW_RE.finditer(path.read_text(encoding="utf-8")):
            inputs = [(b[6:].lower(), int(n)) for b, n in INPUT_RE.findall(m.group(3))]
            rows.setdefault(int(m.group(1)), dict(
                name=m.group(2), station=path.stem, inputs=inputs,
                output=(m.group(4)[6:].lower(), int(m.group(5))),
                fails=float(m.group(6)) if m.group(6) else None,
            ))
    return rows


def verify(rows: dict) -> list[str]:
    problems = []
    for key, card in CARDS.items():
        for icon, _ in card["inputs"] + [card["output"]]:
            if not (ICONS / f"{icon}.png").is_file():
                problems.append(f"{key}: icon {icon}.png is missing (add it to item_icons.txt and run item_icons.py)")
        if card["row"] is None:
            if card.get("unverified"):
                print(f"note: card '{key}' is unverified: {card['unverified']}")
            continue
        row = rows.get(card["row"])
        if row is None:
            problems.append(f"{key}: no row {card['row']} in the crafting table")
            continue
        out = NAME_KEY.get(card["output"][0], card["output"][0]), card["output"][1]
        if sorted(card["inputs"]) != sorted(row["inputs"]) or out != row["output"]:
            problems.append(f"{key}: the card says {card['inputs']} -> {card['output']}, "
                            f"row {card['row']} ('{row['name']}') says {row['inputs']} -> {row['output']}")
        if card["station"] != row["station"]:
            problems.append(f"{key}: station {card['station']} but row {card['row']} is in {row['station']}.rs")
        if card.get("fails") != row["fails"]:
            problems.append(f"{key}: fails {card.get('fails')} but the row says {row['fails']}")
    return problems


def label(icon: str, lang: str, names: dict) -> str:
    key = NAME_KEY.get(icon, icon)
    if key in GENERIC:
        word = GENERIC[key][lang]
        return f'<span class="nm">{word}<i>{GENERIC[key]["en"]}</i></span>' if lang == "es" else f'<span class="nm">{word}</span>'
    if lang == "es":
        game = names[key]["en"]
        return f'<span class="nm">{ES[key]}<i>{game}</i></span>'
    return f'<span class="nm">{names[key][lang]}</span>'


def item(icon: str, count: int, lang: str, names: dict, extra: str = "") -> str:
    badge = f'<b class="n">&times;{count}</b>' if count > 1 else ""
    return (f'<span class="it{extra}"><span class="ico"><img src="../img/items/{icon}.png" alt="" '
            f'width="48" height="48">{badge}</span>{label(icon, lang, names)}</span>')


def card_html(key: str, lang: str, names: dict, page: str) -> str:
    c = CARDS[key]
    ins = '<span class="op" aria-hidden="true">+</span>'.join(item(i, n, lang, names) for i, n in c["inputs"])
    where = STATION[c["station"]][lang]
    tags = f'<span class="where">{where}</span>'
    if c.get("fails"):
        tags += f'<span class="where odds">{FAILS[c["fails"]][lang]}</span>'
    if c.get("new"):
        tags += f'<span class="new">{NEW[lang]}</span>'
    note = NOTES.get(key, {}).get(lang)
    if note:
        gs = "" if page == "getting-started.html" else "getting-started.html"
        note = f'<p class="why">{note.replace("{gs}", gs)}</p>'
    return (f'<div class="recipe"><div class="ins">{ins}</div>'
            f'<span class="arrow" aria-hidden="true">&rarr;</span>'
            f'{item(c["output"][0], c["output"][1], lang, names, " res")}'
            f'<div class="tags">{tags}</div>{note or ""}</div>')


MARK = re.compile(r"<!--card:(\w+)-->.*?<!--/card-->", re.S)


def main(argv: list[str]) -> int:
    check = "--check" in argv
    names = load_names()
    problems = verify(load_rows())
    for key in CARDS:
        for icon, _ in CARDS[key]["inputs"] + [CARDS[key]["output"]]:
            if NAME_KEY.get(icon, icon) not in names:
                problems.append(f"{key}: no name for {icon} in names.rs")
    if problems:
        print("\n".join(problems))
        return 1
    stale, total = 0, 0
    for lang in LANGS:
        for page in sorted((WIKI / lang).glob("*.html")):
            text = page.read_text(encoding="utf-8")

            def fill(m):
                nonlocal total
                key = m.group(1)
                if key not in CARDS:
                    raise SystemExit(f"{page}: unknown card '{key}'")
                total += 1
                return f"<!--card:{key}-->{card_html(key, lang, names, page.name)}<!--/card-->"

            new = MARK.sub(fill, text)
            if new != text:
                stale += 1
                if not check:
                    page.write_text(new, encoding="utf-8", newline="\n")
                    print(f"wrote {page.relative_to(ROOT)}")
    print(f"{total} cards on {len(LANGS)} languages' pages")
    return 1 if (check and stale) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
