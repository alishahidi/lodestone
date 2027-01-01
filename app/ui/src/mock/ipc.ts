/**
 * In-memory stand-in for the Tauri backend, so the UI runs in a plain browser.
 *
 * Loaded only when `VITE_LODESTONE_MOCK=1` (see `main.tsx`), through a dynamic
 * import, so production builds never include it. Used to design screens and by
 * the Playwright smoke test.
 *
 * URL switches (read once at start):
 * - `?mock=empty`     no workspaces or projects
 * - `?mock=setup`     Claude Code missing (Setup screen shows fix steps)
 * - `?mock=error`     reading projects and planning runs fail
 * - `?mock=retry`     the first answer of a planning run is wrong, so Claude Code is asked again
 * - `?mock=wait`      a planning run and a reading of the Inbox go on until they are cancelled
 * - `?mock=working`   the work on a task goes on until it is stopped
 * - `?mock=ask`       the session of the first task asks two questions
 * - `?mock=circles`   two tasks were stopped because they went in circles, and two subagents work in one session
 * - `?mock=lost`      the same, without a connection
 * - `?mock=human`     a task is refused twice, so it needs a person
 * - `?mock=many`      120 more projects, twenty more tasks wait on the first board, and the task that runs has 200 checkpoints
 * - `?mock=huge`      a thousand more tasks on the first board
 * - `?mock=clear`     nothing is unclear, so a request has no questions
 * - `?mock=slow`      nothing that a screen reads ever comes back
 * - `?mock=fail`      everything that a screen reads fails
 * - `?mock=quick`     one project with a plan of three tasks: the first ends at once, and the next follows
 * - `?mock=long`      names, folders and titles are very long
 * - `?mock=own`       the user runs two sessions of their own
 * - `?mock=silent`    the desktop shows no notifications
 */
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { isResearch } from "@/lib/tasks";
import { events } from "@/bindings";
import type {
  About, Activity,
  AllWork,
  AppSettings,
  AttachedFile,
  AttachedTo,
  AtWork,
  ApprovedMilestone,
  Board,
  BudgetRules,
  BudgetScope,
  Checkpoint,
  Circles,
  CreateProjectInput,
  CriticalPath,
  DebugRunResult,
  EndedTask,
  Event,
  GoBack,
  HealthReport,
  JobSize,
  LimitRow,
  LimitUse,
  LogKind,
  LogPage,
  NotificationSettings,
  Packet,
  Permission,
  PartKind,
  PartPlan,
  PlanCheck,
  PlanDocument,
  PlanDocumentVersion,
  PlanDraft,
  OpenCommands,
  PlannedTask,
  Project,
  ProjectReport,
  ProjectBudget,
  ProjectSettings,
  ProjectStatus,
  ProjectSummary,
  Question,
  Report,
  Release,
  ResearchDocument,
  Roadmap,
  Run,
  RunKind,
  RunnerEvent,
  Task,
  TaskMessage,
  TaskStatus,
  TaskStep,
  TaskTimes,
  Updates,
  TaskWay,
  TextEdit,
  Theme,
  Usage,
  WhatNext,
  WorkItem,
  WorkNow,
  WorkReport,
  Workspace,
  WrittenDocuments,
  WrittenPlan,
  TodayUse,
  UsageChart,
  WorkspaceBudget,
  ProjectLook,
  BranchChoice,
} from "@/bindings";
import { MAX_NAME_LENGTH, MAX_PREFIX_LENGTH } from "@/lib/names";
import { folderName } from "@/lib/path";
import { clash, handleGit, type MockGit } from "./git";
import { detect } from "./detect";
import { understand } from "./understand";
import { handleDocs, type DocDb } from "./docs";
import { endPlans, handleWalks, walkDb, type WalkDb } from "./walks";
import { handleBranches, hereOf, knownBranches, switchTo, takeBranch, type MockBranches } from "./branches";
import { handleChanges, seedChanges, type MockChanges } from "./changes";
import { forgetPlanned, handleInbox, seedInbox, type MockInbox } from "./inbox";
import { handleLibrary, seedLibrary, type MockLibrary } from "./library";
import { handleLinks, seedLinks, type MockLinks } from "./links";
import { handleMessages, seedMessages, type AroundMessages } from "./messages";

type Args = Record<string, unknown>;

const HOUR = 3_600_000;
const now = () => Date.now();

let seq = 0;
function id(prefix: string): string {
  seq += 1;
  return `${prefix}${seq.toString().padStart(4, "0")}`;
}

function err(code: string, message: string, details?: string) {
  return { code, message, details: details ?? null };
}

const zeroUsage = (): Usage => ({
  input_tokens: 0,
  output_tokens: 0,
  cache_read_tokens: 0,
  cache_write_tokens: 0,
  cost_usd: null,
});

interface ProjectRow {
  project: Project;
  tasks_total: number;
  tasks_done: number;
  usage: Usage;
  last_activity: number | null;
}

interface Db {
  branches: MockBranches;
  git: MockGit;
  walks: WalkDb;
  docs: DocDb;
  /** Requests with steps stay at their first step. */
  isWaiting: boolean;
  library: MockLibrary;
  inbox: MockInbox;
  links: MockLinks;
  changes: MockChanges;
  /** What projects tell each other. */
  told: AroundMessages["messages"];
  workspaces: Workspace[];
  projects: ProjectRow[];
  events: Event[];
  settings: AppSettings;
  notifications: NotificationSettings;
  updates: Updates;
  health: HealthReport;
  /** What the tool check finds without a path set by the user. */
  foundHealth: HealthReport;
  /** Tiny tests in progress. */
  running: Set<string>;
  /** The sized request of each project. */
  plans: Map<string, PlanDraft>;
  /** What the last look at each project found. */
  looks: Map<string, ProjectLook>;
  /** The tasks of each project's approved plan. */
  approved: Map<string, ApprovedMilestone[]>;
  /** The tasks a project has from the start, from plans before the approved one. */
  earlier: Map<string, Board>;
  /** Every version of each document, by project and kind. */
  documents: Map<string, PlanDocumentVersion[]>;
  /** Every version of what research found out, by the id of its task. */
  research: Map<string, PlanDocumentVersion[]>;
  /** Projects with a planning run, and the way to stop each. */
  planning: Map<string, () => void>;
  /** Projects that are worked on, and the way to stop each. */
  working: Map<string, () => void>;
  /** The only tasks that a project works on, while the user did not ask for all. */
  chosen: Map<string, Set<string>>;
  /** The tasks that finish their step before they pause. */
  pausing: Set<string>;
  /** The tasks whose session ends because they were cancelled. */
  cancelling: Set<string>;
  /** What the user said to the sessions. */
  messages: TaskMessage[];
  /** The commands that the first task that runs waits to be allowed. */
  asking: string[];
  /** When it began to ask. */
  asked_at: number;
  /** Whether the work on a task goes on until it is stopped. */
  endless: boolean;
  /** Whether the work on a task is refused. */
  refused: boolean;
  /** How often Claude Code is asked in each planning run. */
  tries: number;
  /** What a planning run does until it is cancelled, when it never ends. */
  stuck: Activity | undefined;
  /** The checkpoints of tasks that went back, and whether a new session adds others. */
  kept: Map<string, { list: Checkpoint[]; grows: boolean }>;
  /** What was said about the tasks whose session went in circles. */
  circles: Map<string, Circles>;
  /** What the sessions write, and how many lines of it are there from the start. */
  log: { lines: MockLine[]; begins: number };
  /** The key of the task that ends at once. */
  quick: string | null;
  /** When the work on each task ended. 0 for those that were over from the start: the user saw them long ago. */
  endedAt: Map<string, number>;
  /** Whether a task has many checkpoints. */
  crowded: boolean;
  /** Whether a new file that may hold secrets is in the folders. */
  hasSecret: boolean;
  /** Whether requests leave questions open. */
  unclear: boolean;
  /** Limits in tokens, by scope and its id. */
  limits: Map<string, number>;
  rules: Required<BudgetRules>;
  /** Makes reading projects fail, to show error states. */
  broken: boolean;
}

function readyHealth(): HealthReport {
  return {
    claude: { found: true, path: "/home/you/.local/bin/claude", version: "2.1.353", problem: null },
    claude_auth: { logged_in: true, auth_method: "claude.ai", subscription_type: "max" },
    git: { found: true, path: "/usr/bin/git", version: "2.53.0", problem: null },
    claude_override: null,
    ready: true,
    os: "linux",
  };
}

function missingHealth(): HealthReport {
  return {
    claude: { found: false, path: null, version: null, problem: "Claude Code was not found on this computer." },
    claude_auth: null,
    git: { found: true, path: "/usr/bin/git", version: "2.53.0", problem: null },
    claude_override: null,
    ready: false,
    os: "linux",
  };
}

function workspace(name: string, description: string, ageH: number): Workspace {
  const t = now() - ageH * HOUR;
  return { id: id("ws"), name, description, default_settings: {}, created_at: t, updated_at: t };
}

function project(
  ws: Workspace,
  name: string,
  root: string,
  stack: string,
  status: ProjectStatus,
  done: number,
  total: number,
  tokens: number,
  cost: number | null,
  lastH: number | null,
): ProjectRow {
  const t = now() - 72 * HOUR;
  return {
    project: {
      id: id("pr"),
      workspace_id: ws.id,
      name,
      root_path: root,
      stack_hint: stack,
      key_prefix: prefixFromName(name),
      status,
      settings: {} as ProjectSettings,
      created_at: t,
      updated_at: t,
    },
    tasks_total: total,
    tasks_done: done,
    usage: {
      input_tokens: Math.round(tokens * 0.3),
      output_tokens: Math.round(tokens * 0.1),
      cache_read_tokens: Math.round(tokens * 4),
      cache_write_tokens: Math.round(tokens * 0.2),
      cost_usd: cost,
    },
    last_activity: lastH === null ? null : now() - lastH * HOUR,
  };
}

/** `task` is the number of the task it is about. Its key is added when activity is read. */
function event(
  projectId: string,
  kind: string,
  agoH: number,
  payload: Event["payload"] = {},
  task: number | null = null,
): Event {
  const t = now() - agoH * HOUR;
  const task_id = task === null ? null : String(task);
  return { id: id("ev"), project_id: projectId, task_id, task_key: null, kind, source: "lodestone", payload, created_at: t, updated_at: t };
}

/** The claude programs that exist on the mock's computer. */
const claudePrograms = ["/home/you/.local/bin/claude", "/opt/tools/bin/claude"];

const newer: Release = {
  version: "0.1.0-alpha.2",
  notes: "- The search always takes what you type.\n- The AppImage no longer puts its own folders into the `PATH` of Claude Code.\n- A newer SQLite, with a corrected security problem. Your data stays as it is.",
  page: "https://github.com/alishahidi/lodestone/releases/tag/v0.1.0-alpha.2",
};

function mockUpdates(mode: string | null): Updates {
  const command = "curl -fsSL https://raw.githubusercontent.com/alishahidi/lodestone/main/install.sh | sh -s -- --appimage";
  if (mode === "newcomer") return { on: null, release: null, skipped: false, command, asked_at: null, problem: null };
  return { on: true, release: mode === "update" ? newer : null, skipped: false, command, asked_at: now() - 3 * HOUR, problem: null };
}

function seed(mode: string | null): Db {
  seq = 0;
  const foundHealth = mode === "setup" ? missingHealth() : readyHealth();
  const library = seedLibrary([]);
  const reading = { stuck: stuckAt[mode ?? ""], tries: mode === "retry" ? 2 : 1 };
  const db: Db = {
    library,
    inbox: seedInbox(library, [], reading),
    links: seedLinks([]),
    branches: new Map(),
    git: new Map(),
    walks: walkDb(),
    docs: new Map(),
    isWaiting: mode === "wait",
    changes: seedChanges(reading.tries, reading.stuck ?? null),
    told: [],
    workspaces: [],
    projects: [],
    events: [],
    settings: { theme: "dark", data_dir: "/home/you/.local/share/dev.lodestone.app", claude_path: null, go_on_after_limit: false, open_with: { editor: "", terminal: "", files: "" } },
    notifications: { on: true, possible: mode !== "silent" },
    updates: mockUpdates(mode),
    health: foundHealth,
    foundHealth,
    running: new Set(),
    plans: new Map(),
    looks: new Map(),
    approved: new Map(),
    earlier: new Map(),
    documents: new Map(),
    research: new Map([["task-33", [{ version: 1, content: researchText, created_at: now() - 20 * HOUR / 60 }]]]),
    planning: new Map(),
    working: new Map(),
    chosen: new Map(),
    pausing: new Set(),
    cancelling: new Set(),
    messages: [],
    asking: mode === "ask" ? ["docker compose run --rm db ./gradlew flywayMigrate -Penv=local", "docker compose down"] : [],
    asked_at: now(),
    endless: mode === "working",
    refused: mode === "human",
    tries: mode === "retry" ? 2 : 1,
    stuck: stuckAt[mode ?? ""],
    kept: new Map(),
    circles: new Map(),
  quick: mode === "quick" ? "BIL-1" : null,
    endedAt: new Map(),
    log: mode === "circles" ? { lines: [...mockLog, ...twoSubagents], begins: mockLog.length + 5 } : { lines: mockLog, begins: 8 },
    crowded: mode === "many",
    hasSecret: mode === "secret",
    unclear: mode !== "clear",
    broken: mode === "error",
    limits: new Map(),
    rules: { warn_pct: 70, pause_pct: 90, stop_pct: 100, step_down: true },
  };
  if (mode === "empty") return db;

  const acme = workspace("Acme Platform", "", 1500);
  const side = workspace("Side projects", "", 120);
  const sandbox = workspace("Client sandbox", "", 900);
  db.workspaces.push(acme, side, sandbox);

  const code = "/home/you/code";
  const rows = [
    project(acme, "billing-api", `${code}/acme/billing-api`, "Java, Spring Boot", "running", 31, 48, 4_820_000, 38.4, 0.03),
    project(acme, "web-app", `${code}/acme/web-app`, "TypeScript, React", "running", 22, 40, 3_960_000, 29.75, 0),
    project(acme, "shared-lib", `${code}/acme/shared-lib`, "TypeScript, npm", "running", 9, 11, 880_000, 6.9, 0),
    project(acme, "mobile", `${code}/acme/apps/mobile`, "Kotlin, Compose", "planning", 0, 26, 210_000, 1.85, 0.3),
    project(acme, "infra", `${code}/acme/infra`, "Python, Terraform", "paused", 12, 19, 1_140_000, 9.2, 3),
    project(acme, "docs-site", `${code}/acme/docs-site`, "Go, Hugo", "completed", 14, 14, 520_000, 3.6, 24),
    project(side, "garden-planner", `${code}/garden-planner`, "Python, HTMX", "draft", 0, 9, 96_000, 0.8, 48),
    project(side, "ray-tracer", `${code}/ray-tracer`, "Rust", "paused", 4, 12, 210_000, 1.9, 70),
    project(side, "notes-sync", `${code}/notes-sync`, "", "draft", 0, 0, 0, null, null),
    project(sandbox, "invoice-import", `${code}/sandbox/invoice-import`, "Go", "archived", 5, 5, 0, null, 504),
  ];
  if (mode === "many") {
    const stacks = ["Java, Spring Boot", "TypeScript, React", "Go", ""];
    const states = ["draft", "paused", "completed"] as const;
    const one = (_: unknown, i: number) =>
      project(acme, `service-${String(i + 1).padStart(3, "0")}`, `${code}/acme/services/service-${i + 1}`, stacks[i % 4]!, states[i % 3]!, i % 9, 9 + (i % 5), i * 12_000, i / 10, i + 1);
    rows.push(...Array.from({ length: 120 }, one));
  }
  db.projects.push(...rows);
  db.library = seedLibrary(rows.map((r) => r.project));
  db.inbox = seedInbox(db.library, rows.map((r) => r.project), reading);
  db.links = seedLinks(rows.map((r) => r.project));
  db.told = seedMessages(rows.map((r) => r.project));
  const garden = rows.find(({ project }) => project.name === "garden-planner")?.project.id ?? "";
  db.plans.set(garden, {
    project_id: garden, request: "Plan the beds for next spring", answer: sizeAnswer, size: "medium",
    roadmap_at: now() - 2 * HOUR, created_at: now() - 2 * HOUR, updated_at: now() - 2 * HOUR,
  });
  const [billing, web, shared] = rows.map((r) => r.project);
  // The limits of the design.
  db.limits.set("daily:", 2_000_000);
  db.limits.set(`workspace:${acme.id}`, 20_000_000);
  if (billing) db.limits.set(`project:${billing.id}`, 6_800_000).set(`task:${billing.id}`, 400_000);
  if (web) db.limits.set(`project:${web.id}`, 6_800_000);
  if (billing) db.earlier.set(billing.id, earlierBoard(billing, mode === "many" ? 20 : mode === "huge" ? 1_000 : 0));
  if (web) db.earlier.set(web.id, oneTaskBoard(web, 23, "Virtualise the invoice table", "verifying"));
  if (shared) db.earlier.set(shared.id, oneTaskBoard(shared, 10, "Publish money helpers as an ES module", "in_progress"));

  if (mode === "circles" && web && shared) goInCircles(db, web, shared);
  if (mode === "quick" && billing) onlyOnePlan(db, billing);
  for (const { tasks } of db.earlier.values()) tasks.filter(hasEnded).forEach((task) => db.endedAt.set(task.id, 0));

  // The same kinds and payloads as the store writes.
  const main = rows[0]?.project.id ?? "";
  db.events.push(
    event(main, "project_message.received", 1, { from: "shared-lib", task: "SHA-9", text: "amount became amountMinor in Money and InvoiceLine." }),
    event(main, "run.started", 0.03, { run_id: "r3", kind: "execute", model: "sonnet" }),
    event(main, "task.status_changed", 0.04, { from: "ready", to: "in_progress", reason: null }, 32),
    event(main, "task.status_changed", 0.4, { from: "verifying", to: "done", reason: null }, 31),
    event(main, "run.ended", 0.5, { run_id: "r2", exit_status: "success", error: null }),
    event(main, "task.status_changed", 1.2, { from: "verifying", to: "needs_human", reason: "Which currency rounds first?" }, 30),
    event(main, "run.ended", 1.3, { run_id: "r1", exit_status: "max_turns", error: "Stopped after 40 turns" }),
    event(main, "document.saved", 26, { document_id: "d1", path: "PRD.md", version: 2 }),
    event(main, "project.status_changed", 27, { from: "awaiting_approval", to: "running", reason: null }),
    event(main, "project.changed", 72, { action: "created", name: "billing-api" }),
  );
  return db;
}

