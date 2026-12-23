import { expect, test, type Page } from "@playwright/test";
import { contrast, showTheme, cut, invoke, open as goTo } from "./page";

// What went wrong in the review of the Inbox, in a real browser: quick clicks, held keys, many proposals and colours.

type Entry = { dropped: { id: string; name: string } };
type Look = { proposal: { id: string; state: string; draft: { title: string } }; problem: string | null };
type Open = { review: { proposals: Look[] } };
const WS = "ws0001";
const open = async (page: Page, route: string, size?: { width: number; height: number }) => {
  await goTo(page, route, size);
  await expect(page.getByText("architecture-chat.txt")).toBeVisible();
};
const drops = async (page: Page) => (await invoke(page, "inbox_list", { workspaceId: WS })) as Entry[];
const chat = async (page: Page) => (await drops(page)).find((e) => e.dropped.name === "architecture-chat.txt")?.dropped.id ?? "";
const states = async (page: Page, id: string) =>
  ((await invoke(page, "inbox_open", { dropId: id })) as Open).review.proposals.map((l) => `${l.proposal.draft.title}: ${l.proposal.state}`);
/** Two clicks at one place, as with a double click. */
const twice = async (page: Page, box: { x: number; y: number; width: number; height: number } | null, gap = 200) => {
  if (!box) throw new Error("it is not on the screen");
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down({ clickCount: 1 });
  await page.mouse.up({ clickCount: 1 });
  await page.waitForTimeout(gap);
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.up({ clickCount: 2 });
};
/** Many proposals, as a long chat gives them. */
const many = (page: Page, n: number) =>
  page.evaluate((count) => {
    const t = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown, o?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const real = t.invoke;
    t.invoke = async (c, a, o) => {
      const got = await real(c, a, o);
      if (c !== "inbox_open") return got;
      const all = got as { review: { proposals: { proposal: { id: string; draft: { title: string } } }[] } };
      const [first] = all.review.proposals;
      if (!first) return got;
      all.review.proposals = Array.from({ length: count }, (_, i) => ({
        ...first, proposal: { ...first.proposal, id: `${first.proposal.id}-${i}`, draft: { ...first.proposal.draft, title: `Rule number ${i + 1}` } },
      }));
      return all;
    };
  }, n);

test("a double click on Accept decides one proposal", async ({ page }) => {
  await open(page, `/w/${WS}/inbox`);
  const id = await chat(page);
  // Two proposals that look alike, as rules from one chat do.
  const all = ((await invoke(page, "inbox_open", { dropId: id })) as Open).review.proposals;
  const [first, second] = all;
  await invoke(page, "inbox_edit", { proposalId: second?.proposal.id, draft: { ...first?.proposal.draft, title: "Second rule never seen" } });
  await page.evaluate((to) => (window.location.hash = to), `/w/${WS}/inbox/${id}`);
  const accept = page.getByRole("button", { name: "Accept", exact: true });
  await expect(page.getByRole("heading", { name: "Module borders" })).toBeVisible();
  await page.waitForTimeout(300);
  await twice(page, await accept.boundingBox(), 250);
  await page.waitForTimeout(500);
  expect((await states(page, id)).filter((s) => s.endsWith("accepted"))).toEqual(["Module borders: accepted"]);
});

test("a double click on Reject decides one proposal", async ({ page }) => {
  await open(page, `/w/${WS}/inbox`);
  const id = await chat(page);
  const [first, second] = ((await invoke(page, "inbox_open", { dropId: id })) as Open).review.proposals;
  await invoke(page, "inbox_edit", { proposalId: second?.proposal.id, draft: { ...first?.proposal.draft, title: "Second rule never seen" } });
  await page.evaluate((to) => (window.location.hash = to), `/w/${WS}/inbox/${id}`);
  const reject = page.getByRole("button", { name: "Reject", exact: true });
  await expect(reject).toBeVisible();
  await page.waitForTimeout(300);
  await twice(page, await reject.boundingBox(), 250);
  await page.waitForTimeout(500);
  expect((await states(page, id)).filter((x) => x.endsWith("rejected"))).toHaveLength(1);
});

