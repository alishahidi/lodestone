import { NavLink } from "react-router";
import type { HealthReport, Project } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Gauge } from "@/components/Meters";
import { StatusDot, StatusLabel } from "@/components/Status";
import { formatPercent, formatTokens, formatUsed, plural } from "@/lib/format";
import { needsWords, waitingIn } from "@/lib/waiting";
import { useGitNow } from "@/queries/git";
import { useAllWork, useBudgetToday, useChangeAllWork, useHealth, useWorkNow } from "@/queries/hooks";
import { useOpenWalks } from "@/queries/walks";
import { Tray } from "./Tray";
import { useChosenProject } from "./useChosenProject";

/** Where the user is: the project, its branch, and what is not committed there. */
function Where({ project }: { project: Project }) {
  const now = useGitNow(project.id).data;
  return (
    <>
      <LinkButton variant="quiet" to={`/p/${project.id}`} title={`The project ${project.name}`}><Icon name="folder" /><span dir="auto" className="max-w-48 truncate">{project.name}</span></LinkButton>
      {now?.branch && <LinkButton variant="quiet" to={`/p/${project.id}/branches`} title={`The branch ${now.branch} is checked out`}><Icon name="git" /><span dir="ltr" className="max-w-56 truncate">{now.branch}</span></LinkButton>}
      {(now?.changed ?? 0) > 0 && <LinkButton variant="quiet" className="hide-xs" to={`/p/${project.id}/code`} title="Look at it and commit">{`${now?.changed} not committed`}</LinkButton>}
    </>
  );
}

/** How many things wait for the user. They are on the first page. */
function NeedYou({ workspaceId }: { workspaceId: string }) {
  const work = useWorkNow(workspaceId).data;
  const walks = useOpenWalks(workspaceId).data;
  const count = work ? waitingIn(work, walks).length : 0;
  if (count === 0) return null;
  return <LinkButton variant="quiet" to={`/w/${workspaceId}`} title={needsWords(count)}><StatusLabel status="needs_human">{`${count} ${count === 1 ? "needs" : "need"} you`}</StatusLabel></LinkButton>;
}

/** How many tasks run in the workspace. Nothing when none does. */
function RunningCount({ workspaceId }: { workspaceId: string }) {
  const count = useWorkNow(workspaceId).data?.running.length ?? 0;
  if (count === 0) return null;
  return (
    <LinkButton variant="quiet" to={`/w/${workspaceId}/live`}>
      <StatusLabel status="running">{`${count} running`}</StatusLabel>
    </LinkButton>
  );
}

/** How much of the daily limit is used. It opens the workspace's budget. */
function DailyBudget({ workspaceId }: { workspaceId: string | null }) {
  const { data: today, isError } = useBudgetToday();
  if (!today && !isError) return null;
  const limit = today?.limit;
  // An empty gauge would say that nothing is used.
  const word = limit ? formatPercent(limit.percent) : today ? "no budget" : "budget unknown";
  const title = limit
    ? `${formatUsed(limit.used)} of ${formatTokens(limit.limit)} tokens today`
    : today
      ? `${formatUsed(today.used)} tokens today. No daily budget is set.`
      : "The budget could not be read.";
  const content = (
    <>
      {limit && <Gauge value={limit.percent} marks={today.rules} label="Daily budget used" className="w-12" />}
      <span>{word}</span>
    </>
  );
  if (!workspaceId) {
    return (
      <span className="flex h-8 items-center gap-2 px-3 text-fg2" title={title}>
        {content}
      </span>
    );
  }
  return (
    <LinkButton
      variant="quiet"
      to={`/w/${workspaceId}/budget`}
      title={title}
      aria-label={limit ? `Daily budget, ${word} used` : word}
    >
      {content}
    </LinkButton>
  );
}

/** Pauses what runs in all workspaces, or goes on with it. One button for both, so the keyboard stays on it. */
function PauseAll({ workspaceId }: { workspaceId: string | null }) {
  const { data: all } = useAllWork();
  const work = useWorkNow(workspaceId ?? "");
  const change = useChangeAllWork();
  const claudeMissing = useHealth().data?.claude.found === false;
  const running = all?.running ?? 0;
  const paused = running === 0 && (all?.paused ?? 0) > 0;
  // Tasks finish also in a project that is paused already, and can pause after their step.
  const finishing = !paused && (work.data?.running.length ?? 0) > 0;
  const missing = paused && claudeMissing;
  const count = running > 0 ? `${plural(running, "project")} ${running === 1 ? "runs" : "run"}, in all workspaces. ` : "";
  const runs = `${count}Each task finishes its step first.`;
  const goesOn = missing ? "Claude Code is not found" : `Goes on with ${plural(all?.paused ?? 0, "project")}`;
  const word = paused ? "Resume all" : "Pause all";
  const cannot = missing || (running === 0 && !paused && !finishing);
  return (
    <Button
      variant="quiet"
      // Not `disabled`: that would lose the focus.
      busy={change.isPending}
      aria-disabled={cannot}
      aria-label={word}
      title={running > 0 || finishing ? runs : paused ? goesOn : "Nothing is running"}
      onClick={() => cannot || change.mutate(paused ? "resume" : "pause")}
    >
      <Icon name={paused ? "play" : "pause"} />
      <span className="hide-xs">{word}</span>
    </Button>
  );
}

/** One line about Claude Code, linking to the Debug screen. */
export function healthLine(h: HealthReport | undefined): { status: "done" | "failed" | "todo"; text: string } {
  if (!h) return { status: "todo", text: "Checking Claude Code" };
  if (!h.claude.found) return { status: "failed", text: "Claude Code not found" };
  // Major and minor only, so the state after it still fits; Debug shows the whole version.
  const version = h.claude.version ? ` ${h.claude.version.split(".").slice(0, 2).join(".")}` : "";
  return h.ready
    ? { status: "done", text: `Claude Code${version} · ready` }
    : { status: "failed", text: `Claude Code${version} · setup needed` };
}

function HealthLine() {
  const line = healthLine(useHealth().data);
  return (
    <NavLink to="/debug" title={line.text} className="statusitem">
      <span aria-hidden className="flex">
        <StatusDot status={line.status} />
      </span>
      <span dir="auto" className="hide-sm min-w-0 truncate">{line.text}</span>
    </NavLink>
  );
}

/** The line below every screen: where the user is, what works, and what was used. */
export function StatusLine({ workspaceId }: { workspaceId: string | null }) {
  const { project } = useChosenProject(workspaceId);
  return (
    <footer className="statusline" aria-label="Now">
      {project && <Where project={project} />}
      <span className="flex-1" />
      {workspaceId && <RunningCount workspaceId={workspaceId} />}
      {workspaceId && <NeedYou workspaceId={workspaceId} />}
      <DailyBudget workspaceId={workspaceId} />
      <PauseAll workspaceId={workspaceId} />
      <Tray workspaceId={workspaceId} />
      <HealthLine />
    </footer>
  );
}
