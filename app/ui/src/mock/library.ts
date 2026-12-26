/** The library of the browser's stand-in: its items, and files of projects that live only in memory. */
import type {
  Instruction,
  InstructionSource,
  ItemBody,
  LibraryApplied,
  LibraryFileState,
  LibraryFileTexts,
  LibraryItem,
  LibraryUndone,
  Project,
  ProjectLibraryState,
  RulesAbove,
} from "@/bindings";
import { handleSources, seedSources, type MockSources } from "./sources";

type Files = Record<string, string | undefined>;

/** The files of one project. Of `CLAUDE.md` only Lodestone's part is here. */
interface Folder {
  disk: Files;
  /** What Lodestone wrote there last. */
  known: Files;
  /** What the project itself says in `CLAUDE.md`. */
  own: string;
  undo: { id: string; at: number; disk: Files; known: Files; written: string[] } | null;
  /** Files that are not in the last commit. */
  uncommitted: string[];
}

/** Everything the stand-in keeps about the library. */
export interface MockLibrary {
  items: LibraryItem[];
  order: Record<string, InstructionSource[] | undefined>;
  folders: Record<string, Folder | undefined>;
  sources: MockSources;
  seq: number;
}

const DAY = 86_400_000;
const CLAUDE = "CLAUDE.md";
const ORDER = ".claude/rules/lodestone-order.md";
const defaultOrder: InstructionSource[] = [
  "request", "workspace_rules", "scoped_rules", "module_conventions", "best_practice", "plugins",
];

export const err = (code: string, message: string) => ({ code, message, details: null });
export const slug = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}_]+/gu, "-").replace(/^-+/, "").slice(0, 60).replace(/-+$/, "");

export const rule = (priority: number, paths: string[], text: string): ItemBody => ({ kind: "rule", paths, priority, text });
const agent = (model: string, tools: string[], description: string, text: string): ItemBody => ({ kind: "agent", description, model, tools, text });
export const hook = (event: string, matcher: string, command: string, more: Partial<Extract<ItemBody, { kind: "hook" }>> = {}): ItemBody => ({
  kind: "hook", event, matcher, command, timeout_secs: null, status_message: "", known_failures: "", ...more,
});
const server = (command: string, args: string[], env: Record<string, string> = {}): ItemBody => ({
  kind: "mcp_server", server: { type: "stdio", command, args, env },
});

/** Name, the projects that use it, and what it says. The example of the design. */
const examples: [string, string[] | null, ItemBody][] = [
  ["Java style", null, rule(40, ["**/*.java"], "Use records for DTOs. Keep constructors free of side effects. Prefer Optional as a return type only, never as a field or parameter.")],
  ["Persistence", ["billing-api", "infra"], rule(60, ["**/db/**", "**/*Repository.java"], "Every schema change ships as a new migration. Never edit a migration that has already run. Name indexes idx_<table>_<columns>.")],
  ["Money and rounding", null, rule(80, [], "Store money as whole minor units with an ISO 4217 code. Round half up, and only when displaying.")],
  ["React components", ["web-app"], rule(40, ["src/**/*.tsx"], "One component per file. State that two siblings need lives in their parent. No inline styles.")],
  ["Tests", null, rule(50, ["**/*test*", "**/*Test.java"], "Test behaviour through the public API. A bug fix starts with a failing test.")],
  ["Commit messages", null, rule(20, [], "Imperative mood, under 72 characters, task id in the footer.")],
  ["Acme Platform", null, { kind: "instructions", file: CLAUDE, text: "# Acme Platform\n\nInvoices, payments and the tools around them.\n\n- Run the narrowest test that proves the change.\n- Ask before adding a dependency.\n- Public API changes need a contract note." }],
  ["test-writer", null, agent("haiku", ["Read", "Grep", "Edit", "Write"], "Writes tests for a change that is done.", "Cover the behaviour in the acceptance criteria. Do not change production code.")],
  ["migration-reviewer", ["billing-api"], agent("sonnet", ["Read", "Grep"], "Reviews a new database migration.", "Check migrations for locks, missing indexes and lost data.")],
  ["migration-writer", ["billing-api"], {
    kind: "skill", description: "Use it to change the database schema.", tags: ["db"],
    text: "Writes a forward migration and its rollback note. Start from templates/migration.sql, and end with scripts/check-locks.sh.",
    files: [
      { path: "templates/migration.sql", text: "-- What changes, and why\nBEGIN;\n\nCOMMIT;\n" },
      { path: "scripts/check-locks.sh", text: "#!/bin/sh\ngrep -n 'ALTER TABLE' \"$1\"\n", executable: true },
    ],
  }],
  ["a11y-review", ["web-app"], { kind: "skill", description: "Use it after a screen was added or changed.", text: "Walks new screens by keyboard and checks names, focus and contrast." }],
  ["Test changed modules", ["billing-api", "shared-lib"], hook("Stop", "", "./gradlew test --changed", {
    timeout_secs: 120, status_message: "Checking changed modules",
    known_failures: "acme.LegacyImportTest.readsOldFormat\nacme.PdfTest.embedsFonts\nacme.ClockTest.survivesLeapSecond",
  })],
  ["Block dangerous bash", null, hook("PreToolUse", "Bash", "./scripts/bash-guard.sh")],
  ["verify", null, { kind: "command", description: "Checks what was changed.", argument_hint: "[module]", text: "Run build, tests and lint, then report only what failed." }],
  ["handoff", null, { kind: "command", description: "Writes down where the work stands.", argument_hint: "", text: "Write what is done, what is left and what to watch out for." }],
  ["postgres-local", ["billing-api", "infra"], server("npx", ["postgres-mcp", "--read-only"], { DATABASE_URL: "${BILLING_DB_URL}", PGHOST: "db.acme.internal:5432" })],
  ["browser", ["web-app"], server("npx", ["browser-mcp", "--headless"])],
  ["Project map", null, { kind: "context", path: "docs/project-map.md", text: "billing-api owns invoices. web-app and mobile only read them. shared-lib holds the types they agree on." }],
  ["Operations notes", ["infra"], { kind: "context", path: "docs/operations.md", text: "Staging resets every night at 02:00 UTC." }],
  ["Pull request", null, { kind: "template", text: "## What changed\n## Why\n## How it was tested" }],
  ["Invoices", ["billing-api"], { kind: "request", text: "GET {{host}}/v2/invoices?status=open\nAuthorization: Bearer {{token}}\nOrigin: https://billing.acme.internal" }],
];