/** [number, title, tags, path, status, minutes since its last change, more] */
type EarlierTask = [number, string, string[], string, TaskStatus, number, Partial<Task>?];

const doneBefore = ["Sort invoices by due date", "Round totals once", "Name the ledger's columns", "Reject empty invoices"];

const researchPath = (key: string) => `.lodestone/docs/research/${key}-compare-ways-to-keep-idempotency-keys.md`;

const researchText = `# Compare ways to keep idempotency keys

## In short

Keep the keys in PostgreSQL, next to the invoices. Delete them after 24 hours with a nightly job.

## Result

Use a table \`idempotency_key\` in the database that the project has already. The key and the invoice are then saved in one transaction, so a crash cannot keep one without the other.

| Way | Same transaction | New service to run | Old keys |
| --- | --- | --- | --- |
| PostgreSQL | yes | no | a nightly job |
| Redis | no | yes | expire by themselves |

What speaks against it: the table grows by one row for each request, so it needs an index on \`created_at\`.

## Sources

- https://www.postgresql.org/docs/current/sql-insert.html: ON CONFLICT answers a key that is there already
- https://redis.io/docs/latest/commands/set/: how keys expire (not opened, only found by a search or known)
- build.gradle.kts: the project has PostgreSQL and no Redis
`;

/** What some tasks of billing-api wait for. */
const needs: Record<number, number[]> = { 32: [31], 34: [31, 32], 35: [31, 33], 36: [34], 43: [41], 45: [44] };

/** The board of billing-api in the design. */
function earlierBoard(project: Project, more = 0): Board {
  const t = now();
  const rows: EarlierTask[] = [
    [30, "Sort invoices by due date", ["ui"], "src/**/invoice", "done", 60, { commit_sha: "7be20c4d11aa", attempts: 2 }],
    [31, "Add ledger audit columns", ["db"], "src/**/ledger", "done", 24, { commit_sha: "e41f0a93bc52", attempts: 1, size: "m" }],
    [32, "Add idempotency keys to POST /invoices", ["api", "db"], "src/**/idempotency", "in_progress", 9, { attempts: 1, size: "m" }],
    [33, "Compare ways to keep idempotency keys", ["research", "db"], "", "done", 20, { attempts: 1, summary: "Keep the keys in PostgreSQL, next to the invoices." }],
    [34, "Return the stored response on replay", ["api"], "src/**/idempotency", "ready", 24],
    [35, "Expire old keys nightly", ["db"], "src/**/idempotency", "todo", 90],
    [36, "Document retry behaviour", ["docs"], "docs/api", "todo", 90],
    [41, "Reminder schedule per customer", ["api", "db"], "src/**/reminder", "todo", 90, { size: "m" }],
    [43, "Opt out of reminders", ["api"], "src/**/reminder", "todo", 90],
    [44, "Pick the reminder sender address", ["config"], "application.yaml", "needs_human", 26, {
      attempts: 2,
      status_reason: "Nothing was changed. Claude Code said: application.yaml names two senders, and the task does not say which one is right.",
    }],
    [45, "Send reminders through the new queue", ["api"], "src/[queue/**", "blocked", 200, { status_reason: "BIL-45 has a path that cannot be used." }],
    [46, "Resend old reminders", ["api"], "src/**/reminder", "skipped", 300],
  ];
  const old = Array.from({ length: 29 }, (_, i): EarlierTask => {
    const title = doneBefore[i % doneBefore.length] ?? "";
    return [i + 1, title, ["api"], "src/**/invoice", "done", 3000 - i * 60, { commit_sha: `${1000 + i}c4d11aa9`, attempts: 1 }];
  });
  const [basics, keys, reminders] = ["Invoice basics", "Idempotent writes", "Payment reminders"].map((title, order) => ({
    id: id("mi"),
    project_id: project.id,
    title,
    goal: "",
    order,
    branch: "lodestone/safer-invoices-4f9d",
    status: order === 0 ? ("done" as const) : ("in_progress" as const),
    created_at: t,
    updated_at: t,
  }));
  const tasks = [...old, ...rows].map(([number, title, tags, path, status, minutes, more], order): Task => ({
    id: `task-${number}`,
    key: `${project.key_prefix}-${number}`,
    project_id: project.id,
    milestone_id: (number > 40 ? reminders : number < 30 ? basics : keys)?.id ?? null,
    title,
    description: `${title}. Leave the public API as it is.`,
    tags,
    size: "s",
    scope_paths: path ? [path] : [],
    context_files: [],
    acceptance_criteria: ["The same key returns the first response", "A reused key with a new body returns 409", "Keys expire after 24 hours"],
    depends_on: (needs[number] ?? []).map((n) => `task-${n}`),
    token_estimate: 60_000,
    status,
    attempts: 0,
    order,
    created_at: t - 72 * HOUR,
    updated_at: t - (minutes * HOUR) / 60,
    ...more,
  }));
  const last = tasks.find((task) => task.id === "task-36");
  const extra = Array.from({ length: last ? more : 0 }, (_, i): Task => {
    const number = 101 + i;
    return { ...last!, id: `task-${number}`, key: `${project.key_prefix}-${number}`, order: number, title: `Document endpoint ${i + 1}` };
  });
  return { over_estimate: [], milestones: [basics, keys, reminders].filter((m) => m !== undefined), tasks: [...tasks, ...extra] };
}

/** Another project of the design: only the task that runs. */
function oneTaskBoard(project: Project, number: number, title: string, status: TaskStatus): Board {
  const { milestones, tasks } = earlierBoard(project);
  const task = tasks.find((t) => t.status === "in_progress");
  if (!task) return { milestones, tasks: [], over_estimate: [] };
  const own = { id: `task-${project.key_prefix}${number}`, key: `${project.key_prefix}-${number}`, attempts: 0, depends_on: [] };
  return { milestones, over_estimate: [], tasks: [{ ...task, ...own, title, status, description: `${title}.` }] };
}

/** Leaves one project with an approved plan of three tasks that nobody has started. */
function onlyOnePlan(db: Db, project: Project): void {
  const { milestones, tasks } = earlierBoard(project);
  const milestone = milestones[0];
  db.earlier.clear();
  for (const row of db.projects) Object.assign(row.project, { status: "paused" });
  if (!milestone) return;
  const own = tasks.slice(0, 3).map((task, i): Task => {
    const key = `${project.key_prefix}-${i + 1}`;
    return { ...task, id: `task-quick${i + 1}`, key, order: i, status: "todo", attempts: 0, commit_sha: null, updated_at: now(), depends_on: i ? [`task-quick${i}`] : [] };
  });
  Object.assign(project, { trusted_at: now() });
  Object.assign(findProject(db, project.id), { tasks_done: 0, tasks_total: own.length });
  db.approved.set(project.id, [{ milestone: { ...milestone, status: "todo" }, tasks: own }]);
}

/** Two tasks that were stopped because the same error came again and again. In the second nothing was changed since. */
function goInCircles(db: Db, web: Project, shared: Project): void {
  const add = (project: Project, number: number, title: string, circles: Pick<Circles, "error" | "count">, minutes: number) => {
    const board = db.earlier.get(project.id);
    const [task] = oneTaskBoard(project, number, title, "needs_human").tasks;
    if (!board || !task) return;
    const status_reason = `The same error came back ${circles.count} times: ${circles.error}`;
    Object.assign(task, { status_reason, attempts: 1, order: number, updated_at: now() - minutes * 60_000, milestone_id: board.tasks[0]?.milestone_id });
    board.tasks.push(task);
    const edits = checkpointsOf(db, task).filter((c) => c.kind === "edit");
    const undone = project === web ? 2 : 0;
    db.circles.set(task.id, { ...circles, run_id: `${task.id}-1-execute`, checkpoint_id: undone ? (edits.at(-1 - undone)?.id ?? null) : null, steps: undone });
  };
  add(web, 19, "Pick a range of dates for the reports", { error: "src/DatePicker.tsx(14,9): Cannot find name 'DateRange'.", count: 3 }, 12);
  add(shared, 8, "Check the types of the published package", { error: "npm error Missing script: \"typecheck\"", count: 3 }, 6);
}

/** Every milestone and task of a project, as the store lists them. The tasks are the kept ones, not copies. */
/** One task of the design used three times its estimate. */
const isOverEstimate = (task: Task) => task.key.endsWith("-32");

function boardOf(db: Db, projectId: string): Board {
  const { id: pid, key_prefix } = findProject(db, projectId).project;
  const earlier = db.earlier.get(pid) ?? { milestones: [], tasks: [], over_estimate: [] };
  const approved = db.approved.get(pid) ?? [];
  const tasks = [...earlier.tasks, ...approved.flatMap((m) => m.tasks)];
  tasks.forEach((t) => (t.key = `${key_prefix}-${t.key.split("-").at(-1)}`));
  const milestones = [...earlier.milestones, ...approved.map((m) => m.milestone)];
  const place = (t: Task) => milestones.findIndex((m) => m.id === t.milestone_id);
  return { milestones, over_estimate: tasks.filter(isOverEstimate).map((t) => t.id), tasks: tasks.sort((a, b) => place(a) - place(b) || a.order - b.order) };
}

function reorderTasks(db: Db, projectId: string, ids: string[]): null {
  const all = boardOf(db, projectId).tasks;
  const moved = ids.map((one) => all.find((t) => t.id === one));
  const milestone = moved[0]?.milestone_id;
  if (moved.some((t) => !t)) throw err("not_found", "That task no longer exists.");
  if (moved.length === 0 || moved.some((t) => t?.milestone_id !== milestone)) {
    throw err("invalid", "Only tasks of the same milestone can change places.");
  }
  const own = all.filter((t) => t.milestone_id === milestone);
  own.map((t) => (ids.includes(t.id) ? (moved.shift() ?? t) : t)).forEach((t, place) => (t.order = place));
  return null;
}

function summary(row: ProjectRow): ProjectSummary {
  const u = row.usage;
  return {
    project: row.project,
    tasks_total: row.tasks_total,
    tasks_done: row.tasks_done,
    usage: u,
    weighted_tokens: Math.round(u.input_tokens + u.output_tokens + u.cache_write_tokens + u.cache_read_tokens * 0.1),
    last_activity: row.last_activity,
  };
}

function findWorkspace(db: Db, wsId: unknown): Workspace {
  const w = db.workspaces.find((x) => x.id === wsId);
  if (!w) throw err("not_found", "That workspace no longer exists.");
  return w;
}

/** Everything of a workspace that can belong to a message. */
function aroundOf(db: Db, workspaceId: string) {
  const branchesOf = (id: string) => knownBranches(db.branches, id).map((k) => ({ name: k.name, is_current: k.name === hereOf(knownBranches(db.branches, id)) }));
  const projects = db.projects.map((r) => r.project).filter((p) => p.workspace_id === workspaceId);
  return { projects, links: db.links, branchesOf, items: db.library.items };
}

function findProject(db: Db, pid: unknown): ProjectRow {
  const p = db.projects.find((x) => x.project.id === pid);
  if (!p) throw err("not_found", "That project no longer exists.");
  return p;
}

function requireName(name: unknown): string {
  const n = String(name ?? "").trim();
  if (!n) throw err("invalid", "A name is required.");
  if (n.length > MAX_NAME_LENGTH) throw err("invalid", `Use a name of at most ${MAX_NAME_LENGTH} characters.`);
  return n;
}

function prefixFromName(name: string): string {
  const prefix = name.replace(/[^A-Za-z0-9]/g, "").replace(/^\d+/, "").slice(0, 3).toUpperCase();
  return prefix.length < 2 ? "TASK" : prefix;
}

/** Another project of the workspace with this task prefix. */
function prefixOwner(db: Db, wsId: string, prefix: string, except?: string): Project | undefined {
  return db.projects
    .map((r) => r.project)
    .find((p) => p.workspace_id === wsId && p.key_prefix === prefix && p.id !== except);
}

function freePrefix(db: Db, wsId: string, name: string): string {
  const base = prefixFromName(name);
  let prefix = base;
  for (let n = 2; prefixOwner(db, wsId, prefix); n += 1) prefix = `${base}${n}`;
  return prefix;
}

