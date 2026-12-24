/** The colours that a rule of the app's `tokens.css` names, such as `{ bg: "#1e1d1c" }`. */
export function paletteOf(css: string, selector: string): Record<string, string> {
  const start = css.search(new RegExp(`^\\${selector} \\{`, "m"));
  if (start < 0) throw new Error(`app/ui/src/styles/tokens.css has no rule "${selector}" any more.`);
  const rule = css.slice(start, css.indexOf("\n}", start));
  const colours = [...rule.matchAll(/^\s*--([\w-]+):\s*(#[0-9a-f]{6});/gim)];
  return Object.fromEntries(colours.map(([, name = "", colour = ""]) => [name, colour]));
}
