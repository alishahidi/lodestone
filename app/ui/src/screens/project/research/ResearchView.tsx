import { useState } from "react";
import type { ResearchDocument } from "@/bindings";
import { Drawer } from "@/components/Dialog";
import { ErrorState, OldData } from "@/components/Feedback";
import { Section, SectionEmpty } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { useResearch } from "@/queries/hooks";
import { documentModes, DocumentView, type DocumentMode } from "../plan/DocumentView";

/** A document of what research found out: to read, to change, and its older versions. */
export function ResearchView({ projectId, found }: { projectId: string; found: ResearchDocument }) {
  const [mode, setMode] = useState<DocumentMode>("preview");
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span className="path min-w-0 flex-1 [overflow-wrap:anywhere]">{found.path}</span>
        <Segmented label="Show" options={documentModes} value={mode} onChange={setMode} />
      </div>
      <DocumentView projectId={projectId} document={found.document} researchId={found.id} mode={mode} />
      <p className="text-xs text-fg3">Later tasks read it as it is here.</p>
    </div>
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
      {research.data?.length === 0 && (
        <SectionEmpty>What tasks with the tag research find out is kept here, and later tasks read it.</SectionEmpty>
      )}
      <ul>
        {research.data?.map((found) => (
          <li key={found.id}>
            <button type="button" className="li rowbtn w-full text-left" onClick={() => setOpen(found.id)}>
              <span className="min-w-0 flex-1">
                <span className="block [overflow-wrap:anywhere]">
                  <b>{found.task_key}</b> {found.title}
                </span>
                <span className="line-clamp-2 text-xs text-fg2 [overflow-wrap:anywhere]">
                  {found.document.content == null ? "Its file was deleted." : found.short}
                </span>
              </span>
            </button>
          </li>
        ))}
      </ul>
      {chosen && (
        <Drawer open onOpenChange={(next) => !next && setOpen(null)} title={chosen.title} description="What research found out">
          <ResearchView projectId={projectId} found={chosen} />
        </Drawer>
      )}
    </Section>
  );
}
