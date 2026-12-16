const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const q = $('q'), list = $('list'), body = $('body'), previewPane = $('preview');
const chip = $('chip'), footer = $('footer'), menu = $('menu'), settingsForm = $('settings');

const MODES = ['apps', 'files', 'actions', 'clipboard'];
const PLACEHOLDER = { all: 'Spotlight Search', apps: 'Applications', files: 'Files', actions: 'Actions', clipboard: 'Clipboard' };

let mode = 'all';
let scope = null;       // { path, name } of the folder being searched
let kindFilter = null;  // set by typing /pdf and Enter
let items = [];
let selected = 0;
let navigated = false;  // the user moved with the arrows
let previewOpen = false;
let confirmKey = null;
let quickFor = null;    // action waiting for a quick key
let history = [];
let historyAt = -1;
let clipboardOff = false;
let ctrlHeld = false;
let notice = '';        // stays in the footer until the user does something
let sequence = 0;
let contentTimer = 0;
const icons = new Map();

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

const queryText = () => (kindFilter ? `${kindFilter} ${q.value}` : q.value);

function say(message) {
  footer.textContent = message;
  footer.hidden = !message;
  fit();
}

function hint() {
  const item = items[selected];
  if (!item) return '';
  if (quickFor) return 'Type a quick key, then Enter (empty removes it) · Esc cancels';
  if (confirmKey === item.key) return `Press Enter again to ${item.kind === 'file' ? 'run ' : ''}${item.title}`;
  const parts = {
    answer: ['↵ Copy'],
    app: ['↵ Open'],
    file: ['↵ Open', 'Ctrl+R Show in folder', 'Space Preview'],
    folder: ['↵ Open', 'Tab Search inside', 'Ctrl+R Show in folder'],
    action: ['↵ Run', 'Ctrl+K Quick key'],
    clip: ['↵ Paste', 'Ctrl+C Copy', 'Del Remove'],
    setting: ['↵ Open'],
    web: ['↵ Search'],
  }[item.kind] || [];
  return parts.join('  ·  ');
}

let lastHeight = 0;
function fit() {
  let panel = 0;
  if (!settingsForm.hidden) {
    panel = 486;
  } else if (!body.hidden) {
    // Stops at the tallest the list can be: the clipboard list can hold hundreds of rows.
    let rows = 17;
    for (let i = 0; i < list.children.length && rows < 430; i++) rows += list.children[i].offsetHeight;
    panel = previewOpen ? 430 : Math.min(rows, 430);
    if (!footer.hidden) panel += footer.offsetHeight;
  } else if (!footer.hidden) {
    panel = footer.offsetHeight;
  }
  // The search field, then the panel below it with a gap and its border.
  const height = panel ? 64 + 8 + panel + 3 : 64;
  if (height !== lastHeight) {
    lastHeight = height;
    invoke('resize', { height, zoom: devicePixelRatio });
  }
}

function loadIcon(item, holder) {
  if (!item.path || item.kind === 'clip') return;
  if (!icons.has(item.path)) icons.set(item.path, invoke('icon', { path: item.path }));
  icons.get(item.path).then((src) => {
    if (!src) return;
    const img = new Image();
    img.src = src;
    holder.replaceChildren(img);
  });
}

function row(item, index) {
  const li = el('li', item.kind);
  li.setAttribute('role', 'option');
  const icon = el('span', 'icon');
  icon.append(svgIcon(item.glyph));
  const words = el('div', 'words');
  words.append(el('div', 'title', item.title), el('div', 'sub', item.subtitle));
  li.append(icon, words);
  if (item.quick) li.append(el('kbd', '', item.quick));
  loadIcon(item, icon);

  li.onmousemove = () => { if (selected !== index) select(index); };
  li.onclick = () => { select(index); run('open'); };
  li.oncontextmenu = (e) => { e.preventDefault(); select(index); openMenu(e.clientX, e.clientY); };
  if (item.kind === 'file' || item.kind === 'folder') {
    li.draggable = true;
    li.ondragstart = (e) => {
      e.preventDefault();
      invoke('start_drag', { path: item.path }).catch(say);
    };
  }
  return li;
}