export const item = (id: string, workspace_id: string, name: string, body: ItemBody, more: Partial<LibraryItem> = {}): LibraryItem => ({
  id, workspace_id, project_id: null, overrides_id: null, name, enabled: true, used_by: null, body, version: 1,
  created_at: Date.now() - 9 * DAY, updated_at: Date.now() - 2 * DAY, ...more,
});

/** The library of the design, in the first workspace. The others have none. */
export function seedLibrary(projects: Project[]): MockLibrary {
  const lib: MockLibrary = { items: [], order: {}, folders: {}, sources: { all: [], origins: {}, looks: [], packs: [] }, seq: 0 };
  const [first] = projects;
  if (!first) return lib;
  const acme = projects.filter((p) => p.workspace_id === first.workspace_id);
  const named = (name: string) => acme.find((p) => p.name === name)?.id ?? "";
  for (const [name, users, body] of examples) {
    lib.seq += 1;
    lib.items.push(item(`li${lib.seq}`, first.workspace_id, name, body, { used_by: users?.map(named) ?? null }));
  }
  // shared-lib is written in TypeScript, so its own version of the rule about tests names other files.
  const tests = lib.items.find((i) => i.name === "Tests");
  if (tests) {
    const body = rule(50, ["**/*.test.ts"], "Test behaviour through the public API. Every helper has a test for zero and for a negative amount.");
    lib.items.push(item("li90", first.workspace_id, "Tests", body, { project_id: named("shared-lib"), overrides_id: tests.id }));
  }
  seedSources(lib, first.workspace_id);
  for (const p of projects) folderOf(lib, p.id);
  const own = "# billing-api\n\n- Local database runs on port 5433.\n- Ask before touching /legacy.";
  Object.assign(folderOf(lib, named("billing-api")), { own });
  for (const name of ["web-app", "infra", "shared-lib", "docs-site"]) {
    const project = acme.find((p) => p.name === name);
    if (!project) continue;
    const folder = folderOf(lib, project.id);
    folder.known = { ...wantedIn(lib, project) };
    folder.disk = { ...folder.known };
  }
  // Somebody wrote into web-app, and the library changed since it was applied there.
  const web = folderOf(lib, named("web-app"));
  web.disk[CLAUDE] += "\n- The checkout page is feature-flagged. Never remove the flag check.\n- Storybook runs on port 6007.";
  for (const path of [".claude/rules/react-components.md", ".claude/commands/verify.md"]) web.known[path] = web.disk[path] = "An older text.\n";
  const infra = folderOf(lib, named("infra"));
  infra.disk[".claude/settings.json"] = infra.disk[".claude/settings.json"]?.replace("bash-guard.sh", "bash-guard.sh --strict");
  return lib;
}

