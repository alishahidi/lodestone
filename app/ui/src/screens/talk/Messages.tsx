import { useEffect, useState, type ReactNode } from "react";
import type { LinkedProject, Project, WalkStep, WalkView } from "@/bindings";
import { Button, DecideButton, LinkButton } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { Markdown } from "@/components/Markdown";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { WhatItDoes } from "@/components/WhatItDoes";
import { errorMessage, isAppError } from "@/lib/errors";
import { ownWords } from "@/lib/request";
import { needsPerson } from "@/lib/tasks";
import type { Point as TalkPoint } from "@/lib/talk";
import { hasTask, sortNames, stepNames, stepNotes, stepStatus, verdictWords } from "@/lib/walks";
import { useMergeDraft } from "@/queries/git";
import { useTask } from "@/queries/hooks";
import { useAskWalk, useIsAsking, useRepeatStep, useWalkAction } from "@/queries/walks";
import { takeAsk } from "@/stores/talks";
import { Asks } from "../project/task/Asks";
import { Decide } from "../project/task/Decide";
import { RunLog } from "../project/task/RunLog";
import { lastShown } from "../project/task/runs";
import { CheckRow } from "../project/task/Verifier";
import { Files, Fits, Safety } from "./Found";
import { Point } from "./Point";
import type { Shown } from "./shown";

/** What a talk can do with a point. */
export interface TalkActs {
  project: Project;
  /** Shows something beside the talk. */
  onShow: (shown: Shown) => void;
  /** Begins another way right before this message. */
  onAnother: (view: WalkView) => void;
}

type Of<K extends TalkPoint["kind"]> = Extract<TalkPoint, { kind: K }>;
interface Place {
  isFirst: boolean;
  isLast: boolean;
}

/** What became of another project that belongs to a request. Only a merge reads one, and it says when it could not. */
function readWords({ steps, merge }: WalkView["walk"], { name, changes }: LinkedProject): string {
  if (changes) return "Not changed from here";
  const fits = merge && steps.find((s) => s.kind === "fits");
  const isUnread = (step?: WalkStep) => step?.unread?.some((u) => u.project === name);
  if (!fits || fits.state === "skipped" || isUnread(fits)) return "Named, but not read";
  // Rules looked for its settings all the same.
  if (isUnread(steps.find((s) => s.kind === "safe"))) return "Not read by Claude Code";
  return fits.state === "done" ? "Also read" : "Also reads";
}

/** The words of the user, as they wrote them. */
export function You({ point: { view }, acts, ...place }: { point: Of<"you">; acts: TalkActs } & Place) {
  const { walk } = view;
  const words = ownWords(walk.request);
  return (
    <Point dot="you" label="You" {...place}>
      <p dir="auto" className="said">{words}</p>
      <Button variant="quiet" className="back" title="Try another way from here. This talk stays as it is." onClick={() => acts.onAnother(view)}>
        <Icon name="undo" />
        Another way from here
      </Button>
      {(walk.linked ?? []).length > 0 && (
        <ul aria-label="Other projects" className="pt-1 text-xs text-fg2">{walk.linked?.map((l) => <li key={l.id}>{readWords(walk, l)}: <b>{l.name}</b>. <bdi>{l.why}</bdi></li>)}</ul>
      )}
      {words !== walk.request && (
        <details className="min-w-0">
          <summary className="min-h-6 w-fit cursor-pointer text-xs text-fg2">The whole prompt</summary>
          <p dir="auto" className="whitespace-pre-wrap text-fg2">{walk.request}</p>
        </details>
      )}
    </Point>
  );
}

export function Split({ point }: { point: Of<"split"> }) {
  return <Point bend="leaves"><p className="where">{point.words}</p></Point>;
}

export function Join({ point, isLast }: { point: Of<"join">; isLast: boolean }) {
  return <Point bend={point.isIn ? "returns" : "ends"} dot={point.isIn ? "full" : "plain"} isLast={isLast}><p className={point.isIn ? "where" : "text-xs text-fg2"}>{point.words}</p></Point>;
}

/** The names of what comes after it, so that nobody waits for something unknown. */
export function Later({ point, isLast }: { point: Of<"later">; isLast: boolean }) {
  return (
    <Point isAside={point.isAside} isLast={isLast} label="What comes after it">
      <p className="text-fg2">{`Then: ${point.steps.map((s) => stepNames[s.kind]).join(", ")}`}</p>
    </Point>
  );
}

