import { useMemo, useState } from "react";
import { useParams } from "react-router";
import type { FoundLink, Project, ProjectLink, ProjectSummary } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { contextMenu } from "@/components/ContextMenu";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { cn } from "@/lib/cn";
import { plural } from "@/lib/format";
import { useProjects } from "@/queries/hooks";
import { useDetectLinks, useFoundLinks, useIsDetecting, useLinks } from "@/queries/links";
import { FoundLinks } from "./FoundLinks";
import { LinkDetails, type LinkDialogName } from "./LinkDetails";
import { AddLinkDialog } from "./LinkDialog";
import { LinkMapView } from "./LinkMapView";
import { useInSight } from "./useInSight";
import { useKeptFocus } from "./useKeptFocus";
import { edgesOf, nameOf, relation } from "./words";

/** What the user looks at: a project, and one of its links. */
interface Picked {
  project: string | null;
  link: string | null;
}

/** How many links each project has. */
function countLinks(projects: ProjectSummary[], links: ProjectLink[]): Map<string, number> {
  const ends = links.flatMap((l) => [l.from_id, l.to_id]);
  return new Map(projects.map(({ project: { id } }) => [id, ends.filter((e) => e === id).length]));
}

/** The project that is shown. At first the one with the most links, because there is the most to see. */
function shownProject(projects: ProjectSummary[], counts: Map<string, number>, picked: Picked): Project | undefined {
  const all = projects.map((p) => p.project);
  return all.find((p) => p.id === picked.project) ?? all.sort((a, b) => (counts.get(b.id) ?? 0) - (counts.get(a.id) ?? 0))[0];
}