function requirePrefix(db: Db, project: Project, typed: unknown): string {
  const prefix = String(typed ?? "").trim().toUpperCase();
  if (!/^[A-Z][A-Z0-9]+$/.test(prefix) || prefix.length > MAX_PREFIX_LENGTH) {
    throw err(
      "invalid",
      `A task prefix has 2 to ${MAX_PREFIX_LENGTH} letters or digits and starts with a letter, like BIL.`,
    );
  }
  const owner = prefixOwner(db, project.workspace_id, prefix, project.id);
  if (owner) throw err("invalid", `The project ${owner.name} already uses the prefix ${prefix}.`);
  return prefix;
}

/** An event with its task's key as it is now, as the store reads it. */
function withTaskKey(db: Db, e: Event): Event {
  const owner = db.projects.find((r) => r.project.id === e.project_id);
  return { ...e, task_key: owner && e.task_id ? `${owner.project.key_prefix}-${e.task_id}` : null };
}

/** Plays a short recorded-looking test run, with the same events as the backend. */
async function helloRun(db: Db, runId: string): Promise<DebugRunResult> {
  if (!/^[A-Za-z0-9-]+$/.test(runId)) throw err("invalid", "That run id is not valid.");
  if (db.running.has(runId)) throw err("invalid", "That run is already going.");
  db.running.add(runId);
  const usage: Usage = {
    input_tokens: 10,
    output_tokens: 5,
    cache_read_tokens: 14_200,
    cache_write_tokens: 3_100,
    cost_usd: 0.0053,
  };
  const stream: RunnerEvent[] = [
    { kind: "stream", event: { type: "init", session_id: "s1", model: "claude-haiku", tools: [] } },
    { kind: "stream", event: { type: "text", message_id: "m1", text: "hello" } },
    {
      kind: "stream",
      event: { type: "result", subtype: "success", is_error: false, errors: [], usage },
    },
  ];
  for (const event of stream) {
    await new Promise((resolve) => setTimeout(resolve, 250));
    await events.runOutput.emit({ run_id: runId, events: [event] });
  }
  db.running.delete(runId);
  return {
    run_id: runId,
    outcome: { exit_status: "success", session_id: "s1", result_text: "hello", usage, stderr_tail: "" },
    log_path: "/home/you/.local/share/dev.lodestone.app/scratch/hello.jsonl",
  };
}

const sizeAnswer: PlanDraft["answer"] = {
  size: "large",
  reasons: [
    "Touches invoices, reports and PDFs",
    "Needs a schema change and a new module",
    "Changes a contract that web-app and mobile use",
  ],
  tags: ["db", "api"],
  token_estimates: { small: 60_000, medium: 600_000, large: 3_100_000 },
};

const questions: Question[] = [
  ["Which currencies should the first version support?", "EUR, USD and GBP", "Any ISO 4217 code"],
  ["Where do exchange rates come from?", "A daily rate file", "A rates provider API", "Entered by hand"],
  ["When is the rate fixed?", "When the invoice is issued", "When it is paid"],
  ["Should existing invoices be converted?", "No, keep them in EUR", "Yes, backfill them"],
  ["Who can change a rate by hand?", "Nobody", "Admins only"],
].map(([question = "", ...options]) => ({ question, options, default_option: options[0] ?? "" }));

const stuckAt: Record<string, Activity | undefined> = {
  wait: { kind: "reading", file: "InvoiceService.java" },
  lost: { kind: "retrying", attempt: 2, max: 10, status: null },
};

/** The run of every planning. Its log grows each time it is read. */
const PLAN_RUN = "planning-run";
const planLines: [LogPage["lines"][number]["kind"], string | null, string][] = [
  ["said", null, "I look at how invoices are made today, and where money is added up."],
  ["tool", "Glob", "src/**/*Invoice*"],
  ["tool", "Read", "InvoiceService.java"],
  ["said", null, "Totals are kept in cents without a currency. That touches the reports too."],
  ["tool", "Grep", "totalCents"],
  ["tool", "Read", "ReportBuilder.java"],
  ["tool", "StructuredOutput", ""],
];

const lastPlanRun = (projectId: string): Run => ({
  id: PLAN_RUN, project_id: projectId, task_id: null, kind: "plan", model: "sonnet", started_at: now() - 90_000, ended_at: now(), exit_status: "success",
  usage: { input_tokens: 9_000, output_tokens: 1_200, cache_read_tokens: 40_000, cache_write_tokens: 8_000, cost_usd: null }, created_at: now(), updated_at: now(),
});

function planLog(from: number | null): LogPage {
  const next = Math.min(planLines.length, (from ?? 0) + (from === null ? 3 : 1));
  const lines = planLines.slice(from ?? 0, next).map(([kind, tool, text], i) => ({ at: new Date().toISOString(), kind, tool, call: tool && `plan-${(from ?? 0) + i}`, parent: null, text }));
  return { lines, next, cut: false, more: false };
}

/** A planning run that takes a moment, with the same events and errors as the backend. */
async function planningRun(db: Db, projectId: string): Promise<void> {
  findProject(db, projectId);
  if (db.planning.has(projectId)) throw err("busy", "This project is already being planned.");
  const cancelled = new Promise<never>((_, reject) => {
    db.planning.set(projectId, () => reject(err("cancelled", "The run was cancelled.")));
  });
  try {
    for (let attempt = 1; attempt <= db.tries; attempt += 1) {
      const activity = db.stuck ?? { kind: "reading", file: "Invoice.java" };
      await events.planProgress.emit({ project_id: projectId, run_id: PLAN_RUN, attempt, activity });
      await Promise.race([cancelled, new Promise((resolve) => !db.stuck && setTimeout(resolve, 1200))]);
    }
  } finally {
    db.planning.delete(projectId);
  }
  if (db.broken) throw err("run_failed", "Claude Code is not signed in.");
}

/** Sizes any request the same way. */
async function sizeRequest(db: Db, projectId: string, typed: unknown): Promise<PlanDraft> {
  const request = String(typed ?? "").trim();
  if (!request) throw err("invalid", "Write what you want to build or change first.");
  await planningRun(db, projectId);
  const t = now();
  const draft = { project_id: projectId, request, answer: sizeAnswer, size: sizeAnswer.size, created_at: t, updated_at: t };
  db.plans.set(projectId, draft);
  return draft;
}

function findPlan(db: Db, projectId: string): PlanDraft {
  const draft = db.plans.get(projectId);
  if (!draft) throw err("not_found", "This project has no sized request.");
  return draft;
}

function changePlan(db: Db, projectId: string, change: Partial<PlanDraft>): PlanDraft {
  const draft = findPlan(db, projectId);
  if (draft.approved_at) throw err("invalid", "This plan is approved and can no longer be changed.");
  const changed = { ...draft, ...change, updated_at: now() };
  db.plans.set(projectId, changed);
  return changed;
}

async function askQuestions(db: Db, projectId: string): Promise<PlanDraft> {
  findPlan(db, projectId);
  await planningRun(db, projectId);
  return changePlan(db, projectId, { questions: db.unclear ? questions.map((asked) => ({ asked, answer: null })) : [] });
}

function answerQuestion(db: Db, projectId: string, index: number, answer: string): PlanDraft {
  const asked = findPlan(db, projectId).questions ?? [];
  if (!asked[index]?.asked.options.includes(answer)) throw err("invalid", "That answer is not one of the options.");
  const questions = asked.map((q, i) => (i === index ? { ...q, answer } : q));
  return changePlan(db, projectId, { questions, documents_at: null, roadmap_at: null });
}

const documentNames = { rules: "RULES.md", prd: "PRD.md", architecture: "ARCHITECTURE.md" };
type TextKind = keyof typeof documentNames;

const documentTexts: Record<TextKind, string> = {
  rules: `# Rules

- Every amount carries its currency. There is no default.
- Rates are stored with the invoice, never looked up again later.
- Convert only for display and for reports.
- Round half up, to the minor unit of the target currency.

## Check

\`\`\`bash
./gradlew test
\`\`\``,
  prd: `# Multi-currency invoicing

## Goal

Issue and collect invoices in the customer's own currency.

## In scope

- Currency on customers, invoices and lines
- Daily rates, fixed when the invoice is issued
- Totals per currency in reports

## Out of scope

- Paying one invoice in two currencies
- Converting old invoices`,
  architecture: `# Architecture

## New module: rates

Reads the daily file, keeps one row per day and pair.

## Invoice

All three columns are set on issue.

| Column | Type | Meaning |
| --- | --- | --- |
| \`currency\` | TEXT, not null | The currency of every amount on the invoice, as an ISO 4217 code |
| \`rate\` | NUMERIC | Units of the currency for one euro on the day the invoice was issued |
| \`rate_date\` | DATE | The day of the rate, which can be before the day of issue |

## API

Invoices REST v2 adds \`currency\` and \`rate\`. **Nothing is removed.**`,
};

const milestones: [title: string, goal: string, tasks: string[]][] = [
  [
    "Currency on every amount",
    "Every stored amount says which currency it is in.",
    ["Add currency to customers", "Add currency to invoice lines", "Backfill EUR on existing rows"],
  ],
  ["Rates module", "The rate of any day can be looked up.", ["Read the daily rate file", "Keep one rate per day and pair"]],
  ["Issue in any currency", "An invoice is issued in its customer's currency.", ["Fix the rate on issue", "Extend the invoices API"]],
  ["Reports and PDFs", "Reports and PDFs show the right currency.", ["Totals per currency in reports", "Currency on the PDF"]],
];

/** How many of the milestones, and of the tasks in each, a plan of each size has. */
const planSizes: Record<JobSize, [milestones: number, tasks: number]> = { small: [1, 1], medium: [2, 3], large: [4, 3] };

function plannedRoadmap(size: JobSize): Roadmap {
  let count = 0;
  const [parts, most] = planSizes[size];
  const planned = milestones.slice(0, parts).map(([title, goal, titles]) => {
    const tasks = titles.slice(0, most).map((name): PlannedTask => {
      count += 1;
      return {
        id: `T${count}`,
        title: name,
        description: `${name}, with a migration that can be undone. Leave the public API as it is.`,
        tags: ["db"],
        size: "m",
        scope_paths: ["src/main/java/com/acme/billing/**"],
        context_files: [],
        acceptance_criteria: ["`./gradlew test` passes."],
        depends_on: count > 1 ? [`T${count - 1}`] : [],
        token_estimate: 300_000,
      };
    });
    return { title, goal, tasks, token_estimate: tasks.length * 300_000 };
  });
  return { milestones: planned, token_estimate: count * 300_000 };
}

/** Every version of a project's document, oldest first. */
function versionsOf(db: Db, projectId: string, kind: TextKind): PlanDocumentVersion[] {
  const key = `${findProject(db, projectId).project.id}/${kind}`;
  const versions = db.documents.get(key) ?? [];
  db.documents.set(key, versions);
  return versions;
}

function saveDocument(db: Db, projectId: string, kind: TextKind, content: string): void {
  const versions = versionsOf(db, projectId, kind);
  if (versions.at(-1)?.content === content) return;
  versions.push({ version: versions.length + 1, content, created_at: now() });
  const path = `.lodestone/docs/${documentNames[kind]}`;
  db.events.push(event(projectId, "document.saved", 0, { path, version: versions.length }));
}

function readDocument(db: Db, projectId: string, kind: TextKind): PlanDocument | null {
  const latest = versionsOf(db, projectId, kind).at(-1);
  if (!latest) return null;
  const { version, content, created_at } = latest;
  return { kind, name: documentNames[kind], version, content, updated_at: created_at };
}

async function writeDocuments(db: Db, projectId: string): Promise<WrittenPlan> {
  findPlan(db, projectId);
  const documents_at = now();
  await planningRun(db, projectId);
  for (const kind of textKinds) saveDocument(db, projectId, kind, documentTexts[kind]);
  return { draft: changePlan(db, projectId, { documents_at, roadmap_at: null }), kept: [] };
}

async function writeRoadmap(db: Db, projectId: string): Promise<PlanDraft> {
  findPlan(db, projectId);
  const roadmap_at = now();
  await planningRun(db, projectId);
  return changePlan(db, projectId, { roadmap_at });
}

const textKinds = Object.keys(documentNames) as TextKind[];

function readPlan(db: Db, projectId: string): WrittenDocuments {
  const draft = db.plans.get(projectId);
  const own = ownRoadmaps.get(projectId);
  const isOwn = own && own.at === draft?.roadmap_at;
  return {
    documents: textKinds.map((kind) => readDocument(db, projectId, kind)).filter((d) => d !== null),
    roadmap: isOwn ? own.roadmap : draft?.roadmap_at ? plannedRoadmap(draft.size) : null,
    roadmap_version: isOwn ? own.version : (draft?.roadmap_at ?? null),
    roadmap_problems: [],
  };
}

/** The tasks that the user changed before the approval, by project, each for one written plan. */
const ownRoadmaps = new Map<string, { at: number; version: number; roadmap: Roadmap }>();

function saveRoadmap(db: Db, projectId: string, roadmap: Roadmap, version: number): PlanDraft {
  const at = findPlan(db, projectId).roadmap_at ?? 0;
  if (readPlan(db, projectId).roadmap_version !== version) throw err("changed", "roadmap.json has changed. Look at it again.");
  for (const task of roadmap.milestones.flatMap((m) => m.tasks)) checkOne(task);
  const milestones = roadmap.milestones.map((m) => ({ ...m, token_estimate: m.tasks.reduce((n, t) => n + t.token_estimate, 0) }));
  ownRoadmaps.set(projectId, { at, version: version + 1, roadmap: { milestones, token_estimate: milestones.reduce((n, m) => n + m.token_estimate, 0) } });
  return changePlan(db, projectId, { roadmap_own: true });
}

function checkOne(task: PlannedTask) {
  if (!task.title) throw err("invalid", `Task ${task.id} has no title.`);
  if (task.acceptance_criteria.length === 0) throw err("invalid", `Task ${task.id} has no acceptance criteria.`);
  if (task.scope_paths.length === 0 && !isResearch(task)) throw err("invalid", `Task ${task.id} has no scope.`);
}

/** The lists that hold the tasks of a project. */
const listsOf = (db: Db, projectId: string) => [db.earlier.get(projectId)?.tasks ?? [], ...(db.approved.get(projectId) ?? []).map((m) => m.tasks)];

function saveTask(db: Db, taskId: string | null, milestoneId: string, planned: PlannedTask): Task {
  checkOne(planned);
  const words: Partial<PlannedTask> = { ...planned };
  delete words.id;
  if (taskId) return Object.assign(findTask(db, taskId), words, { updated_at: now() });
  for (const { project } of db.projects) {
    const approved = db.approved.get(project.id)?.find((m) => m.milestone.id === milestoneId);
    if (!approved) continue;
    const { tasks } = boardOf(db, project.id);
    const number = Math.max(0, ...tasks.map((t) => Number(t.key.split("-").at(-1)))) + 1;
    const [first] = approved.tasks;
    if (!first) continue;
    const task: Task = { ...first, ...words, id: id("ta"), key: `${project.key_prefix}-${number}`, status: "todo", status_reason: null, attempts: 0, order: approved.tasks.length, summary: null, commit_sha: null, created_at: now(), updated_at: now() };
    approved.tasks.push(task);
    return task;
  }
  throw err("not_found", "That milestone no longer exists.");
}

/** Turns the plan into tasks, numbered on from the project's last one. Each run of the mock writes a new version. */
/** The branch of each task of a project. */
function branchNames(db: Db, projectId: string): string[] {
  const { milestones, tasks } = boardOf(db, projectId);
  return tasks.map((t) => milestones.find((m) => m.id === t.milestone_id)?.branch ?? "lodestone/tasks");
}

