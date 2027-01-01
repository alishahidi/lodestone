import { useState, type FormEvent } from "react";
import type { Finish, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { ErrorState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Select, worded } from "@/components/Select";
import { branchOptions, finishWords } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { useBranchIdea, useCreateBranch, useRenameBranch } from "@/queries/branches";

/** Makes a branch before there is work for it. */
export function NewBranch({ project, from, onClose }: { project: Project; /** The branch that it starts from, unless the user takes another one. */ from?: string; onClose: () => void }) {
  const idea = useBranchIdea(project.id, "");
  const create = useCreateBranch(project.id);
  const [typed, setTyped] = useState<{ name: string; base?: string; finish?: Finish }>({ name: "", base: from });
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
            <Select id={id} value={base} find="Find a branch" options={branchOptions([...(from ? [from] : []), ...(idea.data?.options ?? []).map((o) => o.name)])} onChange={(base) => setTyped({ ...typed, base })} />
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

/** Gives a branch another name on this computer. */
export function RenameBranch({ projectId, name, isPushed, onDone, onClose }: { projectId: string; name: string; isPushed: boolean; onDone: (name: string) => void; onClose: () => void }) {
  const rename = useRenameBranch(projectId);
  const [to, setTo] = useState(name);
  const cannot = !to.trim() || to.trim() === name;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!cannot) rename.mutate({ name, to: to.trim() }, { onSuccess: () => onDone(to.trim()) });
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={rename.isPending}
      title={`Rename ${name}`}
      description={isPushed ? "Only on this computer. The remote keeps the old name, and the next push makes the new one there." : "Only on this computer."}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" type="submit" form="rename-branch" busy={rename.isPending} aria-disabled={cannot} why={cannot && "Write another name first"}>Rename</Button>
        </>
      }
    >
      <form id="rename-branch" onSubmit={submit}>
        <Field label="Name" error={rename.isError ? errorMessage(rename.error) : null}>
          {({ id, describedBy, invalid }) => <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} dir="ltr" spellCheck={false} autoComplete="off" value={to} onChange={(e) => setTo(e.target.value)} />}
        </Field>
      </form>
    </Dialog>
  );
}
