import { expect, type Page } from "@playwright/test";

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
/** Lets commands of the mock backend come late, fail, or both, from now on. */
export async function spoil(page: Page, how: Record<string, { wait?: number; fail?: string }>) {
  await page.locator("#main").waitFor();
  await page.evaluate((spoilt) => {
    const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, ...rest: unknown[]) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const usual = tauri.invoke;
    tauri.invoke = async (cmd, ...rest) => {
      const { wait = 0, fail } = spoilt[cmd] ?? {};
      if (wait) await new Promise((r) => setTimeout(r, wait));
      if (fail) throw { code: "db", message: fail, details: null };
      return usual(cmd, ...rest);
    };
  }, how);
}
/** Says yes for each project of the mock's workspace task, one dialog after the other. */
export async function trustAll(page: Page, press: "click" | "Enter" = "click") {
  const projects = ["shared-lib", "billing-api", "web-app"];
  for (const name of projects) {
    // By its name: the buttons of two dialogs are called the same.
    const dialog = page.getByRole("dialog", { name: `Do you trust ${name}?` });
    const yes = dialog.getByRole("button", { name: /^Trust/ });
    await expect(yes).toBeVisible();
    await (press === "click" ? yes.click() : yes.press(press));
    await expect(dialog).toBeHidden();
  }
}
/** Where the keyboard is. */
export const focused = (page: Page) => page.evaluate(() => `${document.activeElement?.tagName}#${document.activeElement?.id}`);
/** What is cut off without a way to read it, and what sticks out. A number must never be cut: nobody expects that. */
export const cut = (page: Page) =>
  page.locator("#main").evaluate((main) => {
    const out: string[] = [];
    if (main.scrollWidth > main.clientWidth) out.push(`main scrolls sideways by ${main.scrollWidth - main.clientWidth}`);
    for (const el of main.querySelectorAll<HTMLElement>("*")) {
      const s = getComputedStyle(el);
      if (s.textOverflow !== "ellipsis" || el.scrollWidth <= el.clientWidth + 1 || el.clientWidth <= 1) continue;
      const text = el.textContent?.trim() ?? "";
      // As when somebody points at it.
      el.dispatchEvent(new PointerEvent("pointerover", { bubbles: true }));
      if (!el.closest("[title]")) out.push(`cut without title: ${el.tagName} "${text.slice(0, 40)}"`);
      if (/^[$~]?[\d.,/]+ ?[kM%]?$/.test(text)) out.push(`cut number: "${text}"`);
    }
    return [...new Set(out)];
  });
/** Shows the app in a theme, the way the settings do. */
export async function showTheme(page: Page, theme: "light" | "dark") {
  await page.locator("#main").waitFor();
  await invoke(page, "settings_set_theme", { theme });
  await page.evaluate((t) => {
    document.documentElement.classList.toggle("light", t === "light");
    document.documentElement.classList.toggle("dark", t === "dark");
  }, theme);
}
/** Text with less contrast than AA asks for. Colours are drawn, so that every notation is understood. */
export const contrast = (page: Page) =>
  page.locator("body").evaluate((body) => {
    const c = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
    const rgba = (color: string) => {
      c.clearRect(0, 0, 1, 1);
      c.fillStyle = color;
      c.fillRect(0, 0, 1, 1);
      const [r = 0, g = 0, b = 0, a = 0] = c.getImageData(0, 0, 1, 1).data;
      return [r, g, b, a / 255] as const;
    };
    const lum = (rgb: readonly number[]) => {
      const [r = 0, g = 0, b = 0] = rgb.slice(0, 3).map((v) => ((v / 255) <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const ground = (el: Element | null): readonly number[] => {
      for (let e = el; e; e = e.parentElement) {
        const g = rgba(getComputedStyle(e).backgroundColor);
        if (g[3] > 0.99) return g;
      }
      return [255, 255, 255];
    };
    const out = new Set<string>();
    for (const el of body.querySelectorAll<HTMLElement>("*")) {
      if (![...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim()) || !el.checkVisibility()) continue;
      if (el.closest("[aria-disabled=true],:disabled,.sr-only")) continue;
      const [a, b] = [lum(rgba(getComputedStyle(el).color)), lum(ground(el))];
      const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      if (ratio < 4.5) out.add(`${ratio.toFixed(2)} "${el.textContent?.slice(0, 40)}" ${el.className}`);
    }
    return [...out];
  });
