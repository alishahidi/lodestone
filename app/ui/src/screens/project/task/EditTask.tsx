import { useState } from "react";
import type { PlannedTask, Project, Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import type { MenuItem } from "@/components/Menu";
import { errorMessage } from "@/lib/errors";
import { emptyTask } from "@/lib/roadmap";
import { useBoard, useBudgetCheck, useDeleteTask, useProject, useSaveTask } from "@/queries/hooks";
import { useTaskEdits } from "@/stores/taskEdits";
import { LimitWarnings } from "../plan/PlanBudget";
import { TaskEditor } from "../plan/TaskEditor";

/** What the budget says about more work than was planned. */
function Budget({ project, more }: { project: Project; more: number }) {
  const check = useBudgetCheck(project.id, [Math.max(0, more)]);
  return more > 0 && check.data ? <LimitWarnings check={check.data} name={project.name} /> : null;
}

const asPlanned = ({ key, title, description, tags, size, scope_paths, context_files, acceptance_criteria, depends_on, token_estimate }: Task): PlannedTask => ({
  id: key, title, description, tags, size, scope_paths, context_files, acceptance_criteria, depends_on, token_estimate,
});

/** Changes a task of an approved plan, or writes a new one into a milestone when there is no `task`. */
function Editor({ projectId, milestoneId, task, onClose }: { projectId: string; milestoneId: string; task?: Task; onClose: () => void }) {
  const project = useProject(projectId).data;
  const all = useBoard(projectId).data?.tasks ?? [];
  const save = useSaveTask(projectId);
  const forget = useTaskEdits((s) => s.write);
  const editKey = task?.id ?? `new-${milestoneId}`;
  return (
    <TaskEditor
      editKey={editKey}
      title={task ? `Change ${task.key}` : "Write a task"}
      start={task ? asPlanned(task) : emptyTask}
      others={all.filter((t) => t.id !== task?.id && (t.status !== "done" || task?.depends_on.includes(t.id))).map((t) => ({ id: t.id, label: `${t.key} ${t.title}` }))}
      error={save.error ? errorMessage(save.error) : null}
      busy={save.isPending}
      onSave={(planned) => save.mutate({ taskId: task?.id ?? null, milestoneId, task: planned }, { onSuccess: () => (forget(editKey, undefined), onClose()) })}
      onClose={onClose}
    >
      {(typed) => project && <Budget project={project} more={typed.token_estimate - (task?.token_estimate ?? 0)} />}
    </TaskEditor>
  );
}

/** Nobody works on it, and it is not over. */
const canEdit = ({ status }: Task) => !["in_progress", "verifying", "paused", "with_you", "done", "skipped"].includes(status);

/** What can be changed about a task. */
export type Edit = "change" | "delete";

/** The entries of a menu that change or delete a task. None while somebody works on it, and when it is over. */
export function edits(task: Task, onOpen: (what: Edit) => void): MenuItem[] {
  if (!canEdit(task) || !task.milestone_id) return [];
  const isNew = ["todo", "ready", "blocked"].includes(task.status) && task.attempts === 0;
  const items: MenuItem[] = [{ label: "Change", note: "Its words, size and files", icon: "edit", onSelect: () => onOpen("change") }];
  if (isNew) items.push({ label: "Delete", icon: "trash", danger: true, onSelect: () => onOpen("delete") });
  return items;
}

/** The editor of a task, or the question whether it may go. */
export function EditDialog({ task, about, onClose, onGone }: { task: Task; about: Edit; onClose: () => void; onGone: () => void }) {
  const remove = useDeleteTask(task.project_id);
  if (about === "change") return task.milestone_id && <Editor projectId={task.project_id} milestoneId={task.milestone_id} task={task} onClose={onClose} />;
  return (
    <Dialog
      open
      busy={remove.isPending}
      onOpenChange={(is) => !is && onClose()}
      title={`Delete ${task.key}?`}
      description="It goes out of the plan. Nobody has worked on it yet."
      footer={
        <>
          <Button variant="quiet" disabled={remove.isPending} onClick={onClose}>Keep it</Button>
          <Button variant="danger" busy={remove.isPending} onClick={() => remove.mutate(task.id, { onSuccess: onGone })}>Delete it now</Button>
        </>
      }
    >
      {remove.error && <p role="alert" className="text-failed">{errorMessage(remove.error)}</p>}
    </Dialog>
  );
}

/** Writes a task by hand into a milestone of an approved plan. */
export function AddTask({ projectId, milestoneId }: { projectId: string; milestoneId: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant="quiet" onClick={() => setOpen(true)}>
        Add a task
      </Button>
      {open && <Editor projectId={projectId} milestoneId={milestoneId} onClose={() => setOpen(false)} />}
    </>
  );
}