function approvePlan(db: Db, projectId: string, version: number, chosen?: BranchChoice | null): PlanDraft {
  const row = findProject(db, projectId);
  const { roadmap, roadmap_version } = readPlan(db, projectId);
  if (!roadmap) throw err("invalid", "This plan has no roadmap yet.");
  if (roadmap_version !== version) {
    throw err("changed", "The roadmap has changed since you read it. Look at it again, then approve it.");
  }
  const plan = db.plans.get(projectId);
  // One that is approved already is refused below.
  const branch = !plan || plan.approved_at ? "" : takeBranch(db.branches, row.project, plan.request, branchNames(db, projectId), chosen);
  const t = now();
  const draft = changePlan(db, projectId, { approved_at: t });
  endPlans(db.walks, projectId, false);
  forgetPlanned(db.inbox, projectId, draft.request);
  const times = { created_at: t, updated_at: t };
  const first = row.tasks_total;
  const taskIds = new Map(roadmap.milestones.flatMap((m) => m.tasks).map((task) => [task.id, id("ta")]));
  const approved = roadmap.milestones.map(({ title, goal, tasks }, order): ApprovedMilestone => {
    const milestone = {
      id: id("mi"),
      project_id: projectId,
      title,
      goal,
      order,
      branch,
      status: "todo" as const,
      ...times,
    };
    return {
      milestone,
      tasks: tasks.map((task, i) => ({
        ...task,
        id: taskIds.get(task.id) ?? "",
        key: `${row.project.key_prefix}-${first + Number(task.id.slice(1))}`,
        project_id: projectId,
        milestone_id: milestone.id,
        depends_on: task.depends_on.map((d) => taskIds.get(d) ?? ""),
        status: "todo",
        attempts: 0,
        order: i,
        ...times,
      })),
    };
  });
  db.approved.set(projectId, approved);
  row.tasks_total += taskIds.size;
  db.events.push(event(projectId, "plan.approved", 0, { milestones: approved.length, tasks: taskIds.size }));
  return draft;
}

const isOver = ({ status }: Task) => status === "done" || status === "skipped";

/** Nobody works on it any more, and nothing starts it again by itself. */
const hasEnded = (task: Task) => isOver(task) || ["failed", "blocked", "needs_human"].includes(task.status);

/** Works on a task with the same steps, statuses and events as the backend, only faster. False when it was stopped. */
async function runTask(db: Db, task: Task, stopped: Promise<"stopped">): Promise<boolean> {
  const project_id = task.project_id;
  const step = async (attempt: number, name: TaskStep, activity: Activity | null, stays = false) => {
    task.status = name === "checking" ? "verifying" : "in_progress";
    await events.taskProgress.emit({ project_id, task_id: task.id, attempt, step: name, activity });
    const end = await Promise.race([stopped, new Promise((resolve) => !stays && setTimeout(resolve, db.quick === task.key ? 0 : 700))]);
    return end !== "stopped";
  };
  let goesOn = await step(1, "preparing", null);
  for (let attempt = 1; goesOn && attempt <= (db.refused ? 2 : 1); attempt += 1) {
    goesOn = await step(attempt, "working", { kind: "editing", file: "Invoice.java" }, db.endless);
    goesOn &&= await step(attempt, "checking", null);
    if (goesOn) task.attempts = attempt;
  }
  if (!goesOn) {
    if (task.status !== "paused" && task.status !== "needs_human") task.status = "ready";
    return false;
  }
  const reason = "Tests: ./gradlew test ended with code 1 after 21.4 s.";
  Object.assign(
    task,
    db.refused
      ? { status: "needs_human", status_reason: reason }
      : { status: "done", commit_sha: "4f1c2ab90d3e", summary: "Added the currency." },
  );
  return true;
}

/** Works on the tasks of a project one after the other, until none is left or it is paused. */
async function workOn(db: Db, projectId: string): Promise<void> {
  const row = findProject(db, projectId);
  const { project } = row;
  let stop = () => {};
  const stopped = new Promise<"stopped">((resolve) => (stop = () => resolve("stopped")));
  db.working.set(projectId, stop);
  const all = () => (db.approved.get(projectId) ?? []).flatMap((m) => m.tasks);
  const chosen = () => all().filter((t) => db.chosen.get(projectId)?.has(t.id) ?? true);
  // A task can need one of another project.
  const needs = (task: Task) => [...db.approved.values()].flat().flatMap((m) => m.tasks).filter((t) => task.depends_on.includes(t.id) && !isOver(t));
  const waits = (task: Task) => needs(task).length > 0;
  while (project.status === "running") {
    const tasks = chosen();
    tasks.filter((t) => t.status === "todo" && !waits(t)).forEach((t) => (t.status = "ready"));
    const next = tasks.find((t) => t.status === "ready");
    const elsewhere = tasks.flatMap((t) => (t.status === "todo" ? needs(t).filter((n) => n.project_id !== projectId) : []))[0];
    const status_reason = !next && elsewhere ? `Waits for ${elsewhere.key} in ${findProject(db, elsewhere.project_id).project.name}.` : null;
    if (project.status_reason !== status_reason) {
      Object.assign(project, { status_reason });
      await events.workChanged.emit({ project_id: projectId });
    }
    if (status_reason) {
      if ((await Promise.race([stopped, new Promise((resolve) => setTimeout(resolve, 200))])) === "stopped") break;
      continue;
    }
    if (!next) {
      const stuck = tasks.find((t) => t.status === "needs_human");
      Object.assign(
        project,
        stuck
          ? { status: "paused", status_reason: `${stuck.key} needs you.` }
          : { status: all().every(isOver) ? "completed" : "paused", status_reason: null },
      );
      if (!stuck) db.chosen.delete(projectId);
      break;
    }
    if (!(await runTask(db, next, stopped))) {
      const why = { paused: "is paused", needs_human: "needs you" }[next.status as string];
      if (why && project.status === "running") Object.assign(project, { status: "paused", status_reason: `${next.key} ${why}.` });
      break;
    }
    if (isOver(next)) row.tasks_done += 1;
    await events.workChanged.emit({ project_id: projectId });
  }
  db.working.delete(projectId);
  await events.workChanged.emit({ project_id: projectId });
}

function startProject(db: Db, projectId: string, onlyTask?: string): Project {
  const { project } = findProject(db, projectId);
  if (!db.health.claude.found) throw err("claude_missing", "Claude Code was not found. Open Setup to find it.");
  if (!project.trusted_at) {
    throw err("not_trusted", "Lodestone needs your trust in this project before it runs anything of it.");
  }
  if (boardOf(db, projectId).tasks.every(isOver)) {
    throw err("invalid", "This project has no task left to do.");
  }
  const chosen = db.chosen.get(projectId);
  if (!onlyTask) db.chosen.delete(projectId);
  else if (chosen || project.status !== "running") db.chosen.set(projectId, new Set([...(chosen ?? []), onlyTask]));
  Object.assign(project, { status: "running", status_reason: null });
  // What a project has from the start only shows screens: nobody works on it.
  if (db.approved.has(projectId) && !db.working.has(projectId)) void workOn(db, projectId);
  return project;
}

/** What is attached to each request, by its place. */
const attachedFiles = new Map<string, AttachedFile[]>();
const attachedTo = (to: AttachedTo) => attachedFiles.get(`${to.kind}-${to.id}`) ?? [];
let nextFile = 1;

function attachIn(to: AttachedTo, names: string[]) {
  const secret = names.find((name) => name.startsWith(".env"));
  if (secret) throw err("invalid", `${secret} cannot be read: a file with this name can hold secrets.`);
  const media = (name: string) => (/\.(png|jpe?g|gif|webp)$/.test(name) ? "image/png" : null);
  const files = [...attachedTo(to), ...names.map((name) => ({ id: nextFile++, name, media_type: media(name), bytes: 2_400 }))];
  attachedFiles.set(`${to.kind}-${to.id}`, files);
  return { files, notes: [] };
}

/** One task of a request, in a milestone and on a branch of its own. */
function doRequest(db: Db, projectId: string, request: string, way: TaskWay, chosen?: BranchChoice | null): Task {
  const row = findProject(db, projectId);
  if (!row.project.trusted_at) throw err("not_trusted", "Lodestone needs your trust in this project before it runs anything of it.");
  const t = now();
  const times = { created_at: t, updated_at: t };
  const title = request.split("\n")[0] ?? request;
  const branch = takeBranch(db.branches, row.project, request, branchNames(db, projectId), chosen);
  const milestone = { id: id("mi"), project_id: projectId, title, goal: "A request of its own, without a plan.", order: 99, branch, status: "todo" as const, ...times };
  const task: Task = {
    id: id("ta"), key: `${row.project.key_prefix}-${row.tasks_total + 1}`, project_id: projectId, milestone_id: milestone.id, title,
    description: title === request ? "" : request, tags: [], size: "s", way, scope_paths: ["**"], context_files: [],
    acceptance_criteria: ["It does what the request says, and nothing else."], depends_on: [], token_estimate: 0, status: "ready", attempts: 0, order: 0, ...times,
  };
  db.approved.set(projectId, [...(db.approved.get(projectId) ?? []), { milestone, tasks: [task] }]);
  row.tasks_total += 1;
  startProject(db, projectId, task.id);
  return task;
}

function pauseProject(db: Db, projectId: string): Project {
  const { project } = findProject(db, projectId);
  if (project.status === "running") Object.assign(project, { status: "paused", status_reason: null });
  return project;
}

/** The task of one project in a request for several, in a milestone of its own. */
function addPart(db: Db, project: Project, plan: PartPlan, depends_on: string[]): Task {
  const row = findProject(db, project.id);
  const times = { created_at: now(), updated_at: now() };
  const milestone = { id: id("mi"), project_id: project.id, title: plan.title, goal: "", order: 9, branch: "", status: "todo" as const, ...times };
  const key = `${project.key_prefix}-${row.tasks_total + 1}`;
  const task: Task = { ...plan, id: id("ta"), key, project_id: project.id, milestone_id: milestone.id, depends_on, status: "todo", attempts: 0, order: 0, ...times };
  db.approved.set(project.id, [...(db.approved.get(project.id) ?? []), { milestone, tasks: [task] }]);
  row.tasks_total += 1;
  // Approving starts nothing, also in a project that is at work.
  if (project.status === "running" && !db.chosen.has(project.id)) {
    const others = boardOf(db, project.id).tasks.filter((t) => t.id !== task.id);
    db.chosen.set(project.id, new Set(others.map((t) => t.id)));
  }
  return task;
}

function findTask(db: Db, taskId: unknown): Task {
  const task = db.projects.flatMap(({ project }) => boardOf(db, project.id).tasks).find((t) => t.id === taskId);
  if (!task) throw err("not_found", "That task no longer exists.");
  return task;
}

function retryTask(db: Db, taskId: string, feedback: string, keep = false): Task {
  const task = findTask(db, taskId);
  if (!["needs_human", "failed", "blocked", "ready"].includes(task.status)) {
    throw err("invalid", `${task.key} cannot be tried again: it is ${task.status}.`);
  }
  const words = feedback.trim() || null;
  notTooLong("feedback", words ?? "");
  const said = words && `You said: ${words}`;
  const status_reason = keep ? ["It goes on with the work of the last try.", said].filter(Boolean).join(" ") : said;
  return Object.assign(task, { status: "ready", status_reason, feedback: words, attempts: 0, updated_at: now() });
}

/** What the user decides about a task: it is left out, or done as it is. */
function decideTask(db: Db, taskId: unknown, status: "skipped" | "done"): Task {
  const task = findTask(db, taskId);
  if (task.status === "in_progress" || task.status === "verifying") {
    throw err("invalid", `${task.key} is being worked on. Stop it first.`);
  }
  const commit_sha = status === "done" && patchOf(task) ? "93d0c1e27ab4" : null;
  const status_reason = status === "done" ? "You marked it as done." : null;
  Object.assign(task, { status, commit_sha, status_reason, updated_at: now() });
  const row = findProject(db, task.project_id);
  row.tasks_done += 1;
  const { tasks } = boardOf(db, task.project_id);
  const waits = (t: Task) => tasks.some((other) => t.depends_on.includes(other.id) && !isOver(other));
  tasks.filter((t) => t.status === "todo" && t.depends_on.length > 0 && !waits(t)).forEach((t) => (t.status = "ready"));
  if (row.project.status === "paused") row.project.status_reason = null;
  return task;
}

const mockPatch = `diff --git a/src/main/java/acme/IdempotencyFilter.java b/src/main/java/acme/IdempotencyFilter.java
index 3c1f2aa..91be04d 100644
--- a/src/main/java/acme/IdempotencyFilter.java
+++ b/src/main/java/acme/IdempotencyFilter.java
@@ -41,4 +41,11 @@ doFilterInternal(
 String key = request.getHeader("Idempotency-Key");
+if (key != null) {
+  var stored = store.find(key, hash(request));
+  if (stored.isPresent()) {
+    stored.get().writeTo(response);
+    return;
+  }
+}
 chain.doFilter(request, response);
diff --git a/src/main/java/acme/IdempotencyStore.java b/src/main/java/acme/IdempotencyStore.java
new file mode 100644
--- /dev/null
+++ b/src/main/java/acme/IdempotencyStore.java
@@ -0,0 +1 @@
+public record StoredResponse(int status, byte[] body) {}
`;

/** What research found out for a task, as it is now. */
function researchOf(db: Db, task: Task): ResearchDocument | null {
  const latest = db.research.get(task.id)?.at(-1);
  if (!latest || !isResearch(task)) return null;
  const { version, content, created_at } = latest;
  const path = researchPath(task.key);
  const title = /^# (.+)$/m.exec(content)?.[1] ?? "Research";
  const short = /^## In short\s+([^#]+)/m.exec(content)?.[1]?.trim() ?? "";
  const document: PlanDocument = { kind: "research", name: path.split("/").at(-1) ?? "", version, content, updated_at: created_at };
  return { id: task.id, path, title, short, task_id: task.id, task_key: task.key, document };
}

/** The change of a task that somebody worked on. */
function patchOf(task: Task): string | null {
  if (isResearch(task)) return null;
  if (task.status_reason?.startsWith("Nothing was changed")) return "";
  const worked = task.commit_sha || ["in_progress", "verifying", "paused", "needs_human", "failed"].includes(task.status);
  return worked ? mockPatch : null;
}

function reportOf(task: Task, passed: boolean): Report {
  const criteria = task.acceptance_criteria.map((_, i) => {
    const met = passed || i < 2;
    return { number: i + 1, met, reason: met ? "IdempotencyTest covers it." : "No test and no code for it." };
  });
  const met = criteria.filter((c) => c.met).length;
  if (isResearch(task)) {
    criteria.forEach((c) => (c.reason = c.met ? "The part Result says it." : "The result does not say it."));
    return { checks: [{ kind: "review", status: passed ? "passed" : "failed", detail: `${met} of ${criteria.length} criteria met.` }], criteria };
  }
  const output = "IdempotencyTest > replays the first response PASSED\nIdempotencyTest > expires after 24 hours FAILED";
  const design: Report["checks"] = passed
    ? [{
        kind: "design", status: "passed", detail: "Nothing to correct, 1 could be better. From the code, without pictures.",
        output: "1. Could be better: InvoiceTable.tsx, the head of the column \"Due\": Only the arrow says which way it is sorted. Instead: Also set aria-sort.",
      }]
    : [{ kind: "design", status: "skipped", detail: "waits for the acceptance review" }];
  return {
    checks: [
      { kind: "scope", status: "passed", detail: "2 files, all inside its paths" },
      { kind: "build", status: "passed", detail: "./gradlew build, 21 s" },
      passed
        ? { kind: "test", status: "passed", detail: "./gradlew test, 34 s" }
        : { kind: "test", status: "failed", detail: "./gradlew test ended with code 1 after 21.4 s.", output },
      { kind: "review", status: passed ? "passed" : "failed", detail: `${met} of ${criteria.length} criteria met` },
      ...(task.tags.includes("ui") ? design : []),
    ],
    criteria,
  };
}

