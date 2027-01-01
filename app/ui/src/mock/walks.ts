/** Requests with steps, in the browser's stand-in. Each step takes a moment, so its page can be seen at work. */
import { events, type AskedStep, type BranchChoice, type BroughtFile, type Check, type LinkedProject, type NewWalk, type StepKind, type TalkPlace, type TaskStatus, type TaskWay, type Understood, type Verdict, type WalkEnds, type WalkStep, type WalkView } from "@/bindings";

const WAIT_MS = 350;
export interface WalkDb { /** When a talk came into the bin, by its first message. */ binned: Map<string, number>; all: WalkView[]; running: Set<string>; once: Set<string> }
export const walkDb = (): WalkDb => ({ binned: new Map(), all: [], running: new Set(), once: new Set() });
const err = (code: string, message: string) => ({ code, message, details: null });

/** What the stand-in of requests has to know of the others. */
export interface WalkAround {
  here: string;
  makeBranch: (projectId: string, name: string, base: string) => void;
  isWaiting: boolean;
  /** Problems that happened already: each happens once, so that trying again helps. */
  once: Set<string>;
  /** The id of a project by its name. */
  idOf: (name: string) => string | undefined;
  /** Makes the task of a step, as `do_request` does. */
  makeTask: (projectId: string, words: string, way: TaskWay, branch: BranchChoice | null) => string;
  taskOf: (id: string) => { status: TaskStatus; why: string | null };
  pauseTask: (id: string) => void;
  skipTask: (id: string) => void;
  resumeTask: (id: string) => void;
  isTrusted: (projectId: string) => boolean;
  saveDocument: (projectId: string, path: string, text: string) => void;
  /** Keeps a merge that does not fit, for the user to decide. */
  keepClash: (projectId: string, ends: Pick<WalkEnds, "from" | "into">) => void;
  /** Whether that merge still has places that nobody decided. When none is left, it is used. */
  isClashLeft: (projectId: string) => boolean;
}

const step = (kind: StepKind, words = ""): WalkStep => ({ kind, state: "waiting", words, note: null, run_id: null, task_id: null, checks: [], files: [], commits: 0, safety: null, fits: [], document: null, unread: [], agreed: null });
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

/** The same rules as `steps_for` in Rust: the branch that the user chose counts more than the one that is checked out. */
function endsOf(asked: Understood, chosen: BranchChoice | null | undefined, around: WalkAround): WalkEnds | null {
  const refuse = (message: string) => err("invalid", message);
  if (asked.place === "new" && !chosen) throw refuse("Choose the name of the new branch first.");
  const at = asked.steps.findIndex((s) => s.step === "get" || s.step === "merge");
  const join = asked.steps[at];
  if (!join) return null;
  const own = (asked.place === "new" ? null : asked.branch) ?? chosen?.name ?? around.here;
  if (join.step === "merge" && !join.branch) throw refuse("Say which branch gets the merge.");
  const [from, into] = join.step === "merge" ? [own, join.branch!] : [join.branch ?? own, own];
  if (from === into && join.step === "merge") throw refuse("A branch cannot be merged into itself.");
  const isChanged = (steps: Understood["steps"]) => steps.some((s) => s.step === "change");
  if (chosen?.is_new && from === chosen.name && !isChanged(asked.steps.slice(0, at))) throw refuse(`The new branch ${chosen.name} has nothing to merge yet. Choose the branch that has the work.`);
  if (chosen?.is_new && ![from, into].includes(chosen.name) && !isChanged(asked.steps)) throw refuse(`You chose the new branch ${chosen.name}, but the request merges into ${into}. Choose ${into} above, or write that the new branch gets the merge.`);
  return { from, into, is_new: Boolean(chosen?.is_new) && into === chosen?.name };
}

