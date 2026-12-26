/** The Inbox of the browser's stand-in. What is dropped lives only in memory, and every reading finds the same. */
import type {
  Activity,
  DropReview,
  InboxAdded,
  InboxDrop,
  InboxEntry,
  InboxProject,
  ItemEdit,
  LibraryItem,
  OpenDrop,
  Placed,
  Project,
  Proposal,
  ProposalDraft,
  ProposalLook,
  ProposalState,
  Removal,
  TaskDraft,
} from "@/bindings";
import { events } from "@/bindings";
import { folderName } from "@/lib/path";
import { startsProgram } from "@/screens/library/kinds";
import { add, err, handleLibrary, hook, item, lookAt, rule, secret, slug, update, type MockLibrary } from "./library";
import { pushLink, type MockLinks } from "./links";

type Args = Record<string, unknown>;
type Drop = Omit<InboxDrop, "proposals" | "open">;

/** What the stand-in keeps about the Inbox. */
export interface MockInbox {
  drops: Drop[];
  proposals: Proposal[];
  tasks: TaskDraft[];
  /** By wish: the item that was open. */
  wishes: Record<string, string | undefined>;
  /** What is read now, and the way to stop it. */
  reading: Map<string, () => void>;
  /** What a reading does until it is stopped, when it never ends. */
  stuck: Activity | undefined;
  /** How often Claude Code is asked. */
  tries: number;
  seq: number;
}

/** What the readings need to know of the rest. */
export interface Around {
  inbox: MockInbox;
  library: MockLibrary;
  links: MockLinks;
  projects: Project[];
}

const HOUR = 3_600_000;
const quoted: Pick<ProposalDraft, "is_quoted" | "confidence" | "question" | "overlap" | "edits"> = {
  is_quoted: true, confidence: "high", question: "", overlap: null, edits: [],
};

/** What Claude Code makes of any text: the notes of the design. */
function fromNotes({ library, projects }: Around, workspaceId: string, place: string): ProposalDraft[] {
  const project = (name: string) => projects.find((p) => p.name === name && p.workspace_id === workspaceId)?.id;
  const found = (name: string) => library.items.find((i) => i.name === name && i.workspace_id === workspaceId && !i.project_id)?.id;
  const [billing, mobile, money, persistence] = [project("billing-api"), project("mobile"), found("Money and rounding"), found("Persistence")];
  const drafts: ProposalDraft[] = [];
  if (money) {
    drafts.push({
      ...quoted, title: "Money without floats", adds: { adds: "nothing" }, place, excerpt: "all money must be minor units from now on",
      edits: [{ item_id: money, old: "Store money as whole minor units with an ISO 4217 code.", new: "Store money as whole minor units with an ISO 4217 code. Never use a float for an amount, also not in between." }],
      overlap: { item_id: money, why: "It says already that money is stored in minor units, but nothing about floats.", merge: "Tighten the existing line instead of adding a second rule." },
    });
  }
  if (persistence) {
    drafts.push({
      ...quoted, title: "Old migrations stay", adds: { adds: "nothing" }, place, excerpt: "never edit an old migration, add a new one",
      edits: [{ item_id: persistence, old: "Never edit a migration that has already run.", new: "Never edit a migration that is merged, also when it did not run yet." }],
    });
  }
  drafts.push({
    ...quoted, title: "Test after each run", place, excerpt: "after a run stops please run the tests of whatever changed",
    adds: { adds: "item", projects: null, body: hook("Stop", "", "./gradlew test --changed", { timeout_secs: 120, status_message: "Testing changed modules" }) },
  });
  if (billing && mobile) {
    drafts.push(
      {
        ...quoted, title: "mobile consumes invoice.paid", place, confidence: "medium", excerpt: "mobile will consume invoice.paid instead of polling",
        adds: { adds: "link", from_id: billing, to_id: mobile, link: "events", note: "invoice.paid replaces polling for the state of an invoice." },
      },
      {
        ...quoted, title: "Remove GET /v1/invoices", place, confidence: "low", excerpt: "someone needs to delete the old /v1/invoices endpoint in January",
        question: "Is anyone outside the company still calling v1?",
        adds: { adds: "task", project_id: billing, description: "Delete the old endpoint with its tests. Not before 4 January.", done_when: ["GET /v1/invoices returns 410", "The tests of v1 are gone"] },
      },
    );
  }
  return drafts;
}

