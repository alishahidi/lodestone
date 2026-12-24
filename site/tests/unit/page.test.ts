import { describe, expect, it } from "vitest";
import { seo } from "../../src/content/seo";
import { installScript } from "../../src/lib/installScript";
import { licenceName } from "../../src/lib/licence";
import { shellWord } from "../../src/lib/shell";
import type { Site } from "../../src/lib/site";
import { asScript, structuredData } from "../../src/lib/structuredData";

describe("what search engines show", () => {
  it("has a title and a description of the right length", () => {
    expect(seo.title.length).toBeLessThan(60);
    expect(seo.description.length).toBeGreaterThanOrEqual(140);
    expect(seo.description.length).toBeLessThanOrEqual(160);
  });

  const before: Site = {
    address: new URL("https://acme.github.io/lodestone/"),
    isPreview: false,
    repository: "acme/lodestone",
    github: "https://github.com/acme/lodestone",
    licence: null,
    release: null,
    script: null,
    showsCommand: true,
  };

  it("names no version, file or licence that does not exist", () => {
    const text = JSON.stringify(structuredData(before));
    expect(text).toContain('"price":0');
    for (const word of ["softwareVersion", "downloadUrl", "license", "aggregateRating"])
      expect(text).not.toContain(word);
  });

  it("names them when they exist", () => {
    const deb = { name: "a.deb", url: "https://files.example/a.deb" };
    const after = {
      ...before,
      licence: "MIT",
      release: { version: "1.0.0", canInstallByScript: false, early: null, files: { deb } },
    };
    expect(JSON.stringify(structuredData(after))).toContain(
      `"license":"MIT","softwareVersion":"1.0.0","downloadUrl":"${deb.url}"`,
    );
  });

  it("cannot end its script element", () => {
    expect(asScript({ a: "</script>" })).toBe('{"a":"\\u003c/script>"}');
  });
});

describe("the licence", () => {
  const mit = "Permission is hereby granted, free of charge, to any person obtaining a copy";

  it("is not named while there is no LICENSE file", () => {
    expect(licenceName([])).toBeNull();
  });

  it("is named by the text of the files", () => {
    expect(licenceName([mit])).toBe("MIT");
    expect(licenceName(["Apache License\n   Version 2.0, January 2004", mit])).toBe("Apache-2.0 or MIT");
  });

  it("ends the build when it is not known", () => {
    expect(() => licenceName(["All rights reserved"])).toThrow("licence.ts");
  });
});

describe("commands", () => {
  it("name a file as one word", () => {
    expect(shellWord("Lodestone_1.0.0_amd64.deb")).toBe("Lodestone_1.0.0_amd64.deb");
    expect(shellWord("a b's.deb")).toBe("'a b'\\''s.deb'");
  });

  it("install.sh knows its repository, or says that there is none", () => {
    expect(installScript("acme/lodestone")).toContain('REPO="${LODESTONE_REPO:-acme/lodestone}"');
    expect(installScript(null)).toContain('REPO="${LODESTONE_REPO:-}"');
  });
});
