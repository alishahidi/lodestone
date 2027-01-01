#!/usr/bin/env node
// Tries prompts/understand.md with the real Claude Code, the old one against the new one, on invented messages about invented projects.
// It costs tokens of your own Claude plan, so it is started by hand and never on GitHub. Without --yes it only says what it would do.
//
//   node scripts/try-prompts.mjs                     what it would do
//   node scripts/try-prompts.mjs --yes               all jobs, twice, with both prompts
//   node scripts/try-prompts.mjs --yes --old v0.1.0  the old prompt of another version
//   node scripts/try-prompts.mjs --yes --only "config" only messages with this word
//   node scripts/try-prompts.mjs --yes --runs 1 --model sonnet
//   node scripts/try-prompts.mjs --yes --set talks    the messages with an "if" and those of a talk, out of messages.json
//   node scripts/try-prompts.mjs --yes --prompt old   only one of the two prompts: old, new or both
//   node scripts/try-prompts.mjs --yes --out FILE     keeps every answer, so that "before" is still there later
//
// It stops when the calls cost more than --dollars (1 without a word), and says so.
import { execFile, execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({
  options: { yes: { type: "boolean", default: false }, old: { type: "string", default: "origin/main" }, runs: { type: "string", default: "2" }, model: { type: "string", default: "haiku" }, only: { type: "string", default: "" }, set: { type: "string", default: "jobs" }, prompt: { type: "string", default: "both" }, out: { type: "string", default: "" }, dollars: { type: "string", default: "1" } },
});
const runs = Math.min(Number(options.runs) || 1, 2);
const root = join(import.meta.dirname, "..");

const state = (others = "") => `Branch: fix/rounding, checked out. Branches: main, staging, fix/rounding. No file is changed.${others}`;
const linked = state("\n\nOther projects:\n- billing-config: linked, sure. It has the settings of billing-api.\n- web-app: linked, sure. It calls billing-api.");

/** What a right answer has. `steps` are compared in their order. */
const all = [
  { say: "merge staging into this branch, tell me what changed and if it is safe, test it, and create a document", state: linked, steps: ["get", "answer", "test"], document: true, projects: ["billing-config"] },
  { say: "استیجینگ رو توی این برنچ مرج کن، تست کن و یه مستند هم بنویس", state: linked, steps: ["get", "test"], document: true },
  { say: "totals in the invoice are wrong by one cent sometimes, find out why and fix it", state: state(), steps: ["change"] },
  { say: "why do two invoices show different totals? change nothing", state: state(), steps: ["answer"] },
  { say: "add a dark mode to the settings page and push it", state: state(), steps: ["change", "push"] },
  {
    say: "merge staging into this branch and its branch in billing-config, say if it is safe, test it and create a document",
    state: `${linked.replace("fix/rounding, checked out", "staging, checked out")}\n\nWhat the message belongs to:\nThe user chose the branch fix/rounding for this request. "This branch", "my branch" and "here" mean fix/rounding, and not the branch that is checked out.`,
    steps: ["get", "answer", "test"], document: true, projects: ["billing-config"], changes: ["billing-config"],
  },
  { say: "make it better", state: state(), asks: true },
  { say: "write a document that explains how a payment goes through the system", state: state(), steps: [], document: true },
  { say: "read the timeout of the rate service from an env variable, and set it in billing-config too", state: linked, steps: ["change"], projects: ["billing-config"] },
  { say: "rename getUser to findUser everywhere, tests must pass", state: state(), steps: ["change"], also: ["test"] },
  { say: "ye bug to login hast, vaghti esm khalie crash mikone, dorostesh kon", state: state(), steps: ["change"] },
];

/** How a talk is told with the next message. The same form as `aboutTalk` in app/ui/src/lib/talk.ts. */
const names = { answer: "Answer", change: "Change", document: "Document", test: "Test", land: "Merge" };
const told = (talk) => talk.map((t) => (t.who === "user" ? `The user: ${t.text}` : t.who === "step" ? `${names[t.kind] ?? t.kind}: ${t.note}` : `Claude Code: ${t.text ?? t.note}`)).join("\n");

/** The rough messages that only a model can read: those with a condition, and those of a talk that no rule decides. */
function talks() {
  const { projects, messages } = JSON.parse(readFileSync(join(root, "app/ui/src/test/messages.json"), "utf8"));
  const chosen = messages.filter((m) => m.wanted.condition || (m.talk.length > 0 && m.decided_by === "claude"));
  return chosen.map(({ id, project, words, talk, wanted }) => {
    const { here, branches, linked } = projects[project];
    const others = linked.length > 0 ? `\n\nOther projects:\n${linked.map((name) => `- ${name}: linked, sure.`).join("\n")}` : "";
    const before = talk.length > 0 ? `\n\nWhat the message belongs to:\nThe talk until now:\n${told(talk)}` : "";
    const { condition } = wanted;
    // A merge has its own brakes, and a change that did not pass its checks is never taken in.
    const held = condition && wanted.steps.length > 1 ? wanted.steps.at(-1) : null;
    const is = held && (condition.yes === held ? ["yes", "passed"] : condition.no === held ? ["no", "failed"] : null);
    return {
      id, say: words, asks: wanted.ask !== null, document: wanted.document !== null, also: ["test", "answer"].filter((s) => !wanted.steps.includes(s)),
      steps: wanted.steps.filter((s) => s !== "document"), when: is ? { step: held, is } : null, subject: wanted.subject,
      state: `Branch: ${here}, checked out. Branches: ${branches.join(", ")}. No file is changed.${others}${before}`,
    };
  });
}

const jobs = (options.set === "talks" ? talks() : all).filter((job) => job.say.includes(options.only));

const isSame = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

/** The prompt of before has no place for a condition, so this is counted apart. */
const LOST = "the condition is lost";

/** What is wrong with an answer. */
function wrong(job, answer) {
  if (!answer) return ["no answer that can be read"];
  const steps = (answer.steps ?? []).map((s) => s.step).filter((s) => !job.also?.includes(s));
  const names = (answer.projects ?? []).map((p) => p.name);
  return [
    job.asks && !answer.question && "asks nothing",
    !job.asks && answer.question && "asks without need",
    !job.asks && !isSame(steps, job.steps) && `steps are ${steps.join(", ") || "none"}`,
    !job.asks && Boolean(answer.document) !== Boolean(job.document) && (job.document ? "no document" : "a document that nobody asked for"),
    job.when && !answer.steps?.some((s) => s.step === job.when.step && job.when.is.includes(s.when?.is)) && LOST,
    ...(job.changes ?? []).map((p) => !answer.projects?.some((x) => x.name === p && x.changes) && `${p} is not changed`),
    ...(job.projects ?? []).map((p) => !names.includes(p) && `${p} is missing`),
  ].filter(Boolean);
}

const fill = (template, job) => template.replaceAll("{{request}}", job.say).replaceAll("{{correction}}", "").replaceAll("{{state}}", job.state);

/** The last object in a text, because an answer can have words around it. */
function read(text) {
  try {
    return JSON.parse(text.slice(text.indexOf("{"), text.lastIndexOf("}") + 1));
  } catch {
    return null;
  }
}

/** As the app asks: with the form of the answer, without tools, and in a few turns. */
function ask(prompt, schema, cwd) {
  const args = ["-p", "--output-format", "json", "--model", options.model, "--tools", "", "--max-turns", "5", "--json-schema", schema, "--no-session-persistence"];
  return new Promise((done, fail) => {
    const child = execFile("claude", args, { cwd, maxBuffer: 1 << 26, timeout: 180_000 }, (error, out) => (error ? fail(error) : done(JSON.parse(out))));
    child.stdin.end(prompt);
  });
}

const SCHEMAS = "crates/lodestone-planner/tests/schemas.json";
const before = (file) => execFileSync("git", ["show", `${options.old}:${file}`], { cwd: root, encoding: "utf8" });
const now = (file) => readFileSync(join(root, file), "utf8");
const prompts = Object.fromEntries(Object.entries({ old: before, new: now }).map(([name, get]) => [name, { text: get("prompts/understand.md"), schema: JSON.stringify(JSON.parse(get(SCHEMAS)).understood) }]));
const chosen = Object.entries(prompts).filter(([name]) => options.prompt === "both" || options.prompt === name);
const calls = jobs.length * runs * chosen.length;
const signs = chosen.reduce((sum, [, prompt]) => sum + jobs.reduce((n, job) => n + fill(prompt.text, job).length + prompt.schema.length, 0), 0) * runs;
console.log(`${calls} calls of Claude Code with ${options.model}: about ${Math.round(signs / 4000)}k tokens in, without what Claude Code adds itself, and ${Math.round(calls * 0.4)}k out.`);
if (!options.yes) {
  console.log("Nothing was sent. Start it with --yes.");
  process.exit(0);
}

const most = Number(options.dollars) || 1;
const AT_ONCE = 5;
let dollars = 0;
const kept = [];
const empty = mkdtempSync(join(tmpdir(), "try-prompts-"));
try {
  for (const [name, prompt] of chosen) {
    const sum = { calls: 0, right: 0, butCondition: 0, input: 0, output: 0, ms: 0 };
    const waiting = jobs.flatMap((job) => Array.from({ length: runs }, () => job));
    const work = async () => {
      for (let job = waiting.shift(); job && dollars < most; job = waiting.shift()) {
        const answer = await ask(fill(prompt.text, job), prompt.schema, empty);
        const { usage } = answer;
        const got = answer.structured_output ?? read(answer.result ?? "");
        const faults = wrong(job, got);
        dollars += answer.total_cost_usd ?? 0;
        sum.calls += 1;
        sum.right += faults.length === 0 ? 1 : 0;
        sum.butCondition += faults.length === 1 && faults[0] === LOST ? 1 : 0;
        sum.input += usage.input_tokens + (usage.cache_creation_input_tokens ?? 0) + (usage.cache_read_input_tokens ?? 0);
        sum.output += usage.output_tokens;
        sum.ms += answer.duration_ms;
        kept.push({ prompt: name, id: job.id, say: job.say, subject: job.subject, faults, answer: got ?? answer.result, dollars: answer.total_cost_usd });
        if (faults.length > 0) console.log(`${name}: "${job.say.slice(0, 60)}": ${faults.join("; ")}`);
      }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, work));
    const count = Math.max(sum.calls, 1);
    console.log(`${name}: ${sum.right} of ${sum.calls} right, ${sum.butCondition} more right but for the condition, ${sum.input} tokens in, ${sum.output} out, ${(sum.ms / count / 1000).toFixed(1)} s each`);
    if (dollars >= most) {
      console.log(`Stopped: the calls cost more than $${most}.`);
      break;
    }
  }
} finally {
  console.log(`It cost $${dollars.toFixed(3)}.`);
  if (options.out) writeFileSync(options.out, JSON.stringify(kept, null, 1));
  rmSync(empty, { recursive: true });
}