function folderOf(lib: MockLibrary, projectId: string): Folder {
  return (lib.folders[projectId] ??= { disk: {}, known: {}, own: "", undo: null, uncommitted: [] });
}

const itemsOf = (lib: MockLibrary, { id, workspace_id }: Project) => {
  const replaced = lib.items.filter((i) => i.project_id === id).map((i) => i.overrides_id);
  return lib.items.filter(
    (i) =>
      i.enabled && i.workspace_id === workspace_id &&
      (i.project_id === id || (!i.project_id && (!i.used_by || i.used_by.includes(id)) && !replaced.includes(i.id))),
  );
};

const fields = (values: Record<string, string | string[] | null | undefined>) => {
  const lines = Object.entries(values).filter(([, v]) => v && v.length > 0).map(([k, v]) => `${k}: ${JSON.stringify(v)}`);
  return lines.length > 0 ? `---\n${lines.join("\n")}\n---\n` : "";
};

/** The file of an item and its text. Hooks, servers and instructions share theirs. */
function fileOf({ name, body }: LibraryItem): [path: string, text: string] | null {
  const file = slug(name);
  switch (body.kind) {
    case "rule":
      return [`.claude/rules/${file}.md`, `${fields({ paths: body.paths })}${body.text}\n`];
    case "agent":
      return [`.claude/agents/${file}.md`, `${fields({ name: file, description: body.description, model: body.model, tools: body.tools })}${body.text}\n`];
    case "skill":
      // A task with one of its tags gets it, not the project.
      if (body.tags?.length) return null;
      return [`.claude/skills/${file}/SKILL.md`, `${fields({ name: file, description: body.description })}${body.text}\n`];
    case "command":
      return [`.claude/commands/${file}.md`, `${fields({ description: body.description, "argument-hint": body.argument_hint })}${body.text}\n`];
    case "context":
      return [body.path, `${body.text}\n`];
    case "template":
      return [`.claude/templates/${file}.md`, `${body.text}\n`];
    case "request":
      return [`.claude/requests/${file}.http`, `${body.text}\n`];
    case "hook":
      return body.known_failures ? [`.claude/hooks/${file}-known-failures.txt`, `${body.known_failures}\n`] : null;
    default:
      return null;
  }
}

function wantedIn(lib: MockLibrary, project: Project): Files {
  // By name, as the backend does it: another order would look like a change.
  const items = itemsOf(lib, project).sort((a, b) => a.name.localeCompare(b.name));
  const files: Files = {};
  if (items.length === 0) return files;
  const hooks: Record<string, unknown[]> = {};
  const servers: Record<string, unknown> = {};
  const texts: string[] = [];
  for (const i of items) {
    const file = fileOf(i);
    if (file) files[file[0]] = file[1];
    const { body } = i;
    if (body.kind === "instructions") texts.push(body.text);
    if (body.kind === "mcp_server") servers[i.name] = body.server;
    if (body.kind === "hook") {
      const run = { type: "command", command: body.command, timeout: body.timeout_secs ?? undefined };
      (hooks[body.event] ??= []).push({ matcher: body.matcher || undefined, hooks: [run] });
    }
  }
  if (texts.length > 0) files[CLAUDE] = texts.join("\n\n");
  if (Object.keys(hooks).length > 0) files[".claude/settings.json"] = `${JSON.stringify({ hooks }, null, 2)}\n`;
  if (Object.keys(servers).length > 0) files[".mcp.json"] = `${JSON.stringify({ mcpServers: servers }, null, 2)}\n`;
  const order = lib.order[project.workspace_id] ?? defaultOrder;
  files[ORDER] = `When two instructions disagree, the higher one wins:\n\n${order.map((s, i) => `${i + 1}. ${s.replace("_", " ")}`).join("\n")}\n`;
  return files;
}

/** Lodestone's part between its marks, below what the project says. */
function wholeText(folder: Folder, path: string, part: string | undefined): string | null {
  if (path !== CLAUDE) return part ?? null;
  const marked = part === undefined ? "" : `<!-- lodestone:begin -->\n${part}\n<!-- lodestone:end -->\n`;
  return [folder.own, marked].filter(Boolean).join("\n\n") || null;
}

