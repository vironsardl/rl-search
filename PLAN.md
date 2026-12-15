# rl_search: a Spotlight-style search for Windows, in Rust

Status (15 Dec 2026): **phases 0 to 7 built**, AI skipped by choice. Phase 8 (OCR, menu command search, mail and calendar connectors) and phase 9 are not built. Also not built from the tables below: weather card, offline dictionary (definitions open the web), contacts.

## 1. What Mac Spotlight does, and what we can do on Windows

Baseline: macOS 26 Tahoe, the best documented version. macOS 27 adds Siri AI on top (last table).

**Match**: **Full** = same behaviour is practical. **Partial** = close, with limits. **No** = tied to Apple's ecosystem.

### Window and navigation

| Spotlight | rl_search | Match |
|---|---|---|
| Command+Space opens and closes | Alt+Space, changeable (it replaces the Windows window menu shortcut) | Full |
| Floating bar, movable and resizable | Frameless, blurred (acrylic), always on top | Full |
| Four modes: Apps, Files, Actions, Clipboard (Command+1 to 4) | Ctrl+1 to 4, plus four round buttons on mouse movement | Full |
| Up arrow recalls past searches | Same | Full |
| Enter opens; arrows move | Same | Full |
| Space for Quick Look | Preview for images, text, code, PDF, audio, video. Space previews only after you move with the arrows, so typing still works | Partial (not every file type) |
| Command+R shows file in Finder | Ctrl+R shows it in Explorer | Full |
| Hold Command to see the path | Hold Ctrl | Full |
| Drag a result into another app | Same | Full |

### Search

| Spotlight | rl_search | Match |
|---|---|---|
| Apps | Start menu shortcuts and Store apps | Full |
| Files and folders | Own file name index, updated live | Full |
| Text inside documents and PDFs | Windows Search index (already running on this PC) | Partial (only indexed locations) |
| Text inside images (Live Text) | Windows OCR, run in the background | Partial |
| One ranked list, learns your habits | Fuzzy match + how often and how recently you pick a result | Full |
| Tab to search inside an app or folder | Same | Partial (apps need a connector) |
| `/` filter, such as `/pdf` | Same | Full |
| `kind:` `name:` `author:` `created:` `date:`, AND / OR / NOT, `-` | Own query parser | Full |
| Calculator (`15% of 85`, `√144`) | Built in | Full |
| Unit, temperature, currency conversion | Built in; currency needs a free online rate source | Full |
| World clock (`time in Paris`) | Built in | Full |
| Definitions | Offline dictionary | Partial |
| Settings results | Windows Settings and Control Panel pages | Full |
| Contacts, calendar, mail, messages | Needs a connector per service (Outlook, Google) | Partial |
| Web, weather, flights, restaurants, showtimes | "Search the web" row opens your browser; weather card from a free API | Partial |
| Cloud files | OneDrive, Google Drive and others when synced locally | Partial |

### Actions and clipboard

| Spotlight | rl_search | Match |
|---|---|---|
| Run actions without opening the app (email, event, timer, translate, remove background) | Built-in actions; some need an account or a model | Partial |
| Third-party actions (App Intents) and Shortcuts | Plugin system: a manifest plus a script or program | Partial |
| Quick keys (type `st` to start a timer) | Same, user defined, with suggestions | Full |
| Search the current app's menu commands | Windows UI Automation | Partial (many apps expose no menus) |
| Clipboard history: text, images, files, links | Same. Enter pastes | Full |
| Expiry: 30 min, 8 h (default), 7 days | Same, plus clear all | Full |

### Settings and privacy

Turn result categories and apps on or off, exclude folders, clear search history, reset quick keys, turn clipboard history off, start with Windows, tray icon. All **Full**.

### macOS 27 additions

| Spotlight | rl_search | Match |
|---|---|---|
| "Search or Ask": chat with Siri AI | Ask an AI model, local or cloud, your choice | Partial |
| Search by meaning | Local embedding index | Partial |
| Ask about something on screen (Shift+Command+Space) | Select a screen area, send to the model | Partial |

### Not possible

iPhone apps through iPhone Mirroring, Universal Clipboard with Apple devices, and Siri itself.

## 2. Technology

