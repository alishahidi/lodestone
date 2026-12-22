import { defineConfig, devices } from "@playwright/test";

// Runs against the Vite dev server with the in-memory mock backend.
// Browsers live inside node_modules (PLAYWRIGHT_BROWSERS_PATH=0).
process.env.PLAYWRIGHT_BROWSERS_PATH ??= "0";

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  workers: 4,
  reporter: "list",
  use: {
    baseURL: "http://localhost:5173",
    viewport: { width: 1280, height: 820 },
    ...devices["Desktop Chrome"],
  },
  projects: [{ name: "chromium", use: { viewport: { width: 1280, height: 820 } } }],
  webServer: {
    command: "pnpm dev:mock",
    url: "http://localhost:5173",
    reuseExistingServer: true,
    timeout: 60_000,
  },
});
