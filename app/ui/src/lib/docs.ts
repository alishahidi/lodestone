import type { DocFile } from "@/bindings";
import { parseInline, parseMarkdown, type Block } from "./markdown";

/** Where a project keeps layouts of its own. */
export const LAYOUTS = ".lodestone/layouts/";
/** What every document of the project follows. It is a document too. */
export const STYLE = ".lodestone/layouts/RULES.md";

/** The parts of a sort of document. A line in square brackets says what belongs there. */
export interface Layout {
  id: string;
  name: string;
  /** For whom it is, and what it answers. */
  what: string;
  /** Where such a document usually stands. */
  folder: string;
  text: string;
}

const layout = (id: string, name: string, what: string, folder: string, parts: [string, string][]): Layout => ({
  id, name, what, folder,
  text: [`# [${name}]`, "", ...parts.flatMap(([title, hint]) => [`## ${title}`, "", `[${hint}]`, ""])].join("\n"),
});

export const layouts: Layout[] = [
  layout("guide", "Guide", "Leads somebody through one job, step by step.", "docs/guides", [["What you get", "One sentence: what works at the end"], ["Before you begin", "What must be there first"], ["Steps", "Numbered steps, one action each"], ["When it does not work", "The usual problems and their answers"]]),
  layout("overview", "Architecture", "How the parts fit together, for a new developer.", "docs", [["In short", "What the system does, in three sentences"], ["Parts", "Each part, what it does and where its code is"], ["How a request goes through", "The way of one typical request"], ["Data", "What is kept, and where"], ["Outside services", "What it needs from others, and what happens without them"]]),
  layout("api", "API", "What others can call, and what they get.", "docs/api", [["In short", "What this API is for"], ["Who may call it", "How a caller proves who it is"], ["Calls", "Each call with an example of the question and the answer"], ["Errors", "Each error, when it comes and what to do"]]),
  layout("decision", "Decision", "Why something is as it is.", "docs/decisions", [["The question", "What had to be decided, and why then"], ["What we chose", "The decision in one or two sentences"], ["What else was possible", "The other ways, and why not"], ["What follows from it", "What becomes easier, and what harder"]]),
  layout("runbook", "Runbook", "What to do when something breaks at night.", "docs/runbooks", [["How you notice it", "The alarm or the complaint"], ["First help", "What to do in the first minutes"], ["Find the cause", "Where to look, in order"], ["Afterwards", "Whom to tell, and what to write down"]]),
  layout("release", "Release notes", "What is new for the people who use it.", "docs/releases", [["New", "What people can do now"], ["Better", "What works better"], ["Put right", "What was wrong"], ["What you have to do", "Steps for an update, or: nothing"]]),
  { id: "empty", name: "Empty", what: "Only a title.", folder: "docs", text: "# [Title]\n" },
];

/** The layouts to choose from: the project's own first. */
export function allLayouts(files: DocFile[]): { id: string; name: string; what: string; path: string | null }[] {
  const own = files.filter((f) => f.path.startsWith(LAYOUTS) && f.path !== STYLE);
  return [...own.map((f) => ({ id: f.path, name: f.title.replace(/[[\]]/g, ""), what: "A layout of this project.", path: f.path })), ...layouts.map((l) => ({ ...l, path: null }))];
}

/** A title as the name of a file. Letters of every language stay, and none is cut in half. */
export function fileName(title: string): string {
  const letters = [...title.trim().toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-|-$/g, "")];
  return `${letters.slice(0, 60).join("").replace(/-$/, "") || "document"}.md`;
}

