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
- Installs your system's own kind of package (`.deb`, `.rpm` or Arch package) when an app publishes one, through your system's password prompt, one at a time.
- Settings in the ArtCraft Launcher style: Appearance (mode, logo, density, text size, icon size, your own app icons), Storage (room each app takes, free room on the disk, moving an app to another folder) and more.
- Works with AI assistants as an MCP server.
- Has a tray icon, update notifications, start at login, and updates itself.
- Announces every result through its status line. Every dialog starts on its safest button and closes with Esc.

## Getting it

Download the file for your system from the [latest release](https://github.com/BlindCraftTeam/blindcraft-launcher/releases/latest):

| System | File | How to install |
|---|---|---|
| Linux (any) | `blindcraft-launcher-<version>-linux-x86_64.flatpak` | `flatpak install --user blindcraft-launcher-<version>-linux-x86_64.flatpak` |
| Debian, Ubuntu | `blindcraft-launcher_<version>_amd64.deb` | `sudo apt install ./blindcraft-launcher_<version>_amd64.deb` |
| Fedora, Red Hat, Rocky, Alma | `blindcraft-launcher-<version>-1.x86_64.rpm` | `sudo dnf install ./blindcraft-launcher-<version>-1.x86_64.rpm` |
| openSUSE | `blindcraft-launcher-<version>-1.x86_64.rpm` | `sudo zypper install --allow-unsigned-rpm ./blindcraft-launcher-<version>-1.x86_64.rpm` |
| Arch Linux | `blindcraft-launcher-<version>-1-x86_64.pkg.tar.zst` | `sudo pacman -U blindcraft-launcher-<version>-1-x86_64.pkg.tar.zst` |
| Windows | `blindcraft-launcher-<version>-windows-x86_64-setup.exe` | Open it and follow the installer. It installs for your user only. |
| macOS | `blindcraft-launcher-<version>-macos-universal.dmg` | Open it and drag BlindCraft Launcher to Applications. The first time, open it with right-click > Open. |

`SHA256SUMS.txt` in each release lists the SHA-256 of every file.

The launcher updates itself. A launcher installed from a `.deb`, `.rpm` or Arch package updates through your system's package tool, and a Flatpak through Flatpak.

On Windows, updates install without the installer's screens: the launcher's own update, and the update of an app installed with an MSI, NSIS or Inno Setup installer, or NVDA. The installer keeps the folder and choices from the first install, and Windows is never restarted without asking. A first install shows the installer's screens, and so does the update of an app whose installer is of another kind.

### Building it yourself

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

The window has the Apps and Fonts pages, and a Nightly page while Nightly builds are on. Tab moves between controls, Enter or Space uses them, and Esc closes dialogs and menus.

Each app has one main button that says what it will do: Install, Update to a version, Open, or Coming soon when the app has no release yet. Its "More actions" menu holds release notes, choosing a version, pinning, reinstalling and uninstalling, and links to the app's pages.

Settings has these sections, listed at its left: General, Updates, Appearance, Storage, Fonts and Advanced. A card at the right of each section tells you more about it.

- **General** has the tray and Start at login switches, and "Runtime & folders": where the launcher runs from and keeps its settings and logs.
- **Updates** sets how often the launcher checks, whether updates install themselves, and the release channel. Beside it, "What's new" shows the release notes of the launcher version you are running.
- **Appearance** sets the mode (match the system, light or dark), the logo in the header, density, text size (75% to 300%; Ctrl and plus or minus do the same) and the size of app icons on the cards. A live preview shows each choice as you make it. Under "Custom app icons" you can give any BlindCraft app a picture of your own (PNG, ICO, JPEG or BMP), and with "Update app shortcuts" on, the menu entry or Start menu shortcut the launcher made for that app shows it too.
- **Storage** shows the downloads cache, the folders for installed apps and for the installer cache (each can be changed with your system's folder dialog), how much room each installed app takes and in total, and the free room on the disk. **Move** moves an app the launcher unpacked (tar.gz, AppImage, zip) to another folder and points its menu entry or shortcut there; Flatpaks, system packages and installer programs stay where their installer put them.
- **Fonts** has the font store's switches: font downloads, previews, and whether new fonts are for the Craft apps only. Every Craft app shares them.
- **Advanced** has Nightly builds, a proxy, and Reset, with "Diagnostics & backup" beside them (Copy diagnostics, Export settings, Open logs).

### How often it asks GitHub

The launcher asks GitHub when it starts, when you press Check for updates (or Check now), and on the schedule in Settings › Updates. An answer GitHub gave in the last hour is used again without asking (in the last two minutes, for a check you ask for), so opening and closing the launcher doesn't ask again. It asks GitHub's API at most 30 times an hour, counted across restarts, and stops 10 short of what GitHub says is left for your internet address, so other computers there keep some. When it has used its share, it shows the saved answers and says when it will ask again ("Next GitHub check at 14:05"). When the API can't answer, an app's latest version is read from its release page on github.com instead, which doesn't count against GitHub's limit.

## Using it from an AI assistant

BlindCraft Launcher is also an MCP server, like ScanCraft, TagCraft and BrailleCraft. Started with `blindcraft-launcher --mcp`, it lets an AI assistant such as Claude Code or Claude Desktop list the apps, check for updates, install, update, open and uninstall them, and search, install and remove fonts, with the same checks as the window. [docs/MCP.md](docs/MCP.md) says how to connect it and lists the tools.

## How apps are installed

Most apps are installed for your user only, with no administrator password. On Linux, an app that publishes your system's own kind of package is installed with your system's package tool instead, which asks for your password in the usual way.

| System | Kinds of download it installs, best first | Where they go |
|---|---|---|
| Linux | Your system's own package: `.deb` (Debian, Ubuntu, Mint), `.rpm` (Fedora, Red Hat, openSUSE) or Arch package (`.pkg.tar.zst`; Arch, EndeavourOS, Manjaro); then Flatpak, AppImage, tar.gz | System packages with apt-get, dnf, zypper, rpm or pacman, through the password prompt; Flatpak for your user; AppImages in `~/Applications`; tar.gz in the launcher's `apps` folder, with a menu entry |
| Windows | Installer (`.exe`), Windows Installer package (`.msi`), zip | Installers run as usual; `.msi` packages for you only or for everyone; zips go in `%LOCALAPPDATA%\Programs\BlindCraft` (for you) or `%ProgramFiles%\BlindCraft` (for everyone), with a Start menu entry |
| macOS | Disk image (`.dmg`), zip | `~/Applications` (for you) or `/Applications` (for everyone) |

On Windows and macOS, Settings › Storage › "Install new apps for" chooses **Only me** (the default, no password) or **Everyone on this computer**, which asks for an administrator's permission. Apps already installed stay where they are, and an installer program (`setup.exe`) asks its own question about who it is for.

System packages come first only when the launcher itself is installed normally. Run as a Flatpak it prefers Flatpaks, and run as an AppImage it prefers AppImages. A launcher Flatpak that can't reach the system outside its sandbox installs the tar.gz builds into its own folder and runs them inside the sandbox, each with a `home` folder of its own for its settings, kept across updates. Image-based systems such as Fedora Silverblue don't take system packages, so they get the next kind on the list.

The launcher never replaces an app while that app is running.

## Adding other projects

The launcher reads [apps.md](apps.md) from this repository each time it checks for updates. To add a project, put its GitHub address on a line of its own:

```
https://github.com/owner/repo
```

To show the project under a name of your choosing, write the line as a link with that name:

```
[My App](https://github.com/owner/repo)
```

Only lines that start with a GitHub address, or with a link to one, count, so the file can also hold headings and notes. The project shows up in the launcher with its name (from the link, or else from the repository) and its GitHub description.

For the launcher to install a project, the project's releases on GitHub need these things:

- **A system in each file name:** `linux`, `windows` or `win`, or `macos`, `mac` or `darwin`. A file name without a system still works when its kind belongs to one system: Flatpak, AppImage, `.deb`, `.rpm` and `.pkg.tar.zst` count as Linux, `.exe` and `.msi` as Windows, and `.dmg` as macOS. An `.exe` is run as an installer unless its name says `portable`.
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

That folder holds `settings.json`, the list of installed apps (`installed.json`), downloads in progress, saved replies from GitHub, and the log (`logs/blindcraft-launcher.log`). The log has a timestamped line for every step. For bug reports, Settings › General has "Open logs", and Settings › Advanced › "Diagnostics & backup" has "Copy diagnostics".

## For developers

The code is a Cargo workspace:

| Folder | What it holds |
|---|---|
| `crates/core` | The app list, release reading, choosing the download for a computer, and version comparison. No network or disk access. |
| `crates/native` | GitHub requests, downloads and checks, installing, finding installed apps, opening them, and the log. |
| `crates/ui` | The window, built with egui and AccessKit. |
| `apps/blindcraft-launcher` | The program itself, with the tray icon and notifications. |
| `packaging` | The Flatpak, `.deb`, `.rpm`, Arch, Windows (NSIS) and macOS builds. `.github/workflows/release.yml` builds them all for a release. |
| `.github/workflows/platform-tests.yml` | Tests on GitHub's machines: installs, starts and removes every launcher installer, and runs `crates/native/examples/platform_check.rs` on Ubuntu, Fedora, Windows, macOS and in the Flatpak. |

Run the tests with:

```
cargo test --workspace
```

The tests include the contrast of both color schemes, choosing downloads from real BlindCraft release file names, and downloads that fail their SHA-256 check.

## Feedback

Please open an issue at https://github.com/BlindCraftTeam/blindcraft-launcher/issues. If something is hard to reach or not read by your screen reader, tell us which screen reader, its version, and your operating system.

## License

MIT or Apache-2.0, at your choice.
