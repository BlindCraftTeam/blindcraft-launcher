# ArtCraft Launcher feature list, for BlindCraft Launcher

Read from storytold/craft-launcher `crates/ui-egui/src` (2026-12-13) and the running ArtCraft Launcher.
BlindCraft Launcher rebuilds these screens and features for the BlindCraft apps, every one usable with a
screen reader and the keyboard alone and meeting WCAG 2.2 A and AA.

## Window
- Header: brand button (goes home), page tabs (Apps; Fonts, Extensions in ArtCraft), the search box
  ("Search apps", matches listed as you type, arrows and Enter pick one), bell (Announcements), Settings.
- Launcher update banner: "<Launcher> <version> is available." with Update and restart (or Download),
  What's new, Dismiss; while it runs: Downloading <done> of <total>, Verifying…, Installing, then restarting….
- Toolbar: All apps / Official / Community tabs (only when there are community apps), Sort, Hidden Apps <n>
  (only while some are hidden), Update all (only while updates are waiting), Check for updates, view
  switch (Small, Medium, Large cards, or Table).
- Sort orders: Name (A–Z), Name (Z–A), Recently updated, Frequently used, Installed, Not installed, Custom.
- Catalog: Pinned apps first (own order), then the rest. Card: icon, name, "by <publisher>", description,
  status, version line ("0.1.0 installed → 0.2.0 released", "Version 0.1.0 installed", "Installed · latest
  0.2.0"), main button, pin toggle, "…" menu. Table columns: App, Description, Publisher, Version, Actions;
  headers sort.
- Footer: "Checked <n> min ago · using GitHub" (or "Checking for updates…", "Not checked yet"), "Next
  GitHub check at HH:MM" while rate limited, links (website, GitHub, Discord, social accounts).
- Toast messages for results.

## Main button states
Install · Update to <v> (beside "Open <installed>": "Open <installed> without updating. <latest> stays
available.") · Retry install · Retry update to <v> · Open · Install version <v> (pinned) · Download (where
the launcher can't install) · Coming soon (no release) · Checking… · Not available · Offline.

## While a job runs
Downloading <name> <version>, <done> of <total> · Pause download / Resume download · Cancel download ·
Discard download · Reconnecting… · Verifying checksum… · Waiting for another download… · Waiting for
another app… · Installing… · Removing… · Moving….

## "…" menu (also right-click on a card)
Open · Release notes · Choose version · Pin to top / Unpin / Move up / Move down · Download again ·
installed actions (Launch options…, Add desktop shortcut, Reinstall, Uninstall…) · Website · GitHub
repository · All releases · Hide App / Unhide App.

## App details page (from the card)
- Top: icon, name, "by <publisher>", main button, Previous app, Next app, Close (Esc).
- Tabs: Overview, Gallery, Release notes, Manage.
- Overview: About this app, Features, Latest release (Version, Released, Download size, Platforms),
  What's new in <version>.
- Gallery: pictures, Enlarge picture, Previous picture (←), Next picture (→), Close (Esc).
- Release notes: notes as published, "Show <n> more changes", Full changelog.
- Manage: Installation (Version, Installed with, Updates, Latest release, Location, Copy path), Launch
  options, Actions (Choose version, Download again, Pin, Hide, Reinstall, Uninstall…).
- Links: App website, Source code, All releases, Support.

## Dialogs
Release notes · Uninstall <name>? (says how it's removed and that documents and settings stay) · Launch
options (flags each time the app opens) · Replace what's there? · Go back to <version>? · Install folder ·
Choose version (list of releases, Install version <v>, pins the app) · Unlock version? · launcher update.

## Announcements (bell)
Unread / All, Mark all read, each: View announcement, Dismiss; "No announcements".

## Settings
- General: Keep running in the tray · Start at login · Hide community apps · Community (Discord link) ·
  Language · Runtime & folders (tray status, install scope, program folder, Open config, Open logs).
- Updates: Check for updates (how often) · Install updates automatically · Notify me when an update is
  ready · Ask for permission once · Simultaneous downloads · Release channel (Stable / Beta) · Launcher
  version (Check now, What's new).
- Appearance: Mode (system/light/dark) · Theme · Logo · Density (Compact / Comfortable) · Text size ·
  Icon size · Custom app icons.
- Storage: disk free/used · Space used by apps · Installed apps location (Change, Use default) ·
  Downloads cache (size, Clear cache) · Open folders.
- Advanced: Proxy · Nightly builds · Reset the launcher · Diagnostics & backup (Copy diagnostics, Export
  settings…, Open logs).
- About: launcher version, Quit. (BlindCraft Launcher shows the launcher's version and What's new in
  Settings › Updates.)
- Per system: Install new apps as (format), "Updates always use the format an app was installed with."

## ArtCraft-only parts
Extensions page (craft.ing), API & Local Models, 15 interface languages, community apps.

BlindCraft Launcher has its own Fonts page (the Google Fonts and Noto fonts shared with the Craft
apps), its own MCP server (`blindcraft-launcher --mcp`), Nightly builds, and custom app icons.
