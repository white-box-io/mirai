# Editor and file tree

## File tree

- Toggle with **Ctrl+Shift+E**. Git colors show changed and new files.
- Drag the scrollbar, or use the **top** and **bottom** arrows beside Refresh.
- Keys: arrows move, Enter opens, F2 renames, Delete deletes, Ctrl+C / Ctrl+X / Ctrl+V copy, cut and paste, Ctrl+D duplicates.
- Ctrl+Alt+C copies the full path, Ctrl+Alt+Shift+C the relative path.
- Right-click for the full menu. Linked projects also get server items: Fast Backup, Download, Upload, Diff with Server.

## Go to file

**Ctrl+P** finds a file by name. File links in replies and tool rows open in the editor.

## Editor

- Syntax colors, line numbers, indent guides.
- **Ctrl+S** saves, **Ctrl+W** closes the tab.
- Right-click a tab: the file menu plus Close, Close others, Close all.

## Language servers

Started on demand per language and stopped after 10 idle minutes. **F12** goes to definition, **Ctrl+Space** shows completions. Switch each language on or off in Settings → Appearance.

## Word wrap

Settings → Appearance → Word wrap. On by default.

## Format on save (Prettier)

Settings → Appearance → Format on save. On Ctrl+S Mirai runs Prettier with your `.prettierrc`:

- The project's own copy (`node_modules/prettier`) first, else a global one (`npm i -g prettier`).
- File types Prettier does not know are left as they are.
- If you type while it formats, your edit wins and the format is skipped.
