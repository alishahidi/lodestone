/** The branches of the projects in the browser's stand-in. Nothing here is git: a merge only notes that it happened. */
import type { BranchChoice, BranchIdea, BranchRow, Finish, GitWords, Milestone, Project, PullDraft, Pulled, PullState, Task } from "@/bindings";
import { isOver } from "@/lib/tasks";
import { err } from "./library";

type Args = Record<string, unknown>;

export interface Known extends Omit<BranchChoice, "is_new"> {
  is_users: boolean;
  merged?: boolean;
  gone?: boolean;
  pr_url?: string;
  pr_state?: PullState;
  /** It is checked out in the folder. */
  here?: boolean;
  /** Only the remote has it. */
  is_remote?: boolean;
  /** The last merge into it, while it can be undone. */
  merged_into?: string;
}

/** The branch in the folder of a project. */
export const hereOf = (known: Known[]) => known.find((k) => k.here)?.name ?? "feat/login";

/** Checks out a branch in the folder, and makes it when it is not there. */
export function switchTo(all: MockBranches, projectId: string, name: string, base?: string) {
  const known = knownBranches(all, projectId);
  const here = hereOf(known);
  if (!known.some((k) => k.name === name && !k.gone)) known.push({ name, base: base ?? here, finish: "merge", is_users: false });
  for (const k of known) Object.assign(k, { here: k.name === name, ...(k.name === name && { is_remote: false }) });
}

/** What the stand-in keeps about branches, by project. */
export type MockBranches = Map<string, Known[]>;

const shared = ["main", "develop"];
const HOUR = 3_600_000;

/** The branches that the user has in every project. */
const users = (): Known[] => [...["main", "develop", "feat/login"].map((name): Known => ({ name, base: "main", finish: "keep", is_users: true })), { name: "feat/tax", base: "main", finish: "keep", is_users: true, is_remote: true }];

export function knownBranches(all: MockBranches, projectId: string): Known[] {
  const known = all.get(projectId) ?? users();
  all.set(projectId, known);
  return known;
}

/** The branch of new work, noted: the chosen one, or the one in the folder. */
export function takeBranch(all: MockBranches, project: Project, request: string, taken: string[], chosen?: BranchChoice | null): string {
  const known = knownBranches(all, project.id);
  const { is_new, ...choice } = chosen ?? suggest(known, project, request, taken).choice;
  const there = known.find((k) => k.name === choice.name && !k.gone);
  if (is_new && there) throw err("git", `There is a branch ${choice.name} already.`);
  if (there) Object.assign(there, { merged: false });
  else known.push({ ...choice, is_users: false });
  return choice.name;
}

function suggest(known: Known[], project: Project, request: string, taken: string[]): BranchIdea {
  const { base, ...rest } = project.settings.branches ?? {};
  const pattern = rest.pattern ?? "{type}/{name}";
  const finish = rest.finish ?? "merge";
  const words = request.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
  const type = words.includes("fix") ? "fix" : words.includes("test") ? "test" : "feat";
  const own = words.filter((w) => !["a", "the", "fix", "add", "to"].includes(w)).slice(0, 5).join("-") || "work";
  const first = pattern.replaceAll("{type}", type).replaceAll("{name}", own).replaceAll("{key}", `${project.key_prefix}-99`);
  const there = known.filter((k) => !k.gone);
  const isTaken = (name: string) => taken.includes(name) || known.some((k) => k.name === name);
  let name = first;
  for (let n = 2; isTaken(name); n += 1) name = `${first}-${n}`;
  const isRemote = (n: string) => Boolean(there.find((k) => k.name === n)?.is_remote);
  const names = [...new Set([...there.map((k) => k.name), ...taken.filter((t) => !known.some((k) => k.name === t))])];
  return {
    choice: { name: hereOf(known), base: hereOf(known), finish, is_new: false },
    new: { name, base: base ?? "main", finish, is_new: true },
    options: names.map((n) => ({ name: n, tasks: taken.filter((t) => t === n).length, why_not: null, is_remote: isRemote(n) })),
  };
}

interface Board {
  milestones: Milestone[];
  tasks: Task[];
}

