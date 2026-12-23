import { useRef, useState } from "react";
import { toast } from "sonner";
import type { PlanDocument, PlanDocumentVersion } from "@/bindings";
import { Button } from "@/components/Button";
import { DiffView } from "@/components/DiffView";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Select, Textarea } from "@/components/Field";
import { Markdown } from "@/components/Markdown";
import { diffLines } from "@/lib/diff";
import { errorMessage, isAppError } from "@/lib/errors";
import { formatRelative } from "@/lib/format";
import { useDocumentVersions, useSaveDocument } from "@/queries/hooks";
import { editKey, usePlanning } from "@/stores/planning";

/** How a document is shown. */
export type DocumentMode = "preview" | "edit" | "history";

export const documentModes: { value: DocumentMode; label: string }[] = [
  { value: "preview", label: "Preview" },
  { value: "edit", label: "Edit" },
  { value: "history", label: "History" },
];

interface Props {
  projectId: string;
  document: PlanDocument;
  /** The id of a document of research. The others are known by their kind. */
  researchId?: string;
}

/** The text as a text box holds it: whatever a file uses, lines end with a single character. */
const lines = (text: string) => text.replace(/\r\n?/g, "\n");

/** The user's unsaved text of a document, if there is one. */
function useEdit({ projectId, document, researchId }: Props) {
  const key = editKey(projectId, document.kind, researchId);
  const edit = usePlanning((s) => s.edits[key]);
  const setEdit = usePlanning((s) => s.setEdit);
  return {
    edit,
    setEdit: (text: string | undefined) =>
      setEdit(key, text === undefined ? undefined : { text, version: edit?.version ?? document.version }),
  };
}

function Preview(props: Props) {
  const { document } = props;
  const { edit } = useEdit(props);
  const text = edit?.text ?? document.content;
  if (text == null) {
    return <p className="text-fg2">{document.name} was deleted from the project. Its versions are in the history.</p>;
  }
  return (
    <>
      {edit && <p className="pb-2 text-fg2">With your changes, which are not saved yet.</p>}
      <Markdown text={text} />
    </>
  );
}

function Editor(props: Props) {
  const { projectId, document, researchId } = props;
  const { edit, setEdit } = useEdit(props);
  const save = useSaveDocument(projectId, researchId);
  const saved = lines(document.content ?? "");
  const text = edit?.text ?? saved;
  const changedElsewhere = edit !== undefined && edit.version !== document.version;
  const failed = save.error && !(isAppError(save.error) && save.error.code === "changed");
  // Both buttons switch off once they are used. The box is always there.
  const box = useRef<HTMLTextAreaElement>(null);
  const discard = () => {
    box.current?.focus();
    setEdit(undefined);
  };
  const write = () => {
    box.current?.focus();
    const windows = document.content?.includes("\r\n");
    const content = windows ? text.replaceAll("\n", "\r\n") : text;
    save.mutate({ kind: document.kind, content, version: document.version, edit: text });
  };
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <Textarea
        ref={box}
        rows={18}
        value={text}
        aria-label={document.name}
        onChange={(e) => {
          const same = e.target.value === saved && !changedElsewhere;
          setEdit(same ? undefined : e.target.value);
        }}
      />
      {changedElsewhere && (
        <p role="alert" className="text-blocked">
          {document.name} was changed after you began to edit it. Saving puts your text in its place; the other one stays
          in the history.
        </p>
      )}
      {failed && (
        <p role="alert" className="text-failed">
          {document.name} was not saved. {errorMessage(save.error)}
        </p>
      )}
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 text-fg2">{edit ? "Not saved yet" : `Version ${document.version}`}</span>
        <Button variant="quiet" disabled={!edit || save.isPending} onClick={discard}>
          Discard
        </Button>
        <Button variant="primary" disabled={!edit || save.isPending} onClick={write}>
          {changedElsewhere ? "Save mine" : "Save"}
        </Button>
      </div>
    </div>
  );
}

function Versions({ projectId, document, researchId, versions }: Props & { versions: PlanDocumentVersion[] }) {
  const restore = useSaveDocument(projectId, researchId);
  const deleted = document.content == null;
  const [latest] = versions;
  // A deleted file can also go back to its last version.
  const older = deleted ? versions : versions.slice(1);
  const [picked, pick] = useState<number | null>(null);
  const chosen = older.find((v) => v.version === picked) ?? older[0];
  if (!latest || !chosen) return <p className="text-fg2">There is only one version so far.</p>;
  const changes = diffLines(chosen.content, latest.content);
  const bringBack = () =>
    restore.mutate(
      { kind: document.kind, content: chosen.content, version: document.version },
      {
        onSuccess: () => {
          pick(null);
          toast.success(`${document.name} is version ${chosen.version} again`);
        },
      },
    );
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span className="text-fg2">
          {deleted ? "Deleted from the project" : `Version ${latest.version}, ${formatRelative(latest.created_at)}`}
        </span>
        <span className="text-fg3">{deleted ? "after" : "compared with"}</span>
        <span className="w-60">
          <Select aria-label="Older version" value={chosen.version} onChange={(e) => pick(Number(e.target.value))}>
            {older.map((v) => (
              <option key={v.version} value={v.version}>
                Version {v.version}, {formatRelative(v.created_at)}
              </option>
            ))}
          </Select>
        </span>
        <Button variant="quiet" disabled={restore.isPending} onClick={bringBack}>
          Restore version {chosen.version}
        </Button>
      </div>
      {restore.error && (
        <p role="alert" className="text-failed">
          The version was not restored. {errorMessage(restore.error)}
        </p>
      )}
      {changes.length > 0 ? (
        <DiffView lines={changes} label={`Changes since version ${chosen.version}`} />
      ) : (
        <p className="text-fg2">The text is the same.</p>
      )}
    </div>
  );
}

function History(props: Props) {
  const { projectId, document, researchId } = props;
  const versions = useDocumentVersions(projectId, document.kind, researchId);
  if (!versions.data) {
    if (!versions.isError) return <LoadingState label="Loading the history" rows={4} />;
    return <ErrorState title="Could not load the history" error={versions.error} onRetry={() => versions.refetch()} />;
  }
  return <Versions {...props} versions={versions.data} />;
}

/** One document of the plan or of research: to read, to edit, or its older versions. */
export function DocumentView({ mode, ...props }: Props & { mode: DocumentMode }) {
  if (mode === "edit") return <Editor {...props} />;
  if (mode === "history") return <History {...props} />;
  return <Preview {...props} />;
}
