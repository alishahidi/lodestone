import { defineConfig } from "@playwright/test";

const widths = { phone: [390, 844], tablet: [768, 1024], laptop: [1280, 800], desk: [1920, 1080] } as const;

/** The pages are built and served by tests/support: each state of the site stands at an address of its own. */
export default defineConfig({
  testDir: "tests/browser",
  outputDir: "test-results",
  fullyParallel: true,
  forbidOnly: Boolean(process.env["CI"]),
  retries: process.env["CI"] ? 1 : 0,
  workers: process.env["CI"] ? 2 : 6,
  timeout: 30_000,
  reporter: process.env["CI"] ? "github" : "line",
  webServer: { command: "node tests/support/serve.ts", url: "http://localhost:4331/", reuseExistingServer: false },
  projects: [
    ...Object.entries(widths).map(([name, [width, height]]) => ({
      name,
      use: { browserName: "chromium" as const, viewport: { width, height } },
    })),
    // What moves is drawn by scripts, so it is looked at in another browser too.
    {
      name: "firefox",
      testMatch: "motion.spec.ts",
      use: { browserName: "firefox" as const, viewport: { width: 1280, height: 800 } },
    },
  ],
});
