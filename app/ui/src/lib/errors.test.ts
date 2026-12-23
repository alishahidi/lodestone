import { expect, it } from "vitest";
import { mayRetry } from "./errors";

it("tries a query once more, but not for something that is gone", () => {
  const locked = { code: "db", message: "The database is locked.", details: null };
  expect([mayRetry(0, locked), mayRetry(1, locked), mayRetry(0, new Error("no"))]).toEqual([true, false, true]);
  expect(mayRetry(0, { code: "not_found", message: "That project no longer exists.", details: null })).toBe(false);
});
