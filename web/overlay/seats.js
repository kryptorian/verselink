// Places for each ship: what the app calls where the player sits (crates/core/src/server/layouts.rs).
import { ships, findShip } from "../ships/match.js";
import { askText } from "../dialog.js";

export const FOOT = "@foot";
/** "" the usual places, FOOT, or a ship. */
export const seatName = (key) => (key === FOOT ? "on foot" : key);
export const placesName = (key) => (key === "" ? "Usual places" : key === FOOT ? "On foot" : key);

/** Asks for a ship, with the app's list to pick from. null when cancelled. */
export async function askShip(now) {
  const answer = askText("Which ship? Pick it from the list or type its name.", now && now !== FOOT ? now : "");
  const input = document.getElementById("ask-text"), list = document.createElement("datalist");
  list.id = "ask-ships";
  list.append(...ships.map((s) => new Option("", s.name)));
  input?.after(list); input?.setAttribute("list", list.id);
  const typed = (await answer)?.trim();
  if (!typed) return null;
  // As the game or the list writes it, so the layout is found again when the player gets in.
  return typed === now ? typed : ships.find((s) => s.name.toLowerCase() === typed.toLowerCase())?.name ?? findShip(typed)?.name ?? typed;
}
