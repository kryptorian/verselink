// What each overlay is called and the colour that marks it, on the Overlays page and while the windows are moved.
export const TAGS = {
  stats: ["Session stats", "#3fe0ff"],
  perf: ["Performance", "#5ff0a0"],
  ship: ["Ship", "#6f9bff"],
  body: ["Body scan", "#66e0c8"],
  trip: ["Quantum trip", "#c08bff"],
  copilot: ["Animated copilot", "#ff8ad8"],
  compass: ["Waypoint compass", "#ffc45a"],
  ball: ["Space compass", "#ff9d5c"],
  aim: ["Space aim", "#ff6b6b"],
  globe: ["Planet globe and space map", "#4fd1b8"],
  terrain: ["Live terrain", "#c9e265"],
  marks: ["Quick marks list", "#ffe27a"],
  mapper: ["Streak and mapping alerts", "#7fe08a"],
  radio: ["Radio speakers", "#8fd0ff"],
  hail: ["Squad calls", "#ffb547"],
  roleplay: ["Roleplay cards", "#ffb08a"],
  alerts: ["Alert ticker", "#f4f7fb"],
};

// How an overlay gets its size when the player arranges them over the game. A number: it has one natural
// size (with lines at most this long) and is drawn bigger or smaller as a whole. "width": as wide as the
// player makes it, and as high as that needs. "fill": it fills any size.
export const FORM = { stats: 1900, perf: 1900, ship: 1200, body: "fill", trip: 900, copilot: 700, alerts: 900, marks: 420, ball: 270, radio: 640, hail: 480, roleplay: 600, compass: "width", globe: "width", terrain: "fill", aim: "fill", mapper: "fill" };

// The real window gets this much more room than the example needs, for longer names and more lines.
export const ROOM = { hail: [1.05, 1.8], roleplay: [1.05, 1.2], copilot: [1.05, 1.4], radio: [1.05, 1.2], marks: [1, 1.15], compass: [1, 1.12], globe: [1, 1.12] };
