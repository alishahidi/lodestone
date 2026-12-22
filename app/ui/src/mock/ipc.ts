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
 */
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type {
  AppSettings,
  CreateProjectInput,
  Event,
  HealthReport,
  Project,
  ProjectSettings,
  ProjectStatus,
  ProjectSummary,
  Theme,
  Usage,
  Workspace,
} from "@/bindings";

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
  workspaces: Workspace[];
  projects: ProjectRow[];
  events: Event[];
  settings: AppSettings;
  health: HealthReport;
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
      cost_usd: tokens / 90_000,
    },
    last_activity: lastH === null ? null : now() - lastH * HOUR,
  };
}

function event(projectId: string, kind: string, agoH: number, payload: Event["payload"] = {}): Event {
  const t = now() - agoH * HOUR;
  return { id: id("ev"), project_id: projectId, task_id: null, kind, payload, created_at: t, updated_at: t };
}

function seed(mode: string | null): Db {
  const db: Db = {
    workspaces: [],
    projects: [],
    events: [],
    settings: { theme: "dark", data_dir: "/home/you/.local/share/dev.lodestone.app", claude_path: null },
    health: mode === "setup" ? missingHealth() : readyHealth(),
  };
  if (mode === "empty" || mode === "setup") return db;

  const personal = workspace("Personal", "Side projects and experiments", 240);
  const client = workspace("Client work", "Contract projects with a shared monthly budget", 120);
  db.workspaces.push(personal, client);

  const rows = [
    project(personal, "lodestone", "/home/you/code/lodestone", "Rust + React", "running", 14, 31, 1_840_000, 0.1),
    project(personal, "garden-planner", "/home/you/code/garden-planner", "Python + HTMX", "awaiting_approval", 0, 9, 96_000, 3),
    project(personal, "dotfiles", "/home/you/dotfiles", "", "completed", 6, 6, 210_000, 52),
    project(personal, "ray-tracer", "/home/you/code/ray-tracer", "Rust", "paused", 4, 12, 640_000, 20),
    project(personal, "notes-sync", "/home/you/code/notes-sync", "TypeScript", "draft", 0, 0, 0, null),
    project(client, "invoice-api", "/home/you/work/invoice-api", "Java + Spring", "planning", 0, 0, 34_000, 0.5),
  ];
  db.projects.push(...rows);

  const main = rows[0]?.project.id ?? "";
  db.events.push(
    event(main, "task.status_changed", 0.05, { title: "Mock IPC for the browser", to: "in_progress" }),
    event(main, "run.finished", 0.4, { title: "Theme tokens", outcome: "success" }),
    event(main, "task.status_changed", 0.45, { title: "Theme tokens", to: "done" }),
    event(main, "commit.created", 0.46, { sha: "25d4c9f" }),
    event(main, "verify.failed", 1.2, { title: "Setup screen", reason: "lint" }),
    event(main, "plan.approved", 26),
    event(main, "project.created", 72),
  );
  return db;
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

function findProject(db: Db, pid: unknown): ProjectRow {
  const p = db.projects.find((x) => x.project.id === pid);
  if (!p) throw err("not_found", "That project no longer exists.");
  return p;
}

function requireName(name: unknown): string {
  const n = String(name ?? "").trim();
  if (!n) throw err("invalid_input", "A name is required.");
  return n;
}

function handle(db: Db, cmd: string, a: Args): unknown {
  switch (cmd) {
    case "health_check":
      return db.health;
    case "settings_set_claude_path": {
      const path = (a.path as string | null) || null;
      db.settings.claude_path = path;
      db.health = path ? { ...readyHealth(), claude_override: path } : db.health;
      return null;
    }
    case "settings_get_app":
      return db.settings;
    case "settings_set_theme":
      db.settings.theme = a.theme as Theme;
      return null;

    case "workspace_list":
      return [...db.workspaces].sort((x, y) => x.name.localeCompare(y.name));
    case "workspace_get":
      return findWorkspace(db, a.id);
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
      findWorkspace(db, a.workspaceId);
      return db.projects
        .filter((p) => p.project.workspace_id === a.workspaceId)
        .sort((x, y) => (y.last_activity ?? 0) - (x.last_activity ?? 0))
        .map(summary);
    case "project_get":
      return findProject(db, a.id).project;
    case "project_create": {
      const input = a.input as CreateProjectInput;
      findWorkspace(db, input.workspace_id);
      const root = input.root_path.trim();
      if (!root.startsWith("/")) throw err("invalid_input", "Choose an absolute folder path.");
      if (db.projects.some((p) => p.project.root_path === root)) {
        throw err("conflict", "Another project already uses this folder.");
      }
      const t = now();
      const row: ProjectRow = {
        project: {
          id: id("pr"),
          workspace_id: input.workspace_id,
          name: input.name.trim() || root.split("/").filter(Boolean).pop() || "project",
          root_path: root,
          stack_hint: input.stack_hint,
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
      db.events.push(event(row.project.id, "project.created", 0));
      return row.project;
    }
    case "project_update": {
      const row = findProject(db, a.id);
      row.project = { ...row.project, name: requireName(a.name), stack_hint: String(a.stackHint ?? ""), updated_at: now() };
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

    case "activity_list": {
      const limit = Number(a.limit ?? 50);
      return db.events
        .filter((e) => a.projectId == null || e.project_id === a.projectId)
        .sort((x, y) => y.created_at - x.created_at)
        .slice(0, limit);
    }

    case "debug_hello_run":
      throw err("unavailable", "The hello run needs the desktop app.", "Mock IPC is active in this browser session.");

    case "plugin:dialog|open":
      return "/home/you/code/new-project";

    default:
      throw err("unknown_command", `Mock IPC has no handler for \`${cmd}\`.`);
  }
}

/** Installs the mock backend. Call before the app renders. */
export function installMockIpc(): void {
  const mode = new URLSearchParams(window.location.search).get("mock");
  const db = seed(mode);
  mockWindows("main");
  mockIPC(
    (cmd, payload) => {
      // A short delay so loading states are visible, as with the real backend.
      return new Promise((resolve, reject) => {
        setTimeout(() => {
          try {
            resolve(handle(db, cmd, (payload ?? {}) as Args));
          } catch (e) {
            reject(e);
          }
        }, 60);
      });
    },
    { shouldMockEvents: true },
  );
}