test("a double click on 'Apply accepted' writes nothing before its files are seen", async ({ page }) => {
  await open(page, `/w/${WS}/inbox`);
  const id = await chat(page);
  await invoke(page, "inbox_accept_all", { dropId: id });
  await page.evaluate((to) => (window.location.hash = to), `/w/${WS}/inbox/${id}`);
  const apply = page.getByRole("button", { name: "Apply 3 accepted" });
  await expect(apply).toBeVisible();
  await page.waitForTimeout(300);
  await twice(page, await apply.boundingBox(), 250);
  await page.waitForTimeout(900);
  expect((await states(page, id)).filter((s) => s.endsWith("applied"))).toEqual([]);
});

test("holding Enter on Delete does not delete the drop", async ({ page }) => {
  await open(page, `/w/${WS}/inbox`);
  const id = await chat(page);
  await page.evaluate((to) => (window.location.hash = to), `/w/${WS}/inbox/${id}`);
  await page.getByRole("button", { name: "Delete" }).focus();
  await page.keyboard.down("Enter");
  await page.waitForTimeout(500);
  await page.keyboard.down("Enter"); // the key repeats by itself
  await page.keyboard.up("Enter");
  await page.waitForTimeout(400);
  expect((await drops(page)).map((e) => e.dropped.id)).toContain(id);
});

for (const [size, n] of [[{ width: 1280, height: 820 }, 100], [{ width: 640, height: 410 }, 100], [{ width: 1280, height: 820 }, 20], [{ width: 640, height: 410 }, 8]] as const) {
  test(`with ${n} proposals, the one that is chosen can be seen (${size.width})`, async ({ page }) => {
    await open(page, `/w/${WS}/inbox`, size);
    const id = await chat(page);
    await many(page, n);
    const at = Math.ceil(n * 0.8);
    await page.evaluate((to) => (window.location.hash = to), `/w/${WS}/inbox/${id}`);
    await page.getByRole("list", { name: "Proposals" }).getByRole("button").nth(at - 1).click();
    await expect(page.getByRole("heading", { name: `Rule number ${at}`, exact: true })).toHaveCount(1);
    await page.waitForTimeout(300);
    await expect(page.getByRole("heading", { name: `Rule number ${at}`, exact: true })).toBeInViewport();
  });
}

test("in a small window, the proposal that is chosen from three can be seen", async ({ page }) => {
  await open(page, `/w/${WS}/inbox`, { width: 640, height: 410 });
  const id = await chat(page);
  await page.evaluate((to) => (window.location.hash = to), `/w/${WS}/inbox/${id}`);
  await page.getByRole("list", { name: "Proposals" }).getByRole("button").nth(2).click();
  await page.waitForTimeout(300);
  await expect(page.getByRole("heading", { name: "Optional in Java" })).toBeInViewport();
});

for (const theme of ["dark", "light"] as const) {
  test(`every text can be read (${theme})`, async ({ page }) => {
    await open(page, `/w/${WS}/inbox`);
    await page.waitForTimeout(300);
    await showTheme(page, theme);
    const found: string[] = [];
    const look = async (what: string) => {
      await page.mouse.move(1, 1);
      await page.waitForTimeout(300);
      found.push(...(await cut(page)).map((c) => `${what}: ${c}`), ...(await contrast(page)).map((c) => `${what}: ${c}`));
    };
    await look("inbox");
    await page.getByLabel("Or paste text").fill("Notes from Thursday");
    await page.getByRole("button", { name: "Read and propose" }).click();
    await look("reading");
    await expect(page.getByRole("heading", { name: "Money without floats" })).toBeVisible();
    await look("review");
    await page.getByRole("button", { name: /Test after each run/ }).click();
    await look("hook");
    await page.getByRole("button", { name: "Accept", exact: true }).click();
    await page.waitForTimeout(300);
    await page.getByRole("button", { name: "Accept all" }).click();
    // All five, and not the one from before: the app applies only what was seen.
    await page.getByRole("button", { name: "Apply 5 accepted" }).click();
    await expect(page.getByRole("checkbox", { name: "Write into docs-site" })).toBeVisible();
    await look("apply");
    await page.getByRole("button", { name: /Write these files|Take over/ }).click();
    await expect(page.getByRole("heading", { name: /taken over/ })).toBeVisible();
    await look("done");
    expect(found).toEqual([]);
  });
}
