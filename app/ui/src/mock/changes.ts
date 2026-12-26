/** Requests for several projects in the browser's stand-in. */
import { events, type Activity, type ChangeCheck, type ChangeEntry, type ChangePart, type ChangeSet, type ChangeWork, type Check, type LinkedTask, type PartPlan, type PlanCheck, type Project, type ProjectLink, type ReviewedWork, type Task, type Together, type WorkVerdict } from "@/bindings";
import { err } from "./library";

type Args = Record<string, unknown>;

/** What the stand-in keeps about change sets. */
export interface MockChanges {
  sets: ChangeSet[];
  /** The ways to stop those that are planned now. */
  planning: Map<string, () => void>;
  /** How many answers a planning needs. */
  tries: number;
  /** What a planning does that never ends. */
  stuck: Activity | null;
  seq: number;
  /** The checks of all projects together, by change set. Without a report it is made now. */
  together: Map<string, { commits: string; report?: Together }>;
  /** What was decided, by change set and project: the commit that was approved or rolled back. */
  reviews: Map<string, { verdict: "approved" | "rolled_back"; commit: string; reason?: string | null }>;
}

/** What change sets need to know of the rest. */
export interface AroundChanges {
  changes: MockChanges;
  projects: Project[];
  links: Pick<ProjectLink, "from_id" | "to_id">[];
  findTask: (taskId: string) => Task | undefined;
  addTask: (project: Project, plan: PartPlan, needs: string[]) => Task;
  check: (projectId: string, estimates: number[]) => PlanCheck;
  /** Works on the task of one project. */
  start: (projectId: string, taskId: string) => void;
  /** Switches the folder of a project, and gives the branch that is there. Without a name nothing changes. */
  branch: (projectId: string, name?: string) => string;
  /** How the work on tasks goes. */
  work: (tasks: Task[]) => Pick<ChangeWork, "items" | "asks">;
}

export const seedChanges = (tries: number, stuck: Activity | null): MockChanges => ({ sets: [], planning: new Map(), tries, stuck, seq: 0, together: new Map(), reviews: new Map() });

const plan = (title: string, scope: string, criteria: string[], token_estimate: number, description: string): PartPlan => ({
  title, description, tags: [], size: "s", scope_paths: [scope], context_files: [], acceptance_criteria: criteria, token_estimate,
});

/** The plan of the design. Every other project stays as it is. */
const examples: Record<string, [string, PartPlan]> = {
  "shared-lib": ["It declares the type InvoiceLine.", plan("Rename the field in the InvoiceLine type", "src/invoice/**", ["The type exports `amountMinor`."], 48_000, "Rename `amount` in the type InvoiceLine and publish it as a new major version.")],
  "billing-api": ["It returns the field from GET /invoices.", plan("Return amountMinor from the invoice endpoints", "src/main/java/invoice/**", ["DTO, mapper and `openapi.yaml` agree.", "The tests expect minor units."], 104_000, "Return the stored minor units without the division by 100.")],
  "web-app": ["It shows the field in the invoice table.", plan("Read amountMinor in the invoice table and forms", "src/invoices/**", ["No use of `.amount` is left in `src`.", "The table shows euros as before."], 88_000, "Read `amountMinor`, and divide it by 100 only where it is shown.")],
};

const contract = `The field \`amount\` of an invoice line becomes \`amountMinor\`.

- **Type:** a whole number of minor units, such as \`1250\` for 12.50 EUR.
- **Address:** \`GET /invoices\` stays as it is.
- The old field is gone everywhere. Nobody sends both.`;

const linked = (t: Task): LinkedTask => ({ id: t.id, project_id: t.project_id, key: t.key, title: t.title, status: t.status });

/** In the order of the links: who gives comes before who uses. */
function ordered(around: AroundChanges, parts: ChangePart[]): ChangePart[] {
  const changed = parts.filter((p) => p.plan);
  const needs = (p: ChangePart) => around.links.filter((l) => l.to_id === p.project_id && changed.some((c) => c.project_id === l.from_id)).map((l) => l.from_id);
  const left = changed.map((p) => ({ ...p, waits_for: [...new Set(needs(p))] }));
  const out: ChangePart[] = [];
  while (left.length > 0) {
    const next = left.findIndex((p) => p.waits_for.every((id) => out.some((o) => o.project_id === id)));
    out.push(...left.splice(Math.max(next, 0), 1));
  }
  return [...out, ...parts.filter((p) => !p.plan)];
}

