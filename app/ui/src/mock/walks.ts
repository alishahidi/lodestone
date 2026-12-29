/** Requests with steps, in the browser's stand-in. Each step takes a moment, so its page can be seen at work. */
import { events, type AskedStep, type BranchChoice, type BroughtFile, type Check, type LinkedProject, type StepKind, type Understood, type Verdict, type WalkStep, type WalkView } from "@/bindings";

const WAIT_MS = 350;
export interface WalkDb { all: WalkView[]; running: Set<string> }
export const walkDb = (): WalkDb => ({ all: [], running: new Set() });
const err = (code: string, message: string) => ({ code, message, details: null });

/** What the stand-in of requests has to know of the others. */
export interface WalkAround {
  here: string;
  isWaiting: boolean;
  /** The id of a project by its name. */
  idOf: (name: string) => string | undefined;
  saveDocument: (projectId: string, path: string, text: string) => void;
}

const step = (kind: StepKind, words = ""): WalkStep => ({ kind, state: "waiting", words, note: null, run_id: null, task_id: null, checks: [], files: [], commits: 0, safety: null, fits: [], document: null });
const file = (path: string, sort: BroughtFile["sort"], change: BroughtFile["change"], added: number, removed: number): BroughtFile => ({ path, sort, change, added, removed });
const files: BroughtFile[] = [
  file("src/main/resources/db/migration/V12__currency.sql", "migration", "new", 14, 0),
  file("src/main/resources/application.yml", "config", "changed", 2, 1),
  file("src/main/java/acme/billing/RateService.java", "code", "changed", 41, 12),
  file("src/test/java/acme/billing/RateServiceTest.java", "test", "new", 60, 0),
];

/** The same order as `steps_of` in Rust: what is asked about the merge stays with it, unless files are changed between the two. */
function stepsOf({ steps, projects = [], document }: Understood): WalkStep[] {
  const merge = steps.findIndex((a) => a.step === "get" || a.step === "merge");
  const isAboutMerge = (at: number) => merge >= 0 && !steps.slice(at < merge ? 0 : merge, Math.max(at, merge)).some((a) => a.step === "change");
  const words = (s: AskedStep) => steps.find((a, at) => a.step === s && isAboutMerge(at))?.words ?? "";
  const isAsked = steps.some((a) => a.step === "answer");
  const own: string[] = ["commit", "push", "pull_request"];
  const all = steps.flatMap(({ step: s, words: w }, at) => {
    if (s === "get" || s === "merge") return [step("prepare", w), step("changes"), ...(projects.length > 0 ? [step("fits")] : []), ...(isAsked ? [step("safe", words("answer"))] : []), step("test", words("test")), step("land")];
    return (s === "answer" || s === "test") && isAboutMerge(at) ? [] : [step(s as StepKind, w)];
  });
  if (document) all.splice(all.findLastIndex((s) => !own.includes(s.kind)) + 1, 0, step("document", document.title));
  return all;
}

/** What each step finds. A request with the word "breaks" has a test that fails. */
function find(view: WalkView, s: WalkStep, isSure: boolean, around: WalkAround): string | null {
  const { merge, request } = view.walk;
  const breaks = /\bbreaks\b/i.test(request);
  if (s.kind === "prepare") s.note = `${merge?.from} is merged into a copy of ${merge?.into}. Your branch is as it was.`;
  if (s.kind === "changes") Object.assign(s, { files, commits: 3, note: "3 commits, 4 changed files. 1 database migration. 1 settings file." });
  if (s.kind === "fits") {
    const [first] = view.walk.linked ?? [];
    s.note = first ? `1 setting is missing in ${first.name}.` : "No linked project keeps settings for this one.";
    s.fits = !first ? [] : [
      { project_id: first.id, project: first.name, name: "RATE_API_URL", state: "missing", place: "src/main/resources/application.yml:12", there: null, words: `RATE_API_URL is not set in ${first.name}.` },
      { project_id: first.id, project: first.name, name: "RATE_API_KEY", state: "has", place: "src/main/resources/application.yml:13", there: "staging/billing-api.env:4", words: `${first.name} has RATE_API_KEY.` },
    ];
  }
  if (s.kind === "document") {
    s.run_id = "planning-run";
    s.document = "docs/releases/what-comes-with-this.md";
    s.note = `It is in ${s.document}.`;
    around.saveDocument(view.walk.project_id, s.document, `# ${s.words}\n\nInvoices can be paid in other currencies.\n\n## Before you release\n\n- Look at the migration V12.\n- Set RATE_API_URL.\n`);
  }
  if (s.kind === "safe") {
    s.run_id = "planning-run";
    s.note = "Claude Code found 1 point to look at.";
    s.safety = {
      text: "It lets invoices be paid in other currencies. The rate comes from a new table.",
      risks: [{ is_serious: false, words: "Old invoices have no rate until the job ran once.", file: files[0]!.path }],
      not_checked: ["The real bank was not asked."],
    };
  }
  if (s.kind === "test") {
    const check: Check = { kind: "test", status: breaks ? "failed" : "passed", detail: breaks ? "mvn test ended with 1" : "mvn test, 12.4 s", output: breaks ? "RateServiceTest.rounds: expected 1.00 but was 0.99" : null };
    s.checks = [check];
    s.note = breaks ? `1 command failed. On ${merge?.into} it passed before the merge.` : "The project's own commands passed.";
  }
  if (s.kind === "land") {
    if (!isSure) return breaks ? "Something is wrong. Look at it before you merge." : view.verdict === "look" ? "Look at the points first. Merge when they are fine." : null;
    s.note = `${merge?.into} has it now. You can undo the merge on the Code tab.`;
  }
  if (s.kind === "answer") s.note = "Two commits are only here: the new rate, and its test.";
  if (s.kind === "commit") return "Look at your changes and commit them.";
  if (s.kind === "push") return "Push the branch when you want.";
  if (s.kind === "pull_request") return "Open the pull request when you want.";
  return null;
}

