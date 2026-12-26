import { Link } from "react-router";
import type { Project, WalkView } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { formatWhen } from "@/lib/format";
import { isTalk, progressOf, requestPath, titleOf, walkStatus } from "@/lib/walks";
import { useGitNow } from "@/queries/git";
import { useWalks } from "@/queries/walks";

/** One request with where it stands. */
export function RequestRow({ view, project }: { view: WalkView; /** Its name, where several are listed. */ project?: string }) {
  const { status, word } = isTalk(view) ? { status: "done" as const, word: "talk" } : walkStatus[view.walk.state];
  const title = titleOf(view.walk.request);
  return (
    <li>
      <Link className="li rowbtn flex-wrap" to={requestPath(view)}>
        <StatusLabel status={status} className="shrink-0">{word}</StatusLabel>
        <span dir="auto" className="min-w-0 flex-1 basis-60 truncate" title={title}>{title}</span>
        {view.walk.state !== "done" && <span className="min-w-0 text-fg2 wrap-anywhere">{progressOf(view)}</span>}
        {project && <span className="shrink-0 text-fg3">{project}</span>}
        <time className="shrink-0 text-fg3" dateTime={new Date(view.walk.updated_at).toISOString()} title={new Date(view.walk.updated_at).toLocaleString()}>
          {formatWhen(view.walk.updated_at)}
        </time>
      </Link>
    </li>
  );
}

const groups: { title: string; has: (v: WalkView) => boolean; none?: string }[] = [
  { title: "Needs you", has: (v) => v.walk.state === "needs_you" || v.walk.state === "stopped" },
  { title: "Working", has: (v) => v.walk.state === "running" },
  { title: "Talks", has: isTalk },
  { title: "Done", has: (v) => v.walk.state === "done" && !isTalk(v) },
];

/** Three requests that work here: they name the branch where the project's work goes. */
const examplesFor = (target: string) => [
  `Merge ${target} into this branch, tell me what changed and if it is safe, and test it`,
  "Find out why the totals are wrong and fix it, then test it",
  `Tell me what is on this branch that ${target} does not have`,
];

/** The requests of a project: where each of them stands, and what waits for the user first. */
export function Requests({ project }: { project: Project }) {
  const walks = useWalks(project.id);
  const target = useGitNow(project.id).data?.target?.value ?? "main";
  const write = <LinkButton to={`/p/${project.id}`} state={{ write: true }}>New request</LinkButton>;
  if (walks.isError && !walks.data) return <ErrorState title="Could not load the requests" error={walks.error} onRetry={() => void walks.refetch()} />;
  if (!walks.data) return <LoadingState as="list" label="Loading the requests" rows={6} />;
  if (walks.data.length === 0) {
    return (
      <Section title="Requests" action={write}>
        <div className="flex flex-col gap-3 py-3">
          <p>Say in your own words what you want. Lodestone shows the steps, and works through them after you press Start.</p>
          <ul className="flex flex-col gap-1">
            {examplesFor(target).map((e) => (
              <li key={e}><Link className="link wrap-anywhere" to={`/p/${project.id}`} state={{ write: true, text: e }}>{e}</Link></li>
            ))}
          </ul>
          <p className="text-fg2">A request that is only one change becomes a task on the Board.</p>
        </div>
      </Section>
    );
  }
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <div className="flex justify-end">{write}</div>
      <OldData title="Could not load them again" query={walks} />
      {groups.map(({ title, has }) => {
        const found = walks.data.filter(has);
        if (found.length === 0) return null;
        return (
          <Section key={title} title={title} note={found.length}>
            <ul>{found.map((v) => <RequestRow key={v.walk.id} view={v} />)}</ul>
          </Section>
        );
      })}
    </div>
  );
}

/** The requests that are not over, on the first tab. Nothing when there is none. */
export function OpenRequests({ projectId }: { projectId: string }) {
  const open = useWalks(projectId).data?.filter((v) => v.walk.state !== "done") ?? [];
  if (open.length === 0) return null;
  return (
    <Section title="Requests" note={open.length} action={<LinkButton to={`/p/${projectId}/requests`}>All requests</LinkButton>}>
      <ul>{open.slice(0, 5).map((v) => <RequestRow key={v.walk.id} view={v} />)}</ul>
    </Section>
  );
}

/** Before a request has a place in the list. */
export const NoRequest = () => <SectionEmpty>This request is not there any more.</SectionEmpty>;
