import { useNavigate } from "react-router";
import type { Project, TaskWay, Understood } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Menu } from "@/components/Menu";
import { StatusLabel } from "@/components/Status";
import { SendKey } from "@/components/WriteBox";
import { errorMessage, isAppError } from "@/lib/errors";
import { taskPath } from "@/lib/tasks";
import { wholeRequest } from "@/lib/request";
import { isWalk } from "@/lib/walks";
import { suggestWay, taskWay, ways, type Way } from "@/lib/ways";
import { useDoRequest, useHealth } from "@/queries/hooks";
import { useStopReadingRequest, useUnderstand } from "@/queries/understand";
import { useStartWalk } from "@/queries/walks";
import { usePlanning } from "@/stores/planning";
import { useUnderstood } from "@/stores/understood";
import { Elapsed, progressText } from "./plan/Progress";
import { useTrustFirst } from "./plan/useTrustFirst";
import { requestPath } from "./request/Requests";
import { UnderstoodCard } from "./Understood";

/** While Claude Code reads the request: what it does now, for how long, and the way to stop it. */
function ReadingRequest({ projectId }: { projectId: string }) {
  const run = usePlanning((s) => s.runs[projectId]);
  const stop = useStopReadingRequest(projectId);
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-2">
      <StatusLabel status="in_progress" className="whitespace-normal">{progressText(run, "Claude Code reads your request")}</StatusLabel>
      <Elapsed run={run} className="text-fg2 wrap-anywhere" />
      <Button variant="quiet" busy={stop.isPending || stop.isSuccess} onClick={() => stop.mutate()}>Stop</Button>
    </span>
  );
}

/** What pressing Start means, before it is pressed. */
function promise({ steps }: Understood): string {
  const has = (...all: string[]) => steps.some((s) => all.includes(s.step));
  const first = has("get", "merge") ? "The merge is made in a copy and tested. Your branch gets it last, and only when nothing speaks against it." : "All steps run one after the other.";
  return has("push", "pull_request", "commit") ? `${first} You click yourself to commit, to push, and for a pull request.` : `${first} Nothing is pushed.`;
}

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
  /** Begins a plan for the request, with everything that the user said about it. */
  onPlan: (request: string) => void;
}) {
  const navigate = useNavigate();
  const claudeMissing = useHealth().data?.claude.found === false;
  const run = useDoRequest(project.id);
  const understand = useUnderstand(project.id);
  const known = useUnderstood((s) => s.known[project.id]);
  const keep = useUnderstood((s) => s.keep);
  const { withTrust, dialog } = useTrustFirst(project);
  const isEmpty = !text.trim();
  /** What was understood of other words says nothing about these. */
  const answer = !isEmpty && known?.request === text ? known.answer : undefined;
  const said = answer ? (known?.said ?? []) : [];
  const whole = wholeRequest(text, answer, said);
  const has = (step: "change" | "answer") => answer?.steps.some((s) => s.step === step) ?? false;
  const walks = answer !== undefined && isWalk(answer);
  const startWalk = useStartWalk(project.id);
  const isBusy = run.isPending || understand.isPending || startWalk.isPending;
  const off = disabled || claudeMissing || isEmpty;
  const start = (way: TaskWay) =>
    withTrust(() => run.mutate({ request: whole, typed: text, way }, { onSuccess: (task) => (keep(project.id, undefined), navigate(taskPath(task))) }));
  /** Works through all steps. How a change is done fits its size, and a plan is for a request of its own. */
  const begin = (understood: Understood) =>
    withTrust(() =>
      startWalk.mutate(
        { request: whole, typed: text, understood, way: suggestWay(whole) === "quick" ? taskWay("quick", true) : taskWay("normal", false) },
        { onSuccess: (view) => (keep(project.id, undefined), navigate(requestPath(view))) },
      ),
    );
  // The plan is first: it changes nothing, whoever presses Enter too early.
  const all: { way: Way | "checked"; label: string; note: string; onSelect: () => void }[] = [
    { way: "plan", label: planLabel, note: ways.plan.what, onSelect: () => (keep(project.id, undefined), onPlan(whole)) },
    { way: "normal", label: ways.normal.button, note: ways.normal.what, onSelect: () => start(taskWay("normal", false)) },
    { way: "quick", label: ways.quick.button, note: ways.quick.what, onSelect: () => start(taskWay("quick", false)) },
    { way: "checked", label: "Do it now, with checks", note: "The same, and your checks run after it.", onSelect: () => start(taskWay("quick", true)) },
  ];
  // Before it is understood, the way that asks is the usual one.
  const fits = answer ? suggestWay([text, ...said.map((s) => s.words)].join("\n")) : null;
  const main = all.find((w) => w.way === fits);
  const note = claudeMissing
    ? "Claude Code is not found, so nothing can start."
    : isEmpty
      ? "Write what you want first."
      : main
        ? `Fits by its size. ${main.note}`
        : "Claude Code first says what it understood. It changes nothing.";
  const direct = (
    <div className="flex min-w-0 basis-full flex-wrap items-center gap-2">
      <span className="min-w-0 flex-1 basis-60 text-xs text-fg2">{understand.isPending ? <ReadingRequest projectId={project.id} /> : note}</span>
      <span className="ml-auto flex items-center gap-2">
        <SendKey />
        <span className="flex">
          <Button
            variant="primary"
            data-send
            className="rounded-r-none"
            title={main ? undefined : "You see the steps, and can correct them before anything starts."}
            busy={isBusy}
            disabled={off}
            onClick={() => (main ? main.onSelect() : understand.mutate({ request: text, correction: "", before: null }))}
          >
            {main?.label ?? "Continue"}
          </Button>
          <Menu
            label="Other ways"
            blocked={off || isBusy}
            items={all.filter((w) => w !== main)}
            trigger={
              <Button variant="primary" iconOnly className="w-8 rounded-l-none border-l-onfill/40" aria-label="Other ways" title="Other ways" disabled={off} aria-disabled={isBusy}>
                <Icon name="chevd" className="turn" />
              </Button>
            }
          />
        </span>
      </span>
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
          isStarted={walks}
          isAsking={understand.isPending}
          error={understand.error}
          onCorrect={(correction) => understand.mutate({ request: text, correction, before: answer })}
        >
          {/* Without steps something is unclear. Who does not want to answer can still choose a way. */}
          {!walks && (has("change") || answer.steps.length === 0) && direct}
          {walks && (
            <div className="flex min-w-0 flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 basis-60 text-fg2">{promise(answer)}</span>
              <span className="ml-auto flex items-center gap-2">
                <SendKey />
                <Button variant="primary" data-send busy={isBusy} disabled={off} onClick={() => begin(answer)}>Start</Button>
              </span>
            </div>
          )}
          {!walks && !has("change") && has("answer") && (
            <div className="flex min-w-0 flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 basis-60 text-fg2">One session reads and answers. No file is changed.</span>
              <span className="ml-auto flex items-center gap-2">
                <SendKey />
                <Button variant="primary" data-send busy={isBusy} disabled={off} onClick={() => start("answer")}>
                  Get the answer
                </Button>
              </span>
            </div>
          )}
        </UnderstoodCard>
      ) : (
        <>
          {direct}
          {understand.error && !(isAppError(understand.error) && understand.error.code === "cancelled") && (
            <p role="alert" className="wrap-anywhere text-failed">
              It was not understood. {errorMessage(understand.error)} You can still choose a way yourself.
            </p>
          )}
        </>
      )}
      {startWalk.error && (
        <p role="alert" className="wrap-anywhere text-failed">
          It did not start. {errorMessage(startWalk.error)}
        </p>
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
