#!/usr/bin/env node
// Tries prompts/understand.md with the real Claude Code, the old one against the new one, on invented messages about invented projects.
// It costs tokens of your own Claude plan, so it is started by hand and never on GitHub. Without --yes it only says what it would do.
//
//   node scripts/try-prompts.mjs                     what it would do
//   node scripts/try-prompts.mjs --yes               all jobs, twice, with both prompts
//   node scripts/try-prompts.mjs --yes --old v0.1.0  the old prompt of another version
//   node scripts/try-prompts.mjs --yes --only "config" only messages with this word
//   node scripts/try-prompts.mjs --yes --runs 1 --model haiku
import { execFile, execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({
  options: { yes: { type: "boolean", default: false }, old: { type: "string", default: "origin/main" }, runs: { type: "string", default: "2" }, model: { type: "string", default: "sonnet" }, only: { type: "string", default: "" } },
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

const jobs = all.filter((job) => job.say.includes(options.only));

const isSame = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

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

function ask(prompt, cwd) {
  const args = ["-p", "--output-format", "json", "--model", options.model, "--tools", "", "--no-session-persistence"];
  return new Promise((done, fail) => {
    const child = execFile("claude", args, { cwd, maxBuffer: 1 << 26, timeout: 180_000 }, (error, out) => (error ? fail(error) : done(JSON.parse(out))));
    child.stdin.end(prompt);
  });
}

const prompts = {
  old: execFileSync("git", ["show", `${options.old}:prompts/understand.md`], { cwd: root, encoding: "utf8" }),
  new: readFileSync(join(root, "prompts/understand.md"), "utf8"),
};
const calls = jobs.length * runs * 2;
const signs = jobs.reduce((sum, job) => sum + fill(prompts.old, job).length + fill(prompts.new, job).length, 0) * runs;
console.log(`${calls} calls of Claude Code with ${options.model}: about ${Math.round(signs / 4000)}k tokens in, without what Claude Code adds itself, and ${Math.round(calls * 0.4)}k out.`);
if (!options.yes) {
  console.log("Nothing was sent. Start it with --yes.");
  process.exit(0);
}

const empty = mkdtempSync(join(tmpdir(), "try-prompts-"));
try {
  for (const [name, prompt] of Object.entries(prompts)) {
    const sum = { right: 0, input: 0, output: 0, ms: 0 };
    for (const job of jobs) {
      const answers = await Promise.all(Array.from({ length: runs }, () => ask(fill(prompt, job), empty)));
      for (const answer of answers) {
        const { usage } = answer;
        const faults = wrong(job, read(answer.result ?? ""));
        sum.right += faults.length === 0 ? 1 : 0;
        sum.input += usage.input_tokens + (usage.cache_creation_input_tokens ?? 0) + (usage.cache_read_input_tokens ?? 0);
        sum.output += usage.output_tokens;
        sum.ms += answer.duration_ms;
        if (faults.length > 0) console.log(`${name}: "${job.say.slice(0, 60)}": ${faults.join("; ")}`);
      }
    }
    const count = jobs.length * runs;
    console.log(`${name}: ${sum.right} of ${count} right, ${sum.input} tokens in, ${sum.output} out, ${(sum.ms / count / 1000).toFixed(1)} s each`);
  }
} finally {
  rmSync(empty, { recursive: true });
}
