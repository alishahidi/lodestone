/** The documents of the projects in the browser's stand-in. */
import type { DocText } from "@/bindings";
import { err } from "./library";

const HOUR = 3_600_000;
export type DocDb = Map<string, Map<string, { text: string; at: number }>>;

const first = (): [string, string][] => [
  ["README.md", "# Billing\n\nMakes invoices and sends them. Begin with [the guide](docs/guides/run-it.md).\n"],
  ["docs/guides/run-it.md", "# Run it on your computer\n\n## Before you begin\n\nYou need Java 21 and Docker.\n\n## Steps\n\n1. Start the database.\n2. Run `./gradlew bootRun`.\n\n| Port | What |\n| --- | --- |\n| 8080 | The API |\n"],
  ["docs/api/invoices.md", "# Invoices API\n\nMore is in [the errors](errors.md).\n\n## Calls\n\n`GET /invoices/{id}` gives one invoice.\n"],
  [".lodestone/docs/ARCHITECTURE.md", "# Architecture\n\nOne service and one database.\n"],
];

const stamp = (text: string) => `${text.length}-${[...text].reduce((sum, c) => (sum * 31 + c.charCodeAt(0)) >>> 0, 7)}`;

export function handleDocs(db: DocDb, cmd: string, a: Record<string, unknown>): unknown {
  if (cmd === "doc_export") return `/home/ada/Downloads/${String(a.name)}`;
  // The browser has no print dialog here.
  if (cmd === "doc_print") return null;
  const id = String(a.projectId);
  const files = db.get(id) ?? new Map(first().map(([path, text], i) => [path, { text, at: Date.now() - (i + 1) * 5 * HOUR }]));
  db.set(id, files);
  if (cmd === "doc_list") {
    return [...files].map(([path, { text, at }]) => ({ path, title: /^# (.+)$/m.exec(text)?.[1] ?? path.split("/").at(-1) ?? path, changed_at: at })).sort((x, y) => (x.path < y.path ? -1 : 1));
  }
  const path = String(a.path);
  const there = files.get(path);
  if (cmd === "doc_read") {
    if (!there) throw err("not_found", `${path} is not there any more.`);
    return { path, text: there.text, stamp: stamp(there.text) } satisfies DocText;
  }
  if (!path.endsWith(".md")) throw err("invalid", "The name of a document ends with .md.");
  if ((there ? stamp(there.text) : null) !== a.stamp) throw err("changed", a.stamp ? `${path} has changed since you began to edit it.` : `There is a document ${path} already. Choose another name.`);
  const text = String(a.text);
  files.set(path, { text, at: Date.now() });
  return { path, text, stamp: stamp(text) } satisfies DocText;
}
