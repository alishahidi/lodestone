import { useId, type ReactNode } from "react";
import type { PlannedTask, TaskSize } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Input, Select } from "@/components/Field";
import { SendKey, WriteBox } from "@/components/WriteBox";
import { onto, useTaskEdits } from "@/stores/taskEdits";

const sizes: TaskSize[] = ["s", "m", "l"];
const lines = (text: string) => text.split("\n");
/** Without the empty lines that are there while somebody types. */
const said = (list: string[]) => list.map((l) => l.trim()).filter(Boolean);

/** Writes or changes a task by hand. What is typed stays when the dialog is closed by a key. */
export function TaskEditor({ editKey, title, start, others, error, busy, onSave, onClose, children }: {
  /** Names what is typed here. */
  editKey: string;
  title: string;
  /** The task as it is now. */
  start: PlannedTask;
  /** What it can wait for. */
  others: { id: string; label: string }[];
  error: string | null;
  busy: boolean;
  onSave: (task: PlannedTask) => void;
  onClose: () => void;
  /** What the budget says, for the task as it is typed. */
  children?: (task: PlannedTask) => ReactNode;
}) {
  const waits = useId();
  const edit = useTaskEdits((s) => s.edits[editKey]);
  const { task, both } = edit ? onto(edit, start) : { task: start, both: [] };
  const write = useTaskEdits((s) => s.write);
  const change = (next: Partial<PlannedTask>) => write(editKey, { from: edit?.from ?? start, task: { ...task, ...next } });
  const save = () =>
    !busy &&
    onSave({
      ...task,
      title: task.title.trim(),
      description: task.description.trim(),
      tags: said(task.tags),
      scope_paths: said(task.scope_paths),
      context_files: said(task.context_files),
      acceptance_criteria: said(task.acceptance_criteria),
    });
  const list = (label: string, hint: string, field: "scope_paths" | "context_files" | "acceptance_criteria", rows: number) => (
    <Field label={label} hint={hint}>
      {({ id, describedBy }) => (
        <WriteBox id={id} aria-describedby={describedBy} rows={rows} value={task[field].join("\n")} readOnly={busy} onChange={(text) => change({ [field]: lines(text) })} onSend={save} />
      )}
    </Field>
  );
  return (
    <Dialog
      open
      busy={busy}
      onOpenChange={(open) => !open && onClose()}
      title={title}
      footer={
        <>
          <Button variant="quiet" disabled={busy} onClick={() => (write(editKey, undefined), onClose())}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={save}>
            Save the task
          </Button>
          <SendKey />
        </>
      }
    >
      <Field label="Title">{({ id }) => <Input id={id} maxLength={100} value={task.title} readOnly={busy} onChange={(e) => change({ title: e.target.value })} />}</Field>
      <Field label="What to do" hint="The session that does it knows nothing else about the plan.">
        {({ id, describedBy }) => <WriteBox id={id} aria-describedby={describedBy} rows={4} value={task.description} readOnly={busy} onChange={(description) => change({ description })} onSend={save} />}
      </Field>
      {list("Done when", "One in each line.", "acceptance_criteria", 2)}
      {list("May change", "One path in each line, such as src/invoice/**.", "scope_paths", 2)}
      {list("Read first", "One file in each line. You can leave it empty.", "context_files", 1)}
      <div className="grid grid-cols-3 gap-2">
        <Field label="Size">
          {({ id }) => (
            <Select id={id} value={task.size} disabled={busy} onChange={(e) => change({ size: e.target.value as TaskSize })}>
              {sizes.map((size) => (
                <option key={size} value={size}>
                  {size.toUpperCase()}
                </option>
              ))}
            </Select>
          )}
        </Field>
        <Field label="Tokens, about">
          {({ id }) => <Input id={id} type="number" min={1} step={10_000} value={task.token_estimate || ""} readOnly={busy} onChange={(e) => change({ token_estimate: Math.max(0, Math.round(Number(e.target.value) || 0)) })} />}
        </Field>
        <Field label="Tags">{({ id }) => <Input id={id} value={task.tags.join(",")} placeholder="ui,db" readOnly={busy} onChange={(e) => change({ tags: e.target.value.split(",") })} />}</Field>
      </div>
      {others.length > 0 && (
        <div role="group" aria-labelledby={waits} className="min-w-0">
          <p id={waits} className="text-xs text-fg2">
            Waits for
          </p>
          <div className="scroll max-h-40">
            {others.map(({ id, label }) => (
              <label key={id} className="ck min-w-0">
                <input
                  type="checkbox"
                  checked={task.depends_on.includes(id)}
                  disabled={busy}
                  onChange={(e) => change({ depends_on: e.target.checked ? [...task.depends_on, id] : task.depends_on.filter((d) => d !== id) })}
                />
                <span dir="auto" className="min-w-0 truncate">{label}</span>
              </label>
            ))}
          </div>
        </div>
      )}
      {children?.(task)}
      {both.length > 0 && <p role="status" className="text-blocked">This task changed after you began to type. Your words are shown here, and saving replaces the newer ones. Cancel shows those.</p>}
      {error && (
        <p role="alert" className="whitespace-pre-line text-failed">
          {error}
        </p>
      )}
    </Dialog>
  );
}
