# Apple HIG: condensed rules for rl_search

Paraphrased notes from https://developer.apple.com/design/human-interface-guidelines, read 2026-12-16 (change logs show updates up to October 2026). This is a working summary, not a copy; follow the links for the full text and images. Each section lists the page and the rules that matter for a Windows launcher.

**Re-fetching.** The site is JavaScript-rendered, so a normal page fetch returns only a title. Apple serves the same content as JSON:
- Page list: `https://developer.apple.com/tutorials/data/index/design--human-interface-guidelines`
- One page: `https://developer.apple.com/tutorials/data/design/human-interface-guidelines/<slug>.json` (for example `color.json`, `typography.json`). The text is in `primaryContentSections[].content[]` (blocks of type `heading`, `paragraph`, `unorderedList`, `table`, `aside`).

Contents: Principles · Foundations (color, dark mode, typography, layout, materials, motion, accessibility, icons, writing, privacy, inclusion) · Patterns (searching, feedback, loading, modality, settings, undo) · Components (search fields, lists, buttons, toggles, segmented controls, menus, context menus, popovers, panels, windows, sidebars, text fields, progress, alerts) · Inputs (keyboards, pointing devices, focus and selection, drag and drop) · macOS · Pages not read in detail.

---

## Design principles
`/design-principles` (reintroduced June 2026). Eight lenses for weighing trade-offs, not rules: **Purpose** (make something meaningful, stay focused), **Agency** (let people do it their way, stay out of the way, make recovery easy), **Responsibility** (be transparent, protect privacy, collect only what is needed), **Familiarity** (use known patterns, stay consistent, give clear feedback), **Flexibility** (support many inputs, abilities, contexts), **Simplicity** (include only what is necessary, be concise, show hierarchy; simplicity is not minimalism), **Craft** (every detail, iterate, test in the real world), **Delight** (make it human, but do not mistake delight for decoration).

## Color
`/color`
- Do not use one color for different meanings. If the accent marks "interactive", do not use it on static text.
- Colors must work in light, dark and increased-contrast contexts. Test in bright and dim surroundings and on different displays.
- Do not rely on color alone for status, interactivity or essential information. Add text, glyph shape or icons. Think about color-blind pairings (red/green, blue/orange) and cultural meaning.
- Use semantic colors by purpose (label, secondary label, separator, link, background levels), not by appearance. Do not repurpose them (a separator color is not a text color; a secondary label is not a background).
- Background hierarchy: primary for the overall view, secondary for groups inside it, tertiary for groups inside those.
- Label hierarchy: primary, secondary, tertiary, quaternary. Quaternary is for the least important content; avoid it on thin materials (too little contrast).
- Liquid Glass color: it takes color from what is behind it. Apply color sparingly, only for emphasis such as the primary action, and put the color on the background rather than the label. Avoid label colors that clash with a colorful background.
- Prefer built-in color pickers if you let people choose colors. Use the sRGB profile for images, P3 for wide color when useful.

## Dark Mode
`/dark-mode`
- Do not offer an app-specific appearance setting; follow the system.
- Look good in both appearances; test legibility in both. Dark-only is acceptable only in rare cases (media apps).
- Use colors that adapt. Keep sufficient contrast in every appearance. Soften pure white backgrounds.
- Use SF Symbols or monochrome template icons that adapt. Full-color images must look good on both. Provide separate icons if needed.
- Use system label colors for text. On macOS, include some transparency in custom component backgrounds when it fits.

## Typography
`/typography`
- Default macOS body size 13 pt, minimum 10 pt (iOS 17 and 11). Do not go below the minimum. Weight affects legibility: avoid Ultralight, Thin and Light; prefer Regular, Medium, Semibold, Bold.
- Hierarchy with weight, size and color. Keep the hierarchy when text size changes. Use few typefaces.
- System fonts: SF (sans) and New York (serif), variable with optical sizes. SF Pro on macOS. macOS has no Dynamic Type.
- macOS text styles (size / line height): Large Title 26/32, Title 1 22/26, Title 2 17/22, Title 3 15/20, Headline 13/16 (bold), Body 13/16, Callout 12/15, Subheadline 11/14, Footnote 10/13, Caption 1 10/13, Caption 2 10/13 (medium). Emphasized weights: Semibold for Body to Footnote, Bold for Large Title and Title 1/2.
- Match symbol weight to adjacent text. Tune leading for wide columns and long passages. Custom fonts must keep legibility and support accessibility settings.
- Accessibility goal: allow text enlargement by at least 200 percent.

## Layout
`/layout`
- Order by importance, align to scan, group related items, indent for hierarchy, use progressive disclosure, differentiate controls from content.
- Adapt gracefully to size and text-size changes; do not rely on device type.
- macOS: avoid putting controls or critical information at the bottom of a window (people move windows and hide that edge). Avoid content behind the camera housing.
- Use consistent spacing in grids; extra vertical space for titled rows; make partially cut-off items look symmetrical.

