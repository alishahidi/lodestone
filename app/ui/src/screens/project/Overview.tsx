import { Link, useNavigate } from "react-router";
import type { Project, ProjectSummary } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Section, SectionEmpty } from "@/components/Section";
import { MarkdownLine } from "@/components/Markdown";
import { StatusDot, StatusLabel } from "@/components/Status";
import { formatRelative, formatTokens, formatUsd, formatWhen } from "@/lib/format";
import { useActivity, useHealth, usePlanDraft, usePlanningRun, useProjects, useSizeRequest, useWorkNow } from "@/queries/hooks";
import { taskPath } from "@/lib/tasks";
import { usePlanning } from "@/stores/planning";
import { describeActivity } from "./activity";
import { RequestBox } from "./RequestBox";

/** Where the user says what to build. It is sized on the Plan tab. */
function Composer({ projectId }: { projectId: string }) {
  const navigate = useNavigate();
  const claudeMissing = useHealth().data?.claude.found === false;
  const sizeRequest = useSizeRequest(projectId);
  const running = usePlanningRun(projectId)?.status === "pending";
  const text = usePlanning((s) => s.texts[projectId] ?? "");
  const setText = usePlanning((s) => s.setText);
  const draft = usePlanDraft(projectId).data;
  const planning = draft && !draft.approved_at;
  const start = () => {
    sizeRequest.mutate(text);
    navigate(`/p/${projectId}/plan`, { state: { sizing: true } });
  };
  return (
    <RequestBox text={text} onChange={(t) => setText(projectId, t)} readOnly={running}>
      <Button variant="quiet" disabled title="Not built yet">
        <Icon name="image" />
        Attach
      </Button>
      <span className="min-w-0 flex-1 text-fg2">
        {running && "A request is being planned. See Plan."}
        {!running && (planning ? "This replaces the request you are planning. Its documents stay." : "Lodestone first says how big it is. Nothing is changed.")}
      </span>
      <Button variant="primary" disabled={running || claudeMissing || !text.trim()} onClick={start}>
        Continue
      </Button>
    </RequestBox>
  );
}

function Activity({ projectId }: { projectId: string }) {
  const activity = useActivity(projectId, 20);
  if (activity.isError) {
    return <ErrorState title="Could not load activity" error={activity.error} onRetry={() => activity.refetch()} />;
  }
  if (!activity.data) return <LoadingState label="Loading activity" rows={4} />;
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
            <span className="truncate" title={line.text}>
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
  return summary ? <Stats summary={summary} /> : <LoadingState label="Loading numbers" rows={2} />;
}

/** The project's tasks that are worked on now. */
function Running({ project }: { project: Project }) {
  const running = useWorkNow(project.workspace_id).data?.running.filter((i) => i.task.project_id === project.id) ?? [];
  if (running.length === 0) return <SectionEmpty>This project&apos;s running tasks show up here.</SectionEmpty>;
  return (
    <ul>
      {running.map(({ task }) => (
        <li key={task.id}>
          <Link className="li rowbtn" to={taskPath(task)}>
            <span className="min-w-0 flex-1 truncate">
              <b>{task.key}</b> <MarkdownLine text={task.title} />
            </span>
            <StatusLabel status={task.status} />
          </Link>
        </li>
      ))}
    </ul>
  );
}

/** A project's first tab: ask for work, see what happened, and the headline numbers. */
export function Overview({ project }: { project: Project }) {
  return (
    <div className="cols grid-cols-[minmax(0,1.7fr)_minmax(0,1fr)] gap-10">
      <div className="flex min-w-0 flex-col gap-6">
        <Composer projectId={project.id} />
        <Section title="Activity">
          <Activity projectId={project.id} />
        </Section>
      </div>
      <div className="flex min-w-0 flex-col gap-6">
        <ProjectStats project={project} />
        <Section title="Running">
          <Running project={project} />
        </Section>
        <Section title="Instructions in effect">
          <SectionEmpty>Rules, skills and hooks from your library will be listed here.</SectionEmpty>
        </Section>
      </div>
    </div>
  );
}