const lineCount = (text: string) => text.split("\n").filter((l) => l.trim() !== "").length;

function filesIn(lib: MockLibrary, project: Project): LibraryFileState[] {
  const folder = folderOf(lib, project.id);
  const wanted = wantedIn(lib, project);
  const paths = [...new Set([...Object.keys(wanted), ...Object.keys(folder.known)])].sort();
  return paths.flatMap((path): LibraryFileState[] => {
    const [now, known, want] = [folder.disk[path], folder.known[path], wanted[path]];
    const ownLines = path === CLAUDE ? lineCount(folder.own) : 0;
    const state =
      now === want ? "same"
      : now === undefined && known === undefined ? (ownLines > 0 ? "merged" : "new")
      : known === undefined ? "yours"
      : now !== known ? "by_hand"
      : want === undefined ? "removed" : "updated";
    if (now === undefined && want === undefined) return [];
    const kept = state === "by_hand" || state === "yours";
    const [a, b] = [(want ?? "").split("\n"), (now ?? "").split("\n")];
    return [{
      path, state, why: null, changes: !kept && state !== "same", own_lines: ownLines, exists: now !== undefined || ownLines > 0,
      added: kept ? b.filter((l) => !a.includes(l)).length : 0,
      removed: kept ? a.filter((l) => !b.includes(l)).length : 0,
      not_pulled: path.endsWith(".json") ? "Values in a JSON file cannot be taken over. Change them in the library."
        : path === ORDER ? "Lodestone writes this file from the whole library." : null,
    }];
  });
}

/** Names what was seen, so that nothing else is written. */
const stampOf = (lib: MockLibrary, project: Project) =>
  JSON.stringify([folderOf(lib, project.id).disk, wantedIn(lib, project)]);

export function lookAt(lib: MockLibrary, project: Project): ProjectLibraryState {
  const folder = folderOf(lib, project.id);
  return {
    project_id: project.id, name: project.name, error: null, applied: Object.keys(folder.known).length > 0,
    files: filesIn(lib, project), notes: [], stamp: stampOf(lib, project), uncommitted: folder.uncommitted, ignored: [],
    undo: folder.undo && { id: folder.undo.id, at: folder.undo.at },
  };
}

function checkStamp(lib: MockLibrary, project: Project, stamp: unknown) {
  if (stamp !== stampOf(lib, project)) throw err("changed", "Something changed in the meantime. Look at it again.");
}

function applyTo(lib: MockLibrary, project: Project, only: string[] | null, replace: string[]): LibraryApplied {
  const folder = folderOf(lib, project.id);
  const wanted = wantedIn(lib, project);
  const changed = filesIn(lib, project)
    .filter((f) => (f.changes || replace.includes(f.path)) && (!only || only.includes(f.path)))
    .map((f) => f.path);
  if (changed.length === 0) return { files: [], backup: null };
  const hadSome = changed.some((path) => folder.disk[path] !== undefined || (path === CLAUDE && folder.own !== ""));
  lib.seq += 1;
  folder.undo = { id: `la${lib.seq}`, at: Date.now(), disk: { ...folder.disk }, known: { ...folder.known }, written: changed };
  for (const path of changed) folder.disk[path] = folder.known[path] = wanted[path];
  folder.uncommitted = [...new Set([...folder.uncommitted, ...changed])].sort();
  return { files: changed, backup: hadSome ? `.lodestone/backups/${folder.undo.id}` : null };
}

function undoIn(folder: Folder, id: unknown): LibraryUndone {
  const last = folder.undo;
  if (!last || last.id !== id) throw err("changed", "Something changed in the meantime. Look at it again.");
  Object.assign(folder, { disk: last.disk, known: last.known, undo: null });
  folder.uncommitted = folder.uncommitted.filter((f) => !last.written.includes(f));
  return { back: last.written, left: [] };
}

/** Whether a path of a rule covers a file. Only the forms of the examples: `*`, `**` and names. */
function covers(paths: string[], file: string): boolean {
  if (paths.length === 0) return true;
  return paths.some((path) => {
    const glob = path.replace(/[.+^$()|[\]\\]/g, "\\$&").replace(/\*\*\/|\*\*|\*/g, (star) => (star === "*" ? "[^/]*" : star === "**" ? ".*" : "(?:.*/)?"));
    return new RegExp(`^(?:.*/)?${glob}(?:/.*)?$`, "i").test(file);
  });
}

