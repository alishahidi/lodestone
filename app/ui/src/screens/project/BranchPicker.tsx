import { useEffect } from "react";
import type { BranchChoice, BranchIdea, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Skeleton } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Select } from "@/components/Select";
import { Working } from "@/components/Working";
import { branchOptions } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { useLate } from "@/lib/useLate";
import { useBranchIdea, useNameBranch } from "@/queries/branches";
import { useShared } from "@/queries/git";
import { useBranches } from "@/stores/branches";

/** A new branch is one of the choices, and no branch can have this name. */
const NEW = " new";

/** The branch that is checked out in the folder. */
const hereIn = ({ choice }: BranchIdea) => (choice.is_new ? null : choice.name);

/** For which branch the next work is: what the user chose, or the one in their folder. */
function useChoice(project: Project, request: string) {
  const idea = useBranchIdea(project.id, request);
  const chosen = useBranches((s) => s.chosen[project.id]);
  const isNamed = useBranches((s) => s.named[project.id] ?? false);
  const choose = useBranches((s) => s.choose);
  return { idea, chosen, isNamed, choose: (choice: BranchChoice | undefined, named?: boolean) => choose(project.id, choice, named), choice: chosen ?? idea.data?.choice };
}

/** Chooses the branch for the next work, above the box of the request. */
export function BranchPicker({ project, request }: { project: Project; request: string }) {
  const { idea, chosen, isNamed, choose, choice } = useChoice(project, request);
  const shared = useShared(project.id);
  const isLate = useLate(idea.isPending);
  const name = idea.data?.new.name;
  const write = useBranches((s) => s.choose);
  // The user wants a new branch, and goes on writing the request.
  useEffect(() => {
    if (name && chosen?.is_new && !isNamed && chosen.name !== name) write(project.id, { ...chosen, name });
  }, [name, chosen, isNamed, write, project.id]);
  if (idea.isError) return <p className="min-w-0 px-2 text-xs text-fg2 wrap-anywhere">Lodestone cannot see the branches. {errorMessage(idea.error)}</p>;
  if (!idea.data || !choice) return <span className="flex h-8 items-center px-2">{isLate && <Skeleton width="180px" height={16} />}</span>;
  const { options, new: fresh } = idea.data;
  const here = hereIn(idea.data);
  const usable = options.filter((o) => !o.why_not).map((o) => o.name);
  const names = [...(here ? [here] : []), ...(choice.is_new ? [] : [choice.name]), ...usable];
  const workOn = (to: string) => {
    if (to === here) choose(undefined);
    else if (to === NEW) choose(fresh);
    else choose({ ...fresh, name: to, base: to, is_new: false });
  };
  const switches = !choice.is_new && choice.name !== here;
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-1 text-fg2">
      <span className="sr-only">Work on</span>
      <Select
        look="plain"
        icon="git"
        className="w-auto! max-w-72 font-bold"
        aria-label="Work on"
        title="Finished work comes into your folder on this branch. Nothing is committed before you do it."
        find="Find a branch"
        value={choice.is_new ? NEW : choice.name}
        options={[{ value: NEW, label: "A new branch" }, ...branchOptions(names, { here, shared, tasks: Object.fromEntries(options.map((o) => [o.name, o.tasks])), remote: options.filter((o) => o.is_remote).map((o) => o.name) })]}
        onChange={workOn}
      />
      {switches && <span className="text-xs">For changes, your folder switches to it</span>}
    </span>
  );
}

/** The name of a new branch and where it starts. Nothing when the work goes on an old one. */
export function NewBranchFields({ project, request }: { project: Project; request: string }) {
  const { idea, isNamed, choose, choice } = useChoice(project, request);
  const shared = useShared(project.id);
  const ask = useNameBranch(project.id);
  if (!choice?.is_new || !idea.data) return null;
  const write = (change: Partial<BranchChoice>) => choose({ ...choice, ...change }, isNamed || change.name !== undefined);
  return (
    <div className="flex min-w-0 basis-full flex-wrap items-start gap-3 border-t border-line p-2 pt-3">
      <div className="min-w-0 flex-1 basis-60">
        <Field label="Name of the branch" error={ask.isError ? errorMessage(ask.error) : null}>
          {({ id, describedBy, invalid }) => (
            <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} dir="ltr" value={choice.name} spellCheck={false} autoComplete="off" onChange={(e) => write({ name: e.target.value })} />
          )}
        </Field>
      </div>
      <div className="w-48 min-w-0">
        <Field label="Start from">
          {({ id }) => (
            <Select id={id} find="Find a branch" value={choice.base} options={branchOptions([choice.base, ...idea.data.options.map((o) => o.name)], { here: hereIn(idea.data), shared })} onChange={(base) => write({ base })} />
          )}
        </Field>
      </div>
      <div className="flex min-w-0 basis-full flex-wrap items-center gap-2">
        <Button variant="quiet" busy={ask.isPending} title="It follows your rules in Settings, and uses a few tokens." onClick={() => ask.mutate(request, { onSuccess: (name) => write({ name }) })}>
          Let Claude Code name it
        </Button>
        <Working of={ask}>looks for a name</Working>
      </div>
    </div>
  );
}
