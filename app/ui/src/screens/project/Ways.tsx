import { useState } from "react";
import { useNavigate } from "react-router";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { SendKey } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { taskPath } from "@/lib/tasks";
import { suggestWay, taskWay, ways, type Way } from "@/lib/ways";
import { useDoRequest, useHealth } from "@/queries/hooks";
import { BranchPicker } from "./BranchPicker";
import { useTrustFirst } from "./plan/useTrustFirst";

/** The ways to do a request: quick, as one task, or with a plan. The one that fits by its look is marked. */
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
  const { withTrust, dialog } = useTrustFirst(project);
  const isEmpty = !text.trim();
  const fits = isEmpty ? "plan" : suggestWay(text);
  const off = disabled || claudeMissing || isEmpty || run.isPending;
  const go = (way: Exclude<Way, "plan">) =>
    withTrust(() => run.mutate({ request: text, way: taskWay(way, withChecks) }, { onSuccess: (task) => navigate(taskPath(task)) }));
  const look = (way: Way) => (way === fits ? ({ variant: "primary", "data-send": true } as const) : {});
  return (
    <div className="flex min-w-0 flex-1 basis-full flex-col gap-2">
      {planNote && <p className="text-fg2">{planNote}</p>}
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 basis-60 text-fg2">
          {isEmpty ? "Claude Code reads the project first. It changes nothing." : `Fits by its size: ${fits === "plan" ? planLabel : ways[fits].button}. ${ways[fits].what}`}
        </span>
        {/* The plan is first: it changes nothing, whoever presses Enter too early. */}
        <Button {...look("plan")} title={ways.plan.what} disabled={off} onClick={onPlan}>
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
      {/* Below the buttons: Tab goes from the box to what sends its words. */}
      {!isEmpty && !disabled && <BranchPicker project={project} request={text} />}
      {run.error && (
        <p role="alert" className="wrap-anywhere text-failed">
          It did not start. {errorMessage(run.error)}
        </p>
      )}
      {dialog}
    </div>
  );
}
