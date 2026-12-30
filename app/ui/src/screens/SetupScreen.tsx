import { useState, type FormEvent, type ReactNode } from "react";
import type { HealthReport, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { StatusLabel, type Status } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { toolChecks, type ToolChecks } from "@/lib/health";
import { useGuardCheck, useHealth, useSetClaudePath, useWorkspaces } from "@/queries/hooks";
import { FirstProject } from "./FirstProject";
import { ImportSetup } from "./ImportSetup";

/** Official ways to install Claude Code and git on Linux, the only system that Lodestone supports so far. */
const installSteps = {
  claude: "curl -fsSL https://claude.ai/install.sh | bash",
  signIn: "Make sure ~/.local/bin is on your PATH, then sign in:",
  git: "sudo apt install git",
};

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

/** Whether sessions can be kept inside their task. Said only once Claude Code itself works. */
function GuardLine() {
  const guard = useGuardCheck();
  if (guard.isPending) return <CheckLine status="todo">Trying out whether Claude Code asks Lodestone's guard</CheckLine>;
  const problem = guard.isError ? errorMessage(guard.error) : guard.data;
  return <CheckLine status={problem ? "failed" : "done"}>{problem ?? "Claude Code asks Lodestone's guard before it acts"}</CheckLine>;
}

/** The requirements, each with its state in words. */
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
      {checks.claude && <GuardLine />}
    </ul>
  );
}

/** How to fix what is missing, and "Check again". A typed path is saved before checking. */
function Fixes({ report, checks }: { report: HealthReport; checks: ToolChecks }) {
  const health = useHealth();
  const setClaudePath = useSetClaudePath();
  const saved = report.claude_override ?? "";
  const [path, setPath] = useState(saved);
  const busy = health.isFetching || setClaudePath.isPending;

  function check(e: FormEvent) {
    e.preventDefault();
    if (path.trim() === saved) void health.refetch();
    else setClaudePath.mutate(path.trim() || null);
  }

  return (
    <form className="flex min-w-0 flex-col gap-6" onSubmit={check}>
      <div className="flex min-w-0 flex-col gap-3">
        <h2 className="font-bold">{report.claude.found ? "Fix it" : "Install Claude Code"}</h2>
        {report.os !== "linux" && <p className="text-fg2">Lodestone supports only Linux so far. These steps are for Linux.</p>}
        {!report.claude.found && (
          <>
            <CommandLine command={installSteps.claude} />
            <p className="text-fg2">{installSteps.signIn}</p>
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
            <CommandLine command={installSteps.git} />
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
        <Button variant="primary" type="submit" busy={busy}>
          <Icon name="refresh" />
          Check again
        </Button>
      </div>
    </form>
  );
}

type Step = "tools" | "folder" | "import";

/** The steps of the first start. */
function Steps({ step }: { step: Step }) {
  const line = (name: string, status: Status, isOpen: boolean) => (
    <li className="min-h-8" aria-current={isOpen ? "step" : undefined}>
      <StatusLabel status={isOpen ? "in_progress" : status}>{isOpen ? <b>{name}</b> : name}</StatusLabel>
    </li>
  );
  return (
    <ol className="flex min-w-0 flex-col gap-2" aria-label="Setup steps">
      {line("Check tools", "done", step === "tools")}
      {line("Choose a folder", "todo", step !== "tools")}
      {line("First request", "todo", false)}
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
          Lodestone drives the Claude Code you already use. It needs four things on this machine.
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
 * Checks Claude Code, its sign-in and git, and shows how to fix what is missing. A new user then chooses the folder of a
 * first project; everybody else can take a setup over that they already have.
 */
export function SetupScreen({ onDone, onProject }: {
  /** After an import, with the workspace that got something, or without one. */
  onDone: (workspaceId: string | null) => void;
  /** After the first project was added. */
  onProject: (project: Project) => void;
}) {
  const health = useHealth();
  const workspaces = useWorkspaces();
  // Decided once: the first project makes a workspace, and the steps must not go away under the user.
  const [isFirst, setIsFirst] = useState<boolean | null>(null);
  const [step, setStep] = useState<Step>("tools");
  const failed = [health, workspaces].find((q) => q.isError && !q.data);

  if (failed) {
    const what = failed === health ? "Could not check your tools" : "Could not load your workspaces";
    return <ErrorState title={what} error={failed.error} onRetry={() => void failed.refetch()} />;
  }
  if (!health.data || !workspaces.data) return <LoadingState page as="list" label="Checking your tools" rows={5} />;
  const first = isFirst ?? workspaces.data.length === 0;
  const next = () => {
    setIsFirst(first);
    setStep(first ? "folder" : "import");
  };
  return (
    <div className="place">
    <div className="scroll relative min-w-0 flex-1 p-6">
    <div
      className={cn(
        "cols gap-16",
        first ? "grid-cols-[200px_minmax(0,640px)]" : "grid-cols-[minmax(0,640px)]",
        // A list beside a preview needs the whole width.
        "has-data-wide:gap-8! max-[1000px]:has-data-wide:grid-cols-1!",
        first ? "has-data-wide:grid-cols-[160px_minmax(0,1fr)]!" : "has-data-wide:grid-cols-1!",
      )}
    >
      {first && <Steps step={step} />}
      <div className="flex min-w-0 flex-col gap-6">
        {step === "tools" && <CheckTools report={health.data} onReady={next} />}
        {step === "folder" && (
          <FirstProject onDone={onProject} onImport={() => setStep("import")} onBack={() => setStep("tools")} />
        )}
        {step === "import" && (
          <ImportSetup workspaces={workspaces.data} onBack={() => setStep(first ? "folder" : "tools")} onDone={onDone} />
        )}
      </div>
    </div>
    </div>
    </div>
  );
}
