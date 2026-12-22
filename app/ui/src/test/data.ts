import type { Checkpoint, HealthReport, Level, LimitRow, Permission, Project, ProjectBudget, ProjectStatus, ProjectSummary, Run, Task, TaskMessage, Workspace, WorkspaceBudget } from "@/bindings";

/** A workspace with only the fields a test cares about. */
export function aWorkspace(id: string, name: string): Workspace {
  return { id, name, description: "", default_settings: {}, created_at: 0, updated_at: 0 };
}

/** A project in `workspaceId`. */
export function aProject(id: string, workspaceId: string, name: string, status: ProjectStatus = "draft"): Project {
  return {
    id,
    workspace_id: workspaceId,
    name,
    root_path: `/home/you/code/acme/${name}`,
    stack_hint: "",
    key_prefix: name.slice(0, 3).toUpperCase(),
    status,
    settings: {},
    created_at: 0,
    updated_at: 0,
  };
}

/** A project's numbers, zero unless given. */
export function aSummary(project: Project, numbers: Partial<Omit<ProjectSummary, "project">> = {}): ProjectSummary {
  return {
    project,
    tasks_total: 0,
    tasks_done: 0,
    usage: { input_tokens: 0, output_tokens: 0, cache_read_tokens: 0, cache_write_tokens: 0, cost_usd: null },
    weighted_tokens: 0,
    last_activity: null,
    ...numbers,
  };
}

/** A task `BIL-n` of project `p1`. */
export function aTask(n: number, change: Partial<Task> = {}): Task {
  return {
    id: `t${n}`,
    key: `BIL-${n}`,
    project_id: "p1",
    milestone_id: "m1",
    title: `Task ${n}`,
    description: "",
    tags: [],
    size: "s",
    scope_paths: ["src/**"],
    context_files: [],
    acceptance_criteria: [],
    depends_on: [],
    token_estimate: 0,
    status: "todo",
    attempts: 0,
    order: n,
    created_at: 0,
    updated_at: Date.now(),
    ...change,
  };
}

/** A finished run of task `t1` that did the work. */
export function aRun(id: string, change: Partial<Run> = {}): Run {
  return {
    id,
    project_id: "p1",
    task_id: "t1",
    kind: "execute",
    model: "sonnet",
    started_at: 0,
    ended_at: 60_000,
    exit_status: "success",
    usage: { input_tokens: 1000, output_tokens: 500, cache_read_tokens: 0, cache_write_tokens: 0, cost_usd: null },
    created_at: 0,
    updated_at: 0,
    ...change,
  };
}

/** The files of task `t1` right after the first step that changed one. */
export function aCheckpoint(id: string, change: Partial<Checkpoint> = {}): Checkpoint {
  return {
    id,
    task_id: "t1",
    run_id: "r1",
    kind: "edit",
    attempt: 1,
    commit_sha: "9be04d2c71aa",
    call: null,
    message: `message-${id}`,
    files: ["src/Rate.java"],
    created_at: 0,
    ...change,
  };
}

/** What the session of task `t1` waits to be allowed. */
export function anAsk(change: Partial<Permission> = {}): Permission {
  return {
    id: "a1",
    run_id: "r1",
    task_id: "t1",
    task_key: "BIL-1",
    project_id: "p1",
    project: "billing-api",
    workspace_id: "w1",
    tool: "Bash",
    what: "docker compose up -d",
    why: "It would work outside this folder.",
    asked_at: 0,
    until: Date.now() + 60_000,
    ...change,
  };
}

/** Something the user said to task `t1` that no session has read. */
export function aMessage(text: string, change: Partial<TaskMessage> = {}): TaskMessage {
  return { id: `m-${text}`, task_id: "t1", text, sent_at: 0, ...change };
}

/** Everything found and signed in. */
export const healthy: HealthReport = {
  claude: { found: true, path: "/home/you/.local/bin/claude", version: "2.1.353", problem: null },
  claude_auth: { logged_in: true, auth_method: "claude.ai", subscription_type: "max" },
  git: { found: true, path: "/usr/bin/git", version: "2.53.0", problem: null },
  claude_override: null,
  ready: true,
  os: "linux",
};

/** Claude Code missing. */
export const missing: HealthReport = {
  ...healthy,
  claude: { found: false, path: null, version: null, problem: "Claude Code was not found on this computer." },
  claude_auth: null,
  ready: false,
};

/** The budget of workspace `w1`, without limits: 100,000 tokens today and nothing the day before. */
export function aBudget(change: Partial<WorkspaceBudget> = {}): WorkspaceBudget {
  const day = (date: number, tokens: number[]) => ({ at: new Date(2026, 11, date).getTime(), tokens });
  const series = ["sonnet", "haiku"].map((name, i) => ({ name, colour: i * 2, rest: false }));
  return {
    today: 100_000,
    cost_today: 0.8,
    cache_reads: 500_000,
    cache_counted: 50_000,
    limits: [
      { scope: "daily", used: 150_000, limit: null },
      { scope: "workspace", scope_id: "w1", used: 300_000, limit: null },
      { scope: "project", scope_id: "p1", name: "billing-api", used: 200_000, limit: null },
    ],
    by_model: { series, days: [day(21, [0, 0]), day(22, [70_000, 30_000])] },
    by_project: { series: [{ name: "billing-api", colour: 0, rest: false }], days: [day(21, [0]), day(22, [100_000])] },
    rules: { warn_pct: 70, pause_pct: 90, stop_pct: 100, step_down: true },
    ...change,
  };
}

/** The budget of project `p1`: only its own limit is set, and `percent` of it is used. */
export function aProjectBudget(percent: number, level: Level): ProjectBudget {
  const [daily, workspace, project] = aBudget().limits as [LimitRow, LimitRow, LimitRow];
  const limit = { scope: "project" as const, used: percent * 1000, limit: 100_000, percent, level };
  return {
    limits: [daily, workspace, { ...project, name: null, used: limit.used, limit }, { scope: "task", scope_id: "p1", used: 0 }],
    planned: 0,
    by_model: aBudget().by_model,
    expensive: [
      { id: "t1", key: "BIL-1", title: "Task 1", tokens: 90_000, over_estimate: true },
      { id: "t2", key: "BIL-2", title: "Task 2", tokens: 10_000, over_estimate: false },
    ],
    rules: aBudget().rules,
  };
}
