import { expect, test, type Page } from "@playwright/test";
import { barriers, contrast, invoke, open, showTheme, spoil } from "./page";

/** As when the user closes the window. */
async function close(page: Page) {
  const at_work = await invoke(page, "close_work", {});
  await invoke(page, "plugin:event|emit", { event: "close:asked", payload: { at_work } });
}
const question = (page: Page) => page.getByRole("dialog", { name: "Close Lodestone?" });

test("the question can be answered with the keyboard, and the keyboard goes back", async ({ page }) => {
  await open(page, "/w/ws0001/live", { width: 960, height: 600 });
  const message = page.getByRole("textbox", { name: "Message to BIL-32" });
  await message.fill("Use the old name");
  await close(page);
  await expect(question(page)).toContainText("3 tasks are being worked on. Stop them, or stay open?");
  await expect(page.getByRole("button", { name: "Stay open" })).toBeFocused();
  await page.screenshot({ path: test.info().outputPath("dark.png") });
  expect(await contrast(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  await page.keyboard.press("Escape");
  await expect(question(page)).toBeHidden();
  await expect(message).toBeFocused();
  await expect(message).toHaveValue("Use the old name");
});

test("it comes over another dialog, and only it goes with Esc", async ({ page }) => {
  await open(page, "/w/ws0001/overview");
  await page.getByRole("button", { name: "Add project" }).click();
  const below = page.getByRole("dialog", { name: "Add a project" });
  await expect(below).toBeVisible();
  await close(page);
  await expect(page.getByRole("button", { name: "Stay open" })).toBeFocused();
  await expect(async () => {
    await page.keyboard.press("Escape");
    await expect(question(page)).toBeHidden({ timeout: 200 });
  }).toPass();
  await expect(below).toBeVisible();
});

test("everything stops before the window is gone", async ({ page }) => {
  await open(page, "/w/ws0001");
  await showTheme(page, "light");
  await spoil(page, { close_answer: { wait: 500 } });
  await close(page);
  await page.getByRole("button", { name: "Stop and close" }).press("Enter");
  await expect(page.getByRole("dialog", { name: "Closing Lodestone" })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("light.png") });
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Closing Lodestone" })).toBeVisible();
  await expect(page).toHaveURL("about:blank");
});

test("who typed in the Inbox can stay, and finds the words there", async ({ page }) => {
  await open(page, "/w/ws0001/inbox");
  const box = page.getByRole("textbox", { name: "Or paste text" });
  await box.fill("Half a note");
  await invoke(page, "plugin:event|emit", { event: "close:asked", payload: { at_work: { count: 0, what: "" } } });
  // The stand-in has work that runs, so the question is about both after a moment.
  const asked = page.getByRole("dialog", { name: "Close Lodestone?" });
  await expect(asked).toContainText("What you typed in the Inbox is not sent or saved, and is lost when you close.");
  await page.screenshot({ path: test.info().outputPath("words.png") });
  expect(await contrast(page)).toEqual([]);
  await page.getByRole("button", { name: "Stay open" }).click();
  await expect(box).toHaveValue("Half a note");
});
