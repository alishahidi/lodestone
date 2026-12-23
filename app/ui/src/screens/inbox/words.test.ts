import { expect, it } from "vitest";
import type { Addition, LibraryItem, ProposalDraft, ProposalLook } from "@/bindings";
import { filePath, startsProgram } from "@/screens/library/kinds";
import { kindOf, linesOf, stateOf, whereOf } from "./words";

const names = { a: "billing-api", b: "mobile" };
const draft = (adds: Addition, more: Partial<ProposalDraft> = {}): ProposalDraft => ({
  title: "Tests", adds, edits: [], excerpt: "x", place: "notes.md", is_quoted: true, confidence: "high", question: "", overlap: null, ...more,
});
const look = (d: ProposalDraft, more: Partial<ProposalLook> = {}): ProposalLook => ({
  proposal: { id: "p", drop_id: "d", draft: d, state: "open", created_at: 0, updated_at: 0 }, changes: [], problem: null, ...more,
});
const hook: Addition = {
  adds: "item", projects: ["a", "b"],
  body: { kind: "hook", event: "Stop", matcher: "", command: "make test", timeout_secs: null, status_message: "", known_failures: "", files: [] },
};
const link: Addition = { adds: "link", from_id: "a", to_id: "b", link: "events", note: "invoice.paid" };
const java = { id: "j", name: "Java style" } as LibraryItem;

it("says where a proposal goes", () => {
  expect(whereOf(draft(hook), names, [])).toBe("Library, a new hook for billing-api and mobile, after the agent stops");
  expect(whereOf(draft(link), names, [])).toBe("Link from billing-api to mobile");
  expect(whereOf(draft({ adds: "decision", projects: ["a", "gone"], why: "" }), names, [])).toBe("Decisions of billing-api and a project that is gone");
  const edits = [{ item_id: "j", old: "a", new: "b" }, { item_id: "j", old: "c", new: "" }, { item_id: "x", old: "", new: "d" }];
  expect(whereOf(draft({ adds: "nothing" }, { edits }), names, [java])).toBe('Library, changes "Java style" and "an item that is gone"');
  expect(kindOf(draft(link))).toBe("project link");
});

it("shows what a proposal was meant to do when it does not fit", () => {
  const edits = [{ item_id: "j", old: "one\ntwo", new: "" }, { item_id: "j", old: "", new: "three" }];
  expect(linesOf(look(draft({ adds: "nothing" }, { edits }), { problem: "gone" }), names)).toEqual(["@@ change @@", "-one", "-two", "@@ change @@", "+three"]);
  expect(linesOf(look(draft(link)), names)).toEqual(["@@ project link @@", "+mobile gets the events of billing-api", "+invoice.paid"]);
});

it("has a word for each state", () => {
  const overlap = { item_id: "j", why: "", merge: "" };
  const of = (state: ProposalLook["proposal"]["state"], problem: string | null = null, more = {}) => {
    const one = look(draft(link, more), { problem });
    return stateOf({ ...one, proposal: { ...one.proposal, state } }).word;
  };
  expect([of("open"), of("open", null, { overlap }), of("open", "no"), of("accepted"), of("accepted", "no"), of("rejected", "no"), of("applied")]).toEqual([
    "not reviewed", "overlaps", "does not fit", "accepted", "accepted, does not fit", "rejected", "applied",
  ]);
});

it("knows the file of an item, and what starts a program", () => {
  expect(filePath("Java style", { kind: "rule", paths: [], priority: 1, text: "x" })).toBe(".claude/rules/java-style.md");
  expect(filePath("db", { kind: "skill", description: "", tags: ["db"], text: "" })).toContain("only for db tasks");
  expect(startsProgram({ kind: "mcp_server", server: { type: "http", url: "x", headers: {} } })).toBe(false);
  expect(startsProgram({ kind: "mcp_server", server: { type: "stdio", command: "npx", args: [], env: {} } })).toBe(true);
});