/** What Claude Code would change in the library itself. */
function fromLibrary({ library }: Around, workspaceId: string): ProposalDraft[] {
  const found = (name: string) => library.items.find((i) => i.name === name && i.workspace_id === workspaceId && !i.project_id);
  const [guide, commits, java, verify] = [found("Acme Platform"), found("Commit messages"), found("Java style"), found("verify")];
  const drafts: ProposalDraft[] = [];
  if (guide && commits) {
    const old = "- Ask before adding a dependency.";
    drafts.push({
      ...quoted, title: "How to write a commit, once", adds: { adds: "nothing" }, place: commits.name, excerpt: "Imperative mood, under 72 characters, task id in the footer.",
      edits: [{ item_id: guide.id, old, new: `${old}\n- Commit messages: imperative mood, under 72 characters, task id in the footer.` }],
      removes: [{ item_id: commits.id, version: commits.version, stays_id: guide.id, stays_text: "text" in guide.body ? guide.body.text : "" }],
      overlap: { item_id: guide.id, why: "Both are read in every session, and the rule is a single line.", merge: "Put the line into the instructions, and remove the rule." },
    });
  }
  if (java) {
    drafts.push({
      ...quoted, title: "Optional in fewer words", adds: { adds: "nothing" }, place: java.name, excerpt: "Prefer Optional as a return type only, never as a field or parameter.",
      edits: [{ item_id: java.id, old: "Prefer Optional as a return type only, never as a field or parameter.", new: "Use Optional only as a return type." }],
    });
  }
  if (guide && verify) {
    drafts.push({
      ...quoted, title: "Which tests verify runs", adds: { adds: "nothing" }, confidence: "low", place: verify.name, excerpt: "Run build, tests and lint, then report only what failed.",
      edits: [{ item_id: verify.id, old: "Run build, tests and lint", new: "Run the build, the narrowest tests that prove the change, and lint" }],
      question: "Is verify meant to run every test?",
      overlap: { item_id: guide.id, why: "The instructions ask for the narrowest test, and this command runs all of them.", merge: "Say the same in both." },
    });
  }
  return drafts;
}

/** The chat about the architecture that waits from the start. */
function fromChat({ library, projects }: Pick<Around, "library" | "projects">, workspaceId: string): ProposalDraft[] {
  const project = (name: string) => projects.find((p) => p.name === name)?.id ?? "";
  const java = library.items.find((i) => i.name === "Java style" && i.workspace_id === workspaceId)?.id ?? "";
  const place = "architecture-chat.txt";
  return [
    {
      ...quoted, title: "Module borders", place, excerpt: "web and mobile must never touch the invoice tables again",
      adds: { adds: "item", projects: [project("web-app"), project("mobile")], body: rule(70, ["src/**"], "Read invoices only through billing-api. Never open its database from here.") },
    },
    {
      ...quoted, title: "Invoices live in billing-api", place, excerpt: "ok, so billing-api owns invoices, done",
      adds: { adds: "decision", projects: [project("billing-api"), project("shared-lib")], why: "Two services changed the same rows, and nobody could say which one was right." },
    },
    {
      ...quoted, title: "Optional in Java", place, confidence: "medium", excerpt: "Optional parameters are fine if they save an overload",
      adds: { adds: "nothing" }, edits: [{ item_id: java, old: "never as a field or parameter", new: "never as a field" }],
      question: "This makes a rule weaker that the team agreed on. Is that meant?",
      overlap: { item_id: java, why: "It forbids Optional as a parameter, and the chat allows it.", merge: "Keep the rule, and take only the parameter out." },
    },
  ];
}

function propose(inbox: MockInbox, dropId: string, drafts: ProposalDraft[], state: ProposalState = "open"): void {
  for (const draft of drafts) {
    inbox.seq += 1;
    inbox.proposals.push({ id: `ip${inbox.seq}`, drop_id: dropId, draft, state, created_at: Date.now(), updated_at: Date.now() });
  }
}

function newDrop(inbox: MockInbox, workspace_id: string, name: string, more: Partial<Drop> = {}): Drop {
  inbox.seq += 1;
  const t = Date.now();
  const made: Drop = { id: `dr${inbox.seq}`, workspace_id, kind: "dropped", name, state: "unread", notes: [], problem: null, created_at: t, updated_at: t, ...more };
  inbox.drops.unshift(made);
  return made;
}

