import { useRef, useState, type ReactNode } from "react";
import { Link, useNavigate } from "react-router";
import type { WaitingPlan, WalkView, WorkItem } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { MarkdownLine } from "@/components/Markdown";
import { Moves } from "@/components/Moves";
import { StatusLabel, type Status } from "@/components/Status";
import { plural } from "@/lib/format";
import { taskPath } from "@/lib/tasks";
import { useHoldFocus } from "@/lib/useHoldFocus";
import { useSettled } from "@/lib/useSettled";
import { whoNeedsYou, type Waiting } from "@/lib/waiting";
import { progressOf, requestPath, titleOf } from "@/lib/walks";
import { Asks } from "../project/task/Asks";
import { Decide } from "../project/task/Decide";
import { RollBackSteps } from "../project/task/RollBackSteps";

/** Most that shows until the user asks for all. */
const FIRST = 2;

/** One thing that needs the user: what it is, why in full, and what can be done. */
function Row({ label, status, title, text, children }: { label: string; status: Status; title: ReactNode; text: string; children: ReactNode }) {
  return (
    <section className="band items-start!" aria-label={label}>
      <div className="flex min-w-60 flex-1 flex-col gap-1 [overflow-wrap:anywhere] max-[760px]:basis-full">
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
  const navigate = useNavigate();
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
          {isNamed && <> <span className="inline-block max-w-full align-bottom text-fg2">in {project}</span></>}
        </>
      }
      text={whyStopped(item)}
    >
      {circles && <RollBackSteps task={task} circles={circles} wait={wait} />}
      <Decide task={task} wait={wait} more={[{ label: "Open", note: "Its log, its change and its history", icon: "task", onSelect: () => void navigate(taskPath(task)) }]} />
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

/** A request that goes on only when the user looks at it. */
function NeedsWalk({ view }: { view: WalkView }) {
  const title = titleOf(view.walk.request);
  return (
    <Row label={`The request "${title}" needs you`} status="needs_human" title={<b><bdi>{title}</bdi></b>} text={view.walk.steps.find((s) => s.state === "needs_you")?.note ?? progressOf(view)}>
      <LinkButton to={requestPath(view)} aria-label={`Open the request: ${title}`}>
        Open
      </LinkButton>
    </Row>
  );
}

/** One thing that waits, with everything that can be done about it. */
export function One({ waiting, isNamed }: { waiting: Waiting; isNamed: boolean }) {
  if (waiting.kind === "ask") return <Asks asks={[waiting.ask]} className="rounded" named />;
  if (waiting.kind === "task") return <NeedsTask item={waiting.item} isNamed={isNamed} />;
  if (waiting.kind === "walk") return <NeedsWalk view={waiting.view} />;
  return <NeedsApproval plan={waiting.plan} />;
}

/**
 * Says what needs the user, each with its reason in full and what can be done. It stays until that is done. `isNamed` says of
 * which project each task is. With `isLine` several of them are one line until the user opens it, so that they push nothing away. The sidebar tells a screen reader when something comes.
 */
export function NeedsBand({ waiting, isNamed = false, isLine = false }: { waiting: Waiting[]; isNamed?: boolean; isLine?: boolean }) {
  const [isAll, setAll] = useState(false);
  const [isOpen, setOpen] = useState(false);
  // What stood here alone stays open when more comes: the user can be in the middle of it.
  if (isLine && waiting.length === 1 && !isOpen) setOpen(true);
  const canFold = isLine && waiting.length > 1;
  const isFolded = canFold && !isOpen;
  const band = useRef<HTMLDivElement>(null);
  const shown = isFolded ? [] : isAll || canFold ? waiting : waiting.slice(0, FIRST);
  const hold = useHoldFocus(band, waiting.map((w) => w.id).join());
  return (
    <Moves box={band} ids={waiting.map((w) => w.id)} order={shown.map((w) => w.id).join()}>
      {waiting.length > 0 && (
        <div ref={band} tabIndex={-1} role="region" aria-label="Needs you" className="flex min-w-0 shrink-0 flex-col gap-2 outline-none" {...hold}>
          {canFold && (
            <div className="band">
              <StatusLabel status="needs_human" className="min-w-0 flex-1"><span dir="auto" className="truncate">{whoNeedsYou(waiting)}</span></StatusLabel>
              <Button aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>{isOpen ? "Fold it" : "Look at them"}</Button>
            </div>
          )}
          {shown.map((one) => (
            <div key={one.id} data-move={one.id} className="min-w-0">
              <One waiting={one} isNamed={isNamed} />
            </div>
          ))}
          {!canFold && waiting.length > FIRST && (
            <Button variant="quiet" className="self-start" aria-expanded={isAll} onClick={() => setAll(!isAll)}>
              {isAll ? `Show the first ${FIRST}` : `Show all ${waiting.length}`}
            </Button>
          )}
        </div>
      )}
    </Moves>
  );
}