/** A planning that takes a moment, with the same events and errors as the backend. */
async function planIt(around: AroundChanges, set: ChangeSet): Promise<ChangeSet> {
  const { changes, projects } = around;
  const cancelled = new Promise<never>((_, reject) => changes.planning.set(set.id, () => reject(err("cancelled", "The run was cancelled."))));
  try {
    for (let attempt = 1; attempt <= changes.tries; attempt += 1) {
      await events.changeProgress.emit({ change_id: set.id, run_id: "planning-run", attempt, activity: changes.stuck ?? { kind: "reading", file: "invoice.ts" } });
      await Promise.race([cancelled, new Promise((resolve) => !changes.stuck && setTimeout(resolve, 1200))]);
    }
  } finally {
    changes.planning.delete(set.id);
  }
  // The second try works.
  if (set.request.startsWith("broken") && !set.problem) {
    set.problem = "Claude Code is not signed in.";
    throw err("run_failed", set.problem);
  }
  const parts = set.parts.map((part): ChangePart => {
    const example = set.request.includes("nothing") ? undefined : examples[projects.find((p) => p.id === part.project_id)?.name ?? ""];
    const [why, own] = example ?? ["It does not use the field.", null];
    return { ...part, why, plan: own };
  });
  const nothing = parts.every((p) => !p.plan);
  Object.assign(set, {
    talk: [], parts: ordered(around, parts), title: nothing ? "Nothing to rename" : "Rename amount to amountMinor", contract: nothing ? "" : contract,
    state: "planned", problem: null, version: set.version + 1, updated_at: Date.now(),
  });
  return set;
}

/** Changes the plan as the user says. With "question" in it, only an answer comes. */
async function revise(around: AroundChanges, set: ChangeSet, wish: string): Promise<ChangeSet> {
  if (!wish.trim()) throw err("invalid", "Write what should change first.");
  if (set.state !== "planned") throw err("invalid", "There is no plan yet that could be changed. Plan it first.");
  const before = structuredClone({ parts: set.parts, title: set.title, contract: set.contract, talk: set.talk });
  await planIt(around, set);
  const isQuestion = wish.includes("question");
  const parts = before.parts.map((p, i) => (i === 0 && p.plan && !isQuestion ? { ...p, plan: { ...p.plan, title: `${p.plan.title}, smaller` } } : p));
  const answer = isQuestion ? "Yes, `web-app` works without it." : "The first task is smaller now. The others stay as they were.";
  return Object.assign(set, before, { parts, talk: [...before.talk, { wish: wish.trim(), answer, created_at: Date.now() }] });
}

function editPart(set: ChangeSet, version: number, projectId: string, plan: PartPlan): ChangeSet {
  if (!plan.title.trim()) throw err("invalid", "Task of this project: the title is missing.");
  if (set.version !== version) throw err("invalid", "This plan has changed since you read it. Look at it again, then change it.");
  return Object.assign(set, { parts: set.parts.map((p) => (p.project_id === projectId ? { ...p, plan } : p)), version: set.version + 1, updated_at: Date.now() });
}

function describe(around: AroundChanges, set: ChangeSet, request: string, ids: string[]): ChangeSet {
  if (!request.trim()) throw err("invalid", "Write what should change first.");
  if (ids.length === 0) throw err("invalid", "Choose at least one project.");
  const isSame = set.request === request.trim() && set.parts.length === ids.length && set.parts.every((p) => ids.includes(p.project_id));
  if (isSame) return set;
  const parts = around.projects.filter((p) => ids.includes(p.id)).map(({ id }) => ({ project_id: id, why: "", plan: null, waits_for: [], in_circle: false, task: null }));
  return Object.assign(set, { request: request.trim(), title: "", contract: "", state: "described", problem: null, parts, version: set.version + 1, updated_at: Date.now() });
}

function approve(around: AroundChanges, set: ChangeSet, version: number, branch: string | null): ChangeSet {
  if (set.version !== version) throw err("invalid", "This plan has changed since you read it. Look at it again, then approve it.");
  if (!set.parts.some((p) => p.plan)) throw err("invalid", "Nothing changes in this plan.");
  const tasks = new Map<string, string>();
  for (const part of set.parts) {
    const project = around.projects.find((p) => p.id === part.project_id);
    if (!part.plan || !project) continue;
    const task = around.addTask(project, part.plan, part.waits_for.map((id) => tasks.get(id) ?? ""));
    tasks.set(part.project_id, task.id);
    part.task = linked(task);
    if (branch) around.branch(project.id, branch);
  }
  return Object.assign(set, { state: "approved", version: set.version + 1, updated_at: Date.now() });
}

