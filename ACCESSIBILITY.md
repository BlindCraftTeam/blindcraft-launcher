# Accessibility statement for BlindCraft Launcher

The Blind Craft Team builds BlindCraft Launcher for blind and low-vision people, so that installing, updating and opening our apps is as accessible as the apps themselves. Accessibility is part of every screen from the start, not something added afterward.

## Our commitment

BlindCraft Launcher aims to meet the Web Content Accessibility Guidelines (WCAG) 2.2 at levels A and AA, as applied to desktop software (W3C's WCAG2ICT guidance), and the Revised Section 508 Standards for software (Chapter 5) and its documentation (Chapter 6), and to work fully with the screen reader each person already uses: Orca on Linux, NVDA and Narrator on Windows, and VoiceOver on macOS.

## How BlindCraft Launcher is accessible

**Keyboard**
- Everything can be done from the keyboard: every page, button, menu, list, dialog and setting is reached with Tab and used with Enter or Space.
- A group of choices is one Tab stop: the page tabs, the section tabs on each page, Settings' sections, the view and mode choices and the logo styles. Inside a group, the arrow keys move between the choices, and Home and End go to the first and last.
- Elsewhere the arrow keys don't move focus, so they are free for your screen reader. Menus, drop-down lists, text fields and sliders use them as usual.
- In the list view, the list is one Tab stop and the arrow keys stay in it: Up and Down move one item, Page Up and Page Down a page, Home and End to the first and last. Typing letters jumps to the next item that starts with them; typing the same letter again goes on to the next. Enter opens the item's details, and the Applications key or Shift+F10 opens its "More actions" menu.
- The buttons under the list act on the selected item and each has an Alt shortcut, shown on the button and read with it: Alt+D Details, Alt+I Install, Alt+U Update, Alt+O Open, Alt+R Remove, Alt+L Download, Alt+F Favorite (fonts) and Alt+M More actions. They work from anywhere on the page, and focus stays where it was: on the list item, or on the button.
- Drop-down lists open with Enter, Space or Alt+Down arrow, on the item already chosen. Enter chooses an item; Esc or Alt+Up arrow closes the list without changing it. Either way, focus goes back to the drop-down.
- Long text that scrolls (an app's details, release notes, What's new, announcements) is a Tab stop of its own: the arrow keys, Page Up, Page Down, Space, Home and End scroll it. A read-only text box always starts with its cursor at the top, so Down arrow reads from the first line.
- Esc closes every dialog and menu. Esc in a text field doesn't close Settings.
- When a dialog opens, focus goes to its safest button; when it closes, focus goes back to the button that opened it.
- When an app's "More actions" menu opens, focus goes to its first item, and back to the menu button when it closes (or to the list, when it was opened from the list).
- There are no single-key shortcuts that could be pressed by accident. Letters typed in a list only move to an item, as in any list.

**Screen readers**
- The launcher reports every part of its window to the screen reader through the operating system's accessibility interface (AT-SPI on Linux, UI Automation on Windows, NSAccessibility on macOS).
- Real headings with levels: the launcher's name, each section and each app or font. A screen reader can jump between them.
- The window is divided into named areas: the header, the page, and the status area.
- Apps, fonts and NVDA add-ons can be shown three ways, chosen with the View button on each page and kept for next time: a list (the default), a table or cards. The list works like NVDA's Elements List: one list of items, each read with where it stands and its place ("DecTalk, installed, update available, 3 of 12"). Only the items in view are built, so a list of thousands of fonts stays quick. In card view they are real lists of cards, and in table view real tables. A table has a row of column headers, a cell for every column in every row, and its number of rows and columns, so the screen reader's table commands work, and every cell is named by what it shows. The App or Add-on column and the Version column sort when pressed, and the sorted column says which way.
- All text can be reached with Tab. In a program, unlike a web page, a screen reader reads only what has focus, so every piece of text the launcher shows is a Tab stop of its own: a table's description, publisher, version and status cells, a card's lines, Settings' help lines, folders and facts, and messages such as "No fonts found". The whole text is read even when it is cut short on screen, and the text of a column that a narrow window leaves out is still a Tab stop after the name. Buttons keep short names and don't carry the item's text.
- In a table, an app's or add-on's name is a button that opens its details; in card view the whole card is; in the list, Enter or Alt+D opens them. A font's details open in a dialog, with focus in its details text box.
- Longer text (an app's or add-on's description, README and release notes) is in a read-only text box: Tab reaches it, and the arrow keys read it line by line, as in NVDA's own Add-on Store. Its links follow it, one to a line.
- An app's or add-on's details open in a panel that the screen reader treats as a modal dialog: the page behind it can't be reached until it closes, Esc closes it, and focus goes back to where you were. Previous and Next move through the list without closing it.
- Pages and settings sections are tabs, and short choices are radio button groups. The View button is a menu button listing every view (List, Table and Cards), each read as checked or not.
- Buttons say what they act on: "Install TagCraft", "More actions for ScanCraft", "Remove Abel".
- Toggle buttons, such as Pin and Favourite, report whether they are on or off. Settings' on/off choices are switches that report their state, and their line of help is the next Tab stop. Progress bars, including the disk bar in Settings › Storage, report their percentage.
- In Settings › Appearance, the logo styles are a radio group named "Logo", and each style is read by its name ("Wordmark, accent B"). The live preview's sample buttons say in their names that they are samples and what they do.
- Custom app icons: each app's "Set icon", "Change" and "Reset" buttons name the app ("Set icon for TagCraft"). The picture is chosen in the system's own file dialog. After Reset, focus moves to the same row's "Set icon" button.
- Settings has a visible "Settings" heading. Its sections (General, Updates, Appearance, Storage, Fonts, Advanced) are a list of tabs at the left, and the card beside each section is a named area of its own. Done goes back to the page you came from.
- Settings › Advanced › Reset asks before it acts: "Reset…" is replaced by "Cancel" and "Reset", focus moves to Cancel, and the question is announced.
- Moving an app (Settings › Storage › Move) uses the system's own folder dialog. An app that can't be moved has its Move button turned off, and the reason is shown under it as a Tab stop.
- Installing or removing a system package (`.deb`, `.rpm` or Arch package) uses your system's own password prompt, which your screen reader reads as it reads any other. The Uninstall dialog says beforehand that a password will be asked for, and the result is announced in the status line.
- Every result (an install finishing, an update found, a search's number of matches, an error) is announced through the status line without moving focus. A repeated message is still announced.
- Pictures from an app's page keep their descriptions. Icons that only decorate are hidden from the screen reader.

**Seeing the screen**
- Light, dark, or the system's own setting. Both color schemes meet the WCAG AA contrast ratios for text, controls and the focus ring.
- High contrast follows your system: Windows' contrast themes (with their own colors) and the high-contrast setting of GNOME or KDE. In high contrast every text, edge and the focus ring uses the theme's text or highlight color at full strength; nothing is shaded. Turning it on or off in the system takes effect within a few seconds and is announced.
- Text size follows your system's text size (Windows' "Make text bigger", GNOME's text scaling, KDE's font size) on top of the launcher's own (Settings › Appearance › Follow the system's text size, on to start with).
- Font: the launcher's own font, or your system's interface font (Settings › Appearance › Font).
- The text cursor is as thick as your system sets it (Windows' text cursor thickness).
- Text and controls can be made larger, up to three times normal size (Settings › Appearance › Text size, or Ctrl and plus or minus), and the spacing can be changed (Density). A size set with Ctrl and plus or minus is announced and kept for next time, the same as one chosen in Settings. Text size scales text, controls and icons together, so text never spills out of its control.
- At large text sizes nothing is cut off: the page tabs move to a second header row, toolbar buttons move to a row of their own, link rows wrap, and a table wider than the window scrolls sideways, with the focused control always scrolled into view. The window opens at 800 by 600 at every text size and can't be made smaller.
- Emoji in release notes and app descriptions are shown as emoji, not as empty boxes.
- Names and descriptions in other scripts (Chinese, Japanese, Korean, Arabic, Hebrew, Thai, the Indian scripts, Ethiopic and others) are drawn with the system's own fonts for them, not as empty boxes.
- The status line at the bottom wraps onto more lines when it needs them, so a long message is never cut off.
- A clear focus ring always shows where you are, and the focused control is scrolled into view so it is never hidden.
- An app's state ("Installed", "Update available", "Coming soon") is always written in words, never shown by color alone.

**Nothing timed, nothing moving**
- Nothing you need to do has a time limit, and nothing moves on its own except download progress, which can also be read as a number.
- Notifications about updates are also written in the launcher's status line, so nothing exists only in a notification.

**NVDA add-ons**
- The NVDA page lists the NVDA Add-on Store's add-ons and add-ons from GitHub, by category, as a list, a table or cards, and works like the Apps page: details, sorting, a "More actions" menu, Check for updates and Update all.
- A GitHub add-on that wasn't tested with the NVDA on the computer says so in words wherever its state is read ("not installed, not tested with NVDA 2026.3.3"), and its details say NVDA may not run it.
- Install, Update and Remove say which add-on they act on. Remove asks first, with "Keep" focused. While NVDA runs, changes wait for its restart, and the page offers "Restart NVDA now".
- Without NVDA on the computer, each add-on has a Download button that saves its file to the Downloads folder.

**Fonts**
- The Fonts page lists each font with its category, number of styles, source, designer, licence and size in words, so no one needs to see a sample to choose.
- Search, filters and the number of matching fonts are all read by screen readers.

## How we check it

- Every window, page, dialog and menu is checked through the accessibility interface that screen readers use (AT-SPI on Linux), to make sure each control has a name, a role and a state, and that headings have their levels.
- Status announcements and focus moves are recorded while installs, updates and removals run on a real copy of the launcher.
- The color contrast of both color schemes is checked by the launcher's automated tests every time it is built.
- Every installer of the launcher (Flatpak, `.deb`, `.rpm`, Arch package, Windows setup and macOS disk image) is installed, started and removed on GitHub's test machines before a release.

## Feedback

We want to hear from you about BlindCraft Launcher's accessibility: anything that is hard to reach, not announced, not read by your screen reader, or hard to see.

Please open an issue at https://github.com/BlindCraftTeam/blindcraft-launcher/issues. If you use a screen reader, please tell us which one, its version, and your operating system.

This statement was written on December 13, 2026, for BlindCraft Launcher version 0.1.0, and updated on December 19, 2026, for version 0.1.11.