/** An Inbox where something waits, and something is done. */
export function seedInbox(library: MockLibrary, projects: Project[], more: Pick<MockInbox, "stuck" | "tries">): MockInbox {
  const inbox: MockInbox = { drops: [], proposals: [], tasks: [], wishes: {}, reading: new Map(), seq: 0, ...more };
  const [first] = projects;
  if (!first) return inbox;
  const around = { inbox, library, projects };
  const old = Date.now() - 70 * HOUR;
  const done = newDrop(inbox, first.workspace_id, "retro-november.md", { state: "done", created_at: old, updated_at: old });
  propose(inbox, done.id, [{ ...quoted, title: "Commit messages", place: "retro-november.md", excerpt: "please, short commit messages", adds: { adds: "item", projects: null, body: rule(20, [], "Imperative mood, under 72 characters, task id in the footer.") } }], "applied");
  const hourAgo = Date.now() - HOUR;
  const chat = newDrop(inbox, first.workspace_id, "architecture-chat.txt", { state: "to_review", created_at: hourAgo, updated_at: hourAgo });
  propose(inbox, chat.id, fromChat(around, first.workspace_id));
  inbox.tasks.push({
    id: "td1", project_id: projects.find((p) => p.name === "web-app")?.id ?? "", title: "Show who changed an invoice",
    description: "Support asks for it every week.", done_when: ["The invoice page names the person and the time"], created_at: old,
  });
  return inbox;
}

function findDrop({ inbox }: Around, id: unknown): Drop {
  const found = inbox.drops.find((d) => d.id === id);
  if (!found) throw err("not_found", "That drop no longer exists.");
  return found;
}

function findProposal({ inbox }: Around, id: unknown): Proposal {
  const found = inbox.proposals.find((p) => p.id === id);
  if (!found) throw err("not_found", "That proposal no longer exists.");
  if (found.state === "applied") throw err("invalid", "This proposal is applied already.");
  return found;
}

function countsOf({ inbox }: Around, drop: Drop): InboxDrop {
  const own = inbox.proposals.filter((p) => p.drop_id === drop.id);
  return { ...drop, proposals: own.length, open: own.filter((p) => p.state === "open").length };
}

const entryOf = (around: Around, drop: Drop): InboxEntry => ({ dropped: countsOf(around, drop), reading: around.inbox.reading.has(drop.id) });

function edited(items: LibraryItem[], { item_id, old, new: words }: ItemEdit): Placed {
  const it = items.find((i) => i.id === item_id);
  if (!it) throw err("invalid", "An item that it changes is not in the library any more.");
  if (!("text" in it.body)) throw err("invalid", `"${it.name}" has no text that can be changed in parts. Change it in the Library.`);
  if (old && !it.body.text.includes(old)) throw err("invalid", `"${it.name}" does not say "${old.slice(0, 60)}" any more.`);
  const text = old ? it.body.text.replace(old, () => words) : `${it.body.text}\n${words}`;
  return { item_id, name: it.name, used_by: it.used_by, before: it.body, after: { ...it.body, text } };
}

/** An item that goes. The backend also asks whether the one that stays reaches as much. */
function removed(items: LibraryItem[], { item_id, version, stays_id, stays_text }: Removal): Placed {
  const it = items.find((i) => i.id === item_id);
  if (!it) throw err("invalid", "An item that it removes is not in the library any more.");
  if (it.version !== version) throw err("invalid", `"${it.name}" was changed since Claude Code read it, and removing it could lose that.`);
  if (items.some((i) => i.overrides_id === item_id)) throw err("invalid", `A project has its own version of "${it.name}".`);
  const stays = items.find((i) => i.id === stays_id);
  if (!stays) throw err("invalid", `No item that stays reaches the same projects and files as "${it.name}", so something would be lost.`);
  const now = "text" in stays.body ? stays.body.text : "";
  if (!stays_text.split("\n").every((line) => now.includes(line.trim()))) {
    throw err("invalid", `"${stays.name}" does not say any more what it said when Claude Code read it, so "${it.name}" cannot go.`);
  }
  return { item_id, name: it.name, used_by: it.used_by, before: it.body, after: null };
}

