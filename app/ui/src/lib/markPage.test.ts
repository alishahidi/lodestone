import { afterEach, expect, it } from "vitest";
import { markPage, markPlace } from "./markPage";

afterEach(() => {
  window.location.hash = "";
});

it("knows who left the page, and who only chose something else on it", () => {
  window.location.hash = "/p/p1/docs?doc=a.md";
  const [onPage, atPlace] = [markPage(), markPlace()];
  expect([onPage(), atPlace()]).toEqual([true, true]);
  window.location.hash = "/p/p1/docs?doc=b.md";
  expect([onPage(), atPlace()]).toEqual([true, false]);
  window.location.hash = "/p/p1/docs-site";
  expect([onPage(), atPlace()]).toEqual([false, false]);
});
