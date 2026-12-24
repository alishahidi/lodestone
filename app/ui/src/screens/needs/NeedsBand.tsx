import { useRef, useState, type ReactNode } from "react";
import { Link } from "react-router";
import type { FinishedPlan, WaitingPlan, WorkItem } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { MarkdownLine } from "@/components/Markdown";
import { StatusLabel, type Status } from "@/components/Status";
import { plural } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useHoldFocus } from "@/lib/useHoldFocus";
import { useSettled } from "@/lib/useSettled";
import { finishedId, finishedPath, type Waiting } from "@/lib/waiting";
import { useLater } from "@/stores/later";
import { Asks } from "../project/task/Asks";
import { FinishBranch } from "../project/branches/FinishBranch";
import { Decide } from "../project/task/Decide";
import { RollBackSteps } from "../project/task/RollBackSteps";

/** Most that shows until the user asks for all. */
const FIRST = 2;

/** One thing that needs the user: what it is, why in full, and what can be done. */
function Row({ label, status, title, text, children }: { label: string; status: Status; title: ReactNode; text: string; children: ReactNode }) {
  return (
    <section className="band items-start!" aria-label={label}>
      <div className="flex min-w-60 flex-1 flex-col gap-1 [overflow-wrap:anywhere]">
        <div>
          <StatusLabel status={status} className="mr-2" />
          {title}
        </div>
        <p className="whitespace-pre-wrap text-fg2">{text}</p>
      </div>
      <div className="flex min-w-0 flex-wrap items-center gap-2">{children}</div>
    </section>
  );
}

function whyStopped({ task, circles }: WorkItem): string {
  if (task.status_reason) return task.status_reason;
  if (!circles) return "It goes on only when you decide.";
  return `The same error came back ${plural(circles.count, "time")}${circles.error ? `: "${circles.error}"` : "."}`;
}

function NeedsTask({ item, isNamed }: { item: WorkItem; isNamed: boolean }) {
  const { task, project, circles } = item;
  // It appears by itself and pushes down what the user may be about to click.
  const wait = !useSettled();
  return (
    <Row
      label={`${task.key} needs you`}
      status={task.status}
      title={
        <>
          <Link className="lk font-bold" to={taskPath(task)}>
            {task.key}
          </Link>{" "}
          <bdi>
            <MarkdownLine text={task.title} />
          </bdi>
          {isNamed && <span className="text-fg2"> in {project}</span>}
        </>
      }
      text={whyStopped(item)}
    >
      {circles && <RollBackSteps task={task} circles={circles} wait={wait} />}
      <Decide task={task} wait={wait} />
      <LinkButton variant="quiet" to={taskPath(task)} aria-label={`Open ${task.key}`}>
        Open
      </LinkButton>
    </Row>
  );
}

function NeedsApproval({ plan }: { plan: WaitingPlan }) {
  return (
    <Row label={`The plan of ${plan.name} needs you`} status="awaiting_approval" title={<b>The plan of {plan.name}</b>} text="It is written and waits for your approval. Nothing starts before that.">
      <LinkButton to={`/p/${plan.id}/plan`} aria-label={`Review the plan of ${plan.name}`}>
        Review
      </LinkButton>
    </Row>
  );
}

/** What is to say about the commits of a finished plan. */
export const mergeText = ({ branch, is_seen }: FinishedPlan) =>
  `Its commits are on the branch ${branch}${is_seen ? ", and not in your own branch yet." : ". Lodestone cannot see whether it is merged."}`;

function NeedsMerge({ plan }: { plan: FinishedPlan }) {
  const sayLater = useLater((s) => s.sayLater);
  const wait = !useSettled();
  const what = plan.request_id ? "request" : "plan";
  return (
    <section className="li flex-wrap" aria-label={`The finished ${what} of ${plan.project} needs you`}>
      <p className="min-w-60 flex-1 text-fg2 [overflow-wrap:anywhere]">
        <StatusLabel status="completed" className="mr-2" />
        <b>A {what} of {plan.project} is finished.</b> {mergeText(plan)}
      </p>
      {plan.base && plan.finish !== "keep" && <FinishBranch projectId={plan.project_id} name={plan.branch} base={plan.base} finish={plan.finish} wait={wait} />}
      <LinkButton variant="quiet" to={finishedPath(plan)} aria-label={`Look at the finished ${what} of ${plan.project}`}>
        Look at it
      </LinkButton>
      <Button variant="quiet" aria-label={`Not now: the finished ${what} of ${plan.project}`} aria-disabled={wait} onClick={() => wait || sayLater(finishedId(plan))}>
        Not now
      </Button>
    </section>
  );
}

function One({ waiting, isNamed }: { waiting: Waiting; isNamed: boolean }) {
  if (waiting.kind === "ask") return <Asks asks={[waiting.ask]} className="rounded" named />;
  if (waiting.kind === "task") return <NeedsTask item={waiting.item} isNamed={isNamed} />;
  if (waiting.kind === "plan") return <NeedsApproval plan={waiting.plan} />;
  return <NeedsMerge plan={waiting.plan} />;
}

/**
 * Says what needs the user, each with its reason in full and what can be done. It stays until that is done. `isNamed` says of
 * which project each task is. The sidebar tells a screen reader when something comes.
 */
export function NeedsBand({ waiting, isNamed = false }: { waiting: Waiting[]; isNamed?: boolean }) {
  const [isAll, setAll] = useState(false);
  const band = useRef<HTMLDivElement>(null);
  const shown = isAll ? waiting : waiting.slice(0, FIRST);
  const hold = useHoldFocus(band, waiting.map((w) => w.id).join());
  if (waiting.length === 0) return null;
  return (
    <div ref={band} tabIndex={-1} role="region" aria-label="Needs you" className="flex min-w-0 shrink-0 flex-col gap-2 outline-none" {...hold}>
      {shown.map((one) => (
        <One key={one.id} waiting={one} isNamed={isNamed} />
      ))}
      {waiting.length > FIRST && (
        <Button variant="quiet" className="self-start" aria-expanded={isAll} onClick={() => setAll(!isAll)}>
          {isAll ? `Show the first ${FIRST}` : `Show all ${waiting.length}`}
        </Button>
      )}
    </div>
  );
}
