import { useState } from "react";
import { useNavigate } from "react-router";
import type { Project, Related, TaskWay, Understood } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Menu } from "@/components/Menu";
import { StatusLabel } from "@/components/Status";
import { SendKey } from "@/components/WriteBox";
import { errorMessage, isAppError } from "@/lib/errors";
import { taskPath } from "@/lib/tasks";
import { wholeRequest } from "@/lib/request";
import { useBox, type Mode } from "@/stores/box";
import { hasMerge, isWalk } from "@/lib/walks";
import { suggestWay, taskWay, ways, type Way } from "@/lib/ways";
import { useDoRequest, useHealth } from "@/queries/hooks";
import { useStopReadingRequest, useUnderstand } from "@/queries/understand";
import { useStartWalk, useWalkEnds } from "@/queries/walks";
import { usePlanning } from "@/stores/planning";
import { useUnderstood } from "@/stores/understood";
import { Elapsed, progressText } from "./plan/Progress";
import { isReady, useOtherMerges } from "./OtherMerges";
import { useTrustFirst } from "./plan/useTrustFirst";
import { MergeLine } from "./MergeLine";
import { requestPath } from "@/lib/walks";
import { UnderstoodCard } from "./Understood";

/** The same button, whether the user or Claude Code said that only an answer is wanted. */
const ANSWER = "Get the answer";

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
  if (steps.length === 0) return "One session writes it, and it is in Documents afterwards. Nothing is pushed.";
  const first = has("get", "merge") ? "The merge is made in a copy and tested. Your branch gets it last, and only when nothing speaks against it." : "All steps run one after the other.";
  return has("push", "pull_request", "commit") ? `${first} You click yourself to commit, to push, and for a pull request.` : `${first} Nothing is pushed.`;
}

/**
 * How a request goes on. Claude Code first says what it understood, and the user corrects it or starts it. Who knows the way
 * already takes it at once: quick, as one task, or with a plan.
 */
