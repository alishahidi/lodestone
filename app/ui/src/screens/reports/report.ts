import type { Effort, Failure, ProjectReport, TaskReport, WorkReport } from "@/bindings";
import { statusWord } from "@/components/Status";
import { ends } from "@/screens/project/task/runWord";
import { formatMoment, formatTokens, plural } from "@/lib/format";

/** Several efforts as one. */
export function sum(efforts: Effort[]): Required<Effort> {
  const add = (of: (e: Effort) => number | null | undefined) => efforts.reduce((n, e) => n + (of(e) ?? 0), 0);
  return { time: add((e) => e.time), tokens: add((e) => e.tokens), cost_usd: add((e) => e.cost_usd) };
}

/** What a project's report comes to. */
export function totals({ tasks, other, failures }: ProjectReport) {
  const done = tasks.filter((t) => t.done_at != null);
  return {
    done,
    open: tasks.filter((t) => t.done_at == null),
    commits: done.filter((t) => t.commit).length,
    sessions: tasks.reduce((n, t) => n + t.attempts, 0),
    failed: failures.length,
    effort: sum([...tasks.map((t) => t.effort), other]),
  };
}

/** Whether anything was used. */
export const isUsed = ({ time, tokens, cost_usd }: Effort) => time > 0 || tokens > 0 || (cost_usd ?? 0) > 0;

/** Whether nothing was done or used. */
export const isEmpty = (report: ProjectReport) => report.tasks.length === 0 && !isUsed(report.other);

/** "under 1 min", "14 min", "1 h 50 min". Nothing for no time. */
export function formatTime(ms: number): string {
  if (ms <= 0) return "";
  const minutes = Math.round(ms / 60_000);
  if (minutes < 1) return "under 1 min";
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** "$0.47". In cents, so that a column lines up. */
export function costOf({ cost_usd }: Effort): string {
  const cost = cost_usd ?? 0;
  return cost > 0 && cost < 0.005 ? "under $0.01" : `$${cost.toFixed(2)}`;
}

/** What went wrong, in one line. */
export const whyFailed = (f: Failure) => (f.reason.trim() ? f.reason.trim().split("\n")[0]! : `The session ${ends[f.exit_status].word}.`);

/** When it went wrong, and what became of the task. */
export const afterwards = (f: Failure, now: number) => `${formatMoment(f.at, now)}. Status of the task now: ${statusWord[f.status]}.`;

/** The titles of the first tasks that were done, and how many more there are. */
export function finished(done: TaskReport[]): string {
  const names = done.slice(0, 3).map((t) => t.title.replaceAll("`", ""));
  return [...names, ...(done.length > 3 ? [`${done.length - 3} more`] : [])].join(", ");
}

/** One line of text that looks in Markdown as it is. What stands between backticks is code, where signs mean nothing. */
const plain = (text: string) =>
  text
    .replace(/\s+/g, " ")
    .trim()
    .split(/(?<!`)(`[^`]+`)(?!`)/)
    .map((part, i) => (i % 2 ? part : part.replace(/[\\*_[\]<>#~&`]/g, "\\$&")))
    .join("");
/** The same for one cell: a bar would end it, also in code. */
const cell = (text: string) => plain(text).replaceAll("|", "\\|");
const row = (cells: string[]) => `| ${cells.join(" | ")} |`;
const table = (head: string[], rows: string[][]) => [row(head), row(head.map(() => "---")), ...rows.map(row)].join("\n");
const inWords = (effort: Effort) => [formatTime(effort.time), formatTokens(effort.tokens), costOf(effort)];

const failuresText = (failures: Failure[], now: number) =>
  failures.length === 0 ? "" : `\n\n## Failures\n\n${failures.map((f) => `- **${plain(f.key)}**: ${plain(whyFailed(f))} ${afterwards(f, now)}`).join("\n")}`;

/** A project's report to paste elsewhere. */
export function projectMarkdown(report: ProjectReport, title: string, now: number): string {
  const all = totals(report);
  const task = (t: TaskReport) => [cell(t.key), cell(t.title), t.commit?.slice(0, 7) ?? "", ...taskEnd(t)];
  const taskEnd = (t: TaskReport) => [String(t.attempts), ...inWords(t.effort)];
  const rows = [
    ...all.done.map(task),
    ...all.open.map((t) => [cell(t.key), `${cell(t.title)} (not done)`, "", ...taskEnd(t)]),
    ...(isUsed(report.other) ? [["", "Planning and other work", "", "", ...inWords(report.other)]] : []),
    ["**Total**", plural(all.done.length, "task") + " done", plural(all.commits, "commit"), String(all.sessions), ...inWords(all.effort)],
  ];
  const head = ["Task", "What was done", "Commit", "Sessions", "Time", "Tokens", "Cost"];
  return `# ${plain(report.name)}, ${title}\n\n${table(head, rows)}${failuresText(report.failures, now)}\n`;
}

/** The report of a whole workspace to paste elsewhere. */
export function workspaceMarkdown(report: WorkReport, name: string, title: string, now: number): string {
  const projects = report.projects.filter((p) => !isEmpty(p));
  const all = workspaceTotals(report);
  const end = (effort: Effort) => [formatTokens(effort.tokens), costOf(effort)];
  const rows = [
    ...projects.map((p) => {
      const own = totals(p);
      return [cell(p.name), cell(finished(own.done)), String(own.done.length), String(own.commits), ...end(own.effort), String(own.failed)];
    }),
    ...(isUsed(report.other) ? [["Other work", "", "", "", ...end(report.other), ""]] : []),
    ["**Total**", "", String(all.done), String(all.commits), ...end(all.effort), String(all.failures.length)],
  ];
  const head = ["Project", "Finished", "Tasks", "Commits", "Tokens", "Cost", "Failed"];
  return `# ${plain(name)}, ${title}\n\n${table(head, rows)}${failuresText(all.failures, now)}\n`;
}

/** What a workspace's report comes to. The failures of all its projects, the oldest first. */
export function workspaceTotals({ projects, other }: WorkReport) {
  const each = projects.map(totals);
  return {
    done: each.reduce((n, t) => n + t.done.length, 0),
    commits: each.reduce((n, t) => n + t.commits, 0),
    active: projects.filter((p) => !isEmpty(p)).length,
    failures: projects.flatMap((p) => p.failures).toSorted((a, b) => a.at - b.at),
    effort: sum([...each.map((t) => t.effort), other]),
  };
}
