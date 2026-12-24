import { find, findAll } from "../dom";

/** The middle of the bar, in pixels from the top. */
const BAR_MIDDLE = 40;
/** The logo of the first view is behind the bar from here on. */
const BAR_BOTTOM = 60;

/** The bar takes the colours of the section below it, and shows the logo once the large one is gone. */
export function startBar(): void {
  const bar = find("[data-bar]");
  if (!bar) return;
  const logo = find<SVGSVGElement>("[data-logo-hero]");
  const sections = findAll("main > section");
  const follow = () => {
    const below = sections.find((section) => {
      const { top, bottom } = section.getBoundingClientRect();
      return top <= BAR_MIDDLE && bottom > BAR_MIDDLE;
    });
    if (below?.dataset["tone"]) bar.dataset["tone"] = below.dataset["tone"];
    bar.classList.toggle("solid", scrollY > 24);
    bar.classList.toggle("past", !logo || logo.getBoundingClientRect().bottom < BAR_BOTTOM);
  };
  addEventListener("scroll", follow, { passive: true });
  addEventListener("resize", follow);
  follow();
}
