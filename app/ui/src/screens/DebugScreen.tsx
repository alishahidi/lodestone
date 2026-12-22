import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { commands, events, type DebugRunResult, type HealthReport, type RunnerEvent, type Usage } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { LogStream, type LogLine } from "@/components/LogStream";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot, StatusLabel } from "@/components/Status";
import { formatClock, formatTokens, formatUsd } from "@/lib/format";
import { toolChecks } from "@/lib/health";
import { shortPath } from "@/lib/path";
import { useHealth, useHomeDir } from "@/queries/hooks";

/** Kind and readable text for one runner event, or null to leave it out of the log. */
export function describeEvent(ev: RunnerEvent): Pick<LogLine, "kind" | "text" | "tone"> | null {
  if (ev.kind === "warning") return { kind: "warn", text: ev.message };
  if (ev.kind !== "stream") return null;
  const e = ev.event;
  switch (e.type) {
    case "init":
      return { kind: "start", text: `session started, model ${e.model ?? "unknown"}` };
    case "text":
      return { kind: "text", text: e.text, tone: "say" };
    case "tool_use":
      return { kind: "tool", text: e.name };
    case "tool_result":
      return e.is_error ? { kind: "error", text: e.content.slice(0, 200) } : { kind: "tool", text: "finished" };
    case "result":
      return { kind: "end", text: e.subtype.replaceAll("_", " ") };
    default:
      return null;
  }
}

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

type TestRun =
  | { state: "idle" }
  | { state: "running" }
  | { state: "finished"; result: DebugRunResult; seconds: number }
  | { state: "error"; error: unknown };

/** Starts the tiny test and collects its stream. */
function useTinyTest() {
  const [run, setRun] = useState<TestRun>({ state: "idle" });
  const [lines, setLines] = useState<LogLine[]>([]);
  const runId = useRef<string | null>(null);

  useEffect(() => {
    const unlisten = events.runOutput.listen(({ payload }) => {
      if (payload.run_id !== runId.current) return;
      const time = formatClock(Date.now());
      const described = payload.events.map(describeEvent).filter((l) => l !== null);
      setLines((old) => [...old, ...described.map((l, i) => ({ ...l, time, id: `${old.length + i}` }))]);
    });
    return () => void unlisten.then((stop) => stop());
  }, []);

  async function start() {
    const id = `debug-${Date.now()}`;
    const started = performance.now();
    runId.current = id;
    setLines([]);
    setRun({ state: "running" });
    try {
      const result = await commands.debugHelloRun(id);
      setRun({ state: "finished", result, seconds: (performance.now() - started) / 1000 });
    } catch (error) {
      setRun({ state: "error", error });
    }
  }

  return { run, lines, start };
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
          Asks Claude Code to reply with one word in an empty folder, on the cheapest model. Your own plugins and hooks
          load too, so it can use more than 20k tokens.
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
          {health.isPending && <LoadingState label="Checking your tools" />}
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
