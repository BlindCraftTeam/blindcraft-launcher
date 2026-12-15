# Using BlindCraft Launcher from an AI assistant (MCP)

BlindCraft Launcher can work as an **MCP server**. MCP (Model Context Protocol) is the standard way AI
assistants such as Claude Code and Claude Desktop use outside tools. Connect the launcher once, and
you can ask the assistant things like:

- "Which BlindCraft apps do I have, and are any out of date?"
- "Install TagCraft, then open it."
- "Update everything."
- "Find a dyslexia-friendly font and install it."

The assistant uses the same steps as the launcher's window: every download is checked against its
SHA-256 before it is installed, each app is installed the way Settings says (for you, or for
everyone on Windows and macOS when Settings › Storage › "Install new apps for" says Everyone), and
an app that is running is never replaced or removed. On Linux, an app published as your system's
own package (`.deb`, `.rpm` or Arch package) is installed with your system's package tool, which
asks for your password in its own window, so you approve that step yourself.

## Connect it

The server is started with `blindcraft-launcher --mcp`. It has no window and can run while the
launcher's window is open.

**Claude Code**: in a terminal:

    claude mcp add blindcraft-launcher -- blindcraft-launcher --mcp

**Claude Desktop**: add this to its `claude_desktop_config.json` (Settings → Developer → Edit
Config), then restart Claude Desktop:

```json
{
  "mcpServers": {
    "blindcraft-launcher": {
      "command": "blindcraft-launcher",
      "args": ["--mcp"]
    }
  }
}
```

**Other MCP clients**: a local (stdio) server with the command `blindcraft-launcher` and the
argument `--mcp`.

**The Flatpak**: the command is `flatpak` with the arguments
`run io.github.BlindCraftTeam.Launcher --mcp`, for example:

    claude mcp add blindcraft-launcher -- flatpak run io.github.BlindCraftTeam.Launcher --mcp

**The .deb, .rpm and Arch packages**: the program is `/usr/bin/blindcraft-launcher`.

**Windows**: the command is the installed `blindcraft-launcher.exe` with the argument `--mcp`:

    claude mcp add blindcraft-launcher -- "%LOCALAPPDATA%\Programs\BlindCraft Launcher\blindcraft-launcher.exe" --mcp

In `claude_desktop_config.json`, write the path with double backslashes
(`"C:\\Users\\YOUR-NAME\\AppData\\Local\\Programs\\BlindCraft Launcher\\blindcraft-launcher.exe"`).

**macOS**: the command is
`/Applications/BlindCraft Launcher.app/Contents/MacOS/blindcraft-launcher` (or the same inside
`~/Applications`) with the argument `--mcp`.

## What the assistant can do

| Tool | What it does |
|---|---|
| `list_apps` | Every app: id, name, publisher, installed version, latest version and where it stands (Not installed, Update available, Up to date, No build for this computer, Coming soon). |
| `app_details` | One app: description, publisher, GitHub page, latest release with its date and notes, the download for this computer, and the installed copy. |
| `check_for_updates` | Asks GitHub for the latest versions now and lists the apps with an update. |
| `install_app` | Installs an app: the latest release, the version it is held at, or a `version` you name. |
| `update_app` | Updates one installed app to its latest release. |
| `update_all` | Updates every installed app that has a newer release. |
| `open_app` | Opens an installed app, with its launch options. |
| `uninstall_app` | Removes an installed app. It needs `confirm: true`, so the assistant has to ask you first. |
| `search_fonts` | Searches the Google Fonts and Noto fonts the Craft apps share, by name or designer. |
| `install_font` | Installs a font family, for every program or for the Craft apps only, as Settings › Fonts says. |
| `remove_font` | Removes a font family installed from the font store. It needs `confirm: true`. |

Apps are named by their id or their name, as `list_apps` shows them.

## Good to know

- The server reads the launcher's settings: the release channel, versions you hold apps at,
  launch options, the install folder and the proxy. It doesn't change them.
- An install waits for its download to finish, so a large app takes a while to answer.
- The server shares the launcher's GitHub budget (at most 30 requests an hour), and reuses
  answers from the last hour; `check_for_updates` asks again unless GitHub answered in the last
  two minutes.
- If the launcher's window is open while the assistant installs something, the window shows it at
  its next check, or straight away with Check for updates.
- Each step is written, with its time, to `logs/blindcraft-launcher-mcp.log` in the launcher's
  data folder.
