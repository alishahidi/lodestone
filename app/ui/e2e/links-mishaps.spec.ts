import { expect, test, type Page } from "@playwright/test";
import { cut, invoke, open } from "./page";

const WS = "ws0001";
type Made = { id: string };
/** Makes projects that all use one library, with invented names. The screen is opened after it. */
async function star(page: Page, users: number, size?: { width: number; height: number }) {
  await open(page, `/w/${WS}/inbox`, size);
  await expect(page.getByRole("region", { name: "Waiting" })).toBeVisible();
  const make = (name: string) => invoke(page, "project_create", { input: { workspace_id: WS, name, root_path: `/home/you/acme/${name}`, stack_hint: "" } }) as Promise<Made>;
  const money = await make("acme-money");
  for (let i = 1; i <= users; i += 1) {
    const { id } = await make(`acme-service-${i}`);
    await invoke(page, "link_create", { draft: { from_id: money.id, to_id: id, kind: "library", title: "@acme/money", note: "", task_ids: [] } });
  }
  await page.evaluate(() => { location.hash = "/w/ws0001/links"; });
  await expect(page.getByRole("button", { name: /^acme-money, draft/ })).toHaveAttribute("aria-pressed", "true");
  // A moment to scroll.
  await page.waitForTimeout(400);
}

const readBox = (page: Page, name: RegExp) =>
  page.getByRole("region", { name: "Map of the projects" }).evaluate((map, source) => {
    const node = [...map.querySelectorAll("button")].find((b) => new RegExp(source).test(b.getAttribute("aria-label") ?? ""))!;
    const [m, n] = [map.getBoundingClientRect(), node.getBoundingClientRect()];
    return n.top >= m.top - 1 && n.bottom <= m.bottom + 1 && n.left >= m.left - 1 && n.right <= m.right + 1;
  }, name.source);

/** A double click as a hand does it: the second press comes a moment after the first one, at the same place. */
async function twice(page: Page, name: string, at: { x: number; y: number }) {
  const box = (await page.getByRole("button", { name }).boundingBox())!;
  await page.mouse.move(box.x + box.width * at.x, box.y + box.height * at.y);
  await page.mouse.down({ clickCount: 1 });
  await page.mouse.up({ clickCount: 1 });
  await page.waitForTimeout(150);
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.up({ clickCount: 2 });
}

test("a double click on Tell the next task does not dismiss the message at once", async ({ page }) => {
  await open(page, `/w/${WS}/inbox`);
  await page.getByText("2 done").click();
  await page.getByRole("button", { name: /^Message from shared-lib, read/ }).click();
  await twice(page, "Tell the next task", { x: 0.8, y: 0.8 });
  await page.waitForTimeout(400);
  const all = (await invoke(page, "message_list", { workspaceId: WS })) as { text: string; state: string }[];
  expect(all.find((m) => m.text.startsWith("Money.format"))?.state).toBe("waiting");
});

test("a double click sends a message to one running task only", async ({ page }) => {
  // Two tasks of billing-api run at once, as two or three can.
  await page.addInitScript(() => {
    const wait = setInterval(() => {
      const t = (window as unknown as { __TAURI_INTERNALS__?: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
      if (!t?.invoke) return;
      clearInterval(wait);
      const real = t.invoke;
      t.invoke = async (cmd, args) => {
        const answer = await real(cmd, args);
        if (cmd !== "work_now") return answer;
        const work = structuredClone(answer) as { running: { task: { id: string; key: string; status: string } }[] };
        const one = work.running.find((r) => r.task.key === "BIL-32");
        if (one) work.running.push({ ...one, task: { ...one.task, id: "task-33", key: "BIL-33" } });
        return work;
      };
    }, 1);
  });
  await open(page, `/w/${WS}/inbox`);
  await page.getByRole("button", { name: /^Message from shared-lib, waits/ }).click();
  await expect(page.getByRole("button", { name: "Send to BIL-33 now" })).toBeVisible();
  await page.evaluate(() => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const real = t.invoke;
    (window as unknown as { sent: string[] }).sent = [];
    t.invoke = (cmd, args) => {
      if (cmd === "message_send_now") (window as unknown as { sent: string[] }).sent.push((args as { taskId: string }).taskId);
      return real(cmd, args);
    };
  });
  await twice(page, "Send to BIL-32 now", { x: 0.5, y: 0.8 });
  await page.waitForTimeout(500);
  expect(await page.evaluate(() => (window as unknown as { sent: string[] }).sent)).toEqual(["task-32"]);
});

test("the project that is open is seen on a large map", async ({ page }) => {
  await star(page, 20);
  expect(await readBox(page, /^acme-money, draft/)).toBe(true);
});

test("a map of four columns uses the room of a large window", async ({ page }) => {
  await open(page, `/w/${WS}/links`, { width: 1920, height: 1080 });
  await expect(page.getByRole("button", { name: /^billing-api, running/ })).toBeVisible();
  const all = (await invoke(page, "project_list", { workspaceId: WS })) as { project: { id: string; name: string } }[];
  const id = (name: string) => all.find((p) => p.project.name === name)!.project.id;
  await page.getByRole("button", { name: "Add link" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Project", { exact: true }).selectOption(id("docs-site"));
  await dialog.getByLabel("On which project").selectOption(id("web-app"));
  await dialog.getByLabel("What it is about").fill("API pages");
  await dialog.getByRole("button", { name: "Add link" }).click();
  await expect(dialog).toHaveCount(0);
  await page.waitForTimeout(300);
  const map = page.getByRole("region", { name: "Map of the projects" });
  expect(await map.evaluate((m) => m.scrollWidth - m.clientWidth)).toBeLessThanOrEqual(0);
});

test("the note of a link that is chosen comes into view, also when a project has many links", async ({ page }) => {
  await star(page, 20);
  await page.getByRole("button", { name: /^acme-service-3 uses it as a library/ }).click();
  await page.waitForTimeout(400);
  await expect(page.getByLabel("Contract note: @acme/money")).toBeInViewport();
});

test("a long name of what a link is about does not make the screen scroll sideways", async ({ page }) => {
  await open(page, `/w/${WS}/links`);
  await page.getByRole("button", { name: /^web-app calls its API/ }).click();
  await page.getByRole("button", { name: "Change link" }).click();
  await page.getByLabel("What it is about").fill("com.acme.billing.invoices.contracts.InvoiceLineWithCurrency");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByLabel(/^Contract note: com\.acme/)).toBeVisible();
  expect(await cut(page)).toEqual([]);
});
