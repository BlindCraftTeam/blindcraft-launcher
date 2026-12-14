# BlindCraft Launcher

BlindCraft Launcher installs, updates and opens the BlindCraft Team's apps: ScanCraft, TagCraft and BrailleCraft, along with other useful projects we list. It runs on Linux, Windows and macOS.

Every screen works with screen readers (Orca, NVDA, Narrator and VoiceOver) and with the keyboard alone, and is built to meet WCAG 2.2 at levels A and AA. Read [ACCESSIBILITY.md](ACCESSIBILITY.md) for the details.

## What it does

- Lists every app in the [BlindCraftTeam](https://github.com/BlindCraftTeam) organisation on GitHub, plus every project listed in [apps.md](apps.md).
- Shows which apps are installed and at what version, and tells you when an update is out.
- Installs the right download for your computer and checks it against its SHA-256 before installing it.
- Lets you pause, resume and cancel downloads, update all apps at once, and keep an app at a version you choose.
- Gives each app a details page with its overview, pictures and their descriptions, release notes and installation facts.
- Has a Fonts page for the Google Fonts and Noto fonts shared with the Craft apps, with search, filters, favourites, install and remove.
- Offers Beta and Nightly builds, installed beside the stable copy.
- Has a tray icon, update notifications, start at login, and updates itself.
- Announces every result through its status line. Every dialog starts on its safest button and closes with Esc.

## Getting it

Build it with Rust 1.90 or newer:

```
git clone https://github.com/BlindCraftTeam/blindcraft-launcher
cd blindcraft-launcher
cargo build --release
./target/release/blindcraft-launcher
```

On Windows, the last line is `target\release\blindcraft-launcher.exe`.

To start it in the tray without opening the window, run it with `--background`.

## Using it

The window has three pages: Apps, Fonts and Nightly. Tab moves between controls, Enter or Space uses them, and Esc closes dialogs and menus.

Each app has one main button that says what it will do: Install, Update to a version, Open, or Coming soon when the app has no release yet. Its "More actions" menu holds release notes, choosing a version, pinning, reinstalling and uninstalling, and links to the app's pages.

Settings has these sections: General, Folders, Community, Updates, Release channel, Launcher, Appearance, Storage, Install folder, Network, Nightly builds, Diagnostics and backup, and Reset.

## How apps are installed

Everything is installed for your user only, so no administrator password is needed.

| System | Kinds of download it installs, best first | Where they go |
|---|---|---|
| Linux | Flatpak, AppImage, tar.gz | Flatpak for your user; AppImages in `~/Applications`; tar.gz in the launcher's `apps` folder, with a menu entry |
| Windows | Installer (`.exe`), Windows Installer package (`.msi`), zip | Installers run as usual; zips go in `%LOCALAPPDATA%\Programs\BlindCraft`, with a Start menu entry |
| macOS | Disk image (`.dmg`), zip | `~/Applications` |

`.deb` and `.rpm` packages need an administrator, so the launcher offers them as downloads instead of installing them.

The launcher never replaces an app while that app is running.

## Adding other projects

The launcher reads [apps.md](apps.md) from this repository each time it checks for updates. To add a project, put its GitHub address on a line of its own:

```
https://github.com/owner/repo
```

Only lines that start with a GitHub address count, so the file can also hold headings and notes. The project shows up in the launcher with its name and its GitHub description.

For the launcher to install a project, the project's releases on GitHub need these things:

- **A system in each file name:** `linux`, `windows` or `win`, or `macos`, `mac` or `darwin`. A file name without a system still works when its kind belongs to one system: Flatpak, AppImage, `.deb` and `.rpm` count as Linux, `.exe` and `.msi` as Windows, and `.dmg` as macOS. An `.exe` is run as an installer unless its name says `portable`.
- **A version in each release tag:** `v1.2.0`, `1.2.0`, or a word in front such as `release-1.2.0`.
- **A processor in each file name** when there are builds for more than one: `x86_64`, `x64` or `amd64` for Intel and AMD, and `aarch64` or `arm64` for ARM. A name with no processor counts as Intel and AMD 64-bit.
- **A SHA-256 from GitHub for each file.** GitHub gives one for every file uploaded to a release since June 2025. A file without one is not installed, because it can't be checked.

A project without a release is listed as "Coming soon". A project with no build for your computer shows "No build for this computer" instead of an Install button.

## Where it keeps its files

| System | Folder |
|---|---|
| Linux | `~/.local/share/blindcraft-launcher` |
| Windows | `%LOCALAPPDATA%\BlindCraft Launcher` |
| macOS | `~/Library/Application Support/BlindCraft Launcher` |

That folder holds `settings.json`, the list of installed apps (`installed.json`), downloads in progress, saved replies from GitHub, and the log (`logs/blindcraft-launcher.log`). The log has a timestamped line for every step. Settings has "Open the log folder" and "Copy diagnostics" buttons for bug reports.

## GitHub's limit

Without signing in, GitHub answers 60 requests an hour. The launcher saves each reply and asks GitHub only whether it has changed, and those questions don't count against the limit. If the limit is reached, the launcher shows the saved list and says when the next check can run.

## For developers

The code is a Cargo workspace:

| Folder | What it holds |
|---|---|
| `crates/core` | The app list, release reading, choosing the download for a computer, and version comparison. No network or disk access. |
| `crates/native` | GitHub requests, downloads and checks, installing, finding installed apps, opening them, and the log. |
| `crates/ui` | The window, built with egui and AccessKit. |
| `apps/blindcraft-launcher` | The program itself, with the tray icon and notifications. |

Run the tests with:

```
cargo test --workspace
```

The tests include the contrast of both color schemes, choosing downloads from real BlindCraft release file names, and downloads that fail their SHA-256 check.

## Feedback

Please open an issue at https://github.com/BlindCraftTeam/blindcraft-launcher/issues. If something is hard to reach or not read by your screen reader, tell us which screen reader, its version, and your operating system.

## License

MIT or Apache-2.0, at your choice.
