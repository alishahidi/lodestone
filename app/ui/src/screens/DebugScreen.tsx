import { Play } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type DebugRunResult,
  type HealthReport,
  type RunnerEvent,
  type Usage,
} from "@/bindings";
import { Button } from "@/components/ui/Button";
import { PageHeader } from "@/components/ui/PageHeader";

/** Short readable line for one runner event, or null to hide it. */
export function describeEvent(ev: RunnerEvent): string | null {
  if (ev.kind === "warning") return `warning: ${ev.message}`;
  if (ev.kind !== "stream") return null;
  const e = ev.event;
  switch (e.type) {
    case "init":
      return `session started (${e.model ?? "unknown model"})`;
    case "text":
      return e.text;
    case "tool_use":
      return `→ ${e.name}`;
    case "tool_result":
      return e.is_error ? `✗ tool error: ${e.content.slice(0, 200)}` : "✓ tool result";
    case "result":
      return `result: ${e.subtype}`;
    default:
      return null;
  }
}

function errorText(err: unknown): string {
  if (err && typeof err === "object" && "message" in err) return String(err.message);
  return String(err);
}

/** Debug screen: health check and a tiny real Claude Code run. */
export function DebugScreen() {
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [healthError, setHealthError] = useState<string | null>(null);
  const [lines, setLines] = useState<string[]>([]);
  const [usage, setUsage] = useState<Usage | null>(null);
  const [result, setResult] = useState<DebugRunResult | null>(null);
  const [runError, setRunError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const runId = useRef<string | null>(null);

  useEffect(() => {
    commands.healthCheck().then(setHealth, (e) => setHealthError(errorText(e)));
    const unOutput = events.runOutput.listen((e) => {
      if (e.payload.run_id !== runId.current) return;
      const add = e.payload.events.map(describeEvent).filter((l): l is string => l !== null);
      if (add.length) setLines((prev) => [...prev, ...add]);
    });
    const unUsage = events.runUsage.listen((e) => {
      if (e.payload.run_id === runId.current) setUsage(e.payload.usage);
    });
    return () => {
      unOutput.then((f) => f());
      unUsage.then((f) => f());
    };
  }, []);

  async function runHello() {
    const id = `debug-${Date.now()}`;
    runId.current = id;
    setLines([]);
    setUsage(null);
    setResult(null);
    setRunError(null);
    setRunning(true);
    try {
      setResult(await commands.debugHelloRun(id));
    } catch (e) {
      setRunError(errorText(e));
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="mx-auto max-w-4xl space-y-6 px-8 py-10">
      <PageHeader eyebrow="Diagnostics" title="Debug" description="Health details and a tiny real Claude Code run." />

      <section aria-labelledby="health-h" className="card p-5">
        <h2 id="health-h" className="micro mb-3">
          Health
        </h2>
        {healthError && <p className="text-st-failed">{healthError}</p>}
        {!health && !healthError && <p className="text-muted">Checking…</p>}
        {health && (
          <dl className="grid grid-cols-[8rem_minmax(0,1fr)] gap-x-4 gap-y-2 text-sm">
            <dt className="text-muted">Claude Code</dt>
            <dd className="truncate">
              {health.claude.found ? `${health.claude.version ?? "?"} at ${health.claude.path}` : "not found"}
            </dd>
            <dt className="text-muted">Signed in</dt>
            <dd>{health.claude_auth?.logged_in ? "yes" : "no"}</dd>
            <dt className="text-muted">git</dt>
            <dd>{health.git.found ? health.git.version : "not found"}</dd>
            <dt className="text-muted">Status</dt>
            <dd className={health.ready ? "text-st-done" : "text-st-human"}>
              {health.ready ? "Ready" : "Not ready"}
              {health.claude.problem && ` · ${health.claude.problem}`}
            </dd>
          </dl>
        )}
      </section>

      <section aria-labelledby="hello-h" className="card p-5">
        <div className="flex items-start justify-between gap-4">
          <div>
            <h2 id="hello-h" className="micro">
              Hello run
            </h2>
            <p className="mt-1.5 text-sm text-muted">
              Runs Claude Code headless with a one-word prompt on the cheapest model, read-only.
            </p>
          </div>
          <Button variant="primary" onClick={runHello} disabled={running}>
            <Play size={14} aria-hidden /> {running ? "Running…" : "Run hello"}
          </Button>
        </div>
        {usage && (
          <p className="mt-4 text-xs text-muted tabular-nums">
            {usage.input_tokens} in · {usage.output_tokens} out · {usage.cache_read_tokens} cache read
          </p>
        )}
        <pre
          aria-live="polite"
          className="scrollbar-thin mt-4 max-h-64 min-h-24 overflow-auto rounded-md bg-bg p-3 font-mono text-xs text-fg ring-1 ring-line-strong ring-inset"
        >
          {lines.length ? lines.join("\n") : <span className="text-muted">No output yet.</span>}
        </pre>
        {runError && <p className="mt-3 text-sm text-st-failed">{runError}</p>}
        {result && (
          <p className="mt-3 text-sm" data-testid="hello-result">
            Status: <strong>{result.outcome.exit_status}</strong>
            {result.outcome.result_text ? ` · reply: “${result.outcome.result_text}”` : ""}
            {result.outcome.usage.cost_usd ? ` · $${result.outcome.usage.cost_usd.toFixed(4)}` : ""}
          </p>
        )}
      </section>
    </div>
  );
}