function effective(lib: MockLibrary, project: Project, file: string): Instruction[] {
  const folder = folderOf(lib, project.id);
  const order = lib.order[project.workspace_id] ?? defaultOrder;
  const found = itemsOf(lib, project).flatMap(({ id, name, body }): Instruction[] => {
    if (body.kind === "instructions") {
      const by_hand = folder.disk[CLAUDE] !== undefined && folder.disk[CLAUDE] !== folder.known[CLAUDE];
      return [{ from: "instructions", name: by_hand ? CLAUDE : name, item_id: by_hand ? null : id, path: CLAUDE, priority: null, text: (by_hand && folder.disk[CLAUDE]) || body.text, by_hand }];
    }
    if (body.kind !== "rule" || !covers(body.paths, file)) return [];
    return [{
      from: body.paths.length > 0 ? "scoped_rule" : "whole_rule", name, item_id: id, path: `.claude/rules/${slug(name)}.md`,
      priority: body.priority, text: body.text, by_hand: false,
    }];
  });
  if (folder.own) found.push({ from: "project", name: CLAUDE, item_id: null, path: CLAUDE, priority: null, text: folder.own, by_hand: false });
  const place = (i: Instruction) => order.indexOf(i.from === "scoped_rule" ? "scoped_rules" : "workspace_rules");
  found.sort((a, b) => place(a) - place(b) || (b.priority ?? -1) - (a.priority ?? -1) || a.name.localeCompare(b.name));
  const text = wantedIn(lib, project)[ORDER];
  if (text) found.push({ from: "lodestone", name: ORDER, item_id: null, path: ORDER, priority: null, text: text.trim(), by_hand: false });
  return found;
}

/** What looks like a key. The real check knows more forms. */
export const secret = /\b(sk-[a-z0-9-]{16,}|ghp_[a-z0-9]{20,}|AKIA[A-Z0-9]{16})/i;

/** Commands and skills are both called with a slash, so they share their names. */
const sharesNames = (kind: ItemBody["kind"]) => (kind === "command" ? "skill" : kind);

function checkItem(lib: MockLibrary, next: LibraryItem): void {
  const { name, body } = next;
  if (secret.test(JSON.stringify(body))) {
    throw err("secret", "The text looks like it holds a secret, such as a key. The library becomes files that are committed. Write ${NAME} instead, and keep the value in your environment.");
  }
  if (slug(name) === "") throw err("invalid", "The name needs a letter or a digit.");
  if ("text" in body && body.text.trim() === "") throw err("invalid", "The text is empty.");
  if ((body.kind === "agent" || body.kind === "skill") && body.description.trim() === "") {
    throw err("invalid", "Say when to use it: Claude Code decides by the description.");
  }
  if (body.kind === "hook" && body.command.trim() === "") throw err("invalid", "The command is empty.");
  const same = (i: LibraryItem) =>
    i.id !== next.id && i.id !== next.overrides_id && i.overrides_id !== next.id && i.workspace_id === next.workspace_id &&
    sharesNames(i.body.kind) === sharesNames(body.kind) && slug(i.name) === slug(name) && (!i.project_id || !next.project_id || i.project_id === next.project_id);
  if (lib.items.some(same)) throw err("invalid", `"${name}" is already there. Choose another name.`);
}

function findItem(lib: MockLibrary, id: unknown): LibraryItem {
  const found = lib.items.find((i) => i.id === id);
  if (!found) throw err("not_found", "That item no longer exists.");
  return found;
}

export function add(lib: MockLibrary, next: Omit<LibraryItem, "id">): LibraryItem {
  lib.seq += 1;
  const made = { ...next, id: `li${lib.seq}` };
  checkItem(lib, made);
  lib.items.push(made);
  return made;
}

export function update(lib: MockLibrary, id: unknown, change: Partial<LibraryItem>): LibraryItem {
  const old = findItem(lib, id);
  const next = { ...old, ...change, updated_at: Date.now() };
  // As in the database: which projects use it is not a new version.
  if (next.name !== old.name || JSON.stringify(next.body) !== JSON.stringify(old.body)) next.version = old.version + 1;
  checkItem(lib, next);
  Object.assign(old, next);
  return old;
}

function override(lib: MockLibrary, id: unknown, projectId: string, body: ItemBody, enabled: boolean): LibraryItem {
  const { workspace_id, name } = findItem(lib, id);
  return add(lib, { ...item("", workspace_id, name, body), project_id: projectId, overrides_id: String(id), enabled });
}