/** What each step finds. A request with the word "breaks" has a test that fails. */
function find(view: WalkView, s: WalkStep, isSure: boolean, around: WalkAround): string | null {
  const { merge, request } = view.walk;
  // Words that let the stand-in fail in the ways of the real app.
  const says = (word: RegExp) => word.test(request) && !around.once.has(`${view.walk.id} ${word.source}`) && Boolean(around.once.add(`${view.walk.id} ${word.source}`));
  if (s.kind === "prepare" && says(/\bno network\b/i)) {
    if (merge) merge.can_use_here = true;
    return "origin did not answer, so nobody knows whether it has something newer. Nothing was merged.";
  }
  if (s.kind === "prepare" && merge && /\bconflict\b/i.test(request)) {
    if (says(/\bconflict\b/i)) around.keepClash(view.walk.project_id, merge);
    if (around.isClashLeft(view.walk.project_id)) return "2 files were changed on both sides. Decide which lines stay, then go on.";
  }
  if (s.kind === "safe" && says(/\blimit\b/i)) return "Claude Code is at its limit until 18:00.";
  if (s.kind === "land" && isSure && says(/\bnot committed\b/i)) return `Your folder has changes in ${merge?.into} that are not committed. Commit them, then try again. Nothing changed.`;
  const breaks = /\bbreaks\b/i.test(request);
  if (s.kind === "prepare" && merge && view.walk.branch?.is_new && view.walk.branch.name === merge.into) {
    around.makeBranch(view.walk.project_id, merge.into, view.walk.branch.base);
    view.walk.branch = { ...view.walk.branch, base: merge.into, is_new: false };
  }
  if (s.kind === "prepare") s.note = `${merge?.from} is merged into a copy of ${merge?.into}. Your branch is as it was.`;
  if (s.kind === "changes") Object.assign(s, { files, commits: 3, note: "3 commits, 4 changed files. 1 database migration. 1 settings file." });
  const [first] = view.walk.linked ?? [];
  if (s.kind === "fits" && first && /\bunreadable\b/i.test(request)) {
    const words = `${first.name} could not be read.`;
    Object.assign(s, { note: words, fits: [], unread: [{ project: first.name, words }] });
  } else if (s.kind === "fits") {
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
    if (first && /\buntrusted\b/i.test(request)) {
      const words = `Claude Code did not read ${first.name}: you did not say yet that you trust it.`;
      s.unread = [{ project: first.name, words }];
      s.safety.not_checked.push(words);
    }
  }
  if (s.kind === "test") {
    const check: Check = { kind: "test", status: breaks ? "failed" : "passed", detail: breaks ? "mvn test ended with 1" : "mvn test, 12.4 s", output: breaks ? "RateServiceTest.rounds: expected 1.00 but was 0.99" : null };
    s.checks = [check];
    s.note = breaks ? `1 command failed. On ${merge?.into} it passed before the merge.` : `The project's own commands passed. They ran on ${merge ? "the merge" : "your folder as it is now"}.`;
  }
  if (s.kind === "land") {
    if (!isSure) return breaks ? "Something is wrong. Look at it before you merge." : view.verdict === "look" ? "Look at the points first. Merge when they are fine." : view.walk.waits ? "This is another project of your request, so its merge waits for your click." : null;
    s.note = `${merge?.into} has it now. You can undo the merge on the page Branches.`;
  }

  if (s.kind === "commit") return "Look at your changes and commit them.";
  if (s.kind === "push") return "Push the branch when you want.";
  if (s.kind === "pull_request") return "Open the pull request when you want.";
  return null;
}

function judge(view: WalkView) {
  const all = view.walk.steps;
  if (!view.walk.merge || !all.some((s) => s.kind === "prepare" && s.state === "done")) return;
  const failed = all.flatMap((s) => s.checks).filter((c) => c.status === "failed").map((c) => c.detail);
  const points = [...all.flatMap((s) => s.safety?.risks ?? []), ...all.flatMap((s) => s.unread ?? [])].map((r) => r.words);
  const migrations = all.flatMap((s) => s.files).some((f) => f.sort === "migration") ? ["It changes a database: look at the migration."] : [];
  const missing = all.flatMap((s) => s.fits ?? []).filter((f) => f.state === "missing").map((f) => f.words);
  const skipped = (kind: StepKind, words: string) => (all.some((s) => s.kind === kind && s.state === "skipped") ? [words] : []);
  points.push(...skipped("safe", "Nobody looked for what can go wrong."), ...skipped("fits", "It was not compared with the linked projects."), ...skipped("test", "It was not tested."));
  view.why = [...failed, ...missing, ...points, ...migrations];
  view.verdict = (failed.length > 0 ? "not_ready" : view.why.length > 0 ? "look" : "ready") satisfies Verdict;
}