/** A layout with its title filled in. */
export const withTitle = (text: string, title: string) => text.replace(/^# .*$/m, () => `# ${title.trim()}`);

const headings = (blocks: Block[]) => blocks.flatMap((b) => (b.kind === "heading" ? [b] : []));

/** Where a link of a document leads, as a path of the project. `null` for one that leads elsewhere. */
function target(from: string, link: string): string | null {
  const [path = ""] = link.split("#");
  if (!path || /^[a-z][a-z0-9+.-]*:|^\//i.test(path)) return null;
  const parts = from.split("/").slice(0, -1);
  for (const part of decodeURI(path).split("/")) {
    if (part === "..") parts.pop();
    else if (part !== ".") parts.push(part);
  }
  return parts.join("/");
}

/** What a reader would stumble over: found by rules, without Claude Code. Links are looked at when they lead to a document. */
export function problemsOf(path: string, text: string, files: DocFile[]): string[] {
  const blocks = parseMarkdown(text);
  const all = headings(blocks);
  const problems: string[] = [];
  if (all[0]?.level !== 1) problems.push("It does not begin with a title.");
  if (all.filter((h) => h.level === 1).length > 1) problems.push("It has more than one title.");
  const jump = all.find((h, i) => i > 0 && h.level > all[i - 1]!.level + 1);
  if (jump) problems.push(`"${jump.text}" is too deep for the heading above it.`);
  const plain = text.replace(/^(\s*)(`{3,}|~{3,})[\s\S]*?^\s*\2\s*$/gm, "").replace(/`[^`\n]*`/g, "");
  const open = plain.split("\n").filter((l) => /^(#+ )?\[[^\]]+\]\s*$/.test(l.trim())).length;
  if (open > 0) problems.push(open === 1 ? "One place is not filled in." : `${open} places are not filled in.`);
  const known = new Set(files.map((f) => f.path));
  for (const [, link = ""] of plain.matchAll(/\]\(([^)\s]+)\)/g)) {
    let to: string | null;
    try {
      to = target(path, link);
    } catch {
      to = link;
    }
    if (to?.endsWith(".md") && !known.has(to)) problems.push(`The link to ${link} leads nowhere.`);
  }
  return [...new Set(problems)];
}

const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function inline(text: string): string {
  return parseInline(text).map((s) => {
    if (s.kind === "code") return `<code>${escape(s.text)}</code>`;
    if (s.kind === "bold") return `<strong>${inline(s.text)}</strong>`;
    if (s.kind === "italic") return `<em>${escape(s.text)}</em>`;
    return escape(s.text);
  }).join("");
}

function block(b: Block): string {
  if (b.kind === "heading") return `<h${b.level} dir="auto">${inline(b.text)}</h${b.level}>`;
  if (b.kind === "paragraph") return `<p dir="auto">${inline(b.text)}</p>`;
  if (b.kind === "code") return `<pre dir="ltr"><code>${escape(b.text)}</code></pre>`;
  if (b.kind === "list") return `<ul dir="auto">${b.items.map((i) => `<li style="margin-inline-start:${i.depth * 1.5}em"${i.marker === null ? "" : ` data-n="${escape(i.marker)}."`}>${inline(i.text)}</li>`).join("")}</ul>`;
  const row = (cells: string[], tag: string) => `<tr>${cells.map((c) => `<${tag}>${inline(c)}</${tag}>`).join("")}</tr>`;
  return `<table dir="auto"><thead>${row(b.head, "th")}</thead><tbody>${b.rows.map((r) => row(r, "td")).join("")}</tbody></table>`;
}

/** A document as one web page that needs nothing else. Nothing in the text can become code of the page. */
export function toHtml(title: string, text: string): string {
  return `<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>${escape(title)}</title>
<style>body{max-width:44em;margin:3em auto;padding:0 1.5em;font:16px/1.6 system-ui,sans-serif;color:#1e1d1c}h1,h2,h3{line-height:1.25;margin-top:1.8em}code,pre{font-family:ui-monospace,monospace;font-size:.9em;background:#f4f2ee}pre{padding:1em;overflow:auto}table{border-collapse:collapse}td,th{border:1px solid #cac7bf;padding:.4em .7em;text-align:start}ul{list-style:none;padding:0}li::before{content:"–";margin-inline-end:.6em}li[data-n]::before{content:attr(data-n)}</style></head>
<body>
${parseMarkdown(text).map(block).join("\n")}
</body></html>
`;
}

/** The request that lets Claude Code write documents by a layout and the rules of the project. */
export function writeRequest({ titles, folder, layout: text, about, hasRules }: { titles: string[]; folder: string; layout: string; about: string; hasRules: boolean }): string {
  const files = titles.map((t) => `- ${folder}/${fileName(t)}: ${t.trim()}`);
  return [
    titles.length === 1 ? `Write the document "${titles[0]!.trim()}"` : `Write ${titles.length} documents in ${folder}`,
    "",
    "The files:",
    ...files,
    ...(about.trim() ? ["", "What they are about:", about.trim()] : []),
    "",
    "Each document has these parts, in this order. A line in square brackets says what belongs there, and is replaced:",
    "",
    text.trim(),
    "",
    "Rules:",
    ...(hasRules ? [`- Follow ${STYLE}.`] : []),
    "- Look at the code first, and write only what you saw there. Say so where something is not known.",
    "- Link to the other documents of the project where that helps, with relative links that work.",
    "- Change no other files, except a list of documents that has to name the new ones.",
    "- Never write a password, a key, a token or data of a person.",
  ].join("\n");
}
