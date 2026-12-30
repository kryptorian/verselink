// Small line icons for buttons and labels, in the same style as the page tabs and ship controls
// (24 px grid, drawn with the text colour). Use these instead of emoji. Our own drawings.
const PATHS = {
  ship: '<path d="M12 2.5l2.5 6V13l6 4v2.5l-6-1.5-1 3h-3l-1-3-6 1.5V17l6-4V8.5z"/><path d="M12 8v3.5"/>',
  walk: '<circle cx="13" cy="4" r="2"/><path d="M12.5 8.5L11 14l3.5 3 1 4.5M11 14l-1.5 4L6 21.5M12.5 8.5L8.5 10 7 13.5M12.5 8.5l2.5 3 3.5 1"/>',
  marks: '<path d="M12 21.500S5 14.500 5 9a7 7 0 0 1 14 0c0 5.500-7 12.500-7 12.500z"/><path d="M12 6v6M9 9h6"/>',
  contract: '<path d="M9 4.5H5.5v16h13v-16H15"/><rect x="9" y="2.5" width="6" height="4"/><path d="M8.5 11h7M8.5 14h7M8.5 17h4"/>',
  settings: '<path d="M4 6h8M18 6h2M4 12h2M12 12h8M4 18h9M19 18h1"/><circle cx="15" cy="6" r="2.5"/><circle cx="9" cy="12" r="2.5"/><circle cx="16" cy="18" r="2.5"/>',
  quantum: '<path d="M13 2L5 13h6l-1 9 8-11h-6z"/>',
  warning: '<path d="M12 3.5L2.5 20h19z"/><path d="M12 10v5M12 17.3v.4"/>',
  lock: '<rect x="5" y="11" width="14" height="10" rx="1"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
  move: '<path d="M12 3v18M3 12h18M9.5 5.5L12 3l2.5 2.5M9.5 18.5L12 21l2.5-2.5M5.5 9.5L3 12l2.5 2.5M18.5 9.5L21 12l-2.5 2.5"/>',
};
export const uiIcon = (name) => `<svg class="ui-ico" viewBox="0 0 24 24" aria-hidden="true">${PATHS[name]}</svg>`;

/** Icon + plain text in an element. Does nothing when it already shows the same thing. */
export function setIconText(el, name, text) {
  if (el.dataset.ico === (name ?? "") && el.textContent.trim() === text) return;
  el.dataset.ico = name ?? "";
  el.innerHTML = name ? uiIcon(name) : "";
  el.append(text);
}
/** Fills static markup: <span data-icon="ship"></span>. */
export function fillIcons(root = document) {
  for (const s of root.querySelectorAll("[data-icon]")) s.outerHTML = uiIcon(s.dataset.icon);
}
