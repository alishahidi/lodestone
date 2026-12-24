import type { CSSProperties, ReactNode } from "react";
import type { DebugRunResult, HealthReport, Usage } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { LogStream } from "@/components/LogStream";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, StatusLabel } from "@/components/Status";
import { formatTokens, formatUsd } from "@/lib/format";
import { toolChecks } from "@/lib/health";
import { shortPath } from "@/lib/path";
import { useHealth, useHomeDir } from "@/queries/hooks";
import { useTinyTest, type TestRun } from "@/stores/tinyTest";

/** Every token of a run, cached ones included. */
function allTokens(u: Usage): number {
  return u.input_tokens + u.output_tokens + u.cache_read_tokens + u.cache_write_tokens;
}

/** Plain-text report for a bug report. The home folder is shortened, so it does not name the user. */
export function diagnostics(h: HealthReport, home: string | null): string {
  const checks = toolChecks(h);
  const tool = (t: HealthReport["claude"]) =>
    t.found ? `${t.version ?? "unknown version"}, ${shortPath(t.path ?? "", home)}` : "not found";
  const lines = [
    `System: ${h.os}`,
    `Claude Code: ${tool(h.claude)}`,
    `Signed in: ${checks.signedIn === null ? "unknown" : checks.signedIn ? "yes" : "no"}`,
    `git: ${tool(h.git)}`,
    `Ready: ${h.ready ? "yes" : "no"}`,
  ];
  for (const problem of [h.claude.problem, h.git.problem]) {
    if (problem) lines.push(`Problem: ${home ? problem.replaceAll(home, "~") : problem}`);
  }
  return lines.join("\n");
}

/** One check. `ok` is null when it could not be made. */
function HealthRow({ ok, label, children }: { ok: boolean | null; label: string; children: ReactNode }) {
  const status = ok === null ? "todo" : ok ? "done" : "failed";
  return (
    <div className="li">
      <dt className="flex shrink-0 items-center gap-2">
        <StatusDot status={status}>{ok === null ? "not checked" : ok ? "ok" : "problem"}</StatusDot>
        {label}
      </dt>
      <dd className="ml-auto min-w-0 text-right text-fg2 [overflow-wrap:anywhere]">{children}</dd>
    </div>
  );
}

function Health({ report, home }: { report: HealthReport; home: string | null }) {
  const checks = toolChecks(report);
  const { claude, git } = report;
  return (
    <dl>
      <HealthRow ok={checks.claude} label="Claude Code">
        {claude.problem?.replaceAll("`", "") ?? `${claude.version ?? "unknown"}, ${shortPath(claude.path ?? "", home)}`}
      </HealthRow>
      <HealthRow ok={checks.signedIn} label="Signed in">
        {checks.signedIn === null ? "unknown" : checks.signedIn ? "yes" : "no"}
      </HealthRow>
      <HealthRow ok={checks.git} label="git">
        {git.problem ?? git.version ?? "unknown"}
      </HealthRow>
    </dl>
  );
}

function ResultRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="li">
      <dt className="flex-1">{label}</dt>
      <dd>{children}</dd>
    </div>
  );
}

function TestResult({ result, seconds }: { result: DebugRunResult; seconds: number }) {
  const { exit_status, usage, error } = result.outcome;
  const ok = exit_status === "success";
  return (
    <>
      <div className="li">
        <StatusLabel status={ok ? "done" : "failed"} className="whitespace-normal">
          {ok ? "Claude Code replied" : (error ?? `The run ended: ${exit_status.replaceAll("_", " ")}`)}
        </StatusLabel>
      </div>
      <dl>
        <ResultRow label="Time">{seconds.toFixed(1)} s</ResultRow>
        <ResultRow label="Tokens, cached ones included">{formatTokens(allTokens(usage))}</ResultRow>
        {usage.cost_usd !== null && <ResultRow label="Cost">{formatUsd(usage.cost_usd)}</ResultRow>}
      </dl>
    </>
  );
}

function TestStatus({ run, onRetry }: { run: TestRun; onRetry: () => void }) {
  switch (run.state) {
    case "idle":
      return (
        <SectionEmpty>
          Asks Claude Code to reply with one word in an empty folder, on the cheapest model. Claude Code's own
          instructions and tools count too, so it can use more than 20k tokens.
        </SectionEmpty>
      );
    case "running":
      return (
        <div className="li">
          <StatusLabel status="in_progress">Waiting for a reply</StatusLabel>
        </div>
      );
    case "error":
      return <ErrorState title="The test did not start" error={run.error} onRetry={onRetry} />;
    case "finished":
      return <TestResult result={run.result} seconds={run.seconds} />;
  }
}

// Wider than a run's log: the times here have seconds.
const logStyle = { flex: 1, "--ln": "72px 48px minmax(0, 1fr)" } as CSSProperties;

/** Health details, and a tiny real run of Claude Code with its raw stream. */
export function DebugScreen() {
  const health = useHealth();
  const home = useHomeDir();
  const { run, lines, start } = useTinyTest();
  const running = run.state === "running";

  return (
    <>
      <PageHeader title="Debug">
        {health.data && <CopyButton label="Copy diagnostics" text={diagnostics(health.data, home)} />}
        <Button variant="primary" onClick={start} disabled={running || !health.data?.claude.found}>
          Run a tiny test
        </Button>
      </PageHeader>
      <div className="cols grid-cols-2">
        <Section title="Health">
          {health.isError && (
            <ErrorState title="Could not check your tools" error={health.error} onRetry={() => health.refetch()} />
          )}
          {health.isPending && <LoadingState as="list" label="Checking your tools" />}
          {health.data && <Health report={health.data} home={home} />}
        </Section>
        <Section title="Tiny test run">
          <div role="status">
            <TestStatus run={run} onRetry={start} />
          </div>
        </Section>
      </div>
      <Section title="Log" note="of the tiny test" className="flex min-h-[200px] flex-1 flex-col">
        {lines.length > 0 ? (
          <LogStream lines={lines} label="Log of the tiny test" style={logStyle} />
        ) : (
          <SectionEmpty>{running ? "Waiting for the first line." : "Run the tiny test to see its log."}</SectionEmpty>
        )}
      </Section>
    </>
  );
}