/** The command that is started for pictures, if some are taken. */
const devServerOf = ({ design_review = true, design_screenshots = false, dev_server = null }: Project["settings"]) =>
  design_review && design_screenshots ? dev_server : null;

/** The runs a task in this state has had: for each attempt the work, and the review of it. */
function runsOf(task: Task): Run[] {
  const active = ["in_progress", "verifying", "paused"].includes(task.status);
  const count = task.attempts + (active ? 1 : 0);
  const work: RunKind = isResearch(task) ? "research" : "execute";
  return Array.from({ length: count }, (_, i): Run[] => {
    const started_at = task.updated_at - (count - 1 - i) * 9 * 60_000;
    const last = i === count - 1;
    const run = (kind: RunKind, from: number, change: Partial<Run>): Run => ({
      id: `${task.id}-${i + 1}-${kind}`,
      project_id: task.project_id,
      task_id: task.id,
      kind,
      model: "sonnet",
      started_at: from,
      ended_at: from + 4 * 60_000,
      exit_status: "success",
      usage: { input_tokens: 21_000, output_tokens: 9_400, cache_read_tokens: 510_000, cache_write_tokens: 61_000, cost_usd: null },
      created_at: from,
      updated_at: from,
      ...change,
    });
    const open = task.status === "paused" ? { exit_status: "paused" as const } : { ended_at: null, exit_status: "running" as const };
    const overview = i === 0 ? [run("summarize", started_at - 30_000, { ended_at: started_at - 5_000, model: "haiku" })] : [];
    if (last && task.status === "verifying") {
      return [...overview, run(work, started_at, {}), run("verify", started_at + 5 * 60_000, { ...open, model: "haiku" })];
    }
    if (last && active) return [...overview, run(work, started_at, open)];
    // Nobody looks at the work of a session that was stopped.
    if (last && task.status_reason?.startsWith("The same error")) return [...overview, run(work, started_at, { exit_status: "loop_detected" })];
    const report = reportOf(task, last && task.status === "done");
    return [...overview, run(work, started_at, { report }), run("verify", started_at + 5 * 60_000, { model: "haiku" })];
  }).flat();
}

/** From the first of these runs to the last. */
function timesOf(task: Task): TaskTimes | null {
  const runs = runsOf(task);
  if (runs.length === 0) return null;
  const goesOn = runs.some((r) => r.ended_at == null);
  return { task_id: task.id, from: Math.min(...runs.map((r) => r.started_at)), until: goesOn ? null : Math.max(...runs.map((r) => r.ended_at ?? 0)) };
}

/** What was done in the week that begins at `from`. The tasks that are done are spread over the weeks, eight in each. */
function weekReport(db: Db, workspaceId: string, projectId: string | null, from: number, until: number): WorkReport {
  const today = new Date();
  const monday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - ((today.getDay() + 6) % 7)).getTime();
  const weeksAgo = Math.round((monday - from) / 604_800_000);
  const rows = db.projects.filter((p) => (projectId ? p.project.id === projectId : p.project.workspace_id === workspaceId));
  const end = Math.min(until, now());
  const projects = rows.map(({ project }): ProjectReport => {
    const all = boardOf(db, project.id).tasks;
    const done = all.filter((t) => t.status === "done").toReversed().slice(weeksAgo * 8, weeksAgo * 8 + 8);
    const open = weeksAgo === 0 ? all.filter((t) => t.status === "in_progress" || t.status === "needs_human") : [];
    const effort = (t: Task, i: number) => ({ time: (14 + i * 9) * 60_000, tokens: t.token_estimate + i * 1_300, cost_usd: (t.token_estimate / 1_000_000) * 7.9 });
    const tasks = [...done, ...open].map((t, i) => ({
      id: t.id, key: t.key, title: t.title, attempts: i === 2 ? 2 : 1, effort: effort(t, i),
      done_at: t.status === "done" ? from + ((end - from) / 9) * (i + 1) : null, commit: t.status === "done" ? (t.commit_sha ?? null) : null,
    }));
    const late = done[2];
    const failures = [
      ...(late ? [{ task_id: late.id, key: late.key, at: from + (end - from) / 4, exit_status: "success" as const, reason: "Tests: ./gradlew test ended with code 1 after 21.4 s.", status: late.status }] : []),
      ...open.filter((t) => t.status === "needs_human").map((t) => ({ task_id: t.id, key: t.key, at: end, exit_status: "max_turns" as const, reason: "", status: t.status })),
    ];
    const planning = tasks.length > 0 ? { time: 380_000, tokens: 88_000, cost_usd: 0.7 } : { time: 0, tokens: 0, cost_usd: 0 };
    return { project_id: project.id, name: project.name, tasks, other: planning, failures };
  });
  return { projects, other: { time: 0, tokens: projectId || weeksAgo > 0 ? 0 : 41_000, cost_usd: projectId || weeksAgo > 0 ? 0 : 0.31 } };
}

/** The chain that needs the most tokens. Unlike the backend, only dependencies count, and not the milestones before. */
function criticalPath({ tasks }: Board): CriticalPath {
  const open = tasks.filter((t) => !isOver(t));
  const chain = (task: Task): Task[] => {
    const before = open.filter((t) => task.depends_on.includes(t.id)).map(chain);
    return [...before.reduce((a, b) => (b.length > a.length ? b : a), []), task];
  };
  const longest = open.map(chain).reduce((a, b) => (b.length > a.length ? b : a), []);
  return { tasks: longest.map((t) => t.id), tokens: longest.reduce((sum, t) => sum + t.token_estimate, 0) };
}

/** What a run that did the work was told. */
function packetOf(db: Db, runId: string): Packet | null {
  if (!/-(execute|research)$/.test(runId)) return null;
  const task = findTask(db, runId.split("-").slice(0, -2).join("-"));
  const attempt = Number(runId.split("-").at(-2));
  const before = boardOf(db, task.project_id).tasks.filter((t) => task.depends_on.includes(t.id));
  const criteria = task.acceptance_criteria.map((c, i) => `${i + 1}. ${c}`).join("\n");
  const texts: [PartKind, string, string][] = [
    ["rules", "RULES.md", "# Rules\n\n- Java 21 and Spring Boot. Run `./gradlew build` before you finish.\n- Money is a number of cents, never a float.\n- Every endpoint has a test for its errors."],
    ["architecture", "ARCHITECTURE.md", "# Architecture\n\nFilters come first, then controllers, then services. Only services talk to the database."],
    ["task", "from the approved plan", `${task.title}\n\n${task.description}\n\n${criteria}\n\n${task.scope_paths.map((p) => `- ${p}`).join("\n")}`],
    ["dependencies", before.map((t) => t.key).join(", "), before.map((t) => `${t.key}, ${t.title}:\nThe table is there, with an index on the key.`).join("\n\n")],
    ["research", "Compare ways to keep idempotency keys", task.depends_on.includes("task-33") ? `${researchPath("BIL-33")}, for this task:\n${researchText}` : ""],
    ["links", "1 link that this task touches", task.id === "task-32" ? "web-app calls the API of this project: Invoices REST v2:\nInvoiceLine.amountMinor is a whole number of minor units." : ""],
    ["messages", "shared-lib: Money.format is now exported.", task.id === "task-31" ? "From shared-lib, by its task SHA-8:\nMoney.format is now exported." : ""],
    ["map", "3 of 214 files, the closest first", "- src/main/java/acme/IdempotencyFilter.java: Answers a repeated request with its first response.\n    public class IdempotencyFilter extends OncePerRequestFilter\n      protected void doFilterInternal(HttpServletRequest request, HttpServletResponse response, FilterChain chain)\n- src/main/java/acme/InvoiceController.java: The endpoints for invoices.\n    public class InvoiceController\n      public Invoice create(NewInvoice invoice)\n- README.md: billing-api\n211 more files are not listed."],
  ];
  if (attempt > 1) texts.push(["problems", `what was found in attempt ${attempt - 1}`, "Tests: ./gradlew test ended with code 1 after 21.4 s.\nIdempotencyTest > expires after 24 hours FAILED"]);
  texts.push(["instructions", "how to work, and the commands that check it", "Make the smallest change that finishes the task. Afterwards these commands are run:\n\n- `./gradlew build`\n- `./gradlew test`"]);
  const parts = texts.filter(([, , text]) => text !== "");
  return {
    // The list has the problems before the instructions, but they are sent after them.
    prompt: parts.toSorted(([a], [b]) => Number(a === "problems") - Number(b === "problems")).map(([, , text]) => text).join("\n\n"),
    parts: parts.map(([kind, note, text]) => ({ kind, note, tokens: Math.ceil(text.length / 4) })),
  };
}

/** [kind, tool, text, the call of the subagent that did it, its own call] */
type MockLine = [LogKind, string | null, string, string?, string?];

const mockLog: MockLine[] = [
  ["said", null, "The key table exists. Next I return the stored response when a key repeats."],
  ["tool", "Read", "IdempotencyFilter.java"],
  ["output", null, "package acme;"],
  ["tool", "Edit", "IdempotencyFilter.java"],
  ["tool", "Write", "IdempotencyStore.java"],
  ["tool", "Bash", "./gradlew compileJava"],
  ["output", null, "BUILD SUCCESSFUL in 6s"],
  ["tool", "Bash", "./gradlew test --tests IdempotencyTest"],
  ["error", null, "IdempotencyTest > expires after 24 hours FAILED"],
  ["said", null, "One test fails: old keys are still found. I look at the time they are stored with."],
  ["tool", "Grep", "created_at"],
  ["tool", "Edit", "IdempotencyStore.java"],
];

/** What comes after that when the session starts two subagents. They work at the same time, so their lines are mixed. */
const twoSubagents: MockLine[] = [
  ["tool", "Agent", "test-writer: cover replay and conflict", undefined, "tests"],
  ["tool", "Agent", "doc-writer: describe the 409 answer", undefined, "docs"],
  ["tool", "Read", "InvoiceControllerTest.java", "tests"],
  ["tool", "Read", "docs/api/invoices.md", "docs"],
  ["tool", "Edit", "IdempotencyTest.java", "tests"],
  ["said", null, "The 409 answer is not described yet.", "docs"],
  ["tool", "Edit", "docs/api/invoices.md", "docs"],
  ["tool", "Bash", "./gradlew test --tests IdempotencyTest", "tests", "run"],
  ["output", null, "12 passed", "tests", "run"],
  ["output", null, "The 409 answer has its own part now.", undefined, "docs"],
  ["output", null, "Replay and conflict have a test each.", undefined, "tests"],
];

/** The files that each step of the mock's log changed, by its place in the log. */
const changedIn: Record<number, string[]> = {
  3: ["src/main/java/acme/IdempotencyFilter.java"],
  4: ["src/main/java/acme/IdempotencyStore.java", "src/test/java/acme/IdempotencyTest.java", "docs/api/invoices.md"],
  11: ["src/main/java/acme/IdempotencyStore.java"],
};

/** A name that no pane has room for. */
const longName = (i: number) => `src/main/java/acme/billing/IdempotentInvoiceCreationRequestFingerprintCalculator${i}.java`;

/** What was kept of a task's files: at the start of each attempt, and after each step that changed some. */
function checkpointsOf(db: Db, task: Task): Checkpoint[] {
  if (isOver(task)) return [];
  const { list, grows } = db.kept.get(task.id) ?? { list: [], grows: true };
  if (!patchOf(task) || !grows) return list;
  const last = list.at(-1)?.created_at ?? 0;
  const since = runsOf(task).filter((r) => r.kind === "execute").flatMap((run): Checkpoint[] => {
    const attempt = Number(run.id.split("-").at(-2));
    const kept = (step: number, change: Partial<Checkpoint>): Checkpoint => ({
      id: `${run.id}-${step}`,
      task_id: task.id,
      run_id: run.id,
      kind: "edit",
      attempt,
      commit_sha: `${attempt}${step}`.padEnd(40, "c"),
      call: String(step),
      message: `${run.id}-message-${step}`,
      files: changedIn[step] ?? [],
      created_at: run.started_at + step * 20_000,
      ...change,
    });
    const many = db.crowded && task.status === "in_progress" ? Array.from({ length: 200 }, (_, i) => kept(100 + i, { files: [longName(i)], created_at: run.started_at + 80_000 + i * 700 })) : [];
    const start = kept(-1, { kind: "start", call: null, message: null, created_at: run.started_at });
    return [start, kept(3, {}), kept(4, {}), ...many, kept(11, {})];
  });
  return [...list, ...since.filter((c) => c.created_at > last && c.created_at <= now())];
}

/** Puts the files of a task back, after it kept what is there. The mock has no files, so only the task changes. */
async function goBack(db: Db, taskId: string, checkpointId: string, how: GoBack, prompt: string | null): Promise<Task> {
  const task = findTask(db, taskId);
  if (!["in_progress", "verifying", "paused", "failed", "needs_human"].includes(task.status)) {
    throw err("invalid", `${task.key} cannot go back: it is ${task.status}.`);
  }
  const list = checkpointsOf(db, task);
  const to = list.find((c) => c.id === checkpointId);
  if (!to) throw err("not_found", "That checkpoint no longer exists.");
  const words = prompt?.trim() ?? "";
  if (how === "retry" && !words) throw err("invalid", "Write a prompt first.");
  notTooLong("prompt", words);
  if (["in_progress", "verifying"].includes(task.status)) {
    // As in the backend, the session is ended first, and until the files are back the task needs a person.
    db.kept.set(task.id, { list, grows: false });
    Object.assign(task, { status: "needs_human", status_reason: "You cancelled it." });
    db.working.get(task.project_id)?.();
    await events.workChanged.emit({ project_id: task.project_id });
    await new Promise((resolve) => setTimeout(resolve, 600));
  }
  const before: Checkpoint = { ...(list.at(-1) ?? to), id: id("ck"), kind: "before", call: null, files: [], created_at: now() };
  const again = how !== "files";
  // The mock numbers the runs of a new session like those before.
  const old = (c: Checkpoint) => (again ? { ...c, id: `${c.id}-old`, run_id: `${c.run_id}-old` } : c);
  db.kept.set(task.id, { list: [...list, before].map(old), grows: again });
  if (how === "retry") task.description = words;
  if (again) Object.assign(task, { status: "ready", status_reason: null, attempts: 0 });
  else Object.assign(task, { status: "paused", status_reason: "Its files are back at a checkpoint." });
  task.updated_at = now();
  if (again && !isReal(db, task)) seemToStart(db, task);
  return task;
}

/** Whether somebody works on the project of a task. What a project has from the start only shows screens. */
const isReal = (db: Db, task: Task) => (db.approved.get(task.project_id) ?? []).some((m) => m.tasks.includes(task));