function render() {
  list.replaceChildren(...items.map(row));
  if (mode === 'clipboard' && clipboardOff) {
    const note = el('li', 'note', 'Clipboard history is off. Turn it on to save what you copy on this PC.');
    const button = el('button', '', 'Turn On');
    button.onclick = async () => { await invoke('enable_clipboard'); refresh(); q.focus(); };
    note.append(button);
    list.prepend(note);
  } else if (!items.length && (q.value || mode !== 'all' || scope)) {
    list.append(el('li', 'note', 'No results'));
  }
  body.hidden = !list.children.length;
  if (!items.length) closePreview();
  select(Math.min(selected, Math.max(items.length - 1, 0)));
}

function select(index) {
  const changed = index !== selected;
  selected = index;
  if (changed) { confirmKey = null; quickFor = null; }
  const rows = [...list.querySelectorAll('li:not(.note)')];
  rows.forEach((li, i) => {
    li.classList.toggle('sel', i === selected);
    const item = items[i];
    // Holding Ctrl shows the full path of the selected result.
    const sub = li.querySelector('.sub');
    sub.textContent = ctrlHeld && i === selected && item.path && item.kind !== 'clip' ? item.path : item.subtitle;
  });
  rows[selected]?.scrollIntoView({ block: 'nearest' });
  const text = notice || hint();
  footer.textContent = text;
  footer.hidden = !text || !settingsForm.hidden;
  if (previewOpen) showPreview();
  fit();
}

// One search runs at a time. Keys typed meanwhile are answered by one more search for the latest
// text, so a slow PC never works through a queue of out of date searches.
let searching = null;
let searchAgain = false;
function refresh() {
  sequence++;
  if (searching) { searchAgain = true; return searching; }
  searching = (async () => {
    try {
      do { searchAgain = false; await search(); } while (searchAgain);
    } finally {
      searching = null;
    }
  })();
  return searching;
}

async function search() {
  const mine = sequence;
  clearTimeout(contentTimer);
  const query = queryText();
  const found = await invoke('search', { query, mode, scope: scope?.path ?? null });
  if (mode === 'clipboard') clipboardOff = !(await invoke('get_settings')).clipboard_enabled;
  if (mine !== sequence) return;
  items = found;
  selected = 0;
  navigated = false;
  confirmKey = null;
  quickFor = null;
  render();

  if ((mode === 'all' || mode === 'files') && !scope && q.value.trim().length >= 3) {
    contentTimer = setTimeout(async () => {
      let more = [];
      try {
        more = await invoke('search_content', { query });
      } catch (e) {
        console.warn('content search:', e);
      }
      if (mine !== sequence || !more.length) return;
      const have = new Set(items.map((i) => i.key));
      const current = items[selected]?.key;
      const web = items.findIndex((i) => i.kind === 'web');
      items.splice(web < 0 ? items.length : web, 0, ...more.filter((i) => !have.has(i.key)).slice(0, 8));
      // Keep the user's own choice selected when rows are added above it.
      if (navigated) selected = Math.max(0, items.findIndex((i) => i.key === current));
      render();
    }, 250);
  }
}

function setMode(next) {
  mode = next;
  scope = null;
  kindFilter = null;
  q.value = '';
  q.placeholder = PLACEHOLDER[mode];
  closeSettings();
  updateChip();
  document.querySelectorAll('#modes button').forEach((b) => b.classList.toggle('on', b.dataset.mode === mode));
  refresh();
  q.focus();
}

function updateChip() {
  const text = scope ? scope.name : kindFilter;
  chip.textContent = text || '';
  chip.hidden = !text;
}

async function run(how) {
  const item = items[selected];
  if (!item) return;
  if (how === 'open' && item.confirm && confirmKey !== item.key) {
    confirmKey = item.key;
    say(hint());
    return;
  }
  confirmKey = null;
  try {
    const reply = await invoke('activate', { item, how, query: queryText() });
    if (reply.message) say(reply.message);
  } catch (e) {
    lastHeight = 0;
    say(String(e));
  }
}