const isOver = (s: WalkStep) => s.state === "done" || s.state === "skipped" || (s.state === "failed" && s.checks.length > 0);

/** The same as `asks_first` in Rust: why a change does not begin by itself. */
function asksFirst({ steps }: WalkView["walk"], at: number): string | null {
  const now = steps[at]!;
  if (now.kind !== "change" || now.agreed || now.task_id) return null;
  const before = steps.slice(steps.findLastIndex((s, n) => n < at && s.kind === "change" && s.state !== "skipped") + 1, at);
  const [first, last] = [steps.findIndex((s) => s.kind === "prepare"), steps.findIndex((s) => s.kind === "land")];
  const test = before.findLast((s) => s.kind === "test" && !(first >= 0 && steps.indexOf(s) >= first && steps.indexOf(s) <= last));
  const passed = (kind?: Check["kind"]) => test?.checks.some((c) => c.status === "passed" && (!kind || c.kind === kind));
  const known = [
    ...(test && test.state !== "failed" ? [passed("test") ? "The tests passed." : passed() ? "It was built, but not tested." : "It was not tested."] : []),
    ...(before.some((s) => (s.kind === "answer" || (s.kind === "safe" && s.words)) && s.state === "done") ? ["The answer is above."] : []),
  ];
  return known.length > 0 ? `${known.join(" ")} Shall this change still be made?` : null;
}

/** Lets a task do a step, and waits for its end, as `task_with` in Rust. Says why it needs the user. */
async function withTask(db: WalkDb, { walk }: WalkView, now: WalkStep, around: WalkAround, tell: () => Promise<unknown>): Promise<string | null> {
  if (now.kind !== "change" && now.kind !== "answer") return null;
  try {
    if (now.task_id) around.resumeTask(now.task_id);
    else {
      now.task_id = around.makeTask(walk.project_id, now.words && walk.steps.length > 1 ? now.words : walk.request, now.kind === "answer" ? "answer" : walk.way, walk.branch ?? null);
      walk.branch = null;
      await tell();
    }
  } catch (e) {
    return (e as { message: string }).message;
  }
  while (db.running.has(walk.id)) {
    const { status, why } = around.taskOf(now.task_id);
    if (status === "done") {
      now.note = now.kind === "change" ? "The total adds up all lines now, and a test shows it." : "Two commits are only here: the new rate, and its test.";
      return null;
    }
    if (status === "skipped") {
      now.state = "skipped";
      return null;
    }
    if (["needs_human", "failed", "blocked"].includes(status)) return `The task needs you. ${why ?? ""}`;
    if (status === "with_you") return "You work on the task by hand.";
    await new Promise((r) => setTimeout(r, 150));
  }
  return null;
}