/** Nobody works on a sample, so it only looks as if it starts. */
function seemToStart(db: Db, task: Task): void {
  const { project } = findProject(db, task.project_id);
  project.trusted_at ??= now();
  setTimeout(() => {
    if (task.status !== "ready") return;
    Object.assign(task, { status: "in_progress", updated_at: now() });
    void events.workChanged.emit({ project_id: project.id });
  }, 1500);
}

/** What the session of a task waits to be allowed. */
function asksOf(db: Db, task: Task): Permission[] {
  if (task.id !== db.projects.flatMap(({ project }) => boardOf(db, project.id).tasks).find((t) => t.status === "in_progress")?.id) return [];
  const { project } = findProject(db, task.project_id);
  return db.asking.map((what) => ({
      id: `ask-${what}`,
      run_id: `${task.id}-${task.attempts + 1}-execute`,
      task_id: task.id,
      task_key: task.key,
      project_id: project.id,
      project: project.name,
      workspace_id: project.workspace_id,
      tool: "Bash",
      what,
      why: "It would work outside this folder, maybe on another computer.",
      asked_at: db.asked_at,
      until: db.asked_at + 20 * 60_000,
  }));
}

/** The backend counts characters, not what JavaScript counts. */
function notTooLong(what: string, text: string): void {
  if ([...text].length > 4000) throw err("invalid", `Use at most 4000 characters for the ${what}.`);
}

const messagesOf = (db: Db, task: Task) => db.messages.filter((m) => m.task_id === task.id);

/** The step that runs ends after a few seconds. Then the session reads the message. */
function sayTo(db: Db, taskId: string, text: string): TaskMessage {
  const task = findTask(db, taskId);
  if (!text) throw err("invalid", "Write a message first.");
  notTooLong("message", text);
  if (task.status !== "in_progress" && task.status !== "paused") throw err("invalid", `No session works on ${task.key} now, so nobody would read it.`);
  const message: TaskMessage = { id: id("me"), task_id: taskId, text, sent_at: now() };
  db.messages.push(message);
  db.events.push({ ...event(task.project_id, "message.sent", 0, { text }), task_id: task.id, task_key: task.key });
  if (task.status === "in_progress") setTimeout(() => hearAll(db, task), 2500);
  return message;
}

function hearAll(db: Db, task: Task): void {
  if (task.status !== "in_progress") return;
  messagesOf(db, task).forEach((m) => (m.heard_at ??= now()));
  void events.workChanged.emit({ project_id: task.project_id });
}

/** The step that runs ends after a moment. Then the task is paused. */
function pauseTask(db: Db, taskId: string, reason: string | null = null): null {
  const task = findTask(db, taskId);
  if (task.status !== "in_progress") throw err("invalid", `${task.key} cannot be paused: it is ${task.status}.`);
  db.pausing.add(task.id);
  setTimeout(() => {
    db.pausing.delete(task.id);
    if (task.status === "in_progress") {
      Object.assign(task, { status: "paused", status_reason: reason, updated_at: now() });
      db.working.get(task.project_id)?.();
    }
    void events.workChanged.emit({ project_id: task.project_id });
  }, 1500);
  return null;
}

const pausedAll = "You paused everything.";
const pausedWithAll = "It was paused with everything else.";
const pausedByAll = (db: Db) => db.projects.map((r) => r.project).filter((p) => p.status === "paused" && p.status_reason === pausedAll);

function allWork(db: Db): AllWork {
  const worked = (project: Project) => boardOf(db, project.id).tasks.some((t) => t.status === "in_progress" || t.status === "verifying");
  return { running: db.projects.filter(({ project }) => project.status === "running" || worked(project)).length, paused: pausedByAll(db).length };
}

function pauseEverything(db: Db): null {
  for (const { project } of db.projects.filter((r) => r.project.status === "running")) {
    // The samples run without the user's trust. In the real app nothing does, so it is not asked on "Resume all".
    project.trusted_at ??= now();
    Object.assign(project, { status: "paused", status_reason: pausedAll });
    boardOf(db, project.id).tasks.filter((t) => t.status === "in_progress").forEach((t) => pauseTask(db, t.id, pausedWithAll));
    // A check ends by itself.
    boardOf(db, project.id).tasks.filter((t) => t.status === "verifying").forEach((t) => setTimeout(() => {
      if (t.status === "verifying") Object.assign(t, { status: "done", commit_sha: "5d1e7b2f00aa", updated_at: now() });
      void events.workChanged.emit({ project_id: project.id });
    }, 1500));
  }
  return null;
}

function resumeEverything(db: Db): null {
  for (const project of pausedByAll(db)) {
    boardOf(db, project.id).tasks.filter((t) => t.status_reason === pausedWithAll).forEach((t) => resumeTask(db, t.id));
    // The last check can have ended while everything was paused.
    if (boardOf(db, project.id).tasks.every(isOver)) Object.assign(project, { status: "completed", status_reason: null });
    else startProject(db, project.id);
  }
  return null;
}

function cancelTask(db: Db, taskId: string, reason: string): null {
  const task = findTask(db, taskId);
  if (!["in_progress", "verifying", "paused"].includes(task.status)) throw err("invalid", `${task.key} cannot be cancelled: it is ${task.status}.`);
  notTooLong("reason", reason.trim());
  const status_reason = reason.trim() ? `You cancelled it: ${reason.trim()}` : "You cancelled it.";
  const end = () => {
    db.cancelling.delete(task.id);
    Object.assign(task, { status: "needs_human", status_reason, attempts: Math.max(1, task.attempts), updated_at: now() });
    db.working.get(task.project_id)?.();
    void events.workChanged.emit({ project_id: task.project_id });
  };
  if (task.status === "paused") end();
  else {
    // The session needs a moment to end.
    db.cancelling.add(task.id);
    setTimeout(end, 1500);
  }
  return null;
}

function resumeTask(db: Db, taskId: string): Task {
  const task = findTask(db, taskId);
  if (task.status !== "paused") throw err("invalid", `${task.key} is not paused: it is ${task.status}.`);
  const real = isReal(db, task);
  Object.assign(task, { status: "ready", status_reason: null, updated_at: now() });
  if (!real) {
    seemToStart(db, task);
    setTimeout(() => hearAll(db, task), 3000);
  }
  return task;
}

/** Only what still waits can be answered. */
/** The question with this id, while it waits. */
const askOf = (db: Db, id: unknown) =>
  db.projects.flatMap(({ project }) => boardOf(db, project.id).tasks.flatMap((t) => asksOf(db, t))).find((p) => p.id === id);

function answerPermission(db: Db, id: string, allow: boolean): null {
  const what = db.asking.find((w) => `ask-${w}` === id);
  if (!what) throw err("invalid", "This question does not wait for an answer any more.");
  const task = db.projects.flatMap(({ project }) => boardOf(db, project.id).tasks).find((t) => asksOf(db, t).length > 0);
  db.asking = db.asking.filter((w) => w !== what);
  if (task) db.events.push({ ...event(task.project_id, "permission.answered", 0, { what, answer: allow ? "allowed" : "denied" }), task_id: task.id, task_key: task.key });
  return null;
}

/** The newest run that worked on a task, and the reviews after it. */
function workOf(task: Task): Pick<WorkItem, "run" | "reviews"> {
  const runs = runsOf(task);
  const at = runs.findLastIndex((r) => r.kind !== "verify");
  return { run: runs[at] ?? null, reviews: runs.slice(at + 1) };
}

/** How the work on one task goes. */
const itemOf = (db: Db, task: Task): WorkItem => ({
  ...workOf(task),
  task,
  project: findProject(db, task.project_id).project.name,
  circles: task.status === "needs_human" ? (db.circles.get(task.id) ?? null) : null,
  over_estimate: isOverEstimate(task),
  unread: messagesOf(db, task).filter((m) => !m.heard_at),
  pausing: db.pausing.has(task.id),
  cancelling: db.cancelling.has(task.id),
});

/** What comes after a task that ended. */
function whatNext(db: Db, task: Task): WhatNext | null {
  if (!isOver(task)) return { kind: "needs_you" };
  const { project } = findProject(db, task.project_id);
  const { milestones, tasks } = boardOf(db, project.id);
  const planOf = (t: Task) => milestones.find((m) => m.id === t.milestone_id)?.branch;
  if (tasks.filter((t) => planOf(t) === planOf(task)).every(isOver)) return { kind: "plan_finished" };
  const runs = tasks.find((t) => t.status === "in_progress" || t.status === "verifying");
  const next = runs ?? (project.status === "running" ? tasks.find((t) => t.status === "ready") : undefined);
  return next ? { kind: "task", id: next.id, key: next.key, runs: next === runs } : null;
}

/** The tasks whose work ended last. One that was only skipped was never worked on. */
function endedLately(db: Db, items: WorkItem[]): EndedTask[] {
  for (const { task } of items) {
    if (!hasEnded(task)) db.endedAt.delete(task.id);
    else if (!db.endedAt.has(task.id)) db.endedAt.set(task.id, now());
  }
  return items
    .filter(({ task }) => db.endedAt.get(task.id) && (task.attempts > 0 || task.status === "blocked"))
    .map((item) => ({ item, ended_at: db.endedAt.get(item.task.id) ?? 0, next: whatNext(db, item.task) }))
    .sort((a, b) => b.ended_at - a.ended_at)
    .slice(0, 12);
}

/** What runs, waits and was finished in a workspace. */
function workNow(db: Db, workspaceId: string): WorkNow {
  const items = db.projects
    .filter(({ project }) => project.workspace_id === workspaceId)
    .flatMap(({ project }) => boardOf(db, project.id).tasks.map((task) => itemOf(db, task)));
  const having = (...statuses: TaskStatus[]) => items.filter(({ task }) => statuses.includes(task.status));
  const plans = db.projects.flatMap(({ project: { id, name, workspace_id } }) => {
    const draft = db.plans.get(id);
    return workspace_id === workspaceId && draft?.roadmap_at && !draft.approved_at ? [{ id, name, since: draft.roadmap_at }] : [];
  });
  return {
    plans,
    asks: items.flatMap(({ task }) => asksOf(db, task)),
    running: having("in_progress", "verifying"),
    paused: having("paused"),
    with_you: having("with_you"),
    needs_you: having("needs_human", "failed", "blocked").sort((a, b) => a.task.updated_at - b.task.updated_at),
    commits: having("done").filter(({ task }) => task.commit_sha).sort((a, b) => b.task.updated_at - a.task.updated_at).slice(0, 5),
    ended: endedLately(db, items),
  };
}

/** What a run wrote since line `from`. One that runs says something new each time. */
function logOf(db: Db, runId: string, from: number | null): LogPage {
  const task = findTask(db, runId.split("-").slice(0, -2).join("-"));
  const run = runsOf(task).find((r) => r.id === runId);
  if (!run) throw err("not_found", "That run no longer exists.");
  const review = run.kind === "verify";
  const log = db.log.lines;
  const length = review ? 1 : run.exit_status === "running" ? Math.min(log.length, (from ?? db.log.begins) + 1) : log.length;
  const lines = log.slice(0, length).map(([kind, tool, text, parent, call], i) => ({
    at: new Date(run.started_at + i * 20_000).toISOString(),
    kind,
    tool,
    call: call ?? String(kind === "tool" ? i : i - 1),
    parent: parent ?? null,
    text: review ? "I compare the change with each criterion." : text,
  }));
  // What the session has read comes after everything else. `next` counts it too.
  const heard = run.exit_status === "running" && !review ? messagesOf(db, task).filter((m) => m.heard_at) : [];
  const said = heard.map((m) => ({ at: new Date(m.sent_at).toISOString(), kind: "you" as const, tool: null, call: null, parent: null, text: m.text }));
  const all = [...lines, ...said];
  return { lines: all.slice(from ?? 0), next: all.length, cut: false, more: false };
}

/** Drafts, approves and starts the one task of a small request. */
async function runNow(db: Db, projectId: string): Promise<PlanDraft> {
  await writeRoadmap(db, projectId);
  const draft = approvePlan(db, projectId, readPlan(db, projectId).roadmap_version ?? 0);
  startProject(db, projectId);
  return draft;
}

function editDocument(db: Db, projectId: string, kind: TextKind, content: string, version: number): PlanDocument | null {
  if (readDocument(db, projectId, kind)?.version !== version) {
    throw err("changed", `${documentNames[kind]} has changed since you began to edit it.`);
  }
  saveDocument(db, projectId, kind, content);
  return readDocument(db, projectId, kind);
}

/** Thousands of tokens on each of the last 14 days, in the design. */
const daysBefore = [720, 860, 640, 120, 0, 930, 1020, 880, 1310, 760, 90, 40, 1150, 1240];

function limitUse(db: Db, scope: BudgetScope, scopeId: string | null, used: number): LimitUse | null {
  const limit = db.limits.get(`${scope}:${scopeId ?? ""}`);
  if (limit === undefined) return null;
  const percent = Math.floor((used * 100) / limit);
  const { warn_pct, pause_pct, stop_pct } = db.rules;
  const near = percent >= warn_pct ? "warn" : "open";
  return { scope, used, limit, percent, level: percent >= stop_pct ? "stop" : percent >= pause_pct ? "pause" : near };
}

function limitRow(db: Db, scope: BudgetScope, scope_id: string | null, name: string | null, used: number): LimitRow {
  return { scope, scope_id, name, used, limit: limitUse(db, scope, scope_id, used) };
}

/** Days of tokens, split by share. */
function chartOf(names: string[], shares: number[], scale: number): UsageChart {
  const today = new Date();
  return {
    series: scale === 0 ? [] : names.map((name, colour) => ({ name, colour, rest: name === "other" })),
    days: daysBefore.map((k, i) => ({
      at: new Date(today.getFullYear(), today.getMonth(), today.getDate() - (daysBefore.length - 1 - i)).getTime(),
      tokens: scale === 0 ? [] : shares.map((share) => Math.round(k * 1000 * share * scale)),
    })),
  };
}

/** What a workspace used today: only the first one works today. */
const usedToday = (db: Db, workspaceId?: string) => {
  const first = db.projects[0]?.project.workspace_id;
  return first && (!workspaceId || first === workspaceId) ? 1_240_000 : 0;
};

function budgetToday(db: Db): TodayUse {
  const used = usedToday(db);
  return { used, limit: limitUse(db, "daily", null, used), rules: db.rules };
}

function workspaceBudget(db: Db, workspaceId: string): WorkspaceBudget {
  findWorkspace(db, workspaceId);
  const projects = db.projects
    .filter((r) => r.project.workspace_id === workspaceId)
    .map((r) => ({ project: r.project, used: summary(r).weighted_tokens }))
    .sort((x, y) => x.project.name.localeCompare(y.project.name));
  const today = usedToday(db, workspaceId);
  const scale = today / 1_240_000;
  const limited = projects.find(({ project }) => db.limits.has(`task:${project.id}`));
  const month = projects.reduce((sum, p) => sum + p.used, 0);
  return {
    today,
    cost_today: 9.8 * scale,
    cache_reads: 8_600_000 * scale,
    cache_counted: 860_000 * scale,
    limits: [
      limitRow(db, "daily", null, null, usedToday(db)),
      limitRow(db, "workspace", workspaceId, null, month),
      ...projects.map(({ project, used }) => limitRow(db, "project", project.id, project.name, used)),
      ...(limited ? [limitRow(db, "task", limited.project.id, `${limited.project.key_prefix}-32`, 182_000)] : []),
    ],
    by_model: chartOf(["sonnet", "opus", "haiku"], [0.6, 0.25, 0.15], scale),
    by_project: chartOf(["billing-api", "infra", "web-app", "other"], [0.37, 0.1, 0.41, 0.12], scale),
    rules: db.rules,
  };
}

