import { describe, expect, it } from "vitest";
import { folderName, shortPath } from "./path";

describe("shortPath", () => {
  it("shortens only the user's own home folder", () => {
    expect(shortPath("/home/you/code/acme", "/home/you")).toBe("~/code/acme");
    expect(shortPath("/home/you", "/home/you/")).toBe("~");
    expect(shortPath("/home/younger/code", "/home/you")).toBe("/home/younger/code");
    expect(shortPath("C:\\Users\\you\\code", "C:\\Users\\you")).toBe("~\\code");
    expect(shortPath("/srv/acme", null)).toBe("/srv/acme");
  });
});

describe("folderName", () => {
  it("takes the last segment on every OS", () => {
    expect(folderName("/home/you/code/billing-api/")).toBe("billing-api");
    expect(folderName("C:\\code\\web-app")).toBe("web-app");
  });
});