/** A line that opens what is behind it. */
function Fold({ status, line, isOpen: opens = false, children }: { status: WalkStep; line: ReactNode; isOpen?: boolean; children?: ReactNode }) {
  const [isOpen, setOpen] = useState(opens);
  const mark = <StatusLabel status={stepStatus(status)} className="items-baseline whitespace-normal"><span dir="auto">{line}</span></StatusLabel>;
  if (!children) return mark;
  return (
    <>
      <button type="button" className="inline-flex min-h-6 max-w-full cursor-pointer items-center gap-2 text-left" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
        {mark}
        <Icon name={isOpen ? "chevd" : "chev"} />
      </button>
      {isOpen && <div className="flex min-w-0 flex-col items-start gap-2 pt-2 leading-5 *:max-w-full">{children}</div>}
    </>
  );
}

/** The newest that the session of a task says and does, with its questions. */
function TaskAtWork({ taskId }: { taskId: string }) {
  const detail = useTask(taskId).data;
  if (!detail) return null;
  const run = lastShown(detail.runs);
  const unread = detail.messages.filter((m) => !m.heard_at);
  return (
    <>
      <Asks asks={detail.asks} announce />
      {run && <WhatItDoes taskId={taskId} runId={run.id} isLive={run.ended_at == null} />}
      {unread.length > 0 && <ul aria-label="Messages that wait" className="text-xs text-fg2">{unread.map((m) => <li key={m.id} dir="auto" className="whitespace-pre-wrap">{`It reads this soon: ${m.text}`}</li>)}</ul>}
    </>
  );
}

function TaskLog({ taskId }: { taskId: string }) {
  const detail = useTask(taskId).data;
  return detail ? <RunLog task={detail.task} run={lastShown(detail.runs)} /> : null;
}

const isBad = (step: WalkStep) => step.checks.some((c) => c.status === "failed" || c.status === "unavailable") || (step.fits ?? []).some((f) => f.state === "missing");

/** The parts of a merge that a click shows beside the talk. */
const inMap = ["prepare", "changes", "fits", "safe", "test"];

export function Step({ point: { view, step, at, isAside }, acts, isLast }: { point: Of<"step">; acts: TalkActs; isLast: boolean }) {
  const { walk } = view;
  const again = useRepeatStep(walk.id, walk.project_id);
  const isLive = step.state === "running";
  const name = stepNames[step.kind];
  const land = walk.steps.find((s) => s.kind === "land");
  const isMerge = Boolean(walk.merge) && inMap.includes(step.kind);
  // What the branch has already is not looked at again, and what is stopped goes on only with "Go on".
  const canRepeat = ["fits", "safe", "test"].includes(step.kind) && walk.state !== "running" && walk.state !== "stopped" && (!isMerge || (land?.state !== "done" && land?.state !== "skipped"));
  const says = step.note?.trim();
  const dot = isLive ? "now" : step.state === "failed" ? "bad" : "plain";
  const isAnswer = step.kind === "answer" && step.state === "done";
  const body = (
    <>
      {step.files.length > 0 && sortNames.map(([sort, title]) => {
        const files = step.files.filter((f) => f.sort === sort);
        return files.length > 0 && <Files key={sort} title={title} files={files} />;
      })}
      {(step.fits ?? []).length > 0 && <Fits fits={step.fits ?? []} />}
      {step.checks.length > 0 && <ul className="w-full">{step.checks.map((c, i) => <CheckRow key={i} check={c} criteria={[]} />)}</ul>}
      {!isLive && step.run_id && <WhatItDoes runId={step.run_id} isLive={false} />}
      {!isLive && step.task_id && <TaskLog taskId={step.task_id} />}
    </>
  );
  const hasBody = step.files.length + (step.fits ?? []).length + step.checks.length > 0 || Boolean(step.run_id) || step.task_id != null;
  return (
    <Point dot={dot} isAside={isAside} isLast={isLast} label={name}>
      {isLive ? (
        <div className="flex min-w-0 flex-col gap-2" aria-current="step">
          <StatusLabel status="in_progress" className="whitespace-normal"><span><b>{name}</b> <span className="text-fg2">{stepNotes[step.kind]}</span></span></StatusLabel>
          {step.run_id && <WhatItDoes runId={step.run_id} isLive />}
          {step.task_id && <TaskAtWork taskId={step.task_id} />}
        </div>
      ) : (
        <>
          <Fold status={step} isOpen={isBad(step)} line={isAnswer || !says ? <b>{name}</b> : <><b>{name}.</b> <span className="text-fg2">{says}</span></>}>
            {hasBody && body}
          </Fold>
          {isAnswer && says && <div dir="auto" className="pt-2"><Markdown text={says} /></div>}
          {step.safety && <div className="pt-2"><Safety safety={step.safety} /></div>}
          {step.kind === "document" && step.document && step.state === "done" && (
            <button type="button" className="piece mt-2" onClick={() => acts.onShow({ kind: "document", walkId: walk.id })}>
              <Icon name="file" />
              <span className="min-w-0 flex-1"><b dir="auto" className="block">{step.words}</b><span dir="ltr" className="path">{step.document}</span></span>
              <span className="text-xs text-fg2">Open</span>
            </button>
          )}
          {step.kind === "change" && step.task_id && step.state === "done" && (
            <button type="button" className="piece mt-2" onClick={() => acts.onShow({ kind: "change", walkId: walk.id })}>
              <Icon name="commit" />
              <span className="min-w-0 flex-1"><b className="block">What it changed</b></span>
              <span className="text-xs text-fg2">Open</span>
            </button>
          )}
          {canRepeat && (
            <div className="flex flex-wrap items-center gap-2 pt-2">
              <Button variant={step.state === "failed" ? "default" : "quiet"} busy={again.isPending} onClick={() => again.mutate(at)}>
                <Icon name="retry" />
                {step.kind === "test" ? "Test again" : step.kind === "fits" ? "Compare again" : "Look again"}
              </Button>
              {again.error && <span role="alert" className="text-failed">{errorMessage(again.error)}</span>}
            </div>
          )}
        </>
      )}
    </Point>
  );
}

