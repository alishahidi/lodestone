/** The links between projects in the browser's stand-in. */
import type { Confidence, Detected, FoundLink, LinkDraft, LinkKind, Project, ProjectLink, Task } from "@/bindings";
import { err, secret } from "./library";

type Args = Record<string, unknown>;

/** A link as it is kept: only the ids of its tasks, because their status changes. */
type KeptLink = Omit<ProjectLink, "tasks"> & { task_ids: string[] };

/** What the stand-in keeps about links. */
export interface MockLinks {
  links: KeptLink[];
  /** What was found and waits for the user. */
  found: FoundLink[];
  /** What the next look finds as well. Once, because a decision stays. */
  hidden: FoundLink[];
  seq: number;
}

/** What the links need to know of the rest. */
export interface AroundLinks {
  links: MockLinks;
  projects: Project[];
  tasksOf: (projectId: string) => Task[];
}

const MAX_TITLE = 120;
const MAX_NOTE = 4000;

/** [from, to, how, what it is about, the contract note, tasks] */
const examples: [string, string, LinkKind, string, string, string[]][] = [
  ["infra", "billing-api", "shared_config", "database and queue names", "", []],
  ["shared-lib", "billing-api", "library", "@acme/money", "", []],
  ["shared-lib", "web-app", "library", "@acme/money", "Amounts go in and come out as whole minor units.", []],
  [
    "billing-api", "web-app", "api", "Invoices REST v2",
    "InvoiceLine.amountMinor is a whole number of minor units.\nInvoiceLine.currency is an ISO 4217 code.\nGET /invoices is paged, 50 per page.",
    ["task-32", "task-WEB23"],
  ],
  ["billing-api", "mobile", "events", "invoice.paid, invoice.voided", "", []],
];

/** [from, to, how, what it is about, how sure it is, what speaks for it] */
const suggested: [string, string, LinkKind, string, Confidence, string][] = [
  ["billing-api", "mobile", "api", "Invoices REST", "medium", "mobile calls /invoices and /invoices/{id} in app/src/main/kotlin/InvoiceApi.kt:18."],
  ["infra", "web-app", "shared_config", "config/origins.yaml", "high", "web-app reads config/origins.yaml of infra in vite.config.ts:9."],
];

/** The links of the design. */
export function seedLinks(projects: Project[]): MockLinks {
  const named = (name: string) => projects.find((p) => p.name === name)?.id;
  const links = examples.flatMap(([from, to, kind, title, note, task_ids], i) => {
    const [from_id, to_id] = [named(from), named(to)];
    return from_id && to_id ? [{ id: `ln${i + 1}`, from_id, to_id, kind, title, note, task_ids, created_at: Date.now() }] : [];
  });
  const suggestions = suggested.flatMap(([from, to, kind, title, confidence, why], i): FoundLink[] => {
    const [from_id, to_id] = [named(from), named(to)];
    return from_id && to_id ? [{ id: `fl${i + 1}`, from_id, to_id, kind, title, why, confidence, created_at: Date.now() }] : [];
  });
  return { links, found: suggestions.slice(0, 1), hidden: suggestions.slice(1), seq: links.length };
}

/** Adds a link as it is, as the Inbox does. */
export function pushLink(links: MockLinks, link: Omit<KeptLink, "id" | "created_at">): KeptLink {
  links.seq += 1;
  const kept = { ...link, id: `ln${links.seq}`, created_at: Date.now() };
  links.links.push(kept);
  return kept;
}

function shown({ projects, tasksOf }: AroundLinks, { task_ids, ...link }: KeptLink): ProjectLink {
  const ends = projects.filter((p) => p.id === link.from_id || p.id === link.to_id).sort((a, b) => a.name.localeCompare(b.name));
  const tasks = ends.flatMap((p) => tasksOf(p.id)).filter((t) => task_ids.includes(t.id));
  return { ...link, tasks: tasks.map(({ id, project_id, key, title, status }) => ({ id, project_id, key, title, status })) };
}

