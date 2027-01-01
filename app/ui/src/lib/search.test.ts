import { expect, it } from "vitest";
import { search } from "./search";

const items = ["New workspace task", "BIL-32 Add idempotency keys", "billing-api", "Résumé parser", "Add project"].map((label, i) => ({ label, kind: i === 1 ? "task" : "page" }));
const found = (typed: string) => search(items, typed).map((i) => i.label);

it("finds every word, wherever it stands, and also what something is", () => {
  expect(found("")).toHaveLength(5);
  expect(found("keys add")).toEqual(["BIL-32 Add idempotency keys"]);
  expect(found("task")).toEqual(["New workspace task", "BIL-32 Add idempotency keys"]);
  expect(found("RESUME")).toEqual(["Résumé parser"]);
  expect(found("nothing like it")).toEqual([]);
});

it("puts what starts with the text first", () => {
  expect(found("add")).toEqual(["Add project", "BIL-32 Add idempotency keys"]);
  expect(found("bil")).toEqual(["BIL-32 Add idempotency keys", "billing-api"]);
  expect(found("(")).toEqual([]);
});

it("is quick with many tasks", () => {
  const many = Array.from({ length: 20_000 }, (_, i) => ({ label: `ACM-${i} Change number ${i}`, kind: "task" }));
  const began = performance.now();
  expect(search(many, "change 19999")).toHaveLength(1);
  expect(performance.now() - began).toBeLessThan(1000);
});

it("finds something by the words in it, behind what is called so", () => {
  const items = [{ label: "How rates work", kind: "talk", words: "They come from the queue" }, { label: "Queue", kind: "document" }];
  expect(search(items, "queue").map((i) => i.label)).toEqual(["Queue", "How rates work"]);
  expect(search(items, "rates queue").map((i) => i.label)).toEqual(["How rates work"]);
  expect(search(items, "nothing")).toEqual([]);
});
