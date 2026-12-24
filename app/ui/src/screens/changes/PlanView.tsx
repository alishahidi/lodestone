import { Link } from "react-router";
import type { ChangePart, ChangeSet, ProjectSummary } from "@/bindings";
import { Button, DecideButton } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Markdown, MarkdownLine } from "@/components/Markdown";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { formatEstimate, plural } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useApproveChange, useChangeCheck } from "@/queries/changes";
import { useBranches } from "@/stores/branches";
import { SharedBranch, useSharedBranch } from "../project/SharedBranch";
import { LimitsLeft, LimitWarnings } from "../project/plan/PlanBudget";
import { TaskWords } from "../project/plan/RoadmapView";
import { useTrustAll } from "../project/plan/useTrustFirst";
import { EditPart } from "./EditPart";
import { TalkAboutPlan } from "./TalkAboutPlan";
import { changing, isFinished, nameIn, placeOf, projectsOf } from "./words";

interface PartProps {
  change: ChangeSet;
  part: ChangePart;
  place: string;
  number: number;
  name: string;
  isApproved: boolean;
}

/** What one project does, and when. */
function Part({ change, part, place, number, name, isApproved }: PartProps) {
  const { plan, task } = part;
  if (!plan) return null;
  return (
    <li className="li items-start! gap-4! py-3!">
      {task ? (
        <Link className="lk w-18 shrink-0 font-bold [overflow-wrap:anywhere]" to={taskPath(task)}>
          {task.key}
        </Link>
      ) : (
        <b aria-hidden className="w-6 shrink-0">
          {number}
        </b>
      )}
      <div className="flex min-w-0 flex-1 flex-col gap-1 [overflow-wrap:anywhere]">
        <p>
          <MarkdownLine text={task?.title ?? plan.title} />
        </p>
        <p className="text-fg2">
          <b>{name}</b>: <MarkdownLine text={part.why} />
        </p>
        <details>
          <summary className="lk">
            {plural(plan.acceptance_criteria.length, "criterion").replace("criterions", "criteria")}, about {formatEstimate(plan.token_estimate)} tokens
          </summary>
          <TaskWords task={plan} />
        </details>
      </div>
      <div className="flex w-32 shrink-0 flex-col items-end gap-1 text-right">
        {isApproved && (task ? <StatusLabel status={task.status} /> : <span className="text-fg3">deleted</span>)}
        <span className="text-xs text-fg2">{place}</span>
        {!isApproved && <EditPart change={change} projectId={part.project_id} name={name} plan={plan} />}
      </div>
    </li>
  );
}

/** What it is expected to use, and what speaks against starting it. */
function BeforeYouStart({ change, projects }: { change: ChangeSet; projects: ProjectSummary[] }) {
  const check = useChangeCheck(change);
  if (!check.data) {
    if (check.isError) return <ErrorState title="The budget could not be checked" error={check.error} onRetry={() => void check.refetch()} />;
    return <LoadingState label="Checking the budget" as="table" rows={5} />;
  }
  const { estimate, shared, parts } = check.data;
  const models = [...new Set(parts.map((p) => p.model))];
  return (
    <>
      <dl>
        <div className="li">
          <dt className="flex-1">Estimate</dt>
          <dd>about {formatEstimate(estimate)} tokens</dd>
        </div>
        <div className="li">
          <dt className="flex-1">{models.length === 1 ? "Model" : "Models"}</dt>
          <dd>{models.join(", ")}</dd>
        </div>
      </dl>
      <LimitsLeft check={shared} />
      <LimitWarnings check={shared} name="" />
      {parts.map((p) => (
        <LimitWarnings key={p.project_id} check={p.check} name={nameIn(projects, p.project_id)} isOneOfMany />
      ))}
    </>
  );
}