function placed({ title, adds, edits, removes = [] }: ProposalDraft, items: LibraryItem[]): Placed[] {
  const changes: Placed[] = [];
  if (adds.adds === "item") {
    const twin = items.find((i) => !i.project_id && i.body.kind === adds.body.kind && slug(i.name) === slug(title));
    if (twin) throw err("invalid", `There is "${twin.name}" (${twin.body.kind}) already. It would be the same file.`);
    changes.push({ item_id: null, name: title, used_by: adds.projects, before: null, after: adds.body });
  }
  return [...changes, ...edits.map((e) => edited(items, e)), ...removes.map((r) => removed(items, r))];
}

/** The items with a change in them. */
function withChange(items: LibraryItem[], id: string, workspaceId: string, { item_id, name, used_by, after }: Placed): LibraryItem[] {
  if (!after) return items.filter((i) => i.id !== item_id);
  if (!item_id) return [...items, item(id, workspaceId, name, after, { used_by })];
  return items.map((i) => (i.id === item_id ? { ...i, body: after, version: i.version + 1 } : i));
}

/** Every proposal, as if the accepted ones before it were in the library, and that library. */
function review(around: Around, drop: Drop): { review: DropReview; items: LibraryItem[] } {
  let items = around.library.items.filter((i) => i.workspace_id === drop.workspace_id);
  const proposals = around.inbox.proposals.filter((p) => p.drop_id === drop.id).map((proposal): ProposalLook => {
    if (proposal.state === "applied") return { proposal, changes: [], problem: null };
    try {
      const changes = placed(proposal.draft, items);
      if (proposal.state === "accepted") {
        for (const change of changes) items = withChange(items, proposal.id, drop.workspace_id, change);
      }
      return { proposal, changes, problem: null };
    } catch (e) {
      return { proposal, changes: [], problem: (e as { message: string }).message };
    }
  });
  const accepted = proposals.filter((l) => l.proposal.state === "accepted");
  return { review: { proposals, stamp: JSON.stringify(accepted.map(({ proposal, changes, problem }) => [proposal.draft, changes, problem])) }, items };
}

const open = (around: Around, drop: Drop): OpenDrop => ({ entry: entryOf(around, drop), review: review(around, drop).review });

/** Says whether something of a drop still waits for the user. */
function settle({ inbox }: Around, drop: Drop): void {
  const waits = inbox.proposals.some((p) => p.drop_id === drop.id && (p.state === "open" || p.state === "accepted"));
  drop.state = waits ? "to_review" : "done";
}

/** The library as it would be with the accepted proposals. Its folders are the real ones. */
const ahead = (around: Around, drop: Drop): MockLibrary => ({
  ...around.library,
  items: [...around.library.items.filter((i) => i.workspace_id !== drop.workspace_id), ...review(around, drop).items],
});

function addDrop({ inbox }: Around, workspaceId: string, typed: string, paths: string[]): InboxAdded {
  const text = typed.trim();
  if (!text && paths.length === 0) throw err("invalid", "There is nothing to read.");
  const setup = !text && paths.length === 1 && paths[0]?.endsWith("setup") ? paths[0] : null;
  if (setup) return { kind: "setup", address: setup };
  const lost = paths.find((p) => p.includes("nowhere"));
  if (lost) throw err("invalid", `There is nothing at ${lost}.`);
  const [path] = paths;
  const name = path ? folderName(path) + (paths.length > 1 ? ` and ${paths.length - 1} more` : "") : (text.split("\n")[0] ?? "").slice(0, 60);
  const notes = secret.test(text) ? ["Something that looks like a secret was taken out of Pasted text."] : [];
  return { kind: "material", drop_id: newDrop(inbox, workspaceId, name.replace(secret, "[removed]"), { notes }).id };
}

/** What the user wants to change in the library. The stand-in changes the item that is open. */
function wish({ inbox, library }: Around, workspaceId: string, words: string, itemId: unknown): Drop {
  const text = words.trim();
  if (!text) throw err("invalid", "Paste a text or add a file first.");
  const made = newDrop(inbox, workspaceId, (text.split("\n")[0] ?? "").slice(0, 60), { kind: "wish" });
  const open = library.items.find((i) => i.id === itemId);
  if (open) inbox.wishes[made.id] = open.id;
  return made;
}

/** One proposal: the open item in fewer words, or nothing. */
function fromWish({ inbox, library }: Around, drop: Drop): ProposalDraft[] {
  const open = library.items.find((i) => i.id === inbox.wishes[drop.id]);
  const old = open && "text" in open.body ? open.body.text : "";
  if (!open || !/shorter/i.test(drop.name) || !old) return [];
  return [{
    ...quoted, title: `${open.name} in fewer words`, adds: { adds: "nothing" }, place: "Pasted text", excerpt: drop.name,
    edits: [{ item_id: open.id, old, new: `${old.split(". ")[0]?.replace(/\.$/, "")}.` }],
  }];
}

