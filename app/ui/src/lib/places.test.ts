import { describe, expect, it } from "vitest";
import { isPlace } from "./places";

describe("isPlace", () => {
  it("knows the places that a notification can open", () => {
    const id = "01KD8Q3M5S9V7X2Z4B6N8P0RTY";
    for (const place of [`/p/${id}`, `/p/${id}/plan`, `/p/${id}/board?task=${id}`, `/w/${id}/live`, `/w/${id}/changes/${id}`, "/workspaces", "/settings"]) {
      expect(isPlace(place), place).toBe(true);
    }
  });

  it("refuses everything else", () => {
    for (const other of ["", "/", "//acme.example", "https://acme.example", "/p/a/../b", "/p/a/settings", "/p/a?x=1", "/p/a/board?task=b&x=1", "/p/a\n", "/w/a", "/setup", "javascript:alert(1)"]) {
      expect(isPlace(other), other).toBe(false);
    }
  });
});
