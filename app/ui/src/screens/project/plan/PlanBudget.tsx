import { useState } from "react";
import type { BudgetRules, LimitRow, PlanWarning, Project, Roadmap } from "@/bindings";
import { StatusLabel } from "@/components/Status";
import { formatTokens, plural } from "@/lib/format";
import { useBudgetCheck } from "@/queries/hooks";
import { LimitDialog } from "../../budget/LimitDialog";
import { named } from "../Budget";

const titles: Record<LimitRow["scope"], string> = {
  daily: "More than today's budget",
  workspace: "Over the workspace budget",
  project: "Over the project budget",
  task: "Over the budget for one task",
};

/** What would happen with this plan. */
function sentence({ scope, percent, tasks }: PlanWarning, limit: string, name: string, pause: number | undefined): string {
  const pauses = `Runs pause at ${pause}%`;
  switch (scope) {
    case "daily":
      return `This plan would take today to ${percent}% of ${limit}. ${pauses}, and you can go on the next day.`;
    case "workspace":
      return `This plan would take the workspace to ${percent}% of its ${limit} this month. ${pauses}.`;
    case "project":
      return `This plan would take ${name} to ${percent}% of its ${limit} this month. ${pauses}.`;
    case "task":
      return `${plural(tasks, "task")} would come too close to the limit of ${limit} for one task, and then need you.`;
  }
}

interface WarningProps {
  warning: PlanWarning;
  row: LimitRow;
  rules: BudgetRules;
  project: Project;
}

function Warning({ warning, row, rules, project }: WarningProps) {
  const [raising, setRaising] = useState(false);
  const limit = formatTokens(row.limit?.limit ?? 0);
  return (
    <li className="band flex-col items-start! gap-2!">
      <StatusLabel status="blocked">{titles[warning.scope]}</StatusLabel>
      <span className="text-xs">{sentence(warning, limit, project.name, rules.pause_pct)}</span>
      <button type="button" className="lk text-xs" onClick={() => setRaising(true)}>
        Raise the limit
      </button>
      {raising && <LimitDialog limit={named(row, project.name)} onClose={() => setRaising(false)} />}
    </li>
  );
}

const left: Partial<Record<LimitRow["scope"], string>> = {
  daily: "Left today",
  workspace: "Left this month",
  project: "Left in this project",
};

/** What is left of the limits, and which of them the plan would come too close to. The user can approve it anyway. */
export function PlanBudget({ project, roadmap }: { project: Project; roadmap: Roadmap }) {
  const estimates = roadmap.milestones.flatMap((m) => m.tasks.map((t) => t.token_estimate));
  const check = useBudgetCheck(project.id, estimates);
  if (!check.data) return check.isError && <p role="alert">The budget could not be checked.</p>;
  const { limits, warnings, rules } = check.data;
  return (
    <>
      <dl>
        {limits.map(
          ({ scope, limit }) =>
            limit &&
            left[scope] && (
              <div key={scope} className="li">
                <dt className="flex-1">{left[scope]}</dt>
                <dd>{formatTokens(Math.max(0, limit.limit - limit.used))}</dd>
              </div>
            ),
        )}
      </dl>
      {warnings.length > 0 && (
        <ul className="flex flex-col gap-2 pt-2" aria-label="Budget warnings">
          {warnings.map((warning) => {
            const row = limits.find((l) => l.scope === warning.scope);
            return row && <Warning key={warning.scope} warning={warning} row={row} rules={rules} project={project} />;
          })}
        </ul>
      )}
    </>
  );
}
