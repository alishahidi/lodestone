import { useState } from "react";
import type { Project, ProjectLink } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Textarea } from "@/components/Field";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { errorMessage } from "@/lib/errors";
import { draftOf, useDeleteLink, useSaveLink } from "@/queries/links";
import { useLinkNotes } from "@/stores/links";
import { LinkDialog, MAX_NOTE } from "./LinkDialog";
import { TasksDialog } from "./TasksDialog";

/** The contract note. What is typed stays until it is saved or discarded, also when another link is opened. */
function ContractNote({ workspaceId, link }: { workspaceId: string; link: ProjectLink }) {
  const typed = useLinkNotes((s) => s.notes[link.id]);
  const write = useLinkNotes((s) => s.write);
  const save = useSaveLink(workspaceId);
  const isChanged = typed !== undefined && typed !== link.note;
  const send = () =>
    typed !== undefined &&
    save.mutate({ id: link.id, draft: { ...draftOf(link), note: typed } }, {
      // What was typed while it was saved stays.
      onSuccess: () => useLinkNotes.getState().notes[link.id] === typed && write(link.id, undefined),
    });
  return (
    <div className="flex flex-col gap-2">
      <Field
        label={`Contract note: ${link.title}`}
        hint={link.note || typed ? undefined : "What the two agreed on, such as the fields of an answer."}
        error={save.error && isChanged ? errorMessage(save.error) : null}
      >
        {({ id, describedBy, invalid }) => (
          <Textarea id={id} aria-describedby={describedBy} aria-invalid={invalid} rows={6} maxLength={MAX_NOTE} value={typed ?? link.note} onChange={(e) => write(link.id, e.target.value)} />
        )}
      </Field>
      {isChanged && (
        <div className="flex items-center gap-2">
          <span className="text-xs text-fg2">not saved</span>
          <Button
            variant="quiet"
            className="ml-auto"
            aria-disabled={save.isPending}
            onClick={() => {
              if (save.isPending) return;
              write(link.id, undefined);
              document.getElementById("main")?.focus();
            }}
          >
            Discard
          </Button>
          <Button
            variant="primary"
            aria-disabled={save.isPending}
            onClick={(e) => {
              if (save.isPending) return;
              // The button goes when the note is saved.
              e.currentTarget.closest("div")?.parentElement?.querySelector("textarea")?.focus();
              send();
            }}
          >
            Save note
          </Button>
        </div>
      )}
    </div>
  );
}

/** Everything about one link: its contract note, its tasks, and the ways to change or delete it. */
export function LinkDetails({ workspaceId, projects, link, onSaved, onDeleted }: {
  workspaceId: string;
  projects: Project[];
  link: ProjectLink;
  onSaved: (link: ProjectLink) => void;
  onDeleted: () => void;
}) {
  const [open, setOpen] = useState<"edit" | "tasks" | null>(null);
  const remove = useDeleteLink();
  const close = () => setOpen(null);
  return (
    <>
      <ContractNote key={link.id} workspaceId={workspaceId} link={link} />
      <Section title="Tasks that touch it" action={<Button variant="quiet" aria-label="Choose tasks" onClick={() => setOpen("tasks")}>Choose</Button>}>
        {link.tasks.length === 0 && <SectionEmpty>No task is chosen yet.</SectionEmpty>}
        <ul>
          {link.tasks.map((task) => (
            <li key={task.id} className="li">
              <b className="shrink-0">{task.key}</b>
              <span className="min-w-0 flex-1 truncate text-fg2" title={task.title}>{task.title}</span>
              <StatusLabel status={task.status} />
            </li>
          ))}
        </ul>
      </Section>
      <div className="flex flex-wrap gap-2">
        <Button onClick={() => setOpen("edit")}>Change link</Button>
        <SureButton
          sure="Delete it now"
          label={`Delete the link about ${link.title}`}
          busy={remove.isPending}
          onConfirm={() => remove.mutate(link, {
            onSuccess: () => {
              useLinkNotes.getState().write(link.id, undefined);
              onDeleted();
            },
          })}
        >
          Delete link
        </SureButton>
      </div>
      {open === "tasks" && <TasksDialog workspaceId={workspaceId} projects={projects} link={link} onClose={close} />}
      {open === "edit" && <LinkDialog workspaceId={workspaceId} projects={projects} link={link} start={link.to_id} onClose={close} onSaved={onSaved} />}
    </>
  );
}
