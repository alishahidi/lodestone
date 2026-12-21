import { useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type DebugRunResult,
  type HealthReport,
  type RunnerEvent,
  type Usage,
} from "@/bindings";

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
    <div className="mx-auto max-w-3xl space-y-6 p-8">
      <h1 className="text-2xl font-semibold">Debug</h1>

      <section aria-labelledby="health-h" className="rounded-lg border border-neutral-800 p-4">
        <h2 id="health-h" className="mb-2 text-base font-semibold">Health</h2>
        {healthError && <p className="text-red-400">{healthError}</p>}
        {!health && !healthError && <p className="text-neutral-400">Checking…</p>}
        {health && (
          <ul className="space-y-1 text-sm">
            <li>
              Claude Code: {health.claude.found ? `${health.claude.version ?? "?"} at ${health.claude.path}` : "not found"}
            </li>
            <li>Signed in: {health.claude_auth?.logged_in ? "yes" : "no"}</li>
            <li>git: {health.git.found ? health.git.version : "not found"}</li>
            {health.claude.problem && <li className="text-amber-400">{health.claude.problem}</li>}
            <li className={health.ready ? "text-green-400" : "text-amber-400"}>
              {health.ready ? "Ready" : "Not ready"}
            </li>
          </ul>
        )}
      </section>

      <section aria-labelledby="hello-h" className="rounded-lg border border-neutral-800 p-4">
        <h2 id="hello-h" className="mb-2 text-base font-semibold">Hello run</h2>
        <p className="mb-3 text-sm text-neutral-400">
          Runs Claude Code headless with a one-word prompt on the cheapest model, read-only.
        </p>
        <button
          type="button"
          onClick={runHello}
          disabled={running}
          className="rounded-md bg-blue-600 px-4 py-2 text-sm font-medium text-white hover:bg-blue-500 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-blue-400 disabled:opacity-50"
        >
          {running ? "Running…" : "Run hello"}
        </button>
        {usage && (
          <p className="mt-3 text-sm text-neutral-400">
            Tokens: {usage.input_tokens} in · {usage.output_tokens} out · {usage.cache_read_tokens} cache read
          </p>
        )}
        <pre
          aria-live="polite"
          className="mt-3 max-h-64 overflow-auto rounded bg-neutral-900 p-3 font-mono text-xs text-neutral-200"
        >
          {lines.length ? lines.join("\n") : "No output yet."}
        </pre>
        {runError && <p className="mt-3 text-sm text-red-400">{runError}</p>}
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
