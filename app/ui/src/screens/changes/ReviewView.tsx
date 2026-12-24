import { useEffect, useRef, useState, type ReactNode } from "react";
import { Link } from "react-router";
import type { ChangePart, ChangeSet, ChangeWork, ProjectSummary, ReviewedWork, Task, WorkItem, WorkVerdict } from "@/bindings";
import { Button, DecideButton, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Markdown } from "@/components/Markdown";
import { Section } from "@/components/Section";
import { StatusLabel, type Status } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useApproveWork, useBringBack, useChangeWork, useRollBack } from "@/queries/changes";
import { useReadDiffs, useTask } from "@/queries/hooks";
import { useMessages } from "@/queries/messages";
import { MoveDialog } from "@/screens/project/git/MoveDialog";
import { Changes } from "@/screens/project/task/Changes";
import { checkNames } from "@/screens/project/task/Verifier";
import { Together } from "./Together";
import { changing, isFinished, nameIn, projectsOf } from "./words";

interface Around {
  change: ChangeSet;
  projects: ProjectSummary[];
}

const verdicts: Record<WorkVerdict, { status: Status; word: string }> = {
  waiting: { status: "needs_human", word: "waiting for you" },
  approved: { status: "done", word: "approved" },
  rolled_back: { status: "skipped", word: "rolled back" },
};

/** What Lodestone checked before it took the work, in one line. */
function Checked({ task }: { task: Task }) {
  const detail = useTask(task.id);
  if (task.status_reason) return <p className="text-xs text-fg2">{task.status_reason} It was not verified.</p>;
  const report = detail.data?.runs.findLast((r) => r.report)?.report;
  const passed = report?.checks.filter((c) => c.status === "passed").map((c) => checkNames[c.kind]);
  if (!passed?.length) return null;
  return <p className="text-xs text-fg2">Passed: {passed.join(", ")}</p>;
}

function Failure({ error }: { error: unknown }) {
  if (error == null) return null;
  return (
    <p role="alert" className="pt-2 text-failed [overflow-wrap:anywhere]">
      {errorMessage(error)}
    </p>
  );
}

/** The work in one project, with what can be decided about it. */
function Part({ change, part, item, name, checking, isRead }: {
  change: ChangeSet;
  part: ChangePart;
  item: WorkItem | undefined;
  name: string;
  checking: boolean;
  /** Its change is on the screen. */
  isRead: boolean;
}) {
  const approve = useApproveWork(change.id);
  const rollBack = useRollBack(change.id);
  const bringBack = useBringBack(change.id);
  const actions = useRef<HTMLDivElement>(null);
  const { verdict, project_id } = part;
  useEffect(() => {
    // The button that was pressed is gone, and another one is there now.
    if (document.activeElement === document.body) actions.current?.focus();
  }, [verdict]);
  const task = item?.task;
  const commit = task?.commit_sha;
  const isBusy = approve.isPending || rollBack.isPending || bringBack.isPending;
  const shown = verdict && verdicts[verdict];
  const work: ReviewedWork = { project_id, commit: commit ?? "" };
  const forget = () => [approve, rollBack, bringBack].forEach((m) => m.reset());
  return (
    <Section
      className="[&>header]:flex-wrap [&>header]:py-1"
      title={name}
      note={
        <span className="flex flex-wrap items-center gap-x-4">
          {task && (
            <Link className="lk" to={taskPath(task)}>
              {task.key}
            </Link>
          )}
          {shown && <StatusLabel status={shown.status}>{shown.word}</StatusLabel>}
        </span>
      }
      action={
        shown && (
          <div ref={actions} tabIndex={-1} role="group" aria-label={`Decide about ${name}`} className="flex items-center gap-2">
            {verdict === "rolled_back" ? (
              <DecideButton variant="quiet" busy={isBusy} off={checking} aria-label={`Undo rollback of ${name}`} onDecide={() => (forget(), bringBack.mutate(project_id))}>
                Undo rollback
              </DecideButton>
            ) : (
              <DecideButton variant="quietDanger" busy={isBusy} off={checking} aria-label={`Roll back ${name}`} onDecide={() => (forget(), rollBack.mutate(work))}>
                <Icon name="undo" />
                Roll back
              </DecideButton>
            )}
            {verdict === "waiting" && (
              <DecideButton busy={isBusy} off={!isRead} aria-label={`Approve ${name}`} onDecide={() => (forget(), approve.mutate([work]))}>
                <Icon name="check" />
                Approve
              </DecideButton>
            )}
            {verdict === "approved" && (
              // It keeps the place of "Approve": otherwise a second click there would roll the work back.
              <Button disabled aria-label={`${name} is approved`}>
                <Icon name="check" />
                Approved
              </Button>
            )}
          </div>
        )
      }
    >
      <Failure error={approve.error ?? rollBack.error ?? bringBack.error} />
      {!task || !item ? (
        <p className="py-3 text-fg2">Its task was deleted.</p>
      ) : task.status === "skipped" ? (
        <p className="py-3 text-fg2">{task.status_reason || "You skipped it, so nothing changed here."}</p>
      ) : (
        <div className="flex min-w-0 flex-col gap-2 pt-2">
          <Checked task={task} />
          {commit ? <Changes task={task} /> : <p className="text-fg2">No file was changed, so there is nothing to decide.</p>}
        </div>
      )}
    </Section>
  );
}

