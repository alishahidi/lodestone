import { beforeEach, expect, it } from "vitest";
import type { ItemBody } from "@/bindings";
import { useChangeStore } from "./changes";
import { useDocEdits } from "./docEdits";
import { useLibraryDrafts, type ItemDraft } from "./library";
import { useLinkNotes } from "./links";

beforeEach(() => localStorage.clear());

const stored = () => Object.values({ ...localStorage }).join("\n");

it("keeps what was typed and not saved when the window is closed", () => {
  useDocEdits.getState().setEdit("p1", "docs/a.md", { text: "Half a document", stamp: "1" });
  useLinkNotes.getState().write("l1", "Half a note");
  useChangeStore.getState().write("new-w1", { request: "Half a workspace task", picked: {} });
  useChangeStore.getState().setWish("c1", "Half a wish");
  const rule: ItemBody = { kind: "rule", paths: [], priority: 0, text: "Half a rule" };
  useLibraryDrafts.getState().write("w1:new-rule", { name: "a", usedBy: null, body: rule, itemId: null, version: 0 });
  for (const words of ["Half a document", "Half a note", "Half a workspace task", "Half a wish", "Half a rule"]) expect(stored()).toContain(words);
});

it("never writes a draft to the disk that has fields for keys", () => {
  const body = { kind: "mcp_server", server: { type: "stdio", command: "x", args: [], env: { TOKEN: "not-for-the-disk" } } } as unknown as ItemBody;
  const draft: ItemDraft = { name: "a", usedBy: null, body, itemId: null, version: 0 };
  useLibraryDrafts.getState().write("w1:new-mcp_server", draft);
  expect(useLibraryDrafts.getState().drafts["w1:new-mcp_server"]).toBe(draft);
  expect(stored()).not.toContain("not-for-the-disk");
});
