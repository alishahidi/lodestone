import { expect, it } from "vitest";
import { suggestWay, taskWay } from "./ways";

it("suggests the way that fits the size of the request", () => {
  expect(suggestWay("Fix the typo in the invoice title")).toBe("quick");
  expect(suggestWay(`Show the due date in the list of invoices. ${"It has the format of the user's country. ".repeat(5)}`)).toBe("normal");
  expect(suggestWay("Rewrite the billing module")).toBe("plan");
  expect(suggestWay("- a\n- b\n- c\n- d\n- e\n- f")).toBe("plan");
  expect([taskWay("quick", false), taskWay("quick", true), taskWay("normal", true)]).toEqual(["quick", "quick_checked", "normal"]);
});
