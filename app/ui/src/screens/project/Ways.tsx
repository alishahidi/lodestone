import { useState } from "react";
import { useNavigate } from "react-router";
import type { Project, TaskWay } from "@/bindings";
import { Button } from "@/components/Button";
import { SendKey } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { taskPath } from "@/lib/tasks";
import { suggestWay, taskWay, ways, type Way } from "@/lib/ways";
import { useDoRequest, useHealth } from "@/queries/hooks";
import { useUnderstand } from "@/queries/understand";
import { useUnderstood } from "@/stores/understood";
import { BranchPicker } from "./BranchPicker";
import { useTrustFirst } from "./plan/useTrustFirst";
import { UnderstoodCard } from "./Understood";

/**
 * How a request goes on. Claude Code first says what it understood, and the user corrects it or starts it. Who knows the way
 * already takes it at once: quick, as one task, or with a plan.
 */
export function Ways({ project, text, planLabel, planNote, disabled, onPlan }: {
  project: Project;
  text: string;
  /** What the button for a plan says. */
  planLabel: string;
  /** What the user should know about a plan here. */
  planNote?: string;
  disabled: boolean;
  onPlan: () => void;
}) {
  const navigate = useNavigate();
  const claudeMissing = useHealth().data?.claude.found === false;
  const [withChecks, setWithChecks] = useState(false);
  const run = useDoRequest(project.id);
  const understand = useUnderstand(project.id);
  const known = useUnderstood((s) => s.known[project.id]);
  const keep = useUnderstood((s) => s.keep);
  const { withTrust, dialog } = useTrustFirst(project);
  const isEmpty = !text.trim();
  /** What was understood of other words says nothing about these. */
  const answer = !isEmpty && known?.request === text ? known.answer : undefined;
  const has = (step: "change" | "answer") => answer?.steps.some((s) => s.step === step) ?? false;
  const off = disabled || claudeMissing || isEmpty || run.isPending || understand.isPending;
  const start = (way: TaskWay) =>
    withTrust(() => run.mutate({ request: text, way }, { onSuccess: (task) => (keep(project.id, undefined), navigate(taskPath(task))) }));
  const go = (way: Exclude<Way, "plan">) => start(taskWay(way, withChecks));
  const plan = () => (keep(project.id, undefined), onPlan());
  const send = { variant: "primary", "data-send": true } as const;
  // Before it is understood, the way that asks is the usual one.
  const fits = answer ? suggestWay(text) : null;
  const look = (way: Way) => (way === fits ? send : {});
  const direct = (
    <div className="flex min-w-0 flex-wrap items-center gap-2">
      <span className="min-w-0 flex-1 basis-60 text-fg2">
        {fits ? `Fits by its size: ${fits === "plan" ? planLabel : ways[fits].button}. ${ways[fits].what}` : "Claude Code first says what it understood. It changes nothing."}
      </span>
      {!answer && (
        <Button {...send} title="You see the steps, and can correct them before anything starts." disabled={off} onClick={() => understand.mutate({ request: text, correction: "", before: null })}>
          {understand.isPending ? "Reading it" : "Continue"}
        </Button>
      )}
      {/* The plan is first: it changes nothing, whoever presses Enter too early. */}
      <Button {...look("plan")} title={ways.plan.what} disabled={off} onClick={plan}>
        {planLabel}
      </Button>
      <Button {...look("normal")} title={ways.normal.what} disabled={off} onClick={() => go("normal")}>
        {ways.normal.button}
      </Button>
      <Button {...look("quick")} title={ways.quick.what} disabled={off} onClick={() => go("quick")}>
        {run.isPending ? "Starting" : ways.quick.button}
      </Button>
      <SendKey />
      <label className="ck text-fg2">
        <input type="checkbox" checked={withChecks} disabled={off} onChange={(e) => setWithChecks(e.target.checked)} />
        Quick with checks
      </label>
    </div>
  );
  return (
    <div className="flex min-w-0 flex-1 basis-full flex-col gap-2">
      {planNote && <p className="text-fg2">{planNote}</p>}
      {answer ? (
        <UnderstoodCard
          key={JSON.stringify(answer)}
          project={project}
          answer={answer}
          isAsking={understand.isPending}
          error={understand.error}
          onCorrect={(correction) => understand.mutate({ request: text, correction, before: answer })}
        >
          {/* Without steps something is unclear. Who does not want to answer can still choose a way. */}
          {(has("change") || answer.steps.length === 0) && (
            <>
              {direct}
              <BranchPicker project={project} request={text} />
            </>
          )}
          {!has("change") && has("answer") && (
            <div className="flex min-w-0 flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 basis-60 text-fg2">One session reads and answers. No file is changed.</span>
              <Button {...send} disabled={off} onClick={() => start("answer")}>
                {run.isPending ? "Starting" : "Get the answer"}
              </Button>
              <SendKey />
            </div>
          )}
        </UnderstoodCard>
      ) : (
        <>
          {direct}
          {/* Below the buttons: Tab goes from the box to what sends its words. */}
          {!isEmpty && !disabled && <BranchPicker project={project} request={text} />}
          {understand.error && (
            <p role="alert" className="wrap-anywhere text-failed">
              It was not understood. {errorMessage(understand.error)} You can still choose a way yourself.
            </p>
          )}
        </>
      )}
      {run.error && (
        <p role="alert" className="wrap-anywhere text-failed">
          It did not start. {errorMessage(run.error)}
        </p>
      )}
      {dialog}
    </div>
  );
}
