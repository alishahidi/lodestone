import type { LinkCalls, Project, ProjectLink } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Textarea } from "@/components/Field";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { errorMessage } from "@/lib/errors";
import { useChangeLink, useDeleteLink } from "@/queries/links";
import { useLinkNotes } from "@/stores/links";
import { ChangeLinkDialog, MAX_NOTE } from "./LinkDialog";
import { TasksDialog } from "./TasksDialog";
import { Uses } from "./Uses";

/** The contract note. What is typed stays until it is saved or discarded, also when another link is opened. */
function ContractNote({ workspaceId, link }: { workspaceId: string; link: ProjectLink }) {
  const typed = useLinkNotes((s) => s.notes[link.id]);
  const write = useLinkNotes((s) => s.write);
  const save = useChangeLink(workspaceId, link);
  const isChanged = typed !== undefined && typed !== link.note;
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
            busy={save.isPending}
            onClick={() => {
              write(link.id, undefined);
              document.getElementById("main")?.focus();
            }}
          >
            Discard
          </Button>
          <Button
            variant="primary"
            busy={save.isPending}
            onClick={(e) => {
              // The button goes when the note is saved.
              e.currentTarget.closest("div")?.parentElement?.querySelector("textarea")?.focus();
              save.mutate({ note: typed });
            }}
          >
            Save note
          </Button>
        </div>
      )}
    </div>
  );
}

/** What the user opens to change something about a link. */
export type LinkDialogName = "edit" | "tasks" | "delete";

/** Everything about one link: its contract note, its tasks, and the ways to change or delete it. */
export function LinkDetails({ workspaceId, projects, link, looked, isLoaded, open, onOpen, onSaved }: {
  workspaceId: string;
  projects: Project[];
  link: ProjectLink;
  /** What stood behind it at the last look, when there was one. */
  looked: LinkCalls | undefined;
  /** Whether it is known if there was one. */
  isLoaded: boolean;
  open: LinkDialogName | null;
  onOpen: (what: LinkDialogName | null) => void;
  onSaved: (link: ProjectLink) => void;
}) {
  const remove = useDeleteLink();
  const close = () => onOpen(null);
  return (
    <>
      <Uses workspaceId={workspaceId} projects={projects} link={link} looked={looked} isLoaded={isLoaded} />
      <ContractNote key={link.id} workspaceId={workspaceId} link={link} />
      <Section title="Tasks that touch it" action={<Button variant="quiet" aria-label="Choose tasks" onClick={() => onOpen("tasks")}>Choose</Button>}>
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
        <Button onClick={() => onOpen("edit")}>Change link</Button>
        <SureButton
          sure="Delete it now"
          label={`Delete the link about ${link.title}`}
          busy={remove.isPending}
          onConfirm={() => remove.mutate(link)}
        >
          Delete link
        </SureButton>
      </div>
      {open === "delete" && (
        <Dialog
          open
          busy={remove.isPending}
          onOpenChange={(is) => !is && close()}
          title="Delete this link?"
          description={`It is about ${link.title}. Its contract note goes too. The projects and their tasks stay as they are.`}
          footer={
            <>
              <Button variant="quiet" disabled={remove.isPending} onClick={close}>Keep it</Button>
              <Button variant="danger" busy={remove.isPending} onClick={() => remove.mutate(link, { onSettled: close })}>Delete it now</Button>
            </>
          }
        />
      )}
      {open === "tasks" && <TasksDialog workspaceId={workspaceId} projects={projects} link={link} onClose={close} />}
      {open === "edit" && <ChangeLinkDialog workspaceId={workspaceId} projects={projects} link={link} onClose={close} onSaved={onSaved} />}
    </>
  );
}
