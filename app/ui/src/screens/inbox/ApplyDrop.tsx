import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { Navigate, useParams } from "react-router";
import type { InboxProject, LibraryItem, OpenDrop, ProjectLibraryState, ProposalLook } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { PageHeader } from "@/components/PageHeader";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useProjects, useWorkspaces } from "@/queries/hooks";
import { useApplyDrop, useInboxDrop, useInboxFile, useInboxProjects, type AppliedDrop } from "@/queries/inbox";
import { useLibraryItems, useLibraryProjects } from "@/queries/library";
import { FileRow, Result, ToCommit } from "@/screens/library/Apply";
import { FileChanges } from "@/screens/library/FileDiff";
import { hasChanges } from "@/screens/library/states";
import { filesOf, whereOf, type Names } from "./words";

/** What was accepted, and where each part goes. */
function Joining({ title, accepted, names, items }: { title: string; accepted: ProposalLook[]; names: Names; items: LibraryItem[] }) {
  return (
    <Section title={title}>
      <ul>
        {accepted.map(({ proposal: { id, draft }, changes }) => {
          const where = whereOf(draft, names, items);
          const files = filesOf(changes).join(", ");
          return (
            <li key={id} className="li">
              <span className="min-w-0 flex-1">
                <span dir="auto" className="block truncate" title={draft.title}>{draft.title}</span>
                <span dir="auto" className="block truncate text-xs text-fg3" title={where}>{where}</span>
              </span>
              <span dir="auto" className="max-w-[45%] truncate text-xs text-fg2" title={files}>{files}</span>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

/** What a project gets, in a few words. */
function gets({ library, waiting }: InboxProject): string {
  if (library.error) return library.error;
  if (!hasChanges(library)) return "nothing changes here";
  const files = plural(library.files.filter((f) => f.changes).length, "file");
  return waiting > 0 ? `${files}, also with ${waiting} that waited before this` : files;
}

function Projects({ projects, chosen, shown, onChoose, onShow }: {
  projects: InboxProject[];
  chosen: string[];
  shown: string | undefined;
  onChoose: (ids: string[]) => void;
  onShow: (id: string) => void;
}) {
  return (
    <Section title="Then written into">
      {projects.length === 0 && <SectionEmpty>This workspace has no projects yet.</SectionEmpty>}
      <ul>
        {projects.map((project) => {
          const { project_id: id, name } = project.library;
          const about = gets(project);
          return (
            <li key={id} className={cn("li gap-0! py-0!", id === shown && "picked")}>
              <label className="ck px-2">
                <input
                  type="checkbox"
                  aria-label={`Write into ${name}`}
                  checked={chosen.includes(id)}
                  disabled={!hasChanges(project.library)}
                  onChange={(e) => onChoose(e.target.checked ? [...chosen, id] : chosen.filter((c) => c !== id))}
                />
              </label>
              <button
                type="button"
                className="min-h-12 min-w-0 flex-1 cursor-pointer py-1 pr-2 text-left"
                aria-current={id === shown || undefined}
                onClick={() => onShow(id)}
              >
                <span dir="auto" className="block truncate" title={name}>{name}</span>
                <span dir="auto" className="block truncate text-xs text-fg3" title={about}>{about}</span>
              </button>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

/** The files of one project as they would be written. */
function Files({ dropId, project, isChosen }: { dropId: string; project: ProjectLibraryState; isChosen: boolean }) {
  const [path, setPath] = useState<string | null>(null);
  const files = [...project.files].sort((a, b) => Number(b.changes) - Number(a.changes)).filter((f) => f.changes || f.state !== "same");
  const file = files.find((f) => f.path === path) ?? files[0];
  if (!file) return null;
  return (
    <Section title={`Files in ${project.name}`} note={isChosen ? undefined : "not chosen, so nothing is written here"}>
      <div className="grid grid-cols-[minmax(180px,300px)_minmax(0,1fr)] items-start gap-6 pt-2 max-[760px]:grid-cols-1">
        <ul className="beside">
          {files.map((f) => (
            <FileRow key={f.path} file={f} replaced={false} open={f === file} onOpen={() => setPath(f.path)} />
          ))}
        </ul>
        <OneFile key={file.path} dropId={dropId} project={project} file={file} />
      </div>
    </Section>
  );
}

function OneFile({ dropId, project, file }: { dropId: string; project: ProjectLibraryState; file: ProjectLibraryState["files"][number] }) {
  const texts = useInboxFile(dropId, project, file.path);
  if (file.state === "refused") return <p className="py-2 text-fg2">{file.why ?? "Lodestone cannot use this file, so it stays as it is."}</p>;
  return <FileChanges texts={texts} file={file} show="apply" />;
}

/** What was accepted when the user applied it. */
interface Taken {
  count: number;
  /** Whether the library changed. A decision, a task and a link are kept elsewhere. */
  hasItems: boolean;
}

/** What the projects have of it now. */
function outcome({ results }: AppliedDrop, hasItems: boolean): string {
  const written = results.filter((r) => !r.error).length;
  if (written === 0) {
    const nothing = "No file of a project changed.";
    return hasItems ? `${nothing} The next session of your projects gets what changed.` : nothing;
  }
  return `The next session in ${written === results.length ? "each of these projects" : "each project that was written"} picks up what changed.`;
}

/** What came of it, with the way on. */
function Done({ taken: { count, hasItems }, isLibrary, applied, workspaceId, dropId, left }: {
  taken: Taken;
  isLibrary: boolean;
  applied: AppliedDrop;
  workspaceId: string;
  dropId: string;
  /** How many proposals of the drop still wait. */
  left: number;
}) {
  const found = useLibraryProjects(workspaceId);
  const projects = found.data ?? [];
  const [isUndone, setIsUndone] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  const { results } = applied;
  const written = projects.filter((p) => results.some((r) => r.projectId === p.project_id && !r.error));
  const inbox = `/w/${workspaceId}/inbox`;
  return (
    <div className="flex max-w-[640px] min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-col gap-2">
        <StatusLabel status="done">Applied</StatusLabel>
        <h1 ref={heading} tabIndex={-1} className="text-2xl font-bold">
          {`${plural(count, "proposal")} taken over`}
        </h1>
        <p className="text-fg2">
          {outcome(isUndone ? { results: [] } : applied, hasItems)}
        </p>
      </div>
      {results.length > 0 && !isUndone && <Result results={results} projects={projects} onUndone={() => setIsUndone(true)} />}
      {!isUndone && results.some((r) => !r.error) && found.isError && (
        <ErrorState title="Could not look at the projects, so what to commit and the way back are missing" error={found.error} onRetry={() => void found.refetch()} />
      )}
      {!isUndone && written.map((p) => <ToCommit key={p.project_id} project={p} />)}
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        {left > 0 && (
          <LinkButton variant="primary" to={`${inbox}/${dropId}`}>
            {`Review the other ${left}`}
          </LinkButton>
        )}
        <LinkButton variant={left > 0 ? "default" : "primary"} to={`/w/${workspaceId}/library`}>
          Open Library
        </LinkButton>
        <LinkButton to={`/w/${workspaceId}/library/drift`}>Check drift</LinkButton>
        <LinkButton variant="quiet" to={inbox}>
          {isLibrary ? "Back to the Inbox" : "Drop something else"}
        </LinkButton>
      </div>
    </div>
  );
}

function Content({ open, items, names, workspaceId, back, notice }: {
  open: OpenDrop;
  items: LibraryItem[];
  names: Names;
  workspaceId: string;
  back: string;
  /** Says when what is shown can be old. */
  notice: ReactNode;
}) {
  const { dropped } = open.entry;
  const { stamp, proposals } = open.review;
  const accepted = proposals.filter((l) => l.proposal.state === "accepted");
  const workspace = useWorkspaces().data?.find((w) => w.id === workspaceId)?.name ?? "the workspace";
  const found = useInboxProjects(dropped.id, stamp);
  /** What the user chose. Before that: where files of the library are already, and nothing else waits that the user did not come here for. */
  const [asked, setAsked] = useState<string[] | null>(null);
  const [shown, setShown] = useState<string | null>(null);
  const [taken, setTaken] = useState<Taken>({ count: 0, hasItems: false });
  /** What the user looked at before coming here. */
  const [seen] = useState(stamp);
  const apply = useApplyDrop(dropped.id);

  if (apply.data) return <Done taken={taken} isLibrary={dropped.kind === "alignment"} applied={apply.data} workspaceId={workspaceId} dropId={dropped.id} left={dropped.open} />;
  // A failed write keeps the screen. Only somebody who comes here without anything accepted is sent back.
  if (accepted.length === 0 && !apply.isPending) return <Navigate to={back} replace />;

  const projects = found.data ?? [];
  const usual = projects.filter((p) => p.waiting === 0 && p.library.applied).map((p) => p.library.project_id);
  const chosen = projects.filter((p) => hasChanges(p.library) && (asked ?? usual).includes(p.library.project_id));
  const chosenIds = chosen.map((p) => p.library.project_id);
  const one = projects.find((p) => p.library.project_id === shown) ?? chosen[0] ?? projects.find((p) => hasChanges(p.library));
  // Without the projects nobody has seen what is written into them.
  const isChanged = stamp !== seen && !apply.isPending;
  const isReady = !found.isPending && !isChanged;
  const run = (e: MouseEvent) => {
    // The second half of a double click on the screen before is no answer to this one.
    if (!isReady || apply.isPending || e.detail > 1) return;
    setTaken({ count: accepted.length, hasItems: accepted.some((l) => l.changes.length > 0) });
    apply.mutate({ stamp, projects: chosen.map((p) => p.library) });
  };
  return (
    <>
      <PageHeader title={`Apply to ${workspace}`}>
        <LinkButton variant="quiet" to={back}>
          Back
        </LinkButton>
        <Button variant="primary" busy={apply.isPending} aria-disabled={!isReady} onClick={run}>
          {chosen.length > 0 ? "Write these files" : "Take over, write no files"}
        </Button>
      </PageHeader>
      <p className="text-fg2">Every session of Lodestone gets this from now on. Files are written only into the projects that you choose. Existing ones are merged and backed up first, and what somebody wrote by hand stays.</p>
      {notice}
      {(apply.error || isChanged) && (
        <div className="band" role="alert">
          <StatusLabel status="failed">Nothing was changed</StatusLabel>
          <span className="min-w-0 flex-1">
            {apply.error ? errorMessage(apply.error) : "Something changed since you looked at this. Look at it again first."}
          </span>
          <LinkButton to={back}>Look at the proposals</LinkButton>
        </div>
      )}
      <div className="cols grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)] max-[900px]:grid-cols-1">
        <Joining title={dropped.kind === "alignment" ? "Changes in the library" : "Joining the library"} accepted={accepted} names={names} items={items} />
        {found.data ? (
          <Projects projects={projects} chosen={chosenIds} shown={one?.library.project_id} onChoose={setAsked} onShow={setShown} />
        ) : found.isError ? (
          <ErrorState title="Could not look at the projects" error={found.error} onRetry={() => void found.refetch()} />
        ) : (
          <LoadingState as="split" label="Looking at the projects" rows={6} />
        )}
      </div>
      {one && <Files key={one.library.project_id} dropId={dropped.id} project={one.library} isChosen={chosenIds.includes(one.library.project_id)} />}
    </>
  );
}

/** Shows what the accepted proposals change, in the library and in the files of the projects, and does it. */
export function ApplyDrop() {
  const { ws = "", drop = "" } = useParams();
  const open = useInboxDrop(drop);
  const items = useLibraryItems(ws);
  const projects = useProjects(ws);
  const back = `/w/${ws}/inbox/${drop}`;
  useEffect(() => {
    // The button that led here is gone with its screen.
    if (document.activeElement === document.body) document.getElementById("main")?.focus();
  }, []);
  const failed = [open, items, projects].find((q) => q.isError && !q.data);
  if (failed) return <ErrorState title="Could not load it" error={failed.error} onRetry={() => void failed.refetch()} />;
  if (!open.data || !items.data || !projects.data) return <LoadingState as="split" label="Loading the proposals" rows={8} />;
  const names: Names = Object.fromEntries(projects.data.map(({ project }) => [project.id, project.name]));
  const old = [open, items, projects].find((q) => q.isError);
  const notice = old && <OldData title="Could not load it again" query={old} />;
  return <Content key={drop} notice={notice} open={open.data} items={items.data} names={names} workspaceId={ws} back={back} />;
}