async function showPreview() {
  const item = items[selected];
  if (!item || !['file', 'folder', 'app', 'clip'].includes(item.kind)) {
    previewPane.replaceChildren(el('div', 'content', item?.title ?? ''));
    previewPane.hidden = false;
    return;
  }
  let data;
  try {
    data = await invoke('preview', { item });
  } catch (e) {
    data = { kind: 'none', content: '', info: String(e) };
  }
  if (!previewOpen || items[selected]?.key !== item.key) return;
  const content = el('div', 'content');
  const source = () => (item.kind === 'app' || data.content.startsWith('data:') ? data.content : convertFileSrc(data.content));
  if (data.kind === 'text') {
    content.append(el('pre', '', data.content));
  } else if (data.kind === 'image') {
    const img = el('img');
    img.src = source();
    content.append(img);
  } else if (data.kind === 'pdf') {
    const frame = el('iframe');
    frame.src = convertFileSrc(data.content);
    content.append(frame);
  } else if (data.kind === 'media') {
    const media = el(/\.(mp4|webm|mov)$/i.test(data.content) ? 'video' : 'audio');
    media.controls = true;
    media.src = convertFileSrc(data.content);
    content.append(media);
  } else {
    content.textContent = 'No preview';
  }
  const location = item.kind === 'clip' ? item.subtitle : `${item.title}\n${data.info}`;
  previewPane.replaceChildren(content, el('div', 'info', location));
  previewPane.hidden = false;
}

function togglePreview() {
  if (previewOpen) return closePreview();
  previewOpen = true;
  showPreview();
  fit();
}

function closePreview() {
  previewOpen = false;
  previewPane.hidden = true;
  previewPane.replaceChildren();
  fit();
}

function openMenu(x, y) {
  const item = items[selected];
  if (!item) return;
  const entries = [['Open', () => run('open')]];
  if (item.kind === 'file' || item.kind === 'folder') {
    entries.push(
      ['Show in Explorer', () => run('reveal')],
      ['Quick Look', togglePreview],
      ['Copy path', () => navigator.clipboard.writeText(item.path)],
    );
  }
  if (item.kind === 'clip') {
    entries[0] = ['Paste', () => run('open')];
    entries.push(['Copy', () => run('copy')], ['Delete', removeClip]);
  }
  if (item.kind === 'action') entries.push(['Set quick key…', askQuickKey]);
  menu.replaceChildren(...entries.map(([label, action]) => {
    const option = el('div', '', label);
    option.setAttribute('role', 'menuitem');
    option.tabIndex = -1;
    option.onclick = () => { menu.hidden = true; action(); q.focus(); };
    return option;
  }));
  menu.setAttribute('role', 'menu');
  menu.hidden = false;
  menu.style.left = `${Math.min(x, innerWidth - menu.offsetWidth - 4)}px`;
  menu.style.top = `${Math.max(0, Math.min(y, innerHeight - menu.offsetHeight - 4))}px`;
}

async function removeClip() {
  const item = items[selected];
  if (item?.kind !== 'clip') return;
  await invoke('delete_clip', { id: item.data });
  const keep = selected;
  await refresh();
  select(Math.min(keep, Math.max(items.length - 1, 0)));
  navigated = true;
}

function askQuickKey() {
  const item = items[selected];
  if (item?.kind !== 'action') return;
  quickFor = { id: item.data, previous: q.value };
  q.value = item.quick || '';
  q.select();
  say(hint());
}

async function finishQuickKey(save) {
  const { id, previous } = quickFor;
  if (save) {
    try {
      await invoke('set_quick_key', { action: id, keys: q.value });
    } catch (e) {
      say(String(e));
      return;
    }
  }
  quickFor = null;
  q.value = previous;
  refresh();
}

async function recall() {
  if (historyAt < 0) history = await invoke('history');
  if (historyAt + 1 >= history.length) return;
  q.value = history[++historyAt];
  refresh();
}

/* ---------- settings ---------- */