| Part | Choice | Why |
|---|---|---|
| App shell | **Tauri 2** | Rust does all the logic; the interface is HTML, CSS and TypeScript, which makes the Mac look easiest |
| Window blur | `window-vibrancy` | Windows acrylic |
| Hotkey | `tauri-plugin-global-shortcut` | Official plugin |
| Fuzzy matching | `nucleo` | Fast, typo tolerant ranking |
| File watching | `notify` | Live index updates |
| Storage | SQLite (`rusqlite`) | History, ranking, quick keys, clipboard |
| Content search | Windows Search through the `windows` crate | Reuses the existing index. **Riskiest part: prototype first** |

**Alternative if you want Rust only:** Slint or egui. No web code, but matching the Mac look takes much more work.

**File index:** start by scanning your own folders, which needs no admin rights. Reading the NTFS file table (`usn-journal-rs` or `ntfs-reader`) can come later for instant whole-drive search, but it needs admin rights.

## 3. Architecture

```
rl_search/
  crates/
    core/       query parser, ranking, provider interface
    index/      file scan, watcher, Windows Search, OCR
    providers/  apps, files, calc, convert, clipboard, actions, settings
    plugins/    third-party actions
  src-tauri/    window, hotkey, tray, commands
  ui/           search bar, result list, preview
```

Every result source implements one `Provider` interface. Providers run in parallel and stream results, so a slow one never blocks typing.

## 4. Phases

Each phase ends with a working app you can try.

| # | Phase | Done when |
|---|---|---|
| 0 | Setup: Rust, C++ build tools, Tauri project; prototype Windows Search and Alt+Space | Both prototypes work on this PC |
| 1 | Search bar and app launcher | Alt+Space, type, Enter opens an app |
| 2 | File search, preview, reveal, drag | A new file appears in results within seconds |
| 3 | Calculator, conversions, world clock, definitions, settings results, web search | Example queries above give correct answers |
| 4 | Filters, operators, content search, ranking | `/pdf`, `kind:image date:today` work |
| 5 | Modes (Ctrl+1 to 4) and clipboard history | History survives restart and expires on time |
| 6 | Actions, quick keys, plugins | `st` starts a timer |
| 7 | Settings screen, privacy, tray, autostart, installer | Installs cleanly |
| 8 | OCR, menu command search, mail and calendar connectors | Text in a screenshot is searchable |
| 9 | AI: ask, search by meaning, ask about screen | Optional; off by default |

Targets (to be measured, not guaranteed): window visible in under 100 ms, results in under 50 ms per keystroke.

Phases 0 to 7 cover Tahoe's main Spotlight experience.

## 5. Risks

- Clipboard history can capture passwords. Honour the Windows "exclude from history" clipboard flags and allow excluding apps.
- Windows Search only covers some folders by default.
- Another app (for example PowerToys) may already hold the hotkey.
- Connectors and AI need accounts or keys, and may send data off the PC. Both stay opt-in.

## 6. Research limits

Apple's guide pages did not load directly. Some points (calculations, Command+1 to 4, `/` filter, Tab, Quick Look, reveal) were confirmed from search excerpts of Apple's pages. The rest comes from third-party guides. The `kind:` and `date:` style operators come partly from old sources, so their exact behaviour on current macOS is unchecked.

Sources: [Apple: find with Spotlight](https://support.apple.com/guide/mac-help/find-what-you-need-with-spotlight-mchlp1008/mac), [Apple: shortcuts](https://support.apple.com/guide/mac-help/spotlight-keyboard-shortcuts-mh26783/mac), [Apple: calculations](https://support.apple.com/guide/mac-help/get-calculations-and-conversions-in-spotlight-mchldd6ba066/mac), [iDownloadBlog](https://www.idownloadblog.com/2025/08/06/how-to-use-new-spotlight-search-mac/), [iTechGuides](https://www.itechguides.com/what-you-can-do-with-spotlight-in-macos-26-tahoe/), [Cult of Mac](https://www.cultofmac.com/how-to/spotlight-mac), [MacRumors: macOS 27](https://www.macrumors.com/2026/09/17/new-features-changes-macos-27/), [Kirkville: search syntax](https://kirkville.com/spotlights-secret-search-syntax/)