/** The entry for the library itself: the one that waits, or a new one. */
function align({ inbox, library }: Around, workspaceId: string): Drop {
  const waiting = inbox.drops.find((d) => d.workspace_id === workspaceId && d.kind === "alignment" && d.state !== "done");
  if (waiting) return waiting;
  if (!library.items.some((i) => i.workspace_id === workspaceId)) throw err("invalid", "The library is still empty.");
  return newDrop(inbox, workspaceId, "Align everything", { kind: "alignment" });
}

function draftsOf(around: Around, drop: Drop): ProposalDraft[] {
  if (drop.kind === "alignment") return fromLibrary(around, drop.workspace_id);
  if (drop.kind === "wish") return fromWish(around, drop);
  return drop.name.startsWith("empty") ? [] : fromNotes(around, drop.workspace_id, drop.name.includes(".") ? drop.name : "Pasted text");
}

/** A reading that takes a moment, with the same events and errors as the backend. */
async function read(around: Around, drop: Drop): Promise<InboxDrop> {
  const { inbox } = around;
  if (inbox.reading.has(drop.id)) throw err("busy", "Claude Code is reading this already.");
  const isEmpty = drop.kind !== "alignment" && drop.state === "done" && !inbox.proposals.some((p) => p.drop_id === drop.id);
  if (drop.state !== "unread" && !isEmpty) throw err("invalid", "This was read already.");
  const cancelled = new Promise<never>((_, reject) => inbox.reading.set(drop.id, () => reject(err("cancelled", "The run was cancelled."))));
  try {
    for (let attempt = 1; attempt <= inbox.tries; attempt += 1) {
      await events.inboxProgress.emit({ drop_id: drop.id, run_id: "planning-run", attempt, activity: inbox.stuck ?? { kind: "thinking" } });
      await Promise.race([cancelled, new Promise((resolve) => !inbox.stuck && setTimeout(resolve, 1200))]);
    }
  } finally {
    inbox.reading.delete(drop.id);
  }
  // The second try works.
  if (drop.name.startsWith("broken") && !drop.problem) {
    drop.problem = "Claude Code is not signed in.";
    throw err("run_failed", drop.problem);
  }
  drop.problem = null;
  const drafts = draftsOf(around, drop);
  const nothing = drop.kind === "wish"
    ? "Claude Code found nothing to change for this. Say it in other words, or open the item and change it by hand. An item is deleted there too."
    : "Claude Code found nothing here that is worth keeping.";
  drop.notes = [...drop.notes.filter((n) => n !== nothing), ...(drafts.length === 0 ? [nothing] : [])];
  propose(inbox, drop.id, drafts);
  settle(around, drop);
  return countsOf(around, drop);
}

function acceptAll(around: Around, drop: Drop): void {
  for (const { id } of around.inbox.proposals.filter((p) => p.drop_id === drop.id && p.state === "open")) {
    // Each one is looked at again, with the ones before it in the library.
    const look = review(around, drop).review.proposals.find((l) => l.proposal.id === id);
    const runs = look?.changes.some(({ before, after }) => [before, after].some((body) => body && startsProgram(body)));
    if (look && !look.problem && !runs) look.proposal.state = "accepted";
  }
}

function edit(proposal: Proposal, next: ProposalDraft): void {
  const title = next.title.trim();
  if (!title) throw err("invalid", "Give it a title.");
  if (next.adds.adds === "decision" && next.adds.projects.length === 0) throw err("invalid", "Choose at least one project.");
  if (next.adds.adds === "link" && next.adds.from_id === next.adds.to_id) throw err("invalid", "A project cannot depend on itself.");
  if (secret.test(JSON.stringify(next))) throw err("invalid", "This looks like it holds a secret. Write ${NAME} instead, and keep the value in your environment.");
  proposal.draft = { ...proposal.draft, title, adds: next.adds, edits: next.edits };
}

