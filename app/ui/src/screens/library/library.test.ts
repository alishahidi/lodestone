import { describe, expect, it } from "vitest";
import type { LibraryFileState, LibraryItem, ProjectLibraryState } from "@/bindings";
import { changesOf } from "./FileDiff";
import { emptyBody, itemsIn, kinds, listPath, parseLines, parseList, parsePairs, writePairs } from "./kinds";
import { fileWords, handWords, hasChanges, syncOf } from "./states";

const item = (id: string, change: Partial<LibraryItem> = {}): LibraryItem => ({
  id, workspace_id: "w1", project_id: null, overrides_id: null, name: id, enabled: true, used_by: null,
  body: { kind: "rule", paths: [], priority: 50, text: "Be kind." }, version: 1, created_at: 0, updated_at: 0, ...change,
});
const file = (state: LibraryFileState["state"], change: Partial<LibraryFileState> = {}): LibraryFileState => ({
  path: "CLAUDE.md", state, why: null, changes: false, own_lines: 0, exists: true, added: 0, removed: 0, not_pulled: null, ...change,
});
const project = (change: Partial<ProjectLibraryState>): ProjectLibraryState => ({
  project_id: "p1", name: "api", error: null, applied: true, files: [], notes: [], stamp: "s", uncommitted: [], ignored: [], undo: null, ...change,
});

describe("items", () => {
  it("gives a project its own items, and its version in place of the original", () => {
    const all = [
      item("all"), item("some", { used_by: ["p2"] }), item("off", { enabled: false }),
      item("mine", { project_id: "p1" }), item("theirs", { project_id: "p2" }),
      item("version", { project_id: "p1", overrides_id: "all" }),
    ];
    const ids = (p: string | null) => itemsIn(all, p).map((i) => i.id);
    expect(ids("p1")).toEqual(["off", "mine", "version"]);
    expect(ids("p2")).toEqual(["all", "some", "off", "theirs"]);
    expect(ids(null)).toEqual(["all", "some", "off"]);
  });

  it("has a body for each kind", () => {
    for (const { kind } of kinds) expect(emptyBody(kind).kind).toBe(kind);
  });

  it("reads lists, lines and pairs as they are typed", () => {
    expect(parseList("src/**/*.{ts,tsx}, docs/**,\n lib/** ,")).toEqual(["src/**/*.{ts,tsx}", "docs/**", "lib/**"]);
    expect(parseLines("--url\n\n a b ")).toEqual(["--url", " a b "]);
    expect(parsePairs("URL=http://a?b=c\nEMPTY\n", "=")).toEqual({ URL: "http://a?b=c", EMPTY: "" });
    const headers = { Authorization: "Bearer ${TOKEN}", Accept: "a:b" };
    expect(parsePairs(writePairs(headers, ":"), ":")).toEqual(headers);
  });

  it("names the file of a hook's list like the backend", () => {
    expect(listPath("Test changed modules!")).toBe(".claude/hooks/test-changed-modules-known-failures.txt");
    expect(listPath(" ")).toBe(".claude/hooks/<name>-known-failures.txt");
  });
});

describe("states", () => {
  it("says how a project stands", () => {
    const word = (change: Partial<ProjectLibraryState>) => syncOf(project(change)).word;
    expect(word({ error: "The folder is gone." })).toBe("cannot be read");
    expect(word({})).toBe("nothing to apply");
    expect(word({ files: [file("same")] })).toBe("in sync");
    expect(word({ files: [file("same"), file("by_hand")] })).toBe("out of sync");
    expect(word({ files: [file("new")], applied: false })).toBe("no files there");
    expect(hasChanges(project({ files: [file("new", { changes: true })], error: "Gone." }))).toBe(false);
  });

  it("says what becomes of a file", () => {
    expect(fileWords(file("merged", { own_lines: 2 }))).toBe("merged, 2 lines of yours kept");
    expect(fileWords(file("by_hand"))).toBe("changed by hand, stays");
    expect(fileWords(file("yours"), true)).toBe("replaced");
    expect(fileWords(file("new"), true)).toBe("new file");
  });

  it("says what somebody did by hand", () => {
    expect(handWords(file("by_hand", { added: 2 }))).toBe("2 lines added to CLAUDE.md");
    expect(handWords(file("by_hand", { removed: 1 }))).toBe("1 line removed from CLAUDE.md");
    expect(handWords(file("by_hand", { added: 1, removed: 3 }))).toBe("1 line added, 3 removed in CLAUDE.md");
    expect(handWords(file("by_hand", { exists: false, removed: 3 }))).toBe("CLAUDE.md was deleted");
    expect(handWords(file("by_hand"))).toBe("CLAUDE.md is different");
  });

  it("shows a file that comes or goes as a whole", () => {
    expect(changesOf(null, "a\nb\n")).toEqual(["@@ new file @@", "+a", "+b"]);
    expect(changesOf("a\n", null)).toEqual(["@@ the file is removed @@", "-a"]);
    expect(changesOf(null, null)).toEqual([]);
    expect(changesOf("a", "a")).toEqual([]);
  });
});
