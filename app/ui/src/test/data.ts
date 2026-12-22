import type { HealthReport, Project, ProjectStatus, ProjectSummary, Run, Task, Workspace } from "@/bindings";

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
    token_budget: 0,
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
