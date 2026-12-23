import { expect, it } from "vitest";
import { useDrafts } from "./drafts";

it("keeps the message and the prompt of each task by itself, until the task is over", () => {
  const { write, forget } = useDrafts.getState();
  write("t1", { message: "Also the" });
  write("t1", { prompt: "Round it" });
  write("t2", { message: "Stop" });
  expect(useDrafts.getState().drafts.t1).toEqual({ message: "Also the", prompt: "Round it" });
  write("t1", { message: undefined });
  expect(useDrafts.getState().drafts.t1?.prompt).toBe("Round it");
  forget(["t1", "t9"]);
  const { drafts } = useDrafts.getState();
  expect(drafts).toEqual({ t2: { message: "Stop" } });
  // Nothing to forget is no news for the screens.
  forget(["t9"]);
  expect(useDrafts.getState().drafts).toBe(drafts);
});
