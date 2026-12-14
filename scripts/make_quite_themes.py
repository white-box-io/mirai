"""Builds Mirai's Quite Dark and Quite Light themes (crates/theme/assets/quite.json).

Calm greys that are neither pitch black nor paper white, one quiet blue accent, soft pastel syntax.
Every text colour is pushed until it reaches its contrast target (WCAG) on the surface it sits on,
and the script prints the final ratios.
"""
import colorsys
import json
import sys
from pathlib import Path

TEXT_MIN = 4.5
MUTED_MIN = 4.6
SYNTAX_MIN = 4.6


def to_rgb(hex_color: str) -> tuple[float, float, float]:
    value = hex_color.lstrip("#")[:6]
    return tuple(int(value[i : i + 2], 16) / 255 for i in (0, 2, 4))


def to_hex(rgb: tuple[float, float, float]) -> str:
    return "#" + "".join(f"{round(max(0, min(1, channel)) * 255):02x}" for channel in rgb)


def luminance(hex_color: str) -> float:
    def linear(channel: float) -> float:
        return channel / 12.92 if channel <= 0.03928 else ((channel + 0.055) / 1.055) ** 2.4

    red, green, blue = (linear(channel) for channel in to_rgb(hex_color))
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def contrast(foreground: str, background: str) -> float:
    lighter, darker = sorted((luminance(foreground), luminance(background)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


def reach_contrast(color: str, background: str, target: float) -> str:
    """Moves the colour's lightness away from the background until the target ratio is met."""
    hue, lightness, saturation = colorsys.rgb_to_hls(*to_rgb(color))
    background_is_dark = luminance(background) < 0.2
    step = 0.01 if background_is_dark else -0.01
    while contrast(to_hex(colorsys.hls_to_rgb(hue, lightness, saturation)), background) < target and 0 <= lightness <= 1:
        lightness += step
    return to_hex(colorsys.hls_to_rgb(hue, max(0, min(1, lightness)), saturation))


def with_alpha(hex_color: str, alpha: float) -> str:
    return f"{hex_color[:7]}{round(alpha * 255):02x}"


DARK = {
    "name": "Quite Dark",
    "mode": "dark",
    "content": "#1f2023",
    "chrome": "#1a1b1e",
    "raised": "#27282c",
    "bubble": "#2b2c31",
    "ink": "#ffffff",
    "text": "#e4e4e7",
    "muted": "#9a9ba3",
    "accent": "#86a8e8",
    "success": "#7ec699",
    "danger": "#ef8a80",
    "warning": "#e2c27f",
    "magenta": "#c4a1f0",
    "cyan": "#7fd1c7",
    "syntax": {
        "comment": "#71737b",
        "keyword": "#c4a1f0",
        "string": "#a7d3a6",
        "number": "#f0b688",
        "function": "#86b0f5",
        "type": "#80cfc6",
        "constant": "#f0b688",
        "property": "#e6a8b4",
        "variable": "#e4e4e7",
        "punctuation": "#a6a8b0",
        "tag": "#86b0f5",
        "attribute": "#e2c27f",
    },
}

LIGHT = {
    "name": "Quite Light",
    "mode": "light",
    "content": "#f6f6f3",
    "chrome": "#eeeeea",
    "raised": "#fbfbf9",
    "bubble": "#e8e8e3",
    "ink": "#000000",
    "text": "#26272b",
    "muted": "#5f6068",
    "accent": "#3461c1",
    "success": "#2d7a4c",
    "danger": "#c0402c",
    "warning": "#946400",
    "magenta": "#7b4cbc",
    "cyan": "#0f7a76",
    "syntax": {
        "comment": "#7f8189",
        "keyword": "#7b4cbc",
        "string": "#2e7a44",
        "number": "#b0571a",
        "function": "#2f5db5",
        "type": "#0f7a76",
        "constant": "#b0571a",
        "property": "#a23f58",
        "variable": "#26272b",
        "punctuation": "#5c5e66",
        "tag": "#2f5db5",
        "attribute": "#876000",
    },
}


def readable(palette: dict) -> dict:
    """Returns the palette with every text colour at or above its contrast target on the content colour."""
    content = palette["content"]
    fixed = dict(palette)
    fixed["text"] = reach_contrast(palette["text"], content, TEXT_MIN)
    fixed["muted"] = reach_contrast(palette["muted"], palette["chrome"], MUTED_MIN)
    fixed["accent"] = reach_contrast(palette["accent"], content, TEXT_MIN)
    for key in ("success", "danger", "warning", "magenta", "cyan"):
        fixed[key] = reach_contrast(palette[key], content, TEXT_MIN)
    fixed["syntax"] = {name: reach_contrast(color, content, SYNTAX_MIN) for name, color in palette["syntax"].items()}
    return fixed


def theme_colors(palette: dict) -> dict:
    dark = palette["mode"] == "dark"
    ink = palette["ink"]
    hairline = with_alpha(ink, 0.075 if dark else 0.09)
    input_line = with_alpha(ink, 0.14 if dark else 0.16)
    hover = with_alpha(ink, 0.045 if dark else 0.045)
    active = with_alpha(ink, 0.075 if dark else 0.07)
    on_accent = "#101114" if dark else "#ffffff"
    on_light_badge = "#1a1b1e" if dark else "#ffffff"
    return {
        "background": palette["content"],
        "foreground": palette["text"],
        "border": hairline,
        "input.border": input_line,
        "ring": with_alpha(palette["accent"], 0.75),
        "caret": palette["accent"],
        "selection.background": with_alpha(palette["accent"], 0.28 if dark else 0.22),
        "accent.background": active,
        "accent.foreground": palette["text"],
        "muted.background": with_alpha(ink, 0.03),
        "muted.foreground": palette["muted"],
        "primary.background": palette["text"],
        "primary.hover.background": with_alpha(palette["text"], 0.88),
        "primary.active.background": with_alpha(palette["text"], 0.78),
        "primary.foreground": palette["chrome"],
        "secondary.background": palette["bubble"],
        "secondary.hover.background": with_alpha(ink, 0.08 if dark else 0.07),
        "secondary.active.background": with_alpha(ink, 0.11 if dark else 0.1),
        "secondary.foreground": palette["text"],
        "popover.background": palette["raised"],
        "popover.foreground": palette["text"],
        "list.background": palette["chrome"],
        "list.hover.background": hover,
        "list.active.background": active,
        "list.active.border": "#00000000",
        "list.even.background": palette["chrome"],
        "list.head.background": palette["chrome"],
        "sidebar.background": palette["chrome"],
        "sidebar.foreground": palette["text"],
        "sidebar.border": hairline,
        "sidebar.accent.background": active,
        "sidebar.accent.foreground": palette["text"],
        "sidebar.primary.background": palette["text"],
        "sidebar.primary.foreground": palette["chrome"],
        "title_bar.background": palette["chrome"],
        "title_bar.border": hairline,
        "status_bar.background": palette["chrome"],
        "status_bar.border": hairline,
        "tab_bar.background": palette["chrome"],
        "tab.background": palette["chrome"],
        "tab.foreground": palette["muted"],
        "tab.active.background": palette["content"],
        "tab.active.foreground": palette["text"],
        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": with_alpha(ink, 0.14 if dark else 0.18),
        "scrollbar.thumb.hover.background": with_alpha(ink, 0.24 if dark else 0.28),
        "link": palette["accent"],
        "link.hover": palette["accent"],
        "link.active": palette["accent"],
        "danger.background": palette["danger"],
        "danger.foreground": on_accent if dark else "#ffffff",
        "success.background": palette["success"],
        "success.foreground": on_light_badge,
        "warning.background": palette["warning"],
        "warning.foreground": on_light_badge,
        "info.background": palette["accent"],
        "info.foreground": on_light_badge,
        "base.red": palette["danger"],
        "base.green": palette["success"],
        "base.yellow": palette["warning"],
        "base.blue": palette["accent"],
        "base.magenta": palette["magenta"],
        "base.cyan": palette["cyan"],
        "window.border": hairline,
    }


def theme_highlight(palette: dict) -> dict:
    syntax = {name: {"color": color} for name, color in palette["syntax"].items()}
    syntax["comment"]["font_style"] = "italic"
    return {
        "editor.background": palette["content"],
        "editor.foreground": palette["text"],
        "created": palette["success"],
        "modified": palette["warning"],
        "deleted": palette["danger"],
        "error": palette["danger"],
        "warning": palette["warning"],
        "success": palette["success"],
        "info": palette["accent"],
        "hint": palette["muted"],
        "syntax": syntax,
    }


def report(palette: dict) -> None:
    content, chrome = palette["content"], palette["chrome"]
    print(f"{palette['name']}: text {contrast(palette['text'], content):.1f}:1, muted on chrome {contrast(palette['muted'], chrome):.1f}:1, "
          f"muted on content {contrast(palette['muted'], content):.1f}:1, accent {contrast(palette['accent'], content):.1f}:1")
    worst = min(palette["syntax"].items(), key=lambda item: contrast(item[1], content))
    print(f"  lowest syntax colour: {worst[0]} {contrast(worst[1], content):.1f}:1")


def main() -> None:
    target = Path(sys.argv[1])
    themes = []
    for palette in (readable(DARK), readable(LIGHT)):
        report(palette)
        themes.append({"name": palette["name"], "mode": palette["mode"], "colors": theme_colors(palette), "highlight": theme_highlight(palette)})
    document = {"name": "Quite", "author": "Mirai", "themes": themes}
    target.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")


main()
