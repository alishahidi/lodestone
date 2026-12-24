import { useState } from "react";
import { useParams } from "react-router";
import type { LimitRow, WorkspaceBudget } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { PageHeader } from "@/components/PageHeader";
import { Section } from "@/components/Section";
import { Segmented, type Segment } from "@/components/Segmented";
import { UsageChart } from "@/components/UsageChart";
import { formatTokens, formatUsd, formatUsed } from "@/lib/format";
import { useWorkspaceBudget } from "@/queries/hooks";
import { useEverywhere } from "./everywhere";
import { LimitList, type NamedLimit } from "./Limits";
import { Thresholds } from "./Thresholds";

type By = "model" | "project";

const splits: Segment<By>[] = [
  { value: "model", label: "By model" },
  { value: "project", label: "By project" },
];

/** What a limit is called on this screen. */
function named(row: LimitRow, everywhere: string): NamedLimit {
  const name = row.name ?? "";
  switch (row.scope) {
    case "daily":
      return { row, label: `Today${everywhere}`, about: "Everything on this computer in one day, in every workspace." };
    case "workspace":
      return { row, label: "Workspace, monthly", about: "All projects of this workspace in one calendar month." };
    case "project":
      return { row, label: `${name}, monthly`, about: `Everything ${name} uses in one calendar month.` };
    case "task":
      return { row, label: `Largest task, ${name}`, about: "The same limit for each task of its project, however long it takes." };
  }
}

function Content({ budget }: { budget: WorkspaceBudget }) {
  const [by, setBy] = useState<By>("model");
  // The daily limit is for the whole computer, and the bars are for this workspace.
  const everywhere = useEverywhere();
  const daily = budget.limits.find((l) => l.scope === "daily")?.limit?.limit;
  const cost = budget.cost_today ? `, about ${formatUsd(budget.cost_today)}` : "";
  return (
    <>
      <PageHeader title="Budget" note={`${formatUsed(budget.today)} tokens today${cost}`}>
        <Segmented options={splits} value={by} onChange={setBy} label="Split by" />
      </PageHeader>
      <UsageChart
        title="Tokens per day, last 14 days"
        chart={by === "model" ? budget.by_model : budget.by_project}
        limit={daily ? { tokens: daily, label: `Daily budget ${formatTokens(daily)}${everywhere}` } : undefined}
      />
      <div className="cols grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)] max-[1000px]:grid-cols-1">
        <Section title="Limits" action={<span className="text-fg3">The strictest one wins</span>}>
          <LimitList limits={budget.limits.map((row) => named(row, everywhere))} rules={budget.rules} />
        </Section>
        <div className="flex min-w-0 flex-col gap-6">
          <Thresholds rules={budget.rules} />
          <Section title="Cache reads today">
            <p className="flex min-w-0 flex-wrap items-center gap-x-2 pt-3">
              <span className="text-xl font-bold">{formatUsed(budget.cache_reads)}</span>
              <span className="text-fg2">
                {budget.cache_reads > 0 ? `reads, counted as ${formatUsed(budget.cache_counted)}` : "reads"}
              </span>
            </p>
          </Section>
        </div>
      </div>
    </>
  );
}

/** What a workspace used in the last days, its limits, and what happens near them. */
export function BudgetScreen() {
  const { ws = "" } = useParams();
  const budget = useWorkspaceBudget(ws);
  if (budget.data) return <Content key={ws} budget={budget.data} />;
  if (budget.isError) {
    return <ErrorState title="Could not load the budget" error={budget.error} onRetry={() => budget.refetch()} />;
  }
  return <LoadingState page as="chart" label="Loading the budget" rows={8} />;
}