function check(around: AroundChanges, set: ChangeSet): ChangeCheck | null {
  const parts = set.parts.flatMap(({ project_id, plan }) => (plan ? [{ project_id, estimate: plan.token_estimate }] : []));
  const [first] = parts;
  if (set.state !== "planned" || !first) return null;
  const only = (c: PlanCheck, isOwn: boolean): PlanCheck => {
    const fits = ({ scope }: { scope: string }) => (scope === "project" || scope === "task") === isOwn;
    return { ...c, limits: c.limits.filter(fits), warnings: c.warnings.filter(fits) };
  };
  return {
    estimate: parts.reduce((sum, p) => sum + p.estimate, 0),
    shared: only(around.check(first.project_id, parts.map((p) => p.estimate)), false),
    parts: parts.map(({ project_id, estimate }) => ({ project_id, model: "sonnet", check: only(around.check(project_id, [estimate]), true) })),
  };
}

/** Starts what is left, in every project that has something left. */
function start({ projects, start: begin }: AroundChanges, set: ChangeSet): null {
  if (set.state !== "approved") throw err("invalid", "Approve this workspace task before you start it.");
  const left = projects.filter((p) => set.parts.some(({ task }) => task?.project_id === p.id && task.status !== "done" && task.status !== "skipped"));
  if (left.length === 0) throw err("invalid", "This workspace task has nothing left to do.");
  if (left.some((p) => !p.trusted_at)) throw err("not_trusted", "Lodestone needs your trust in this project before it runs anything of it.");
  set.started_at ??= Date.now();
  left.forEach((p) => begin(p.id, set.parts.find(({ task }) => task?.project_id === p.id)?.task?.id ?? ""));
  return null;
}

const isOver = ({ status }: Task) => status === "done" || status === "skipped";

/** The commit that counts. What was rolled back has none any more. */
const commitOf = (t: Task): string | null => (t.status === "done" ? (t.commit_sha ?? null) : null);

/** What was decided about the work of a task, when it still has the same commit. */
function verdictOf({ changes }: AroundChanges, set: ChangeSet, task: Task): WorkVerdict | null {
  const review = changes.reviews.get(`${set.id}/${task.project_id}`);
  const last = review && review.commit === task.commit_sha ? review.verdict : null;
  if (task.status === "skipped") return last === "rolled_back" ? last : null;
  if (!commitOf(task)) return null;
  return last === "approved" ? last : "waiting";
}

/** The task whose commit the user looked at. */
function reviewed(around: AroundChanges, set: ChangeSet, { project_id, commit }: ReviewedWork): Task {
  const tasks = set.parts.flatMap(({ task }) => around.findTask(task?.id ?? "") ?? []);
  if (!tasks.every(isOver)) throw err("invalid", "You can decide about the work when all of its tasks are over.");
  const task = tasks.find((t) => t.project_id === project_id);
  if (!task || commitOf(task) !== commit) throw err("invalid", "This work has changed since you looked at it. Look at it again, then decide.");
  return task;
}

function rollBack(around: AroundChanges, set: ChangeSet, work: ReviewedWork) {
  const task = reviewed(around, set, work);
  if (set.request.includes("merged")) throw err("git", "You changed the same lines in your folder since. Nothing was taken out.");
  around.changes.reviews.set(`${set.id}/${task.project_id}`, { verdict: "rolled_back", commit: work.commit, reason: task.status_reason });
  Object.assign(task, { status: "skipped", status_reason: "You took it out of your folder again. Its work is kept, so you can put it back.", updated_at: Date.now() });
}

function bringBack({ changes, findTask }: AroundChanges, set: ChangeSet, projectId: string) {
  const key = `${set.id}/${projectId}`;
  const task = findTask(set.parts.find((p) => p.project_id === projectId)?.task?.id ?? "");
  const review = changes.reviews.get(key);
  if (!task || review?.verdict !== "rolled_back") throw err("invalid", "That task is not rolled back.");
  changes.reviews.delete(key);
  Object.assign(task, { status: "done", status_reason: review.reason ?? null, updated_at: Date.now() });
}

/** Checks the projects together, as the backend does. In a request with "mismatch" they do not fit. */
async function checkTogether({ changes, projects }: AroundChanges, set: ChangeSet, tasks: Task[]): Promise<Together> {
  const commits = tasks.map(commitOf).join();
  changes.together.set(set.id, { commits });
  const [first] = tasks;
  if (first) await events.workChanged.emit({ project_id: first.project_id });
  await new Promise((resolve) => setTimeout(resolve, 1500));
  const isBad = set.request.includes("mismatch");
  const own = (t: Task): Check[] => {
    if (projects.find((p) => p.id === t.project_id)?.name !== "web-app") return [];
    const line = "npm run test:contract";
    return isBad
      ? [{ kind: "contract", status: "failed", detail: `${line} ended with code 1 after 4.2 s.`, output: "GET /invoices > lines have amountMinor FAILED" }]
      : [{ kind: "contract", status: "passed", detail: `${line}, 4.2 s`, output: null }];
  };
  const parts = tasks.map((t) => ({ project_id: t.project_id, commit: commitOf(t), checks: own(t) }));
  const report: Together = { parts, problem: null, checked_at: Date.now() };
  changes.together.set(set.id, { commits, report });
  if (first) await events.workChanged.emit({ project_id: first.project_id });
  return report;
}

