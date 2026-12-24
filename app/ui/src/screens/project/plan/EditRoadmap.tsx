import { useState } from "react";
import type { PlanDraft, PlannedTask, Roadmap } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { movedTask, newTask, withoutTask, withTask } from "@/lib/roadmap";
import { useSaveRoadmap } from "@/queries/hooks";
import { useTaskEdits } from "@/stores/taskEdits";
import { RoadmapView } from "./RoadmapView";
import { TaskEditor } from "./TaskEditor";

/** The tasks of a plan that waits for approval. The user can change, add, move and delete them. */
export function EditRoadmap({ draft, roadmap, version, open }: { draft: PlanDraft; roadmap: Roadmap; version: number; open: boolean }) {
  const save = useSaveRoadmap(draft.project_id);
  const forget = useTaskEdits((s) => s.write);
  const [editing, setEditing] = useState<{ task: PlannedTask; milestone: number; isNew: boolean } | null>(null);
  const put = (next: Roadmap, done?: () => void) => save.mutate({ roadmap: next, version }, { onSuccess: done });
  const edit = (next: typeof editing) => {
    save.reset();
    setEditing(next);
  };
  const editKey = editing && `${draft.project_id}-${editing.isNew ? `new-${editing.milestone}` : `${editing.task.id}-${editing.task.title}`}`;
  return (
    <>
      <RoadmapView
        roadmap={roadmap}
        open={open}
        edit={{
          busy: save.isPending,
          onEdit: (task, milestone) => edit({ task, milestone, isNew: false }),
          onAdd: (milestone) => edit({ task: newTask(roadmap), milestone, isNew: true }),
          onMove: (task, by) => put(movedTask(roadmap, task.id, by)),
          onDelete: (task) => put(withoutTask(roadmap, task.id)),
        }}
      />
      {save.error && !editing && (
        <p role="alert" className="whitespace-pre-line text-failed">
          The tasks were not changed. {errorMessage(save.error)}
        </p>
      )}
      {editing && editKey && (
        <TaskEditor
          editKey={editKey}
          title={editing.isNew ? "Write a task" : `Change ${editing.task.id}`}
          start={editing.task}
          others={roadmap.milestones.flatMap((m) => m.tasks).filter((t) => t.id !== editing.task.id).map((t) => ({ id: t.id, label: `${t.id} ${t.title}` }))}
          error={save.error ? errorMessage(save.error) : null}
          busy={save.isPending}
          onSave={(task) => put(withTask(roadmap, editing.milestone, editing.isNew ? { ...task, id: newTask(roadmap).id } : task), () => (forget(editKey, undefined), setEditing(null)))}
          onClose={() => setEditing(null)}
        />
      )}
    </>
  );
}