function projectBudget(db: Db, projectId: string): ProjectBudget {
  const { project, ...row } = summary(findProject(db, projectId));
  const month = workspaceBudget(db, project.workspace_id).limits.find((l) => l.scope === "workspace")?.used ?? 0;
  const own = boardOf(db, projectId).tasks;
  const uses: [number, number][] = [[21, 412_000], [17, 388_000], [31, 241_000], [32, 182_000]];
  const expensive = uses.flatMap(([number, tokens]) => {
    const task = own.length > 20 && own.find((t) => t.key.endsWith(`-${number}`));
    return task ? [{ id: task.id, key: task.key, title: task.title, tokens, over_estimate: isOverEstimate(task) }] : [];
  });
  const largest = expensive.at(-1);
  return {
    limits: [
      limitRow(db, "daily", null, null, usedToday(db)),
      limitRow(db, "workspace", project.workspace_id, null, month),
      limitRow(db, "project", project.id, null, row.weighted_tokens),
      limitRow(db, "task", project.id, largest?.key ?? null, largest?.tokens ?? 0),
    ],
    by_model: chartOf(["sonnet", "opus", "haiku"], [0.52, 0.34, 0.14], expensive.length > 0 ? 0.37 : 0),
    expensive,
    planned: own.filter((t) => t.status !== "done" && t.status !== "skipped").reduce((sum, t) => sum + t.token_estimate, 0),
    rules: db.rules,
  };
}

/** The same rule as the backend: a plan is too much from where runs pause. */
function budgetCheck(db: Db, projectId: string, estimates: number[]): PlanCheck {
  const { limits, rules, planned } = projectBudget(db, projectId);
  const total = estimates.reduce((a, b) => a + b, 0);
  const warnings = limits.flatMap(({ scope, used, limit }) => {
    if (!limit || total === 0) return [];
    const share = (tokens: number) => Math.floor((tokens * 100) / limit.limit);
    const large = estimates.filter((e) => share(e) >= rules.pause_pct!).length;
    const percent = scope === "task" ? share(Math.max(...estimates)) : share(used + planned + total);
    return percent >= rules.pause_pct! ? [{ scope, percent, tasks: scope === "task" ? large : estimates.length }] : [];
  });
  return { limits, warnings, rules, planned };
}

function setLimit(db: Db, scope: BudgetScope, scopeId: string | null, tokens: number | null): null {
  const key = `${scope}:${scopeId ?? ""}`;
  if (tokens === null) db.limits.delete(key);
  else if (tokens < 1 || tokens > 1e12) throw err("invalid", "A limit must be above zero, and at most a million million tokens.");
  else db.limits.set(key, tokens);
  return null;
}

/** What would be stopped when the window closes. */
function atWork(db: Db): AtWork {
  const tasks = db.projects.flatMap(({ project }) => boardOf(db, project.id).tasks);
  const count = tasks.filter((t) => t.status === "in_progress" || t.status === "verifying").length;
  const what = count === 1 ? "A task is being worked on." : `${count} tasks are being worked on.`;
  return { count, what: count ? what : "" };
}

function setRules(db: Db, rules: Required<BudgetRules>): null {
  if (rules.warn_pct < 1 || rules.stop_pct > 100) throw err("invalid", "Use percentages from 1 to 100.");
  if (rules.warn_pct > rules.pause_pct || rules.pause_pct > rules.stop_pct) {
    throw err("invalid", "Warn comes first, then pause, then stop.");
  }
  db.rules = rules;
  return null;
}

