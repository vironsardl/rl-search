# rl_search

Spotlight-style search for Windows, written in Rust with Tauri 2. See `PLAN.md` for the feature comparison with macOS.

**Beta:** rl_search is still being tested. Expect bugs and changes between versions.

## Install

1. Download `rl_search_x.y.z_x64-setup.exe` from the [latest release](https://github.com/vironsardl/rl-search/releases/latest).
2. Run it. Windows may show "Windows protected your PC" because the installer is not code-signed yet. Choose **More info**, then **Run anyway**.
3. Press **Alt+Space** to search. rl_search starts with Windows and updates itself from Settings, Updates.

Windows 10 or 11, 64-bit.

## Run from source

```powershell
cargo run --release -p rl_search
```

Press **Alt+Space** to open and close. The whole user folder is indexed, including hidden files and app data, which are listed after your own files. If another program holds that shortcut, Ctrl+Alt+Space or Ctrl+Shift+Space is used. The tray icon has Open, Settings and Quit.

## Starts with Windows

On first run rl_search turns on **Start with Windows** and shows a notification. After login it runs hidden in the tray, so Alt+Space works without opening it. Turn it off in Settings. The startup entry is rewritten on every launch, so moving the exe does not break it.

## Build an installer

```powershell
npx "@tauri-apps/cli@2" build
```

## Keys

| Key | Does |
|---|---|
| Enter | Open, run, copy or paste |
| Up / Down | Move. Up in an empty field recalls earlier searches |
| Ctrl+1 to 4 | Apps, Files, Actions, Clipboard |
| Space | Preview, after moving with the arrows |
| Tab | Search inside the selected folder |
| Ctrl+R or Ctrl+Enter | Show in Explorer |
| Ctrl (hold) | Show the full path |
| Ctrl+C | Copy the result |
| Ctrl+B | Search the web |
| Ctrl+K | Set a quick key for the selected action |
| Del | Remove the selected clipboard item |
| Ctrl+, | Settings |
| Esc | Back, clear, close |

## Things to type

| Example | Result |
|---|---|
| `15% of 85`, `√144`, `200 + 10%` | Calculator |
| `72 F in C`, `5 miles in km`, `$20 in riel` | Conversion |
| `time in Paris` | World clock |
| `define serendipity` | Definition on the web |
| `/pdf` then Enter | Only PDFs |
| `kind:image date:this week` | Filters: `kind:` `ext:` `name:` `date:` `created:` |
| `report -draft`, `cat OR dog` | Leave out, either |
| `timer 5m`, `note buy milk`, `email a@b.com` | Run an action with text |

Dates are `YYYY-MM-DD` or `DD/MM/YYYY`, with `>`, `<`, `a..b`, `today`, `yesterday`, `this week`, `last month`.

## Plugins

Create a folder in the plugins folder (Settings, Open plugins folder) with a `plugin.json`:

```json
{
  "name": "Ping",
  "description": "Ping a host",
  "command": "ping.exe",
  "args": ["-t", "{query}"]
}
```

`{query}` is replaced with the text typed after the plugin name or quick key. A plugin runs with your user rights, so only add ones you trust. Batch files are not accepted, and typed text cannot be passed to a command string (`cmd /c`, `powershell -Command`). For PowerShell, use `-File script.ps1`, then `{query}`.

## Data

Stored in `%APPDATA%\com.rlsearch.app`. Clipboard history is off until you turn it on. Copies marked private by password managers are skipped. Two automatic network requests exist, and Settings can turn each off: currency rates, and a daily check for a new version on GitHub (no personal data is sent). The saved file index (`index.snap`) lists your file names and stays on this PC.

## Not done yet

Text inside images (OCR), searching another app's menus, mail, calendar and contacts, a weather card, an offline dictionary, and AI features.

## Releasing

1. Put the notes for the new version at the top of `CHANGELOG.md` under `## x.y.z`, and bump `version` in `src-tauri/tauri.conf.json`.
2. `git tag vx.y.z && git push --tags`. The workflow builds the installer, signs it and publishes the release with `latest.json`.
3. Installed copies find it within a day, or at once from Settings, Updates.

One-time setup: add the repository secret `TAURI_SIGNING_PRIVATE_KEY` (contents of the private key file made by `npx @tauri-apps/cli@2 signer generate --ci -p ""`, a key with no password). Keep a backup of that key: without it, installed copies cannot update.

## License

MIT. Free to use, change and share. See `LICENSE`.