## Materials
`/materials`
- Liquid Glass (macOS 26 and later) is for the functional layer (toolbars, tab bars, sidebars) floating above content. Do not use it in the content layer; use standard materials there. Use sparingly on custom controls.
- Regular variant (blur plus luminosity adjustment) for text-heavy surfaces such as alerts, sidebars, popovers. Clear variant only over rich media; add a dimming layer (about 35 percent dark) over bright content.
- Standard materials: thicker means more opaque and better contrast for fine text; thinner shows more of the background for context. Choose by meaning, not by the color it appears to give. Use vibrant colors on top of materials.
- iOS has four thickness levels (ultra-thin, thin, regular, thick). macOS has purpose-named materials, behind-window and within-window blending.
- Reduce Transparency and Increase Contrast change how materials look: design for that.

## Motion
`/motion`
- Add motion purposefully; do not add it for its own sake. Make motion optional: never the only carrier of information; pair with other feedback.
- Realistic feedback motion that follows gestures (slide in from top, dismiss to top).
- Brief and precise feedback; avoid motion on frequent interactions; let people cancel or skip; do not make people wait for an animation to finish.
- Motion may respond to input type (stronger for touch, subtler for trackpad).

## Accessibility
`/accessibility`
- Vision: allow 200 percent text; contrast per WCAG AA (4.5:1 up to 17 pt, 3:1 for 18 pt or bold); prefer system colors; do not rely on color alone; label for VoiceOver.
- Hearing: no audio-only information; pair sound with visual and haptic cues.
- Mobility: control size macOS default 28 x 28 pt, minimum 20 x 20 pt (iOS 44 / 28). About 12 pt of space around bezeled controls and about 24 pt around unbezeled ones. Simple gestures only, always with an alternative. Support Voice Control, Full Keyboard Access, Switch Control.
- Speech: full keyboard use; do not override system shortcuts.
- Cognitive: simple, familiar interactions over custom gestures; avoid things that dismiss on a timer (dismiss with an explicit action instead); no autoplay without controls; be careful with fast or blinking animation; when Reduce Motion is on, cut automatic and repeating animation, tighten springs, track gestures directly, avoid animating depth, replace x/y/z transitions with fades.

## Icons and SF Symbols
`/icons`, `/sf-symbols`
- Simple, recognizable, consistent in style across the app. Match weight with adjacent text. Add padding for optical alignment. Provide a selected variant only if needed. Vector format (SVG/PDF). Alternative text for every custom icon. Avoid text in icons. Inclusive imagery. Do not replicate Apple hardware.
- Symbol rendering modes: monochrome, hierarchical, palette, multicolor. Animate symbols judiciously and only for a clear purpose. Custom symbols: no baked-in enclosures or badges; give them labels.

## Writing
`/writing`
- Decide the voice; match tone to context (calm for errors). Be clear and short. Write for everyone.
- Action-oriented labels (verbs). Consistent capitalization rules, applied everywhere. Consistent terms across multi-step flows. Use possessive pronouns sparingly ("Your" only when it helps).
- Blank screens give a clear next step. Error messages: say what went wrong and what to do, without blame. Settings labels short and plain. Hints in text fields.

## Privacy, inclusion
`/privacy`, `/inclusion`
- Ask only for the data needed; explain why when asking; allow use without sharing where possible; be transparent about what is collected and where it goes. Inclusive language and imagery; avoid assumptions about ability, age, culture.

## Searching
`/searching`
- Give search a primary position if it matters. One place to search all content. Show the current scope clearly. Offer suggestions. Think about privacy before showing search history.
- System-wide search (Spotlight) is where app content should also be findable.

## Feedback, loading, modality, undo
`/feedback`, `/loading`, `/modality`, `/undo-and-redo`
- Feedback: accessible, integrated into the interface, alerts only for critical and actionable information. Warn before unexpected irreversible data loss. Confirm significant completions. Say why a command cannot run.
- Loading: show something at once; let people do other things while loading; show progress and expected time when long; do not block.
- Modality: only with a clear benefit; keep modal tasks simple and short; do not build an app inside the modal; always an obvious way to dismiss; confirm before closing if work would be lost; make the task identifiable; dismiss one modal before showing another.
- Undo and redo: results must be predictable and visible; allow multiple undos; consider reverting many changes at once; show undo and redo buttons only when needed. (Prefer undo to a confirmation alert for common actions; the Alerts page says to avoid alerts for undoable actions.)

## Settings
`/settings`
- Good defaults for most people; few settings; make them where people expect (macOS: app menu, Command+,). Do not ask for setup info that can be inferred. Respect and do not duplicate system settings. Put task-specific options near the task, not in settings.
- macOS settings window: a toolbar of panes that stays visible, title shows the current pane, restores the last pane, minimize/zoom dimmed.

## Search fields
`/search-fields`
- Placeholder text that says what can be searched. Start searching as the person types. Suggest terms. Simplify results. Allow filtering.
- Scope bar for clear categories; default to the broad scope. Tokens for common filters, paired with suggestions.
- macOS: trailing side of the toolbar for typical uses, top of a sidebar to filter it, immediate focus when a search area opens.

