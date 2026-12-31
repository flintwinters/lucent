# Lucent editing guide

The inventory follows Micro's [default keys](https://github.com/micro-editor/micro/blob/master/runtime/help/defaultkeys.md), [actions](https://github.com/micro-editor/micro/blob/master/runtime/help/keybindings.md), [commands](https://github.com/micro-editor/micro/blob/master/runtime/help/commands.md) and [options](https://github.com/micro-editor/micro/blob/master/runtime/help/options.md). It groups actions by the work they do.

## Move and select

- Arrows move. Hold Shift to extend a selection with movement keys.
- Ctrl+Left/Right or Alt+B/F move by word. Ctrl+Alt+Left/Right move by subword.
- Home toggles indentation and column one. End goes to line end. Alt+Left/Right or Alt+A/E go to line edges.
- Alt+{ and Alt+} jump paragraphs. Ctrl+Home/End or Ctrl+Up/Down jump to file edges.
- Page Up/Down move a page. Alt+Page Up/Down move half a page.
- Ctrl+L jumps to a line or line:column. Ctrl+E accepts goto and relative jump.
- Click to place, drag to select, double-click for a word, triple-click for a line. Scroll with the wheel.
- Ctrl+A selects all. Escape clears extra cursors, selection and search highlighting.

## Edit

- Type to replace selections. Enter inherits indentation. Insert toggles overwrite.
- Backspace and Delete erase backward and forward. Add Ctrl for words or Ctrl+Alt for subwords. Alt+Backspace erases a word.
- Ctrl+C/X/V copy, cut and paste. Ctrl+K cuts a line. Ctrl+D duplicates a selection or line.
- Alt+Up/Down move lines. Tab indents or inserts a tab. Shift+Tab outdents.
- Ctrl+Z undoes. Ctrl+Y or Ctrl+Shift+Z redoes. Older terminals may send Ctrl+Z for both Z shortcuts.
- Ctrl+U starts or stops recording. Ctrl+J plays the last macro.

## Multiple cursors

- Alt+N selects a word or adds the next occurrence. Alt+X skips one. Alt+Shift+X skips backward.
- Alt+Shift+Up/Down add adjacent cursors. Alt+M places cursors at selected line starts.
- Ctrl+click adds a cursor. Alt+P removes the last. Alt+C keeps only the first.

## Find and change

- Ctrl+F searches as you type. Enter accepts and Escape cancels. Ctrl+N/P repeat forward or backward.
- Ctrl+E opens the command prompt. Tab completes commands. Up and Down recall commands.

## Files

- Ctrl+S or F2 saves. Ctrl+O opens notes. Ctrl+Q, F4 or F10 quits.
- F1 or Ctrl+G shows help. F3 and F7 find. Ctrl+R toggles line numbers.

## Scope

Lucent edits one UTF-8 Markdown file at a time. Micro also offers tabs, splits, multi-file save, shell filters, plugins, configurable bindings, persistent history, backups, alternate encodings and external version-control integration. These are outside this single-buffer editing inventory.
