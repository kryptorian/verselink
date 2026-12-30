// Questions in the app's own look instead of the browser's confirm() and prompt() boxes.
//   if (await ask("Delete this copy? It can't be undone.", { ok: "Delete", danger: true })) …
//   const name = await askText("New name", oldName);      null when cancelled
// The part up to the first question mark is the heading, the rest is the explanation.

function open(text, { ok = "OK", cancel = "Cancel", danger = false, value } = {}) {
  const [, head, more] = text.match(/^(.*?\?)\s+(.+)$/s) ?? [null, text, ""];
  const d = document.createElement("dialog");
  d.className = `card arrange ask${danger ? " ask-danger" : ""}`;
  d.setAttribute("aria-labelledby", "ask-head");
  d.innerHTML = `<form method="dialog"><h2 id="ask-head"></h2><p id="ask-more"></p><input type="text" id="ask-text" autocomplete="off" aria-labelledby="ask-head">
    <div class="row"><button class="btn" type="button" data-no></button><button class="btn" type="submit" data-yes></button></div></form>`;
  const el = (s) => d.querySelector(s), input = el("#ask-text"), yes = el("[data-yes]"), no = el("[data-no]");
  el("h2").textContent = head;
  if (more) { el("p").textContent = more; d.setAttribute("aria-describedby", "ask-more"); } else el("p").remove();
  yes.textContent = ok;
  yes.classList.add(danger ? "danger" : "primary");
  no.textContent = cancel;
  const typed = value !== undefined;
  if (typed) input.value = value; else input.remove();
  document.body.append(d);
  return new Promise((done) => {
    let answer = false;
    el("form").addEventListener("submit", () => { answer = true; });
    no.addEventListener("click", () => d.close());
    // A click beside the box, like Esc, means no.
    d.addEventListener("pointerdown", (e) => {
      const r = d.getBoundingClientRect();
      if (e.target === d && (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)) d.close();
    });
    // Keys typed here aren't the page's shortcuts.
    d.addEventListener("keydown", (e) => e.stopPropagation());
    d.addEventListener("close", () => { d.remove(); done(typed ? (answer ? input.value : null) : answer); }, { once: true });
    d.showModal();
    // Enter must not delete something by accident: the safe button has the focus there.
    if (typed) input.select(); else (danger ? no : yes).focus();
  });
}

/** Yes or no. */
export const ask = (text, opts = {}) => open(text, { ...opts, value: undefined });
/** One line of text, or null. */
export const askText = (text, value = "", opts = {}) => open(text, { ...opts, value });
