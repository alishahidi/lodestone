import { useState } from "react";
import { Link } from "react-router";
import type { BranchRow, GitNow, Project } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { OutLink } from "@/components/OutLink";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { branchState } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { markPlace } from "@/lib/markPage";
import { isOver, taskPath } from "@/lib/tasks";
import { useCheckPull, useDeleteBranch, useMoveBranch } from "@/queries/branches";
import { usePush, useUndoMerge } from "@/queries/git";
import { FinishBranch } from "../project/branches/FinishBranch";
import { useTrustFirst } from "../project/plan/useTrustFirst";
import { RenameBranch } from "./BranchDialogs";

/** So many tasks are seen at once; the others after a click. */
const SHOWN = 5;

function PullRequest({ projectId, row }: { projectId: string; row: BranchRow }) {
  const check = useCheckPull(projectId);
  if (!row.pr_url) return null;
  return (
    <div className="flex min-w-0 flex-col items-start gap-1">
      <OutLink href={row.pr_url}>{row.pr_url}</OutLink>
      <Button variant="quiet" aria-label={`Check the pull request of ${row.name}`} busy={check.isPending} onClick={() => check.mutate(row.name)}>Check it now</Button>
      {check.isError && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(check.error)}</span>}
    </div>
  );
}

function Tasks({ projectId, row }: { projectId: string; row: BranchRow }) {
  const [isAll, setAll] = useState(false);
  if (row.tasks.length === 0) return null;
  return (
    <section className="flex min-w-0 flex-col gap-1">
      <h3 className="text-xs text-fg2">Tasks on it</h3>
      <ul className="flex min-w-0 flex-col gap-1" aria-label={`Tasks on ${row.name}`}>
        {(isAll ? row.tasks : row.tasks.slice(0, SHOWN)).map((t) => (
          <li key={t.id} className="flex min-w-0 flex-wrap items-center gap-x-2">
            <StatusLabel status={t.status} />
            <Link className="inline-flex min-h-6 items-center" to={taskPath({ id: t.id, project_id: projectId })}>{t.key}</Link>
            <span dir="auto" className="min-w-0 wrap-anywhere">{t.title}</span>
          </li>
        ))}
      </ul>
      {row.tasks.length > SHOWN && (
        <Button variant="quiet" className="self-start" aria-expanded={isAll} aria-label={`${isAll ? "Show fewer" : "Show all"} tasks on ${row.name}`} onClick={() => setAll(!isAll)}>
          {isAll ? "Show fewer" : `Show all ${row.tasks.length} tasks`}
        </Button>
      )}
    </section>
  );
}

/** How a branch stands, in whole sentences. */
export function standingOf(row: BranchRow, remote: string | null | undefined): string {
  const all: string[] = [];
  if (row.is_remote) all.push(`Only ${remote ?? "the remote"} has it. It comes to this computer when you switch to it or merge it.`);
  if (row.base && row.ahead != null) {
    all.push(row.ahead ? `${plural(row.ahead, "commit")} ahead of ${row.base}.` : `Nothing that ${row.base} does not have.`);
    if (row.behind) all.push(`${plural(row.behind, "commit")} of ${row.base} ${row.behind === 1 ? "is" : "are"} missing here.`);
  }
  if (remote && !row.is_remote) {
    if (row.unpushed == null) all.push("Not pushed yet.");
    else all.push(row.unpushed ? `${plural(row.unpushed, "commit")} not pushed.` : row.incoming ? "" : "Pushed.");
    if (row.incoming) all.push(`${remote} has ${plural(row.incoming, "newer commit")}.`);
  }
  return all.filter(Boolean).join(" ");
}