function rowsOf(known: Known[], board: Board, now: number): BranchRow[] {
  const nameOf = (t: Task) => board.milestones.find((m) => m.id === t.milestone_id)?.branch ?? "lodestone/tasks";
  const names = [...new Set([...board.tasks.map(nameOf), ...known.map((k) => k.name)])];
  return names
    .filter((name) => !known.find((k) => k.name === name)?.gone)
    .map((name): BranchRow => {
      const about = known.find((k) => k.name === name);
      const tasks = board.tasks.filter((t) => nameOf(t) === name);
      const isUsers = about?.is_users ?? false;
      const done = tasks.filter((t) => t.status === "done").length;
      const hasBase = !isUsers || tasks.length > 0;
      return {
        name,
        base: hasBase ? (about?.base ?? "main") : null,
        is_ours: !isUsers,
        is_current: name === hereOf(known),
        is_shared: shared.includes(name),
        changed_at: Math.max(now - 48 * HOUR, ...tasks.map((t) => t.updated_at)),
        ahead: hasBase ? (about?.merged ? 0 : done) : null,
        behind: hasBase ? 0 : null,
        is_merged: Boolean(about?.merged) || about?.pr_state === "merged",
        tasks: tasks.map(({ id, key, title, status }) => ({ id, key, title, status })),
        pr_url: about?.pr_url ?? null,
        pr_state: about?.pr_state ?? null,
        unpushed: about?.is_remote || !isUsers ? null : about?.merged_into ? 1 : 0,
        incoming: about?.is_remote || !isUsers ? null : 0,
        undoable_merge: about?.merged_into ?? null,
        is_remote: Boolean(about?.is_remote),
      };
    });
}

/** Answers the commands about branches. */
export function handleBranches(all: MockBranches, project: Project, board: Board, cmd: string, a: Args): unknown {
  const known = knownBranches(all, project.id);
  const rows = () => rowsOf(known, board, Date.now());
  const taken = board.tasks.map((t) => board.milestones.find((m) => m.id === t.milestone_id)?.branch ?? "lodestone/tasks");
  const name = String(a.name);
  /** What is known of the branch. One from before is noted now. */
  const own = (): Known => {
    const row = rows().find((r) => r.name === name);
    if (!row) throw err("invalid", `There is no branch ${name} any more.`);
    const there = known.find((k) => k.name === name);
    if (there) return there;
    const made: Known = { name, base: row.base ?? "main", finish: "merge", is_users: false };
    known.push(made);
    return made;
  };
  const requireQuiet = () => {
    const busy = rows().find((r) => r.name === name)?.tasks.find((t) => t.status === "in_progress" || t.status === "verifying");
    if (busy) throw err("invalid", `${busy.key} is still being worked on in ${name}. Wait until it is done.`);
  };
  switch (cmd) {
    case "branch_suggest":
      return suggest(known, project, String(a.request), taken);
    case "branch_name":
      return `${suggest(known, project, String(a.request), taken).new.name}-named`;
    case "branch_list":
      return rows().sort((x, y) => Number(y.is_ours) - Number(x.is_ours));
    case "branch_news":
      if (!project.trusted_at) throw err("invalid", "Lodestone needs your trust in this project first: its own git hooks may run.");
      return null;
    case "branch_rename": {
      const to = String(a.to);
      if (rows().some((r) => r.name === to)) throw err("git", `There is a branch ${to} already.`);
      if (shared.includes(name)) throw err("invalid", `Your team shares ${name}, so it keeps its name.`);
      if (rows().find((r) => r.name === name)?.tasks.length) throw err("invalid", `Tasks have their work on ${name}, so it keeps its name.`);
      own().name = to;
      return null;
    }
    case "branch_create":
      takeBranch(all, project, "", taken, { name, base: String(a.base), finish: a.finish as Finish, is_new: true });
      return null;
    case "branch_merge":
      requireQuiet();
      own().merged = true;
      return null;
    case "branch_delete": {
      requireQuiet();
      const row = rows().find((r) => r.name === name);
      if (!row?.is_ours) throw err("invalid", `Lodestone did not make ${name}, so it does not delete it.`);
      const open = row.tasks.find((t) => !isOver(t));
      if (open) throw err("invalid", `${open.key} is not over and needs this branch. Finish or skip it first.`);
      own().gone = true;
      return null;
    }
    case "branch_pull_draft": {
      const done = rows().find((r) => r.name === name)?.tasks.filter((t) => t.status === "done") ?? [];
      return {
        title: done.length === 1 ? done[0]!.title : (name.split("/").at(-1) ?? name).replaceAll("-", " "),
        text: done.map((t) => `- ${t.title}`).join("\n"),
        remote: "origin (https://github.com/acme/billing-api.git)",
        tool: "gh",
      } satisfies PullDraft;
    }
    case "branch_pull_words":
      return { title: `Better words for ${name}`, text: "What changed, and why." } satisfies GitWords;
    case "branch_pull": {
      requireQuiet();
      const branch = own();
      Object.assign(branch, { pr_url: "https://github.com/acme/billing-api/pull/7", pr_state: "open" });
      return { url: branch.pr_url ?? null, problem: null } satisfies Pulled;
    }
    case "branch_pull_check":
      own().pr_state = "merged";
      return "merged" satisfies PullState;
    default:
      throw err("unknown", `The stand-in does not know ${cmd}.`);
  }
}
