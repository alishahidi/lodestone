import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import astro from "eslint-plugin-astro";
import tseslint from "typescript-eslint";

export default defineConfig(
  globalIgnores(["dist/", "dist-preview/", ".tested/", ".astro/", "test-results/"]),
  js.configs.recommended,
  {
    files: ["**/*.ts"],
    extends: [tseslint.configs.strictTypeChecked, tseslint.configs.stylisticTypeChecked],
    languageOptions: { parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname } },
    rules: {
      "@typescript-eslint/restrict-template-expressions": ["error", { allowNumber: true }],
      // tsconfig.json asks for brackets where a name may be missing.
      "@typescript-eslint/dot-notation": ["error", { allowIndexSignaturePropertyAccess: true }],
    },
  },
  // The types in .astro files are checked by "astro check". Astro comes last, because both name a parser.
  { files: ["**/*.astro"], extends: [tseslint.configs.strict] },
  astro.configs.recommended,
  { files: ["**/*.astro"], rules: { "no-undef": "off" } },
);
