import { expect, it } from "vitest";
import type { Checkpoint } from "@/bindings";
import { aCheckpoint } from "@/test/data";
import { filesAt, labelOf } from "./checkpoints";

it("names a checkpoint after what happened", () => {
  const files = ["src/billing/invoice.py", "src/billing/rate.py", "README.md"];
  expect(labelOf(aCheckpoint("c1", { kind: "start", attempt: 2, files: [] }))).toBe("Start of attempt 2");
  expect(labelOf(aCheckpoint("c2", { files: files.slice(0, 1) }))).toBe("invoice.py");
  expect(labelOf(aCheckpoint("c3", { files }))).toBe("invoice.py and 2 more");
  expect(labelOf(aCheckpoint("c4", { kind: "before", files }))).toBe("Before you went back");
  expect(labelOf(aCheckpoint("c5", { files: [] }))).toBe("Files changed");
});

it("says which files a checkpoint holds, without naming hundreds", () => {
  const created_at = new Date(2026, 1, 3, 9, 5).getTime();
  const files = ["a.py", "b/c.py", "d.py", "e.py", "f.py"];
  const at = (change: Partial<Checkpoint>) => filesAt(aCheckpoint("c1", { created_at, ...change }));
  expect(at({ kind: "start", attempt: 2 })).toBe("The files of 3 Feb, 09:05, when attempt 2 began.");
  expect(at({ kind: "before" })).toBe("The files of 3 Feb, 09:05, just before you went back.");
  expect(at({ files })).toBe("The files of 3 Feb, 09:05, after a step changed a.py, b/c.py and 3 more.");
  expect(at({ files: files.slice(0, 2) })).toBe("The files of 3 Feb, 09:05, after a step changed a.py, b/c.py.");
  expect(at({ files: [] })).toBe("The files of 3 Feb, 09:05, after a step.");
});
