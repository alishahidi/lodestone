import { useId, useState, type FormEvent } from "react";
import type { Project, ProjectLink, Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input } from "@/components/Field";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { useBoard } from "@/queries/hooks";
import { draftOf, useSaveLink } from "@/queries/links";

/** The tasks of one project, the ones that are not done first. */
function ProjectTasks({ project, filter, chosen, onToggle }: { project: Project; filter: string; chosen: string[]; onToggle: (id: string) => void }) {
  const board = useBoard(project.id);
  const isOver = (t: Task) => t.status === "done" || t.status === "skipped";
  const words = filter.trim().toLowerCase();
  const tasks = (board.data?.tasks ?? [])
    .filter((t) => `${t.key} ${t.title}`.toLowerCase().includes(words))
    .sort((a, b) => Number(isOver(a)) - Number(isOver(b)));
  return (
    <fieldset className="min-w-0">
      <legend className="text-xs text-fg2">{project.name}</legend>
      {board.data ? (
        tasks.length === 0 && <p className="py-2 text-fg2">{words ? "No task has these words." : "No tasks yet."}</p>
      ) : board.isError ? (
        <ErrorState title="Could not load the tasks" error={board.error} onRetry={() => void board.refetch()} />
      ) : (
        <LoadingState label="Loading the tasks" />
      )}
      {tasks.map((task) => (
        <label key={task.id} className="ck min-h-8 min-w-0">
          <input type="checkbox" checked={chosen.includes(task.id)} onChange={() => onToggle(task.id)} />
          <b className="shrink-0">{task.key}</b>
          <span className="min-w-0 flex-1 truncate" title={task.title}>{task.title}</span>
          <StatusLabel status={task.status} />
        </label>
      ))}
    </fieldset>
  );
}

/** Chooses the tasks that touch what a link is about. Mount it only while it is open. */
export function TasksDialog({ workspaceId, projects, link, onClose }: { workspaceId: string; projects: Project[]; link: ProjectLink; onClose: () => void }) {
  const [chosen, setChosen] = useState(() => link.tasks.map((t) => t.id));
  const [filter, setFilter] = useState("");
  const save = useSaveLink(workspaceId);
  const formId = useId();
  const toggle = (id: string) => setChosen((now) => (now.includes(id) ? now.filter((t) => t !== id) : [...now, id]));

  function submit(e: FormEvent) {
    e.preventDefault();
    if (!save.isPending) save.mutate({ id: link.id, draft: { ...draftOf(link), task_ids: chosen } }, { onSuccess: onClose });
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={save.isPending}
      title="Tasks that touch it"
      description={`Choose the tasks that change ${link.title}, or depend on it.`}
      footer={
        <>
          <Button variant="quiet" onClick={onClose} disabled={save.isPending}>Cancel</Button>
          <Button variant="primary" type="submit" form={formId} disabled={save.isPending}>Save</Button>
        </>
      }
    >
      <form id={formId} className="flex min-h-0 flex-col gap-4" onSubmit={submit}>
        <Field label="Find a task" error={save.error ? errorMessage(save.error) : null}>
          {({ id, describedBy }) => <Input id={id} aria-describedby={describedBy} value={filter} placeholder="Its key or words of its title" onChange={(e) => setFilter(e.target.value)} />}
        </Field>
        <div className="scroll flex max-h-72 flex-col gap-4">
          {projects.filter((p) => p.id === link.from_id || p.id === link.to_id).map((p) => (
            <ProjectTasks key={p.id} project={p} filter={filter} chosen={chosen} onToggle={toggle} />
          ))}
        </div>
      </form>
    </Dialog>
  );
}