// [id, label, icon, tile colour]
const CATEGORIES = [
  ['apps', 'Applications', 'app', 'blue'], ['files', 'Files', 'file', 'indigo'], ['folders', 'Folders', 'folder', 'teal'],
  ['content', 'Text inside files', 'note', 'purple'], ['settings', 'Windows Settings', 'gear', 'gray'],
  ['actions', 'Actions', 'bolt', 'orange'], ['clipboard', 'Clipboard', 'clipboard', 'pink'], ['web', 'Web search', 'globe', 'green'],
];

function input(type, name, value) {
  const node = el(type === 'textarea' ? 'textarea' : 'input');
  if (type !== 'textarea') node.type = type;
  node.name = name;
  if (type === 'checkbox') { node.checked = value; node.setAttribute('role', 'switch'); }
  else node.value = value;
  return node;
}

function tile(icon, colour) {
  const node = el('span', `tile ${colour}`);
  node.append(svgIcon(icon));
  return node;
}

/* One line of a grouped card: optional icon, label with an optional explanation, and the control. */
function setting(label, control, { detail, icon, block } = {}) {
  const wrap = el(control.matches('button') ? 'div' : 'label', block ? 'row block' : 'row');
  const words = el('span', 'words');
  words.append(el('span', '', label));
  if (detail) words.append(el('span', 'detail', detail));
  if (icon) wrap.append(tile(...icon));
  wrap.append(words, control);
  return wrap;
}

function group(title, ...rows) {
  const node = el('section', 'group');
  if (title) node.append(el('h3', '', title));
  const card = el('div', 'card');
  card.append(...rows);
  node.append(card);
  return node;
}

function button(label, action) {
  const b = el('button', 'push', label);
  b.type = 'button';
  b.onclick = action;
  return b;
}

/* Clearing cannot be undone, so the first click only asks. */
function clearButton(what, done) {
  const b = button('Clear…', async () => {
    if (b.textContent !== 'Confirm') { b.textContent = 'Confirm'; return; }
    await invoke('clear_data', { what });
    b.textContent = 'Clear…';
    say(done);
  });
  b.onblur = () => { b.textContent = 'Clear…'; };
  return b;
}

let pendingUpdate = null;
let section = 'general';  // the last section opened
let unsaved = false;      // a text field was typed in and not yet saved
let download;             // undefined: none running; null: size unknown; otherwise percent done
let showDownload = () => {};
listen('update-progress', (e) => { download = e.payload; showDownload(); });

