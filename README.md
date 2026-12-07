# MotN Translator Toolkit

🇬🇧 English · [🇺🇦 Українська](README.uk.md)

A small Windows tool for localizing the game **MotN**: it converts the game's text and texture files to editable formats and back, and helps to build bitmap fonts for new alphabets (for example Cyrillic).

One executable, no dependencies, no installer. It has a graphical interface and a command line.

| Tool | What it does |
|---|---|
| **STR ⇄ TXT** | Exports the game's `.str` string tables to a plain-text file (one line per string) and imports the translated text back. |
| **TEX ⇄ DDS** | Converts KTEX textures (`.tex`) to DDS (DXT5) and back. |
| **FNT generator** | Builds a BMFont `.fnt` file from a glyph atlas in DDS format. |
| **Glyph editor** | A visual tool for choosing glyphs on the atlas by hand and assigning characters to them. |

> The interface and all program messages are in Ukrainian.

## Build

Requirements: Windows and a [Rust](https://rustup.rs) toolchain (the `gnu` and `msvc` toolchains both work; no extra tools are needed).

```
cargo build --release
```

The executable is `target\release\motn-translator-toolkit.exe`.

Run the tests with `cargo test`. They use the sample files in `test\`.

## Quick start (GUI)

Run the exe without arguments, or double-click it.

* Drag a file into the window, or press **Обрати файл…** (Choose file). The action button changes with the file type:
  * `.str` → **Export STR → TXT**
  * `.txt` → **Import TXT → STR**
  * `.tex` → **Convert TEX → DDS**
  * `.dds` → **Convert DDS → TEX**
* **Редактор гліфів…** (Glyph editor) opens the glyph editor; if a `.dds` is selected, it is loaded right away.

You can also drop one or several files onto the exe itself. The action is chosen by the extension.

## Command line

```
motn-translator-toolkit                                  GUI
motn-translator-toolkit export file.str                  -> file.str.txt
motn-translator-toolkit import file.str.txt [file.str]   -> NEW_file.str
motn-translator-toolkit file.tex                         -> file.dds + file.ktex
motn-translator-toolkit file.dds                         -> file.tex_NEW
motn-translator-toolkit fnt atlas.dds [options]          -> atlas.fnt
motn-translator-toolkit editor [atlas.dds]               glyph editor
```

When several files are given (`a.tex b.tex c.str`), each is processed by its extension. The exit code is `1` if any of them failed.

## STR ⇄ TXT

`export` writes `file.str.txt`: **UTF-16 LE with BOM, CRLF line endings, one line per string**, the same layout as the original translation files. Line breaks inside a string are written as tags:

| Tag | Meaning |
|---|---|
| `<cf>` | `CR LF` (`\r\n`) |
| `<lf>` | `LF` (`\n`) |
| `<cr>` | `CR` (`\r`) |

Translate the text, **keep the number and order of lines**, and run `import`. The result is saved next to the original as `NEW_file.str`; the original is never modified. If the `.str` file name is not given, it is derived from the text file name (`file.str.txt` → `file.str`).

* Import accepts UTF-16 (LE/BE with BOM) and UTF-8 (with or without BOM) text files.
* Fewer lines than strings is an error. Extra lines are ignored with a warning.
* String IDs and everything after the string table are copied unchanged.

## TEX ⇄ DDS

* `file.tex` → `file.dds` (DXT5) **and** `file.ktex`. The `.ktex` file holds 6 header bytes whose meaning is unknown; they are needed to rebuild the texture.
* `file.dds` → `file.tex_NEW`. The 6 bytes are read from `file.ktex` next to it; if it is missing, zeros are used and a warning is shown.
* Only **DXT5** is supported. A DDS in another format is rejected with an error.

Edit the `.dds` in any graphics editor that supports DXT5, keep the image size, convert back, and rename `file.tex_NEW` to `file.tex`.

Converting every sample `.tex` from `test\texdds` to DDS and back reproduces the original files byte for byte.

## FNT generator

```
motn-translator-toolkit fnt atlas.dds [--template old.fnt] [--chars chars.txt] [--grid 64x64]
        [-o out.fnt] [--thr 16] [--min-px 3] [--tol 2]
        [--face Name] [--size 32] [--line-height N] [--base N] [--page-file name]
```

The generator reads only the **alpha channel** of the atlas (DXT5, DXT3 or 32-bit RGBA DDS), finds glyph rectangles, and writes a BMFont XML file.

| Option | Meaning |
|---|---|
| `--template old.fnt` | An existing `.fnt`. Glyphs of the template are matched with the rectangles found in the image (they keep their offsets and advance); kerning pairs and headers are kept. |
| `--chars chars.txt` | Characters for rectangles that match nothing in the template, assigned in reading order. Characters already in the template are skipped. |
| `--grid 64x64` | Cut the atlas into a fixed grid instead of searching for glyph shapes. |
| `-o out.fnt` | Output file (default: next to the DDS, `.fnt`). |
| `--thr` | Alpha threshold, 0–255 (default 16). |
| `--min-px` | Ignore shapes smaller than this many pixels (default 3). |
| `--tol` | Matching tolerance in pixels (default 2). |
| `--face`, `--size`, `--line-height`, `--base` | Font header values when there is no template. |
| `--page-file name` | Texture name written to the `.fnt` (default: the template's, or the DDS name). |

Shapes that are not connected (for example the dot and the stem of `і`) are found as separate rectangles. Use the glyph editor to join them.

## Glyph editor

Open it from the main window or run `motn-translator-toolkit editor [atlas.dds]`.

**Mouse**

| Action | Result |
|---|---|
| Left click | Select the glyph under the cursor |
| Left drag | Draw a glyph by hand. The frame snaps to the pixels inside the area. Rectangles it overlaps are replaced (the assigned character is kept), so parts of a letter can be joined |
| Right drag | Move the view |
| Mouse wheel / **+** / **−** / **Вмістити** | Zoom / fit the whole atlas |

Frame colors: **yellow** — no character yet, **green** — character assigned, **red** — selected.

**Typical workflow**

1. **Відкрити DDS…** and load the atlas (`threshold`, `min pixels` and `grid` fields control the automatic search; press **Знайти гліфи автоматично** to repeat it, which discards manual edits).
2. Fix the rectangles: join, redraw or delete (**Видалити вибраний гліф**) wrong ones.
3. Select a glyph, type its character in the **Символ** field and press **Призначити**. The character can be a single letter, `U+0410`, `0x410` or a decimal code. After each assignment the next glyph without a character is selected, so you can go through the atlas in order. **Скинути** removes the character.
4. Optionally choose a **Шаблон .fnt** (template) and/or a **Файл символів** (characters file); they work as the `--template` and `--chars` options above. Characters assigned by hand take priority.
5. **Зберегти .fnt…**. Rectangles without a character (and not matched with the template) are skipped, and the log says how many.

## Limitations

* Windows only.
* Whether the game accepts the produced `.str`, `.tex` and `.fnt` files has not been verified here. Round trips are verified byte for byte only on the sample files, so always keep backups and test in the game.
* DDS: only DXT5 for TEX conversion; DXT5, DXT3 and 32-bit RGBA for the FNT generator.

## Project layout

```
src/main.rs     command line, dispatch by file type, STR ⇄ TXT
src/ktex.rs     TEX ⇄ DDS
src/fnt.rs      DDS alpha decoding, glyph search, BMFont generation
src/glyphs.rs   glyph editor logic and rendering (no UI code)
src/editor.rs   glyph editor window
src/gui.rs      main window
test/           sample files used by the tests
```
