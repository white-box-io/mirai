"""Cuts static font files for assets/fonts from a variable font (OFL).

Mirai's normal text is weight 450, so Onest "Regular" (400) is cut at 450. Everything that does not ask for a
weight then draws at 450 without setting it anywhere.

    python scripts/make_fonts.py Onest[wght].ttf "Onest" Regular:450:400 Medium:500:500 SemiBold:600:600 Bold:700:700
    python scripts/make_fonts.py JetBrainsMono[wght].ttf "JetBrains Mono" Medium:500:500
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

FONTS_FOLDER = Path(__file__).parent.parent / "assets" / "fonts"
FAMILY_NAME_IDS = (16, 17, 21, 22, 25)
ITALIC_BOLD_REGULAR_BITS = 0b1100001


def set_names(font: TTFont, family: str, style: str) -> None:
    names = font["name"]
    for name_id in FAMILY_NAME_IDS:
        names.removeNames(nameID=name_id)
    is_basic_style = style in ("Regular", "Bold")
    values = {
        1: family if is_basic_style else f"{family} {style}",
        2: style if is_basic_style else "Regular",
        3: f"{family}-{style}-mirai",
        4: f"{family} {style}",
        6: f"{family.replace(' ', '')}-{style}",
        16: family,
        17: style,
    }
    for name_id, value in values.items():
        names.setName(value, name_id, 3, 1, 0x409)


def set_weight(font: TTFont, style: str, weight_class: int) -> None:
    style_bit = {"Bold": 0x20, "Regular": 0x40}.get(style, 0)
    os2 = font["OS/2"]
    os2.usWeightClass = weight_class
    os2.fsSelection = (os2.fsSelection & ~ITALIC_BOLD_REGULAR_BITS) | style_bit
    font["head"].macStyle = 1 if style == "Bold" else 0


def cut(source: str, family: str, style: str, drawn_weight: float, weight_class: int) -> Path:
    font = instantiateVariableFont(TTFont(source), {"wght": drawn_weight})
    set_names(font, family, style)
    set_weight(font, style, weight_class)
    if "STAT" in font:
        del font["STAT"]
    target = FONTS_FOLDER / f"{family.replace(' ', '')}-{style}.ttf"
    font.save(target)
    return target


if __name__ == "__main__":
    source_file, family_name, *cuts = sys.argv[1:]
    for cut_text in cuts:
        style_name, drawn, weight = cut_text.split(":")
        print(cut(source_file, family_name, style_name, float(drawn), int(weight)))