/** One branch: how it stands, and everything that can be done with it. */
export function BranchDetails({ project, row, now, onNew, onMerge, onChoose }: {
  project: Project;
  row: BranchRow;
  now: GitNow | undefined;
  onNew: () => void;
  onMerge: (from: string, into: string) => void;
  onChoose: (name: string) => void;
}) {
  const { id } = project;
  const { name } = row;
  const remove = useDeleteBranch(id);
  const move = useMoveBranch();
  const push = usePush(id);
  const undo = useUndoMerge(id);
  const { withTrust, dialog } = useTrustFirst(project);
  const [isRenaming, setRenaming] = useState(false);
  const here = now?.branch;
  const target = row.is_current ? now?.target?.value : undefined;
  const state = branchState(row);
  const hasNew = Boolean(row.ahead) && !row.is_merged;
  const isWork = row.tasks.length > 0;
  const canDelete = row.is_ours && !row.is_current && row.tasks.every(isOver);
  const removeIt = () => {
    const isStill = markPlace();
    // Not `onSuccess`: the list is read again first, and these details are gone by then, with what they would have called.
    remove.mutateAsync(name).then(() => here && isStill() && onChoose(here), () => undefined);
  };
  const canPush = Boolean(now?.remote) && !row.is_remote && (row.unpushed == null || row.unpushed > 0) && !row.incoming;
  const error = move.error ?? push.error ?? undo.error ?? remove.error;
  const run = () => withTrust(() => push.mutate(name));
  return (
    <div className="scroll flex flex-1 flex-col gap-4 p-4">
      <div className="flex min-w-0 flex-col gap-1">
        <div className="flex min-w-0 items-start gap-2">
          <h2 dir="ltr" className="min-w-0 flex-1 text-base font-bold wrap-anywhere">{name}</h2>
          <CopyButton iconOnly text={name} what={`the name ${name}`} />
        </div>
        <p className="flex min-w-0 flex-wrap items-center gap-x-3">
          {(row.is_ours || isWork) && <StatusLabel status={state.status}>{state.word}</StatusLabel>}
          {row.is_current && <span className="text-fg2">You are here</span>}
          {row.is_shared && <span className="text-fg2">Your team shares it</span>}
        </p>
        <p className="text-fg2 wrap-anywhere">{standingOf(row, now?.remote)}</p>
      </div>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        {!row.is_current && (
          <Button variant="primary" busy={move.isPending} title="Your folder switches to it. What is not committed comes along." onClick={() => withTrust(() => move.mutate({ projectIds: [id], name }))}>Switch to it</Button>
        )}
        {canPush && (row.is_shared ? <SureButton sure={`Push ${name} now`} busy={push.isPending} onConfirm={run}>{`Push ${name}`}</SureButton> : <Button variant={row.is_current ? "primary" : "default"} busy={push.isPending} onClick={run}>Push</Button>)}
        {target && target !== name && (now?.behind ?? 0) > 0 && <Button onClick={() => onMerge(target, name)}>{`Bring in ${target}`}</Button>}
        {!row.is_current && here && !(hasNew && !row.is_shared && row.base === here) && <Button onClick={() => onMerge(name, here)}>{`Merge into ${here}`}</Button>}
        {hasNew && row.base && !row.is_shared && (
          <>
            <FinishBranch projectId={id} name={name} base={row.base} finish="merge" />
            <FinishBranch projectId={id} name={name} base={row.base} finish="pull_request" />
          </>
        )}
        {row.is_current && !hasNew && target && !now?.pr_url && (now?.ahead ?? 0) > 0 && !row.is_shared && <FinishBranch projectId={id} name={name} base={target} finish="pull_request" />}
        {row.undoable_merge && (
          <SureButton sure="Go back to before the merge" busy={undo.isPending} onConfirm={() => undo.mutate({ commit: row.undoable_merge!, name })}>Undo the last merge</SureButton>
        )}
      </div>
      {error && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(error)}</p>}
      <PullRequest projectId={id} row={row} />
      <Tasks projectId={id} row={row} />
      <section className="flex min-w-0 flex-col gap-1">
        <h3 className="text-xs text-fg2">More</h3>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Button variant="quiet" onClick={onNew}>New branch from here</Button>
          {!row.is_shared && !row.is_remote && !isWork && <Button variant="quiet" onClick={() => setRenaming(true)}>Rename</Button>}
          {canDelete && (
            <SureButton label={`Delete ${name}`} sure={hasNew ? "Not merged. Delete anyway" : "Delete it now"} busy={remove.isPending} onConfirm={removeIt}>Delete</SureButton>
          )}
        </div>
      </section>
      {row.is_current && (
        <section className="flex min-w-0 flex-col items-start gap-1">
          <h3 className="text-xs text-fg2">In your folder</h3>
          <LinkButton to={`/p/${id}/code`}>{now?.changed ? `${plural(now.changed, "file")} not committed` : "Everything is committed"}</LinkButton>
        </section>
      )}
      <p className="text-xs text-fg2">Pull one branch onto another to merge it. You see what happens before anything does.</p>
      {dialog}
      {isRenaming && <RenameBranch projectId={id} name={name} isPushed={row.unpushed != null} onClose={() => setRenaming(false)} onDone={(to) => (setRenaming(false), onChoose(to))} />}
    </div>
  );
}
