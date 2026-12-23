import { expect, test, type Page } from "@playwright/test";

// The library in a real browser: focus, contrast, long names, long lists and small windows.

async function open(page: Page, route: string, size = { width: 1280, height: 820 }) {
  await page.setViewportSize(size);
  await page.addInitScript(() => localStorage.setItem("lodestone.lastWorkspace", "ws0001"));
  await page.goto(`/#${route}`);
}
const invoke = (page: Page, cmd: string, args: object) =>
  page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: object) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(c, a),
    [cmd, args] as const,
  );
const focused = (page: Page) => page.evaluate(() => `${document.activeElement?.tagName}#${document.activeElement?.id}`);
const rule = (text: string) => ({ kind: "rule", paths: ["src/**"], priority: 5, text });
const long = "NameWithoutAnySpaces".repeat(5);

/** What is cut off without a title to read it, and what sticks out. */
const cut = (page: Page) =>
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

test("long names fit and can be read in every window", async ({ page }) => {
  await open(page, "/w/ws0001/library");
  await expect(page.getByRole("form")).toBeVisible();
  for (const [name, body] of [
    [long, rule("x".repeat(400))],
    ["שם ארוך מאוד של כלל", rule("טקסט בעברית.")],
    ["Hooky", { kind: "hook", event: "Stop", matcher: "", command: `./${long}.sh`, timeout_secs: null, status_message: "", known_failures: "", files: [] }],
  ] as const) await invoke(page, "library_create", { workspaceId: "ws0001", projectId: null, name, usedBy: null, body }).catch(() => undefined);
  const found: string[] = [];
  for (const size of [{ width: 1280, height: 820 }, { width: 960, height: 600 }, { width: 640, height: 410 }]) {
    await page.setViewportSize(size);
    for (const tab of ["Precedence", "Items", "Apply", "Drift", "Packs"]) {
      await page.getByRole("tab", { name: tab }).click();
      await page.waitForTimeout(350);
      if (tab === "Items") await page.getByRole("button", { name: new RegExp(`^${long.slice(0, 30)}`) }).click();
      found.push(...(await cut(page)).map((c) => `${size.width} ${tab}: ${c}`));
    }
  }
  expect(found).toEqual([]);
});

test("the focus is never lost to the page", async ({ page }) => {
  await open(page, "/w/ws0001/library/packs");
  const lost: string[] = [];
  const at = async (what: string) => {
    await page.waitForTimeout(500);
    const now = await focused(page);
    if (now.startsWith("BODY")) lost.push(what);
  };
  await page.getByRole("button", { name: "Replace all 2 with placeholders" }).or(page.getByRole("button", { name: /with placeholders/ })).press("Enter");
  await at("placeholders");
  await page.getByRole("button", { name: /^Show (it|them)$/ }).press("Enter");
  await at("show private values");
  await page.getByRole("button", { name: "Update accessible-ui" }).press("Enter");
  await at("update a source");
  await page.getByRole("button", { name: "Back" }).press("Enter");
  await at("back from a review");
  await page.getByLabel("Folder or git URL").fill("/home/you/nowhere");
  await page.getByLabel("Folder or git URL").press("Enter");
  await at("a source that cannot be read");
  await page.getByRole("button", { name: "Remove accessible-ui" }).press("Enter");
  await page.getByLabel(/^Type/).fill("accessible-ui");
  await page.keyboard.press("Enter");
  await at("remove a source");
  await page.getByRole("tab", { name: "Drift" }).click();
  await page.getByRole("button", { name: "Pull into library" }).first().press("Enter");
  await at("pull");
  await page.getByRole("tab", { name: "Items" }).click();
  await page.getByRole("button", { name: "Delete rule" }).press("Enter");
  await page.getByLabel(/^Type/).fill("Java style");
  await page.keyboard.press("Enter");
  await at("delete an item");
  await page.getByRole("button", { name: "Agents" }).first().press("Enter");
  await page.getByRole("button", { name: "New agent" }).press("Enter");
  await at("new item");
  await page.getByRole("button", { name: "Skills" }).first().press("Enter");
  await page.getByRole("button", { name: /^migration-writer/ }).press("Enter");
  await page.getByRole("button", { name: "Remove scripts/check-locks.sh" }).press("Enter");
  await at("remove a file of a skill");
  expect(lost).toEqual([]);
});

test("a held Enter does not throw a change away", async ({ page }) => {
  await open(page, "/w/ws0001/library/drift");
  const revert = page.getByRole("button", { name: "Revert to library" }).first();
  await expect(revert).toBeVisible();
  await revert.focus();
  await page.keyboard.down("Enter");
  await page.keyboard.down("Enter"); // The key repeats.
  await page.keyboard.up("Enter");
  await page.waitForTimeout(600);
  await expect(page.getByText(/is as in the library/)).toHaveCount(0);
});

