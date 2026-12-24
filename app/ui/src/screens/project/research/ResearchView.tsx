import { useState } from "react";
import type { ResearchDocument } from "@/bindings";
import { Drawer } from "@/components/Dialog";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { Section, SectionEmpty } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { plainLine } from "@/lib/markdown";
import { useResearch } from "@/queries/hooks";
import { editKey, usePlanning } from "@/stores/planning";
import { documentModes, DocumentView, type DocumentMode } from "../plan/DocumentView";

/** Whether the user changed the text of a document of research and did not save it. */
const useIsEdited = (projectId: string, id: string) => usePlanning((s) => s.edits[editKey(projectId, "research", id)] !== undefined);

/** What it is called. A deleted file has no title any more. */
const nameOf = (found: ResearchDocument) => (found.document.content == null ? found.document.name : found.title);

/** A document of what research found out: to read, to change, and its older versions. */
export function ResearchView({ projectId, found }: { projectId: string; found: ResearchDocument }) {
  const [mode, setMode] = useState<DocumentMode>("preview");
  const edited = useIsEdited(projectId, found.id);
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span className="path min-w-0 flex-1 [overflow-wrap:anywhere]">{found.path}</span>
        <Segmented label="Show" options={documentModes} value={mode} onChange={setMode} />
      </div>
      <DocumentView projectId={projectId} document={found.document} researchId={found.id} mode={mode} />
      {found.document.content != null && (
        <p className="text-xs text-fg3">{edited ? "Later tasks read the saved version, without your changes." : "Later tasks read it as it is here."}</p>
      )}
    </div>
  );
}

function Row({ projectId, found, onOpen }: { projectId: string; found: ResearchDocument; onOpen: () => void }) {
  const edited = useIsEdited(projectId, found.id);
  return (
    <button type="button" className="li rowbtn w-full text-left" onClick={onOpen}>
      <span className="min-w-0 flex-1">
        <span className="block [overflow-wrap:anywhere]">
          <b>{found.task_key}</b> <MarkdownLine text={nameOf(found)} />
        </span>
        <span className="line-clamp-2 text-xs text-fg2 [overflow-wrap:anywhere]">
          {found.document.content == null ? "Its file was deleted." : <MarkdownLine text={found.short} />}
        </span>
        {edited && <span className="block text-xs text-fg2">Your changes are not saved yet.</span>}
      </span>
    </button>
  );
}

/** Everything that research found out in a project. Nothing when that is nothing. */
export function ResearchSection({ projectId }: { projectId: string }) {
  const research = useResearch(projectId);
  const [open, setOpen] = useState<string | null>(null);
  if (research.isError && !research.data) {
    return <ErrorState title="Could not load the research" error={research.error} onRetry={() => void research.refetch()} />;
  }
  const chosen = research.data?.find((f) => f.id === open);
  return (
    <Section title="Research" note={research.data?.length || undefined}>
      <OldData title="Could not load it again" query={research} />
      {research.isPending && <LoadingState as="list" label="Loading the research" rows={2} />}
      {research.data?.length === 0 && (
        <SectionEmpty>What tasks with the tag research find out is kept here, and later tasks read it.</SectionEmpty>
      )}
      <ul>
        {research.data?.map((found) => (
          <li key={found.id}>
            <Row projectId={projectId} found={found} onOpen={() => setOpen(found.id)} />
          </li>
        ))}
      </ul>
      {chosen && (
        <Drawer open onOpenChange={(next) => !next && setOpen(null)} title={plainLine(nameOf(chosen))} description="What research found out">
          <ResearchView projectId={projectId} found={chosen} />
        </Drawer>
      )}
    </Section>
  );
}
