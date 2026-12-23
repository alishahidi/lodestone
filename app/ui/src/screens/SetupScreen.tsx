import { useState, type FormEvent, type ReactNode } from "react";
import type { HealthReport } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { Segmented, type Segment } from "@/components/Segmented";
import { StatusLabel, type Status } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { toolChecks, type ToolChecks } from "@/lib/health";
import { useHealth, useSetClaudePath, useWorkspaces } from "@/queries/hooks";
import { ImportSetup } from "./ImportSetup";

type Os = "macos" | "windows" | "linux";

const systems: Segment<Os>[] = [
  { value: "macos", label: "macOS" },
  { value: "windows", label: "Windows" },
  { value: "linux", label: "Linux" },
];

/** Official ways to install Claude Code and git, per OS. */
export const installSteps: Record<Os, { claude: string; signIn: string; git: string }> = {
  macos: {
    claude: "curl -fsSL https://claude.ai/install.sh | bash",
    signIn: "Then open a new terminal and sign in:",
    git: "xcode-select --install",
  },
  windows: {
    claude: "irm https://claude.ai/install.ps1 | iex",
    signIn: "Run it in PowerShell, then sign in:",
    git: "winget install --id Git.Git -e",
  },
  linux: {
    claude: "curl -fsSL https://claude.ai/install.sh | bash",
    signIn: "Make sure ~/.local/bin is on your PATH, then sign in:",
    git: "sudo apt install git",
  },
};

/** The report's OS, or Linux for anything unexpected. */
function knownOs(os: string): Os {
  return systems.find((s) => s.value === os)?.value ?? "linux";
}

/** A command to run in a terminal, with a copy button. */
function CommandLine({ command }: { command: string }) {
  return (
    <div className="flex min-w-0 items-center gap-2 rounded border border-line bg-sunk pl-3">
      <code className="min-w-0 flex-1 truncate">{command}</code>
      <CopyButton variant="quiet" text={command} what={command} />
    </div>
  );
}

function CheckLine({ status, children }: { status: Status; children: ReactNode }) {
  return (
    <li className="li">
      <StatusLabel status={status} className="min-w-0 whitespace-normal [overflow-wrap:anywhere]">
        {children}
      </StatusLabel>
    </li>
  );
}

function claudeText({ claude }: HealthReport): string {
  if (claude.problem) return claude.problem.replaceAll("`", "");
  return `Claude Code ${claude.version ?? ""}, found at ${claude.path ?? "an unknown path"}`;
}

function signInText({ claude_auth: auth }: HealthReport, signedIn: boolean | null): string {
  if (signedIn === null) return "Sign-in is checked once Claude Code works";
  if (!signedIn) return "Not signed in to Claude";
  return auth?.subscription_type ? `Signed in to Claude, ${auth.subscription_type} plan` : "Signed in to Claude";
}

/** The three requirements, each with its state in words. */
function Checks({ report, checks }: { report: HealthReport; checks: ToolChecks }) {
  return (
    <ul className="sec" aria-label="Requirements">
      <CheckLine status={checks.claude ? "done" : "failed"}>{claudeText(report)}</CheckLine>
      <CheckLine status={checks.signedIn === null ? "todo" : checks.signedIn ? "done" : "failed"}>
        {signInText(report, checks.signedIn)}
      </CheckLine>
      <CheckLine status={checks.git ? "done" : "failed"}>
        {report.git.problem ?? `git ${report.git.version ?? ""}`}
      </CheckLine>
    </ul>
  );
}