/** Takes what somebody wrote in a file over into its item. */
function pull(lib: MockLibrary, project: Project, path: string, onlyHere: boolean): LibraryItem {
  const folder = folderOf(lib, project.id);
  const from = itemsOf(lib, project).find((i) => (path === CLAUDE ? i.body.kind === "instructions" : fileOf(i)?.[0] === path));
  const text = folder.disk[path]?.replace(/^---\n[\s\S]*?\n---\n/, "").trim();
  if (!from || !text || !("text" in from.body)) throw err("invalid", "This cannot be taken over. Change it in the library.");
  const body = { ...from.body, text };
  const saved = onlyHere && !from.project_id ? override(lib, from.id, project.id, body, true) : update(lib, from.id, { body });
  folder.known[path] = folder.disk[path];
  return saved;
}

/** One folder above two of the projects has rules. */
function above(projects: Project[]): RulesAbove[] {
  const folder = "/home/you/code/acme";
  const project_ids = projects.filter((p) => p.root_path.startsWith(`${folder}/`)).map((p) => p.id);
  return project_ids.length > 0 ? [{ folder, project_ids, kinds: ["instructions", "rule", "rule"] }] : [];
}

/** Answers the `library_*` commands. */
export function handleLibrary(lib: MockLibrary, projects: Project[], cmd: string, a: Record<string, unknown>): unknown {
  const project = () => {
    const found = projects.find((p) => p.id === a.projectId);
    if (!found) throw err("not_found", "That project no longer exists.");
    return found;
  };
  // A source can be read before there is a workspace.
  const workspaceId = String(a.workspaceId ?? "");
  switch (cmd) {
    case "library_items":
      return lib.items.filter((i) => i.workspace_id === workspaceId);
    case "library_create": {
      const more = { project_id: a.projectId as string | null, used_by: a.usedBy as string[] | null };
      return add(lib, item("", workspaceId, String(a.name).trim(), a.body as ItemBody, more));
    }
    case "library_update": {
      if (findItem(lib, a.id).version !== a.version) {
        throw err("invalid", "This was changed in the meantime. Look at the newest version first.");
      }
      return update(lib, a.id, { name: String(a.name).trim(), used_by: a.usedBy as string[] | null, body: a.body as ItemBody });
    }
    case "library_override":
      return override(lib, a.id, project().id, a.body as ItemBody, a.enabled === true);
    case "library_set_enabled":
      findItem(lib, a.id).enabled = a.enabled === true;
      return null;
    case "library_delete": {
      const gone = findItem(lib, a.id);
      lib.items = lib.items.filter((i) => i !== gone);
      for (const i of lib.items) if (i.overrides_id === gone.id) i.overrides_id = null;
      return null;
    }
    case "library_order":
      return lib.order[workspaceId] ?? defaultOrder;
    case "library_set_order":
      lib.order[workspaceId] = a.order as InstructionSource[];
      return null;
    case "library_projects":
      return projects.filter((p) => p.workspace_id === workspaceId).map((p) => lookAt(lib, p));
    case "library_file": {
      const folder = folderOf(lib, project().id);
      const path = String(a.path);
      const file = filesIn(lib, project()).find((f) => f.path === path);
      if (!file) throw err("changed", "Something changed in the meantime. Look at it again.");
      const [before, library] = [folder.disk[path], wantedIn(lib, project())[path]].map((part) => wholeText(folder, path, part));
      return { before, library, after: file.changes ? library : before } satisfies LibraryFileTexts;
    }
    case "library_apply":
      checkStamp(lib, project(), a.stamp);
      return applyTo(lib, project(), a.only as string[] | null, a.replace as string[]);
    case "library_undo":
      return undoIn(folderOf(lib, project().id), a.id);
    case "library_pull":
      checkStamp(lib, project(), a.stamp);
      return pull(lib, project(), String(a.path), a.onlyHere === true);
    case "library_effective":
      return effective(lib, project(), String(a.path));
    case "library_rules_above":
      return above(projects.filter((p) => p.workspace_id === workspaceId));
    case "library_sources":
    case "library_look_at":
    case "library_take":
    case "library_remove_source":
    case "library_pack_check":
    case "library_pack_export":
      return handleSources(lib, workspaceId, cmd, a);
    default:
      throw err("internal", `The browser stand-in does not know ${cmd}.`);
  }
}
