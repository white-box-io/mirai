"""Builds crates/theme/assets/mirai.json: GitHub Dark/Light (the classic, not Default) with a few more accent colors."""
import json
import sys

source_path, target_path = sys.argv[1], sys.argv[2]
with open(source_path, encoding="utf-8") as source:
    github = json.load(source)

by_name = {theme["name"]: theme for theme in github["themes"]}

DARK_ACCENTS = {
    "ring": "#2188ff",
    "caret": "#79b8ff",
    "selection.background": "#2188ff40",
    "accent.background": "#2188ff26",
    "primary.background": "#2188ff",
    "primary.hover.background": "#3a95ff",
    "primary.active.background": "#0366d6",
    "primary.foreground": "#ffffff",
    "secondary.hover.background": "#b392f01a",
    "list.active.background": "#2188ff2e",
    "list.active.border": "#79b8ff",
    "sidebar.accent.background": "#2188ff2e",
    "sidebar.primary.background": "#2188ff",
    "link": "#79b8ff",
    "link.hover": "#9ecbff",
    "link.active": "#79b8ff",
    "scrollbar.thumb.hover.background": "#b392f04d",
}

LIGHT_ACCENTS = {
    "ring": "#0366d6",
    "caret": "#0366d6",
    "selection.background": "#0366d633",
    "accent.background": "#0366d614",
    "primary.background": "#0366d6",
    "primary.hover.background": "#0360c6",
    "primary.active.background": "#005cc5",
    "secondary.hover.background": "#6f42c114",
    "list.active.background": "#0366d61a",
    "list.active.border": "#0366d6",
    "sidebar.accent.background": "#0366d61a",
    "link": "#0366d6",
    "link.hover": "#044289",
    "link.active": "#0366d6",
    "scrollbar.thumb.hover.background": "#6f42c140",
}


def mirai_theme(base_name, name, accents):
    theme = json.loads(json.dumps(by_name[base_name]))
    theme["name"] = name
    theme["colors"].update(accents)
    return theme


family = {
    "name": "Mirai",
    "author": "Mirai, on GitHub's colors (github-vscode-theme 6.3.5, MIT)",
    "themes": [
        mirai_theme("GitHub Dark", "Mirai Dark", DARK_ACCENTS),
        mirai_theme("GitHub Light", "Mirai Light", LIGHT_ACCENTS),
    ],
}
with open(target_path, "w", encoding="utf-8", newline="\n") as target:
    json.dump(family, target, indent=2)
    target.write("\n")
print("wrote", target_path)
