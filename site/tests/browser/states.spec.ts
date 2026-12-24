import { calm, expect, states, test } from "./support";
import type { StateName } from "../support/states";

calm();
test.beforeEach(() => {
  test.skip(test.info().project.name !== "laptop", "What a state shows does not depend on the width.");
});

test("nothing yet: the page promises no file and no repository", async ({ visit }) => {
  const page = await visit("nothing");
  await expect(page.locator("a[href*=github]")).toHaveCount(0);
  await expect(page.getByText("In development, no release yet")).toBeVisible();
  await expect(page.getByRole("heading", { name: "what a first start looks like" })).toBeVisible();
  await expect(page.locator(".install, .source, [data-preview]")).toHaveCount(0);
  await expect(page.getByText("lodestone claude --guard")).toBeVisible();
});

test("a repository without a release: follow it, or build from source", async ({ visit }) => {
  const page = await visit("repository");
  await expect(page.locator(".hero a.cta")).toHaveAttribute("href", "https://github.com/acme/empty");
  await expect(page.locator(".source code")).toContainText("git clone https://github.com/acme/empty lodestone");
  await expect(page.locator(".install")).toHaveCount(0);
  expect(await page.content()).not.toContain("softwareVersion");
});

test("released: every file, and the script with its sums", async ({ visit }) => {
  const page = await visit("released");
  await expect(page.getByText("Version 1.2.0").first()).toBeVisible();
  await expect(page.getByRole("link", { name: "Download the AppImage" })).toHaveAttribute(
    "href",
    "https://files.example/Lodestone_1.2.0_amd64.AppImage",
  );
  await expect(
    page.getByText("curl -fsSL https://raw.githubusercontent.com/acme/lodestone/main/install.sh | sh", { exact: true }),
  ).toBeVisible();
  await expect(page.getByText("In development")).toHaveCount(0);
  // The packages bring the command, and the AppImage does not: the page says so.
  await expect(page.getByText("lodestone claude --guard")).toHaveCount(1);
  await expect(page.getByText("comes with the .deb and .rpm files")).toHaveCount(1);
  expect(await page.content()).toContain('"softwareVersion":"1.2.0"');
});

test("only an alpha: it says so clearly, and offers its files", async ({ visit }) => {
  const page = await visit("alpha");
  await expect(page.locator(".hero")).toContainText("Version 0.1.0-alpha.1, alpha: ready to try, not finished");
  await expect(page.locator("[data-unfinished]")).toContainText("This is an alpha.");
  await expect(page.getByRole("link", { name: "Download the AppImage" })).toHaveAttribute("href", /alpha\.1_amd64/);
  await expect(
    page.getByText("curl -fsSL https://raw.githubusercontent.com/acme/alpha/main/install.sh | sh", { exact: true }),
  ).toBeVisible();
  await expect(page.getByText("In development")).toHaveCount(0);
});

test("released without an AppImage and sums: only the file that is there", async ({ visit }) => {
  const page = await visit("releasedSmall");
  await expect(page.getByRole("link", { name: "Download the .deb" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Download the AppImage" })).toHaveCount(0);
  await expect(page.getByText("install.sh")).toHaveCount(0);
});

test("preview: says that it is one, and is not for search engines", async ({ visit }) => {
  const page = await visit("preview");
  await expect(page.locator("[data-preview]")).toBeVisible();
  await expect(page.locator("meta[name=robots]")).toHaveAttribute("content", "noindex");
});

test("preview: shows nothing at another address", async ({ page }) => {
  await page.route("http://lodestone.example/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    await route.fulfill({ response: await route.fetch({ url: states.preview.address + path.slice(1) }) });
  });
  await page.goto("http://lodestone.example/");
  await expect(page.locator("body")).toHaveText("This preview works only on the computer that built it.");
});

for (const name of Object.keys(states) as StateName[]) {
  test(`${name}: every file of the page is there, wherever it stands`, async ({ page, request, visit }) => {
    const { address } = states[name];
    const asked: string[] = [];
    page.on("response", (response) => {
      if (!response.ok()) asked.push(`${response.status()} ${response.url()}`);
    });
    await visit(name);
    await expect
      .poll(() => page.evaluate(() => [...document.fonts].filter((f) => f.status === "loaded").length))
      .toBeGreaterThan(2);
    const own = await page.evaluate(() =>
      [...document.querySelectorAll("head link[href]:not([rel=canonical])")].map(
        (link) => (link as HTMLLinkElement).href,
      ),
    );
    for (const url of [...own, ...["share.png", "robots.txt", "sitemap.xml"].map((file) => address + file)]) {
      expect(url.startsWith(address), url).toBe(true);
      expect((await request.get(url)).status(), url).toBe(200);
    }
    expect(asked).toEqual([]);
  });

  test(`${name}: a wrong address leads back to the page`, async ({ page }) => {
    const { address } = states[name];
    const answer = await page.goto(`${address}not/here`);
    expect(answer?.status()).toBe(404);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("this page is not here");
    await expect(page.locator("meta[name=robots]")).toHaveAttribute("content", "noindex");
    await expect.poll(() => page.evaluate(() => [...document.fonts].some((f) => f.status === "loaded"))).toBe(true);
    await page.getByRole("link", { name: "Go to the Lodestone page" }).click();
    await expect(page).toHaveURL(address);
  });
}

test("search engines get full addresses and valid data", async ({ request }) => {
  const html = await (await request.get(states.released.address)).text();
  expect(html).toContain('<link rel="canonical" href="https://lodestone.example/">');
  expect(html).toContain('<meta property="og:image" content="https://lodestone.example/share.png">');
  const data = JSON.parse(/<script type="application\/ld\+json">(.*?)<\/script>/s.exec(html)?.[1] ?? "null") as unknown;
  expect(data).toMatchObject({ "@graph": [{ "@type": "WebSite" }, { "@type": "SoftwareApplication" }] });
  const sitemap = await (await request.get(`${states.released.address}sitemap.xml`)).text();
  expect(sitemap).toContain("<loc>https://lodestone.example/</loc>");
});
