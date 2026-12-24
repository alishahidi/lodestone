import { useId, useState, type FormEvent, type ReactNode } from "react";
import { Button } from "./Button";
import { Dialog } from "./Dialog";
import { Field, Input } from "./Field";

/** Confirms a deletion by asking for the name. Mount it only while it is open, so it starts empty. */
export function DeleteDialog({
  name,
  kind,
  busy,
  error,
  onConfirm,
  onClose,
  children,
}: {
  name: string;
  /** What is deleted, for example "workspace". */
  kind: string;
  busy?: boolean;
  error?: string | null;
  onConfirm: () => void;
  onClose: () => void;
  /** What goes and what stays. */
  children: ReactNode;
}) {
  const [typed, setTyped] = useState("");
  const formId = useId();
  const matches = typed.trim() === name.trim();

  function submit(e: FormEvent) {
    e.preventDefault();
    if (matches && !busy) onConfirm();
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={busy}
      title={`Delete ${name}?`}
      description={<span className="text-fg">{children}</span>}
      footer={
        <>
          <Button variant="quiet" onClick={onClose} disabled={busy}>
            Keep it
          </Button>
          <Button variant="danger" type="submit" form={formId} busy={busy} disabled={!matches}>
            {`Delete ${kind}`}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit}>
        <Field label={`Type ${name} to confirm`} error={error}>
          {({ id, describedBy, invalid }) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              aria-invalid={invalid}
              autoComplete="off"
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