test("three hundred items stay quick to type in", async ({ page }) => {
  await open(page, "/w/ws0001/library");
  await expect(page.getByRole("form")).toBeVisible();
  await page.evaluate(async (body) => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: object) => Promise<unknown> } }).__TAURI_INTERNALS__;
    await Promise.all(Array.from({ length: 300 }, (_, i) => t.invoke("library_create", { workspaceId: "ws0001", projectId: null, name: `Rule ${i}`, usedBy: null, body })));
  }, rule("Text."));
  await page.getByRole("tab", { name: "Precedence" }).click();
  // The items are read again only when they were really left.
  await expect(page.getByRole("form")).toHaveCount(0);
  await page.getByRole("tab", { name: "Items" }).click();
  await page.getByRole("button", { name: /^Rule 299/ }).click();
  await expect(page.getByRole("form").getByRole("heading", { name: "Rule 299" })).toBeInViewport();
  const start = Date.now();
  await page.getByLabel("Content").pressSequentially("typing fifty characters into the field, fifty now.");
  expect(Date.now() - start).toBeLessThan(3000);
});

for (const theme of ["light", "dark"] as const)
  test(`texts have a contrast of 4.5 in ${theme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: theme });
    const low: string[] = [];
    for (const route of ["/w/ws0001/library", "/w/ws0001/library?kind=agent", "/w/ws0001/library/apply", "/w/ws0001/library/drift", "/w/ws0001/library/packs", "/p/pr0006/library"]) {
      await open(page, route);
      await page.waitForTimeout(600);
      low.push(...(await page.locator("#main").evaluate((main, r) => {
        const cv = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
        const rgba = (c: string) => { cv.clearRect(0, 0, 1, 1); cv.fillStyle = c; cv.fillRect(0, 0, 1, 1); return [...cv.getImageData(0, 0, 1, 1).data] as [number, number, number, number]; };
        const lum = (c: number[]) => { const [a, b, d] = c.slice(0, 3).map((v) => { const x = v / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }) as [number, number, number]; return 0.2126 * a + 0.7152 * b + 0.0722 * d; };
        const out = new Set<string>();
        for (const el of main.querySelectorAll<HTMLElement>("*")) {
          if (![...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim()) || el.closest("[aria-disabled=true],:disabled,.sr-only")) continue;
          let bg: number[] = [255, 255, 255, 255];
          for (let p: HTMLElement | null = el; p; p = p.parentElement) { const c = rgba(getComputedStyle(p).backgroundColor); if (c[3] > 250) { bg = c; break; } }
          const [x, y] = [lum(rgba(getComputedStyle(el).color)), lum(bg)];
          const ratio = (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
          if (ratio < 4.5) out.add(`${r} ${ratio.toFixed(2)} "${el.textContent?.slice(0, 30)}"`);
        }
        return [...out];
      }, route)));
    }
    expect(low).toEqual([]);
  });

test("with twenty rules the one that is opened can be seen in a small window", async ({ page }) => {
  await open(page, "/w/ws0001/library", { width: 1280, height: 820 });
  await expect(page.getByRole("form")).toBeVisible();
  for (let i = 0; i < 20; i++) await invoke(page, "library_create", { workspaceId: "ws0001", projectId: null, name: `Rule ${i}`, usedBy: null, body: rule("Text.") });
  await page.getByRole("tab", { name: "Precedence" }).click();
  await page.getByRole("tab", { name: "Items" }).click();
  await page.getByRole("button", { name: /^Rule 19/ }).click();
  await expect(page.getByRole("form").getByRole("heading")).toBeInViewport();
});

test("in a narrow window an item that is opened comes into view", async ({ page }) => {
  await open(page, "/w/ws0001/library", { width: 640, height: 410 });
  await page.getByRole("button", { name: /^Tests/ }).click();
  await page.waitForTimeout(300);
  await expect(page.getByRole("form").getByRole("heading")).toBeInViewport();
});

test("the words of a state can be read in the smallest window", async ({ page }) => {
  await open(page, "/w/ws0001/library/drift", { width: 640, height: 410 });
  await expect(page.getByRole("table")).toBeVisible();
  const cutOff = await page.getByRole("table").evaluate((t) => [...t.querySelectorAll<HTMLElement>("td,th")].filter((c) => c.scrollWidth > c.clientWidth + 1).map((c) => c.textContent));
  expect(cutOff).toEqual([]);
});
