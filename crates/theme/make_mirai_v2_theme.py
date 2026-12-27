"""Builds assets/mirai_v2.json: the v2 design's colours (`_Memory/design-v2/frames`) on gpui-kit's theme keys.

Keep the two palettes in step with src/palette.rs. After an edit run:
    python crates/theme/make_mirai_v2_theme.py
"""

import json
from pathlib import Path

ASSETS = Path(__file__).parent / "assets"

DARK = {
    "panel": "#252629", "raised": "#2c2d31", "hover": "#303137", "active": "#35363c", "line": "#34353b",
    "line_strong": "#3b3c42", "text": "#f1f2f4", "text_soft": "#c3c5cb", "text_muted": "#9ea1ab",
    "ink_text": "#1d1e21", "ink_hover": "#ffffff", "ink_active": "#dcdee3",
    "accent": "#5b8cff", "accent_hover": "#739dff", "accent_active": "#3866e6", "link": "#8fb0ff",
    "selection": "#5b8cff52", "menu": "#2b2d33", "overlay": "#00000080", "thumb": "#ffffff1f", "thumb_hover": "#ffffff38",
    "red": "#ef7b74", "green": "#6fcf8f", "amber": "#e9b45c", "blue": "#7fb0ff", "magenta": "#c9a4ff", "cyan": "#74cfd6",
    "status_text": "#1d1e21", "switch_off": "#4a4c54", "field_line": "#3b3c42",
    "code": "#d5d7dd", "line_number": "#8a8d97", "current_line": "#ffffff09", "invisible": "#ffffff24",
    "keyword": "#c9a4ff", "string": "#a6d58b", "variable": "#8fc2ff", "comment": "#959aa6", "function": "#f0c77b",
    "number": "#f2a37d", "type": "#7fd0d6", "punctuation": "#d5d7dd",
}

LIGHT = {
    "panel": "#f4f4f6", "raised": "#fbfbfc", "hover": "#e9eaee", "active": "#e1e2e8", "line": "#dfe0e5",
    "line_strong": "#d2d4db", "text": "#1d1e22", "text_soft": "#3f4149", "text_muted": "#5d606a",
    "ink_text": "#fbfbfc", "ink_hover": "#33353c", "ink_active": "#0f1013",
    "accent": "#3866e6", "accent_hover": "#4b78f2", "accent_active": "#2c54c6", "link": "#2f5bd6",
    "selection": "#5b8cff40", "menu": "#fbfbfc", "overlay": "#1d1e2240", "thumb": "#1d1e2226", "thumb_hover": "#1d1e2242",
    "red": "#b52f2b", "green": "#1a6e3d", "amber": "#835700", "blue": "#2f5bd6", "magenta": "#7a3fc4", "cyan": "#0f7480",
    "status_text": "#fbfbfc", "switch_off": "#b9bcc6", "field_line": "#cdcfd7",
    "code": "#2a2c33", "line_number": "#7d808b", "current_line": "#1d1e220a", "invisible": "#1d1e2233",
    "keyword": "#7a3fc4", "string": "#3c7320", "variable": "#2459b8", "comment": "#666a75", "function": "#8a5a00",
    "number": "#a84a1c", "type": "#0f6b76", "punctuation": "#3f4149",
}


def status_colors(name: str, color: str, text: str) -> dict:
    return {f"{name}.background": color, f"{name}.hover.background": color, f"{name}.active.background": color, f"{name}.foreground": text}


