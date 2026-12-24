import { useState, type FormEvent } from "react";
import { Link } from "react-router";
import type { BranchRow, Finish, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { Dialog } from "@/components/Dialog";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Select, worded } from "@/components/Select";
import { Icon } from "@/components/Icon";
import { OutLink } from "@/components/OutLink";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { branchOptions, branchState, finishWords } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { formatRelative, plural } from "@/lib/format";
import { isOver, taskPath } from "@/lib/tasks";
import { useBranchIdea, useBranchList, useCheckPull, useCreateBranch, useDeleteBranch } from "@/queries/branches";
import { MergeDialog } from "../git/MergeDialog";
import { FinishBranch } from "./FinishBranch";

function Standing({ row }: { row: BranchRow }) {
  if (!row.base || row.ahead == null) return null;
  const behind = row.behind ? `, ${row.behind} behind` : "";
  return (
    <span>
      {plural(row.ahead, "commit")} ahead{behind} of <code>{row.base}</code>
    </span>
  );
}

function PullRequest({ projectId, row }: { projectId: string; row: BranchRow }) {
  const check = useCheckPull(projectId);
  if (!row.pr_url) return null;
  return (
    <p className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
      <OutLink href={row.pr_url}>{row.pr_url}</OutLink>
      <Button variant="quiet" aria-label={`Check the pull request of ${row.name}`} busy={check.isPending} onClick={() => check.mutate(row.name)}>
        Check it now
      </Button>
      {check.isError && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(check.error)}</span>}
    </p>
  );
}

/** So many tasks are seen at once; the others after a click. */
const SHOWN = 5;

function Branch({ projectId, row }: { projectId: string; row: BranchRow }) {
  const remove = useDeleteBranch(projectId);
  const [isAll, setAll] = useState(false);
  const state = branchState(row);
  const hasNew = Boolean(row.ahead) && !row.is_merged;
  const canDelete = row.is_ours && !row.is_current && row.tasks.every(isOver);
  return (
    <li className="li flex-wrap items-start!" aria-label={row.name}>
      <div className="flex min-w-60 flex-1 flex-col gap-1">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <StatusLabel status={state.status}>{state.word}</StatusLabel>
          <code className="font-bold wrap-anywhere">{row.name}</code>
          <CopyButton iconOnly text={row.name} what={`the name ${row.name}`} />
          {row.is_current && <span className="text-xs text-fg2">checked out in your folder</span>}
        </div>
        <p className="flex min-w-0 flex-wrap gap-x-4 text-xs text-fg2">
          <Standing row={row} />
          <span>{formatRelative(row.changed_at)}</span>
        </p>
        {row.tasks.length > 0 && (
          <ul className="flex min-w-0 flex-col gap-1" aria-label={`Tasks on ${row.name}`}>
            {(isAll ? row.tasks : row.tasks.slice(0, SHOWN)).map((t) => (
              <li key={t.id} className="flex min-w-0 flex-wrap items-center gap-2">
                <StatusLabel status={t.status} />
                <Link className="inline-flex min-h-6 items-center" to={taskPath({ id: t.id, project_id: projectId })}>{t.key}</Link>
                <span dir="auto" className="min-w-0 wrap-anywhere">{t.title}</span>
              </li>
            ))}
          </ul>
        )}
        {row.tasks.length > SHOWN && (
          <Button variant="quiet" className="self-start" aria-expanded={isAll} aria-label={`${isAll ? "Show fewer" : "Show all"} tasks on ${row.name}`} onClick={() => setAll(!isAll)}>
            {isAll ? "Show fewer" : `Show all ${row.tasks.length} tasks`}
          </Button>
        )}
        <PullRequest projectId={projectId} row={row} />
        {remove.isError && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(remove.error)}</p>}
      </div>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        {hasNew && row.base && !row.is_shared && (
          <>
            <FinishBranch projectId={projectId} name={row.name} base={row.base} finish="merge" />
            <FinishBranch projectId={projectId} name={row.name} base={row.base} finish="pull_request" />
          </>
        )}
        {canDelete && (
          <SureButton label={`Delete ${row.name}`} sure={hasNew ? "Not merged. Delete anyway" : "Delete it now"} busy={remove.isPending} onConfirm={() => remove.mutate(row.name)}>
            Delete
          </SureButton>
        )}
      </div>
    </li>
  );
}

