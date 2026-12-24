import { useId, useState, type FormEvent } from "react";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Input } from "@/components/Field";
import { errorMessage } from "@/lib/errors";
import { MAX_NAME_LENGTH, MAX_PREFIX_LENGTH } from "@/lib/names";
import { useUpdateProject } from "@/queries/hooks";

/** Edits a project's name, stack and task prefix. Mount it only while it is open, so it starts fresh. */
export function EditProjectDialog({ project, onClose }: { project: Project; onClose: () => void }) {
  const [name, setName] = useState(project.name);
  const [stackHint, setStackHint] = useState(project.stack_hint);
  const [keyPrefix, setKeyPrefix] = useState(project.key_prefix);
  const update = useUpdateProject();
  const formId = useId();

  function submit(e: FormEvent) {
    e.preventDefault();
    update.mutate(
      { id: project.id, name, stackHint, keyPrefix },
      {
        onSuccess: () => {
          toast.success("Project saved");
          onClose();
        },
      },
    );
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={update.isPending}
      title="Edit project"
      footer={
        <>
          <Button variant="quiet" onClick={onClose} disabled={update.isPending}>
            Cancel
          </Button>
          <Button
            variant="primary"
            type="submit"
            form={formId}
            busy={update.isPending} disabled={!name.trim() || !keyPrefix.trim()}
            why={(!name.trim() || !keyPrefix.trim()) && "It needs a name and a prefix"}
          >
            Save
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={submit}>
        <Field label="Name">
          {({ id }) => (
            <Input id={id} value={name} maxLength={MAX_NAME_LENGTH} onChange={(e) => setName(e.target.value)} />
          )}
        </Field>
        <Field label="Stack (optional)">
          {({ id }) => (
            <Input
              id={id}
              value={stackHint}
              onChange={(e) => setStackHint(e.target.value)}
              placeholder="Java, Spring Boot"
            />
          )}
        </Field>
        <Field
          label="Task prefix"
          hint={`Tasks are called ${keyPrefix.trim() || project.key_prefix}-1, -2 and so on. A new prefix also renames the tasks you already have.`}
          error={update.error ? errorMessage(update.error) : null}
        >
          {({ id, describedBy, invalid }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              aria-invalid={invalid}
              value={keyPrefix}
              maxLength={MAX_PREFIX_LENGTH}
              onChange={(e) => setKeyPrefix(e.target.value.toUpperCase())}
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
