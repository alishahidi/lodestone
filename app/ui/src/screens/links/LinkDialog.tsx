import { useId, useState, type FormEvent } from "react";
import type { LinkDraft, LinkKind, Project, ProjectLink } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Input, Select, Textarea } from "@/components/Field";
import { errorMessage } from "@/lib/errors";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { draftOf, useSaveLink } from "@/queries/links";
import { kinds } from "./words";

/** Longest contract note, as in the backend. */
export const MAX_NOTE = 4000;

/**
 * Adds a link, or changes what a link is. Mount it only while it is open. The contract note of a link that is there is
 * changed beside the map, where it can be read in peace.
 */
export function LinkDialog({ workspaceId, projects, link, start, onClose, onSaved }: {
  workspaceId: string;
  projects: Project[];
  /** The link to change. Without one, a new one is added. */
  link?: ProjectLink;
  /** The project that uses something, at first. */
  start: string;
  onClose: () => void;
  onSaved: (link: ProjectLink) => void;
}) {
  const other = projects.find((p) => p.id !== start)?.id ?? "";
  const [draft, setDraft] = useState<LinkDraft>(
    link ? draftOf(link) : { from_id: other, to_id: start, kind: "library", title: "", note: "", task_ids: [] },
  );
  const save = useSaveLink(workspaceId);
  const formId = useId();
  const change = (part: Partial<LinkDraft>) => setDraft({ ...draft, ...part });
  const isSame = draft.from_id === draft.to_id;

  function submit(e: FormEvent) {
    e.preventDefault();
    if (save.isPending || isSame || !draft.title.trim()) return;
    // The tasks of a project that is not part of it any more do not touch it.
    const own = (projectId: string) => projectId === draft.from_id || projectId === draft.to_id;
    const task_ids = (link?.tasks ?? []).filter((t) => own(t.project_id)).map((t) => t.id);
    save.mutate({ id: link?.id ?? null, draft: { ...draft, task_ids } }, {
      onSuccess: (saved) => {
        onSaved(saved);
        onClose();
      },
    });
  }

  const choices = projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>);
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={save.isPending}
      title={link ? "Change the link" : "Add a link"}
      description="A link says how one project depends on another. It changes nothing on disk."
      footer={
        <>
          <Button variant="quiet" onClick={onClose} disabled={save.isPending}>Cancel</Button>
          <Button variant="primary" type="submit" form={formId} disabled={save.isPending || isSame || !draft.title.trim()}>
            {link ? "Save" : "Add link"}
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={submit}>
        <Field label="Project">
          {({ id }) => <Select id={id} value={draft.to_id} onChange={(e) => change({ to_id: e.target.value })}>{choices}</Select>}
        </Field>
        <Field label="How it depends">
          {({ id }) => (
            <Select id={id} value={draft.kind} onChange={(e) => change({ kind: e.target.value as LinkKind })}>
              {kinds.map(([kind, words]) => <option key={kind} value={kind}>{words}</option>)}
            </Select>
          )}
        </Field>
        <Field label="On which project" error={isSame ? "A project cannot depend on itself. Choose two projects." : null}>
          {({ id, describedBy, invalid }) => (
            <Select id={id} aria-describedby={describedBy} aria-invalid={invalid} value={draft.from_id} onChange={(e) => change({ from_id: e.target.value })}>
              {choices}
            </Select>
          )}
        </Field>
        <Field label="What it is about" hint="The name of the package, the API, the events or the file." error={save.error ? errorMessage(save.error) : null}>
          {({ id, describedBy, invalid }) => (
            <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} value={draft.title} maxLength={MAX_NAME_LENGTH} placeholder="@acme/money" onChange={(e) => change({ title: e.target.value })} />
          )}
        </Field>
        {!link && (
          <Field label="Contract note (optional)" hint="What the two agreed on, such as the fields of an answer.">
            {({ id, describedBy }) => <Textarea id={id} aria-describedby={describedBy} rows={4} maxLength={MAX_NOTE} value={draft.note} onChange={(e) => change({ note: e.target.value })} />}
          </Field>
        )}
      </form>
    </Dialog>
  );
}