/** The links of one project, as buttons. */
function OwnLinks({ project, projects, links, chosen, onChoose, onOpen }: {
  project: Project;
  projects: Project[];
  links: ProjectLink[];
  chosen: string | undefined;
  onChoose: (link: ProjectLink) => void;
  /** Shows a link, and opens one of its dialogs. */
  onOpen: (link: ProjectLink, what: LinkDialogName) => void;
}) {
  const box = useInSight<HTMLUListElement>(`${project.id} ${chosen}`);
  return (
    <ul ref={box} className="ownlinks">
      {links.map((l) => {
        const other = nameOf(projects, l.from_id === project.id ? l.to_id : l.from_id);
        const words = relation(l, project.id);
        return (
          <li key={l.id}>
            <button
              type="button"
              className={cn("rowbtn min-h-13 min-w-0 px-2! py-2!", l.id === chosen && "on")}
              aria-pressed={l.id === chosen}
              onClick={() => onChoose(l)}
              {...contextMenu(l.title, () => [
                { label: "Show", icon: "links", onSelect: () => onChoose(l) },
                { label: "Change link", icon: "edit", onSelect: () => onOpen(l, "edit") },
                { label: "Choose tasks", icon: "task", onSelect: () => onOpen(l, "tasks") },
                { label: "Delete link", icon: "trash", danger: true, onSelect: () => onOpen(l, "delete") },
              ])}
            >
              <span className="min-w-0 flex-1">
                <span dir="auto" className="block truncate" title={`${other} ${words}`}><b>{other}</b> {words}</span>
                <span dir="auto" className="block truncate text-xs text-fg3" title={l.title}>{l.title}</span>
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

/** The map with what is found on the left, and one project with its links on the right. */
function Loaded({ workspaceId, projects, links, found, counts, project, picked, onPick }: {
  workspaceId: string;
  projects: ProjectSummary[];
  links: ProjectLink[];
  found: FoundLink[];
  counts: Map<string, number>;
  /** The one that is shown. */
  project: Project;
  picked: Picked;
  onPick: (picked: Picked) => void;
}) {
  const edges = useMemo(() => edgesOf(links, found), [links, found]);
  const all = projects.map((p) => p.project);
  const own = links.filter((l) => l.from_id === project.id || l.to_id === project.id);
  const link = own.find((l) => l.id === picked.link) ?? own[0];
  const [open, setOpen] = useState<{ link: string; what: LinkDialogName } | null>(null);
  const choose = (l: ProjectLink) => onPick({ project: project.id, link: l.id });
  const show = (l: ProjectLink) => onPick({ project: l.from_id === project.id ? l.from_id : l.to_id, link: l.id });
  return (
    <div className="cols linkcols items-start">
      <div className="flex min-w-0 flex-col gap-4">
        <LinkMapView projects={projects} edges={edges} counts={counts} selected={project.id} onSelect={(id) => onPick({ project: id, link: null })} />
        <FoundLinks found={found} onKept={show} />
      </div>
      <div className="flex min-w-0 flex-col gap-6">
        <Section title={project.name} action={<LinkButton variant="quiet" to={`/p/${project.id}`} aria-label={`Open ${project.name}`}>Open</LinkButton>}>
          {own.length === 0 && <SectionEmpty>No links yet.</SectionEmpty>}
          <OwnLinks project={project} projects={all} links={own} chosen={link?.id} onChoose={choose} onOpen={(l, what) => (choose(l), setOpen({ link: l.id, what }))} />
        </Section>
        {link && (
          <LinkDetails
            key={link.id}
            workspaceId={workspaceId}
            projects={all}
            link={link}
            open={open?.link === link.id ? open.what : null}
            onOpen={(what) => setOpen(what && { link: link.id, what })}
            onSaved={show}
          />
        )}
      </div>
    </div>
  );
}

/** What the last look through the projects gave, in one line that a screen reader hears too. */
function Outcome({ detect }: { detect: ReturnType<typeof useDetectLinks> }) {
  const { data, isPending, error } = detect;
  const said = isPending
    ? "Looking through the files of your projects. Nothing is started or changed."
    : data && (data.found.length > 0 ? `${plural(data.found.length, "link")} found. Nothing is a link before you keep it.` : "Nothing new was found.");
  return (
    <>
      <p role="status" className={cn("text-fg2", !said && "sr-only")}>{said}</p>
      {error && !isPending && <ErrorState title="Could not look through the projects" error={error} onRetry={() => detect.mutate()} />}
      {data && !isPending && data.notes.length > 0 && (
        <details>
          <summary className="cursor-pointer py-1 text-fg2">{`${plural(data.notes.length, "note")} about what was left out`}</summary>
          <ul className="text-fg2">{data.notes.map((note) => <li key={note} className="wrap-anywhere">{note}</li>)}</ul>
        </details>
      )}
    </>
  );
}

function Content({ ws }: { ws: string }) {
  const projects = useProjects(ws);
  const links = useLinks(ws);
  const found = useFoundLinks(ws);
  const detect = useDetectLinks(ws);
  const isDetecting = useIsDetecting(ws);
  const [isAdding, setIsAdding] = useState(false);
  useKeptFocus();
  const [picked, setPicked] = useState<Picked>({ project: null, link: null });
  const counts = useMemo(() => countLinks(projects.data ?? [], links.data ?? []), [projects.data, links.data]);
  const project = shownProject(projects.data ?? [], counts, picked);

  const hasTwo = (projects.data?.length ?? 0) > 1;
  const isEmpty = links.data?.length === 0 && found.data?.length === 0;
  const failed = [projects, links, found].find((q) => q.isError);
  const again = () => [projects, links, found].forEach((q) => q.isError && void q.refetch());
  const isLoaded = projects.data && links.data && found.data;
  const detectButton = (
    <Button variant={isEmpty ? "primary" : "default"} busy={isDetecting} onClick={() => detect.mutate()}>
      <Icon name="refresh" />
      {isEmpty ? "Detect links" : "Detect again"}
    </Button>
  );
  return (
    <>
      <PageHeader title="Links" note="How projects depend on each other">
        {isLoaded && hasTwo && (
          <>
            {!isEmpty && detectButton}
            <Button variant={isEmpty ? "default" : "primary"} onClick={() => setIsAdding(true)}>
              <Icon name="plus" />
              Add link
            </Button>
          </>
        )}
      </PageHeader>
      {isLoaded && <Outcome detect={detect} />}
      {isLoaded && failed && <OldData title="Could not load the links again" query={{ isError: true, error: failed.error, refetch: again }} />}
      {!isLoaded ? (
        failed ? <ErrorState title="Could not load links" error={failed.error} onRetry={again} /> : <LoadingState as="map" label="Loading the links" rows={6} />
      ) : !hasTwo || !project ? (
        <EmptyState
          text="A link needs two projects. Add another one to this workspace first."
          action={<LinkButton variant="primary" to={`/w/${ws}/projects`}>Open Projects</LinkButton>}
        />
      ) : isEmpty ? (
        <EmptyState text="No links yet. Lodestone can look through your projects for shared packages, API calls and events." action={detectButton} />
      ) : (
        <Loaded workspaceId={ws} projects={projects.data} links={links.data} found={found.data} counts={counts} project={project} picked={picked} onPick={setPicked} />
      )}
      {isAdding && projects.data && project && (
        <AddLinkDialog
          workspaceId={ws}
          projects={projects.data.map((p) => p.project)}
          start={project.id}
          onClose={() => setIsAdding(false)}
          onSaved={(link) => setPicked({ project: link.to_id, link: link.id })}
        />
      )}
    </>
  );
}

/** How the projects of a workspace depend on each other. */
export function LinksScreen() {
  const { ws = "" } = useParams();
  // Another workspace begins anew.
  return <Content key={ws} ws={ws} />;
}