def colors(p: dict) -> dict:
    return {
        "background": p["panel"], "foreground": p["text"], "border": p["line"], "input.border": p["field_line"],
        "ring": p["accent"], "caret": p["text"], "selection.background": p["selection"], "overlay": p["overlay"],
        "accent.background": p["hover"], "accent.foreground": p["text"],
        "muted.background": p["raised"], "muted.foreground": p["text_muted"],
        "primary.background": p["text"], "primary.hover.background": p["ink_hover"],
        "primary.active.background": p["ink_active"], "primary.foreground": p["ink_text"],
        "secondary.background": p["raised"], "secondary.hover.background": p["active"],
        "secondary.active.background": p["active"], "secondary.foreground": p["text"],
        "popover.background": p["menu"], "popover.foreground": p["text_soft"],
        "list.background": p["panel"], "list.hover.background": p["hover"], "list.active.background": p["active"],
        "list.active.border": "#00000000", "list.even.background": p["panel"], "list.head.background": p["panel"],
        "table.background": p["panel"], "table.head.background": p["panel"], "table.head.foreground": p["text_muted"],
        "table.even.background": p["panel"], "table.hover.background": p["hover"], "table.active.background": p["active"],
        "table.active.border": p["accent"], "table.row.border": p["line"],
        "sidebar.background": p["panel"], "sidebar.foreground": p["text_soft"], "sidebar.border": p["line"],
        "sidebar.accent.background": p["active"], "sidebar.accent.foreground": p["text"],
        "sidebar.primary.background": p["text"], "sidebar.primary.foreground": p["ink_text"],
        "title_bar.background": p["panel"], "title_bar.border": p["line"],
        "status_bar.background": p["panel"], "status_bar.border": p["line"],
        "tab_bar.background": p["panel"], "tab_bar.segmented.background": p["hover"],
        "tab.background": "#00000000", "tab.foreground": p["text_muted"],
        "tab.active.background": p["raised"], "tab.active.foreground": p["text"],
        "scrollbar.background": "#00000000", "scrollbar.thumb.background": p["thumb"],
        "scrollbar.thumb.hover.background": p["thumb_hover"],
        "switch.background": p["switch_off"], "switch.thumb.background": "#fbfbfc",
        "slider.background": p["accent"], "slider.thumb.background": "#fbfbfc", "progress.bar.background": p["accent"],
        "skeleton.background": p["hover"], "drag.border": p["accent"], "drop_target.background": p["accent"] + "26",
        "group_box.background": p["raised"], "group_box.foreground": p["text"], "group_box.title.foreground": p["text_muted"],
        "link": p["link"], "link.hover": p["link"], "link.active": p["link"],
        **status_colors("danger", p["red"], p["status_text"]), **status_colors("success", p["green"], p["status_text"]),
        **status_colors("warning", p["amber"], p["status_text"]), **status_colors("info", p["accent"], "#fbfbfc"),
        "base.red": p["red"], "base.green": p["green"], "base.yellow": p["amber"], "base.blue": p["blue"],
        "base.magenta": p["magenta"], "base.cyan": p["cyan"],
        "chart.1": p["accent"], "chart.2": p["green"], "chart.3": p["amber"], "chart.4": p["magenta"], "chart.5": p["cyan"],
        "window.border": p["line"],
    }


def highlight(p: dict) -> dict:
    syntax = {
        "comment": p["comment"], "keyword": p["keyword"], "boolean": p["keyword"], "string": p["string"],
        "string.escape": p["number"], "string.regex": p["number"], "number": p["number"], "function": p["function"],
        "type": p["type"], "constructor": p["type"], "constant": p["number"], "property": p["variable"],
        "variable": p["variable"], "variable.special": p["keyword"], "operator": p["punctuation"],
        "punctuation": p["punctuation"], "punctuation.bracket": p["punctuation"], "punctuation.delimiter": p["punctuation"],
        "tag": p["keyword"], "attribute": p["function"], "title": p["text"], "link_text": p["link"], "link_uri": p["link"],
    }
    return {
        "editor.background": p["panel"], "editor.foreground": p["code"], "editor.gutter.background": p["panel"],
        "editor.active_line.background": p["current_line"], "editor.line_number": p["line_number"],
        "editor.active_line_number": p["text_soft"], "editor.invisible": p["invisible"],
        "created": p["green"], "modified": p["amber"], "deleted": p["red"], "error": p["red"], "warning": p["amber"],
        "success": p["green"], "info": p["blue"], "hint": p["text_muted"],
        "syntax": {name: {"color": color} for name, color in syntax.items()},
    }


def build() -> dict:
    themes = [("Mirai v2 Dark", "dark", DARK), ("Mirai v2 Light", "light", LIGHT)]
    return {
        "name": "Mirai v2",
        "author": "Mirai: soft charcoal and soft light gray with one blue. Built by make_mirai_v2_theme.py.",
        "themes": [{"name": name, "mode": mode, "colors": colors(p), "highlight": highlight(p)} for name, mode, p in themes],
    }


if __name__ == "__main__":
    target = ASSETS / "mirai_v2.json"
    target.write_text(json.dumps(build(), indent=2) + "\n", encoding="utf-8", newline="\n")
    print(target)
