import { expect, it } from "vitest";
import { aCheckpoint } from "@/test/data";
import { labelOf } from "./checkpoints";

it("names a checkpoint after what happened", () => {
  const files = ["src/billing/invoice.py", "src/billing/rate.py", "README.md"];
  expect(labelOf(aCheckpoint("c1", { kind: "start", attempt: 2, files: [] }))).toBe("Start of attempt 2");
  expect(labelOf(aCheckpoint("c2", { files: files.slice(0, 1) }))).toBe("invoice.py");
  expect(labelOf(aCheckpoint("c3", { files }))).toBe("invoice.py and 2 more");
  expect(labelOf(aCheckpoint("c4", { kind: "before", files }))).toBe("Before you went back");
  expect(labelOf(aCheckpoint("c5", { files: [] }))).toBe("Files changed");
});
