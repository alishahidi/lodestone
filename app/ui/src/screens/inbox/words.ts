import type { Confidence, LibraryItem, LinkKind, Placed, ProposalDraft, ProposalLook } from "@/bindings";
import type { Status } from "@/components/Status";
import { plural } from "@/lib/format";
import { moments } from "@/screens/library/BodyFields";
import { changesOf } from "@/screens/library/FileDiff";
import { itemText } from "@/screens/library/itemText";
import { filePath, kinds, startsProgram, type Kind } from "@/screens/library/kinds";

/** The names of projects by their ids. */
export type Names = Record<string, string | undefined>;

/** "a", "a and b", "a, b and c". */
function listed(words: string[]): string {
  return words.length < 2 ? (words[0] ?? "") : `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`;
}

/** Projects by their names. One that is gone has none. */
const named = (ids: string[], names: Names) => listed(ids.map((id) => names[id] ?? "a project that is gone")) || "no project";

const kindOne = (kind: Kind) => kinds.find((k) => k.kind === kind)?.one ?? "item";

/** What a proposal is, in one or two words. */
export function kindOf({ adds, removes = [] }: ProposalDraft): string {
  switch (adds.adds) {
    case "item":
      return kindOne(adds.body.kind);
    case "decision":
      return "decision";
    case "task":
      return "task draft";
    case "link":
      return "project link";
    case "nothing":
      return removes.length > 0 ? "merge" : "change";
  }
}

/** How a link is said: "mobile gets the events of billing-api". */
export const linkWords: Record<LinkKind, string> = {
  library: "uses the code of",
  api: "calls the API of",
  events: "gets the events of",
  shared_config: "shares the configuration of",
};

/** Where a proposal goes. `items` is the library now. */
export function whereOf({ adds, edits, removes = [] }: ProposalDraft, names: Names, items: LibraryItem[]): string {
  switch (adds.adds) {
    case "item": {
      const { body } = adds;
      const users = adds.projects ? named(adds.projects, names) : "all projects";
      const when = body.kind === "hook" ? `, ${moments[body.event] ?? `at ${body.event}`}` : "";
      return `Library, a new ${kindOne(body.kind)} for ${users}${when}`;
    }
    case "decision":
      return `Decisions of ${named(adds.projects, names)}`;
    case "task":
      return `${named([adds.project_id], names)}, to be planned`;
    case "link":
      return `Link from ${named([adds.from_id], names)} to ${named([adds.to_id], names)}`;
    case "nothing": {
      const called = (all: { item_id: string }[]) =>
        listed([...new Set(all.map((e) => `"${items.find((i) => i.id === e.item_id)?.name ?? "an item that is gone"}"`))]);
      const parts = [...(edits.length > 0 ? [`changes ${called(edits)}`] : []), ...(removes.length > 0 ? [`removes ${called(removes)}`] : [])];
      return `Library, ${listed(parts)}`;
    }
  }
}

/** The files that a proposal ends up in, or takes away, in the projects that use its items. */
export const filesOf = (changes: Placed[]): string[] =>
  [...new Set(changes.flatMap(({ name, before, after }) => [after ?? before].flatMap((body) => (body ? [filePath(name, body)] : []))))];

/** Whether a change adds, changes or removes something that starts a program. */
export const isAboutProgram = ({ before, after }: Placed): boolean => [before, after].some((body) => body && startsProgram(body));

const signed = (sign: "+" | "-" | " ", text: string) => text.trimEnd().split("\n").map((line) => `${sign}${line}`);
const plus = (text: string) => signed("+", text);

function addedLines({ title, adds }: ProposalDraft, names: Names): string[] {
  switch (adds.adds) {
    case "decision":
      return ["@@ decision @@", ...plus(title), ...(adds.why ? plus(`Why: ${adds.why}`) : [])];
    case "task":
      return ["@@ task draft @@", ...plus(title), ...(adds.description ? plus(adds.description) : []), ...adds.done_when.map((d) => `+Done when: ${d}`)];
    case "link":
      return ["@@ project link @@", `+${named([adds.to_id], names)} ${linkWords[adds.link]} ${named([adds.from_id], names)}`, ...(adds.note ? plus(adds.note) : [])];
    default:
      return [];
  }
}

/** What a proposal does, as lines of a change. One that does not fit, or is applied, shows what it was meant to do. */
export function linesOf({ proposal: { draft }, changes }: ProposalLook, names: Names, items: LibraryItem[]): string[] {
  const own = addedLines(draft, names);
  if (changes.length > 0) {
    // What stands in the place of an item that goes. When it changes itself, that is shown anyway.
    const staying = new Map((draft.removes ?? []).map((r) => [r.stays_id, r.stays_text]));
    for (const { item_id } of changes) if (item_id) staying.delete(item_id);
    for (const [id, text] of staying) {
      own.push(`@@ ${items.find((i) => i.id === id)?.name ?? "an item that is gone"} (stays as it is) @@`, ...signed(" ", text));
    }
    return changes.flatMap(({ name, before, after }) => {
      if (!after) return [`@@ ${name} (removed) @@`, ...(before ? signed("-", itemText(before)) : [])];
      return [
        `@@ ${name}${before ? "" : " (new)"} @@`,
        ...changesOf(before ? itemText(before) : null, itemText(after)).filter((l) => !l.startsWith("@@")),
      ];
    }).concat(own);
  }
  if (draft.adds.adds === "item") own.push(`@@ ${draft.title} (new) @@`, ...plus(itemText(draft.adds.body)));
  for (const { old, new: words } of draft.edits) {
    own.push("@@ change @@", ...(old ? signed("-", old) : []), ...(words ? plus(words) : []));
  }
  const gone = draft.removes?.length ?? 0;
  if (gone > 0) own.push(`@@ ${plural(gone, "item")} taken out of the library @@`);
  return own;
}

/** How sure Claude Code is, as a glyph. */
export const sureness: Record<Confidence, Status> = { high: "done", medium: "ready", low: "needs_human" };

/** How far a proposal is: a glyph and a word. */
export function stateOf({ proposal: { state, draft }, problem }: ProposalLook): { status: Status; word: string } {
  if (state === "rejected") return { status: "skipped", word: "rejected" };
  if (state === "applied") return { status: "done", word: "applied" };
  if (problem) return { status: "failed", word: state === "accepted" ? "accepted, does not fit" : "does not fit" };
  if (state === "accepted") return { status: "done", word: "accepted" };
  return draft.overlap ? { status: "blocked", word: "overlaps" } : { status: "todo", word: "not reviewed" };
}
