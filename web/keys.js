// Picking a keyboard shortcut: which key was pressed, in the words the app's key watcher knows.
export const keyName = (e) => {
  const c = e.code;
  if (/^Key[A-Z]$/.test(c)) return c.slice(3);
  if (/^Digit\d$/.test(c)) return c.slice(5);
  if (/^F\d{1,2}$/.test(c)) return c;
  if (/^Numpad(\d|Add|Subtract|Multiply|Divide|Decimal)$/.test(c)) return c;
  return { Home: "Home", End: "End", Insert: "Insert", PageUp: "PageUp", PageDown: "PageDown" }[c] ?? null;
};
/** "Ctrl+Shift+M" for a key press; null while only Ctrl, Alt or Shift are held. */
export function combo(e) {
  const k = keyName(e);
  return k && [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", k].filter(Boolean).join("+");
}
export const SIGNS = { Add: "+", Subtract: "-", Multiply: "*", Divide: "/", Decimal: "." };
/** "Numpad5" as people say it. */
export const pretty = (k) => k.replace(/Numpad(\w+)/, (_, n) => `numpad ${SIGNS[n] ?? n}`);
/** The same on a small key cap. */
export const cap = (k) => k.replace(/Numpad(\w+)/, (_, n) => SIGNS[n] ?? n);