function handle(db: Db, cmd: string, a: Args): unknown {
  switch (cmd) {
    case "link_open":
    case "plugin:webview|set_webview_zoom":
      return null;
    case "own_sessions":
      return new URLSearchParams(window.location.search).get("mock") === "own"
        ? [
            { id: "own-1", folder: "/home/sam/work/billing-api", guarded: false, started_at: now() - 720_000, tokens: { input: 1200, output: 5400, cache_write: 21_000, cache_read: 184_000 } },
            { id: "own-2", folder: "/home/sam/work/web-app", guarded: true, started_at: now() - 60_000, tokens: null },
          ]
        : [];
    case "guard_check":
      return db.health.claude.problem ? "Lodestone could not find out whether Claude Code asks its guard, so no session starts." : null;
    case "permission_rule": {
      const ask = askOf(db, a.permissionId);
      return ask?.tool === "Bash" && !/[|&;$\n]/.test(ask.what) ? ask.what : null;
    }
    case "permission_always": {
      const ask = askOf(db, a.permissionId);
      if (!ask) throw err("not_found", "Nobody waits for this answer any more.");
      const { settings } = findProject(db, ask.project_id).project;
      settings.always_allowed = [...(settings.always_allowed ?? []), ask.what];
      return handle(db, "permission_answer", { permissionId: ask.id, allow: true });
    }
    case "about_app": {
      const about: About = { version: "0.1.0-alpha.1", stage: "alpha", system: "Ubuntu 24.04.1 LTS, x86_64, GNOME, wayland, AppImage", data_dir: db.settings.data_dir };
      return about;
    }
    case "updates_look":
      if (a.nowPlease || (db.updates.on && db.updates.asked_at === null)) db.updates.asked_at = now();
      return db.updates;
    case "updates_set_on":
      db.updates.on = a.on as boolean;
      return null;
    case "updates_skip":
      db.updates.skipped = db.updates.release?.version === a.version;
      return null;
    case "health_check":
      return db.health;
    case "settings_set_claude_path": {
      const path = String(a.path ?? "").trim() || null;
      if (path && !claudePrograms.includes(path)) {
        throw err("invalid", "That path isn't a program. Enter the full path to claude itself.");
      }
      const found = readyHealth();
      db.settings.claude_path = path;
      db.health = path ? { ...found, claude: { ...found.claude, path }, claude_override: path } : db.foundHealth;
      return null;
    }
    case "budget_today":
      return budgetToday(db);
    case "budget_workspace":
      return workspaceBudget(db, String(a.workspaceId));
    case "budget_project":
      return projectBudget(db, String(a.projectId));
    case "budget_check":
      return budgetCheck(db, String(a.projectId), a.estimates as number[]);
    case "budget_set_limit":
      return setLimit(db, a.scope as BudgetScope, a.scopeId as string | null, a.tokens as number | null);
    case "budget_set_rules":
      return setRules(db, a.rules as Required<BudgetRules>);

    case "settings_get_app":
      return db.settings;
    case "settings_set_theme":
      db.settings.theme = a.theme as Theme;
      return null;
    case "settings_set_open_with":
      db.settings.open_with = a.commands as OpenCommands;
      return null;
    case "folder_open":
      return null;
    case "task_by_hand": {
      const task = findTask(db, a.taskId);
      Object.assign(task, { status: "with_you", status_reason: "You work on it by hand. Lodestone does nothing here until you give it back.", updated_at: now() });
      return null;
    }
    case "task_give_back": {
      const task = findTask(db, a.taskId);
      if (task.status !== "with_you") throw err("invalid", `${task.key} is not with you: it is ${task.status}.`);
      Object.assign(task, { status: "ready", status_reason: "The work is there, but it was not reviewed. You gave it back.", updated_at: now() });
      return task;
    }
    case "settings_set_go_on_after_limit":
      db.settings.go_on_after_limit = a.on as boolean;
      return null;
    case "close_holds":
    case "close_shown":
      return null;
    case "close_work":
      return atWork(db);
    case "close_answer":
      if (a.answer === "close" && atWork(db).count > 0) return events.closeAsked.emit({ at_work: atWork(db) }).then(() => null);
      // The window is gone when everything has ended.
      return new Promise((resolve) => setTimeout(() => (window.location.replace("about:blank"), resolve(null)), 700));
    case "notification_settings":
      return db.notifications;
    case "notification_set":
      db.notifications.on = a.on as boolean;
      return null;
    case "notification_try":
      if (!db.notifications.possible) throw err("desktop", "Your desktop did not show the notification.");
      return null;

    case "workspace_list":
      return [...db.workspaces].sort((x, y) => x.name.localeCompare(y.name));
    case "workspace_get":
      return findWorkspace(db, a.id);
    case "library_take_into_new": {
      const made = handle(db, "workspace_create", { name: a.name }) as Workspace;
      try {
        handleLibrary(db.library, [], "library_take", { ...a, workspaceId: made.id });
      } catch (e) {
        db.workspaces = db.workspaces.filter((w) => w.id !== made.id);
        throw e;
      }
      return made;
    }
    case "workspace_create": {
      const t = now();
      const w: Workspace = {
        id: id("ws"),
        name: requireName(a.name),
        description: String(a.description ?? ""),
        default_settings: {},
        created_at: t,
        updated_at: t,
      };
      db.workspaces.push(w);
      return w;
    }
    case "workspace_update": {
      const w = findWorkspace(db, a.id);
      w.name = requireName(a.name);
      w.description = String(a.description ?? "");
      w.updated_at = now();
      return { ...w };
    }
    case "workspace_delete":
      findWorkspace(db, a.id);
      db.workspaces = db.workspaces.filter((w) => w.id !== a.id);
      db.projects = db.projects.filter((p) => p.project.workspace_id !== a.id);
      return null;

    case "project_list":
      if (db.broken) throw err("storage", "Lodestone could not read its database.", "database is locked");
      findWorkspace(db, a.workspaceId);
      return db.projects
        .filter((p) => p.project.workspace_id === a.workspaceId)
        .map(summary);
    case "project_get":
      return findProject(db, a.id).project;
    case "project_create_first": {
      const there = db.workspaces[0];
      const into = there ?? (handle(db, "workspace_create", { name: "My projects" }) as Workspace);
      try {
        return handle(db, "project_create", { input: { workspace_id: into.id, name: "", root_path: a.rootPath, stack_hint: "" } });
      } catch (e) {
        if (!there) db.workspaces = db.workspaces.filter((w) => w.id !== into.id);
        throw e;
      }
    }
    case "project_create": {
      const input = a.input as CreateProjectInput;
      findWorkspace(db, input.workspace_id);
      const root = input.root_path.trim().replace(/(.)\/+$/, "$1");
      if (!root.startsWith("/")) throw err("invalid", "Choose an existing folder for the project.");
      if (db.projects.some((p) => p.project.root_path === root)) {
        throw err("invalid", "Another project already uses this folder.");
      }
      const t = now();
      const row: ProjectRow = {
        project: {
          id: id("pr"),
          workspace_id: input.workspace_id,
          name: requireName(input.name.trim() || folderName(root) || "Project"),
          root_path: root,
          stack_hint: input.stack_hint,
          key_prefix: freePrefix(db, input.workspace_id, input.name.trim() || folderName(root)),
          status: "draft",
          settings: {} as ProjectSettings,
          created_at: t,
          updated_at: t,
        },
        tasks_total: 0,
        tasks_done: 0,
        usage: zeroUsage(),
        last_activity: t,
      };
      db.projects.push(row);
      db.events.push(event(row.project.id, "project.changed", 0, { action: "created", name: row.project.name }));
      return row.project;
    }
    case "project_update": {
      const row = findProject(db, a.id);
      row.project = {
        ...row.project,
        name: requireName(a.name),
        stack_hint: String(a.stackHint ?? ""),
        key_prefix: requirePrefix(db, row.project, a.keyPrefix),
        updated_at: now(),
      };
      return row.project;
    }
    case "project_update_settings": {
      const row = findProject(db, a.id);
      row.project = { ...row.project, settings: a.settings as ProjectSettings, updated_at: now() };
      return row.project;
    }
    case "project_delete":
      findProject(db, a.id);
      db.projects = db.projects.filter((p) => p.project.id !== a.id);
      return null;

    case "plan_get":
      return db.plans.get(findProject(db, a.projectId).project.id) ?? null;
    case "plan_size_request":
      return sizeRequest(db, String(a.projectId), a.request);
    case "plan_set_size":
      // Unlike the backend, the mock forgets the roadmap of the other size.
      return changePlan(db, String(a.projectId), { size: a.size as JobSize, roadmap_at: null });
    case "plan_ask_questions":
      return askQuestions(db, String(a.projectId));
    case "plan_answer":
      return answerQuestion(db, String(a.projectId), Number(a.index), String(a.answer));
    case "plan_answer_own": {
      const words = String(a.words).trim() || null;
      const questions = findPlan(db, String(a.projectId)).questions?.map((q, i) => (i === a.index ? { ...q, answer: words } : q));
      return changePlan(db, String(a.projectId), { questions, documents_at: null, roadmap_at: null });
    }
    case "plan_set_notes":
      return changePlan(db, String(a.projectId), { notes: String(a.notes), documents_at: null, roadmap_at: null });
    case "plan_save_roadmap":
      return saveRoadmap(db, String(a.projectId), a.roadmap as Roadmap, Number(a.version));
    case "task_save":
      return saveTask(db, a.taskId as string | null, String(a.milestoneId), a.task as PlannedTask);
    case "task_delete": {
      const gone = findTask(db, a.taskId);
      for (const tasks of listsOf(db, gone.project_id)) {
        const at = tasks.indexOf(gone);
        if (at >= 0) tasks.splice(at, 1);
      }
      return null;
    }
    case "plan_write_documents":
      return writeDocuments(db, String(a.projectId));
    case "plan_write_roadmap":
      return writeRoadmap(db, String(a.projectId));
    case "plan_documents":
      return readPlan(db, String(a.projectId));
    case "plan_save_document":
      return editDocument(db, String(a.projectId), a.kind as TextKind, String(a.content), Number(a.version));
    case "plan_document_versions":
      return versionsOf(db, String(a.projectId), a.kind as TextKind).toReversed();
    case "research_documents":
      return boardOf(db, String(a.projectId)).tasks.flatMap((task) => researchOf(db, task) ?? []);
    case "research_versions":
      return (db.research.get(String(a.documentId)) ?? []).toReversed();
    case "research_save": {
      const task = findTask(db, a.documentId);
      const versions = db.research.get(task.id) ?? [];
      if (versions.at(-1)?.version !== a.version) throw err("changed", "It has changed since you began to edit it.");
      if (versions.at(-1)?.content !== a.content) versions.push({ version: versions.length + 1, content: String(a.content), created_at: now() });
      return researchOf(db, task)?.document;
    }
    case "plan_approve":
      return approvePlan(db, String(a.projectId), Number(a.roadmapVersion), a.branch as BranchChoice | null);
    case "plan_run_now":
      return runNow(db, String(a.projectId));
    case "attach_list":
      return attachedTo(a.to as AttachedTo);
    case "attach_files":
      return attachIn(a.to as AttachedTo, (a.paths as string[]).map((p) => p.split("/").pop() ?? p));
    case "attach_picture":
      return attachIn(a.to as AttachedTo, [`Picture ${attachedTo(a.to as AttachedTo).length + 1}.png`]);
    case "attach_remove":
      for (const [key, files] of attachedFiles) attachedFiles.set(key, files.filter((f) => f.id !== a.id));
      return null;
    case "project_files_like":
      return ["src/invoice/total.ts", "src/invoice/tax.ts", "README.md"].filter((p) => p.toLowerCase().includes(String(a.words).toLowerCase()));

    case "git_now":
    case "git_look":
    case "git_commit":
    case "git_commit_words":
    case "git_undo_commit":
    case "git_push":
    case "git_target":
    case "git_get":
    case "git_undo_merge":
    case "git_facts":
    case "git_rules":
    case "git_history":
    case "code_files":
    case "code_read":
    case "code_save":
    case "code_take_out":
    case "code_put_back":
    case "code_open":
    case "code_stop":
    case "code_change":
    case "code_review":
    case "merge_draft":
    case "merge_decide":
    case "merge_explain":
    case "merge_check":
    case "merge_finish":
    case "merge_drop":
      return handleGit(db.git, knownBranches(db.branches, String(a.projectId)), findProject(db, a.projectId).project, { isWaiting: db.isWaiting, isMany: db.crowded, hasSecret: db.hasSecret }, cmd, a);
    case "doc_list":
    case "doc_read":
    case "doc_save":
    case "doc_export":
    case "doc_print":
      return handleDocs(db.docs, cmd, a);
    case "walk_open":
    case "walk_recent":
    case "walk_talk":
    case "walk_plan":
    case "walk_thread":
    case "walk_repeat":
    case "walk_skip_look":
    case "walk_use_here":
    case "walk_list":
    case "walk_start":
    case "walk_ends":
    case "walk_go_on":
    case "walk_stop":
    case "walk_leave_out":
    case "walk_did_it":
    case "walk_delete":
    case "walk_bin":
    case "walk_put_back":
    case "walk_binned":
    case "walk_ask":
    {
      const projectId = a.projectId ?? (a.walk as { project_id: string } | undefined)?.project_id;
      return handleWalks(db.walks, {
        here: projectId ? hereOf(knownBranches(db.branches, String(projectId))) : "main",
        makeBranch: (id, name, base) => {
          const known = knownBranches(db.branches, id);
          if (known.some((k) => k.name === name && !k.gone)) throw { code: "git", message: `There is a branch ${name} already.`, details: null };
          known.push({ name, base, finish: "merge", is_users: false });
        },
        isWaiting: db.isWaiting,
        once: db.walks.once,
        idOf: (name) => db.projects.find((r) => r.project.name === name)?.project.id,
        makeTask: (id, words, way, branch) => doRequest(db, id, words, way, branch).id,
        taskOf: (id) => {
          const task = findTask(db, id);
          return { status: task.status, why: task.status_reason ?? null };
        },
        skipTask: (id) => void decideTask(db, id, "skipped"),
        pauseTask: (id) => void pauseTask(db, id),
        resumeTask: (id) => findTask(db, id).status === "paused" && void resumeTask(db, id),
        isTrusted: (id) => Boolean(findProject(db, id).project.trusted_at),
        keepClash: (id, { from, into }) => {
          handleGit(db.git, knownBranches(db.branches, id), findProject(db, id).project, { isWaiting: db.isWaiting, isMany: db.crowded, hasSecret: db.hasSecret }, "merge_draft", {});
          db.git.get(id)!.merge = clash(from, into);
        },
        isClashLeft: (id) => {
          const f = db.git.get(id);
          if (!f?.merge) return false;
          if (f.merge.decisions.length < 2) return true;
          f.merge = null;
          return false;
        },
        saveDocument: (projectId, path, text) => handleDocs(db.docs, "doc_list", { projectId }) && db.docs.get(projectId)?.set(path, { text, at: Date.now() }),
      }, cmd, a);
    }
    case "request_detect":
      return detect(aroundOf(db, String(a.workspaceId)), (a.projectId as string | null) ?? null, String(a.text));
    case "request_understand": {
      const id = String(a.projectId);
      const { others } = detect(aroundOf(db, findProject(db, id).project.workspace_id), id, String(a.request));
      return understand(String(a.request), String(a.correction), knownBranches(db.branches, id).map((k) => k.name), others.filter((o) => o.is_on));
    }
    case "branch_suggest":
    case "branch_name":
    case "branch_list":
    case "branch_news":
    case "branch_rename":
    case "branch_create":
    case "branch_merge":
    case "branch_pull_draft":
    case "branch_pull_words":
    case "branch_pull":
    case "branch_pull_check":
    case "branch_delete":
      return handleBranches(db.branches, findProject(db, a.projectId).project, boardOf(db, String(a.projectId)), cmd, a);
    case "branch_move":
      (a.projectIds as string[]).forEach((p) => switchTo(db.branches, p, String(a.name)));
      return null;
    case "request_do":
      return doRequest(db, String(a.projectId), String(a.request).trim(), a.way as TaskWay, a.branch as BranchChoice | null);
    case "plan_approved":
      return db.plans.get(String(a.projectId))?.approved_at ? db.approved.get(String(a.projectId)) : [];
    case "plan_last_run":
      return db.plans.has(String(a.projectId)) ? lastPlanRun(String(a.projectId)) : null;
    case "request_stop_reading":
      return null;
    case "plan_cancel":
      db.planning.get(String(a.projectId))?.();
      return null;

    case "project_trust_info":
      return {
        dev_server: devServerOf(findProject(db, a.projectId).project.settings),
        commands: ["sh ./gradlew --no-daemon classes testClasses", "sh ./gradlew --no-daemon test"],
        copied_files: findProject(db, a.projectId).project.settings.copied_files ?? [],
        claude_settings: true,
        prompts: [],
      };
    case "project_found_commands":
      findProject(db, a.projectId);
      return { setup: [], build: ["sh ./gradlew --no-daemon classes testClasses"], test: ["sh ./gradlew --no-daemon test"], lint: [], contract: [] };
    case "project_last_look":
      return { look: db.looks.get(String(a.projectId)) ?? null, is_looking: false };
    case "project_stop_look":
      return null;
    case "project_look": {
      const { project } = findProject(db, a.projectId);
      const { copied_files = [] } = project.settings;
      const look: ProjectLook = {
        findings: copied_files.includes(".env")
          ? []
          : [
              { text: "./gradlew test ended with code 1 after 21.4 s. Its tests fail as it is, so no task can pass.", output: "InvoiceTest > reads the rate FAILED\n  DATABASE_URL is not set", stops: true, fix: { kind: "commands" } },
              { text: ".env is in your folder, but git ignores it, so a task does not have it. Copy it when your programs need it.", stops: false, fix: { kind: "copy_file", file: ".env" } },
            ],
        checks: [{ kind: "build", status: "passed", detail: "./gradlew classes, 21.0 s" }],
        looked_at: now(),
      };
      db.looks.set(project.id, look);
      return look;
    }
    case "project_trust": {
      const { project } = findProject(db, a.projectId);
      project.trusted_at ??= now();
      return project;
    }
    case "project_start":
    case "project_go_on":
      return startProject(db, String(a.projectId));
    case "project_pause":
      return pauseProject(db, String(a.projectId));
    case "project_stop":
      db.working.get(String(a.projectId))?.();
      return pauseProject(db, String(a.projectId));
    case "work_now": {
      findWorkspace(db, a.workspaceId);
      return workNow(db, String(a.workspaceId));
    }
    case "permission_answer":
      return answerPermission(db, String(a.permissionId), a.allow === true);
    case "task_board":
      return boardOf(db, String(a.projectId));
    case "task_times":
      return boardOf(db, String(a.projectId)).tasks.flatMap((t) => timesOf(t) ?? []);
    case "report_get":
      return weekReport(db, String(a.workspaceId), (a.projectId as string | null) ?? null, Number(a.from), Number(a.until));
    case "task_critical_path":
      return criticalPath(boardOf(db, String(a.projectId)));
    case "task_reorder":
      return reorderTasks(db, String(a.projectId), a.taskIds as string[]);
    case "task_retry":
      return retryTask(db, String(a.taskId), String(a.feedback ?? ""), a.keep === true);
    case "task_message":
      return sayTo(db, String(a.taskId), String(a.text).trim());
    case "task_pause":
      return pauseTask(db, String(a.taskId));
    case "task_resume":
      return resumeTask(db, String(a.taskId));
    case "task_cancel":
      return cancelTask(db, String(a.taskId), String(a.reason));
    case "work_all":
      return allWork(db);
    case "work_pause_all":
      return pauseEverything(db);
    case "work_resume_all":
      return resumeEverything(db);
    case "task_skip":
      return decideTask(db, a.taskId, "skipped");
    case "task_accept":
      return decideTask(db, a.taskId, "done");
    case "task_take_out": {
      const why = "You took it out of your folder. Its work is kept, so you can put it back.";
      return Object.assign(findTask(db, a.taskId), { status: "skipped", status_reason: why, updated_at: now() });
    }
    case "task_put_back":
      return Object.assign(findTask(db, a.taskId), { status: "done", status_reason: null, updated_at: now() });
    case "task_detail": {
      const task = findTask(db, a.taskId);
      const place = boardOf(db, task.project_id).milestones.find((m) => m.id === task.milestone_id);
      const others = db.projects.filter((r) => r.project.id !== task.project_id).flatMap((r) => boardOf(db, r.project.id).tasks);
      const needs_elsewhere = others.filter((t) => task.depends_on.includes(t.id));
      const blocks_elsewhere = others.filter((t) => t.depends_on.includes(task.id));
      return { task, needs_elsewhere, blocks_elsewhere, messages: messagesOf(db, task), pausing: db.pausing.has(task.id), cancelling: db.cancelling.has(task.id), asks: asksOf(db, task), runs: runsOf(task), branch: place?.branch ?? "lodestone/tasks", max_attempts: 2, tokens: isOverEstimate(task) ? 182_000 : 41_000, over_estimate: isOverEstimate(task) };
    }
    case "task_diff": {
      const patch = patchOf(findTask(db, a.taskId));
      return patch === null ? null : { patch, cut: false };
    }
    case "task_checkpoints":
      return checkpointsOf(db, findTask(db, a.taskId));
    case "task_go_back":
      return goBack(db, String(a.taskId), String(a.checkpointId), a.how as GoBack, a.prompt as string | null);
    case "run_log":
      return a.runId === PLAN_RUN ? planLog(a.from as number | null) : logOf(db, String(a.runId), a.from as number | null);

    case "run_packet":
      return packetOf(db, String(a.runId));

    case "activity_list": {
      const limit = Number(a.limit ?? 50);
      return db.events
        .filter((e) => a.projectId == null || e.project_id === a.projectId)
        .sort((x, y) => y.created_at - x.created_at)
        .slice(0, limit)
        .map((e) => withTaskKey(db, e));
    }

    case "debug_hello_run":
      return helloRun(db, String(a.runId));

    case "plugin:path|resolve_directory":
      return "/home/you";
    case "text_edit":
      return editText(a.edit as TextEdit);
    case "plugin:dialog|open":
      return (a.options as { multiple?: boolean }).multiple ? ["/home/you/notes/thursday.md"] : "/home/you/code/new-project";

    default:
      if (/^(library|inbox|link|message|change)_/.test(cmd)) {
        if (db.broken) throw err("storage", "Lodestone could not read its database.", "database is locked");
        const projects = db.projects.map((r) => r.project);
        if (cmd.startsWith("inbox_")) return handleInbox({ inbox: db.inbox, library: db.library, links: db.links, projects }, cmd, a);
        if (cmd.startsWith("link_")) return handleLinks({ links: db.links, projects, tasksOf: (p) => boardOf(db, p).tasks }, cmd, a);
        if (cmd.startsWith("change_")) {
          const around = {
            changes: db.changes, projects, links: db.links.links,
            findTask: (taskId: string) => projects.flatMap((p) => boardOf(db, p.id).tasks).find((t) => t.id === taskId),
            addTask: (project: Project, plan: PartPlan, needs: string[]) => addPart(db, project, plan, needs),
            check: (p: string, estimates: number[]) => budgetCheck(db, p, estimates),
            start: (p: string, task: string) => void startProject(db, p, task),
            branch: (p: string, name?: string) => (name && switchTo(db.branches, p, name), hereOf(knownBranches(db.branches, p))),
            work: (tasks: Task[]) => ({ items: tasks.map((t) => itemOf(db, t)), asks: tasks.flatMap((t) => asksOf(db, t)) }),
          };
          return handleChanges(around, cmd, a);
        }
        if (cmd.startsWith("message_")) {
          const say = (taskId: string, text: string) => sayTo(db, taskId, text);
          return handleMessages({ messages: db.told, projects, tasksOf: (p) => boardOf(db, p).tasks, say }, cmd, a);
        }
        return handleLibrary(db.library, projects, cmd, a);
      }
      throw err("unknown_command", `Mock IPC has no handler for \`${cmd}\`.`);
  }
}

/** What the webview does with a text. A browser has a command for each, and asks before it lets a page read the clipboard. */
async function editText(edit: TextEdit): Promise<null> {
  const run = (command: string, text?: string) => void document.execCommand(command, false, text);
  if (edit === "paste") run("insertText", await navigator.clipboard.readText());
  else run(edit);
  return null;
}

/** What the frame around every screen needs. The modes "slow" and "fail" leave it alone. */
const ofFrame = new Set(["about_app", "updates_look", "workspace_list", "health_check", "settings_get_app", "settings_set_theme"]);

const veryLong = (name: string) => `${name}-with-a-very-long-name-that-somebody-really-gave-to-this-one-without-thinking`;

/** Gives everything that people name a very long name. */
function makeLong(db: Db) {
  for (const w of db.workspaces) w.name = `${w.name} of the department for internal tools and shared platforms`;
  for (const { project } of db.projects) {
    project.name = veryLong(project.name);
    project.root_path = `${project.root_path}/${veryLong("folder")}/${veryLong("deeper")}`;
    project.stack_hint &&= `${project.stack_hint}, PostgreSQL, Flyway, Testcontainers, Gradle, Docker`;
  }
  for (const item of db.library.items) item.name = veryLong(item.name);
}

const persian = ["یادآوری سه روز پیش از سررسید فاکتور برای مشتری", "افزودن کلید یکتا به POST /invoices تا هیچ فاکتوری دو بار ساخته نشود", "چرا آزمون واحد در شاخهٔ feat/login رد می‌شود؟"];

/** What a person writes in Persian, everywhere where titles and requests come out. Keys, paths and branches stay as they are. */
function inPersian(value: unknown, at = 0): unknown {
  if (Array.isArray(value)) return value.map((v, i) => inPersian(v, i));
  if (typeof value !== "object" || value === null) return value;
  return Object.fromEntries(Object.entries(value).map(([key, v]) => [key, typeof v === "string" && v && /^(title|request|description|summary|status_reason|question)$/.test(key) ? persian[(at + key.length) % 3] : inPersian(v, at)]));
}

/** Installs the mock backend. Call before the app renders. */
export function installMockIpc(): void {
  const mode = new URLSearchParams(window.location.search).get("mock");
  const db = seed(mode);
  if (mode === "long") makeLong(db);
  mockWindows("main");
  mockIPC(
    (cmd, payload) => {
      if (mode === "slow" && !ofFrame.has(cmd)) return new Promise(() => {});
      if (mode === "fail" && !ofFrame.has(cmd)) return Promise.reject(err("db", "The database is locked by another program.", "SQLITE_BUSY: database is locked (code 5)"));
      // A short delay so loading states are visible, as with the real backend.
      return new Promise((resolve, reject) => {
        setTimeout(async () => {
          try {
            // A copy, as over real IPC: a shared object would change under the query cache.
            const answer = structuredClone(await handle(db, cmd, (payload ?? {}) as Args));
            resolve(mode === "persian" ? inPersian(answer) : answer);
          } catch (e) {
            reject(e);
          }
        }, 60);
      });
    },
    { shouldMockEvents: true },
  );
}
