import { find } from "../dom";

/** The menu closes after a choice, with Escape, and when the visitor goes elsewhere. */
export function startMenu(): void {
  const menu = find<HTMLDetailsElement>("[data-menu]");
  if (!menu) return;
  const isElsewhere = (target: EventTarget | null) => target instanceof Node && !menu.contains(target);
  menu.addEventListener("click", ({ target }) => {
    if (target instanceof Element && target.closest("a")) menu.open = false;
  });
  menu.addEventListener("keydown", ({ key }) => {
    if (key !== "Escape" || !menu.open) return;
    menu.open = false;
    find("summary", menu)?.focus();
  });
  menu.addEventListener("focusout", ({ relatedTarget }) => {
    if (isElsewhere(relatedTarget)) menu.open = false;
  });
  document.addEventListener("pointerdown", ({ target }) => {
    if (isElsewhere(target)) menu.open = false;
  });
}
