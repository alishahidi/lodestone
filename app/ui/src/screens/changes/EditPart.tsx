import { useState } from "react";
import type { ChangeSet, PartPlan } from "@/bindings";
import { Button } from "@/components/Button";
import { errorMessage } from "@/lib/errors";
import { useEditPart } from "@/queries/changes";
import { useTaskEdits } from "@/stores/taskEdits";
import { TaskEditor } from "../project/plan/TaskEditor";

/** Changes the task of one project by hand, before the plan is approved. */
export function EditPart({ change, projectId, name, plan }: { change: ChangeSet; projectId: string; name: string; plan: PartPlan }) {
  const [open, setOpen] = useState(false);
  const save = useEditPart(change, projectId);
  const forget = useTaskEdits((s) => s.write);
  const editKey = `${change.id}/${projectId}`;
  const close = () => (save.reset(), setOpen(false));
  return (
    <>
      <Button variant="quiet" aria-label={`Edit the task for ${name}`} onClick={() => setOpen(true)}>
        Edit
      </Button>
      {open && (
        <TaskEditor
          editKey={editKey}
          title={`Change the task for ${name}`}
          start={{ ...plan, id: projectId, depends_on: [] }}
          others={[]}
          error={save.error ? errorMessage(save.error) : null}
          busy={save.isPending}
          onSave={(task) => save.mutate(task, { onSuccess: () => (forget(editKey, undefined), close()) })}
          onClose={close}
        />
      )}
    </>
  );
}
