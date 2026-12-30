import { Link } from "react-router";
import type { ChangeEntry, ProjectSummary } from "@/bindings";
import { ErrorState, OldData } from "@/components/Feedback";
import { MarkdownLine } from "@/components/Markdown";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { useChanges } from "@/queries/changes";
import { isReviewed, nameIn, stateOf, titleOf } from "./words";

function Row({ entry, projects }: { entry: ChangeEntry; projects: ProjectSummary[] }) {
  const { change } = entry;
  const { status, word } = stateOf(entry);
  const changed = change.parts.filter((p) => p.plan);
  const names = (changed.length > 0 ? changed : change.parts).map((p) => nameIn(projects, p.project_id)).join(", ");
  return (
    <li>
      <Link className="li rowbtn gap-4" to={`/w/${change.workspace_id}/changes/${change.id}`}>
        <span className="min-w-0 flex-1">
          <span dir="auto" className="block truncate" title={titleOf(change)}>
            <MarkdownLine text={titleOf(change)} />
          </span>
          <span dir="auto" className="block truncate text-xs text-fg3" title={names}>
            {names}
          </span>
        </span>
        <StatusLabel status={status} className="shrink-0">
          {word}
        </StatusLabel>
      </Link>
    </li>
  );
}

/** The requests for several projects, on the overview. Nothing before the first one. */
export function ChangeList({ workspaceId, projects }: { workspaceId: string; projects: ProjectSummary[] }) {
  const changes = useChanges(workspaceId);
  if (changes.isError && !changes.data) {
    return (
      <Section title="Workspace tasks">
        <ErrorState title="Could not load the workspace tasks" error={changes.error} onRetry={() => void changes.refetch()} />
      </Section>
    );
  }
  if (!changes.data?.length) return null;
  const open = changes.data.filter((e) => !isReviewed(e.change));
  const finished = changes.data.filter((e) => isReviewed(e.change));
  const rows = (entries: ChangeEntry[]) => entries.map((entry) => <Row key={entry.change.id} entry={entry} projects={projects} />);
  return (
    <Section title="Workspace tasks" note={open.length || undefined}>
      <OldData title="Could not load the workspace tasks again" query={changes} />
      <ul>{rows(open)}</ul>
      {finished.length > 0 && (
        <details className="pt-2">
          <summary className="lk">{finished.length} finished</summary>
          <ul>{rows(finished)}</ul>
        </details>
      )}
    </Section>
  );
}
