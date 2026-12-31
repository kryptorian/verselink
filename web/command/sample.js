// A made-up squad, to look at the command screen without one. Nothing of it is real or leaves this page.
export function sample() {
  const now = Date.now(), G = 1e9, S = (s) => now - s * 1000;
  const at = (x, y, z, s, on = "") => ({ system: "Stanton", on, pos: { x: x * G, y: y * G, z: z * 1000 }, at: S(s), n: 1 });
  const km = (k, about) => ({ m: k * 1000, about: !!about });
  const p = (id, name, share, far, o = {}) => ({ id, name, host: false, app: true, away: false, voice: true, control: false, share, far: far ? { [far.call ?? 1]: far } : undefined, ...o });
  const pilots = [
    p("p0", "Eagle One", null, null, { host: true }),
    p("p1", "Viper", at(-18.93, -2.61, 182, 20, "Daymar"), null),
    p("p2", "Doc", at(-18.92, -2.61, 900, 70), km(10_400)),
    p("p3", "Raven", at(-18.88, -2.58, 4000, 180), km(62_000), { control: true }),
    p("p4", "Nomad", at(-13.1, 2.1, 0, 120), km(7_430_000), { app: false }),
    p("p5", "Atlas", at(12.85, 0.2, 0, 240), km(31_900_000)),
    p("p6", "Echo", at(18.6, -22.1, 0, 540), km(42_300_000), { voice: false }),
    p("p7", "Odin", at(22.4, 37.1, 0, 5), km(57_500_000)),
    p("p8", "Ghost", null, null, { voice: false }),
    p("p9", "Kestrel", { system: "Pyro", on: "Bloom", pos: { x: 1.1e6, y: -4e5, z: 2e5 }, at: S(50), n: 1 }, null),
    p("p10", "Juno", { system: "Pyro", on: "Monox", pos: { x: 6e5, y: 8e5, z: 1e5 }, at: S(95), n: 1 }, null),
    p("p11", "Mistral", { ...at(-10.2, -10.8, 0, 40), system: "Nyx" }, null),
    p("p12", "Tundra", { ...at(-14.5, -22.5, 0, 80), system: "Nyx" }, { ...km(12_500_000), call: 4 }),
    p("p13", "Orbit", { ...at(39, -27.6, 0, 150), system: "Nyx" }, { ...km(52_000_000), call: 4 }),
  ];
  const a = (who, what) => ({ who, what, name: pilots.find((x) => x.id === who).name });
  let n = 0;
  const step = (s, by, from, to, text, got = [], not = [], voice = "said") => ({ n: ++n, call: 1, atMs: S(s), by, from, to, text, got, not, voice: by === "pilot" ? "none" : voice });
  const all = pilots.filter((x) => x.app).map((x) => x.name);
  return {
    role: "host", squad: "Friday patrol", ready: true, station: "Command", aloud: true, me: "p0", commands: true, sharing: null, waypoint: null, systems: ["Stanton", "Pyro", "Nyx"], bodies: ["Daymar", "Yela"], talkKey: "F6", connects: true, line: null, lines: [{ n: 1, names: ["Doc", "Atlas"], on: true }], heard: 7,
    globes: [["Stanton", "Hurston", 12.85, 0], ["Stanton", "Crusader", -18.96, -2.66], ["Stanton", "ArcCorp", 18.59, -22.15], ["Stanton", "microTech", 22.46, 37.19], ["Pyro", "Pyro I"], ["Pyro", "Monox"], ["Pyro", "Bloom"], ["Pyro", "Pyro V"], ["Pyro", "Terminus"], ["Nyx", "Nyx I", 6.47, -3.79], ["Nyx", "Nyx II"], ["Nyx", "Delamar", -10.2, -10.9, "Levski"], ["Nyx", "Nyx III"]].map(([system, name, x, y, also = ""]) => ({ name, also, system, x: x == null ? null : x * G, y: y == null ? null : y * G })),
    stations: [["Stanton Gateway", -14.6, -22.7], ["Pyro Gateway", -10.9, 21.4], ["Transit Point Glaciem Alpha", -13.2, 7.3], ["Transit Point Glaciem Bravo", 9.1, -11.6], ["Transit Point Glaciem Charlie", 10.3, 11.2], ["People's Service Station Alpha", -46.4, -12.1], ["People's Service Station Lambda", 44.2, 18.7], ["People's Service Station Theta", 39.2, -27.8], ["QV Breaker Station BRK-127", 46.8, -10.7], ["QV Breaker Station BRK-204", -44.0, 18.5], ["QV Breaker Station BRK-320", -25.4, 40.3], ["QV Breaker Station BRK-425", 25.6, -40.6], ["QV Breaker Station BRK-546", 18.5, 44.0]].map(([name, x, y]) => ({ name, system: "Nyx", x: x * G, y: y * G })),
    pilots, notes: [],
    calls: [
      { id: 1, who: "p1", name: "Viper", words: "Engine is dead", on: "Daymar", atMs: S(55), spot: true, done: null, answers: [a("p2", "coming"), a("p3", "coming"), a("p4", "hold"), a("p5", "no"), a("p8", "no")] },
      { id: 2, who: "p7", name: "Odin", words: "Need a medic", on: "", atMs: S(12), spot: false, done: null, answers: [] },
      { id: 3, who: "p9", name: "Kestrel", words: "Out of fuel", on: "Bloom", system: "Pyro", atMs: S(31), spot: false, done: null, answers: [a("p10", "coming")] },
      { id: 4, who: "p11", name: "Mistral", words: "Pirates at Levski", on: "", system: "Nyx", atMs: S(42), spot: true, done: null, answers: [a("p12", "coming"), a("p13", "hold")] },
    ],
    log: [
      step(55, "pilot", "Viper", [], "Engine is dead"),
      step(54, "station", "", [], "Viper needs support. Who can go?", all.filter((x) => x !== "Echo"), ["Echo"]),
      step(39, "pilot", "Doc", [], "On the way."),
      step(38, "station", "", ["Viper"], "Doc is on the way.", ["Viper"]),
      step(35, "pilot", "Raven", [], "On the way."),
      step(34, "station", "", ["Viper"], "Raven is on the way.", ["Viper"]),
      step(30, "pilot", "Nomad", [], "Hold on."),
      step(29, "station", "", ["Viper"], "Nomad asks you to hold on.", ["Viper"]),
      step(26, "pilot", "Atlas", [], "Can't come."),
      step(8, "command", "", ["Doc"], "Bring a repair tool, please.", ["Doc"]),
    ],
  };
}
export const sampleLoad = {
  cpu: { own: 3.1, rest: 46 }, ram: { own: 5700, rest: 17400 }, ramTotal: 32000, gpu: { own: 1.4, rest: 88 }, vram: { own: 620, rest: 9800 }, relay: { connected: true, messages: 4120, bytes: 5_300_000 },
  programs: [{ id: "main", cpu: 1.2, ram: 1180, gpu: 0, vram: 0 }, { id: "window", cpu: 1.9, ram: 720, gpu: 1.4, vram: 310 }, { id: "ai", cpu: 0, ram: 3800, gpu: 0, vram: 310 }],
  hosting: { seconds: 2460, cores: 16, bytes: 5_300_000, perSecond: 2300, parts: [{ id: "squad", cpu: .02, avg: .02, times: 3920, each: .0004, ram: 0 }, { id: "bot", cpu: .21, avg: .19, times: 0, each: null, ram: 0 }, { id: "listen", cpu: 0, avg: .31, times: 41, each: 3, ram: 690 }, { id: "speak", cpu: .4, avg: .12, times: 27, each: 1.8, ram: 410 }] },
};
/** Ten made-up minutes for the curve. */
export const sampleLoads = () => Array.from({ length: 60 }, (_, i) => { const talk = i % 13 < 2 ? 1.6 : 0; return { ...sampleLoad, at: Date.now() - (60 - i) * 10_000, cpu: { own: 2.4 + Math.sin(i * .9) * .4 + talk, rest: 46 }, hosting: { ...sampleLoad.hosting, parts: [{ cpu: .23 + talk * .9 }] } }; });
