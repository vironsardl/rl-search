---
name: apple-hig-design
description: UX/UI design guidance for rl_search (a Spotlight-style launcher for Windows, Tauri + vanilla HTML/CSS/JS in ui/). Use it before designing, restyling, reviewing or adding any screen, row, control, setting, menu, preview, animation, empty state or message. It applies Apple's Human Interface Guidelines (macOS) to this project and says where Windows forces a different choice.
---

# Apple HIG design skill for rl_search

The user loves Apple design. The goal is a launcher that feels as calm, precise and native as Spotlight, while running on Windows. Source: https://developer.apple.com/design/human-interface-guidelines (read June 2026, 173 pages; condensed in `references/hig-rules.md`).

Read this file for every UI task. Open `references/hig-rules.md` when you need the detail behind a rule. Use `references/tokens.css` as the starting point for colors, type, spacing and motion values.

## How to apply it (workflow)

1. **Name the job.** One sentence: what does the person want to finish, and what is the fastest path? A launcher is "type, see, Enter". Anything that slows that path needs a reason.
2. **Reuse before inventing.** Use the existing pattern (row, chip, kbd hint, context menu, settings row) and the tokens in `ui/style.css`. A new control type is a last resort.
3. **Design all states**: rest, hover, pressed, selected, keyboard focus, disabled, loading, empty, error. HIG says a custom button must always have a press state.
4. **Check the checklist below** before saying it is done.
5. **Look at it.** Run the app (`cargo run --release -p rl_search`), test light and dark, and test with keyboard only. Do not claim a visual change works without looking.

## The eight principles, as decisions for this app

| Principle | What it means here |
|---|---|
| Purpose | Search first. The input is always the hero. No feature gets space unless it helps find or run something. |
| Agency | Stay out of the way. Never lock people into a flow; Esc always goes back one level. Make every action reversible or confirm when it is not (clear history, delete clipboard item). |
| Responsibility | Say what is stored and what goes online. Ask only for what is needed. Clipboard history stays opt-in, password-manager copies stay skipped, and the one network call (currency rates) stays switchable. |
| Familiarity | Mirror Spotlight and system conventions: Enter opens, arrows move, Space previews, Esc backs out. Same thing looks and acts the same everywhere. |
| Flexibility | Mouse and keyboard both work for everything. Respect Windows light/dark, contrast, reduced-motion and text-size settings. |
| Simplicity | Every element earns its place. Short labels. Progressive disclosure: hints and modes appear when relevant, not all at once. |
| Craft | Alignment on a grid, consistent radii, optical alignment of icons, no flicker on result updates. |
| Delight | Quiet. A smooth, short transition and a precise result card is delight. Decoration is not. |

## Look and feel rules (the short version)

Numbers tagged HIG come from Apple's pages (13 px body, 10 minimum, 28 px control, 4.5:1 and 3:1 contrast, about 12 px around bezeled controls). Everything else (row height, radii, durations, 4 px grid) is a project choice made to fit that spirit; change it with a reason.

**Layers.** Window = one translucent material (acrylic on Windows). Inside it, content is plain: no second glass layer on rows or cards. Use glass or blur only for the functional layer that floats above content (the search bar, the context menu). Thicker/more opaque material for text-heavy areas (menus, settings); thinner only where context should show through.

**Color.**
- Use semantic tokens (`--text`, `--dim`, `--line`, `--chip`, `--accent`), never raw hex in rules.
- One accent color, one meaning: "selected / primary / interactive". Do not reuse it for decoration.
- Never rely on color alone. A selected row is also shown by shape and weight changes where it matters, a state is also a word or icon.
- Soften pure white in dark mode (current `rgb(30,30,34)` is right). Do not add an app-only theme switch; follow the system.
- Text contrast: 4.5:1 up to 17 px, 3:1 for 18 px+ or bold. Check light, dark and Increase Contrast.

**Type.** System font only (Segoe UI Variable; SF Pro cannot be used on Windows). One family, hierarchy by size, weight and color.
- Body 13 px, secondary 12 px, smallest 11 px (macOS minimum is 10 pt, so stay at 11 px or above on Windows).
- Avoid Light (300) and thinner, especially under 20 px. Use Regular 400, Medium 500, Semibold 600.
- Scale: 24 hero input and calculator answer, 15 title, 13 body, 12 callout, 11 footnote. Do not add sizes.
- Sentence case for labels and buttons; Title Case only for menu items (HIG menu style). No ALL CAPS section headers.

**Layout.** 4 px base unit. Rows 44 px tall (macOS default control 28 px, minimum 20 px; 44 gives a comfortable list hit area). Space between separate controls at least 12 px (8 px when they sit inside one bezeled group). Align icons, titles and subtitles to shared left edges. Keep critical controls out of the bottom edge of the window; the footer carries hints only.

**Shape.** Concentric corners: inner radius = outer radius minus padding. Window 32, row 14 (10 px inset), chips and buttons 6, menu 8 with items 5. Do not add a new radius without a reason.

**Icons.** One stroke style (1.7 px, round caps), weight matched to adjacent text, optically centered in a 28 px slot. Use a familiar symbol for a familiar action (magnifier = search, folder, clipboard, bolt). Every icon-only control needs `aria-label` and a tooltip with its shortcut. Real app and file icons are shown as-is, never tinted.

**Motion.** Purposeful, short, interruptible.
- 120 to 200 ms for state changes; 200 to 300 ms for appear and disappear of panels. Ease-out for entering, ease-in for leaving.
- No animation on things done many times a second: typing results, moving the selection with arrows. Selection jumps; do not slide it.
- Never make people wait for an animation before they can type or press Enter.
- Honor `prefers-reduced-motion`: drop to a fade or nothing.
- Motion never carries information alone.

