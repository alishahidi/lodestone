import { useState } from "react";
import { Link } from "react-router";
import type { BudgetRules, LimitRow, Project, ProjectBudget, TaskUse } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { UsageChart } from "@/components/UsageChart";
import { formatPercent, formatUsed } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useProjectBudget } from "@/queries/hooks";
import { useEverywhere } from "../budget/everywhere";
import { LimitDialog } from "../budget/LimitDialog";
import { LimitList, type NamedLimit } from "../budget/Limits";

/** What a limit is called where only one project is shown. */
export function named(row: LimitRow, project: string, everywhere: string): NamedLimit {
  switch (row.scope) {
    case "daily":
      return { row, label: `Daily${everywhere}`, about: "Everything on this computer in one day, in every workspace." };
    case "workspace":
      return { row, label: "Workspace", about: "All projects of the workspace in one calendar month." };
    case "project":
      return { row, label: "This project", about: `Everything ${project} uses in one calendar month.` };
    case "task":
      return { row, label: "Per task", about: `The same limit for each task of ${project}, however long it takes.` };
  }
}

/** The limit of the whole project that is used the most. The one for a task stops only that task. */
export function strictest(limits: LimitRow[]): LimitRow | undefined {
  const shared = limits.filter((l) => l.scope !== "task" && l.limit);
  return shared.toSorted((a, b) => (b.limit?.percent ?? 0) - (a.limit?.percent ?? 0))[0];
}

const whose: Record<LimitRow["scope"], string> = {
  daily: "of today's budget",
  workspace: "of the monthly workspace budget",
  project: "of the monthly project budget",
  task: "of the budget for one task",
};

/** What the level of a limit means for the next runs. */
function effect(level: string, rules: BudgetRules): string {
  if (level === "stop") return "Runs are stopped, and nothing starts.";
  if (level === "pause") return "Nothing new starts. Runs that go on may finish.";
  const pause = `pause at ${rules.pause_pct}%`;
  return rules.step_down ? `New runs use the next cheaper model, if there is one. They ${pause}.` : `New runs ${pause}.`;
}

/** Says that a limit is near, and offers to raise it. */
function NearLimit({ use, rules, onRaise }: { use: LimitRow["limit"]; rules: BudgetRules; onRaise: () => void }) {
  if (!use || use.level === "open") return null;
  return (
    <div className="band" role="status">
      <StatusLabel status={use.level === "warn" ? "blocked" : "failed"}>{`${formatPercent(use.percent)} ${whose[use.scope]}`}</StatusLabel>
      <span className="min-w-0 flex-1">{effect(use.level, rules)}</span>
      <Button onClick={onRaise}>Raise the limit</Button>
    </div>
  );
}

function Expensive({ tasks, projectId }: { tasks: TaskUse[]; projectId: string }) {
  return (
    <Section title="Most expensive tasks">
      {tasks.length === 0 && <SectionEmpty>Tasks that used tokens will be listed here.</SectionEmpty>}
      <ul>
        {tasks.map((task) => (
          <li key={task.id}>
            <Link className="li rowbtn" to={taskPath({ id: task.id, project_id: projectId })}>
              <b dir="auto" className="w-16 shrink-0 truncate">{task.key}</b>
              <span className="min-w-0 flex-1">
                <span dir="auto" className="block truncate">
                  <MarkdownLine text={task.title} />
                </span>
                {task.over_estimate && <span className="block text-xs text-blocked">far over its estimate</span>}
              </span>
              <span className="shrink-0">{formatUsed(task.tokens)}</span>
            </Link>
          </li>
        ))}
      </ul>
    </Section>
  );
}

function Content({ project, budget }: { project: Project; budget: ProjectBudget }) {
  const { limits, rules } = budget;
  const everywhere = useEverywhere();
  const [raising, setRaising] = useState<NamedLimit | null>(null);
  const first = strictest(limits);
  const rows = limits.map((row) => ({
    ...named(row, project.name, everywhere),
    note: row === first ? "Strictest, applies" : undefined,
  }));
  const near = rows.find((l) => l.row === first);
  return (
    <div className="flex min-w-0 flex-col gap-6">
      {near && <NearLimit use={near.row.limit} rules={rules} onRaise={() => setRaising(near)} />}
      {raising && <LimitDialog limit={raising} onClose={() => setRaising(null)} />}
      <UsageChart title={`${project.name} tokens per day`} chart={budget.by_model} />
      <div className="cols grid-cols-[minmax(0,2fr)_minmax(0,1fr)] max-[1000px]:grid-cols-1">
        <Section title="Limits that apply">
          <LimitList limits={rows} rules={rules} />
        </Section>
        <Expensive tasks={budget.expensive} projectId={project.id} />
      </div>
    </div>
  );
}

/** What the project used, the limits that apply to it, and its most expensive tasks. */
export function Budget({ project }: { project: Project }) {
  const budget = useProjectBudget(project.id);
  if (budget.data) return <Content project={project} budget={budget.data} />;
  if (budget.isError) {
    return <ErrorState title="Could not load the budget" error={budget.error} onRetry={() => budget.refetch()} />;
  }
  return <LoadingState as="chart" label="Loading the budget" rows={8} />;
}
