import { useEffect, useRef, type FormEvent } from "react";
import type { Addition, ItemEdit, LibraryItem, LinkKind, ProjectSummary, ProposalDraft } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Select } from "@/components/Field";
import { errorMessage } from "@/lib/errors";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { useEditProposal, useIsSaving } from "@/queries/inbox";
import { useInboxStore } from "@/stores/inbox";
import { BodyFields, Pair, Parsed, Text } from "@/screens/library/BodyFields";
import { UsedBy } from "@/screens/library/ItemEditor";
import { listPath, parseLines } from "@/screens/library/kinds";
import { linkWords } from "./words";

type Of<K extends Addition["adds"]> = Extract<Addition, { adds: K }>;
interface Props<K extends Addition["adds"]> {
  adds: Of<K>;
  projects: ProjectSummary[];
  onChange: (adds: Addition) => void;
}

function ProjectSelect({ label, value, projects, onChange }: {
  label: string;
  value: string;
  projects: ProjectSummary[];
  onChange: (id: string) => void;
}) {
  const isThere = projects.some(({ project }) => project.id === value);
  return (
    <Field label={label}>
      {({ id }) => (
        <Select id={id} value={isThere ? value : ""} onChange={(e) => onChange(e.target.value)}>
          {!isThere && <option value="">Choose a project</option>}
          {projects.map(({ project }) => (
            <option key={project.id} value={project.id}>
              {project.name}
            </option>
          ))}
        </Select>
      )}
    </Field>
  );
}

function DecisionFields({ adds, projects, onChange }: Props<"decision">) {
  const flip = (id: string, on: boolean) => onChange({ ...adds, projects: on ? [...adds.projects, id] : adds.projects.filter((p) => p !== id) });
  return (
    <>
      <fieldset className="flex min-w-0 flex-wrap gap-x-4">
        <legend className="text-xs text-fg2">Kept with</legend>
        {projects.map(({ project: p }) => (
          <label key={p.id} className="ck">
            <input type="checkbox" checked={adds.projects.includes(p.id)} onChange={(e) => flip(p.id, e.target.checked)} />
            {p.name}
          </label>
        ))}
      </fieldset>
      <Text label="Why" rows={4} value={adds.why} onChange={(why) => onChange({ ...adds, why })} />
    </>
  );
}

function TaskFields({ adds, projects, onChange }: Props<"task">) {
  return (
    <>
      <ProjectSelect label="Project" value={adds.project_id} projects={projects} onChange={(project_id) => onChange({ ...adds, project_id })} />
      <Text label="What to do" rows={5} value={adds.description} onChange={(description) => onChange({ ...adds, description })} />
      <Parsed
        label="Done when"
        hint="One on each line."
        rows={4}
        value={adds.done_when}
        format={(all) => all.join("\n")}
        parse={parseLines}
        write={(done_when) => onChange({ ...adds, done_when })}
      />
    </>
  );
}

function LinkFields({ adds, projects, onChange }: Props<"link">) {
  return (
    <>
      <Pair>
        <ProjectSelect label="Project that needs it" value={adds.to_id} projects={projects} onChange={(to_id) => onChange({ ...adds, to_id })} />
        <Field label="How">
          {({ id }) => (
            <Select id={id} value={adds.link} onChange={(e) => onChange({ ...adds, link: e.target.value as LinkKind })}>
              {Object.entries(linkWords).map(([link, words]) => (
                <option key={link} value={link}>
                  {words}
                </option>
              ))}
            </Select>
          )}
        </Field>
      </Pair>
      <ProjectSelect label="Project that gives it" value={adds.from_id} projects={projects} onChange={(from_id) => onChange({ ...adds, from_id })} />
      <Text label="What they agreed on" rows={3} value={adds.note} onChange={(note) => onChange({ ...adds, note })} />
    </>
  );
}

function AddsFields({ title, adds, projects, onChange }: Omit<Props<never>, "adds"> & { title: string; adds: Addition }) {
  switch (adds.adds) {
    case "item":
      return (
        <>
          <UsedBy value={adds.projects ?? null} projects={projects} onChange={(ids) => onChange({ ...adds, projects: ids })} />
          <BodyFields body={adds.body} listPath={listPath(title)} onChange={(body) => onChange({ ...adds, body })} />
        </>
      );
    case "decision":
      return <DecisionFields adds={adds} projects={projects} onChange={onChange} />;
    case "task":
      return <TaskFields adds={adds} projects={projects} onChange={onChange} />;
    case "link":
      return <LinkFields adds={adds} projects={projects} onChange={onChange} />;
    case "nothing":
      return null;
  }
}

/** The new words of one change, below the ones that stand there now. */
function EditField({ edit, name, onChange }: { edit: ItemEdit; name: string; onChange: (text: string) => void }) {
  return (
    <div className="flex min-w-0 flex-col gap-2">
      {edit.old && (
        <div className="flex min-w-0 flex-col gap-1">
          <p className="text-xs text-fg2">{`"${name}" says now`}</p>
          <p className="whitespace-pre-wrap wrap-anywhere">{edit.old}</p>
        </div>
      )}
      <Text
        label={edit.old ? "New words in their place" : `Added at the end of "${name}"`}
        hint={edit.old ? "Empty takes them out." : undefined}
        rows={4}
        value={edit.new}
        onChange={onChange}
      />
    </div>
  );
}

/** Changes what a proposal says before it is accepted. The words it comes from stay as they are. */
export function EditProposal({ dropId, id, draft, items, projects, onChange }: {
  dropId: string;
  id: string;
  draft: ProposalDraft;
  items: LibraryItem[];
  projects: ProjectSummary[];
  onChange: (draft: ProposalDraft) => void;
}) {
  const save = useEditProposal(dropId, id);
  const isSaving = useIsSaving(id);
  const setEditing = useInboxStore((s) => s.setEdit);
  const form = useRef<HTMLFormElement>(null);
  // The button that opened it is gone.
  useEffect(() => form.current?.querySelector("input")?.focus(), []);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!isSaving) save.mutate(draft);
  };
  const setEdit = (at: number, text: string) => onChange({ ...draft, edits: draft.edits.map((e, i) => (i === at ? { ...e, new: text } : e)) });
  return (
    <form ref={form} className="flex min-w-0 flex-col gap-4" aria-label={`Edit ${draft.title}`} onSubmit={submit}>
      <Text label="Title" maxLength={MAX_NAME_LENGTH} value={draft.title} onChange={(title) => onChange({ ...draft, title })} />
      <AddsFields title={draft.title} adds={draft.adds} projects={projects} onChange={(adds) => onChange({ ...draft, adds })} />
      {draft.edits.map((edit, at) => (
        <EditField key={at} edit={edit} name={items.find((i) => i.id === edit.item_id)?.name ?? "An item that is gone"} onChange={(text) => setEdit(at, text)} />
      ))}
      {save.error && (
        <p role="alert" className="wrap-anywhere text-failed">
          {errorMessage(save.error)}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <Button variant="primary" type="submit" aria-disabled={isSaving}>
          {isSaving ? "Saving" : "Save"}
        </Button>
        <Button variant="quiet" aria-disabled={isSaving} onClick={() => !isSaving && setEditing(id, undefined)}>
          Cancel
        </Button>
      </div>
    </form>
  );
}
