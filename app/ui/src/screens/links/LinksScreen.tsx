import { useMemo, useState } from "react";
import { useParams, useSearchParams } from "react-router";
import type { FoundLink, LinkCalls, Project, ProjectLink, ProjectSummary } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { contextMenu } from "@/components/ContextMenu";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Panes } from "@/components/Panes";
import { Section, SectionEmpty } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { plural } from "@/lib/format";
import { useProjects } from "@/queries/hooks";
import { useDetectLinks, useFoundLinks, useIsDetecting, useLinkCalls, useLinks } from "@/queries/links";
import { FoundLinks } from "./FoundLinks";
import { LinkDetails, type LinkDialogName } from "./LinkDetails";
import { AddLinkDialog } from "./LinkDialog";
import { LinkMapView } from "./LinkMapView";
import { useInSight } from "./useInSight";
import { useKeptFocus } from "./useKeptFocus";
import { AllUses } from "./Uses";
import { brokenIn, edgesOf, nameOf, relation } from "./words";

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
function OwnLinks({ project, projects, links, broken, chosen, onChoose, onOpen }: {
  project: Project;
  projects: Project[];
  links: ProjectLink[];
  /** How much does not fit, by link. */
  broken: Map<string, number>;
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
              {broken.has(l.id) && <StatusLabel status="failed" className="shrink-0 text-xs">{`${broken.get(l.id)} ${broken.get(l.id) === 1 ? "does" : "do"} not fit`}</StatusLabel>}
            </button>
          </li>
        );
      })}
    </ul>
  );
}

/** The map, or every use, with one project and its links beside it. */
function Loaded({ workspaceId, projects, links, found, calls, counts, project, picked, isList, onPick }: {
  workspaceId: string;
  projects: ProjectSummary[];
  links: ProjectLink[];
  found: FoundLink[];
  /** What stands behind the links. Nothing while it is read. */
  calls: LinkCalls[] | undefined;
  counts: Map<string, number>;
  /** The one that is shown. */
  project: Project;
  picked: Picked;
  isList: boolean;
  onPick: (picked: Picked) => void;
}) {
  const broken = useMemo(() => brokenIn(calls), [calls]);
  const edges = useMemo(() => edgesOf(links, found, new Set(broken.keys())), [links, found, broken]);
  const all = projects.map((p) => p.project);
  const own = links.filter((l) => l.from_id === project.id || l.to_id === project.id);
  const link = own.find((l) => l.id === picked.link) ?? own.find((l) => broken.has(l.id)) ?? own[0];
  const [open, setOpen] = useState<{ link: string; what: LinkDialogName } | null>(null);
  const [isBeside, setBeside] = useState(picked.link !== null);
  const pick = (next: Picked) => (onPick(next), setBeside(true));
  const choose = (l: ProjectLink) => pick({ project: project.id, link: l.id });
  const show = (l: ProjectLink) => pick({ project: l.from_id === project.id ? l.from_id : l.to_id, link: l.id });
  const main = (
    <div className="scroll flex flex-1 flex-col gap-3 p-4">
      <FoundLinks found={found} onKept={show} />
      {isList ? (
        <AllUses projects={all} links={links} calls={calls ?? []} chosen={link?.id} onChoose={show} />
      ) : (
        <>
          <LinkMapView projects={projects} edges={edges} counts={counts} selected={project.id} onSelect={(id) => pick({ project: id, link: null })} />
          <p className="text-xs text-fg2">An arrow goes from the one that calls to the one that answers. Code, events and settings go from the one that has them.</p>
        </>
      )}
    </div>
  );
  const right = (
    <div className="scroll flex flex-1 flex-col gap-6 p-4">
      <Section title={project.name} action={<LinkButton variant="quiet" to={`/p/${project.id}`} aria-label={`Open ${project.name}`}>Open</LinkButton>}>
        {own.length === 0 && <SectionEmpty>No links yet.</SectionEmpty>}
        <OwnLinks project={project} projects={all} links={own} broken={broken} chosen={link?.id} onChoose={choose} onOpen={(l, what) => (choose(l), setOpen({ link: l.id, what }))} />
      </Section>
      {link && (
        <LinkDetails
          key={link.id}
          workspaceId={workspaceId}
          projects={all}
          link={link}
          looked={calls?.find((c) => c.link_id === link.id)}
          isLoaded={calls !== undefined}
          open={open?.link === link.id ? open.what : null}
          onOpen={(what) => setOpen(what && { link: link.id, what })}
          onSaved={show}
        />
      )}
    </div>
  );
  return <Panes name="links" main={main} mainLabel={isList ? "Every use" : "Map"} right={right} rightLabel={`Links of ${project.name}`} rightWidth={300} isRightOpen={isBeside} onCloseRight={() => setBeside(false)} />;
}

