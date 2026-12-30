import { expect, it } from "vitest";
import { placeOfLines } from "./code";

it("finds chosen lines again when the file changed around them, and says when they are gone", () => {
  const quote = ["b", "c"];
  expect(placeOfLines(2, quote, ["a", "b", "c"])).toBe(2);
  expect(placeOfLines(2, quote, ["new", "a", "b", "c", "b", "c"])).toBe(3);
  expect(placeOfLines(2, quote, ["a", "b", "other"])).toBeNull();
  expect(placeOfLines(2, [""], ["", "a"])).toBeNull();
});
