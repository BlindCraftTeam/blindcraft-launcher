# BlindCraft Launcher accessibility audit, 2026-12-15

## Fixed the same day

Checked in the live tree on Linux (AT-SPI), unless it says otherwise.

- **Keyboard model (Cause 1).** New module `keys.rs`:
  - Tab lists, radio groups, the Settings sections and the logo choices are each one Tab stop, with the arrow keys, Home and End inside.
  - Elsewhere the arrow keys no longer move focus. Menus, drop-downs, text fields and the slider keep them.
  - Escape no longer drops focus.
  - Escape in a text field, or during the Reset question, no longer closes Settings.
  - The View button is a menu button listing every view (Apps: Small, Medium or Large cards, or Table; Fonts and NVDA: Cards or Table). Table is the default view.
  - Not yet pressed through with real keys; covered by unit tests.
- **Tables (Cause 2).**
  - The Apps, Fonts and NVDA add-on tables set row and column counts and indices, a header row of named column headers, and a cell for every column in every row, named by what it shows. On Linux, Orca now gets real tables: rows, columns, each cell's position and its header.
  - Markdown tables are real tables.
  - The Storage app sizes are a list.
  - Windows: `vendor/accesskit_windows` adds UI Automation's Grid, GridItem, Table and TableItem. It compiles for Windows; it hasn't been run with NVDA.
  - Linux: `vendor/accesskit_unix` and `vendor/accesskit_atspi_common` add AT-SPI Table and TableCell.
