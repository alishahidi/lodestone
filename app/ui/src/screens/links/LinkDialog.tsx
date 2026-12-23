import { useId, useState, type FormEvent, type ReactNode } from "react";
import type { LinkDraft, LinkKind, Project, ProjectLink } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Input, Select, Textarea } from "@/components/Field";
import { errorMessage } from "@/lib/errors";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { useAddLink, useChangeLink } from "@/queries/links";
import { useLinkNotes } from "@/stores/links";
import { kinds } from "./words";

/** Longest contract note, as in the backend. */
export const MAX_NOTE = 4000;

/** What a link is, without its note and its tasks. */
type Ends = Pick<LinkDraft, "from_id" | "to_id" | "kind" | "title">;

/** Changes what a link is. Its contract note is changed beside the map, where it can be read in peace. */
export function ChangeLinkDialog({ workspaceId, projects, link, onClose, onSaved }: {
  workspaceId: string;
  projects: Project[];
  link: ProjectLink;
  onClose: () => void;
  onSaved: (link: ProjectLink) => void;
}) {
  const { from_id, to_id, kind, title } = link;
  const [ends, setEnds] = useState<Ends>({ from_id, to_id, kind, title });
  const save = useChangeLink(workspaceId, link);
  // The part of the screen that opened this can be gone before the answer is here, so it is not left to a callback of `mutate`.
  const submit = () => void save.mutateAsync(ends).then((saved) => {
    onSaved(saved);
    onClose();
  }, () => undefined);
  return (
    <LinkForm title="Change the link" action="Save" projects={projects} ends={ends} onChange={(part) => setEnds({ ...ends, ...part })} save={save} onSubmit={submit} onClose={onClose} onCancel={onClose} />
  );
}

/** Adds a link. What is typed is kept when the dialog closes without "Cancel", because a note can be long. */
export function AddLinkDialog({ workspaceId, projects, start, onClose, onSaved }: {
  workspaceId: string;
  projects: Project[];
  /** The project that uses something, at first. */
  start: string;
  onClose: () => void;
  onSaved: (link: ProjectLink) => void;
}) {
  const kept = useLinkNotes((s) => s.drafts[workspaceId]);
  const keep = useLinkNotes((s) => s.keep);
  const save = useAddLink();
  const isThere = (id: string) => projects.some((p) => p.id === id);
  const draft = kept && isThere(kept.from_id) && isThere(kept.to_id)
    ? kept
    : { kind: "library" as const, title: "", note: "", task_ids: [], ...kept, from_id: projects.find((p) => p.id !== start)?.id ?? "", to_id: start };
  const change = (part: Partial<LinkDraft>) => keep(workspaceId, { ...draft, ...part });
  const forget = () => keep(workspaceId, undefined);
  const submit = () => save.mutate(draft, {
    onSuccess: (saved) => {
      forget();
      onSaved(saved);
      onClose();
    },
  });
  // Without a word in it, there is nothing to keep.
  const close = () => {
    if (!draft.title.trim() && !draft.note.trim()) forget();
    onClose();
  };
  const cancel = () => {
    forget();
    onClose();
  };
  return (
    <LinkForm title="Add a link" action="Add link" projects={projects} ends={draft} onChange={change} save={save} onSubmit={submit} onClose={close} onCancel={cancel}>
      <Field label="Contract note (optional)" hint="What the two agreed on, such as the fields of an answer.">
        {({ id, describedBy }) => <Textarea id={id} aria-describedby={describedBy} rows={4} maxLength={MAX_NOTE} value={draft.note} onChange={(e) => change({ note: e.target.value })} />}
      </Field>
    </LinkForm>
  );
}

/** The two projects of a link, how one depends on the other, and what it is about. */
function LinkForm({ title, action, projects, ends, onChange, save, onSubmit, onClose, onCancel, children }: {
  title: string;
  /** What the button that saves it says. */
  action: string;
  projects: Project[];
  ends: Ends;
  onChange: (part: Partial<Ends>) => void;
  save: { isPending: boolean; error: unknown };
  onSubmit: () => void;
  /** Esc, or a click beside the dialog. */
  onClose: () => void;
  onCancel: () => void;
  children?: ReactNode;
}) {
  const formId = useId();
  const isSame = ends.from_id === ends.to_id;
  const cannotSave = save.isPending || isSame || !ends.title.trim();
  function submit(e: FormEvent) {
    e.preventDefault();
    if (!cannotSave) onSubmit();
  }
  const choices = projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>);
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={save.isPending}
      title={title}
      description="A link says how one project depends on another. It changes nothing on disk."
      footer={
        <>
          <Button variant="quiet" onClick={onCancel} disabled={save.isPending}>Cancel</Button>
          <Button variant="primary" type="submit" form={formId} disabled={cannotSave}>
            {action}
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={submit}>
        <Field label="Project">
          {({ id }) => <Select id={id} value={ends.to_id} onChange={(e) => onChange({ to_id: e.target.value })}>{choices}</Select>}
        </Field>
        <Field label="How it depends">
          {({ id }) => (
            <Select id={id} value={ends.kind} onChange={(e) => onChange({ kind: e.target.value as LinkKind })}>
              {kinds.map(([kind, words]) => <option key={kind} value={kind}>{words}</option>)}
            </Select>
          )}
        </Field>
        <Field label="On which project" error={isSame ? "A project cannot depend on itself. Choose two projects." : null}>
          {({ id, describedBy, invalid }) => (
            <Select id={id} aria-describedby={describedBy} aria-invalid={invalid} value={ends.from_id} onChange={(e) => onChange({ from_id: e.target.value })}>
              {choices}
            </Select>
          )}
        </Field>
        <Field label="What it is about" hint="The name of the package, the API, the events or the file." error={save.error ? errorMessage(save.error) : null}>
          {({ id, describedBy, invalid }) => (
            <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} value={ends.title} maxLength={MAX_NAME_LENGTH} placeholder="@acme/money" onChange={(e) => onChange({ title: e.target.value })} />
          )}
        </Field>
        {children}
      </form>
    </Dialog>
  );
}