## Lists and tables
`/lists-and-tables`
- Prefer text in rows. Keep row text succinct; keep important text readable when truncated. Show clear selection feedback. Choose a style that fits the data.
- macOS: sortable and resizable columns, alternating row color for multi-column tables, outline views for hierarchy. Descriptive column headings.

## Buttons
`/buttons`
- Make buttons easy to use; always have a press state. Most likely action gets the prominent style; use style, not size, to mark the preferred choice. Do not use a similar color for label and background layer. Clear purpose; familiar icon for familiar action; text when it is clearer.
- Roles: normal, primary, cancel, destructive. The primary role must not be given to a destructive action, even if it is the most likely.
- macOS: ellipsis when a button opens more UI; square buttons prefer symbols; one help button, opening context-related help.

## Toggles, segmented controls
`/toggles`, `/segmented-controls`
- Toggle: two opposing values; clear label; obvious state difference. macOS: switches for emphasized settings, checkboxes for hierarchies of settings, radio buttons for more than two exclusive options; keep them in the window body, not the frame.
- Segmented control: closely related choices that act on one object or view; few segments; consistent size; text or images but not mixed; nouns for labels. On macOS use a tab view, not segments, for main-area view switching.

## Menus and context menus
`/menus`, `/context-menus`
- Labels: short, title-style capitalization, no articles, ellipsis when more input is needed, show unavailable items dimmed (menus) or hide them (context menus).
- Icons: familiar, sparing, uniform. Organization: important first, group related, keep short. Submenus sparingly, one level. Show shortcuts in menu-bar menus, not in context menus. Context menu items should also exist in the main interface.

## Popovers, panels, windows, sidebars
`/popovers`, `/panels`, `/windows`, `/sidebars`
- Popover: small amount of content, one at a time, never over another popover, avoid big sizes, do not use for warnings, save work when it auto-closes.
- Panel: quick access to controls for current content; simple controls; short title; HUD panels small and with little color.
- Window: adapt to sizes, use system appearances, avoid custom window chrome, no critical info in a bottom bar. Main, key and inactive states look different.
- Sidebar: two levels at most, familiar symbols, can be hidden, extend rich content beneath, no critical info at the bottom.

## Text fields, progress, alerts
`/text-fields`, `/progress-indicators`, `/alerts`
- Text field: for small amounts of text; a hint that says its purpose; size matches the expected text; space multiple fields evenly; tab order flows as expected; validate when it makes sense; use an expansion tooltip for clipped text; secure fields for private data.
- Progress: determinate when possible and accurate; keep it moving; switch indeterminate to determinate when you can; do not switch from circular to bar style; optional short description; same place each time; let people halt it, and say when halting has a cost.
- Alerts: sparingly; never just to inform; not for common undoable actions, even destructive ones; not at app start. Direct, neutral, approachable copy. Title describes the situation; detail text only if it adds value; do not explain the buttons. Short logical button titles; avoid "OK" unless purely informational. Destructive style for a destructive action people did not deliberately choose, and always include Cancel. Offer another way to dismiss when sensible.

## Keyboards
`/keyboards`
- Support full keyboard access. Keep standard shortcuts (copy, paste, undo, select all, close, settings) doing what people expect. Custom shortcuts only for frequent commands; use modifiers the expected way; list modifiers in the system order (Apple: Control, Option, Shift, Command; Windows equivalent order: Ctrl, Alt, Shift); avoid piling a modifier onto an existing shortcut for an unrelated command.

## Pointing devices, focus and selection, drag and drop
`/pointing-devices`, `/focus-and-selection`, `/drag-and-drop`
- Pointing: be consistent across mouse, trackpad and keyboard; do not redefine system gestures; let the pointer reveal controls that auto-hide; honor modifier keys consistently; pad interactive elements for comfortable hit regions; prefer system pointer appearances for buttons and text areas.
- Focus: use the platform's focus effects; never move focus without a person's action; use a focus ring for text and search fields and a highlight in lists and collections.
- Drag and drop: support it widely, with an alternative way to do the same thing; show the drag image after about 3 pt of movement; show whether a destination accepts the item and give feedback when a drop fails; prefer letting people undo a drop; offer several fidelity versions of dragged content; give feedback while a drop transfers.

## macOS
`/designing-for-macos`
- Use the large display: more content, fewer nested levels, less modality, comfortable density.
- Let people resize, hide and move windows; support full screen.
- Menu bar gives access to all commands. Keyboard shortcuts for frequent actions. Support high-precision pointing. Allow personalization (toolbars, windows, colors, fonts).
- New in October 2026: guidance for touch on Macs with a touch display: larger tap targets and controls that expand on touch, while keeping default sizes optimized for keyboard and pointer.

## Pages fetched but not summarized here
All 173 pages were downloaded; only the above matter for a launcher. Others (widgets, live activities, watchOS, visionOS, tvOS, CarPlay, Apple Pay, HealthKit and similar) are platform features with no Windows counterpart. Re-fetch any slug with the JSON endpoint above if a task needs it (for example `/onboarding` or `/offering-help` for first-run flows, `/charting-data` for charts, `/right-to-left` for Arabic and Hebrew, `/generative-ai` if an AI feature is added later).
