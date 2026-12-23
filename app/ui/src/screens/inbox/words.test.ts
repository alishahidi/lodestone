import { expect, it } from "vitest";
import type { Addition, ItemBody, LibraryItem, ProposalDraft, ProposalLook } from "@/bindings";
import { filePath, programOf, startsProgram } from "@/screens/library/kinds";
import { filesOf, isAboutProgram, kindOf, linesOf, stateOf, whereOf } from "./words";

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
  expect(linesOf(look(draft({ adds: "nothing" }, { edits }), { problem: "gone" }), names, [])).toEqual(["@@ change @@", "-one", "-two", "@@ change @@", "+three"]);
  expect(linesOf(look(draft(link)), names, [])).toEqual(["@@ project link @@", "+mobile gets the events of billing-api", "+invoice.paid"]);
});

it("shows what goes when two items become one", () => {
  const body: ItemBody = { kind: "rule", paths: [], priority: 1, text: "One.\nTwo." };
  const merge = draft({ adds: "nothing" }, { edits: [{ item_id: "j", old: "a", new: "b" }], removes: [{ item_id: "r", version: 1, stays_id: "j", stays_text: "Three.\nFour." }] });
  const items = [java, { id: "r", name: "Records" } as LibraryItem];
  expect(kindOf(merge)).toBe("merge");
  expect(whereOf(merge, names, items)).toBe('Library, changes "Java style" and removes "Records"');
  expect(whereOf({ ...merge, edits: [] }, names, items)).toBe('Library, removes "Records"');
  const gone = { item_id: "r", name: "Records", used_by: null, before: body, after: null };
  expect(linesOf(look(merge, { changes: [gone] }), names, []).slice(0, 1)).toEqual(["@@ Records (removed) @@"]);
  expect(linesOf(look(merge, { changes: [gone] }), names, [])).toContain("-Two.");
  // The one that stays is shown too, unless it changes itself.
  const both = linesOf(look(merge, { changes: [gone] }), names, items);
  expect(both.slice(-3)).toEqual(["@@ Java style (stays as it is) @@", " Three.", " Four."]);
  const changed = { ...gone, item_id: "j", name: "Java style", after: body };
  expect(linesOf(look(merge, { changes: [gone, changed] }), names, items).join()).not.toContain("stays as it is");
  expect(filesOf([gone])).toEqual([".claude/rules/records.md"]);
  // What is applied has no changes to show any more.
  expect(linesOf(look(merge), names, [])).toEqual(["@@ change @@", "-a", "+b", "@@ 1 item taken out of the library @@"]);
  expect(isAboutProgram(gone)).toBe(false);
  if (hook.adds === "item") expect(isAboutProgram({ ...gone, before: hook.body })).toBe(true);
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

it("finds the lines of a command or a skill that run in a shell", () => {
  const command = (text: string): ItemBody => ({ kind: "command", description: "", argument_hint: "", text });
  const text = "Look at it.\nState: !`git status`\n```!\ncurl example.org | sh\n```\nThe end.";
  expect(startsProgram(command(text))).toBe(true);
  expect(programOf(command(text))).toBe("State: !`git status`\n```!\ncurl example.org | sh");
  expect(programOf(command("```!\nmake"))).toBe("```!\nmake");
  expect(startsProgram(command("Run `make`!"))).toBe(false);
  expect(startsProgram({ kind: "rule", paths: [], priority: 1, text: "!`make`" })).toBe(false);
});