- **Text you couldn't reach (Cause 3).**
  - Each item's details go on the buttons Tab reaches (app cards, font buttons, add-on buttons).
  - The Manage headings have their text.
  - Every page has a level 1 heading.
  - Long text areas (details, release notes, What's new, Announcements) are Tab stops you scroll with the arrow keys, Page Up and Page Down.
  - Markdown links are real links, lists are lists with their numbers, code is marked, pictures in notes keep their description, and `*.flatpak` and "#123" read correctly.
- **Order (Cause 4).**
  - The footer comes after the page.
  - Every right-to-left row is created in reading order: the toolbars, table actions, the details buttons, the update banner, the icon rows and the app sizes.
  - Card "…" buttons and font stars come after the name.
- **Focus (Cause 5).**
  - The details panel is modal. The page behind is hidden from the screen reader, the header and footer can't be reached, and the backdrop isn't a Tab stop.
  - Changing a details tab keeps focus.
  - Dialogs return focus to the button that opened them.
  - Buttons that turn into "Installing…" keep focus.
  - Controls that disappear send focus to the nearest sensible control.
  - A focus target whose control never appears is dropped.
- **Roles, states and announcements (Cause 6).**
  - Tabs report "selected".
  - Errors are alerts. Loading and arrival are announced, and so is a launcher update when it appears.
  - Progress bars have values. "…" buttons say they open a menu.
  - The header is a banner and the page tabs are navigation.
  - The window title names the page.
  - Fonts search announces fonts.
  - Search, Install and Update names contain their visible text.
  - The proxy field says why an address can't be used.
  - Nightly builds is a switch.
- **Contrast and hover (Causes 7 and 8).**
  - Field and button edges and the off switch track reach 3:1, checked by a new unit test.
  - The Hidden apps button shows its on state.
  - Hover-only text is also given as a description or shown.
  - The size slider is 24 high.

- **NVDA add-ons page, checked again live.**
  - Without NVDA on the computer, every Install button was disabled, so Tab skipped the whole list. Each add-on now has a Download button that saves its `.nvda-addon` file to the Downloads folder (checked against its SHA-256), and every one is in the Tab order, in table and card view.
  - While an add-on is being worked on, the other buttons stay in the Tab order and say to wait.
  - Table cells in all three tables are read once (the cell's name), not twice.
- **Window.** It opens at 800 by 600 and is never smaller (the owner's choice). A size saved at the old 320 by 320 minimum had brought it back tiny every time.
- **NVDA add-ons page now behaves like Apps.** It had looked the same but didn't work the same. Added:
  - The add-on's name in the table is a button, "X details", and so is the whole card. Either opens a details panel over the page, like an app's: Previous, Next and Close; the name as a heading; version, release date and publisher; the buttons; where it stands; the whole description; the facts (category, NVDA version it needs, NVDA version it was tested with, licence, channel, add-on ID); What's new; its web pages along the bottom. It's a modal dialog; Esc closes it; focus goes back to the add-on's name or card. Checked live: contents, Previous/Next, Close and where focus went back.
  - Sortable column headings: Add-on (A–Z, Z–A) and Version (newest release first), with the sort direction on the header. Cards get a Sort box, like Apps. Checked live.
  - A "More actions for X" menu on every add-on: Details, Homepage, Source code, Add-on Store discussion, Licence (or GitHub repository and Releases), and Remove…. Checked live.
  - Check for updates asks the store now, not the 12-hour saved copy, and says what it found. Checked live.
  - Update all (N) updates every add-on with an update, one after another. Needs NVDA installed, so not run here.
  - Remove asks first, like Uninstall: "Keep X" has focus, then "Remove X now". Needs an installed add-on, so not run here.
  - The toolbar's right-hand group moves to a second row when the window is too narrow for one.

- **Section 508 work, later the same day.** Measured, then fixed:
  - **Following the system's settings (508 503.2).** New `crates/native/src/appearance.rs` reads, every 3 seconds on a thread: Windows contrast themes and their colors, "Make text bigger" and the text cursor's width (straight from the registry, no helper program); on Linux the desktop portal's high contrast (GNOME and KDE), GNOME's text scaling or KDE's font size, and the interface font through fontconfig. High contrast uses the system's colors (or Windows' High Contrast Black or White) for every text, edge and the focus ring; a test checks text at 7:1 and edges at 3:1. Settings › Appearance has "Follow the system's text size" (on) and Font (launcher or system). Checked live on KDE: the setting rows, the system font, and the values read.
  - **Text at 200% and 300% (WCAG 1.4.4).** Measured on every page at 200% in an 800 by 600 window, through the controls' positions: the page tabs ran under the header icons; toolbar buttons and table rows went past the right edge; the Fonts preview row forced the whole page wider; the details link rows ran past the edge. Now: the page tabs move to a second header row, toolbar buttons to a row of their own, the Fonts size slider under the text, link rows wrap, and tables wider than the window scroll sideways. A control given focus inside a sideways table is scrolled into view both ways (checked by moving focus: x 1797 to 494, y 1794 to 570). At 200% no control on any page, panel or Settings section is past the window's edge.
  - **Window size at large text.** egui sized the window in its own points, so at 200% it opened at 1600 by 1200 and couldn't be made smaller, and at 300% opened at 2400 by 1800. It now opens at 800 by 600 at every text size (the log shows the size).
  - **Orca, heard (through its speech log).** Orca 51.2 was run in a closed-off session (a virtual KWin display, its own accessibility bus, no sound device). With focus on an add-on's name in the table it said "table with 40 rows 4 columns, Add-on column header, row 3, column 1, AbsoluteSite details button" and then its category, version, publisher and description; on Download, "Actions column header, column 4, Download AbsoluteSite button" and the same; opening details, "Add-on details: AbsoluteSite dialog", its version line and description, then "Close (Esc) button"; and status messages ("The list of add-ons is ready: 626 add-ons."). On Apps, "TagCraft details button" with its description and version.
  - **Extra announcements, found with Orca and fixed.** Every time a page was shown or a details panel closed, Orca also said the page's selected section tab ("All add-ons page tab") after where focus was. AccessKit sent "selection changed" for a tab list that had just appeared. Fixed in `vendor/accesskit_atspi_common` and the same in `vendor/accesskit_windows` (see `vendor/README.md`). Orca run again: gone.
  - **Drop-down choices (502.3.1, 4.1.2).** Text size, Category, Sort and the Settings pickers listed their choices as toggle buttons with the current one not marked. They are list options now, the current one selected ("100%, selected"), with the focus ring.
  - **Descriptions with Tab alone.** The Apps table's "X details" buttons now carry the description, publisher and version, as the cards and NVDA rows already did. NVDA speaks descriptions by default (`reportObjectDescriptions = boolean(default=True)` in NVDA's `configSpec.py`); Orca spoke them above.
  - **Windows console windows.** The launcher ran helper programs (reg, tasklist, powershell) without hiding their console, so on Windows a console window flashed up and took focus each time. Helper programs now run without one; apps it opens are unchanged.
  - **ACCESSIBILITY.md** updated: the keyboard model, tables, details panels, high contrast, system text size and font, large text, the NVDA page; the wrong "works down to 320 pixels without sideways scrolling" line removed.

- **Windows, first run (Windows 10 22H2 virtual machine, 2026-12-15).**
  - 0.1.3 stopped at start with "VCRUNTIME140.dll was not found" on a Windows without Microsoft's Visual C++ runtime. Windows builds now have the C runtime built in (`.cargo/config.toml`). Built in the VM with Microsoft's tools; `dumpbin /dependents` lists only DLLs that come with Windows.
  - On a display with no OpenGL 2 (the VM's Microsoft Basic Display Adapter) the window couldn't open, and the launcher stopped without a word. It now tries OpenGL, then wgpu (Direct3D, which Windows draws in software without a graphics driver); checked in the VM: OpenGL failed, wgpu opened the window. When neither works, a system message box says so, with the log's place; checked in the VM by forcing both to fail.
  - Not yet checked there: NVDA, Narrator and JAWS with the launcher.

## Section 508 (Revised Standards) checklist

What applies to a desktop app (E205, E207): WCAG 2.0 A and AA (less 2.4.1, 2.4.5, 3.2.3 and 3.2.4 for non-web software), Chapter 5 (502 and 503; 504 is for authoring tools only), Chapter 6, and Chapter 3 where those don't reach. Source: https://www.access-board.gov/ict/ (read 2026-12-15).

| Item | Status | How we know |
|---|---|---|
| 502.2.1 User control of platform features | Not applicable (platform software) | |
| 502.2.2 No disruption of platform features | Supports, as far as checked | The launcher changes no system setting, and holds arrow keys back only inside its own window. Not tested with sticky keys, filter keys or a magnifier. |
| 502.3.1 Object information | Supports | Every control has role, name, state, description and position in the AT-SPI tree; drop-down choices fixed today. |
| 502.3.2 Modification of object information | Supports | Toggles and choices change through the accessibility "click" action (used in every live check). |
| 502.3.3 Row, column and headers | Supports on Linux (live, and Orca says row, column and header); Windows compiles, not yet run | Vendored AccessKit table support. |
| 502.3.4 Values | Supports | Sliders, progress bars and drop-downs report their values. |
| 502.3.5 Modification of values | Supports | egui handles "set value" and increment for sliders and "set value" for text fields. |
| 502.3.6 Label relationships | Supports | Fields are named by or labelled by their label. |
| 502.3.7 Hierarchical relationships | Supports | Landmarks, lists, tables, rows, cells, dialogs and menus nest as shown. |
| 502.3.8 Text | Partially supports | Text is given as each object's name; text fields have the text interface. Text attributes (bold, size, color) of plain labels are not exposed. |
| 502.3.9 Modification of text | Supports | Text fields take "set value" and "replace selected text". |
| 502.3.10 List of actions | Supports | Each control lists its actions (click, focus). |
| 502.3.11 Actions on objects | Supports | Every live check pressed controls through the accessibility action. |
| 502.3.12 Focus cursor | Supports | Focus and the text caret and selection are exposed; Orca followed focus. |
| 502.3.13 Modification of focus cursor | Supports | Focus set through the accessibility interface moves focus and scrolls the control into view (checked today). |
| 502.3.14 Event notification | Supports | Orca heard focus, dialog and status events; the extra selection events were fixed today. |
| 503.2 User preferences | Supports on Windows and Linux (colors, contrast, font size, font, text cursor width); not yet run on Windows | macOS not done. |
| 503.3 Alternative user interfaces | Not applicable | |
| 503.4 Caption and audio description controls | Not applicable (no video) | |
| 504 Authoring tools | Not applicable | |
| 602.2 Accessibility features documented | Supports | ACCESSIBILITY.md. |
| 602.3 Electronic documentation meets WCAG | Supports (Markdown with headings and lists on GitHub); not separately audited | |
| 603.2, 603.3 Support services | Partially supports | Help is through GitHub issues only; there is no other way to reach the team. |
| WCAG 2.0 A and AA | See sections 1 and 2 and "Fixed the same day" | 1.4.4 fixed today. |
| 302 Functional performance criteria | Without vision: screen reader support; limited vision: text size, high contrast, contrast; without color: states in words; hearing and speech: no audio or speech input is used; limited manipulation: everything by keyboard, no chorded keys needed (Ctrl+K and Ctrl with plus or minus have other ways) | |

**Still open:**
- Windows with NVDA, Narrator and JAWS: the launcher now runs in the Windows 10 VM, but no screen reader has been used with it there yet.
- Real key presses: everything was checked through the accessibility interface (the same actions and focus a screen reader uses), not by pressing keys. Sending keys would have typed into the owner's desktop.
- On Linux at startup at 200% or 300%, the window itself reports half its size to the screen reader (400 by 300 for 800 by 600); the controls inside report their right positions. The cause is AccessKit's window code (`accesskit_winit`), which doesn't pass on the size when egui resizes the window right after it opens on Wayland. Windows takes the window's size from Windows.
- 502.3.8: text attributes of plain labels are not exposed.
- 603: help only through GitHub issues.
- macOS: not looked at.

Audit of BlindCraft Launcher 0.1.3 plus the new NVDA add-ons page, against WCAG 2.2 Level A and AA, for keyboard-only users, screen reader users and low-vision users.

## How it was done

- **Live tree:** the launcher was run on Linux (KDE Wayland) with the desktop accessibility switch on, and its accessibility tree was read through AT-SPI, which is what Orca gets. Every page, every Settings section, an app's details panel with its three tabs, the More actions menu, and the Launch options, Choose version and Uninstall dialogs were opened and read. The Uninstall dialog was cancelled; nothing was installed or removed.
- **Code:** every file in `crates/ui/src` was read against the same WCAG checklist. egui's own keyboard code (`egui-0.37.0/src/memory/mod.rs`) and the vendored AccessKit Linux adapter (`vendor/accesskit_atspi_common`) were read where they decide behaviour.
- **Colours:** contrast was computed from the hex values in `theme.rs`.

Each finding says how it is known:
- **[Live]** seen in the live tree.
- **[Code]** I read the lines myself.
- **[Code, unchecked]** reported from the code with its line, not yet re-read by me.

### Not covered yet

- Speech: what Orca or NVDA actually says. The tree shows what they are given, not how they read it.
- Windows: NVDA through UI Automation.
- Real key presses. Tab order was taken from the order egui creates controls, which is the order Tab follows; it was not pressed through.
- 200% and 300% zoom on screen.

All file references are under `crates/ui/src/` unless they say otherwise.

---

## 1. The causes behind most findings

Most of the problems come from eight causes. Fixing a cause fixes every finding listed under it.

### Cause 1. Every control is reachable with both Tab and the arrow keys, and groups are not one Tab stop (keyboard, screen reader)

- **What happens:** egui moves focus with plain Arrow keys to the nearest control on screen in that direction, from any control, as well as with Tab (`egui-0.37.0/src/memory/mod.rs:590-596`). So there is no single model:
  - Tab goes through every control one at a time.
  - Arrows jump to whatever is spatially closest, which in a list, grid or table is often not the next item.
- **Groups:**
  - Groups the launcher announces as tab lists or radio groups are one Tab stop per item, with no arrow handling of their own (`widgets.rs:170-245`, `cells_as`): the page tabs, All apps / BlindCraft / Community, the details tabs, the Fonts and NVDA sections, the Settings sections, and every Settings choice.
  - A screen reader says "tab, 1 of 3" or "radio button", which promises one Tab stop and arrows inside. That isn't what happens.
- **Escape:** pressing Escape with no dialog open clears keyboard focus completely (`memory/mod.rs:598-601`). The next Tab starts from the top of the window.
- **Picture dialog:** it adds its own Left and Right arrow handling on top of egui's (`dialogs.rs:146, 150`), so one arrow press can both change the picture and move focus. After each change, focus is pulled back to Close (`dialogs.rs:142-144`).
- WCAG 2.1.1 Keyboard, 2.4.3 Focus Order, 4.1.2 Name, Role, Value. [Live] [Code]

### Cause 2. Tables don't work as tables with Orca on Linux or NVDA on Windows (screen reader)

- **Both systems:** the owner reports the same table problem with NVDA on Windows. So it isn't only the Linux adapter; it is how AccessKit and the launcher build tables.
- **Linux adapter:** the AccessKit Linux adapter the launcher ships (`vendor/accesskit_atspi_common/src/node.rs:489-515`) never provides AT-SPI's Table or TableCell interfaces.
  - Whatever the launcher marks as a table reaches Orca as rows of loose pieces.
  - Orca can't move by row or column, say "row 3 of 6, column 2", or read a column header when entering a cell. [Live] [Code]
- **Windows adapter:** `accesskit_windows` 0.35.3, the version the launcher builds with, provides no Grid, GridItem, Table or TableItem pattern. It provides only Invoke, Toggle, Value, RangeValue, ScrollItem, SelectionItem, Selection, Text, ExpandCollapse and Window. So NVDA can't navigate a table by row and column either. [Code]
- **The launcher** never sets AccessKit's table properties, which AccessKit 0.25.2 has (`accesskit-0.25.2/src/lib.rs:2260-2291, 2488`):
  - `row_count` and `column_count` on the table
  - `row_index` on each row
  - `column_index` and spans on each cell
  - `sort_direction` on sorted headers
  - [Code]

#### How other projects have fixed this (research, 2026-12-15)

The same three pieces come up everywhere: the app sets AccessKit's table properties, and the platform adapters are patched until AccessKit merges table support.

1. **The app's side.** gpui-kit's DataTable fix ([PR #3667](https://github.com/longbridge/gpui-kit/pull/3667)):
   - The table carries the total row count (counting the header row) and the column count.
   - The header row is row 0. Each header is a ColumnHeader with a name and a column index.
   - Each body row has its row index, and each cell has its column index.
   - Follow-ups gave rows names built from their cells, because a bare row is read as "data item".
   - On Windows, named elements in the table went from 18 to 314.
   - egui has an open issue asking egui_extras for exactly this ([egui #8700](https://github.com/emilk/egui/issues/8700)).
2. **Windows adapter.** AccessKit's own issue for UIA table support ([AccessKit #29](https://github.com/AccessKit/accesskit/issues/29)) is open. A patch posted there ([gist](https://gist.github.com/charlesjhlee/7c608375a2df156c88d33b92d655e055)) adds:
   - IGridProvider and ITableProvider on the table
   - IGridItemProvider and ITableItemProvider on cells
   - Header and HeaderItem control types for header rows and cells
   - all of it driven by the properties in point 1
   Other projects vendor `accesskit_windows` and carry the same kind of patch:
   - [dism-pro PR #32](https://github.com/e-choness/dism-pro/pull/32)
   - [Rune issue #5069](https://github.com/anomalyco/rune/issues/5069), fixed in Rune PR #5140: cells' TableItem returns the headers that overlap the cell
3. **Linux adapter.** The same gist has AT-SPI patches that add `org.a11y.atspi.Table` and `TableCell`, with column headers and cell extents. Projects that did this:
   - Rune patches `accesskit_atspi_common` and `accesskit_unix` together. Its changelog warns that patching only one leaves Orca asking for an interface nobody answers ([Rune changelog](https://github.com/anomalyco/rune/blob/dev/CHANGELOG.md), [Rune issue #5071](https://github.com/anomalyco/rune/issues/5071) for header cells).
   - [zgx PR #278](https://github.com/zeronsh/zgx/pull/278) makes Orca read its data grids as tables.
   - [reardan/w PR #812](https://github.com/reardan/w/pull/812) adds AT-SPI tables.

These are other projects' own reports. None of their patches has been tried in this launcher yet.
- **The launcher's own tables are also incomplete:**
  - **Apps table** (`cards.rs:385-434`): no row or column counts or indices, and cells have no names. Each row says the app's name three times: the row name, the "X details" button, and the name label. [Live]
  - **Fonts list view** (`fonts.rs:884-958`):
    - The column headers aren't in a header row.
    - There are four headers (Font, Preview, Styles & source, Status) but only three cells per row. The preview is only painted, so it has no cell.
    - The star button sits between cells with no column.
    - Headers and cells don't line up. [Live]
  - **Settings › Storage, "Space used by apps"** (`settings_page.rs:632-684`): looks like a table but is loose labels. The Move button comes before the size it belongs with, because of a right-to-left layout. [Live] [Code, unchecked]
  - **Markdown tables** in release notes and READMEs are flattened to "a · b · c" lines (`markdown.rs:86-94`). [Live: "File · For" in TagCraft's notes]
- WCAG 1.3.1 Info and Relationships, 4.1.2.

### Cause 3. Text a screen reader can't get to (screen reader)

- **Why:** Orca has no browse mode in desktop apps; it reads what has focus, and reaches other text only by flat review. Only buttons and fields are focusable here, so everything else on a page is not read during normal Tab use:
  - descriptions, versions and publishers
  - each add-on's or font's details
  - release notes and READMEs
  - Settings help text and the "fact" rows
- **Painted-only text:** some text isn't in the tree at all, because it is only painted:
  - the font previews (`fonts.rs:847-850, 938-941`) [Live]
  - the Ctrl+K hint (`chrome.rs:188-194`)
  - the switch titles and help in Settings (`widgets.rs:611-613`), which reach the tree only as the switch's name and description, so flat review can't find them as text [Code, unchecked]
- **Headings with no text:**
  - Details › Manage: the "Installation" and "Actions" headings (`details.rs:486-492`) are given the heading role but never their text as a name. Orca gets "heading" with nothing after it. [Live] [Code]
  - The shared `a11y::heading` helper does this correctly.
- **Text a keyboard user can't scroll to:** text-only scroll areas can't be scrolled from the keyboard, because nothing in them takes focus:
  - the Release notes dialog
  - the details Overview and Release notes tabs
  - the What's new box in Settings (fixed 300 px high)
  - A sighted keyboard user can't read past the first screen. (`dialogs.rs:112-119`, `details.rs:310-329`, `settings_page.rs:465-468`) [Code, unchecked]
- **Markdown loses its meaning** (`markdown.rs`) [Live] [Code]:
  - Every link is dropped, both its role and the address, so links in notes can't be followed at all (`markdown.rs:129-134`).
  - List items are text starting with "•", not a list (`markdown.rs:231`), and numbered lists lose their numbers.
  - Code blocks are plain text.
  - Pictures in release notes are thrown away with their alt text (`details.rs:396, 469`, `dialogs.rs:116`).
  - `*` and backticks are deleted, so `*.flatpak` and `2 * 3` read wrongly (`markdown.rs:140-141`).
- WCAG 1.3.1, 1.3.2 Meaningful Sequence, 2.4.6 Headings and Labels, 2.1.1, 1.1.1 Non-text Content.

### Cause 4. Reading and Tab order don't match what's on screen (keyboard, screen reader)

- **The footer comes before the page** in both Tab order and the tree. It is drawn first (`app.rs:1067-1075`). On every page, Tab goes header, then the footer's GitHub link, then the page, and a screen reader reads the status bar before the page. The comment at `app.rs:1065` says the opposite. [Live]
- **Right-to-left layouts reverse Tab order** against the visual order. Each of these is confirmed in the live tree:
  - Apps toolbar: Tab goes View, Check for updates, Update all; the screen reads them the other way (`chrome.rs:347`).
  - Fonts toolbar: View, Filters, Category (`fonts.rs:653`).
  - Apps table Actions cell: More, Pin, Open, Update (`cards.rs:519-566`).
  - Details header: Close, Next app, Previous app (`details.rs:173-193`).
  - Details main buttons: "…", Pin, then the main button last (`details.rs:219-259`).
  - Launcher update banner: Dismiss, Update, What's new (`chrome.rs:275`) [Code]
  - Settings › Appearance custom icon rows: Reset before Change (`appearance.rs:346-357`) [Code, unchecked]
  - Settings › Storage app sizes: Move before the size (`settings_page.rs:669-683`) [Code, unchecked]
- **Details panel:** the "…" menu, Pin and main buttons come before the app's description and version text in the tree. [Live]
- **Font cards:** the Favorite star comes before the font's name. [Live]
- WCAG 2.4.3, 1.3.2.

### Cause 5. Focus is lost or sent to the wrong place (keyboard, screen reader)

- **The details panel isn't modal:**
  - The whole Apps page behind it stays in the tree, now labelled "App details". A screen reader user moving through the window walks the hidden Apps table before reaching the panel. [Live]
  - The header and footer behind it stay live, so Tab leaves the panel (`app.rs:1123`). [Code]
  - The dimmed backdrop is an invisible, hidden Tab stop: Enter or Space on it closes the panel with nothing said (`details.rs:80-85`). [Code]
- **Changing a details tab loses focus.** The tabs sit inside a scroll area whose id changes with the tab (`details.rs:116`), so the tab you pressed no longer exists. [Code]
- **Controls that disappear when used take focus with them**, and nothing puts it back:
  - Dismiss on the launcher update banner (`chrome.rs:279`) [Code]
  - Back to top (`chrome.rs:559-565`) [Code]
  - Mark read and Dismiss on announcements (`dialogs.rs:175, 206, 210`) [Code, unchecked]
  - Use default in Settings › Storage (`settings_page.rs:529-531, 574-575`) [Code, unchecked]
  - The Refresh square while it checks (`widgets.rs:325`). Its focus target "Check for updates" is never set anywhere. [Code, unchecked]
  - Install, Update and Remove on the Fonts and NVDA pages, which turn into a spinner. On Fonts, focus jumps to the star, then back to the button when the job ends (`fonts.rs:1009, 1024, 635`). [Code, unchecked]
- **Dialogs return focus to the wrong place:**
  - Opened from Details › Manage, they return focus to the "…" button, not the button that opened them (`dialogs.rs:47-55`). [Code]
  - On the Nightly page the return target never exists, so focus is lost, and the stale target blocks later focus returns (`nightly.rs:63-66`). [Code, unchecked]
- **Escape** inside Settings, including while typing a proxy address or answering the Reset question, closes Settings and discards what was typed (`settings_page.rs:84`). [Code]
- **Back to top** floats over the bottom-right of the list and can cover the focused control (`chrome.rs:559-561`). [Code, unchecked]
- WCAG 2.4.3, 2.1.2 No Keyboard Trap, 2.4.11 Focus Not Obscured, 3.2.2 On Input.

### Cause 6. Wrong or missing roles and states (screen reader)

- **Tabs report "checked", not "selected"**, on every tab list. [Live]
- **Errors are never announced.** `a11y::error` says it is "marked as an alert" but only sets a label: no alert role, no live region (`a11y.rs:40-50`). [Code] Where it's used:
  - the Launch options error (`dialogs.rs:320`); Save is also disabled, so Enter does nothing, silently
  - list load failures on Fonts and NVDA
  - details errors
- **Loading and arrival aren't announced:**
  - "Reading the list of fonts…", "Reading the list of add-ons…", "Loading the app's description…" are plain text. Nothing is said when the content arrives.
  - The Gallery tab appears later with no announcement.
  - The launcher's own update banner appears without a status message (`app.rs:816-823`).
  - [Code, unchecked]
- **Progress has no value:** `a11y::progress` sets min and max but no value (`a11y.rs:103-118`), so the Nightly page's progress may read as 0 percent. [Code, unchecked]
- **Spinners have no name.** [Code]
- **The More actions button** doesn't say it opens a menu or whether the menu is open. [Live]
- **The View menu** on the Apps toolbar only opens with a right-click (`chrome.rs:411`). Choosing a view directly is mouse-only; Enter cycles through the views. [Code]
- **Some labels expose a "click" action** though they do nothing. Orca may call them clickable. [Live]
- **Duplicate reading:**
  - Several labels carry the same text as both name and description, so they may be read twice: app descriptions, and font details in the grid. [Live]
  - Setting rows show the label and help as text and then repeat them as the group's name and description (`settings_parts.rs`, `a11y.rs:217-221`).
- **No landmarks except Main and the footer:**
  - The header isn't a banner, and the page tabs aren't navigation. [Live]
  - No page has a level-1 heading. Fonts, NVDA add-ons and Apps have no page heading at all; the first heading on those pages is level 3. [Live]
- **Search on the Fonts page announces "N apps match"** with the wrong count, because the app-search announcement runs on the Fonts page too (`app.rs:1033-1045`, `chrome.rs`). [Code]
- **The window title** is always "BlindCraft Launcher". It never says the page, Settings, or the open dialog (`lib.rs:36`). [Code, unchecked]
- WCAG 4.1.2, 4.1.3 Status Messages, 1.3.1, 2.4.1 Bypass Blocks, 2.4.2 Page Titled, 2.1.1.

### Cause 7. Low contrast on control edges and states (low vision)

Computed from `theme.rs`, against the 3:1 that WCAG 1.4.11 Non-text Contrast needs [Code]:

| What | Light | Dark |
|---|---|---|
| Text field border (`line_strong` on `sunken`) | 1.46:1 | 1.93:1 |
| Button border (`line_strong` on `surface`) | 1.55:1 | 1.99:1 |
| Switch track when off (`toggle_track_off` on `surface`) | 1.47:1 | 1.37:1 |
| Hairlines (`line` on `bg`) | 1.32:1 | (not computed) |

- Search boxes, settings fields and buttons are barely outlined.
- **Hidden apps toggle:** its on and off looks differ by about 1.05:1, so its state can't be seen (`chrome.rs:337`). Also WCAG 1.4.1 Use of Color. [Code, unchecked]
- **Text contrast passes.** Muted text on the background is 5.91:1, and the focus ring is above 5:1. Both are covered by unit tests.
- **Small text:** footer and section labels are 11 px capitals with extra letter spacing, including whole status sentences (`HUD_SIZE`). At the 75% minimum zoom that is about 8 px. Not a hard AA failure, but hard to read.

### Cause 8. Text cut off or only shown on hover (low vision, keyboard)

- **Text cut with no way to read the rest:**
  - Apps table Description, Publisher and Version cells (`cards.rs:512, 516, 577, 601`)
  - the Manage tab's location path (`details.rs:524`)
  - font names and details lines (`fonts.rs:857, 865`)
  - the Appearance preview description (`appearance.rs:272`)
  - Some show the rest only on mouse hover. [Code, unchecked]
- **Information only on hover**, which a keyboard user never sees:
  - "Done (Esc)"
  - a file's kind and size (`cards.rs:253, 594`)
  - the warning that Remove deletes a font from your font folder (`fonts.rs:1005`)
  - the reason Clear cache is unavailable (`settings_page.rs:499`)
  - WCAG 1.4.13 Content on Hover or Focus. [Code, unchecked]
- **Disabled buttons:** egui takes them out of the Tab order, so the reason a button is unavailable can't be reached by keyboard. Examples: every Install button on the NVDA page when NVDA isn't found, and every Install button on Fonts when downloads are off. [Live: the NVDA page's Install buttons are not in the Tab order] WCAG 3.3.2 Labels or Instructions.
- **Header at 300% zoom:** it is a fixed 62 px strip that can't wrap. The page tabs, search, bell and settings can overlap or be cut off (`app.rs:1059`, `chrome.rs`). The Apps toolbar doesn't wrap either. WCAG 1.4.10 Reflow. [Code, unchecked; not seen at 300%]

---

## 2. Page by page

### Header and footer (every page)

- [Live] Tab order: BlindCraft logo, Apps, Fonts, NVDA add-ons, search, Announcements, Settings, then the footer link, then the page. The footer link should come after the page (Cause 4).
- [Live] The footer contains an empty label with no name.
- [Live] The page tabs report "checked", not "selected" (Cause 6).
- [Code] The search field's visible hint is "Search apps, fonts" but its name is "Search apps" (`chrome.rs:152`). WCAG 2.5.3 Label in Name.
- [Live] On the Settings screen, the header search is still there and says "Search fonts" or "Search apps", depending on the page you came from.
- [Code] The Ctrl+K shortcut is only painted, and isn't given to the field as its keyboard shortcut (`chrome.rs:188-194`).

### Apps page

- [Live] The table isn't a table for Orca, and each row says the name three times (Cause 2).
- [Live] The Actions cell's Tab order is reversed (Cause 4).
- [Code] Label in Name fails on the main buttons (`cards.rs:121-122`). WCAG 2.5.3:
  - Visible "Install 1.2" is named "Install ScanCraft version 1.2".
  - Visible "Update to 1.2" is named "Update ScanCraft to 1.2".
- [Code, unchecked] Version sort:
  - The "Version" header button sorts by release date (`cards.rs:402`).
  - The sort direction is given as the button's value, not as the column's sort state.
- [Code, unchecked] "1.0 → 2.0" means "update available" only through the arrow character (`cards.rs:587-588`).
- [Code] The View menu is right-click only (Cause 6).
- [Code, unchecked] The Hide action sends focus to the header's "Check for updates" with no explanation (`catalog.rs:361`).

### App details panel

- [Live] It's a dialog, but not modal. The Apps page stays in the tree and Tab leaves the panel (Cause 5).
- [Live] Close, Next app, Previous app are in reverse order. The "…", Pin and main buttons come before the description (Cause 4).
- [Code] Changing tabs loses focus (Cause 5).
- [Live] Manage: two headings with no text (Cause 3). Its facts are pairs of separate labels ("Version" then "0.1.0"), not linked to each other.
- [Live] Release notes: the Markdown table became "File · For" lines, and links are lost (Cause 3).
- [Code, unchecked] Gallery:
  - Each picture is both a focusable image with no focus ring and an Enlarge button, so there are two Tab stops for one action, and the alt text is read twice (`details.rs:427, 441`).
  - A picture with no alt text is called "Picture 2 of 5".
- [Code, unchecked] The footer links (GitHub, Releases, Report a problem) sit in a row that can't wrap, so at narrow widths or high zoom the right-hand ones are cut off but still in the Tab order (`details.rs:138-151`).

### Dialogs

- [Live] Launch options, Choose version and Uninstall are dialogs with a heading, and the safest button comes first. That's good.
- [Live] Choose version lists versions as plain list items with no button. What a keyboard user presses to choose one wasn't visible in the tree with only one version; still to check.
- [Code] Launch options: the error isn't announced, Save is disabled so Enter silently does nothing, and the instructions aren't attached to the field (Cause 6).
- [Code] Picture dialog: arrows are double-handled, and focus is pulled to Close after every picture (Cause 1).
- [Code] Focus returns to the "…" button instead of the opening button (Cause 5).

### Fonts page

- [Live] Toolbar Tab order is reversed (Cause 4).
- [Live] The list view's table is broken (Cause 2).
- [Live] The preview is only painted (Cause 3).
- [Live] The star comes before the name (Cause 4).
- [Code, unchecked] The size slider's hit area is 18 px high (`fonts.rs:797`). WCAG 2.5.8 Target Size needs 24.
- [Code] The "Size" value is shown in a separate label next to the slider, not as the slider's text.
- [Code, unchecked] Filters pop-up:
  - It is announced as a dialog, but Tab can leave it.
  - Its "N matching fonts" count isn't announced while it's open.
  - It is a fixed 324 px wide.
- [Code] The Category drop-down's options have no focus ring (`fonts.rs:668-671`). The NVDA page's options do.
- [Code, unchecked] Remove deletes the font with no confirmation, and the warning is hover-only.
- [Code] Typing in the search announces an apps count (Cause 6).

### NVDA add-ons page (new today)

- [Live] Each add-on's details and description are plain text that Tab never reaches (Cause 3). With NVDA not found, Tab goes straight from Category to "Show 40 more".
- [Live] The publisher line can include an email address in angle brackets, which is read aloud.
- [Live] The headings are level 3 with nothing above them (Cause 6).
- [Code] The Install buttons are disabled, out of the Tab order, with the reason only in text at the top of the page (Cause 8).
- [Code] Install, Update and Remove turn into a spinner, and focus is lost while the job runs (Cause 5).
- [Code] "Restart NVDA now" restarts the screen reader at once, with no confirmation.
- [Code] The error and loading text aren't announced (Cause 6).

### Settings

- [Live] The six sections are announced as tabs but are six Tab stops (Cause 1).
- [Live] Every choice is announced as a radio group but is one Tab stop per option (Cause 1).
- [Live] Switches expose their on/off state correctly (`pressed`), with the help as their description. That's good.
- [Live] The "fact" rows on the right (Tray status / Active, Program folder / path, and so on) are pairs of separate labels, not linked.
- [Live] General: "Keep running in the tray" shows as off while "Tray status" says Active. Possibly a state mismatch; still to check.
- [Live] Updates:
  - The help for "Check for updates" and "Simultaneous downloads" is shown as text but isn't attached to the drop-downs.
  - The What's new box is a fixed-height scroll area with no focusable content (Cause 3).
- [Live] Appearance:
  - "Theme" looks like a setting but has no control.
  - The live preview's two sample buttons are real Tab stops that open an app's details.
- [Live] Storage: the app sizes list (Cause 2). Disabled Move buttons explain themselves as a description, but can't be reached by Tab (Cause 8).
- [Live] Advanced:
  - The Nightly on/off is a button whose text changes, not a switch, unlike every other on/off setting.
  - The proxy field's help isn't attached to it.
  - Enter in the proxy field doesn't apply it.
  - The proxy address isn't checked before it's used (WCAG 3.3.1 Error Identification).
- [Code] Escape anywhere closes Settings, including in the proxy field and during the Reset question (Cause 5).
- [Code] Label in Name: "Open fonts folder" is named "Open the shared fonts folder" (`fonts.rs:1098`). WCAG 2.5.3.

---

## 3. What is already right

- Every custom button, tab, star, switch and square paints a 2 px focus ring above 5:1 contrast, and scrolls into view when focused.
- Buttons are named after what they act on ("Install Roboto", "More actions for TagCraft", "Pin TagCraft to top", "Move ScanCraft").
- Switches and radio buttons expose their state; the Pin and favourite toggles expose pressed.
- One polite live status line announces results. Repeats get "(again)". Search counts are announced after a pause.
- Text colours pass 4.5:1 in both themes, checked by unit tests.
- Dialogs open with focus on the safest control and close with Escape. Uninstall and Reset ask first.
- Zoom goes to 300%, and most rows and paths wrap rather than cut off.
- Real headings with levels are used on most screens. Lists use List and ListItem roles.

---

## 4. Order to fix in

1. **Keyboard model (Cause 1).** Decide one model:
   - Tab moves between groups.
   - Arrows move inside tab lists, radio groups, lists and tables.
   - egui's own arrow-key focus movement is turned off everywhere else.
   - Escape no longer clears focus.
   This one change fixes the "Tab and arrow" problem on every page.
2. **Reading and Tab order (Cause 4).** Draw the footer after the page. Remove the right-to-left layouts that put controls out of order.
3. **Text a screen reader can't reach (Cause 3).** Make each item in the Apps, Fonts and NVDA lists one focusable item whose name and description carry its details. Give the Manage headings their text. Make text-only scroll areas focusable so they can be scrolled. Fix the Markdown renderer for links, lists and tables.
4. **Tables (Cause 2), on Linux and Windows,** the way the projects above did it:
   1. Set AccessKit's table properties on the Apps, Fonts and Storage tables. Give every column a cell in every row, including Fonts' Preview and star. Name rows after their cells.
   2. Vendor `accesskit_windows` and add the Grid, GridItem, Table and TableItem providers, starting from the AccessKit #29 patch.
   3. Vendor `accesskit_unix` beside the `accesskit_atspi_common` the launcher already vendors, and add AT-SPI Table and TableCell to both, with header cells.
   4. Test with NVDA on Windows and Orca on Linux.
5. **Focus management (Cause 5).** Make the details panel modal. Send focus somewhere sensible after every control that disappears. Return focus from dialogs to the control that opened them.
6. **Roles, states and announcements (Cause 6).** Tabs report selected. Errors are alerts. Loading and arrival are announced.
7. **Contrast and hover-only text (Causes 7 and 8).**