/** What the user can do with the plan. */
function Approve({ change, projects, onBack }: { change: ChangeSet; projects: ProjectSummary[]; onBack?: () => void }) {
  const approve = useApproveChange(change);
  const parts = changing(change);
  const { withTrust, dialog } = useTrustAll(projectsOf(parts, projects));
  const count = parts.length;
  const chosen = useBranches((s) => s.forAll[change.id]);
  const choose = useBranches((s) => s.chooseForAll);
  const own = projectsOf(parts, projects);
  const shared = useSharedBranch(own, change.request, chosen);
  const branch = shared.name;
  // A branch can only be switched in a project that the user trusts.
  const run = (start: boolean) => {
    const approves = () => approve.mutate({ start, branch });
    if (start || branch !== null) withTrust(approves);
    else approves();
  };
  return (
    <div className="flex min-w-0 flex-col gap-3 pt-4">
      {count > 0 && <SharedBranch projects={own} shared={shared} chosen={chosen} onChoose={(to) => choose(change.id, to)} />}
      {/* In a narrow window the main button is above the others, not below them. */}
      <div className="flex min-w-0 flex-wrap-reverse items-center justify-end gap-2">
        {onBack && (
          <Button variant="quiet" className="mr-auto" onClick={onBack}>
            Back
          </Button>
        )}
        {count > 0 && (
          <>
            <DecideButton busy={approve.isPending} off={branch === ""} onDecide={() => run(false)}>
              Approve only
            </DecideButton>
            <DecideButton variant="primary" busy={approve.isPending} off={branch === ""} onDecide={() => run(true)}>
              Approve and start
            </DecideButton>
          </>
        )}
      </div>
      {dialog}
      {approve.error && (
        <p role="alert" className="text-failed">
          Nothing was approved. {errorMessage(approve.error)}
        </p>
      )}
      {count > 0 && <p className="text-xs text-fg3">Each project gets its task. The work comes into its own folder, on this branch, and is not committed. A task starts when those before it are done.</p>}
    </div>
  );
}

/** Where an approved change set stands. */
function whatFollows(change: ChangeSet): string {
  if (isFinished(change)) return "All of its tasks are over.";
  const where = "The tasks are on the boards of their projects.";
  if (change.started_at == null) return `${where} Nothing works on them until you start them.`;
  return `${where} A task starts when those before it are done.`;
}

/** A planned change set, or an approved one with its tasks. */
export function PlanView({ change, projects, onBack }: { change: ChangeSet; projects: ProjectSummary[]; onBack?: () => void }) {
  const parts = changing(change);
  const same = change.parts.filter((p) => !p.plan);
  const name = (id: string) => nameIn(projects, id);
  const circle = parts.filter((p) => p.in_circle).map((p) => name(p.project_id));
  const isApproved = change.state === "approved";
  return (
    <div className="cols grid-cols-[minmax(0,1.7fr)_minmax(0,1fr)] pt-2">
      <div className="flex min-w-0 flex-col gap-6">
        <Section title={change.title} action={parts.length > 1 && <span className="text-fg3">Runs in this order</span>}>
          {parts.length === 0 && <p className="py-3 text-fg2">Claude Code looked into every project that you chose, and found nothing that has to change.</p>}
          <ol aria-label="What each project does">
            {parts.map((part, i) => (
              <Part key={part.project_id} change={change} part={part} number={i + 1} name={name(part.project_id)} place={placeOf(part, parts, name)} isApproved={isApproved} />
            ))}
          </ol>
          {circle.length > 0 && (
            <p className="pt-2 text-xs text-fg3">{circle.join(", ")} depend on each other, so they run one after the other.</p>
          )}
        </Section>
        {change.contract && (
          <Section title="What the projects agree on">
            <div className="pt-2">
              <Markdown text={change.contract} />
            </div>
          </Section>
        )}
        {same.length > 0 && (
          <Section title="Stay as they are" note={same.length}>
            <ul>
              {same.map((part) => (
                <li key={part.project_id} className="li items-start! [overflow-wrap:anywhere]">
                  <b className="w-32 shrink-0">{name(part.project_id)}</b>
                  <span className="min-w-0 flex-1 text-fg2">
                    <MarkdownLine text={part.why} />
                  </span>
                </li>
              ))}
            </ul>
          </Section>
        )}
      </div>
      <div className="flex min-w-0 flex-col gap-6">
      <Section title={isApproved ? "What comes next" : "Before you start"}>
        {isApproved ? (
          <div className="flex flex-col gap-3 pt-3 text-fg2">
            <p>{whatFollows(change)}</p>
            <Link className="lk self-start" to={{ search: "?step=live" }} replace>
              Open the live view
            </Link>
          </div>
        ) : (
          <>
            {parts.length > 0 && <BeforeYouStart change={change} projects={projects} />}
            <Approve change={change} projects={projects} onBack={onBack} />
          </>
        )}
      </Section>
      {!isApproved && <TalkAboutPlan change={change} />}
      </div>
    </div>
  );
}