/** Some projects have the change and others do not, so they may not fit together. */
function Mismatch({ change, projects, outcome }: Around & Pick<ChangeWork, "outcome">) {
  const messages = useMessages(change.workspace_id);
  const parts = changing(change);
  const names = (all: ChangePart[]) => all.map((p) => nameIn(projects, p.project_id)).join(", ");
  const never = parts.filter((p) => !p.task || (p.task.status === "skipped" && !p.verdict));
  const back = parts.filter((p) => p.verdict === "rolled_back" || never.includes(p));
  const kept = parts.filter((p) => p.verdict && p.verdict !== "rolled_back");
  if (back.length === 0 || kept.length === 0) return null;
  const told = back.filter((p) =>
    messages.data?.some((m) => m.state === "waiting" && m.to_id === p.project_id && kept.some(({ task }) => task?.id === m.from.id)),
  );
  return (
    <div className="band" role="alert">
      <StatusLabel status="blocked">{outcome === "failed" ? "Contract mismatch" : "May not fit together"}</StatusLabel>
      <div className="min-w-0 flex-1 basis-80 [overflow-wrap:anywhere]">
        <p>
          <b>{names(back)}</b> {back.length === 1 ? "does" : "do"} not have the change{never.length === 0 && " any more"}, but <b>{names(kept)}</b> {kept.length === 1 ? "does" : "do"}.
          {told.length > 0 && ` The next task in ${names(told)} is told what changed.`}
        </p>
        {change.contract && (
          <details>
            <summary className="lk">What the projects agreed on</summary>
            <Markdown text={change.contract} />
          </details>
        )}
      </div>
    </div>
  );
}

/** What is left for the user when everything is decided. Lodestone commits nothing by itself. */
function Next({ change, projects }: Around) {
  const approved = changing(change).filter((p) => p.verdict === "approved");
  if (approved.length === 0) return <p className="text-fg2">You took everything out again. No project has the change.</p>;
  return (
    <Section title="What comes next">
      <div className="flex min-w-0 flex-col items-start gap-2 pt-3">
        <p>The work is in the folder of each project, not committed. Look at it there, then commit it and go on.</p>
        <ul className="flex min-w-0 flex-wrap gap-2">
          {approved.map((p) => (
            <li key={p.project_id}>
              <LinkButton to={`/p/${p.project_id}/code`}>{`Code of ${nameIn(projects, p.project_id)}`}</LinkButton>
            </li>
          ))}
        </ul>
      </div>
    </Section>
  );
}

