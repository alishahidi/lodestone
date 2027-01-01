import { expect, it } from "vitest";
import { sampleLarge, sampleSmall } from "./ways.sample";
import { suggestWay } from "./ways";

const share = (messages: string[], isRight: (way: string) => boolean) => messages.filter((m) => isRight(suggestWay(m))).length;

// The numbers are what the rules reached at the first count. They may only grow.
it("guesses the size of messages that the rules were not made for", () => {
  expect(share(sampleLarge, (way) => way === "plan"), "large ones").toBeGreaterThanOrEqual(11);
  expect(share(sampleSmall, (way) => way !== "plan"), "small ones").toBeGreaterThanOrEqual(30);
});
