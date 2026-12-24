import { defineConfig } from "astro/config";
import { readPlan } from "./src/lib/plan.ts";

const plan = readPlan(process.env);

export default defineConfig({
  site: plan.address.origin,
  base: plan.address.pathname,
  outDir: plan.outDir,
  // Each kind of build keeps its own cache, so that several can run side by side.
  cacheDir: `./node_modules/.astro/${plan.outDir.replace(/\W+/g, "-")}`,
  // Spaces between words and elements stay as they are written.
  compressHTML: true,
  // One page: its styles come with it, and the browser waits for nothing else before it draws.
  build: { inlineStylesheets: "always" },
  devToolbar: { enabled: false },
  vite: {
    // The logo and the colours are read from the app, which is beside this folder.
    server: { fs: { allow: [".."] } },
  },
});
