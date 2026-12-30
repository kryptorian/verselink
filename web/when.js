/** How long, short: "40 s", "35 min", "5 h 31 min", "2 wk 2 d", "35 y 22 wk" (nav.rs time_words says the same). */
export function span(s) {
  s = Math.max(0, Math.round(s));
  if (s < 90) return `${s} s`;
  if (s < 5400) return `${Math.round(s / 60)} min`;
  const units = [["y", 365 * 86400], ["wk", 7 * 86400], ["d", 86400], ["h", 3600], ["min", 60]];
  const i = units.findIndex(([, u]) => s >= u), [big, u] = units[i], [small, v] = units[i + 1], rest = Math.floor((s % u) / v);
  return `${Math.floor(s / u)} ${big}${rest ? ` ${rest} ${small}` : ""}`;
}