**Feedback.** Show something immediately (first results while the rest load, a quiet spinner only after about 300 ms). Say what happened after actions that are invisible (copied, pasted, timer started). Errors say what failed and what to try, in plain words, without blame. Warn before an irreversible action only; do not confirm routine ones.

## Component recipes

- **Search field.** Placeholder says what can be searched. Search starts on the first keystroke. Scope is always visible (mode chip or filter token). Defaults to the broadest scope. Up arrow in an empty field recalls history, and history is clearable (privacy).
- **Results list.** Text first, one line title plus one dim line of context, truncate in the middle for paths so the file name stays visible. Group by kind with quiet small headers, best match first. Selected row uses accent fill, white text, and 85 percent white for the dim line. Show the Enter action hint on the selected row only.
- **Preview pane.** Appears on demand (Space), never steals typing focus, same material as the list, content centered with the file name and facts below. Arrow keys keep driving the list.
- **Context menu.** Fewer than 8 items, most-used first, one submenu level at most, hide unavailable items, destructive item last and separated, shortcuts shown right-aligned in dim text, icon only when it is a familiar one. Every item also exists elsewhere (keyboard shortcut or row action).
- **Buttons.** One prominent (accent) button per view, for the most likely action; never prominent for a destructive action. Differences between buttons come from style, not size. Label with a verb. Append an ellipsis when it opens more UI. Always provide hover, pressed, focus and disabled states.
- **Settings.** Few settings, good defaults, grouped under short sentence-case headings. Use switches for on/off settings that matter, checkboxes for lists of options, a segmented control for 2 to 4 closely related choices, a popup menu for longer lists. Do not duplicate Windows settings; link to them. Apply changes immediately; no Save button except for text that needs validation. Restore the last open section.
- **Empty and error states.** Say what is missing and the next step, with one action button if there is one ("No results. Search the web", "Clipboard history is off. Turn on").
- **Quick answers (calculator, conversion, clock).** Large result, small input echo, Enter copies. Same card shape for all.

## Windows adaptations (decided, do not re-litigate)

| Apple | rl_search |
|---|---|
| SF Pro, SF Symbols | Segoe UI Variable, own SVG stroke icons (`ui/icons.js`) |
| Command | Ctrl |
| Option | Alt |
| Menu bar | Tray icon menu and in-window shortcuts |
| Liquid Glass / vibrancy | Acrylic window background plus semi-opaque `--bg`. Keep text on opaque-enough surfaces |
| pt | CSS px at 100 percent scale |
| Dock | Taskbar and tray |

Do not copy Apple trademarks, artwork or hardware images. Use the visual language, not the assets.

## Review checklist (run before finishing any UI change)

- [ ] Typing is never blocked, delayed or stolen by the change.
- [ ] Everything reachable and operable with the keyboard; visible focus on every focusable element (a ring for fields and buttons, a highlight for list rows); focus never moves without a person's action; Tab order follows visual order; Esc steps back.
- [ ] Contrast: text 4.5:1 (3:1 for large or bold), icons and focus rings 3:1, in light, dark and high contrast.
- [ ] Not color-only: each state also has text, icon or shape.
- [ ] Hit targets at least 28 px (mouse); gaps at least 8 px.
- [ ] No text under 11 px; no weight under 400; at most 5 sizes on screen.
- [ ] All states designed: hover, pressed, selected, focus, disabled, loading, empty, error.
- [ ] `prefers-reduced-motion`, `prefers-contrast`, `prefers-reduced-transparency` respected.
- [ ] Icon-only controls have `aria-label`; lists use correct roles; selection is exposed (`aria-selected`, `aria-activedescendant`).
- [ ] Copy is short, sentence case, verb-first for actions, plain for errors.
- [ ] Uses existing tokens and radii; no new one-off hex values.
- [ ] Looks right in light and dark, at 100, 125 and 150 percent Windows scaling.
- [ ] Privacy: nothing new stored or sent without a visible setting and a plain explanation.

## Known gaps in the current UI (found 2026-12-16, from reading `ui/style.css`, `index.html`)

Fix these when touching the nearby code; do not assume they are fixed.

1. **Secondary text contrast, light mode.** `--dim` `#6e6e73` on `--bg` is 4.49:1, just under 4.5. Darken to about `#66666b`.
2. **Selected row, dark mode.** White on `--accent` `#0a84ff` is 3.65:1, too low for 12 to 14 px text. Use a deeper selection fill in dark mode (about `#0a6fe0`, about 4.8:1) or keep the accent only for large and bold text.
3. **Light weight input.** `#q` uses weight 300 at 24 px and `li.answer .title` too. HIG advises Regular or heavier. Use 400.
4. **No focus ring.** No `:focus-visible` style on buttons, settings controls or the context menu.
5. **No accessibility media queries.** Nothing for `prefers-reduced-motion`, `prefers-contrast` or `prefers-reduced-transparency`.
6. **Context menu** (`#menu`) has hover only: no keyboard focus state, no pressed state, no `role="menu"`.
7. **Mode buttons** use `title` but have no pressed or focus state, and are invisible until the mouse moves (hidden from touch and keyboard users). Keep reachable by Ctrl+1 to 4, and show on focus.
8. **Settings headings** are ALL CAPS at 12 px; use sentence case at 12 px semibold.
9. **Smallest text** is 11 px (`kbd`, footer). Acceptable, but do not go lower.

## Maintenance

When Apple updates the guidelines, re-fetch with the JSON endpoint described at the top of `references/hig-rules.md` and update the rules. Add new project decisions to this file, not to chat.