async function openSettings() {
  if (!settingsForm.hidden) return;
  const [s, status, version] = await Promise.all([invoke('get_settings'), invoke('status'), invoke('app_version')]);

  const expiry = el('select');
  expiry.name = 'clipboard_minutes';
  for (const [minutes, label] of [[30, '30 minutes'], [480, '8 hours'], [10080, '7 days']]) {
    const option = el('option', '', label);
    option.value = minutes;
    option.selected = minutes === s.clipboard_minutes;
    expiry.append(option);
  }

  const updateLine = el('span', 'words');
  const updateNotes = el('div', 'row block notes');
  const updateBar = el('progress');
  updateBar.max = 100;
  updateBar.setAttribute('aria-label', 'Download progress');
  const updateButton = button('Check now', null);
  const showUpdate = (u) => {
    pendingUpdate = u;
    updateLine.replaceChildren(el('span', '', `Version ${version} (beta)`), el('span', 'detail', u ? `${u.version} is available` : 'Up to date'));
    // The release notes, so people can read what changes before they update.
    const lines = (u?.notes || '').split('\n').map((line) => line.trim()).filter(Boolean);
    const list = el('ul');
    list.append(...lines.map((line) => el('li', '', line.replace(/^[-*]\s+/, ''))));
    updateNotes.hidden = !lines.length;
    updateNotes.replaceChildren(...(lines.length ? [el('span', '', `What’s new in ${u.version}`), list] : []));
    updateButton.textContent = u ? 'Update and restart' : 'Check now';
  };
  // Also used when Settings is opened again while a download is still running.
  showDownload = () => {
    const running = download !== undefined;
    updateBar.hidden = !running;
    updateButton.disabled = running;
    if (!running) return;
    if (download === null) updateBar.removeAttribute('value');
    else updateBar.value = download;
    const text = download === 100 ? 'Installing, the app will restart' : `Downloading… ${download === null ? '' : `${download}%`}`;
    updateLine.lastChild.textContent = text;
  };
  updateButton.onclick = async () => {
    updateButton.disabled = true;
    try {
      if (pendingUpdate) {
        download = null;
        showDownload();
        await invoke('install_update');
      } else {
        showUpdate(await invoke('check_update'));
      }
    } catch (e) {
      say(`Update failed: ${e}`);
      download = undefined;
      showUpdate(pendingUpdate);
      showDownload();
      return;
    }
    if (download === undefined) updateButton.disabled = false;
  };
  showUpdate(pendingUpdate);
  showDownload();
  const versionRow = el('div', 'row');
  versionRow.append(updateLine, updateButton);

  // [id, label, icon, tile colour, groups]
  const sections = [
    ['general', 'General', 'gear', 'gray', [
      group('',
        setting('Shortcut', input('text', 'hotkey', s.hotkey), { detail: 'For example Alt+Space' }),
        setting('Start with Windows', input('checkbox', 'autostart', s.autostart)),
        setting('Download currency rates', input('checkbox', 'currency_online', s.currency_online), { detail: 'Goes online for conversions' })),
      group('Plugins', setting('Plugins folder', button('Open', () => invoke('open_plugins_folder')))),
    ]],
    ['results', 'Results', 'search', 'blue', [
      group('Show in results', ...CATEGORIES.map(([id, label, icon, colour]) =>
        setting(label, input('checkbox', `cat-${id}`, !s.disabled.includes(id)), { icon: [icon, colour] }))),
    ]],
    ['files', 'Files', 'folder', 'teal', [
      group('Locations',
        setting('Folders to index', input('textarea', 'roots', s.roots.join('\n')), { block: true, detail: `One per line. Empty means ${status.default_roots.join(', ')}` }),
        setting('Folders to leave out', input('textarea', 'excluded', s.excluded.join('\n')), { block: true, detail: 'One per line' })),
      group('', setting('Include hidden files', input('checkbox', 'include_hidden', s.include_hidden), { detail: 'Also app data and tool folders, listed after your own files' })),
    ]],
    ['clipboard', 'Clipboard', 'clipboard', 'orange', [
      group('',
        setting('Save clipboard history', input('checkbox', 'clipboard_enabled', s.clipboard_enabled), { detail: 'Stored on this PC' }),
        setting('Keep for', expiry),
        setting('Never save copies from', input('textarea', 'clipboard_excluded_apps', s.clipboard_excluded_apps.join('\n')), { block: true, detail: 'One program per line' })),
    ]],
    ['privacy', 'Privacy', 'lock', 'indigo', [
      group('Stored on this PC',
        setting('Search history', clearButton('history', 'Search history cleared')),
        setting('Quick keys', clearButton('quickkeys', 'Quick keys removed')),
        setting('Clipboard history', clearButton('clipboard', 'Clipboard history cleared'))),
    ]],
    ['updates', 'Updates', 'restart', 'green', [
      group('',
        versionRow,
        updateBar,
        updateNotes,
        setting('Check automatically', input('checkbox', 'auto_update', s.auto_update))),
    ]],
  ];

  const sidebar = el('nav', 'sidebar');
  sidebar.setAttribute('role', 'tablist');
  sidebar.setAttribute('aria-orientation', 'vertical');
  const panes = el('div', 'panes');
  const tabs = sections.map(([id, label, icon, colour, groups]) => {
    const tab = el('button', 'tab');
    tab.type = 'button';
    tab.id = `tab-${id}`;
    tab.setAttribute('role', 'tab');
    tab.append(tile(icon, colour), el('span', '', label));
    const pane = el('div', 'pane');
    pane.setAttribute('role', 'tabpanel');
    pane.setAttribute('aria-labelledby', tab.id);
    pane.append(el('h2', '', label), ...groups);
    sidebar.append(tab);
    panes.append(pane);
    tab.onclick = () => {
      section = id;
      tabs.forEach(([other, t, p]) => {
        t.setAttribute('aria-selected', other === id);
        t.tabIndex = other === id ? 0 : -1;
        p.hidden = other !== id;
      });
      panes.scrollTop = 0;
    };
    return [id, tab, pane];
  });
  sidebar.onkeydown = (e) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const at = tabs.findIndex(([id]) => id === section);
    const [, next] = tabs[(at + (e.key === 'ArrowDown' ? 1 : tabs.length - 1)) % tabs.length];
    next.click();
    next.focus();
  };

  settingsForm.replaceChildren(sidebar, panes);
  tabs.find(([id]) => id === section)[1].click();
  // A search still running must not bring the result list back over Settings.
  sequence++;
  clearTimeout(contentTimer);
  closePreview();
  body.hidden = true;
  settingsForm.hidden = false;
  say(`${status.files.toLocaleString()} files indexed${status.indexing ? ' so far' : ''} · shortcut ${status.hotkey || 'unavailable'} · Esc to close`);
}

