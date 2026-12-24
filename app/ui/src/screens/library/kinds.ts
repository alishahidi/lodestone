import type { ItemBody, LibraryItem } from "@/bindings";

/** What an item is. */
export type Kind = ItemBody["kind"];

/** The kinds in the order of the design: the name of the list, of one item, and what stands in the big field. */
export const kinds: { kind: Kind; title: string; one: string; text: string }[] = [
  { kind: "rule", title: "Rules", one: "rule", text: "Content" },
  { kind: "instructions", title: "Instructions", one: "instructions", text: "Content" },
  { kind: "agent", title: "Agents", one: "agent", text: "Prompt" },
  { kind: "skill", title: "Skills", one: "skill", text: "SKILL.md" },
  { kind: "hook", title: "Hooks", one: "hook", text: "Command" },
  { kind: "command", title: "Commands", one: "command", text: "Prompt" },
  { kind: "mcp_server", title: "MCP servers", one: "MCP server", text: "" },
  { kind: "context", title: "Context", one: "document", text: "Document" },
  { kind: "template", title: "Templates", one: "template", text: "Template" },
  { kind: "request", title: "Requests", one: "requests", text: "Requests" },
];

/** A new item of a kind, before anything is typed. */
export function emptyBody(kind: Kind): ItemBody {
  switch (kind) {
    case "rule":
      return { kind, paths: [], priority: 50, text: "" };
    case "instructions":
      return { kind, file: "CLAUDE.md", text: "" };
    case "agent":
      return { kind, description: "", model: null, tools: [], text: "" };
    case "skill":
      return { kind, description: "", tags: [], text: "", files: [] };
    case "hook":
      return { kind, event: "Stop", matcher: "", command: "", timeout_secs: null, status_message: "", known_failures: "", files: [] };
    case "command":
      return { kind, description: "", argument_hint: "", text: "" };
    case "mcp_server":
      return { kind, server: { type: "stdio", command: "", args: [], env: {} } };
    case "context":
      return { kind, path: "", text: "" };
    case "template":
    case "request":
      return { kind, text: "" };
  }
}

/**
 * The items a project has: its own, and those of the workspace that it uses, also when they are off. Its version of an
 * item stands in that item's place.
 */
export function itemsIn(items: LibraryItem[], projectId: string | null): LibraryItem[] {
  if (!projectId) return items.filter((i) => !i.project_id);
  const own = items.filter((i) => i.project_id === projectId);
  const replaced = own.map((i) => i.overrides_id);
  const used = (i: LibraryItem) => !i.project_id && (!i.used_by || i.used_by.includes(projectId));
  return items.filter((i) => own.includes(i) || (used(i) && !replaced.includes(i.id)));
}

/** Splits at commas and new lines, but not inside `{a,b}`. */
export function parseList(text: string): string[] {
  const parts: string[] = [""];
  let depth = 0;
  for (const c of text) {
    if (c === "{") depth += 1;
    if (c === "}") depth = Math.max(0, depth - 1);
    if (c === "\n" || (c === "," && depth === 0)) parts.push("");
    else parts[parts.length - 1] += c;
  }
  return parts.map((p) => p.trim()).filter(Boolean);
}

/** One value on each line. Spaces inside a line stay. */
export const parseLines = (text: string): string[] => text.split("\n").filter((line) => line.trim() !== "");

/** `NAME=value` or `Name: value` on each line. A line without a value keeps its name. */
export function parsePairs(text: string, sign: "=" | ":"): Record<string, string> {
  const pairs = parseLines(text).map((line) => {
    const at = line.indexOf(sign);
    return at < 0 ? [line.trim(), ""] : [line.slice(0, at).trim(), line.slice(at + 1).trim()];
  });
  return Object.fromEntries(pairs) as Record<string, string>;
}

/** The opposite of {@link parsePairs}. */
export const writePairs = (pairs: Record<string, string>, sign: "=" | ":"): string =>
  Object.entries(pairs)
    .map(([name, value]) => `${name}${sign === ":" ? ": " : sign}${value}`)
    .join("\n");

/** The name of an item in the names of its files, as the backend makes it. */
const slug = (name: string) =>
  name.toLowerCase().replace(/[^\p{L}\p{N}_]+/gu, "-").replace(/^-+/, "").slice(0, 60).replace(/-+$/, "") || "<name>";

/** The name of the file that keeps a hook's list. */
export const listPath = (name: string): string => `.claude/hooks/${slug(name)}-known-failures.txt`;

/** The file of a project that an item becomes, or a part of. */
export function filePath(name: string, body: ItemBody): string {
  switch (body.kind) {
    case "rule":
      return `.claude/rules/${slug(name)}.md`;
    case "instructions":
      return body.file;
    case "agent":
      return `.claude/agents/${slug(name)}.md`;
    case "skill":
      return body.tags?.length ? `no file, only for ${body.tags.join(" or ")} tasks` : `.claude/skills/${slug(name)}/SKILL.md`;
    case "hook":
      return ".claude/settings.json";
    case "command":
      return `.claude/commands/${slug(name)}.md`;
    case "mcp_server":
      return ".mcp.json";
    case "context":
      return body.path;
    case "template":
      return `.claude/templates/${slug(name)}.md`;
    case "request":
      return `.claude/requests/${slug(name)}.http`;
  }
}

/** Whether an item starts a program on this computer. Claude Code runs the marked lines of a command or a skill in a shell. */
export const startsProgram = (body: ItemBody): boolean =>
  body.kind === "hook" ||
  (body.kind === "mcp_server" && body.server.type === "stdio") ||
  ((body.kind === "command" || body.kind === "skill") && (body.text.includes("!`") || body.text.includes("```!")));

/** What an item runs, as somebody would type it. Empty when it starts nothing. */
export function programOf(body: ItemBody): string {
  if (body.kind === "hook") return body.command;
  if (body.kind === "mcp_server") return body.server.type === "stdio" ? [body.server.command, ...body.server.args].join(" ") : "";
  if (!startsProgram(body) || !("text" in body)) return "";
  const lines = body.text.split("\n");
  let isInside = false;
  // Whole lines: a mark that is never closed must be seen too.
  return lines
    .filter((line) => {
      if (isInside) {
        isInside = !line.trimStart().startsWith("```");
        return isInside;
      }
      isInside = line.includes("```!");
      return isInside || line.includes("!`");
    })
    .join("\n");
}

/** A number of items of one kind, such as "2 rules". */
export function countOf(kind: Kind, n: number): string {
  if (kind === "context") return `${n} ${n === 1 ? "document" : "documents"}`;
  // Both are words for many. One of them is one file.
  if (n === 1 && (kind === "instructions" || kind === "request")) return kind === "request" ? "1 file of requests" : "1 file of instructions";
  const { one, title } = kinds.find((k) => k.kind === kind) ?? { one: "item", title: "Items" };
  return `${n} ${n === 1 ? one : title.replace(/^[A-Z](?=[a-z])/, (c) => c.toLowerCase())}`;
}

/** What is in a list of items, by kind: "5 rules, 2 skills". */
export function countsOf(all: Kind[]): string {
  const some = kinds.map((k) => ({ kind: k.kind, n: all.filter((kind) => kind === k.kind).length })).filter((k) => k.n > 0);
  return some.map((k) => countOf(k.kind, k.n)).join(", ");
}
