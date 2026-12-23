/** Where the items of the browser's stand-in come from: a few folders and repositories that live only here. */
import type { Finding, ItemBody, LibraryItem, LibrarySource, PackCheck, ReviewItem, SourceKind, SourceReview } from "@/bindings";
import { folderName } from "@/lib/path";
import { add, err, hook, item, rule, secret, slug, update, type MockLibrary } from "./library";

interface Found {
  name: string;
  body: ItemBody;
  place: string;
  notes?: string[];
}

interface Source {
  name: string;
  items: Found[];
  notes?: string[];
}

/** What the stand-in knows about sources. */
export interface MockSources {
  all: LibrarySource[];
  /** By item: its source, and what that one said when the item was taken. */
  origins: Record<string, { source: string; found: Found } | undefined>;
  looks: { review: SourceReview; from: Source }[];
  /** The folders of exported packs. */
  packs: string[];
}

const JAVA = "/home/you/packs/java-service-basics";
const UI = "https://git.example.com/acme/accessible-ui.git";

const skill = (name: string, tags: string[], description: string, text: string): Found => ({
  name, place: `${name}/SKILL.md`, body: { kind: "skill", description, tags, text, files: [] },
});

const lodestone: Source = {
  name: "Skills of Lodestone",
  items: [
    skill("a11y-review", ["ui"], "Use it after a screen or a component was added or changed.", "# Check a screen for everybody\n\n1. Use the keyboard alone."),
    skill("api-contract-check", ["api"], "Use it when an HTTP or RPC API is added or changed.", "# Compare the contract with the code\n\n1. Find the contract."),
    skill("database-migration", ["db"], "Use it when a database schema changes.", "# Change a schema without losing anything\n\n1. Read how this project does it."),
    skill("find-the-cause", [], "Use it when something fails and the reason is not clear.", "# Find the cause before you change anything\n\n1. See it fail."),
    skill("release-notes", [], "Use it to write release notes.", "# Write release notes\n\n1. Find the range."),
  ],
};

/** A folder that somebody used before Lodestone. */
const setup = (address: string): Source => ({
  name: folderName(address) || "setup",
  items: [
    { name: "Error messages", place: ".claude/rules/error-messages.md", body: rule(50, ["src/**"], "Say what went wrong and what to do next. No codes without words.") },
    { name: "Tests", place: ".claude/rules/tests.md", body: rule(50, ["**/*test*", "**/*Test.java"], "Test behaviour through the public API. Mock only what you do not own.") },
    { name: "Deploy", place: ".claude/rules/deploy.md", body: rule(50, [], "Use sk-ant-0123456789abcdefghij to deploy.") },
    { name: `${folderName(address)}: CLAUDE.md`, place: "CLAUDE.md", body: { kind: "instructions", file: "CLAUDE.md", text: "# Conventions\n\n- Small commits.\n- Ask before you touch the public API." }, notes: ["It names other files with @. They do not come along."] },
    { name: "Format", place: ".claude/settings.json", body: hook("PostToolUse", "Edit|Write", ".claude/hooks/format.sh", { files: [{ path: "format.sh", text: "#!/bin/sh\nmake format\n", executable: true }] }) },
    { name: "tickets", place: ".mcp.json", body: { kind: "mcp_server", server: { type: "http", url: "https://tickets.example.com/mcp", headers: { Authorization: "Bearer ${TICKETS_TOKEN}" } } } },
    { name: "Glossary", place: "docs/glossary.md", body: { kind: "context", path: "docs/glossary.md", text: "An invoice is open until it is paid or void." } },
  ],
  notes: ["Of .claude/settings.json only the hooks come along. These settings stay where they are: permissions."],
});