async function saveSettings() {
  unsaved = false;
  const f = settingsForm.elements;
  const lines = (name) => f[name].value.split('\n').map((l) => l.trim()).filter(Boolean);
  const settings = {
    hotkey: f.hotkey.value.trim() || 'Alt+Space',
    disabled: CATEGORIES.map(([id]) => id).filter((id) => !f[`cat-${id}`].checked),
    roots: lines('roots'),
    excluded: lines('excluded'),
    include_hidden: f.include_hidden.checked,
    clipboard_enabled: f.clipboard_enabled.checked,
    clipboard_minutes: Number(f.clipboard_minutes.value),
    clipboard_excluded_apps: lines('clipboard_excluded_apps'),
    autostart: f.autostart.checked,
    currency_online: f.currency_online.checked,
    auto_update: f.auto_update.checked,
  };
  try {
    const note = await invoke('save_settings', { settings });
    if (!settingsForm.hidden) say(note);
  } catch (e) {
    say(String(e));
  }
}

// Changes apply at once. A text field reports a change when it is left, so closing saves what is pending.
settingsForm.addEventListener('input', () => { unsaved = true; });
settingsForm.addEventListener('change', saveSettings);
settingsForm.addEventListener('submit', (e) => e.preventDefault());

function closeSettings() {
  if (settingsForm.hidden) return false;
  if (unsaved) saveSettings();
  settingsForm.hidden = true;
  say('');
  return true;
}

/* ---------- keyboard ---------- */

function escape() {
  if (!menu.hidden) menu.hidden = true;
  else if (quickFor) finishQuickKey(false);
  else if (closeSettings()) { refresh(); q.focus(); }
  else if (previewOpen) closePreview();
  else if (q.value) { q.value = ''; historyAt = -1; refresh(); }
  else if (scope || kindFilter || mode !== 'all') setMode('all');
  else invoke('hide');
}

addEventListener('keydown', (e) => {
  notice = '';
  if (e.isComposing) return;
  if (e.key === 'Escape') { e.preventDefault(); return escape(); }
  if (e.ctrlKey && e.key === ',') { e.preventDefault(); return openSettings(); }
  if (!settingsForm.hidden) return;

  if (e.key === 'Control') {
    ctrlHeld = true;
    return select(selected);
  }
  if (quickFor) {
    if (e.key === 'Enter') { e.preventDefault(); finishQuickKey(true); }
    return;
  }

  const item = items[selected];
  const atEnd = q.selectionStart === q.value.length && q.selectionEnd === q.value.length;

  if (e.ctrlKey && e.key >= '1' && e.key <= '4') {
    e.preventDefault();
    const next = MODES[Number(e.key) - 1];
    return setMode(mode === next ? 'all' : next);
  }
  if (e.ctrlKey) {
    const key = e.key.toLowerCase();
    if (key === 'r' || key === 'enter') { e.preventDefault(); return run('reveal'); }
    if (key === 'k') { e.preventDefault(); return askQuickKey(); }
    if (key === 'b') {
      e.preventDefault();
      const web = items.findIndex((i) => i.kind === 'web');
      if (web >= 0) { select(web); run('open'); }
      return;
    }
    // Copy the result when no text is selected in the field.
    if (key === 'c' && q.selectionStart === q.selectionEnd && item) {
      e.preventDefault();
      if (item.kind === 'clip') return run('copy');
      return navigator.clipboard.writeText(item.kind === 'answer' ? item.data : item.path || item.title);
    }
    return;
  }

  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    const up = e.key === 'ArrowUp';
    // Up at the top brings back earlier searches.
    if (up && selected === 0 && (!q.value || historyAt >= 0)) return recall();
    historyAt = -1;
    navigated = true;
    if (items.length) select(Math.max(0, Math.min(items.length - 1, selected + (up ? -1 : 1))));
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const slash = q.value.trim().match(/^\/(\w+)$/);
    if (slash) {
      kindFilter = `kind:${slash[1]}`;
      q.value = '';
      updateChip();
      return refresh();
    }
    run('open');
  } else if (e.key === 'Tab') {
    e.preventDefault();
    if (item?.kind === 'folder') {
      scope = { path: item.path, name: item.title };
      mode = 'all';
      q.value = '';
      updateChip();
      refresh();
    }
  } else if (e.key === ' ' && (navigated || previewOpen) && item) {
    e.preventDefault();
    togglePreview();
  } else if (e.key === 'Delete' && item?.kind === 'clip' && atEnd) {
    e.preventDefault();
    removeClip();
  } else if (e.key === 'Backspace' && !q.value && (scope || kindFilter || mode !== 'all')) {
    e.preventDefault();
    setMode('all');
  }
});

