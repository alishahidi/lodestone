import { expect, type Locator, type Page } from "@playwright/test";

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
/** Makes the page so many times slower, as on a busy computer. */
export async function slowDown(page: Page, rate: number) {
  await (await page.context().newCDPSession(page)).send("Emulation.setCPUThrottlingRate", { rate });
}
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
/** Text with less contrast than AA asks for, and fields whose edge can hardly be seen. Colours are drawn, so that every notation is understood. */
export const contrast = async (page: Page) => {
  // What fades in is measured when it is there. Something that turns without an end is not waited for.
  await page.evaluate(() => Promise.race([new Promise((done) => setTimeout(done, 1000)), Promise.all(document.getAnimations().filter((a) => a.playState === "running" && a.effect?.getTiming().iterations !== Infinity).map((a) => a.finished.catch(() => undefined)))]));
  return page.locator("body").evaluate((body) => {
    // Something new can begin to fade in after the wait, such as a line of Claude Code.
    for (const a of document.getAnimations()) if (a.playState === "running" && a.effect?.getTiming().iterations !== Infinity) a.finish();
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
    // What shows through is mixed with the ground, by the opacity of all around it.
    const ratioOf = (el: Element, color: string) => {
      const [r, g, b] = rgba(color);
      let a: number = rgba(color)[3];
      for (let e: Element | null = el; e; e = e.parentElement) a *= Number(getComputedStyle(e).opacity);
      // Nothing is there at all, as in the folded sidebar.
      if (a === 0) return Infinity;
      const under = ground(el);
      const seen = [r, g, b].map((v, i) => v * a + (under[i] ?? 0) * (1 - a));
      const [one, two] = [lum(a > 0.99 ? [r, g, b] : seen), lum(under)];
      return (Math.max(one, two) + 0.05) / (Math.min(one, two) + 0.05);
    };
    const out = new Set<string>();
    for (const el of body.querySelectorAll<HTMLInputElement>("[placeholder]")) {
      if (!el.checkVisibility() || el.value || el.closest("[aria-disabled=true],:disabled")) continue;
      const ratio = ratioOf(el, getComputedStyle(el, "::placeholder").color);
      if (ratio < 4.5) out.add(`${ratio.toFixed(2)} the placeholder "${el.placeholder.slice(0, 40)}"`);
    }
    for (const el of body.querySelectorAll<HTMLElement>("*")) {
      if (![...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim()) || !el.checkVisibility()) continue;
      if (el.closest("[aria-disabled=true],:disabled,.sr-only")) continue;
      const ratio = ratioOf(el, getComputedStyle(el).color);
      if (ratio < 4.5) out.add(`${ratio.toFixed(2)} "${el.textContent?.slice(0, 40)}" ${el.className}`);
    }
    for (const el of body.querySelectorAll<HTMLElement>("input:not([type=checkbox],[type=radio],[type=file]),select,.sel:not(.plain),.askbox,textarea,.sw i")) {
      const { borderTopWidth, borderTopColor } = getComputedStyle(el);
      if (!el.checkVisibility() || el.closest("[aria-disabled=true],:disabled") || borderTopWidth === "0px") continue;
      const [a, b] = [lum(rgba(borderTopColor)), lum(ground(el.parentElement))];
      const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      if (ratio < 3) out.add(`${ratio.toFixed(2)} the edge of <${el.tagName.toLowerCase()}> ${el.className}`);
    }
    return [...out];
  });
};
/** What a screen reader or a keyboard would stumble over, by the rules of WCAG that a program can check. */
export const barriers = (page: Page) =>
  page.locator("body").evaluate((body) => {
    const out = new Set<string>();
    const all = [...body.querySelectorAll<HTMLElement>("*")].filter((el) => el.checkVisibility());
    const say = (what: string, el: Element) => out.add(`${what}: <${el.tagName.toLowerCase()}> "${(el.textContent ?? "").trim().slice(0, 40)}" ${el.className.toString().slice(0, 60)}`);
    const byIds = (ids: string | null) => (ids ?? "").split(/\s+/).filter(Boolean).map((id) => document.getElementById(id));
    // Text as a screen reader hears it: what is hidden from it does not count.
    const heard = (el: Node): string => {
      if (el.nodeType === 3) return el.textContent ?? "";
      if (!(el instanceof Element) || el.getAttribute("aria-hidden") === "true") return "";
      return el.getAttribute("aria-label") ?? el.getAttribute("alt") ?? [...el.childNodes].map(heard).join("");
    };
    const nameOf = (el: HTMLElement) => {
      const labels = "labels" in el ? [...((el as HTMLInputElement).labels ?? [])] : [];
      return [byIds(el.getAttribute("aria-labelledby")).map((l) => (l ? heard(l) : "")).join(""), el.getAttribute("aria-label"), labels.map(heard).join(""), el.matches("input,select,textarea") ? "" : heard(el), el.title].some((n) => n?.trim());
    };
    const controls = "a[href],button,input,select,textarea,summary,[role=button],[role=tab],[role=option],[role=combobox],[role=switch],[role=menuitem]";
    const seen = new Set<string>();
    let level = 0;
    for (const el of all) {
      if (el.id && seen.has(el.id)) say("the same id twice", el);
      seen.add(el.id);
      for (const name of ["aria-labelledby", "aria-describedby", "aria-controls", "aria-activedescendant"]) {
        // A closed part may be named before it is there.
        if (name === "aria-controls" && el.getAttribute("aria-expanded") !== "true") continue;
        if (byIds(el.getAttribute(name)).includes(null)) say(`${name} names nothing`, el);
      }
      if (el.matches(controls)) {
        if (!nameOf(el)) say("a control without a name", el);
        if (el.parentElement?.closest("a[href],button,[role=button],[role=option],[role=tab]")) say("a control inside a control", el);
        const { width, height } = el.getBoundingClientRect();
        // A link in a sentence is as high as its line, and a checkbox is pressed by its label too.
        const isInText = getComputedStyle(el).display === "inline";
        if (!isInText && !el.closest("label,.sr-only") && width > 1 && (width < 24 || height < 24)) say(`smaller than 24 px (${Math.round(width)} x ${Math.round(height)})`, el);
      }
      if (el.tabIndex > 0) say("a place of its own in the tab order", el);
      // What an open dialog covers is hidden on purpose, and the focus cannot go there.
      if (el.matches("[aria-hidden=true]:not([data-aria-hidden])") && el.querySelector("a[href],button,input,[tabindex='0']")) say("a control that is hidden from screen readers", el);
      if (el.matches("ul,ol") && !el.role && [...el.children].some((c) => !c.matches("li,script,template"))) say("a list with something that is no entry", el);
      if (el.matches("li") && !el.parentElement?.matches("ul,ol,[role=listbox]")) say("an entry without a list", el);
      if (el.matches("img:not([alt])")) say("a picture without words", el);
      if (el.matches("svg") && !el.closest("[aria-hidden=true]") && !el.getAttribute("aria-label") && el.role !== "presentation") say("a drawing that is not hidden", el);
      if (el.matches("table") && !el.getAttribute("aria-label") && !el.querySelector("caption") && !el.closest(".md")) say("a table without a name", el);
      const h = /^H([1-6])$/.exec(el.tagName)?.[1];
      if (h && !el.closest("[role=dialog],.md")) {
        if (Number(h) > level + 1) say(`a heading that skips from ${level} to ${h}`, el);
        level = Number(h);
        if (!heard(el).trim()) say("a heading without words", el);
      }
    }
    const first = all.filter((el) => el.tagName === "H1");
    if (first.length !== 1) out.add(`${first.length} main headings`);
    return [...out];
  });
/** Opens one of our own selects and takes an entry, as the user does. */
export async function choose(page: Page, control: Locator, label: string) {
  await control.click();
  await page.getByRole("option").filter({ has: page.getByText(label, { exact: true }) }).click();
}
/** Opens a menu by the name of its button and takes an entry. With `press` the keyboard does it. */
export async function take(page: Page, menu: string, name: RegExp, press?: "Enter") {
  const button = page.getByRole("button", { name: menu });
  const item = page.getByRole("menuitem", { name });
  await (press ? button.press(press) : button.click());
  await (press ? item.press(press) : item.click());
}
/** The other way than "Continue" on the Plan tab. */
export const size = (page: Page, press?: "Enter") => take(page, "Other ways", /^Size this request/, press);
