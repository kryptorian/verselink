// The colours of each star system on the maps: Pyro glows orange, the others are blue. Our own choice of
// shades; only the mood follows the game.

const BLUE = {
  gate: ["#e6f9ff", "#3a9fcf", "#0f3f60"],
  nebula: [["#b06cff", "#4f8dff"], ["#ff7aa8", "#8a6cff"], ["#5fe0d0", "#4f8dff"]], tint: "#9a6bd8", mark: "#d08cff",
  dust: ["58, 84, 120", "96, 122, 150", "168, 134, 96"], sky: ["22, 64, 106", "74, 42, 99"],
};
const FIRE = {
  gate: ["#fff1d6", "#ff8a2a", "#7a2a06"],
  nebula: [["#ffb066", "#e0561a"], ["#ff8a3c", "#b8381a"], ["#ffc27a", "#d9691e"]], tint: "#e07a34", mark: "#ff9d52",
  dust: ["122, 66, 34", "164, 100, 56", "196, 142, 84"], sky: ["112, 48, 16", "92, 30, 18"],
};
/** `system`: the name of the star system as the game says it. */
export const coloursOf = (system) => (/\bpyro\b/i.test(system ?? "") ? FIRE : BLUE);

const SUNS = {
  stanton: ["#7a2404", "#f0821a", "#ffcb5c", "#fff6da"], pyro: ["#3c0a02", "#d23c0a", "#ff8c34", "#ffe0a8"], nyx: ["#27418a", "#7fa4ee", "#d3e3ff", "#ffffff"],
};
/** The colours of its star, dark to light. Ours too. */
export const starColours = (system) => SUNS[/\b(pyro|nyx)\b/i.exec(system ?? "")?.[1].toLowerCase() ?? "stanton"];
