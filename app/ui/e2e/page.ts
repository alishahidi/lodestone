import type { Page } from "@playwright/test";

/** Opens a route of the app on the mock backend. */
export async function open(page: Page, route: string, size = { width: 1280, height: 820 }) {
  await page.setViewportSize(size);
  await page.addInitScript(() => localStorage.setItem("lodestone.lastWorkspace", "ws0001"));
  await page.goto(`/#${route}`);
}
/** Calls a command of the mock backend. */
export const invoke = (page: Page, cmd: string, args: object) =>
  page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: object) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(c, a),
    [cmd, args] as const,
  );
/** Where the keyboard is. */
export const focused = (page: Page) => page.evaluate(() => `${document.activeElement?.tagName}#${document.activeElement?.id}`);
/** What is cut off without a title to read it, and what sticks out. */
export const cut = (page: Page) =>
  page.locator("#main").evaluate((main) => {
    const out: string[] = [];
    if (main.scrollWidth > main.clientWidth) out.push(`main scrolls sideways by ${main.scrollWidth - main.clientWidth}`);
    for (const el of main.querySelectorAll<HTMLElement>("*")) {
      const s = getComputedStyle(el);
      if (s.textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth + 1 && !el.closest("[title]") && el.clientWidth > 1)
        out.push(`cut without title: ${el.tagName} "${el.textContent?.slice(0, 40)}"`);
    }
    return [...new Set(out)];
  });
