# Envelist

A minimal, local-only notes and todo desktop app. Plain-text entries, a checkbox
when you need one, an archive that fills itself as you tick things off, and a
small report on what you finished.

Rust + [`eframe`/`egui`](https://github.com/emilk/egui), one native window that
opens at 1000×680 and resizes down to 720×480. Dark theme only. No accounts and
no built-in sync. Envelist talks to GitHub only when you ask it to check for or
download an update from Preferences.

| Todo | Notes |
|---|---|
| ![Todo](docs/screenshots/todo.png) | ![Notes](docs/screenshots/notes.png) |
| **Archived** | **Reports** |
| ![Archived](docs/screenshots/archived.png) | ![Reports](docs/screenshots/reports.png) |
| **Preferences** | **Rail collapsed to icons** |
| ![Preferences](docs/screenshots/preferences.png) | ![Rail collapsed](docs/screenshots/rail-collapsed.png) |

## Download

Grab the build for your platform from the
[latest release](https://github.com/CrazyOldWizard/envelist/releases/latest).

| Platform | Asset | How to run |
|---|---|---|
| Windows 10/11 (x64) | `envelist-<version>-windows-x64.zip` | Unzip, run `envelist.exe`. No installer, no admin rights. |
| Windows 10/11 (x64) | `envelist-<version>-windows-x64.exe` | The standalone executable used by the in-app updater. It is the same `envelist.exe` without the README. |
| Linux (x86_64) | `envelist-<version>-linux-x86_64.AppImage` | `chmod +x` and run. |
| Linux (x86_64) | `envelist-<version>-linux-x86_64.tar.gz` | Binary + README; uses your system's X11/Wayland and GL libraries. |
| macOS 11+ | `envelist-<version>-macos-universal.zip` | `Envelist.app`, universal (Apple Silicon + Intel). |

The builds are **not code-signed**:

- **Windows** may show a SmartScreen warning the first time — *More info →
  Run anyway*.
- **macOS** Gatekeeper will block an unsigned download — right-click the app →
  *Open*, or run `xattr -dr com.apple.quarantine Envelist.app`.

## How it works

The left rail is the only navigation; there are four routes.

- **Todo** — open todos with a checkbox and a compact age. Tick one and the row
  shows as done for the configured tick delay (600 ms by default), then leaves
  the list. `Ctrl+Z` within five seconds brings it back.
- **Notes** — plain text rows, no checkbox, relative timestamps. Notes can span
  lines: `Shift+Enter` adds one and the field grows; `Enter` saves.
- **Archived** — done todos, newest first. Restore puts one back in Todo. The
  search field filters the archive.
- **Reports** — four counters over the last 7 days, 30 days or all time, a
  completed-per-day chart, and CSV export of the current report.

`Ctrl+K` opens **Search** over the content area. It matches text across open
todos, notes and the archive; click a result (or press `Enter` for the first) to
jump to its list, and `Esc` closes it.

Long entries wrap and their row grows to fit, so nothing is ever cut off.
Inline edits grow the same way as you type, including across wrapped lines.

Every row starts with a small color dot. Click it to cycle through
none → red → yellow → green → blue → none; the color is saved with the entry,
so it survives restarts and syncs nowhere.

Every row can be **edited** (double-click it, or use the pencil that appears on
hover), **copied** (the copy icon, or `Ctrl+C` while hovering) and **deleted**
(the trash icon, confirmed inline in the row). Editing happens in place:
`Enter` saves, `Esc` cancels, clicking away saves.

The gear at the bottom of the rail opens **Preferences** in the content area. The
row of icons above it collapses the rail to icons only (64 px), giving the lists
the rest of the width.

Archiving is derived, not stored: a todo appears under Archived because its
`done` flag is set. Ticking never destroys anything, and restoring is just the
inverse of ticking.

An entry is one block of plain text:

```
id · text · kind: todo | note · done · created_at · done_at · tag
```

`done_at` is set when an entry is ticked and cleared on undo or restore. `tag`
is `red`, `yellow`, `green` or `blue` when a color dot is set and omitted
otherwise.

## Keyboard

| Key | Action |
|---|---|
| `Enter` | Save the entry (composer or inline edit) and open the next line |
| `Shift+Enter` | Insert a new line in a note; the notes field grows as it fills |
| `Esc` | Close the composer, or cancel an inline edit |
| `Ctrl+Z` | Undo the last tick, within five seconds |
| `Ctrl+N` | New note — jumps to Notes and focuses the composer |
| `Ctrl+R` | Run the report — jumps to Reports and refreshes it |
| `Ctrl+Shift+R` | Restore the hovered archived row |
| `Ctrl+C` | Copy the text of the row you are hovering over (Todo, Notes or Archived) |
| `Backspace` | Ask to delete the hovered archived row |
| `Ctrl+K` | Search every entry; `Enter` opens the first match, `Esc` closes |

Hovering any row reveals its actions: restore (Archived), edit, copy and delete.

## Preferences

- The gear at the bottom-left of the rail opens **Preferences** in the content
  area; `Esc` or any tab returns to the lists. Everything saves automatically.
- The button above the gear collapses the rail to icons only; the choice is
  remembered.

- **Size** — the body size, from 11 to 20 px. The whole type scale follows it.
- **Font** — any family installed on the machine, or the bundled Inter.
- **Clock** — archived times use a 12-hour clock by default; choose 24-hour here.
- **Alternate rows** — every second row from the bottom in Todo and Notes uses
  the slightly different **Alternate row** color, which can be changed under
  **Colors**. Anchoring at the bottom keeps existing rows' colors stable when a
  new row is added at the top.
- **Tick delay** — how long a ticked todo stays visible before leaving the list,
  from 0 to 5 seconds. At 0 it leaves immediately; `Ctrl+Z` still restores it
  for five seconds.
- **Data folder** — shows the JSON file in use. *Change folder…* points Envelist
  at another folder, for example one inside Dropbox, Google Drive or Syncthing;
  *Use default folder* returns to `Documents/Envelist`. If the chosen folder
  already contains `envelist.json`, that database is opened after a
  confirmation. If it does not, the current entries are copied there first. The
  previous file is never deleted.
- **Colors** — every token in the theme can be overridden, with a live preview.
  Each token has editable **hex** and **rgb** fields next to its swatch, so a
  value can be typed as well as picked. Unset tokens keep the design value, and
  **Reset colors** clears the overrides.
- **Done** — sits at the bottom right of the window and closes Preferences. The
  running version is shown at the very bottom of the page, just before it.
- **Stay on top** — keeps the window above other windows.
- **Placement** — *Center on this screen*, plus automatic restore of the last
  size and position.
- **Updates** — *Check for updates* asks the public GitHub releases API for the
  latest published release and offers its release page. On Windows x64 there is
  also an **Update Envelist** button. It checks for a newer release, then asks
  whether to download it. Once its SHA-256 digest matches the published
  release, it asks separately whether to restart Envelist and replace the
  current executable with `envelist.exe` in the same folder. If you started a
  versioned standalone download, that copy is removed after the new
  `envelist.exe` starts, so point shortcuts at `envelist.exe`. Cancelling
  either prompt changes nothing; a downloaded update that has not been
  installed is kept only in Preferences until Envelist closes or you choose
  **Discard download**. The JSON database and settings are never replaced.
  This button is not shown on Linux or macOS.
- **Rail** — the collapse button above the gear toggles icons-only mode; the
  setting is remembered.

The last window size and position are remembered. On startup the saved rectangle
is checked against the connected monitors; if it no longer intersects one (the
monitor was unplugged, for example), the window reopens at the same size,
centered on the primary display.

Preferences live in the OS config folder, separate from your entries:

| OS | Path |
|---|---|
| Windows | `%APPDATA%\Envelist\settings.json` |
| Linux | `~/.config/Envelist/settings.json` |
| macOS | `~/Library/Application Support/Envelist/settings.json` |

It is plain JSON, so it can be copied between machines or deleted to go back to
the defaults. Unknown keys are preserved: a preference written by a newer build
survives a save from an older one.

On macOS the hints read `⌘` and `⌫`; the same bindings work on both platforms.

## Where your data lives

`Documents/Envelist/envelist.json` — on Windows typically
`C:\Users\<you>\Documents\Envelist\envelist.json`, and the same folder inside your
home directory on macOS and Linux. If no Documents folder can be found it falls
back to the platform's app-data directory.

To use another folder, open **Preferences → Data → Change folder…**. Envelist
always looks for `envelist.json` inside the chosen folder, and remembers the
folder as `data_dir` in `settings.json`. A folder that already contains a
database is opened (you are asked to confirm first); a folder without one gets
a copy of the entries currently in the app. The old file is left in place, so
you can switch back or delete it when you are ready.

This makes manual syncing possible with any tool that syncs a folder: put the
database folder inside Dropbox, Google Drive, Syncthing, or similar, and choose
that same folder on each machine. Envelist itself does not talk to those
services. Changes another machine makes to the file are only read when Envelist
starts, so restart it after a sync arrives, and avoid editing on two machines at
the same time (the last file written wins).

Set `ENVELIST_DATA_DIR` to keep the store somewhere else (a portable setup, or a
throwaway folder for testing); the app then reads and writes
`$ENVELIST_DATA_DIR/envelist.json`. This environment variable overrides the Data
folder preference for that launch, and the folder controls in Preferences are
disabled while it is set.

Writes are atomic (temp file + rename) after every change. Keeping the file in
Documents means whatever backs that folder up — including OneDrive or iCloud
Drive — also backs up your entries. macOS asks once for permission to access
Documents. The app has no built-in sync and only touches the network when you
ask it to check GitHub for a newer release or download one.

The file is plain JSON, so it is easy to inspect, back up, or hand-edit:

```json
{
  "version": 1,
  "entries": [
    {
      "id": "0b1c…",
      "text": "Buy oat milk",
      "kind": "todo",
      "done": false,
      "created_at": "2026-05-12T09:30:00Z",
      "done_at": null,
      "tag": "red"
    }
  ]
}
```

## Reports

The period select cycles **7 days** (default) → **30 days** → **all time**.
Counters:

- **Completed** — todos ticked inside the window
- **Still open** — every open todo, with how many are older than a week
- **Notes written** — notes created inside the window
- **Avg. time to done** — mean `created_at → done_at` over completions in the window

Each card's delta line compares against the immediately preceding window of the
same length. The chart has one column per local day, today in primary and other
days in the selected fill; all-time charts longer than 31 days scroll
horizontally. **Export CSV** writes the current report (period, counters, one row
per day) as RFC 4180 CSV through a native save dialog.

## Build from source

```sh
cargo build --release
cargo run --release
```

The binary is `target/release/envelist`.

Prerequisites:

- **All platforms** — Rust stable. Linux also needs X11/Wayland and GL
  development headers, for example on Debian/Ubuntu:

  ```sh
  sudo apt install libxkbcommon-dev libwayland-dev libx11-dev libxi-dev \
      libxcursor-dev libxrandr-dev libxinerama-dev libgl1-mesa-dev
  ```

- **Windows** — the MSVC toolchain (`rustup default stable-msvc`).
- **macOS** — Xcode command line tools.

Fonts, icons and the Windows version resource are compiled in; there is no
runtime data to install.

## Project layout

```
src/
  main.rs            window setup, icon, entry point
  theme.rs           every color, type size, spacing and radius token
  app.rs             route state, keyboard map, tick/undo windows
  model.rs           entries, JSON store, atomic save
  settings.rs        preferences, window geometry validation, system fonts
  reports.rs         period windows, counters, per-day series, CSV
  update.rs          GitHub release check, run off the UI thread
  components/        Button, Checkbox, Input, Tab, Entry row, Icon, Stat card
  screens/           rail, chrome, Todo, Notes, Archived, Reports, Preferences,
                     empty states
  text.rs            text layout helpers (explicit line heights)
  platform.rs        platform-specific shortcut glyphs
  time_fmt.rs        relative times, compact durations
assets/fonts/        Inter + JetBrains Mono (embedded)
assets/icons/        icon set generated from the design's logo
design/              the FigCraft design file this implements
docs/screenshots/    the images above
LICENSE              MIT
```

## Design

The visual design is a FigCraft file, committed at
[`design/Simple Note App.figcraft`](design/Simple%20Note%20App.figcraft) so the
implementation and the source stay in one place. It is provenance only — the
build never reads it.

- `src/theme.rs` is the single source of truth for color, type, spacing and
  radii. No screen hardcodes a hex value or a type size.
- `figcraft.connect.json` maps each design component and screen (by node id) to
  the Rust file that implements it.
- The seven components in `src/components` correspond one-to-one with the design
  set: Button (3 styles × 3 states), Checkbox (3 states), Input (2), Tab (3),
  Entry row (4 states, plus inline edit and delete confirmation), Icon (Lucide,
  16 px, 1.5 px stroke) and Stat card. The row grew two hover actions (edit,
  delete) and a variable height for wrapped text, which the design set does not
  cover.
- The design's `Text subtle` token is `#A0A6AF`, not the `#80848E` from some
  older Discord-derived palettes; the latter measures 3.38:1 on the background
  and would fail the contrast rule the app holds itself to.
- The Preferences page has no counterpart in the design set. It reuses the same
  topbar, padding, divider, cards and controls rather than introducing new
  components.

## Accessibility

- Text tokens are asserted against WCAG AA (4.5:1) in `theme::tests`.
- Focused controls draw a 2 px focus ring.
- Hit areas grow to 44 px where the layout allows it: buttons and 38 px rows
  reach 44 px tall, the 18 px checkbox reaches 44 px wide inside its row. Tabs
  are 204×40 (36 px plus the 4 px gap) because 44 px would overlap the
  neighbouring tab.
- Icons are Lucide outlines at 16 px / 1.5 px stroke. No emoji, no hand-drawn
  paths.

## Not included

- Empty states for Notes and Reports (only Todo and Archived are designed).
- Installers (Inno Setup, `.dmg`, `.deb`) and code signing.
- Mobile layouts. The window is resizable down to 720×480; below that the four
  stat cards stop fitting side by side.

## Releasing

1. Bump `version` in `Cargo.toml`.
2. Commit, then tag `v<version>` and push the tag.
3. [`.github/workflows/release.yml`](.github/workflows/release.yml) builds
   Windows, Linux and macOS on native runners and opens a **draft** release with
   all five assets. Review it, edit the notes, publish. Keep the standalone
   Windows `.exe` asset: in-app updates on Windows use it and GitHub's SHA-256
   digest for that asset.

The workflow refuses a tag that does not match the Cargo version. Running it
manually (`workflow_dispatch`) builds everything without creating a release.

Every pull request runs [`.github/workflows/ci.yml`](.github/workflows/ci.yml):
formatting, clippy, the full test suite and a debug build. The suite includes a
settings round-trip fixture, so a change that drops or rewrites a stored
preference fails CI before it can reach a release.

## Licence

[MIT](LICENSE).

Bundled assets keep their own licences: Inter and JetBrains Mono are under the
SIL Open Font License 1.1 (see `assets/fonts`), and the icons are
[Lucide](https://lucide.dev), ISC licensed, consumed through the `egui-lucide`
crate.
