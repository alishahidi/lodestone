import { expect, test } from "@playwright/test";
import { barriers, cut, invoke, open, spoil } from "./page";

test("documents are found, checked, edited and saved", async ({ page }) => {
  await open(page, "/p/pr0004/docs");
  await page.getByRole("searchbox", { name: "Find a document" }).fill("invoices");
  await page.getByRole("button", { name: /Invoices API/ }).click();
  const doc = page.getByRole("article", { name: "docs/api/invoices.md" });
  await expect(doc.getByRole("list", { name: "Look at this" })).toContainText("The link to errors.md leads nowhere.");
  await doc.getByText("Edit", { exact: true }).click();
  await doc.getByRole("textbox").fill("# Invoices API\n\nAll is well.\n");
  await expect(doc.getByRole("region", { name: "Preview" })).toContainText("All is well.");
  await expect(doc.getByRole("list", { name: "Look at this" })).toHaveCount(0);
  // Somebody else saves the same file: nothing is lost on either side.
  const theirs = (await invoke(page, "doc_read", { projectId: "pr0004", path: "docs/api/invoices.md" })) as { stamp: string };
  await invoke(page, "doc_save", { projectId: "pr0004", path: "docs/api/invoices.md", text: "# Theirs\n", stamp: theirs.stamp });
  await doc.getByRole("button", { name: "Save", exact: true }).click();
  await expect(doc.getByRole("alert")).toHaveText("Somebody changed this file since you began. Your words are still here.");
  // Another document and back: the words are still there.
  await page.getByRole("searchbox", { name: "Find a document" }).fill("");
  await page.getByRole("button", { name: /^Billing/ }).click();
  await expect(page.getByRole("article", { name: "README.md" })).toBeVisible();
  await page.getByRole("button", { name: /Invoices API/ }).click();
  await expect(doc.getByRole("textbox")).toHaveValue(/All is well/);
  expect(await cut(page)).toEqual([]);
  expect(await barriers(page)).toEqual([]);
  await doc.getByRole("button", { name: "Save mine", exact: true }).click();
  await doc.getByRole("button", { name: "Save mine over it now" }).click();
  await expect(doc.getByRole("alert")).toHaveCount(0);
  const saved = (await invoke(page, "doc_read", { projectId: "pr0004", path: "docs/api/invoices.md" })) as { text: string };
  expect(saved.text).toContain("All is well.");
});

test("words that are typed while a document is saved stay", async ({ page }) => {
  await open(page, "/p/pr0004/docs?doc=README.md");
  const doc = page.getByRole("article", { name: "README.md" });
  await doc.getByText("Edit", { exact: true }).click();
  const text = doc.getByRole("textbox");
  await text.fill("# Billing\n");
  await spoil(page, { doc_save: { wait: 1000 } });
  await doc.getByRole("button", { name: "Save", exact: true }).click();
  await text.fill("# Billing\n\nMore words.\n");
  await expect.poll(async () => ((await invoke(page, "doc_read", { projectId: "pr0004", path: "README.md" })) as { text: string }).text, { timeout: 10_000 }).toBe("# Billing\n");
  await page.waitForTimeout(500);
  await expect(text).toHaveValue(/More words/);
  await doc.getByRole("button", { name: "Save", exact: true }).click();
  await expect.poll(async () => ((await invoke(page, "doc_read", { projectId: "pr0004", path: "README.md" })) as { text: string }).text, { timeout: 10_000 }).toContain("More words");
});

test("several documents are made by one layout, or written by Claude Code", async ({ page }) => {
  await open(page, "/p/pr0004/docs");
  await page.getByRole("button", { name: "New documents" }).click();
  await page.getByRole("textbox", { name: "Titles" }).fill("How to pay\nHow to give money back");
  await page.getByRole("button", { name: "Make 2 empty documents" }).click();
  await expect(page.getByRole("article", { name: "docs/guides/how-to-pay.md" })).toContainText("places are not filled in");
  await expect(page.getByRole("button", { name: /How to give money back/ })).toBeVisible();
  await page.getByRole("button", { name: "New documents" }).click();
  await page.getByRole("textbox", { name: "Titles" }).fill("How to refund");
  await page.getByRole("button", { name: "Let Claude Code write it" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Trust and run" }).click();
  await expect(page).toHaveURL(/task=/);
});

test("a document leaves as a web page, and only it is on paper", async ({ page }) => {
  await open(page, "/p/pr0004/docs?doc=docs/guides/run-it.md");
  await page.getByRole("button", { name: "Save as web page" }).click();
  await expect(page.getByText("Saved as /home/ada/Downloads/run-it.html")).toBeVisible();
  await page.getByRole("button", { name: "PDF or print" }).click();
  const paper = page.locator("body > .paper");
  await expect(paper).toBeHidden();
  await page.emulateMedia({ media: "print" });
  await expect(paper.getByRole("cell", { name: "The API" , includeHidden: true })).toBeVisible();
  await expect(page.locator("#root")).toBeHidden();
});

test("a layout becomes the project's own, and is the first to choose", async ({ page }) => {
  await open(page, "/p/pr0004/docs");
  await page.getByRole("button", { name: "New documents" }).click();
  await page.getByRole("button", { name: "Make this layout your own" }).click();
  await expect(page.getByRole("article", { name: ".lodestone/layouts/guide.md" })).toBeVisible();
  await page.getByRole("button", { name: "New documents" }).click();
  await expect(page.getByText("A layout of this project.")).toBeVisible();
});
