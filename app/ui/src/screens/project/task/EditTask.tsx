import { useState, type ReactNode } from "react";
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

/** Changes or deletes a task while nobody works on it: entries for its menu, and what they open. */
export function useEditTask(task: Task, onGone: () => void): { items: MenuItem[]; isBusy: boolean; parts: ReactNode } {
  const [open, setOpen] = useState<"change" | "delete" | null>(null);
  const remove = useDeleteTask(task.project_id);
  const close = () => setOpen(null);
  if (!canEdit(task) || !task.milestone_id) return { items: [], isBusy: false, parts: null };
  const isNew = ["todo", "ready", "blocked"].includes(task.status) && task.attempts === 0;
  const items: MenuItem[] = [{ label: "Change", note: "Its words, size and files", icon: "edit", onSelect: () => setOpen("change") }];
  if (isNew) items.push({ label: "Delete", icon: "trash", danger: true, onSelect: () => setOpen("delete") });
  const parts = (
    <>
      {open === "change" && <Editor projectId={task.project_id} milestoneId={task.milestone_id} task={task} onClose={close} />}
      {open === "delete" && (
        <Dialog
          open
          busy={remove.isPending}
          onOpenChange={(is) => !is && close()}
          title={`Delete ${task.key}?`}
          description="It goes out of the plan. Nobody has worked on it yet."
          footer={
            <>
              <Button variant="quiet" disabled={remove.isPending} onClick={close}>Keep it</Button>
              <Button variant="danger" busy={remove.isPending} onClick={() => remove.mutate(task.id, { onSuccess: onGone })}>Delete it now</Button>
            </>
          }
        >
          {remove.error && <p role="alert" className="text-failed">{errorMessage(remove.error)}</p>}
        </Dialog>
      )}
    </>
  );
  return { items, isBusy: remove.isPending, parts };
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