function read(lib: MockLibrary, kind: SourceKind, address: string): Source {
  if (kind === "built_in") return lodestone;
  if (/nowhere/.test(address)) {
    throw kind === "git"
      ? err("git", "Git could not copy that repository. Check the address, and that git can sign in there.")
      : err("invalid", `There is no folder ${address}.`);
  }
  if (/empty/.test(address)) return { name: folderName(address), items: [] };
  const known = Object.values(lib.sources.origins).filter((o) => lib.sources.all.find((s) => s.id === o?.source)?.address === address);
  if (address === JAVA) return { name: "java-service-basics", items: known.flatMap((o) => o?.found ?? []) };
  if (address === UI) {
    const items = known.flatMap((o) => o?.found ?? []).map((found) =>
      found.body.kind === "rule" ? { ...found, body: { ...found.body, text: `${found.body.text.replace(/ Every image has a text\.$/, "")} Every image has a text.` } } : found,
    );
    const focus = { name: "Focus", place: "rules/focus.md", body: rule(60, ["src/**/*.tsx"], "A dialog gives the focus back to what opened it.") };
    return { name: "accessible-ui", items: [...items.filter((i) => i.name !== focus.name), focus] };
  }
  const from = setup(address);
  return kind === "git" ? { ...from, name: from.name.replace(/\.git$/, "") } : from;
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

function beside(lib: MockLibrary, workspaceId: string, source: LibrarySource | undefined, { name, body, place, notes = [] }: Found): ReviewItem {
  const about = { name, kind: body.kind, place, notes, why: null, body, now: null };
  if (secret.test(JSON.stringify(body))) {
    return { ...about, state: "refused", body: null, why: "It looks like the text holds a secret, such as a key. Write ${NAME} there instead, and look again." };
  }
  const own = lib.items.filter((i) => i.workspace_id === workspaceId && !i.project_id);
  const isFrom = (i: LibraryItem) => {
    const origin = lib.sources.origins[i.id];
    return origin?.source === source?.id && origin?.found.name === name && i.body.kind === body.kind;
  };
  const mine = own.find((i) => source && isFrom(i)) ?? own.find((i) => i.body.kind === body.kind && slug(i.name) === slug(name));
  if (!mine) return { ...about, state: "new" };
  const now = { name: mine.name, body: mine.body };
  if (same(mine.body, body)) return { ...about, now, state: "same" };
  const old = isFrom(mine) ? lib.sources.origins[mine.id]?.found.body : undefined;
  if (same(old, mine.body)) return { ...about, now, state: "updated" };
  if (same(old, body)) return { ...about, now, state: "same", why: "You changed it since. The source still says what it said." };
  return { ...about, now, state: "changed", why: old ? "You changed it since, and so did the source." : null };
}

function lookAt(lib: MockLibrary, workspaceId: string, asked: SourceKind | null, typed: string): SourceReview {
  const address = typed.trim();
  const isGit = /:\/\/|@/.test(address);
  if (!asked && !isGit && !address.startsWith("/")) {
    throw err("invalid", "Write the whole path of a folder, or a git address such as https://git.example.com/team/pack.git.");
  }
  const kind = asked ?? (isGit ? "git" : "folder");
  const from = read(lib, kind, address);
  const source = lib.sources.all.find((s) => s.workspace_id === workspaceId && s.kind === kind && s.address === address);
  const items = from.items.map((found) => beside(lib, workspaceId, source, found));
  lib.seq += 1;
  const review = { id: `lo${lib.seq}`, kind, address, name: from.name, items, notes: from.notes ?? [], gone: [], stamp: JSON.stringify(items) };
  lib.sources.looks.push({ review, from });
  return review;
}

function take(lib: MockLibrary, workspaceId: string, id: unknown, stamp: unknown, chosen: number[]): void {
  const look = lib.sources.looks.find((l) => l.review.id === id);
  if (!look) throw err("changed", "Something changed in the meantime. Look at it again.");
  const { review: { kind, address, name }, from } = look;
  let source = lib.sources.all.find((s) => s.workspace_id === workspaceId && s.kind === kind && s.address === address);
  const items = from.items.map((found) => beside(lib, workspaceId, source, found));
  if (JSON.stringify(items) !== stamp) throw err("changed", "Something changed in the meantime. Look at it again.");
  if (!source) {
    lib.seq += 1;
    source = { id: `ls${lib.seq}`, workspace_id: workspaceId, kind, address, name, revision: null, created_at: Date.now(), updated_at: Date.now() };
    lib.sources.all.push(source);
  }
  for (const at of chosen) {
    const found = from.items[at];
    if (!found) continue;
    const mine = items[at]?.now && lib.items.find((i) => i.workspace_id === workspaceId && !i.project_id && i.name === items[at]?.now?.name && i.body.kind === found.body.kind);
    const more = { source_id: source.id };
    const taken = mine ? update(lib, mine.id, { body: found.body, ...more }) : add(lib, item("", workspaceId, found.name, found.body, more));
    lib.sources.origins[taken.id] = { source: source.id, found };
  }
}

/** Two packs of the design: one from a folder, and one from git that has something new. */
export function seedSources(lib: MockLibrary, workspaceId: string): void {
  const packs: [SourceKind, string, string, string[]][] = [
    ["folder", JAVA, "java-service-basics", ["Java style", "Persistence", "Money and rounding", "migration-writer"]],
    ["git", UI, "accessible-ui", ["React components", "a11y-review"]],
  ];
  for (const [kind, address, name, names] of packs) {
    const id = `ls-${name}`;
    lib.sources.all.push({ id, workspace_id: workspaceId, kind, address, name, revision: null, created_at: Date.now(), updated_at: Date.now() });
    for (const i of lib.items.filter((i) => names.includes(i.name))) {
      i.source_id = id;
      const folder = i.body.kind === "rule" ? "rules/" : "skills/";
      lib.sources.origins[i.id] = { source: id, found: { name: i.name, body: i.body, place: `${folder}${slug(i.name)}${i.body.kind === "rule" ? ".md" : "/SKILL.md"}` } };
    }
  }
}

/** Looks for hosts of a private network. The real check knows more. */
function check(lib: MockLibrary, workspaceId: string, kinds: string[]): PackCheck {
  const own = lib.items.filter((i) => i.workspace_id === workspaceId && !i.project_id && i.enabled && kinds.includes(i.body.kind));
  const isPrivate = (text: string) => /\.internal\b/.test(text);
  const findings = own.flatMap(({ name, body }): Finding[] => {
    const text = "text" in body ? body.text : "";
    if (isPrivate(text)) return [{ kind: "private_host", item: name, place: "text", line: text.split("\n").findIndex(isPrivate) + 1 }];
    return isPrivate(JSON.stringify(body)) ? [{ kind: "private_host", item: name, place: "the value of PGHOST", line: 1 }] : [];
  });
  return { items: own.length, findings };
}

/** Answers the commands about sources. */
export function handleSources(lib: MockLibrary, workspaceId: string, cmd: string, a: Record<string, unknown>): unknown {
  switch (cmd) {
    case "library_sources":
      return lib.sources.all.filter((s) => s.workspace_id === workspaceId);
    case "library_look_at":
      return lookAt(lib, workspaceId, a.kind as SourceKind | null, String(a.address));
    case "library_take":
      take(lib, workspaceId, a.id, a.stamp, a.chosen as number[]);
      return null;
    case "library_pack_check":
      return check(lib, workspaceId, a.kinds as string[]);
    case "library_pack_export": {
      const { items, findings } = check(lib, workspaceId, a.kinds as string[]);
      const root = `${String(a.folder)}/${slug(String(a.name))}`;
      if (items === 0) throw err("invalid", "There is nothing to export. Choose at least one kind of item.");
      if (findings.length > 0 && !a.placeholders) throw err("secrets", "The pack was not written: there are secrets or private names in it.");
      if (lib.sources.packs.includes(root) && !a.replace) throw err("pack_exists", `There is a pack already in ${root}.`);
      lib.sources.packs = [...new Set([...lib.sources.packs, root])];
      return root;
    }
    default: {
      const left: string[] = [];
      const own = lib.items.filter((i) => i.source_id === a.id);
      for (const i of own) {
        if (same(lib.sources.origins[i.id]?.found.body, i.body)) lib.items = lib.items.filter((x) => x !== i);
        else {
          i.source_id = null;
          left.push(i.name);
        }
      }
      lib.sources.all = lib.sources.all.filter((s) => s.id !== a.id);
      return left;
    }
  }
}