/** The same refusals as in the backend. */
function checked(around: AroundLinks, id: string | null, draft: LinkDraft): LinkDraft {
  const [title, note] = [draft.title.trim(), draft.note.trim()];
  if (secret.test(`${title}\n${note}`)) {
    throw err("secret", "This looks like it holds a secret, such as a key. Write ${NAME} instead, and keep the value in your environment.");
  }
  if (draft.from_id === draft.to_id) throw err("invalid", "A project cannot depend on itself. Choose two projects.");
  if (!title) throw err("invalid", "Say what the link is about, such as the name of the API.");
  if (title.length > MAX_TITLE) throw err("invalid", `What a link is about can have at most ${MAX_TITLE} characters.`);
  if (note.length > MAX_NOTE) throw err("invalid", `A contract note can have at most ${MAX_NOTE} characters.`);
  const [from, to] = [draft.from_id, draft.to_id].map((end) => around.projects.find((p) => p.id === end));
  if (!from || !to) throw err("not_found", "That project no longer exists.");
  if (from.workspace_id !== to.workspace_id) throw err("invalid", "A link stays in one workspace. Choose two projects of this one.");
  const isTwin = (l: KeptLink) =>
    l.id !== id && l.from_id === from.id && l.to_id === to.id && l.kind === draft.kind && l.title.toLowerCase() === title.toLowerCase();
  if (around.links.links.some(isTwin)) throw err("invalid", `These projects have a link about "${title}" already.`);
  const own = [from, to].flatMap((p) => around.tasksOf(p.id)).map((t) => t.id);
  if (!draft.task_ids.every((t) => own.includes(t))) {
    throw err("invalid", "Only a task of one of the two projects can touch their link. Choose the tasks again.");
  }
  return { ...draft, title, note };
}

/** A look through the projects that takes a moment. */
async function detect(links: MockLinks, waiting: () => FoundLink[]): Promise<Detected> {
  await new Promise((resolve) => setTimeout(resolve, 600));
  links.found.push(...links.hidden.splice(0));
  return { found: waiting(), notes: [] };
}

/** Answers the `link_*` commands. */
export function handleLinks(around: AroundLinks, cmd: string, a: Args): unknown {
  const { links } = around;
  const here = (projectId: string) => around.projects.find((p) => p.id === projectId);
  // A link goes with its projects.
  links.links = links.links.filter((l) => here(l.from_id) && here(l.to_id));
  links.found = links.found.filter((f) => here(f.from_id) && here(f.to_id));
  const waiting = () =>
    links.found.filter(
      (f) =>
        here(f.from_id)?.workspace_id === a.workspaceId &&
        !links.links.some((l) => l.kind === f.kind && l.from_id === f.from_id && l.to_id === f.to_id && l.title.toLowerCase().includes(f.title.toLowerCase())),
    );
  const decide = () => {
    const found = links.found.find((f) => f.id === a.id);
    if (!found) throw err("not_found", "That suggestion no longer exists.");
    links.found = links.found.filter((f) => f !== found);
    return found;
  };
  const find = () => {
    const link = links.links.find((l) => l.id === a.id);
    if (!link) throw err("not_found", "That link no longer exists.");
    return link;
  };
  switch (cmd) {
    case "link_list":
      return links.links.filter((l) => here(l.from_id)?.workspace_id === a.workspaceId).map((l) => shown(around, l));
    case "link_create":
      return shown(around, pushLink(links, checked(around, null, a.draft as LinkDraft)));
    case "link_update":
      return shown(around, Object.assign(find(), checked(around, String(a.id), a.draft as LinkDraft)));
    case "link_delete": {
      const link = find();
      links.links = links.links.filter((l) => l !== link);
      return null;
    }
    case "link_found":
      return waiting();
    case "link_detect":
      return detect(links, waiting);
    case "link_keep": {
      const { from_id, to_id, kind, title } = decide();
      return shown(around, pushLink(links, { from_id, to_id, kind, title, note: "", task_ids: [] }));
    }
    case "link_dismiss":
      decide();
      return null;
    default:
      throw err("internal", `The browser stand-in does not know ${cmd}.`);
  }
}
