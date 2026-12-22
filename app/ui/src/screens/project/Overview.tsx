import type { Project, ProjectSummary } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Textarea } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { Section, SectionEmpty } from "@/components/Section";
import { StatusDot } from "@/components/Status";
import { formatRelative, formatTokens, formatUsd, formatWhen } from "@/lib/format";
import { useActivity, useProjects } from "@/queries/hooks";
import { describeActivity } from "./activity";

/** Where the user says what to build. Disabled until the planner exists. */
function Composer() {
  return (
    <section className="flex min-w-0 flex-col gap-2" aria-labelledby="composer-title">
      <h2 id="composer-title" className="text-base font-bold">
        What do you want to build or change?
      </h2>
      <Textarea
        rows={4}
        disabled
        aria-labelledby="composer-title"
        aria-describedby="composer-note"
        className="disabled:cursor-not-allowed disabled:opacity-55"
        placeholder="Send customers a reminder three days before an invoice is due"
      />
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <Button variant="quiet" disabled>
          <Icon name="image" />
          Attach
        </Button>
        <span id="composer-note" className="min-w-0 flex-1 text-fg2">
          Planning is not available yet.
        </span>
        <Button variant="primary" disabled>
          Continue
        </Button>
      </div>
    </section>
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

/** A project's first tab: ask for work, see what happened, and the headline numbers. */
export function Overview({ project }: { project: Project }) {
  return (
    <div className="cols grid-cols-[minmax(0,1.7fr)_minmax(0,1fr)] gap-10">
      <div className="flex min-w-0 flex-col gap-6">
        <Composer />
        <Section title="Activity">
          <Activity projectId={project.id} />
        </Section>
      </div>
      <div className="flex min-w-0 flex-col gap-6">
        <ProjectStats project={project} />
        <Section title="Running">
          <SectionEmpty>This project&apos;s running tasks show up here.</SectionEmpty>
        </Section>
        <Section title="Instructions in effect">
          <SectionEmpty>Rules, skills and hooks from your library will be listed here.</SectionEmpty>
        </Section>
      </div>
    </div>
  );
}
