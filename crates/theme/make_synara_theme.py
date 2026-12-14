"""Builds assets/synara.json: Synara's look (apps/web/src/index.css tokens) on gpui-kit's theme keys.

Neutral greys, hairline borders made from black/white alpha, no colored selection: the same
calm surfaces as the Synara app. Edit the two palettes below, then run:
    python crates/theme/make_synara_theme.py
"""

import json
from pathlib import Path

ASSETS = Path(__file__).parent / "assets"

LIGHT = {
    "background": "#fcfcfc",
    "foreground": "#262626",
    "surface": "#ffffff",
    "sidebar": "#f7f7f7",
    "muted_foreground": "#686868",
    "hairline": "#0d0d0d12",
    "input": "#00000014",
    "hover": "#0d0d0d08",
    "active": "#0d0d0d08",
    "muted": "#0d0d0d0a",
    "primary": "#171717",
    "primary_hover": "#262626",
    "primary_foreground": "#ffffff",
    "ring": "#a3a3a3",
    "selection": "#5170ff33",
    "danger": "#ef4444",
    "success": "#10b981",
    "warning": "#f59e0b",
    "info": "#526fff",
    "scrollbar": "#0000001f",
}

DARK = {
    "background": "#0e0e0e",
    "foreground": "#f5f5f5",
    "surface": "#141414",
    "sidebar": "#111111",
    "muted_foreground": "#818181",
    "hairline": "#fcfcfc12",
    "input": "#ffffff14",
    "hover": "#fcfcfc07",
    "active": "#fcfcfc0a",
    "muted": "#fcfcfc02",
    "primary": "#f5f5f5",
    "primary_hover": "#e5e5e5",
    "primary_foreground": "#171717",
    "ring": "#737373",
    "selection": "#6073cc4d",
    "danger": "#f05252",
    "success": "#10b981",
    "warning": "#f59e0b",
    "info": "#6073cc",
    "scrollbar": "#ffffff1f",
}


def colors(palette: dict) -> dict:
    p = palette
    return {
        "background": p["background"],
        "foreground": p["foreground"],
        "border": p["hairline"],
        "input.border": p["input"],
        "ring": p["ring"],
        "caret": p["foreground"],
        "selection.background": p["selection"],
        "accent.background": p["hover"],
        "accent.foreground": p["foreground"],
        "muted.background": p["muted"],
        "muted.foreground": p["muted_foreground"],
        "primary.background": p["primary"],
        "primary.hover.background": p["primary_hover"],
        "primary.active.background": p["primary"],
        "primary.foreground": p["primary_foreground"],
        "secondary.background": p["hover"],
        "secondary.hover.background": p["active"],
        "secondary.active.background": p["active"],
        "secondary.foreground": p["foreground"],
        "popover.background": p["surface"],
        "popover.foreground": p["foreground"],
        "list.background": p["surface"],
        "list.hover.background": p["active"],
        "list.active.background": p["hover"],
        "list.active.border": "#00000000",
        "list.even.background": p["surface"],
        "list.head.background": p["surface"],
        "sidebar.background": p["sidebar"],
        "sidebar.foreground": p["foreground"],
        "sidebar.border": p["hairline"],
        "sidebar.accent.background": p["active"],
        "sidebar.accent.foreground": p["foreground"],
        "sidebar.primary.background": p["primary"],
        "sidebar.primary.foreground": p["primary_foreground"],
        "title_bar.background": p["sidebar"],
        "title_bar.border": p["hairline"],
        "status_bar.background": p["sidebar"],
        "status_bar.border": p["hairline"],
        "tab_bar.background": p["sidebar"],
        "tab.background": p["sidebar"],
        "tab.foreground": p["muted_foreground"],
        "tab.active.background": p["background"],
        "tab.active.foreground": p["foreground"],
        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": p["scrollbar"],
        "scrollbar.thumb.hover.background": p["input"],
        "link": p["info"],
        "link.hover": p["info"],
        "link.active": p["info"],
        "danger.background": p["danger"],
        "danger.foreground": "#ffffff",
        "success.background": p["success"],
        "success.foreground": "#ffffff",
        "warning.background": p["warning"],
        "warning.foreground": "#171717",
        "info.background": p["info"],
        "info.foreground": "#ffffff",
        "base.red": p["danger"],
        "base.green": p["success"],
        "base.yellow": p["warning"],
        "base.blue": p["info"],
        "base.magenta": "#a855f7",
        "base.cyan": "#06b6d4",
        "window.border": p["hairline"],
    }


def theme(name: str, mode: str, palette: dict, highlight: dict) -> dict:
    # Colours only: fonts and radius come from the base constants in theme.rs.
    return {
        "name": name,
        "mode": mode,
        "colors": colors(palette),
        "highlight": highlight,
    }


def main() -> None:
    # Code colours stay Mirai's: only the surfaces change.
    mirai = json.loads((ASSETS / "mirai.json").read_text(encoding="utf-8"))
    highlight = {entry["mode"]: entry["highlight"] for entry in mirai["themes"]}
    family = {
        "name": "Synara",
        "author": "Mirai, on Synara's tokens (apps/web/src/index.css)",
        "themes": [
            theme("Synara Dark", "dark", DARK, highlight["dark"]),
            theme("Synara Light", "light", LIGHT, highlight["light"]),
        ],
    }
    (ASSETS / "synara.json").write_text(json.dumps(family, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