/** Makes a branch before there is work for it. */
function NewBranch({ project, onClose }: { project: Project; onClose: () => void }) {
  const idea = useBranchIdea(project.id, "");
  const create = useCreateBranch(project.id);
  const [typed, setTyped] = useState<{ name: string; base?: string; finish?: Finish }>({ name: "" });
  const base = typed.base ?? idea.data?.choice.base ?? "";
  const finish = typed.finish ?? idea.data?.choice.finish ?? "merge";
  const [isWaiting, setWaiting] = useState(false);
  const cannot = !typed.name.trim();
  const isBusy = create.isPending || isWaiting;
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (cannot || isBusy) return;
    // A fast user is done before the branches are read. The Enter counts, and the branch is made right after.
    setWaiting(true);
    const read = idea.data ?? (await idea.refetch({ cancelRefetch: false })).data;
    setWaiting(false);
    const from = typed.base ?? read?.choice.base;
    if (from) create.mutate({ name: typed.name.trim(), base: from, finish: typed.finish ?? read?.choice.finish ?? "merge" }, { onSuccess: onClose });
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={create.isPending}
      title="New branch"
      description="It is only made, not checked out. Choose it under a request, and several requests can share it."
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" type="submit" form="new-branch" busy={isBusy} aria-disabled={cannot} why={cannot && "Write a name first"}>
            Create branch
          </Button>
        </>
      }
    >
      <form id="new-branch" className="flex min-w-0 flex-col gap-3" onSubmit={(e) => void submit(e)}>
        {idea.isError && <ErrorState title="Could not read the branches" error={idea.error} onRetry={() => void idea.refetch()} />}
        <Field label="Name" error={create.isError ? errorMessage(create.error) : null}>
          {({ id, describedBy, invalid }) => (
            <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} dir="ltr" value={typed.name} placeholder="feat/count-words" spellCheck={false} autoComplete="off" onChange={(e) => setTyped({ ...typed, name: e.target.value })} />
          )}
        </Field>
        <Field label="Start from">
          {({ id }) => (
            <Select id={id} value={base} find="Find a branch" options={branchOptions((idea.data?.options ?? []).map((o) => o.name))} onChange={(base) => setTyped({ ...typed, base })} />
          )}
        </Field>
        <Field label="When it is finished">
          {({ id }) => (
            <Select id={id} value={finish} options={worded(finishWords)} onChange={(finish) => setTyped({ ...typed, finish })} />
          )}
        </Field>
      </form>
    </Dialog>
  );
}

/** Every branch of the project: whose work is on it, how it stands, and what can be done with it. */
export function Branches({ project }: { project: Project }) {
  const list = useBranchList(project.id);
  const [isNew, setNew] = useState(false);
  const [isMerge, setMerge] = useState(false);
  if (list.isError && !list.data) return <ErrorState title="Could not read the branches" error={list.error} onRetry={() => void list.refetch()} />;
  if (!list.data) return <LoadingState as="list" label="Reading the branches" rows={5} />;
  const isWork = (r: BranchRow) => r.is_ours || r.tasks.length > 0;
  const work = list.data.filter(isWork);
  const others = list.data.filter((r) => !isWork(r));
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-wrap items-center gap-4">
        <p className="min-w-0 flex-1 basis-60 text-fg2">Work comes into your folder, on the branch that is checked out or that you choose. Lodestone commits, merges, pushes and deletes only when you click.</p>
        <Button onClick={() => setMerge(true)}>Merge branches</Button>
        <Button onClick={() => setNew(true)}>
          <Icon name="plus" />
          New branch
        </Button>
      </div>
      <Section title="With work of Lodestone" note={work.length || undefined}>
        {work.length === 0 ? (
          <EmptyState text="No work yet. The branch of each request shows here." />
        ) : (
          <ul>
            {work.map((r) => (
              <Branch key={r.name} projectId={project.id} row={r} />
            ))}
          </ul>
        )}
      </Section>
      {others.length > 0 && (
        <Section title="Your other branches" note={others.length}>
          <ul>
            {others.map((r) => (
              <Branch key={r.name} projectId={project.id} row={r} />
            ))}
          </ul>
        </Section>
      )}
      {isMerge && <MergeDialog project={project} onClose={() => setMerge(false)} />}
      {isNew && <NewBranch project={project} onClose={() => setNew(false)} />}
    </div>
  );
}
