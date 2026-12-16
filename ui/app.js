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
  let height = 64;
  if (!settingsForm.hidden) {
    height = 560;
  } else if (!body.hidden) {
    const rows = [...list.children].reduce((sum, li) => sum + li.offsetHeight, 0) + 17;
    height += previewOpen ? 430 : Math.min(rows, 430);
    if (!footer.hidden) height += footer.offsetHeight;
  } else if (!footer.hidden) {
    height += footer.offsetHeight;
  }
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

async function refresh() {
  const mine = ++sequence;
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
  $('modes').classList.toggle('active', mode !== 'all');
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

const CATEGORIES = [
  ['apps', 'Applications'], ['files', 'Files'], ['folders', 'Folders'], ['content', 'Text inside files'],
  ['settings', 'Windows Settings'], ['actions', 'Actions'], ['clipboard', 'Clipboard'], ['web', 'Web search'],
];

function field(label, input, block) {
  const wrap = el('label', block ? 'block' : '');
  if (block) wrap.append(el('span', '', label), input);
  else wrap.append(input, el('span', '', label));
  return wrap;
}

function input(type, name, value) {
  const node = el(type === 'textarea' ? 'textarea' : 'input');
  if (type !== 'textarea') node.type = type;
  node.name = name;
  if (type === 'checkbox') node.checked = value;
  else node.value = value;
  return node;
}

let pendingUpdate = null;

async function openSettings() {
  const [s, status, version] = await Promise.all([invoke('get_settings'), invoke('status'), invoke('app_version')]);
  const categories = el('div', 'grid');
  categories.append(...CATEGORIES.map(([id, label]) => field(label, input('checkbox', `cat-${id}`, !s.disabled.includes(id)))));

  const expiry = el('select');
  expiry.name = 'clipboard_minutes';
  for (const [minutes, label] of [[30, '30 minutes'], [480, '8 hours'], [10080, '7 days']]) {
    const option = el('option', '', label);
    option.value = minutes;
    option.selected = minutes === s.clipboard_minutes;
    expiry.append(option);
  }

  const button = (label, action, className) => {
    const b = el('button', className, label);
    b.type = 'button';
    b.onclick = action;
    return b;
  };
  const updateLine = el('p', 'hint');
  const updateNotes = el('pre', 'notes');
  const updateButton = button('Check for updates', null);
  const showUpdate = (u) => {
    pendingUpdate = u;
    updateLine.textContent = `Version ${version} · ${u ? `${u.version} is available` : 'up to date'}`;
    updateNotes.textContent = u ? u.notes : '';
    updateButton.textContent = u ? 'Update and restart' : 'Check for updates';
  };
  updateButton.onclick = async () => {
    updateButton.disabled = true;
    try {
      if (pendingUpdate) {
        say('Downloading the update, the app will restart');
        await invoke('install_update');
      } else {
        showUpdate(await invoke('check_update'));
      }
    } catch (e) {
      say(`Update failed: ${e}`);
    }
    updateButton.disabled = false;
  };
  showUpdate(pendingUpdate);
  const clear = (what, message) => async () => { await invoke('clear_data', { what }); say(message); };
  const buttons = el('div', 'buttons');
  buttons.append(
    button('Save', saveSettings, 'primary'),
    button('Clear search history', clear('history', 'Search history cleared')),
    button('Reset quick keys', clear('quickkeys', 'Quick keys removed')),
    button('Clear clipboard history', clear('clipboard', 'Clipboard history cleared')),
    button('Open plugins folder', () => invoke('open_plugins_folder')),
  );

  settingsForm.replaceChildren(
    el('h2', '', 'Results'), categories,
    el('h2', '', 'Files'),
    field(`Folders to index, one per line. Empty means: ${status.default_roots.join(', ')}`, input('textarea', 'roots', s.roots.join('\n')), true),
    field('Folders to leave out, one per line', input('textarea', 'excluded', s.excluded.join('\n')), true),
    field('Include hidden files, app data and tool folders (listed after your own files)', input('checkbox', 'include_hidden', s.include_hidden)),
    el('h2', '', 'Clipboard'),
    field('Save clipboard history', input('checkbox', 'clipboard_enabled', s.clipboard_enabled)),
    field('Keep for', expiry, true),
    field('Never save copies from these programs, one per line', input('textarea', 'clipboard_excluded_apps', s.clipboard_excluded_apps.join('\n')), true),
    el('h2', '', 'General'),
    field('Shortcut (for example Alt+Space)', input('text', 'hotkey', s.hotkey), true),
    field('Start with Windows', input('checkbox', 'autostart', s.autostart)),
    field('Download currency rates', input('checkbox', 'currency_online', s.currency_online)),
    el('h2', '', 'Updates'),
    field('Check for new versions automatically', input('checkbox', 'auto_update', s.auto_update)),
    updateLine, updateNotes, updateButton,
    buttons,
  );
  closePreview();
  body.hidden = true;
  settingsForm.hidden = false;
  say(`${status.files.toLocaleString()} files indexed${status.indexing ? ' so far' : ''} · shortcut ${status.hotkey || 'unavailable'} · Esc to close`);
}

async function saveSettings() {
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
    say(await invoke('save_settings', { settings }));
  } catch (e) {
    say(String(e));
  }
}

function closeSettings() {
  if (settingsForm.hidden) return false;
  settingsForm.hidden = true;
  say('');
  return true;
}

/* ---------- keyboard ---------- */

function escape() {
  if (!menu.hidden) menu.hidden = true;
  else if (quickFor) finishQuickKey(false);
  else if (closeSettings()) refresh();
  else if (previewOpen) closePreview();
  else if (q.value) { q.value = ''; historyAt = -1; refresh(); }
  else if (scope || kindFilter || mode !== 'all') setMode('all');
  else invoke('hide');
}

addEventListener('keydown', (e) => {
  notice = '';
  document.body.classList.remove('mouse');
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

addEventListener('mousemove', (e) => {
  if (e.movementX || e.movementY) document.body.classList.add('mouse');
});
addEventListener('mousedown', (e) => { if (!menu.contains(e.target)) menu.hidden = true; });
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
