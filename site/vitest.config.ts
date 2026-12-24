import { defineConfig } from "vitest/config";

export default defineConfig({
  test: { include: ["tests/{unit,sync,install}/**/*.test.ts"] },
  server: { fs: { allow: [".."] } },
});
