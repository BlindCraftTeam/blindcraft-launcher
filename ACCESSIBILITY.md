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
- Toggle buttons, such as Pin and Favourite, report whether they are on or off. Progress bars report their percentage.
- Every result (an install finishing, an update found, a search's number of matches, an error) is announced through the status line without moving focus. A repeated message is still announced.
- Pictures from an app's page keep their descriptions. Icons that only decorate are hidden from the screen reader.

**Seeing the screen**
- Light, dark, or the system's own setting. Both color schemes meet the WCAG AA contrast ratios for text, controls and the focus ring.
- Text and controls can be made larger, up to three times normal size, and the spacing can be changed.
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

## Feedback

We want to hear from you about BlindCraft Launcher's accessibility: anything that is hard to reach, not announced, not read by your screen reader, or hard to see.

Please open an issue at https://github.com/BlindCraftTeam/blindcraft-launcher/issues. If you use a screen reader, please tell us which one, its version, and your operating system.

This statement was written on December 13, 2026, for BlindCraft Launcher version 0.1.0.
