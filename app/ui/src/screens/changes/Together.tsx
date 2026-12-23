import type { ChangeWork, ProjectSummary, Together as Report, TogetherOutcome } from "@/bindings";
import { Button } from "@/components/Button";
import { StatusLabel, type Status } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { useCheckTogether } from "@/queries/changes";
import { CheckRow } from "../project/task/Verifier";
import { nameIn } from "./words";

const outcomes: Record<TogetherOutcome, { status: Status; words: string }> = {
  passed: { status: "done", words: "Verified together: the contract tests passed" },
  failed: { status: "failed", words: "The projects do not fit together" },
  no_tests: { status: "skipped", words: "Not verified together: no project has contract tests" },
  unknown: { status: "blocked", words: "Could not be verified together" },
};

/** Whether each finished task was verified. One that the user marked as done was not. */
function PerProject({ items }: Pick<ChangeWork, "items">) {
  const done = items.filter(({ task }) => task.status === "done");
  const byHand = done.filter(({ task }) => task.status_reason).map(({ task }) => task.key);
  if (done.length === 0) return null;
  if (byHand.length === 0) return <StatusLabel status="done">Verified per project</StatusLabel>;
  return (
    <StatusLabel status="needs_human" className="whitespace-normal">
      You marked {byHand.join(", ")} as done, so {byHand.length === 1 ? "it was" : "they were"} not verified
    </StatusLabel>
  );
}

/** What was run in each project. */
function Details({ report, projects }: { report: Report; projects: ProjectSummary[] }) {
  return report.parts
    .filter((p) => p.checks.length > 0)
    .map((part) => (
      <div key={part.project_id} className="min-w-0 pt-2">
        <b>{nameIn(projects, part.project_id)}</b>
        <ul>
          {part.checks.map((check) => (
            <CheckRow key={check.kind + check.detail} check={check} criteria={[]} />
          ))}
        </ul>
      </div>
    ));
}

/** What was found out about the tasks of a change set when all of them are over: each alone, and all of them together. */
export function Together({ changeId, work: { items, together, outcome, checking }, projects }: { changeId: string; work: ChangeWork; projects: ProjectSummary[] }) {
  const check = useCheckTogether(changeId);
  const isChecking = checking || check.isPending;
  const found = outcome && outcomes[outcome];
  const isShort = items.length < 2 || !items.some(({ task }) => task.commit_sha && task.status === "done");
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="flex min-h-8 min-w-0 flex-wrap items-center gap-x-6 gap-y-1">
        <PerProject items={items} />
        {!isShort && (
          <>
            <span role="status" className="min-w-0">
              {isChecking ? (
                <StatusLabel status="verifying">Checking the projects together</StatusLabel>
              ) : (
                <StatusLabel status={found?.status ?? "todo"} className="whitespace-normal">
                  {found?.words ?? "Not verified together yet"}
                </StatusLabel>
              )}
            </span>
            <Button variant="quiet" aria-disabled={isChecking} onClick={() => !isChecking && check.mutate()}>
              {together ? "Check again" : "Check together"}
            </Button>
          </>
        )}
      </div>
      {check.error && !isChecking && (
        <p role="alert" className="text-failed">
          {errorMessage(check.error)}
        </p>
      )}
      {!isShort && !isChecking && together?.problem && <p className="text-fg2 [overflow-wrap:anywhere]">{together.problem}</p>}
      {!isShort && !isChecking && together && outcome === "no_tests" && (
        <p className="text-xs text-fg3">Lodestone runs a script such as test:contract, with the changed projects side by side. Nobody knows yet whether these projects fit together.</p>
      )}
      {!isShort && !isChecking && together?.parts.some((p) => p.checks.length > 0) && (
        <details key={together.checked_at} open={outcome === "failed"}>
          <summary className="lk">What was run</summary>
          <Details report={together} projects={projects} />
        </details>
      )}
    </div>
  );
}