/** How the tasks go. When the last one is over, the projects are checked together. */
function workOf(around: AroundChanges, set: ChangeSet): ChangeWork {
  const tasks = set.parts.flatMap(({ task }) => around.findTask(task?.id ?? "") ?? []);
  const commits = tasks.map(commitOf).join();
  const last = around.changes.together.get(set.id);
  if (set.started_at && tasks.length > 1 && tasks.every(isOver) && tasks.some(commitOf) && last?.commits !== commits) void checkTogether(around, set, tasks);
  const now = around.changes.together.get(set.id);
  const report = now?.commits === commits ? now.report : undefined;
  const checks = report?.parts.flatMap((p) => p.checks);
  const outcome = checks && (checks.some((c) => c.status === "failed") ? "failed" : checks.length > 0 ? "passed" : "no_tests");
  const branches = [...new Set(tasks.map((t) => around.branch(t.project_id)))];
  return { ...around.work(tasks), branch: branches.length === 1 ? branches[0]! : null, together: report ?? null, outcome: outcome ?? null, checking: now !== undefined && !now.report };
}

/** Answers the `change_*` commands. */
export function handleChanges(around: AroundChanges, cmd: string, a: Args): unknown {
  const { changes } = around;
  const id = String(a.changeId);
  const find = (): ChangeSet => {
    const set = changes.sets.find((s) => s.id === id);
    if (!set) throw err("not_found", "That change set no longer exists.");
    return set;
  };
  const free = (): ChangeSet => {
    if (changes.planning.has(id)) throw err("busy", "Claude Code is planning this now.");
    const set = find();
    if (set.state === "approved") throw err("invalid", "This change set is approved and can no longer be changed.");
    return set;
  };
  const entry = (set: ChangeSet): ChangeEntry => {
    for (const part of set.parts) {
      const task = part.task && around.findTask(part.task.id);
      if (!task) continue;
      part.task = linked(task);
      part.verdict = verdictOf(around, set, task);
    }
    return { change: set, planning: changes.planning.has(set.id) };
  };
  switch (cmd) {
    case "change_list":
      return changes.sets.filter((s) => s.workspace_id === a.workspaceId).map(entry);
    case "change_get":
      return entry(find());
    case "change_create": {
      changes.seq += 1;
      const now = Date.now() + changes.seq;
      const set: ChangeSet = {
        id: `ch${changes.seq}`, workspace_id: String(a.workspaceId), request: "", title: "", contract: "", state: "described",
        problem: null, parts: [], talk: [], version: 0, created_at: now, updated_at: now,
      };
      describe(around, set, String(a.request), a.projectIds as string[]);
      changes.sets.unshift(set);
      return set;
    }
    case "change_describe":
      return describe(around, free(), String(a.request), a.projectIds as string[]);
    case "change_plan":
      return planIt(around, free());
    case "change_revise":
      return revise(around, free(), String(a.wish));
    case "change_edit_part":
      return structuredClone(editPart(free(), Number(a.version), String(a.projectId), a.plan as PartPlan));
    case "change_cancel":
      changes.planning.get(id)?.();
      return null;
    case "change_delete":
      changes.planning.get(id)?.();
      changes.planning.delete(id);
      free();
      changes.sets = changes.sets.filter((s) => s.id !== id);
      return null;
    case "change_approve":
      return approve(around, free(), Number(a.version), (a.branch as string | null) ?? null);
    case "change_start":
      return start(around, entry(find()).change);
    case "change_work":
      return workOf(around, find());
    case "change_check_together": {
      const set = find();
      return checkTogether(around, set, set.parts.flatMap(({ task }) => around.findTask(task?.id ?? "") ?? []));
    }
    case "change_approve_work": {
      const set = find();
      const works = a.works as ReviewedWork[];
      works.forEach((work) => reviewed(around, set, work));
      works.forEach(({ project_id, commit }) => changes.reviews.set(`${set.id}/${project_id}`, { verdict: "approved", commit }));
      return structuredClone(entry(set).change);
    }
    case "change_roll_back":
      rollBack(around, find(), a.work as ReviewedWork);
      return structuredClone(entry(find()).change);
    case "change_bring_back":
      bringBack(around, find(), String(a.projectId));
      return structuredClone(entry(find()).change);
    case "change_check":
      return check(around, find());
    default:
      throw err("internal", `The browser stand-in does not know ${cmd}.`);
  }
}