function apply(around: Around, drop: Drop, stamp: unknown): void {
  const { review: now } = review(around, drop);
  if (now.stamp !== stamp) throw err("invalid", "Something changed since you looked at this. Look at it again first.");
  const accepted = now.proposals.filter((l) => l.proposal.state === "accepted");
  const wrong = accepted.find((l) => l.problem);
  if (wrong) throw err("invalid", `"${wrong.proposal.draft.title}" cannot be applied: ${wrong.problem} Nothing was changed.`);
  for (const { proposal, changes } of accepted) {
    for (const c of changes) {
      if (!c.after) handleLibrary(around.library, around.projects, "library_delete", { id: c.item_id });
      else if (c.item_id) update(around.library, c.item_id, { body: c.after });
      else add(around.library, item("", drop.workspace_id, c.name, c.after, { used_by: c.used_by }));
    }
    const { adds, title } = proposal.draft;
    if (adds.adds === "task") {
      const { project_id, description, done_when } = adds;
      around.inbox.tasks.push({ id: `td-${proposal.id}`, project_id, title, description, done_when, created_at: Date.now() });
    }
    if (adds.adds === "link") {
      const { from_id, to_id, link: kind, note } = adds;
      pushLink(around.links, { from_id, to_id, kind, title, note, task_ids: [] });
    }
    proposal.state = "applied";
  }
  settle(around, drop);
}

/** The projects as they would be. */
function projectsOf(around: Around, drop: Drop): InboxProject[] {
  const then = ahead(around, drop);
  return around.projects.filter((p) => p.workspace_id === drop.workspace_id).map((p) => ({
    library: lookAt(then, p),
    waiting: lookAt(around.library, p).files.filter((f) => f.changes).length,
  }));
}

/** Drafts of tasks go when a plan that asked for them is approved. */
export function forgetPlanned(inbox: MockInbox, projectId: string, request: string): void {
  const lines = request.split("\n").map((l) => l.trim());
  const own = inbox.tasks.filter((t) => t.project_id === projectId);
  const hasTwin = (t: TaskDraft) => own.some((o) => o.id !== t.id && o.title === t.title);
  const isPlanned = (t: TaskDraft) => lines.includes(t.title) && (!hasTwin(t) || request.includes(t.description));
  inbox.tasks = inbox.tasks.filter((t) => t.project_id !== projectId || !isPlanned(t));
}

/** Answers the `inbox_*` commands. */
export function handleInbox(around: Around, cmd: string, a: Args): unknown {
  const { inbox } = around;
  const drop = () => findDrop(around, a.dropId);
  const dropOf = (p: Proposal) => findDrop(around, p.drop_id);
  switch (cmd) {
    case "inbox_list":
      return inbox.drops.filter((d) => d.workspace_id === a.workspaceId).map((d) => entryOf(around, d));
    case "inbox_add":
      return addDrop(around, String(a.workspaceId), String(a.text), a.paths as string[]);
    case "inbox_wish":
      return entryOf(around, wish(around, String(a.workspaceId), String(a.text), a.itemId));
    case "inbox_align":
      return entryOf(around, align(around, String(a.workspaceId)));
    case "inbox_read":
      return read(around, drop());
    case "inbox_cancel":
      inbox.reading.get(String(a.dropId))?.();
      return null;
    case "inbox_delete":
      inbox.reading.get(drop().id)?.();
      inbox.drops = inbox.drops.filter((d) => d.id !== a.dropId);
      inbox.proposals = inbox.proposals.filter((p) => p.drop_id !== a.dropId);
      return null;
    case "inbox_open":
      return open(around, drop());
    case "inbox_decide": {
      const proposal = findProposal(around, a.proposalId);
      proposal.state = a.decision as ProposalState;
      settle(around, dropOf(proposal));
      return open(around, dropOf(proposal));
    }
    case "inbox_accept_all":
      acceptAll(around, drop());
      return open(around, drop());
    case "inbox_edit": {
      const proposal = findProposal(around, a.proposalId);
      edit(proposal, a.draft as ProposalDraft);
      return open(around, dropOf(proposal));
    }
    case "inbox_projects":
      return projectsOf(around, drop());
    case "inbox_file":
      return handleLibrary(ahead(around, drop()), around.projects, "library_file", a);
    case "inbox_apply":
      apply(around, drop(), a.stamp);
      return open(around, drop());
    case "inbox_task_drafts":
      return inbox.tasks.filter((t) => t.project_id === a.projectId);
    case "inbox_delete_task_draft":
      inbox.tasks = inbox.tasks.filter((t) => t.id !== a.id);
      return null;
    default:
      throw err("internal", `The browser stand-in does not know ${cmd}.`);
  }
}