/** What the last look through the projects gave, in one line that a screen reader hears too. */
function Outcome({ detect }: { detect: ReturnType<typeof useDetectLinks> }) {
  const { data, isPending, error } = detect;
  const said = isPending
    ? "Looking through the files of your projects. Nothing is started or changed."
    : data && (data.found.length > 0 ? `${plural(data.found.length, "link")} found. Nothing is a link before you keep it.` : "Nothing new was found.");
  const isQuiet = !said && !error;
  return (
    <div className={isQuiet ? "sr-only" : "flex shrink-0 flex-col gap-1 border-b border-line px-4 py-2"}>
      <p role="status" className="text-fg2">{said}</p>
      {error && !isPending && <ErrorState title="Could not look through the projects" error={error} onRetry={() => detect.mutate()} />}
      {data && !isPending && data.notes.length > 0 && (
        <details>
          <summary className="cursor-pointer py-1 text-fg2">{`${plural(data.notes.length, "note")} about what was left out`}</summary>
          <ul className="text-fg2">{data.notes.map((note) => <li key={note} className="wrap-anywhere">{note}</li>)}</ul>
        </details>
      )}
    </div>
  );
}

function Content({ ws }: { ws: string }) {
  const projects = useProjects(ws);
  const links = useLinks(ws);
  const found = useFoundLinks(ws);
  const detect = useDetectLinks(ws);
  const isDetecting = useIsDetecting(ws);
  const calls = useLinkCalls(ws);
  const [params] = useSearchParams();
  const [isList, setList] = useState(false);
  const [isAdding, setIsAdding] = useState(false);
  useKeptFocus();
  const [chosen, setPicked] = useState<Picked | null>(null);
  // Another page can lead to one link.
  const wanted = links.data?.find((l) => l.id === params.get("link"));
  const picked = chosen ?? { project: wanted?.from_id ?? null, link: wanted?.id ?? null };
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
    <div className="place">
      <div className="placehead">
        <h1 className="font-bold">Links</h1>
        <span className="min-w-0 truncate text-fg2">How projects depend on each other</span>
        {isLoaded && hasTwo && (
          <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
            {!isEmpty && <Segmented label="What is shown" value={isList ? "list" : "map"} onChange={(v) => setList(v === "list")} options={[{ value: "map", label: "Map" }, { value: "list", label: "Every use" }]} />}
            {!isEmpty && detectButton}
            <Button variant={isEmpty ? "default" : "primary"} onClick={() => setIsAdding(true)}>
              <Icon name="plus" />
              Add link
            </Button>
          </span>
        )}
      </div>
      {isLoaded && <Outcome detect={detect} />}
      {isLoaded && failed && <div className="px-4 pt-3"><OldData title="Could not load the links again" query={{ isError: true, error: failed.error, refetch: again }} /></div>}
      {!isLoaded ? (
        <div className="p-4">{failed ? <ErrorState title="Could not load links" error={failed.error} onRetry={again} /> : <LoadingState as="map" label="Loading the links" rows={6} />}</div>
      ) : !hasTwo || !project ? (
        <div className="p-4">
          <EmptyState
            text="A link needs two projects. Add another one to this workspace first."
            action={<LinkButton variant="primary" to={`/w/${ws}/projects`}>Open Projects</LinkButton>}
          />
        </div>
      ) : isEmpty ? (
        <div className="p-4"><EmptyState text="No links yet. Lodestone can look through your projects for shared packages, API calls and events." action={detectButton} /></div>
      ) : (
        <Loaded key={wanted?.id} workspaceId={ws} projects={projects.data} links={links.data} found={found.data} calls={calls.data ?? (calls.isError ? [] : undefined)} counts={counts} project={project} picked={picked} isList={isList} onPick={setPicked} />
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
    </div>
  );
}

/** How the projects of a workspace depend on each other. */
export function LinksScreen() {
  const { ws = "" } = useParams();
  // Another workspace begins anew.
  return <Content key={ws} ws={ws} />;
}
