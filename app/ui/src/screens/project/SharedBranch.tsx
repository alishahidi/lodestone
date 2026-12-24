import type { Project } from "@/bindings";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { Select } from "@/components/Select";
import { branchOptions } from "@/lib/branches";
import { useBranchIdeas } from "@/queries/branches";
import type { BranchForAll } from "@/stores/branches";

/** No branch can have these names. */
const [HERE, NEW] = [" here", " new"];

/** The name that all these projects get. `null` means the branch that is checked out in each. */
export function useSharedBranch(projects: Project[], request: string, chosen: BranchForAll | undefined) {
  const ideas = useBranchIdeas(projects.map((p) => p.id), request);
  const suggested = ideas.find((i) => i.data)?.data?.new.name ?? "";
  return { ideas, name: !chosen ? null : (chosen.name ?? suggested).trim() };
}

/** Chooses one branch for several projects, and says what that means in each. */
export function SharedBranch({ projects, shared, chosen, onChoose, isMove = false }: {
  projects: Project[];
  shared: ReturnType<typeof useSharedBranch>;
  chosen: BranchForAll | undefined;
  onChoose: (chosen: BranchForAll | undefined) => void;
  /** The work is there already, and goes to another branch. */
  isMove?: boolean;
}) {
  const { ideas, name } = shared;
  const failed = ideas.find((i) => i.isError && !i.data);
  if (failed) return <ErrorState title="Could not read the branches" error={failed.error} onRetry={() => void failed.refetch()} />;
  if (ideas.some((i) => !i.data)) return <LoadingState as="list" label="Reading the branches" rows={projects.length} />;
  const all = ideas.map((i) => i.data!);
  const hereIn = (n: number) => (all[n]!.choice.is_new ? null : all[n]!.choice.name);
  const names = all.flatMap((idea) => idea.options.filter((o) => !o.why_not).map((o) => o.name));
  const free = isMove ? names.filter((n) => all.some((_, i) => hereIn(i) !== n)) : names;
  const what = (n: number) => {
    const here = hereIn(n);
    if (name === null) return here ?? "no branch is checked out";
    if (here === name) return "you are here";
    if (all[n]!.options.some((o) => o.name === name)) return "is there, your folder switches to it";
    return `new, from ${isMove ? (here ?? "where you are") : all[n]!.new.base}`;
  };
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <Field label={isMove ? "Move it to" : "Work on"}>
        {({ id }) => (
          <Select
            id={id}
            find="Find a branch"
            value={!chosen ? HERE : chosen.isNew ? NEW : (chosen.name ?? NEW)}
            options={[...(isMove ? [] : [{ value: HERE, label: "What is checked out now" }]), { value: NEW, label: "A new branch" }, ...branchOptions(free)]}
            onChange={(to) => onChoose(to === HERE ? undefined : to === NEW ? { isNew: true } : { isNew: false, name: to })}
          />
        )}
      </Field>
      {chosen?.isNew && (
        <Field label="Name of the branch">
          {({ id }) => <Input id={id} dir="ltr" value={chosen.name ?? name ?? ""} spellCheck={false} autoComplete="off" onChange={(e) => onChoose({ isNew: true, name: e.target.value })} />}
        </Field>
      )}
      <ul aria-label="The branch in each project" className="flex min-w-0 flex-col gap-1 text-xs text-fg2">
        {projects.map((p, n) => (
          <li key={p.id} className="wrap-anywhere">
            <b>{p.name}</b>: {what(n)}
          </li>
        ))}
      </ul>
    </div>
  );
}