/** What stops a task, with what the user can say to it. */
function TaskNeeds({ taskId }: { taskId: string }) {
  const detail = useTask(taskId).data;
  if (!detail || !needsPerson(detail.task)) return null;
  return <Decide task={detail.task} isMain />;
}

/** It goes on only when the user says something: what is asked, why, and one button for each answer. */
export function Ask({ point: { view, step, isAside }, acts, isLast }: { point: Of<"ask">; acts: TalkActs; isLast: boolean }) {
  const { walk, verdict, why } = view;
  const { project } = acts;
  const act = useWalkAction(walk.id, walk.project_id);
  const draft = useMergeDraft(project.id).data;
  const isBusy = act.isPending;
  const isStopped = walk.state === "stopped";
  const isMerge = Boolean(walk.merge) && [...inMap, "land"].includes(step.kind);
  const isClash = step.kind === "prepare" && draft != null && draft.from === walk.merge?.from && draft.into === walk.merge.into;
  const leave = <Button variant="quiet" busy={isBusy} onClick={() => act.mutate("leave out")}>{isMerge ? "Do not merge" : "Leave it out"}</Button>;
  const buttons = () => {
    if (isStopped) return <><Button variant="primary" busy={isBusy} onClick={() => act.mutate("go on")}>Go on</Button>{leave}</>;
    if (step.kind === "land") {
      const isWrong = verdict === "not_ready";
      const isOpen = /not committed/.test(step.note ?? "");
      return (
        <>
          {/* The safe one is first. The other one grows when it asks, and must not push this one away under the pointer. */}
          <Button busy={isBusy} onClick={() => act.mutate("leave out")}>Do not merge</Button>
          {isOpen && <LinkButton to={`/p/${project.id}/code`}>Look at it and commit</LinkButton>}
          {isWrong ? (
            <SureButton variant="danger" sure="Merge it anyway, now" busy={isBusy} onConfirm={() => act.mutate("sure")}>Merge anyway</SureButton>
          ) : (
            <DecideButton variant="primary" busy={isBusy} onDecide={() => act.mutate("sure")}>{`Merge into ${walk.merge?.into ?? "the branch"}`}</DecideButton>
          )}
        </>
      );
    }
    if (step.agreed === false) return <><DecideButton variant="primary" busy={isBusy} onDecide={() => act.mutate("sure")}>Make the change</DecideButton>{leave}</>;
    if (step.kind === "plan") return <><Button variant="primary" onClick={() => acts.onShow({ kind: "plan", walkId: walk.id })}>Look at the plan</Button>{leave}</>;
    if (step.kind === "commit" || step.kind === "push" || step.kind === "pull_request") {
      return (
        <>
          <LinkButton variant="primary" to={`/p/${project.id}/${step.kind === "commit" ? "code" : `branches${walk.merge && step.kind === "push" ? `?at=${encodeURIComponent(walk.merge.into)}` : ""}`}`}>{step.kind === "commit" ? "Look at it and commit" : step.kind === "push" ? "Go and push" : "Go to the branch"}</LinkButton>
          <Button busy={isBusy} onClick={() => act.mutate("did it")}>I did it</Button>
          {leave}
        </>
      );
    }
    if (isClash) return <><Button variant="primary" onClick={() => acts.onShow({ kind: "conflict", walkId: walk.id })}>Decide which lines stay</Button>{leave}</>;
    return (
      <>
        {step.task_id && <TaskNeeds taskId={step.task_id} />}
        <Button variant={step.task_id ? "default" : "primary"} busy={isBusy} onClick={() => act.mutate("go on")}>{step.task_id ? "Go on" : "Try again"}</Button>
        {step.kind === "prepare" && walk.merge?.can_use_here && <Button busy={isBusy} title="The remote is not asked. What is newer there is not in the merge." onClick={() => act.mutate("use here")}>Use what is on this computer</Button>}
        {isMerge && ["fits", "safe", "test"].includes(step.kind) && <Button busy={isBusy} title="The merge then waits for your click." onClick={() => act.mutate("without the look")}>{step.kind === "test" ? "Go on without the tests" : "Go on without the look"}</Button>}
        {leave}
      </>
    );
  };
  const title = isStopped ? "It is stopped. Nothing is lost." : step.kind === "land" && verdict ? verdictWords[verdict].title : `${stepNames[step.kind]}: this needs you`;
  return (
    <Point dot="ask" isAside={isAside} isLast={isLast} label="This needs you">
      <section aria-label="This needs you" aria-current="step" className="flex min-w-0 flex-col gap-2 border-l-2 border-human pl-3">
        <b role="status">{title}</b>
        {!isStopped && step.note && <p dir="auto" className="whitespace-pre-wrap">{step.note}</p>}
        {step.kind === "land" && !isStopped && (why.length > 0 ? (
          <ul className="list-disc pl-5">{why.map((w) => <li key={w} dir="auto">{w}</li>)}</ul>
        ) : (
          <p className="text-fg2">Nothing was found that speaks against it. That is no promise: see above what was looked at.</p>
        ))}
        {/* A task that waits says what it changed until now, and what it did. */}
        {step.task_id && hasTask(step) && <TaskLog taskId={step.task_id} />}
        <div className="flex min-w-0 flex-wrap items-center gap-2">{buttons()}</div>
        {act.error && <p role="alert" className="text-failed">{errorMessage(act.error)}</p>}
      </section>
    </Point>
  );
}

