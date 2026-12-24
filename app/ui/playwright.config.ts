import { defineConfig, devices } from "@playwright/test";

// Runs against the Vite dev server with the in-memory mock backend.
// Browsers live inside node_modules (PLAYWRIGHT_BROWSERS_PATH=0).
process.env.PLAYWRIGHT_BROWSERS_PATH ??= "0";

// Two checkouts that are tested at the same time need a port each: a server that runs already is used.
const port = Number(process.env.LODESTONE_UI_PORT ?? 5173);

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  workers: 4,
  reporter: "list",
  use: {
    baseURL: `http://localhost:${port}`,
    viewport: { width: 1280, height: 820 },
    ...devices["Desktop Chrome"],
    // The notice about an early version was seen before. Its own tests begin without this.
    storageState: { cookies: [], origins: [{ origin: `http://localhost:${port}`, localStorage: [{ name: "lodestone.earlySeen", value: "1" }] }] },
  },
  projects: [{ name: "chromium", use: { viewport: { width: 1280, height: 820 } } }],
  webServer: {
    command: `pnpm dev:mock --port ${port}`,
    url: `http://localhost:${port}`,
    reuseExistingServer: true,
    timeout: 60_000,
  },
});
