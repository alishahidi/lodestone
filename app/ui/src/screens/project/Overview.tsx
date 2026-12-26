import { useEffect, useRef, type RefObject } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import type { Project, ProjectSummary, TaskDraft } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Section, SectionEmpty } from "@/components/Section";
import { MarkdownLine } from "@/components/Markdown";
import { MovingList } from "@/components/MovingList";
import { StatusDot, StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { formatRelative, formatTokens, formatUsd, formatWhen } from "@/lib/format";
import { useActivity, usePlanDraft, usePlanningRun, useProjects, useSizeRequest, useWorkNow } from "@/queries/hooks";
import { useDeleteTaskDraft, useTaskDrafts } from "@/queries/inbox";
import { taskPath } from "@/lib/tasks";
import { usePlanning } from "@/stores/planning";
import { describeActivity } from "./activity";
import { ReadyCheck } from "./ReadyCheck";
import { RequestBox } from "./RequestBox";
import { Ways } from "./Ways";
import { OpenRequests } from "./request/Requests";
import { ResearchSection } from "./research/ResearchView";
import { useTaskMenu } from "./task/taskMenu";

/** A draft as a request. Its title is a line of its own: by that the draft goes once a plan with it is approved. */
export function requestOf({ title, description, done_when }: TaskDraft): string {
  const done = done_when.length > 0 ? ["", "Done when:", ...done_when.map((d) => `- ${d}`)] : [];
  return [title, ...(description ? ["", description] : []), ...done].join("\n");
}

/** Work that somebody asked for in the Inbox. Nothing when there is none. */
function FromInbox({ projectId, box }: { projectId: string; box: RefObject<HTMLTextAreaElement | null> }) {
  const drafts = useTaskDrafts(projectId);
  const remove = useDeleteTaskDraft(projectId);
  const running = usePlanningRun(projectId)?.status === "pending";
  const text = usePlanning((s) => s.texts[projectId] ?? "");
  const setText = usePlanning((s) => s.setText);
  if (drafts.isError && !drafts.data) {
    return <ErrorState title="Could not load the task drafts" error={drafts.error} onRetry={() => void drafts.refetch()} />;
  }
  if (!drafts.data?.length) return null;
  const lines = text.split("\n").map((l) => l.trim());
  const all = drafts.data;
  // The user can have changed the words below the title. Two drafts with one title are told apart by the whole text.
  const isIn = (draft: TaskDraft) =>
    all.filter((d) => d.title === draft.title).length > 1 ? text.includes(requestOf(draft)) : lines.includes(draft.title);
  const plan = (draft: TaskDraft) => {
    if (running) return;
    // What is typed already stays, and nothing is asked for twice.
    if (!isIn(draft)) setText(projectId, [text.trimEnd(), requestOf(draft)].filter(Boolean).join("\n\n"));
    box.current?.focus();
  };
  return (
    <Section title="From the Inbox" note={all.length}>
      <OldData title="Could not load them again" query={drafts} />
      <ul>
        {all.map((draft) => (
          <li key={draft.id} className="li flex-wrap">
            <div className="min-w-0 flex-1 basis-60">
              <p className="wrap-anywhere">{draft.title}</p>
              {draft.description && <p className="wrap-anywhere text-xs text-fg2">{draft.description}</p>}
              {draft.done_when.length > 0 && <p className="wrap-anywhere text-xs text-fg3">{`Done when: ${draft.done_when.join("; ")}`}</p>}
            </div>
            <SureButton
              sure="Delete it now"
              label={`Delete ${draft.title}`}
              busy={remove.isPending}
              onConfirm={() => remove.mutate(draft.id, { onSuccess: () => box.current?.focus() })}
            >
              Delete
            </SureButton>
            <Button aria-label={`Plan ${draft.title}`} aria-disabled={running} onClick={() => plan(draft)}>
              {isIn(draft) ? "In your request" : "Plan it"}
            </Button>
          </li>
        ))}
      </ul>
    </Section>
  );
}

/** Where the user says what to build. It is sized on the Plan tab. */
function Composer({ project, box }: { project: Project; box: RefObject<HTMLTextAreaElement | null> }) {
  const projectId = project.id;
  const navigate = useNavigate();
  const sizeRequest = useSizeRequest(projectId);
  const running = usePlanningRun(projectId)?.status === "pending";
  const text = usePlanning((s) => s.texts[projectId] ?? "");
  const setText = usePlanning((s) => s.setText);
  const draft = usePlanDraft(projectId).data;
  const planning = draft && !draft.approved_at;
  const start = (request: string) => {
    sizeRequest.mutate(request);
    navigate(`/p/${projectId}/plan`, { state: { sizing: true } });
  };
  return (
    <RequestBox project={project} text={text} onChange={(t) => setText(projectId, t)} readOnly={running} inputRef={box}>
      {running && (
        <span className="flex min-w-0 flex-1 basis-full flex-wrap items-center gap-2 text-fg2">
          <StatusLabel status="in_progress">A request is being planned</StatusLabel>
          <LinkButton to={`/p/${projectId}/plan`}>See how it goes</LinkButton>
        </span>
      )}
      {!running && <Ways
        project={project}
        text={text}
        planLabel="Plan it"
        planNote={planning ? "This replaces the request you are planning. Its documents stay." : undefined}
        disabled={running}
        onPlan={start}
      />}
    </RequestBox>
  );
}

function Activity({ projectId }: { projectId: string }) {
  const activity = useActivity(projectId, 20);
  if (activity.isError) {
    return <ErrorState title="Could not load activity" error={activity.error} onRetry={() => activity.refetch()} />;
  }
  if (!activity.data) return <LoadingState as="list" label="Loading activity" rows={8} />;
  if (activity.data.length === 0) return <SectionEmpty>Nothing has happened here yet.</SectionEmpty>;
  return (
    <ol>
      {activity.data.map((e) => {
        const line = describeActivity(e);
        return (
          <li key={e.id} className="li">
            <time
              className="w-12 shrink-0 whitespace-nowrap text-fg3"
              dateTime={new Date(e.created_at).toISOString()}
              title={new Date(e.created_at).toLocaleString()}
            >
              {formatWhen(e.created_at)}
            </time>
            <StatusDot status={line.status} />
            <b className="min-w-16 shrink-0">{line.subject}</b>
            <span dir="auto" className="truncate" title={line.text}>
              {line.text}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="text-xs text-fg3">{label}</dt>
      <dd className="text-xl">{value}</dd>
    </div>
  );
}

function Stats({ summary: s }: { summary: ProjectSummary }) {
  return (
    <dl className="grid grid-cols-2 gap-4">
      <Stat label="Tasks done" value={`${s.tasks_done} of ${s.tasks_total}`} />
      <Stat label="Tokens" value={formatTokens(s.weighted_tokens)} />
      <Stat label="Cost" value={formatUsd(s.usage.cost_usd ?? 0)} />
      <Stat label="Last activity" value={s.last_activity ? formatRelative(s.last_activity) : "never"} />
    </dl>
  );
}

/** The numbers come with the workspace's project list. */
function ProjectStats({ project }: { project: Project }) {
  const projects = useProjects(project.workspace_id);
  if (projects.isError) {
    return <ErrorState title="Could not load the numbers" error={projects.error} onRetry={() => projects.refetch()} />;
  }
  const summary = projects.data?.find((s) => s.project.id === project.id);
  return summary ? <Stats summary={summary} /> : <LoadingState as="numbers" label="Loading numbers" rows={4} />;
}

/** The project's tasks that are worked on now. */
function Running({ project }: { project: Project }) {
  const work = useWorkNow(project.workspace_id);
  const menu = useTaskMenu();
  if (!work.data) {
    if (work.isError) return <SectionEmpty>It is not known what runs.</SectionEmpty>;
    return <LoadingState as="list" label="Loading what runs" rows={1} />;
  }
  const running = work.data.running.filter((i) => i.task.project_id === project.id);
  if (running.length === 0) return <SectionEmpty>This project&apos;s running tasks show up here.</SectionEmpty>;
  return (
    <MovingList ids={running.map((i) => i.task.id)}>
      {running.map(({ task }) => (
        <li key={task.id} data-move={task.id}>
          <Link {...menu(task)} className="li rowbtn" to={taskPath(task)}>
            <span className="min-w-0 flex-1 truncate">
              <b>{task.key}</b> <bdi><MarkdownLine text={task.title} /></bdi>
            </span>
            <StatusLabel status={task.status} />
          </Link>
        </li>
      ))}
    </MovingList>
  );
}

/** A project's first tab: ask for work, see what happened, and the headline numbers. */
export function Overview({ project }: { project: Project }) {
  const box = useRef<HTMLTextAreaElement>(null);
  const { state, key } = useLocation();
  // The shortcut for a new request leads here.
  const { write: writes = false, text } = (state as { write?: boolean; text?: string } | null) ?? {};
  useEffect(() => {
    if (!writes) return;
    // An example never takes the place of what the user typed.
    const { texts, setText } = usePlanning.getState();
    if (text && !texts[project.id]?.trim()) setText(project.id, text);
    box.current?.focus();
  }, [writes, text, key, project.id]);
  return (
    <div className="cols grid-cols-[minmax(0,1.7fr)_minmax(0,1fr)] gap-10">
      <div className="flex min-w-0 flex-col gap-6">
        <Composer project={project} box={box} />
        <OpenRequests projectId={project.id} />
        <ReadyCheck project={project} canSkip />
        <FromInbox projectId={project.id} box={box} />
        <Section title="Activity">
          <Activity projectId={project.id} />
        </Section>
      </div>
      <div className="flex min-w-0 flex-col gap-6">
        <ProjectStats project={project} />
        <Section title="Running">
          <Running project={project} />
        </Section>
        <ResearchSection projectId={project.id} />
        <Section title="Instructions in effect">
          <div className="flex flex-col items-start gap-2 py-3">
            <p className="text-fg2">Rules, skills and hooks from your library.</p>
            <LinkButton to={`/p/${project.id}/library`}>See them</LinkButton>
          </div>
        </Section>
      </div>
    </div>
  );
}