addEventListener('keyup', (e) => {
  if (e.key === 'Control' && ctrlHeld) { ctrlHeld = false; select(selected); }
});

q.addEventListener('input', () => {
  if (quickFor) return;
  notice = '';
  historyAt = -1;
  closeSettings();
  refresh();
});

addEventListener('mousedown', (e) => {
  if (!menu.contains(e.target)) menu.hidden = true;
  // The clear gaps around the circles look like outside the window, so a click there closes it.
  if ([document.documentElement, document.body, $('bar'), $('modes')].includes(e.target)) invoke('hide');
});
addEventListener('contextmenu', (e) => e.preventDefault());
document.querySelectorAll('#modes button').forEach((b) => {
  b.onclick = () => setMode(mode === b.dataset.mode ? 'all' : b.dataset.mode);
});

function resetView() {
  ctrlHeld = false;
  historyAt = -1;
  menu.hidden = true;
  closePreview();
  lastHeight = 0;
  setMode('all');
}
// Reset while the window is hidden, so the next Alt+Space never flashes the old results or a tall window.
// The delay ignores focus moving into the preview iframe.
// The page is also veiled (hidden from view) until the next 'shown', because after a few minutes hidden
// Windows throttles the page, and the old results would otherwise paint for a moment on reopening.
const veil = (on) => { document.documentElement.style.visibility = on ? 'hidden' : ''; };
addEventListener('blur', () => setTimeout(() => { if (!document.hasFocus()) { veil(true); resetView(); } }, 50));
document.addEventListener('visibilitychange', () => { if (document.hidden) { veil(true); resetView(); } });
// A hidden element cannot take focus, so the field is focused again once the page is visible.
const unveil = () => { veil(false); if (settingsForm.hidden) q.focus(); };
listen('shown', () => {
  resetView();
  requestAnimationFrame(unveil);
  setTimeout(unveil, 120);
});
// Stop Windows from opening its Alt+Space window menu on top of the bar.
addEventListener('keydown', (e) => { if (e.altKey && e.code === 'Space') e.preventDefault(); }, true);
listen('notice', (e) => { notice = e.payload; say(notice); });
listen('open-settings', openSettings);
listen('update-available', (e) => { pendingUpdate = e.payload; say(`Version ${e.payload.version} is available. Open Settings to update.`); });

setMode('all');

// Keyboard use of the context menu: arrows move, Enter runs, Esc closes and returns to the field.
menu.addEventListener('keydown', (e) => {
  const items = [...menu.children], at = items.indexOf(document.activeElement);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    items[(at + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length].focus();
  } else if (e.key === 'Enter') {
    document.activeElement.click();
  } else if (e.key === 'Escape') {
    menu.hidden = true; q.focus();
  } else return;
  e.preventDefault(); e.stopPropagation();
});
