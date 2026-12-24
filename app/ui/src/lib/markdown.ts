/** A list entry; `depth` counts from 0 and `marker` is its number, or null for a bullet. */
export interface ListItem {
  depth: number;
  marker: string | null;
  text: string;
}

/** A part of a Markdown document. */
export type Block =
  | { kind: "heading"; level: number; text: string }
  | { kind: "paragraph"; text: string }
  | { kind: "code"; text: string }
  | { kind: "list"; items: ListItem[] }
  | { kind: "table"; head: string[]; rows: string[][] };

/** A piece of a line. */
export interface Span {
  kind: "text" | "code" | "bold" | "italic" | "link";
  text: string;
}

/** The start of a block of code. After backticks, more of them on the line mean code in a sentence. */
const fence = /^\s*(`{3,}(?!.*`)|~{3,})/;

/** True for the line that ends the block: the same character, at least as often, and nothing else. */
function closes(line: string, opening: string): boolean {
  const mark = line.trim();
  return mark.length >= opening.length && mark === opening.charAt(0).repeat(mark.length);
}
const heading = /^(#{1,6})\s+(.*?)\s*#*$/;
const listItem = /^(\s*)(?:[-*+]|(\d+)[.)])\s+(.*)$/;
const tableRule = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

function cells(line: string): string[] {
  return line
    .trim()
    .replace(/^\||\|$/g, "")
    .split(/(?<!\\)\|/)
    .map((cell) => cell.trim().replaceAll("\\|", "|"));
}

/**
 * Reads the Markdown that plans are written in: headings, paragraphs, lists, code and tables.
 * Anything else, HTML included, stays visible as the text it is.
 */
export function parseMarkdown(source: string): Block[] {
  const lines = source.replaceAll("\r\n", "\n").split("\n");
  const blocks: Block[] = [];
  let open: Block | null = null; // a paragraph or list that the next line may continue
  const add = (block: Block) => {
    blocks.push(block);
    open = block;
  };

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i]!;
    const last = open as Block | null;
    const opening = fence.exec(line)?.[1];
    if (opening) {
      const end = lines.findIndex((l, k) => k > i && closes(l, opening));
      const stop = end < 0 ? lines.length : end;
      blocks.push({ kind: "code", text: lines.slice(i + 1, stop).join("\n") });
      open = null;
      i = stop;
      continue;
    }
    if (!line.trim()) {
      // A list goes on after an empty line; a paragraph ends.
      if (last?.kind !== "list") open = null;
      continue;
    }
    const title = heading.exec(line);
    if (title) {
      blocks.push({ kind: "heading", level: title[1]!.length, text: title[2]! });
      open = null;
      continue;
    }
    if (line.includes("|") && lines[i + 1]?.includes("|") && tableRule.test(lines[i + 1]!)) {
      const rows: string[][] = [];
      let next = i + 2;
      for (; next < lines.length && lines[next]!.includes("|"); next += 1) rows.push(cells(lines[next]!));
      blocks.push({ kind: "table", head: cells(line), rows });
      open = null;
      i = next - 1;
      continue;
    }
    const entry = listItem.exec(line);
    if (entry) {
      const item = { depth: Math.floor(entry[1]!.length / 2), marker: entry[2] ?? null, text: entry[3]! };
      if (last?.kind === "list") last.items.push(item);
      else add({ kind: "list", items: [item] });
      continue;
    }
    const text = line.trim();
    const item = last?.kind === "list" ? last.items.at(-1) : undefined;
    if (item && (/^\s/.test(line) || lines[i - 1]?.trim())) item.text += ` ${text}`;
    else if (last?.kind === "paragraph") last.text += ` ${text}`;
    else add({ kind: "paragraph", text });
  }
  return blocks;
}

const inline = /`([^`]+)`|\*\*(.+?)\*\*|(?<![\w*])\*([^\s*](?:[^*]*[^\s*])?)\*(?![\w*])|(?<!\w)_([^\s_](?:[^_]*[^\s_])?)_(?!\w)|\[([^\]]+)\]\(([^)\s]+)\)/g;

/** Splits a line. A link becomes its text and address: a document never opens or loads anything. */
export function parseInline(text: string): Span[] {
  const spans: Span[] = [];
  let at = 0;
  for (const match of text.matchAll(inline)) {
    if (match.index > at) spans.push({ kind: "text", text: text.slice(at, match.index) });
    const [whole, code, bold, star, underscore, label, address] = match;
    if (code !== undefined) spans.push({ kind: "code", text: code });
    else if (bold !== undefined) spans.push({ kind: "bold", text: bold });
    else if (label !== undefined) spans.push({ kind: "text", text: label === address ? label : `${label} (${address})` });
    else spans.push({ kind: "italic", text: star ?? underscore ?? "" });
    at = match.index + whole.length;
  }
  if (at < text.length) spans.push({ kind: "text", text: text.slice(at) });
  return spans;
}

/** An address in a text, without the mark that ends the sentence. */
const address = /https?:\/\/[^\s<>"'`]*[^\s<>"'`.,;:!?)\]}]/g;

/** Cuts a text where addresses of web pages are. The whole address is the link, so nobody clicks on another one than they read. */
export function parseLinks(text: string): Span[] {
  const spans: Span[] = [];
  let at = 0;
  for (const match of text.matchAll(address)) {
    if (match.index > at) spans.push({ kind: "text", text: text.slice(at, match.index) });
    spans.push({ kind: "link", text: match[0] });
    at = match.index + match[0].length;
  }
  if (at < text.length) spans.push({ kind: "text", text: text.slice(at) });
  return spans;
}

/** One line without its marks, for where only a plain text can stand. */
export function plainLine(text: string): string {
  return parseInline(text)
    .map((span) => (span.kind === "bold" ? plainLine(span.text) : span.text))
    .join("");
}
