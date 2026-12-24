import { useEffect, useState } from "react";
import type { BranchChoice, BranchOption, Finish, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Input, Select } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { finishes, finishWords } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useBranchIdea, useNameBranch } from "@/queries/branches";
import { useBranches } from "@/stores/branches";

/** A new branch is one of the choices, and no branch can have this name. */
const NEW = " new";

const optionText = ({ name, tasks }: BranchOption) => (tasks > 0 ? `${name}, with ${plural(tasks, "task")}` : name);

function Fields({ project, request, choice, options }: { project: Project; request: string; choice: BranchChoice; options: BranchOption[] }) {
  const choose = useBranches((s) => s.choose);
  const ask = useNameBranch(project.id);
  const isNamed = useBranches((s) => s.named[project.id] ?? false);
  const write = (change: Partial<BranchChoice>) => choose(project.id, { ...choice, ...change }, isNamed || change.name !== undefined);
  const usable = options.filter((o) => !o.why_not);
  const known = options.some((o) => o.name === choice.base) ? options : [{ name: choice.base, tasks: 0, why_not: null }, ...options];
  return (
    <div className="flex min-w-0 flex-col gap-3 rounded border border-line p-3">
      <Field label="Work on" hint="Work that goes on in a branch sees what was done there before. You merge it once, at the end.">
        {({ id, describedBy }) => (
          <Select
            id={id}
            aria-describedby={describedBy}
            value={choice.is_new ? NEW : choice.name}
            onChange={(e) => (e.target.value === NEW ? choose(project.id, undefined) : write({ name: e.target.value, is_new: false }))}
          >
            <option value={NEW}>A new branch</option>
            {!choice.is_new && !usable.some((o) => o.name === choice.name) && <option>{choice.name}</option>}
            {usable.map((o) => (
              <option key={o.name} value={o.name}>
                {optionText(o)}
              </option>
            ))}
          </Select>
        )}
      </Field>
      {choice.is_new && (
        <>
          <Field label="Name of the branch" error={ask.isError ? errorMessage(ask.error) : null}>
            {({ id, describedBy, invalid }) => (
              <div className="flex flex-wrap gap-2">
                <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} className="flex-1 basis-60" dir="ltr" value={choice.name} spellCheck={false} autoComplete="off" onChange={(e) => write({ name: e.target.value })} />
                <Button aria-disabled={ask.isPending} title="It follows your rules in Settings, and uses a few tokens." onClick={() => !ask.isPending && ask.mutate(request, { onSuccess: (name) => write({ name }) })}>
                  {ask.isPending ? "Asking" : "Let Claude Code name it"}
                </Button>
              </div>
            )}
          </Field>
          <Field label="Start from">
            {({ id }) => (
              <Select id={id} value={choice.base} onChange={(e) => write({ base: e.target.value })}>
                {known.map((o) => (
                  <option key={o.name}>{o.name}</option>
                ))}
              </Select>
            )}
          </Field>
        </>
      )}
      <Field label="When it is finished" hint="Nothing of this happens before you click.">
        {({ id, describedBy }) => (
          <Select id={id} aria-describedby={describedBy} value={choice.finish} onChange={(e) => write({ finish: e.target.value as Finish })}>
            {finishes.map((f) => (
              <option key={f} value={f}>
                {finishWords[f]}
              </option>
            ))}
          </Select>
        )}
      </Field>
    </div>
  );
}

/** Says on which branch the next work goes, and lets the user change it. Without a change Lodestone does it by the settings. */
export function BranchPicker({ project, request }: { project: Project; request: string }) {
  const idea = useBranchIdea(project.id, request);
  const chosen = useBranches((s) => s.chosen[project.id]);
  const isNamed = useBranches((s) => s.named[project.id] ?? false);
  const choose = useBranches((s) => s.choose);
  const [isOpen, setOpen] = useState(false);
  const name = idea.data?.choice.name;
  // The user changed where it starts or ends, and goes on writing the request.
  useEffect(() => {
    if (name && chosen?.is_new && !isNamed && chosen.name !== name) choose(project.id, { ...chosen, name });
  }, [name, chosen, isNamed, choose, project.id]);
  if (idea.isError) return <p className="text-xs text-fg2 wrap-anywhere">Lodestone cannot see the branches. {errorMessage(idea.error)}</p>;
  if (!idea.data) return null;
  const choice = chosen ?? idea.data.choice;
  return (
    <div className="flex min-w-0 basis-full flex-col gap-2">
      <div className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
        <Icon name="git" />
        <span className="min-w-0 wrap-anywhere">
          {choice.is_new ? "New branch " : "Goes on in "}
          <code>{choice.name}</code>
          {choice.is_new && (
            <>
              {" from "}
              <code>{choice.base}</code>
            </>
          )}
        </span>
        <Button variant="quiet" aria-expanded={isOpen} aria-label={isOpen ? "Close the branch" : "Change the branch"} onClick={() => setOpen(!isOpen)}>
          {isOpen ? "Close" : "Change"}
        </Button>
      </div>
      {isOpen && <Fields project={project} request={request} choice={choice} options={idea.data.options} />}
    </div>
  );
}