async function work(db: WalkDb, view: WalkView, isYes: boolean, around: WalkAround) {
  const wait = around.isWaiting ? 600_000 : WAIT_MS;
  const { walk } = view;
  if (db.running.has(walk.id)) throw err("busy", "This request is being worked on now.");
  db.running.add(walk.id);
  const tell = () => {
    walk.updated_at = Date.now();
    return events.walkChanged.emit({ view: structuredClone(view) });
  };
  walk.state = "running";
  const asked = walk.steps.find((s) => !isOver(s));
  // A yes counts only for the step where the request stands.
  if (isYes && asked?.agreed === false) asked.agreed = true;
  const isSure = isYes && asked?.kind === "land";
  for (let at = walk.steps.findIndex((s) => !isOver(s)); at >= 0; at = walk.steps.findIndex((s) => !isOver(s))) {
    const now = walk.steps[at]!;
    Object.assign(now, { state: "running", note: null });
    await tell();
    await new Promise((r) => setTimeout(r, wait));
    const asks = asksFirst(walk, at);
    if (asks) now.agreed = false;
    else if (now.agreed === false) now.agreed = null;
    const byTask = asks ?? (await withTask(db, view, now, around, tell));
    if (!db.running.has(walk.id)) {
      now.state = "waiting";
      walk.state = "stopped";
      return tell();
    }
    const why = byTask ?? (now.state === "skipped" ? null : find(view, now, isSure, around));
    now.state = why ? "needs_you" : now.state === "skipped" ? "skipped" : now.checks.some((c) => c.status === "failed") ? "failed" : "done";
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

/** The same as `end_plans` in Rust: the plan was approved, or a newer one took its place. */
export function endPlans(db: WalkDb, projectId: string, isReplaced: boolean) {
  for (const { walk } of db.all) {
    const plan = walk.steps.find((s) => s.kind === "plan" && !isOver(s));
    if (!plan || walk.project_id !== projectId) continue;
    Object.assign(plan, isReplaced ? { state: "skipped", note: "Another plan took its place." } : { state: "done", note: "You approved it. Its tasks are on the Board." });
    walk.state = "done";
  }
}

export function handleWalks(db: WalkDb, around: WalkAround, cmd: string, a: Record<string, unknown>): unknown {
  const found = () => {
    const view = db.all.find((v) => v.walk.id === a.id);
    if (!view) throw err("not_found", "request not found");
    return view;
  };
  const talkOf = ({ walk }: WalkView) => walk.thread ?? walk.id;
  const listed = db.all.filter((v) => !db.binned.has(talkOf(v)));
  if (cmd === "walk_binned") return structuredClone(db.all.filter((v) => db.binned.has(talkOf(v))).map((view) => ({ view, binned_at: db.binned.get(talkOf(view)) ?? 0 })).sort((x, y) => y.binned_at - x.binned_at));
  if (cmd === "walk_bin" || cmd === "walk_put_back" || cmd === "walk_delete") {
    const first = talkOf(found());
    const own = db.all.filter((v) => talkOf(v) === first);
    if (cmd !== "walk_put_back" && own.some((v) => db.running.has(v.walk.id))) throw err("busy", "This request is being worked on now.");
    if (cmd === "walk_bin") db.binned.set(first, Date.now());
    else db.binned.delete(first);
    if (cmd === "walk_delete") db.all = db.all.filter((v) => !own.includes(v));
    return null;
  }
  if (cmd === "walk_list") return structuredClone(listed.filter((v) => v.walk.project_id === a.projectId));
  // The stand-in keeps requests of one workspace only.
  if (cmd === "walk_open") return structuredClone(listed.filter((v) => v.walk.state !== "done"));
  if (cmd === "walk_recent") return structuredClone(listed.toSorted((x, y) => y.walk.updated_at - x.walk.updated_at));
  const trust = (id: string) => {
    if (!around.isTrusted(id)) throw err("not_trusted", "Lodestone needs your trust in this project before it runs anything of it.");
  };
  const byId = (id: string) => {
    const one = db.all.find((v) => v.walk.id === id);
    if (!one) throw err("not_found", "request not found");
    return one.walk;
  };
  const threadOf = (first: string) => db.all.filter((v) => v.walk.id === first || v.walk.thread === first).toReversed();
  /** The same as `put` in Rust. */
  const placeOf = (place: TalkPlace | undefined, projectId: string) => {
    const other = place?.thread ?? place?.after;
    if (other && byId(other).project_id !== projectId) throw err("invalid", "This talk belongs to another project.");
    // Who writes in a talk wants to have it.
    if (place?.thread) db.binned.delete(byId(place.thread).thread ?? place.thread);
    if (place?.thread) return { thread: byId(place.thread).thread ?? place.thread, after: null };
    return { thread: null, after: place?.after ? byId(place.after).id : null };
  };
  if (cmd === "walk_thread") {
    const walk = byId(String(a.id));
    let all = threadOf(walk.thread ?? walk.id);
    for (let after = all[0]?.walk.after; after; after = all[0]?.walk.after) {
      const last = db.all.find((v) => v.walk.id === after);
      if (!last) break;
      const before = threadOf(last.walk.thread ?? last.walk.id);
      all = [...before.slice(0, before.indexOf(last) + 1), ...all];
    }
    return structuredClone(all);
  }
  const add = (projectId: string, steps: WalkStep[], request: string, merge: WalkView["walk"]["merge"], linked: LinkedProject[]) => {
    const now = Date.now();
    const view: WalkView = {
      walk: { id: `walk${db.all.length + 1}`, project_id: projectId, request, state: steps.length > 0 ? "running" : "done", steps, merge, way: "normal", branch: null, talk: [], linked, waits: false, thread: null, after: null, created_at: now, updated_at: now },
      verdict: null, why: [],
    };
    db.all.unshift(view);
    return view;
  };
  if (cmd === "walk_talk" || cmd === "walk_plan") {
    if (!String(a.words).trim()) throw err("invalid", "Write something first.");
    trust(String(a.projectId));
    const place = placeOf(a.place as TalkPlace, String(a.projectId));
    const isPlan = cmd === "walk_plan";
    if (isPlan) endPlans(db, String(a.projectId), true);
    const view = add(String(a.projectId), isPlan ? [{ ...step("plan"), state: "needs_you", note: "Nothing starts before you approve it." }] : [], String(a.words), null, []);
    Object.assign(view.walk, place, isPlan && { state: "needs_you" });
    return structuredClone(view);
  }
  if (cmd === "walk_ends") return endsOf(a.understood as Understood, a.branch as BranchChoice | null, around);
  if (cmd === "walk_start") {
    const { project_id: projectId, request, understood, branch, ends: seen, waits, place } = a.walk as NewWalk;
    trust(projectId);
    const ends = endsOf(understood, branch, around);
    if (seen && ends && (seen.from !== ends.from || seen.into !== ends.into || seen.is_new !== ends.is_new)) throw err("invalid", `Another branch is checked out now: ${ends.from} would go into ${ends.into}. Look at it, then start again.`);
    const where = placeOf(place, projectId);
    const linked = (understood.projects ?? []).flatMap(({ name, why, changes }): LinkedProject[] => {
      const id = around.idOf(name);
      return id ? [{ id, name, why, keeps_settings: true, changes }] : [];
    });
    const view = add(projectId, stepsOf(understood), request, ends ? { from: ends.from, into: ends.into, remote: null, ours: "", commit: "" } : null, linked);
    Object.assign(view.walk, { branch, waits, ...where });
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
    case "walk_repeat": {
      const at = Number(a.step);
      const land = steps.findIndex((s) => s.kind === "land");
      const isIn = land >= 0 && at < land;
      if (!["fits", "safe", "test"].includes(steps[at]?.kind ?? "") || (isIn && isOver(steps[land]!)) || view.walk.state === "stopped") throw err("invalid", "This cannot be done again any more.");
      for (const n of isIn ? [at, land] : [at]) steps[n] = step(steps[n]!.kind, steps[n]!.words);
      for (const later of steps.slice(at + 1).filter((s) => s.state === "needs_you")) Object.assign(later, { state: "waiting", note: null, agreed: later.agreed || null });
      void work(db, view, false, around);
      return null;
    }
    case "walk_use_here":
      if (!view.walk.merge?.can_use_here || now?.kind !== "prepare") throw err("invalid", "This merge does not wait for the remote.");
      Object.assign(view.walk.merge, { can_use_here: false, only_here: true });
      void work(db, view, false, around);
      return null;
    case "walk_skip_look":
      if (!now || !["fits", "safe", "test"].includes(now.kind)) throw err("invalid", "There is nothing to look at now.");
      Object.assign(now, { state: "skipped", note: "You went on without it." });
      judge(view);
      void work(db, view, false, around);
      return null;
    case "walk_stop":
      db.running.delete(view.walk.id);
      if (now?.state === "running" && now.task_id) around.pauseTask(now.task_id);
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
      const task = !inMerge && now?.task_id ? around.taskOf(now.task_id).status : null;
      // An open task would bring its work into the folder later.
      if (task && !["done", "skipped", "with_you"].includes(task)) around.skipTask(now!.task_id!);
      if (task === "done") now!.state = "done";
      steps.forEach((s, i) => { if (!isOver(s) && (s === now || (inMerge && i <= last))) s.state = "skipped"; });
      void work(db, view, false, around);
      return null;
    }
    case "walk_ask":
      if (db.running.has(view.walk.id)) throw err("busy", "This request is being worked on now.");
      view.walk.talk.push({ question: String(a.question), answer: "It adds a table with one rate for each day and currency.", at: steps.filter(isOver).length });
      return structuredClone(view);
    default:
      db.all = db.all.filter((v) => v !== view);
      return null;
  }
}
