// The types a saved spot can have: name, colour and icon, in one place for the globe, the spot
// list, the pick lists and the "What is this spot?" card. Our own line drawings (24-unit box).
// The server knows the same ids (KINDS in crates/core/src/nav.rs).
export const KIND_LABEL = { place: "Location", station: "Station", rockstation: "Asteroid station", planet: "Planet", moon: "Moon", asteroids: "Asteroid area", nebula: "Nebula", gate: "Jump point", city: "City", base: "Base", camp: "Camp", cave: "Cave", mining: "Ore / mining", wreck: "Wreck", secret: "Secret", favourite: "Favourite", enemy: "Enemy", mission: "Mission objective", other: "Other" };
export const KIND_COLOR = { place: "#3fe0ff", station: "#a9e4ff", rockstation: "#a9e4ff", planet: "#e0a35c", moon: "#c3ccd6", asteroids: "#d9b88c", nebula: "#d08cff", gate: "#6fe0d6", city: "#ffd68c", base: "#4dfc8e", camp: "#ff8f6b", cave: "#c08bff", mining: "#ff9d3c", wreck: "#dfe8f0", secret: "#6c8dff", favourite: "#ffe95c", enemy: "#ff4258", mission: "#ff7ad9", other: "#8fa0b2" };
export const KIND_ICON = {
  place: '<path d="M12 3l7 7-7 11-7-11z"/><circle cx="12" cy="10" r="2.4"/>',
  station: '<circle cx="12" cy="12" r="6.6"/><circle cx="12" cy="12" r="2"/><path d="M12 2v3.4M12 18.6V22M2 12h3.4M18.6 12H22M12 5.4V10M12 14v4.6"/>',
  rockstation: '<path d="M4 15.500l1.500-5L10 8.500l6 .5 4 4-1 5.500-5.500 2.500-6-1z"/><path d="M9.500 8.500V5.500h5V9M12 5.500V2M8.500 14.500h6.500"/>',
  asteroids: '<path d="M4 11l3-5 5 1 1 4-4 4-4-1z"/><path d="M14 15l3-2 4 2-1 4-4 1-2-2z"/><path d="M17 4l3 1 0 3-3 0-1-2zM7 18l2 1-1 2-2-1z"/>',
  planet: '<circle cx="12" cy="12" r="6"/><path d="M6.6 15.2C3.6 17.4 2 19 2.6 19.8c1 1.2 6.6-2 11.4-6S22 5.6 21.4 4.500c-.6-.9-2.7-.1-5.3 1.5"/>',
  moon: '<path d="M16.5 3.800A9 9 0 1 0 20.5 15 7.2 7.2 0 0 1 16.5 3.800z"/>',
  nebula: '<path d="M6.5 18a4 4 0 0 1-.6-7.900A5.5 5.5 0 0 1 16.3 8.5 4.8 4.8 0 0 1 17 18z"/><path d="M9 14.500c1.5-1.5 3.5 1 5-.5M12 2v2M20 3.500l-1 1.500M3.5 5l1.5 1"/>',
  gate: '<ellipse cx="12" cy="12" rx="5" ry="9"/><ellipse cx="12" cy="12" rx="2" ry="4.5"/><path d="M2 12h3M19 12h3"/>',
  city: '<path d="M3 20h18M5 20V10h4v10M9 20V4h6v16M15 20v-8h4v8M11.5 8h1M11.5 12h1M11.5 16h1"/>',
  base: '<path d="M3 20V11l9-7 9 7v9z"/><path d="M8.5 20v-6h7v6"/>',
  camp: '<path d="M12 5L3 20h18z"/><path d="M12 5l-1.500-2.500M12 5l1.500-2.500M12 12l-3.500 8M12 12l3.500 8"/>',
  cave: '<path d="M3 20c1-7 4-12 9-12s8 5 9 12"/><path d="M8.5 20c.5-4 1.8-6.5 3.5-6.5s3 2.5 3.5 6.5"/>',
  mining: '<path d="M12 3l5 6-5 12-5-12z"/><path d="M7 9h10M12 3v18"/>',
  wreck: '<path d="M4 15l6-8 3 4 3-3 4 7"/><path d="M3 19h18"/><path d="M13 11l-2 4"/>',
  secret: '<path d="M2.5 12c5-7.5 14-7.5 19 0-5 7.5-14 7.5-19 0z"/><circle cx="12" cy="12" r="2.6"/><path d="M4.5 20.5l15-17"/>',
  favourite: '<path d="M12 3l2.7 5.8 6.3.8-4.6 4.3 1.2 6.3-5.6-3.1-5.6 3.1 1.2-6.3L3 9.6l6.3-.8z"/>',
  enemy: '<circle cx="12" cy="12" r="6.5"/><path d="M12 2v6M12 16v6M2 12h6M16 12h6"/>',
  mission: '<path d="M6 22V3"/><path d="M6 4h13l-3.500 4.500L19 13H6z"/><path d="M3 22h6"/>',
  other: '<circle cx="12" cy="12" r="6"/><circle cx="12" cy="12" r="1.5"/>',
};
/** Whether it is a space station, of whatever sort. */
export const isStation = (k) => k === "station" || k === "rockstation";
/** A type's icon in its own colour. */
export const kindIcon = (k, cls = "nv-kico") => `<svg class="${cls}" viewBox="0 0 24 24" fill="none" stroke="${KIND_COLOR[k] || KIND_COLOR.other}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${KIND_ICON[k] || KIND_ICON.other}</svg>`;