/** How to fix what is missing, and "Check again". A typed path is saved before checking. */
function Fixes({ report, checks }: { report: HealthReport; checks: ToolChecks }) {
  const health = useHealth();
  const setClaudePath = useSetClaudePath();
  const saved = report.claude_override ?? "";
  const [os, setOs] = useState<Os>(knownOs(report.os));
  const [path, setPath] = useState(saved);
  const steps = installSteps[os];
  const busy = health.isFetching || setClaudePath.isPending;

  function check(e: FormEvent) {
    e.preventDefault();
    if (path.trim() === saved) void health.refetch();
    else setClaudePath.mutate(path.trim() || null);
  }

  return (
    <form className="flex min-w-0 flex-col gap-6" onSubmit={check}>
      <div className="flex min-w-0 flex-col gap-3">
        <div className="flex min-w-0 items-center gap-2">
          <h2 className="font-bold">{report.claude.found ? "Fix it" : "Install Claude Code"}</h2>
          <div className="ml-auto">
            <Segmented options={systems} value={os} onChange={setOs} label="Operating system" />
          </div>
        </div>
        {!report.claude.found && (
          <>
            <CommandLine command={steps.claude} />
            <p className="text-fg2">{steps.signIn}</p>
            <CommandLine command="claude" />
          </>
        )}
        {report.claude.found && checks.signedIn === false && (
          <>
            <p className="text-fg2">Open a terminal and sign in:</p>
            <CommandLine command="claude" />
          </>
        )}
        {!checks.git && (
          <>
            <p className="text-fg2">Install git, or use your own package manager:</p>
            <CommandLine command={steps.git} />
          </>
        )}
        {!checks.claude && (
          <Field
            label="Already installed somewhere else? Enter the path to claude"
            error={setClaudePath.error ? errorMessage(setClaudePath.error) : null}
          >
            {({ id, describedBy, invalid }) => (
              <Input
                id={id}
                aria-describedby={describedBy}
                aria-invalid={invalid}
                value={path}
                onChange={(e) => setPath(e.target.value)}
                placeholder="/opt/tools/bin/claude"
              />
            )}
          </Field>
        )}
      </div>
      <div>
        <Button variant="primary" type="submit" disabled={busy}>
          <Icon name="refresh" />
          {busy ? "Checking…" : "Check again"}
        </Button>
      </div>
    </form>
  );
}

type Step = "tools" | "import";

/** The steps of the first start. */
function Steps({ step }: { step: Step }) {
  const hasWorkspace = Boolean(useWorkspaces().data?.length);
  const line = (name: string, status: Status, isOpen: boolean) => (
    <li className="min-h-8" aria-current={isOpen ? "step" : undefined}>
      <StatusLabel status={isOpen ? "in_progress" : status}>{isOpen ? <b>{name}</b> : name}</StatusLabel>
    </li>
  );
  return (
    <ol className="flex min-w-0 flex-col gap-2" aria-label="Setup steps">
      {line("Check tools", "done", step === "tools")}
      {line("Import a setup", "todo", step === "import")}
      {line("First workspace", hasWorkspace ? "done" : "todo", false)}
    </ol>
  );
}

function CheckTools({ report, onReady }: { report: HealthReport; onReady: () => void }) {
  const checks = toolChecks(report);
  return (
    <>
      <div className="flex min-w-0 flex-col gap-2">
        <h1 className="text-2xl font-bold">Check your tools</h1>
        <p className="text-fg2">
          Lodestone drives the Claude Code you already use. It needs three things on this machine.
        </p>
      </div>
      <Checks report={report} checks={checks} />
      {report.ready ? (
        <div>
          <Button variant="primary" onClick={onReady}>
            Continue
          </Button>
        </div>
      ) : (
        <Fixes report={report} checks={checks} />
      )}
    </>
  );
}

/**
 * Checks Claude Code, its sign-in and git, and shows how to fix what is missing. Then it takes a setup over that somebody
 * already has.
 */
export function SetupScreen({ onDone }: { onDone: (workspaceId: string | null) => void }) {
  const health = useHealth();
  const workspaces = useWorkspaces();
  const [step, setStep] = useState<Step>("tools");
  const failed = [health, workspaces].find((q) => q.isError && !q.data);

  if (failed) {
    const what = failed === health ? "Could not check your tools" : "Could not load your workspaces";
    return <ErrorState title={what} error={failed.error} onRetry={() => void failed.refetch()} />;
  }
  if (!health.data || !workspaces.data) return <LoadingState label="Checking your tools" rows={5} />;
  return (
    <div
      className={cn(
        "cols grid-cols-[200px_minmax(0,640px)] gap-16",
        // A list beside a preview needs the whole width.
        "has-data-wide:grid-cols-[160px_minmax(0,1fr)]! has-data-wide:gap-8! max-[1000px]:has-data-wide:grid-cols-1!",
      )}
    >
      <Steps step={step} />
      <div className="flex min-w-0 flex-col gap-6">
        {step === "tools" ? (
          <CheckTools report={health.data} onReady={() => setStep("import")} />
        ) : (
          <ImportSetup workspaces={workspaces.data} onBack={() => setStep("tools")} onDone={onDone} />
        )}
      </div>
    </div>
  );
}