function judge(view: WalkView) {
  const all = view.walk.steps;
  if (!view.walk.merge || !all.some((s) => s.kind === "prepare" && s.state === "done")) return;
  const failed = all.flatMap((s) => s.checks).filter((c) => c.status === "failed").map((c) => c.detail);
  const points = all.flatMap((s) => s.safety?.risks ?? []).map((r) => r.words);
  const migrations = all.flatMap((s) => s.files).some((f) => f.sort === "migration") ? ["It changes a database: look at the migration."] : [];
  const missing = all.flatMap((s) => s.fits ?? []).filter((f) => f.state === "missing").map((f) => f.words);
  view.why = [...failed, ...missing, ...points, ...migrations];
  view.verdict = (failed.length > 0 ? "not_ready" : view.why.length > 0 ? "look" : "ready") satisfies Verdict;
}

const isOver = (s: WalkStep) => s.state === "done" || s.state === "skipped" || (s.state === "failed" && s.checks.length > 0);

async function work(db: WalkDb, view: WalkView, isSure: boolean, around: WalkAround) {
  const wait = around.isWaiting ? 600_000 : WAIT_MS;
  const { walk } = view;
  if (db.running.has(walk.id)) throw err("busy", "This request is being worked on now.");
  db.running.add(walk.id);
  const tell = () => {
    walk.updated_at = Date.now();
    return events.walkChanged.emit({ view: structuredClone(view) });
  };
  walk.state = "running";
  for (let at = walk.steps.findIndex((s) => !isOver(s)); at >= 0; at = walk.steps.findIndex((s) => !isOver(s))) {
    const now = walk.steps[at]!;
    Object.assign(now, { state: "running", note: null });
    await tell();
    await new Promise((r) => setTimeout(r, wait));
    if (!db.running.has(walk.id)) {
      now.state = "waiting";
      walk.state = "stopped";
      return tell();
    }
    const why = find(view, now, isSure, around);
    now.state = why ? "needs_you" : now.checks.some((c) => c.status === "failed") ? "failed" : "done";
    judge(view);
    if (why) {
      now.note = why;
      walk.state = "needs_you";
      db.running.delete(walk.id);
      return tell();
    }
  }
  walk.state = "done";
  db.running.delete(walk.id);
  return tell();
}

export function handleWalks(db: WalkDb, around: WalkAround, cmd: string, a: Record<string, unknown>): unknown {
  const found = () => {
    const view = db.all.find((v) => v.walk.id === a.id);
    if (!view) throw err("not_found", "request not found");
    return view;
  };
  if (cmd === "walk_list") return structuredClone(db.all.filter((v) => v.walk.project_id === a.projectId));
  // The stand-in keeps requests of one workspace only.
  if (cmd === "walk_open") return structuredClone(db.all.filter((v) => v.walk.state !== "done"));
  if (cmd === "walk_recent") return structuredClone(db.all.toSorted((x, y) => y.walk.updated_at - x.walk.updated_at));
  const add = (steps: WalkStep[], request: string, merge: WalkView["walk"]["merge"], linked: LinkedProject[]) => {
    const now = Date.now();
    const view: WalkView = {
      walk: { id: `walk${db.all.length + 1}`, project_id: String(a.projectId), request, state: steps.length > 0 ? "running" : "done", steps, merge, way: "normal", branch: null, talk: [], linked, created_at: now, updated_at: now },
      verdict: null, why: [],
    };
    db.all.unshift(view);
    return view;
  };
  if (cmd === "walk_talk") return structuredClone(add([], String(a.words), null, []));
  if (cmd === "walk_get") return structuredClone(found());
  if (cmd === "walk_start") {
    const understood = a.understood as Understood;
    const chosen = a.branch as BranchChoice | null;
    const join = understood.steps.find((s) => s.step === "get" || s.step === "merge");
    const own = understood.branch ?? (chosen && !chosen.is_new ? chosen.name : around.here);
    const ends = join?.step === "merge" ? { from: own, into: join.branch ?? "main" } : { from: join?.branch ?? own, into: own };
    const linked = (understood.projects ?? []).flatMap(({ name, why }): LinkedProject[] => {
      const id = around.idOf(name);
      return id ? [{ id, name, why, keeps_settings: true }] : [];
    });
    const view = add(stepsOf(understood), String(a.request), join ? { ...ends, remote: null, ours: "", commit: "" } : null, linked);
    void work(db, view, false, around);
    return structuredClone(view);
  }
  const view = found();
  const { steps } = view.walk;
  const now = steps.find((s) => !isOver(s));
  switch (cmd) {
    case "walk_go_on":
      void work(db, view, Boolean(a.isSure), around);
      return null;
    case "walk_stop":
      db.running.delete(view.walk.id);
      if (now) now.state = "waiting";
      view.walk.state = "stopped";
      return null;
    case "walk_did_it":
      if (now) now.state = "done";
      void work(db, view, false, around);
      return null;
    case "walk_leave_out": {
      const last = steps.findIndex((s) => s.kind === "land");
      const inMerge = now !== undefined && steps.indexOf(now) <= last;
      steps.forEach((s, i) => { if (!isOver(s) && (s === now || (inMerge && i <= last))) s.state = "skipped"; });
      void work(db, view, false, around);
      return null;
    }
    case "walk_ask":
      view.walk.talk.push({ question: String(a.question), answer: "It adds a table with one rate for each day and currency." });
      return structuredClone(view);
    default:
      db.all = db.all.filter((v) => v !== view);
      return null;
  }
}
