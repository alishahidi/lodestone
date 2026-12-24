import { useState } from "react";
import type { BudgetRules, LimitRow, PlanCheck, PlanWarning, Project, Roadmap } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { StatusLabel } from "@/components/Status";
import { formatTokens, formatUsed, plural } from "@/lib/format";
import { useBudgetCheck } from "@/queries/hooks";
import { useEverywhere } from "../../budget/everywhere";
import { LimitDialog } from "../../budget/LimitDialog";
import type { NamedLimit } from "../../budget/Limits";
import { named } from "../Budget";

const whose: Record<LimitRow["scope"], string> = {
  daily: "today's budget",
  workspace: "the workspace budget",
  project: "the project budget",
  task: "the budget for one task",
};

/** What would happen with this plan. */
function sentence(warning: PlanWarning, limit: string, name: string, pause: number | undefined, planned: number): string {
  const { scope, percent, tasks } = warning;
  const plan = planned > 0 ? "What is planned already and this plan" : "This plan";
  const pauses = `Runs pause at ${pause}%`;
  switch (scope) {
    case "daily":
      return `${plan} would take today to ${percent}% of ${limit}. ${pauses}, and you can go on the next day.`;
    case "workspace":
      return `${plan} would take the workspace to ${percent}% of its ${limit} this month. ${pauses}.`;
    case "project":
      return `${plan} would take ${name} to ${percent}% of its ${limit} this month. ${pauses}.`;
    case "task":
      return `${plural(tasks, "task")} would come too close to the limit of ${limit} for one task, and may need you.`;
  }
}

interface WarningProps {
  warning: PlanWarning;
  row: LimitRow;
  rules: BudgetRules;
  planned: number;
  /** The project. */
  name: string;
  /** Says whose limit it is, where several projects stand below each other. */
  isOneOfMany: boolean;
  onRaise: () => void;
}

function Warning({ warning, row, rules, planned, name, isOneOfMany, onRaise }: WarningProps) {
  const limit = formatTokens(row.limit?.limit ?? 0);
  return (
    <li className="band flex-col items-start! gap-2!">
      <StatusLabel status="blocked">{`${warning.percent >= 100 ? "Over" : "Close to"} ${whose[warning.scope]}${isOneOfMany ? ` in ${name}` : ""}`}</StatusLabel>
      <span className="text-xs">{sentence(warning, limit, name, rules.pause_pct, planned)}</span>
      <button type="button" className="lk text-xs" onClick={onRaise}>
        Raise the limit
      </button>
    </li>
  );
}

const left: Partial<Record<LimitRow["scope"], string>> = {
  daily: "Left today",
  workspace: "Left this month",
  project: "Left in this project",
};

/** What is left of the limits until runs pause. */
export function LimitsLeft({ check: { limits, rules, planned } }: { check: PlanCheck }) {
  const shared = limits.filter((l) => l.limit && left[l.scope]);
  const until = (row: LimitRow) => Math.max(0, Math.floor(((row.limit?.limit ?? 0) * (rules.pause_pct ?? 100)) / 100) - row.used);
  return (
    <>
      <dl>
        {planned > 0 && (
          <div className="li">
            <dt className="flex-1">Planned already</dt>
            <dd>about {formatTokens(planned)}</dd>
          </div>
        )}
        {shared.map((row) => (
          <div key={row.scope} className="li">
            <dt className="flex-1">{left[row.scope]}</dt>
            <dd>{formatUsed(until(row))}</dd>
          </div>
        ))}
      </dl>
      {shared.length > 0 && <p className="pt-2 text-xs text-fg3">Left until runs pause, at {rules.pause_pct}% of a limit.</p>}
    </>
  );
}

/** The limits that a plan would come too close to. `name` is the project. */
export function LimitWarnings({ check, name, isOneOfMany = false }: { check: PlanCheck; name: string; isOneOfMany?: boolean }) {
  const { limits, warnings, rules, planned } = check;
  const everywhere = useEverywhere();
  const [raising, setRaising] = useState<NamedLimit | null>(null);
  return (
    <>
      {warnings.length > 0 && (
        <ul className="flex flex-col gap-2 pt-2" aria-label={isOneOfMany ? `Budget warnings of ${name}` : "Budget warnings"}>
          {warnings.map((warning) => {
            const row = limits.find((l) => l.scope === warning.scope);
            if (!row) return null;
            const raise = () => setRaising(named(row, name, everywhere));
            return <Warning key={warning.scope} {...{ warning, row, rules, planned, name, isOneOfMany }} onRaise={raise} />;
          })}
        </ul>
      )}
      {raising && <LimitDialog limit={raising} onClose={() => setRaising(null)} />}
    </>
  );
}

/** What is left until runs pause, and which limits the plan would come too close to. The user can approve it anyway. */
export function PlanBudget({ project, roadmap }: { project: Project; roadmap: Roadmap }) {
  const estimates = roadmap.milestones.flatMap((m) => m.tasks.map((t) => t.token_estimate));
  const check = useBudgetCheck(project.id, estimates);
  if (!check.data) {
    if (!check.isError) return <LoadingState label="Checking the budget" as="table" rows={4} />;
    return <ErrorState title="The budget could not be checked" error={check.error} onRetry={() => check.refetch()} />;
  }
  return (
    <>
      <LimitsLeft check={check.data} />
      <LimitWarnings check={check.data} name={project.name} />
    </>
  );
}
