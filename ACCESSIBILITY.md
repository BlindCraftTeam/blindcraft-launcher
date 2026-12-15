# Accessibility statement for BlindCraft Launcher

The Blind Craft Team builds BlindCraft Launcher for blind and low-vision people, so that installing, updating and opening our apps is as accessible as the apps themselves. Accessibility is part of every screen from the start, not something added afterward.

## Our commitment

BlindCraft Launcher aims to meet the Web Content Accessibility Guidelines (WCAG) 2.2 at levels A and AA, as applied to desktop software (W3C's WCAG2ICT guidance), and to work fully with the screen reader each person already uses: Orca on Linux, NVDA and Narrator on Windows, and VoiceOver on macOS.

## How BlindCraft Launcher is accessible

**Keyboard**
- Everything can be done from the keyboard: every page, button, menu, list, dialog and setting is reached with Tab and used with Enter or Space.
- Esc closes every dialog and menu.
- When a dialog opens, focus goes to its safest button; when it closes, focus goes back to the button that opened it.
- When an app's "More actions" menu opens, focus goes to its first item, and back to the menu button when it closes.
- There are no single-key shortcuts that could be pressed by accident.

**Screen readers**
- The launcher reports every part of its window to the screen reader through the operating system's accessibility interface (AT-SPI on Linux, UI Automation on Windows, NSAccessibility on macOS).
- Real headings with levels: the launcher's name, each section and each app or font. A screen reader can jump between them.
- The window is divided into named areas: the header, the page, and the status area.
- Apps and fonts are real lists. The table view has real column headers. Pages and settings sections are tabs, and short choices are radio button groups.
- Buttons say what they act on: "Install TagCraft", "More actions for ScanCraft", "Remove Abel".
- Toggle buttons, such as Pin and Favourite, report whether they are on or off. Settings' on/off choices are switches that report their state, and their line of help is read as their description. Progress bars, including the disk bar in Settings › Storage, report their percentage.
- In Settings › Appearance, the logo styles are a radio group named "Logo", and each style is read by its name ("Wordmark, accent B"). The live preview's sample buttons say in their names that they are samples and what they do.
- Custom app icons: each app's "Set icon", "Change" and "Reset" buttons name the app ("Set icon for TagCraft"). The picture is chosen in the system's own file dialog. After Reset, focus moves to the same row's "Set icon" button.
- Settings has a visible "Settings" heading. Its sections (General, Updates, Appearance, Storage, Fonts, Advanced) are a list of tabs at the left, and the card beside each section is a named area of its own. Done goes back to the page you came from.
- Settings › Advanced › Reset asks before it acts: "Reset…" is replaced by "Cancel" and "Reset", focus moves to Cancel, and the question is announced.
- Moving an app (Settings › Storage › Move) uses the system's own folder dialog. An app that can't be moved has its Move button turned off, and the reason is its description.
- Installing or removing a system package (`.deb`, `.rpm` or Arch package) uses your system's own password prompt, which your screen reader reads as it reads any other. The Uninstall dialog says beforehand that a password will be asked for, and the result is announced in the status line.
- Every result (an install finishing, an update found, a search's number of matches, an error) is announced through the status line without moving focus. A repeated message is still announced.
- Pictures from an app's page keep their descriptions. Icons that only decorate are hidden from the screen reader.

**Seeing the screen**
- Light, dark, or the system's own setting. Both color schemes meet the WCAG AA contrast ratios for text, controls and the focus ring.
- Text and controls can be made larger, up to three times normal size (Settings › Appearance › Text size, or Ctrl and plus or minus), and the spacing can be changed (Density). A size set with Ctrl and plus or minus is announced and kept for next time, the same as one chosen in Settings. Text size scales text, controls and icons together, so text never spills out of its control.
- Emoji in release notes and app descriptions are shown as emoji, not as empty boxes.
- The status line at the bottom wraps onto more lines when it needs them, so a long message is never cut off.
- A clear focus ring always shows where you are, and the focused control is scrolled into view so it is never hidden.
- The window works down to 320 pixels wide without sideways scrolling: the table turns into one column of cards on narrow windows.
- An app's state ("Installed", "Update available", "Coming soon") is always written in words, never shown by color alone.

**Nothing timed, nothing moving**
- Nothing you need to do has a time limit, and nothing moves on its own except download progress, which can also be read as a number.
- Notifications about updates are also written in the launcher's status line, so nothing exists only in a notification.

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

This statement was written on December 13, 2026, for BlindCraft Launcher version 0.1.0, and updated on December 15, 2026, for version 0.1.3.
