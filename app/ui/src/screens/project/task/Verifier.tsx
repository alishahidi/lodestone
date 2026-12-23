import type { Check, CheckKind, CheckStatus, CriterionReview, Run, Task } from "@/bindings";
import { MarkdownLine } from "@/components/Markdown";
import { StatusLabel, type Status } from "@/components/Status";
import { isActive } from "@/lib/tasks";
import { isWork } from "./runs";

/** What each check is called. */
export const checkNames: Record<CheckKind, string> = {
  scope: "Scope check",
  install: "Install",
  build: "Build",
  test: "Tests",
  lint: "Lint",
  review: "Acceptance review",
  design: "Design review",
  contract: "Contract tests",
};

const glyphs: Record<CheckStatus, Status> = {
  passed: "done",
  failed: "failed",
  skipped: "skipped",
  unavailable: "blocked",
};

/** A status is always a word too. "Passed" is what one expects, so only the others say theirs. */
const words: Record<CheckStatus, string> = { passed: "", failed: ": failed", skipped: ": skipped", unavailable: ": cannot run" };

/** One check: what came of it, and what it said when it failed. */
export function CheckRow({ check, criteria }: { check: Check; criteria: CriterionReview[] }) {
  const { kind, status, detail, output } = check;
  return (
    <li className="li flex-col items-stretch!">
      <div className="flex min-w-0 flex-wrap items-baseline gap-x-4">
        <StatusLabel status={glyphs[status]}>
          {checkNames[kind]}
          {words[status]}
        </StatusLabel>
        <span className="ml-auto min-w-0 text-fg2 [overflow-wrap:anywhere]">{detail}</span>
      </div>
      {kind === "review" && criteria.length > 0 ? (
        <ol className="text-fg2">
          {criteria.map((c) => (
            <li key={c.number} className="[overflow-wrap:anywhere]">
              {c.number}. {c.met ? "Met" : "Not met"}: <MarkdownLine text={c.reason} />
            </li>
          ))}
        </ol>
      ) : kind === "design" && output ? (
        // It is prose, numbered already, and no output of a program.
        <ul className="text-fg2">
          {output.split("\n").map((line, i) => (
            <li key={i} className="[overflow-wrap:anywhere]">
              <MarkdownLine text={line} />
            </li>
          ))}
        </ul>
      ) : (
        output && (
          <pre className="code" tabIndex={0} role="region" aria-label={`Output of ${checkNames[kind]}`}>
            {output}
          </pre>
        )
      )}
    </li>
  );
}

/** What was checked in the latest attempt that came so far. */
export function Verifier({ task, runs }: { task: Task; runs: Run[] }) {
  const work = runs.filter(isWork);
  const checked = work.findLast((r) => r.report);
  const older = isActive(task) && checked !== work.at(-1);
  if (!checked?.report) {
    return <p className="text-fg2">{isActive(task) ? "It is checked when Claude Code is done." : "Nothing was checked yet."}</p>;
  }
  const { checks, criteria = [] } = checked.report;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      {older && <p className="text-fg2">This attempt is not checked yet. This is what was found the last time.</p>}
      <ul>
        {checks.map((check) => (
          <CheckRow key={check.kind + check.detail} check={check} criteria={criteria} />
        ))}
      </ul>
    </div>
  );
}