export function Answer({ point: { talk, isFirst, isAside }, isLast }: { point: Of<"answer">; isLast: boolean }) {
  return (
    <>
      {!isFirst && <Point dot="you" isAside={isAside} label="You"><p dir="auto" className="said">{talk.question}</p></Point>}
      <Point isAside={isAside} isLast={isLast} label="Claude Code"><div dir="auto"><Markdown text={talk.answer} /></div></Point>
    </>
  );
}

/** A question that is being answered, or that was never answered. */
export function Reading({ view, isLast }: { view: WalkView; isLast: boolean }) {
  const { walk } = view;
  const ask = useAskWalk(walk.id);
  const isAsking = useIsAsking(walk.id);
  const { mutate } = ask;
  const isNew = walk.steps.length === 0 && walk.talk.length === 0;
  useEffect(() => {
    // The first words of a talk are its first question.
    if (isNew && takeAsk(walk.id)) mutate(walk.request);
  }, [isNew, mutate, walk.id, walk.request]);
  const stop = useWalkAction(walk.id, walk.project_id);
  if (isAsking) {
    return (
      <Point dot="now" isLast={isLast}>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <StatusLabel status="in_progress">Claude Code reads</StatusLabel>
          <Button variant="quiet" busy={stop.isPending} onClick={() => stop.mutate("stop")}>Stop</Button>
        </div>
      </Point>
    );
  }
  if (walk.steps.length > 0 || walk.talk.length > 0) return null;
  const isCancelled = isAppError(ask.error) && ask.error.code === "cancelled";
  return (
    <Point dot="ask" isLast={isLast} label="This needs you">
      <div className="flex min-w-0 flex-col items-start gap-2">
        <p>{ask.error && !isCancelled ? <span role="alert" className="text-failed">{errorMessage(ask.error)}</span> : "It was not answered."}</p>
        <Button onClick={() => ask.mutate(walk.request)}>Ask it again</Button>
      </div>
    </Point>
  );
}
