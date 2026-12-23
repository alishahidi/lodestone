/** The titles that were given here, to know them from those that a component gave. */
const given = new WeakMap<HTMLElement, string>();

/** Whether a line or a block ends in "…" because there is no room for all of it. */
function isCut(el: HTMLElement): boolean {
  const { textOverflow, webkitLineClamp } = getComputedStyle(el);
  if (textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth) return true;
  return webkitLineClamp !== "none" && webkitLineClamp !== "" && el.scrollHeight > el.clientHeight;
}

/** Shows the whole of a cut text as a title while the pointer is on it. */
function showWhole(e: Event): void {
  let el = e.target instanceof HTMLElement ? e.target : null;
  for (; el && el !== document.body; el = el.parentElement) {
    const own = given.get(el);
    // A component that says something itself knows better.
    if (el.title && el.title !== own) return;
    if (isCut(el)) {
      const text = el.innerText.trim();
      given.set(el, text);
      el.title = text;
      return;
    }
    // There is room again.
    if (own !== undefined) {
      given.delete(el);
      el.removeAttribute("title");
    }
  }
}

/** Follows the pointer in the whole app, so no part of it needs a title only because it can be cut. Returns how to stop. */
export function followCutText(): () => void {
  document.addEventListener("pointerover", showWhole, { passive: true });
  return () => document.removeEventListener("pointerover", showWhole);
}