export function Ways({ project, text, mode = "ask", related, planLabel, planNote, disabled, onPlan, onStarted, onText }: {
  project: Project;
  text: string;
  /** Other words come into the box: the whole prompt, as the user changed it. */
  onText: (text: string) => void;
  /** Whether it is shown first what happens. */
  mode?: Mode;
  /** What was found for the words by rules. */
  related?: Related;
  /** Work began, so the words are used. */
  onStarted?: () => void;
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
  const about = useBox((s) => s.about[project.id]);
  const setAbout = useBox((s) => s.setAbout);
  const edited = useUnderstood((s) => s.edited[project.id]);
  const edit = useUnderstood((s) => s.edit);
  const written = wholeRequest(text, answer, said, about);
  /** The prompt as the user changed it, as long as it is about the same answer. */
  const whole = edited?.of === written ? edited.text : written;
  const isChanged = whole !== written;
  const isOver = () => {
    keep(project.id, undefined);
    edit(project.id, undefined);
    setAbout(project.id, undefined);
    onStarted?.();
  };
  const has = (step: "change" | "answer") => answer?.steps.some((s) => s.step === step) ?? false;
  const walks = answer !== undefined && isWalk(answer);
  const startWalk = useStartWalk(project.id);
  const ends = useWalkEnds(project.id, walks ? answer : undefined);
  const isMerge = walks && hasMerge(answer);
  /** The branches that the user chose in other projects, by the name of the project. */
  const [into, setInto] = useState<Record<string, string>>({});
  const others = useOtherMerges(project, answer, into);
  const isOpen = !others.every(isReady);
  const isBusy = run.isPending || understand.isPending || startWalk.isPending;
  const off = disabled || claudeMissing || isEmpty;
  const start = (way: TaskWay, request = whole) =>
    withTrust(() => run.mutate({ request, typed: text, way }, { onSuccess: (task) => (isOver(), navigate(taskPath(task))) }));
  /** Works through all steps. How a change is done fits its size, and a plan is for a request of its own. */
  const begin = (understood: Understood, request = whole) =>
    withTrust(() =>
      startWalk.mutate(
        { request, typed: text, understood, way: suggestWay(text) === "quick" ? taskWay("quick", true) : taskWay("normal", false), ends: isMerge ? (ends.data ?? null) : null, others },
        { onSuccess: (view) => (isOver(), navigate(requestPath(view))) },
      ),
    );
  /** Understands it and begins at once. What is unclear, and what only the user clicks, is still shown first. */
  const goNow = () =>
    understand.mutate(
      { request: text, correction: "", before: null, related },
      {
        onSuccess: ({ answer: heard }) => {
          const request = wholeRequest(text, heard, [], about);
          const does = (step: "change" | "answer") => heard.steps.some((s) => s.step === step);
          // Which branch gets a merge is always seen first.
          if (heard.question || hasMerge(heard)) return;
          if (isWalk(heard)) return begin(heard, request);
          if (does("answer")) return start("answer", request);
          if (!does("change") || heard.steps.length > 1) return;
          const way = suggestWay(text);
          if (way === "plan") return onPlan(request);
          start(taskWay(way, way === "quick"), request);
        },
      },
    );
  // The plan is first: it changes nothing, whoever presses Enter too early.
  const all: { way: Way | "checked"; label: string; note: string; onSelect: () => void }[] = [
    { way: "plan", label: planLabel, note: ways.plan.what, onSelect: () => (isOver(), onPlan(whole)) },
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
        : mode === "go"
          ? "It begins at once. Pushes, and merges with something to look at, still wait for you."
          : mode === "answer"
            ? "One session reads and answers. No file is changed."
            : "Claude Code first says what it understood. It changes nothing.";
  /** The steps were understood of other words, so the changed ones are read first. */
  const readAgain = () => {
    const request = whole.trim();
    if (!request) return;
    onText(request);
    understand.mutate({ request, correction: "", before: null, related });
  };
  const why = isOpen ? "Choose the branch of each project first, and trust it" : isMerge && !ends.data ? "Lodestone must know which branch gets the merge" : undefined;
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
            onClick={() => (main ? main.onSelect() : mode === "answer" ? start("answer") : mode === "go" ? goNow() : understand.mutate({ request: text, correction: "", before: null, related }))}
          >
            {main?.label ?? (mode === "go" ? "Do it" : mode === "answer" ? ANSWER : "Continue")}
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
          onCorrect={(correction) => understand.mutate({ request: text, correction, before: answer, related })}
          prompt={whole}
          onPrompt={(words) => edit(project.id, { of: written, text: words })}
          merge={isMerge && <MergeLine ends={ends.data ?? null} error={ends.error} />}
          others={others}
          onInto={(name, branch) => setInto({ ...into, [name]: branch })}
          onWithout={(name) => {
            useBox.getState().pick(project.id, name, false);
            keep(project.id, { request: text, said, answer: { ...answer, projects: answer.projects?.filter((p) => p.name !== name) } });
          }}
        >
          {/* Without steps something is unclear. Who does not want to answer can still choose a way. */}
          {!walks && (has("change") || answer.steps.length === 0) && direct}
          {walks && (
            <div className="flex min-w-0 flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 basis-60 text-fg2">{isChanged ? "You changed the prompt. Claude Code reads it again, and you see the new steps before anything starts." : promise(answer)}</span>
              <span className="ml-auto flex items-center gap-2">
                <SendKey />
                {isChanged ? (
                  <Button variant="primary" data-send busy={isBusy} disabled={off || !whole.trim()} onClick={readAgain}>Read it again</Button>
                ) : (
                  <Button variant="primary" data-send busy={isBusy} disabled={off || why !== undefined} why={why} onClick={() => begin(answer)}>Start</Button>
                )}
              </span>
            </div>
          )}
          {!walks && !has("change") && has("answer") && (
            <div className="flex min-w-0 flex-wrap items-center gap-2">
              <span className="min-w-0 flex-1 basis-60 text-fg2">One session reads and answers. No file is changed.</span>
              <span className="ml-auto flex items-center gap-2">
                <SendKey />
                <Button variant="primary" data-send busy={isBusy} disabled={off} onClick={() => start("answer")}>
                  {ANSWER}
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
