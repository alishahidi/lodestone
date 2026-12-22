import { Check as Check2, RefreshCw, X } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { HealthReport } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { Field, Input } from "@/components/ui/Field";
import { PageHeader } from "@/components/ui/PageHeader";
import { ErrorState, LoadingState } from "@/components/ui/States";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { useHealth, useSetClaudePath } from "@/queries/hooks";

/** Official install steps for Claude Code per OS. */
export function claudeInstallSteps(os: string): string[] {
  if (os === "windows") {
    return [
      "Open PowerShell and run: irm https://claude.ai/install.ps1 | iex",
      "Or, with Node.js 18+: npm install -g @anthropic-ai/claude-code",
      "Then run `claude` once and sign in.",
    ];
  }
  return [
    "Open a terminal and run: curl -fsSL https://claude.ai/install.sh | bash",
    os === "macos" ? "Or with Homebrew: brew install --cask claude-code" : "Or, with Node.js 18+: npm install -g @anthropic-ai/claude-code",
    "Then run `claude` once and sign in.",
  ];
}

/** Official install steps for git per OS. */
export function gitInstallSteps(os: string): string[] {
  if (os === "windows") return ["Download and run the installer from https://git-scm.com/download/win"];
  if (os === "macos") return ["Run `xcode-select --install`, or `brew install git` with Homebrew."];
  return ["Install it with your package manager, e.g. `sudo apt install git` or `sudo dnf install git`."];
}

/** Renders `code` spans inside a sentence. */
function Inline({ text }: { text: string }) {
  return (
    <>
      {text.split(/(`[^`]+`)/).map((part, i) =>
        part.startsWith("`") ? (
          <code key={i} className="rounded bg-surface-2 px-1 py-px text-fg">
            {part.slice(1, -1)}
          </code>
        ) : (
          part
        ),
      )}
    </>
  );
}

function Check({
  ok,
  title,
  detail,
  children,
}: {
  ok: boolean;
  title: string;
  detail?: string | null;
  children?: ReactNode;
}) {
  return (
    <li className="flex items-start gap-4 px-5 py-4">
      <span
        className={cn(
          "mt-0.5 grid size-6 shrink-0 place-items-center rounded-full ring-1",
          ok ? "bg-st-done/12 text-st-done ring-st-done/30" : "bg-st-failed/12 text-st-failed ring-st-failed/30",
        )}
      >
        {ok ? <Check2 size={14} aria-label="OK" /> : <X size={14} aria-label="Problem" />}
      </span>
      <div className="min-w-0 flex-1">
        <p className="font-bold">{title}</p>
        {detail && (
          <p className="mt-0.5 text-sm break-words text-muted">
            <Inline text={detail} />
          </p>
        )}
        {children}
      </div>
    </li>
  );
}

function Steps({ steps }: { steps: string[] }) {
  return (
    <ol className="mt-4 space-y-3">
      {steps.map((s, i) => {
        // "Open a terminal and run: <command>" → sentence plus a code block.
        const m = /^(.*?(?:run|Homebrew|Node\.js 18\+)):\s+(.+)$/.exec(s);
        return (
          <li key={s} className="flex gap-3 text-sm">
            <span className="mt-px grid size-5 shrink-0 place-items-center rounded bg-surface-2 text-xs text-muted">
              {i + 1}
            </span>
            <div className="min-w-0 flex-1">
              {m ? (
                <>
                  <p className="text-muted">{m[1]}:</p>
                  <pre className="mt-1.5 overflow-x-auto rounded-md bg-bg px-3 py-2 text-xs text-fg ring-1 ring-line-strong ring-inset">
                    <span className="text-faint select-none">$ </span>
                    {m[2]}
                  </pre>
                </>
              ) : (
                <p className="text-muted">
                  <Inline text={s} />
                </p>
              )}
            </div>
          </li>
        );
      })}
    </ol>
  );
}

/** Lets the user point Lodestone at a claude binary manually. */
function ClaudePathForm({ report }: { report: HealthReport }) {
  const [value, setValue] = useState(report.claude_override ?? "");
  const setPath = useSetClaudePath();
  return (
    <form
      className="mt-4 flex items-end gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        setPath.mutate(value.trim() || null);
      }}
    >
      <div className="flex-1">
        <Field label="Path to claude (optional)" error={setPath.error ? errorMessage(setPath.error) : null}>
          {(id, describedBy) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              placeholder="/home/you/.local/bin/claude"
              value={value}
              onChange={(e) => setValue(e.target.value)}
            />
          )}
        </Field>
      </div>
      <Button type="submit" disabled={setPath.isPending}>
        Save path
      </Button>
    </form>
  );
}

/** Setup / health screen: checks claude, its sign-in and git, with fix steps. */
export function SetupScreen({ onReady }: { onReady?: () => void }) {
  const health = useHealth();
  const report = health.data;
  const checks = report
    ? [report.claude.found && !report.claude.problem, Boolean(report.claude_auth?.logged_in), report.git.found && !report.git.problem]
    : [];
  const passed = checks.filter(Boolean).length;

  return (
    <div className="mx-auto max-w-3xl space-y-8 px-8 py-10">
      <PageHeader
        eyebrow="Requirements"
        title="Setup"
        description="Lodestone runs your own Claude Code on this computer. It needs Claude Code (signed in) and git."
      />

      {health.isPending && <LoadingState label="Checking requirements…" />}
      {health.isError && <ErrorState error={health.error} onRetry={() => health.refetch()} />}

      {report && (
        <>
          <section aria-labelledby="checks-h" className="card overflow-hidden">
            <div className="flex items-center justify-between gap-4 border-b border-line px-5 py-3">
              <h2 id="checks-h" className="micro">
                Checks
              </h2>
              <span className={cn("text-xs tabular-nums", report.ready ? "text-st-done" : "text-st-human")}>
                {passed} of {checks.length} ready
              </span>
            </div>
            <ul className="divide-y divide-line">
              <Check
                ok={report.claude.found && !report.claude.problem}
                title={report.claude.found ? `Claude Code ${report.claude.version ?? ""}` : "Claude Code"}
                detail={report.claude.problem ?? report.claude.path}
              >
                {!report.claude.found && <Steps steps={claudeInstallSteps(report.os)} />}
                <ClaudePathForm report={report} />
              </Check>
              <Check
                ok={Boolean(report.claude_auth?.logged_in)}
                title="Signed in to Claude Code"
                detail={
                  report.claude_auth?.logged_in
                    ? `Using ${report.claude_auth.auth_method ?? "your account"}${report.claude_auth.subscription_type ? ` (${report.claude_auth.subscription_type})` : ""}`
                    : "Run `claude` in a terminal and sign in, then check again."
                }
              />
              <Check
                ok={report.git.found && !report.git.problem}
                title={report.git.found ? `git ${report.git.version ?? ""}` : "git"}
                detail={report.git.problem ?? report.git.path}
              >
                {!report.git.found && <Steps steps={gitInstallSteps(report.os)} />}
              </Check>
            </ul>
          </section>

          <div className="flex items-center gap-3">
            <Button onClick={() => health.refetch()} disabled={health.isFetching}>
              <RefreshCw size={14} aria-hidden className={health.isFetching ? "animate-spin" : undefined} />
              Check again
            </Button>
            {report.ready && onReady && (
              <Button variant="primary" onClick={onReady}>
                Continue
              </Button>
            )}
            {report.ready && <p className="text-sm text-st-done">Everything is ready.</p>}
          </div>
        </>
      )}
    </div>
  );
}
