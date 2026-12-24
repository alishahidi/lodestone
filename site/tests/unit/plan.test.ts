import { describe, expect, it } from "vitest";
import { readPlan } from "../../src/lib/plan";

const address = (env: Record<string, string>) => readPlan(env).address.href;

describe("where the page will stand", () => {
  it("is this computer without a repository", () => {
    expect(readPlan({})).toMatchObject({ repository: null, isPreview: false, outDir: "./dist" });
    expect(address({})).toBe("http://localhost:4321/");
  });

  it("is the folder of the repository on GitHub Pages", () => {
    expect(address({ GITHUB_REPOSITORY: "Acme/Lodestone" })).toBe("https://acme.github.io/Lodestone/");
  });

  it("is the root for a repository named after the owner's site", () => {
    expect(address({ GITHUB_REPOSITORY: "acme/acme.github.io" })).toBe("https://acme.github.io/");
  });

  it.each([
    ["https://acme.github.io/lodestone", "https://acme.github.io/lodestone/"],
    ["https://lodestone.example", "https://lodestone.example/"],
    ["https://lodestone.example/?a=b#c", "https://lodestone.example/"],
  ])("is what GitHub Pages says: %s", (given, expected) => {
    expect(address({ GITHUB_REPOSITORY: "acme/lodestone", SITE_URL: given })).toBe(expected);
  });

  it("refuses a repository that is not owner/name", () => {
    expect(() => readPlan({ GITHUB_REPOSITORY: "acme/lodestone; rm" })).toThrow("must be owner/name");
  });

  it("builds a preview with invented files only for this computer", () => {
    expect(readPlan({ SITE_PREVIEW: "release" })).toMatchObject({ isPreview: true, outDir: "./dist-preview" });
    expect(() => readPlan({ SITE_PREVIEW: "release", SITE_URL: "https://lodestone.example/" })).toThrow(
      "this computer",
    );
  });
});
