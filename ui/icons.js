// Line icons on a 24 x 24 grid. Results use them until Windows supplies a file's own icon.
const ICONS = {
  app: '<rect x="4" y="4" width="7" height="7" rx="2"/><rect x="13" y="4" width="7" height="7" rx="2"/><rect x="4" y="13" width="7" height="7" rx="2"/><rect x="13" y="13" width="7" height="7" rx="2"/>',
  bolt: '<path d="M13 3 5 14h6l-1 7 9-12h-6z"/>',
  calc: '<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8 7h8M8.5 12h.01M12 12h.01M15.5 12h.01M8.5 16h.01M12 16h.01M15.5 16h.01"/>',
  calendar: '<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M4 10h16M8 3v4M16 3v4"/>',
  case: '<path d="m3 18 5-12 5 12M5 14h6"/><circle cx="17.5" cy="15" r="3"/><path d="M20.5 12v6"/>',
  clipboard: '<rect x="5" y="5" width="14" height="16" rx="2"/><rect x="9" y="3" width="6" height="4" rx="1"/><path d="M9 12h6M9 16h4"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3 2"/>',
  contrast: '<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5v17a8.5 8.5 0 0 0 0-17z" fill="currentColor"/>',
  convert: '<path d="M4 8h15m-4-4 4 4-4 4M20 16H5m4-4-4 4 4 4"/>',
  crop: '<path d="M7 3v14h14M3 7h14v14"/>',
  dice: '<rect x="4" y="4" width="16" height="16" rx="3"/><path d="M8.5 8.5h.01M15.5 8.5h.01M12 12h.01M8.5 15.5h.01M15.5 15.5h.01"/>',
  file: '<path d="M6 3h8l4 4v14H6zM14 3v4h4"/>',
  files: '<path d="M9 7h7l3 3v11H9zM5 17V3h9"/>',
  folder: '<path d="M3 6a1 1 0 0 1 1-1h5l2 3h9a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>',
  gear: '<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="6.5"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1"/>',
  globe: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c5 5 5 12 0 17-5-5-5-12 0-17z"/>',
  image: '<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.5"/><path d="m5 18 5-5 3 3 3-3 4 4"/>',
  link: '<path d="M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1"/>',
  lock: '<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
  mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m4 7 8 6 8-6"/>',
  moon: '<path d="M19 15a8 8 0 0 1-10-10 8 8 0 1 0 10 10z"/>',
  mute: '<path d="M4 9h3l5-4v14l-5-4H4zM16 9l5 6M21 9l-5 6"/>',
  note: '<path d="M5 19l1-4L16 5l3 3L9 18zM13 19h7"/>',
  play: '<path d="M5 5l9 7-9 7zM17 5v14M21 5v14"/>',
  power: '<path d="M12 3v9M7 6a8 8 0 1 0 10 0"/>',
  puzzle: '<path d="M4 8h5a2.5 2.5 0 1 1 5 0h4v4a2.5 2.5 0 1 1 0 5v3H4z"/>',
  restart: '<path d="M19 12a7 7 0 1 1-2-5M19 3v5h-5"/>',
  search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.5 15.5 5 5"/>',
  signout: '<path d="M10 4H5v16h5M14 8l4 4-4 4M18 12H9"/>',
  timer: '<circle cx="12" cy="14" r="7"/><path d="M12 14v-4M10 3h4M12 3v4"/>',
  translate: '<path d="M3 6h10M8 4v2M11 6c-1 5-4 8-8 9M5 9c1 3 4 5 7 6M12 21l4.5-10L21 21M14 18h5"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6"/>',
  'volume-down': '<path d="M4 9h3l5-4v14l-5-4H4zM16 9a4 4 0 0 1 0 6"/>',
  'volume-up': '<path d="M4 9h3l5-4v14l-5-4H4zM15.5 9a4 4 0 0 1 0 6M18.5 6a8 8 0 0 1 0 12"/>',
};

function svgIcon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  // Only the fixed markup above is ever inserted.
  svg.innerHTML = Object.hasOwn(ICONS, name) ? ICONS[name] : ICONS.file;
  return svg;
}

document.querySelectorAll('[data-icon]').forEach((node) => node.append(svgIcon(node.dataset.icon)));
