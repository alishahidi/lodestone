import { findAll } from "../dom";

/** A row that is swiped on a phone can be moved with the arrow keys too: it takes the focus while it is wider than its place. */
export function startSwiped(): void {
  const watcher = new ResizeObserver((entries) => {
    for (const { target } of entries) {
      if (target.scrollWidth > target.clientWidth + 1) target.setAttribute("tabindex", "0");
      else target.removeAttribute("tabindex");
    }
  });
  for (const row of findAll("[data-swiped]")) watcher.observe(row);
}
