// Takes pictures of pages with the Playwright of the project. Lodestone runs it, and reads `result.json`.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const { base, pages, folders, out, patience: PATIENCE } = JSON.parse(process.env.LODESTONE_PICTURES);
const MOST_HEIGHT = 2000;
const sizes = [
  { name: "wide", width: 1280, height: 820, colorScheme: "light" },
  { name: "wide, dark theme", width: 1280, height: 820, colorScheme: "dark" },
  { name: "narrow", width: 390, height: 844, colorScheme: "light" },
];
const result = { missing: null, pictures: [], problems: [] };
const line = (error) => String(error?.message ?? error).split("\n")[0].slice(0, 300);
const isHere = (address) => ["localhost", "127.0.0.1", "[::1]"].includes(new URL(address).hostname);

/** Written after each picture: whatever happens to the next one, those that are there count. */
const keep = () => {
  result.problems = [...new Set(result.problems)].slice(0, 12);
  fs.writeFileSync(path.join(out, "result.json"), JSON.stringify(result));
};

/** What comes of `work`, or an error when it takes too long: a page can keep a browser busy for ever. */
const within = (time, work) => {
  let timer;
  const late = new Promise((_, reject) => (timer = setTimeout(() => reject(new Error("it takes too long")), time)));
  return Promise.race([work, late]).finally(() => clearTimeout(timer));
};

/** Playwright as a folder finds it, with the browsers that are kept inside it, if some are. */
function playwrightOf(folder) {
  const from = createRequire(path.join(folder, "package.json"));
  for (const name of ["playwright", "@playwright/test", "playwright-core"]) {
    let file;
    try {
      file = fs.realpathSync(from.resolve(name));
    } catch {
      continue;
    }
    if (!process.env.PLAYWRIGHT_BROWSERS_PATH) {
      let next = createRequire(file);
      for (const inner of ["playwright", "playwright-core"]) {
        try {
          const found = fs.realpathSync(next.resolve(`${inner}/package.json`));
          next = createRequire(found);
          if (fs.existsSync(path.join(path.dirname(found), ".local-browsers"))) process.env.PLAYWRIGHT_BROWSERS_PATH = "0";
        } catch {
          // This package is the inner one already.
        }
      }
    }
    return createRequire(file)(file);
  }
  return null;
}

/** The first browser that starts: the one of Playwright, or the Chrome of this computer. */
async function browser() {
  let why = "the project has no Playwright";
  for (const folder of folders) {
    const chromium = playwrightOf(folder)?.chromium;
    if (!chromium) continue;
    for (const options of [{}, { channel: "chrome" }]) {
      try {
        return await chromium.launch(options);
      } catch {
        why = "Playwright has no browser here";
      }
    }
  }
  result.missing = why;
  return null;
}

/** Opens a page. A server that says its address can need a moment until it answers. */
async function open(tab, address) {
  const end = Date.now() + PATIENCE;
  for (;;) {
    try {
      return await tab.goto(address, { waitUntil: "load", timeout: PATIENCE });
    } catch (error) {
      if (Date.now() > end || !/ERR_CONNECTION|ERR_EMPTY_RESPONSE/.test(String(error))) throw error;
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
  }
}

async function take(running, page, size) {
  const { width, height, colorScheme } = size;
  const context = await running.newContext({
    viewport: { width, height }, colorScheme, reducedMotion: "reduce", ignoreHTTPSErrors: true, serviceWorkers: "block",
  });
  const picture = async () => {
    const tab = await context.newPage();
    const errors = [];
    tab.on("pageerror", (error) => errors.push(line(error)));
    const answer = await open(tab, new URL(page, base).href);
    // A page that keeps loading, such as one with a stream, is taken as it is then.
    await tab.waitForLoadState("networkidle", { timeout: 3_000 }).catch(() => {});
    if (!isHere(tab.url())) {
      result.problems.push(`${page} leads to another computer, so there is no picture of it.`);
      return null;
    }
    if (answer && answer.status() >= 400) result.problems.push(`${page} answered with ${answer.status()}.`);
    if (errors[0]) result.problems.push(`${page}, ${size.name}: an error in the page: ${errors[0]}`);
    const long = await tab.evaluate(() => document.documentElement.scrollHeight);
    if (long > MOST_HEIGHT) result.problems.push(`${page}, ${size.name}: only the first ${MOST_HEIGHT} of ${long} pixels are there.`);
    return await tab.screenshot({
      type: "jpeg", quality: 85, animations: "disabled", fullPage: true,
      clip: { x: 0, y: 0, width, height: Math.min(Math.max(long, height), MOST_HEIGHT) },
    });
  };
  try {
    return await within(PATIENCE, picture());
  } finally {
    await within(2_000, context.close()).catch(() => {});
  }
}

const running = await browser();
if (running) {
  for (const page of pages) {
    let light = null;
    for (const size of sizes) {
      try {
        const bytes = await take(running, page, size);
        if (!bytes) break;
        // A project without a dark theme looks the same twice.
        if (size.name === "wide") light = bytes;
        else if (light?.equals(bytes)) continue;
        const file = `${result.pictures.length + 1}.jpg`;
        fs.writeFileSync(path.join(out, file), bytes);
        result.pictures.push({ file, name: `${page}, ${size.name}, ${size.width} pixels` });
      } catch (error) {
        result.problems.push(`${page}, ${size.name}: ${line(error)}`);
        break;
      } finally {
        keep();
      }
    }
  }
}
keep();
// Not `running.close()` alone: a page that hangs must not hold it up.
if (running) await within(3_000, running.close()).catch(() => {});
process.exit(0);