/** On which branch the work is, and the way to another one. */
function OnBranch({ change, projects, branch }: Around & { branch: string | null }) {
  const [isMoving, setMoving] = useState(false);
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-2">
      <Icon name="git" />
      <span className="min-w-0 text-fg2 wrap-anywhere">{branch ? <>The work is on <b dir="ltr">{branch}</b> in every project.</> : "The projects have the work on different branches."}</span>
      <Button onClick={() => setMoving(true)}>Move to another branch</Button>
      {isMoving && <MoveDialog projects={projectsOf(changing(change), projects)} about={change.title} onClose={() => setMoving(false)} />}
    </div>
  );
}

/** The work of all projects under each other, to approve or to roll back. */
export function ReviewView({ change, projects }: Around) {
  const work = useChangeWork(change.id);
  if (!work.data) {
    if (work.isError) return <ErrorState title="Could not load the work" error={work.error} onRetry={() => void work.refetch()} />;
    return <LoadingState as="list" label="Loading the work" rows={8} />;
  }
  return <Review change={change} projects={projects} work={work.data} above={<OldData title="Could not load the work again" query={work} />} />;
}

function Review({ change, projects, work, above }: Around & { work: ChangeWork; above: ReactNode }) {
  const approve = useApproveWork(change.id);
  const { items, outcome, checking } = work;
  const read = useReadDiffs(isFinished(change) ? items.filter(({ task }) => task.commit_sha).map(({ task }) => task.id) : []);
  if (!isFinished(change)) {
    return (
      <p className="text-fg2">
        You can decide when all tasks are over.{" "}
        <Link className="lk" to={{ search: "?step=live" }} replace>
          See how they go
        </Link>
      </p>
    );
  }
  const parts = changing(change);
  const itemOf = (part: ChangePart) => items.find(({ task }) => task.id === part.task?.id);
  const isRead = (part: ChangePart) => read.includes(part.task?.id ?? "");
  const decidable = parts.filter((p) => p.verdict);
  const waiting = parts.filter((p) => p.verdict === "waiting");
  const unread = waiting.filter((p) => !isRead(p));
  // Only what is on the screen: the backend refuses another commit.
  const seen = waiting.map((p): ReviewedWork => ({ project_id: p.project_id, commit: itemOf(p)?.task.commit_sha ?? "" }));
  return (
    <div className="flex min-w-0 flex-col gap-6">
      {above}
      <div className="flex min-w-0 flex-wrap items-start gap-x-4 gap-y-2">
        <div className="min-w-0 flex-1 basis-80">
          <Together changeId={change.id} work={work} projects={projects} />
        </div>
        {waiting.length > 0 && (
          <DecideButton variant="primary" className="ml-auto" busy={approve.isPending} off={unread.length > 0} onDecide={() => approve.mutate(seen)}>
            {waiting.length === decidable.length ? "Approve all" : `Approve the remaining ${waiting.length}`}
          </DecideButton>
        )}
      </div>
      <Failure error={approve.error} />
      {decidable.length > 0 && <OnBranch change={change} projects={projects} branch={work.branch ?? null} />}
      <Mismatch change={change} projects={projects} outcome={outcome} />
      {decidable.length === 0 && <p className="text-fg2">No project has changed files, so there is nothing to approve.</p>}
      {decidable.length > 0 && waiting.length === 0 && <Next change={change} projects={projects} />}
      {waiting.length > 0 && (
        // One line in both cases, so that no button moves away under the pointer when a change arrives.
        <p className="text-fg2">
          {unread.length > 0
            ? `You can approve a change when it is on the screen. Not there yet: ${unread.map((p) => nameIn(projects, p.project_id)).join(", ")}.`
            : `${plural(waiting.length, "project")} to look at. Approving commits nothing: each change stays in the folder of its project.`}
        </p>
      )}
      {parts.map((part) => (
        <Part key={part.project_id} change={change} part={part} item={itemOf(part)} name={nameIn(projects, part.project_id)} checking={checking} isRead={isRead(part)} />
      ))}
    </div>
  );
}
