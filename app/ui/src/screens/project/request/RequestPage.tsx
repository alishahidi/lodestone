import { useState } from "react";
import { useNavigate, useParams } from "react-router";
import type { BroughtFile, Project, SafetyAnswer, WalkStep, WalkView } from "@/bindings";
import { Button, DecideButton, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field } from "@/components/Field";
import { Markdown } from "@/components/Markdown";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { SureButton } from "@/components/SureButton";
import { WhatItDoes } from "@/components/WhatItDoes";
import { WriteBox } from "@/components/WriteBox";
import { errorMessage, isAppError } from "@/lib/errors";
import { plural } from "@/lib/format";
import { sortNames, stepNames, stepNotes, stepStatus, verdictWords, walkStatus } from "@/lib/walks";
import { useAskWalk, useDeleteWalk, useWalk, useWalkAction } from "@/queries/walks";
import { CheckRow } from "../task/Verifier";
import { NoRequest } from "./Requests";

/** So many files of a group are shown before the reader asks for all. */
const FEW = 5;

const changeWord = { new: "new", changed: "changed", deleted: "deleted" } as const;

function Files({ title, files }: { title: string; files: BroughtFile[] }) {
  const [isAll, setAll] = useState(false);
  const shown = isAll ? files : files.slice(0, FEW);
  return (
    <div className="min-w-0">
      <h4 className="text-xs text-fg2">{`${title} · ${files.length}`}</h4>
      <ul>
        {shown.map((f) => (
          <li key={f.path} className="flex min-w-0 flex-wrap gap-x-3">
            <span dir="ltr" className="path min-w-0 flex-1 basis-60 wrap-anywhere">{f.path}</span>
            <span className="shrink-0 text-fg2">{`${changeWord[f.change]}, +${f.added} −${f.removed}`}</span>
          </li>
        ))}
      </ul>
      {files.length > FEW && (
        <Button variant="quiet" aria-expanded={isAll} onClick={() => setAll(!isAll)}>{isAll ? "Show fewer" : `Show all ${files.length}`}</Button>
      )}
    </div>
  );
}

function Safety({ safety }: { safety: SafetyAnswer }) {
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div dir="auto" className="min-w-0 wrap-anywhere"><Markdown text={safety.text} /></div>
      {safety.risks.length > 0 && (
        <ul className="flex min-w-0 flex-col gap-2">
          {safety.risks.map((r, i) => (
            <li key={i} className="flex min-w-0 flex-col">
              <StatusLabel status={r.is_serious ? "failed" : "needs_human"} className="whitespace-normal">
                <span dir="auto" className="wrap-anywhere">{r.words}</span>
              </StatusLabel>
              {r.file && <span dir="ltr" className="path pl-5 wrap-anywhere">{r.file}</span>}
            </li>
          ))}
        </ul>
      )}
      {safety.not_checked.length > 0 && (
        <div>
          <h4 className="text-xs text-fg2">Not looked at</h4>
          <ul className="list-disc pl-5">{safety.not_checked.map((n) => <li key={n} dir="auto" className="wrap-anywhere">{n}</li>)}</ul>
        </div>
      )}
    </div>
  );
}

/** What a step found, below its line. */
function Found({ step, project }: { step: WalkStep; project: Project }) {
  const isLive = step.state === "running";
  return (
    <>
      {step.files.length > 0 && (
        <div className="flex min-w-0 flex-col gap-2">
          {sortNames.map(([sort, title]) => {
            const files = step.files.filter((f) => f.sort === sort);
            return files.length > 0 && <Files key={sort} title={title} files={files} />;
          })}
        </div>
      )}
      {step.safety && <Safety safety={step.safety} />}
      {step.checks.length > 0 && <ul>{step.checks.map((c, i) => <CheckRow key={i} check={c} criteria={[]} />)}</ul>}
      {step.run_id && <WhatItDoes runId={step.run_id} isLive={isLive} />}
      {step.task_id && <LinkButton className="self-start" to={`/p/${project.id}/board?task=${step.task_id}`}>{isLive ? "See it work" : "Open the task"}</LinkButton>}
    </>
  );
}

function Step({ step, number, project }: { step: WalkStep; number: number; project: Project }) {
  const isAnswer = step.kind === "answer" && step.state === "done";
  const note = step.note ?? (step.state === "waiting" || step.state === "running" ? stepNotes[step.kind] : null);
  return (
    <li className="flex min-w-0 flex-col gap-2 border-b border-line py-3" aria-current={step.state === "running" || step.state === "needs_you" ? "step" : undefined}>
      <div className="flex min-w-0 flex-wrap items-baseline gap-x-3">
        <span aria-hidden className="text-fg3">{number}</span>
        <h3 className="font-bold">{stepNames[step.kind]}</h3>
        <StatusLabel status={stepStatus(step)} />
        {step.words && <span dir="auto" className="min-w-0 text-fg2 wrap-anywhere">{step.words}</span>}
      </div>
      <div className="flex min-w-0 flex-col gap-2 pl-6 empty:hidden">
        {note && (isAnswer ? <div dir="auto" className="wrap-anywhere"><Markdown text={note} /></div> : <p dir="auto" className={step.state === "needs_you" ? "text-human wrap-anywhere" : "text-fg2 wrap-anywhere"}>{note}</p>)}
        <Found step={step} project={project} />
      </div>
    </li>
  );
}

/** The one thing that is next, and what else can be done. */
function Next({ view: { walk, verdict }, project }: { view: WalkView; project: Project }) {
  const act = useWalkAction(walk.id, walk.project_id);
  const step = walk.steps.find((s) => s.state === "needs_you") ?? walk.steps.find((s) => s.state === "waiting");
  const isBusy = act.isPending;
  if (walk.state === "done") return null;
  const code = `/p/${project.id}/code`;
  const buttons = () => {
    if (walk.state === "running") return <Button busy={isBusy} onClick={() => act.mutate("stop")}>Stop</Button>;
    if (walk.state === "stopped") return <Button variant="primary" busy={isBusy} onClick={() => act.mutate("go on")}>Go on</Button>;
    if (step?.kind === "land") {
      const isWrong = verdict === "not_ready";
      const word = `Merge into ${walk.merge?.into ?? "the branch"}`;
      return (
        <>
          {/* The safe one is first. The other one grows when it asks, and must not push this one away under the pointer. */}
          <Button busy={isBusy} onClick={() => act.mutate("leave out")}>Do not merge</Button>
          {isWrong ? (
            <SureButton variant="danger" sure="Merge it anyway, now" busy={isBusy} onConfirm={() => act.mutate("sure")}>Merge anyway</SureButton>
          ) : (
            <DecideButton variant="primary" busy={isBusy} onDecide={() => act.mutate("sure")}>{word}</DecideButton>
          )}
        </>
      );
    }
    if (step?.kind === "commit" || step?.kind === "push" || step?.kind === "pull_request") {
      const place = step.kind === "pull_request" ? `/p/${project.id}/branches` : code;
      return (
        <>
          <LinkButton variant="primary" to={place}>{step.kind === "commit" ? "Look at it and commit" : step.kind === "push" ? "Go and push" : "Go to the branch"}</LinkButton>
          <Button busy={isBusy} onClick={() => act.mutate("did it")}>I did it</Button>
          <Button variant="quiet" busy={isBusy} onClick={() => act.mutate("leave out")}>Leave it out</Button>
        </>
      );
    }
    return (
      <>
        {step?.kind === "prepare" && <LinkButton variant="primary" to={code}>Look at the lines</LinkButton>}
        <Button variant={step?.kind === "prepare" ? "default" : "primary"} busy={isBusy} onClick={() => act.mutate("go on")}>{step?.kind === "prepare" ? "Go on" : "Try again"}</Button>
        <Button variant="quiet" busy={isBusy} onClick={() => act.mutate("leave out")}>{step && walk.merge && ["prepare", "changes", "safe", "test"].includes(step.kind) ? "Do not merge" : "Leave it out"}</Button>
      </>
    );
  };
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-2">
      {buttons()}
      {act.error && <span role="alert" className="basis-full text-failed wrap-anywhere">{errorMessage(act.error)}</span>}
    </div>
  );
}

function Result({ view: { walk, verdict, why } }: { view: WalkView }) {
  if (!verdict || walk.state === "running") return null;
  const { status, title } = verdictWords[verdict];
  const land = walk.steps.find((s) => s.kind === "land");
  return (
    <section aria-label="The result" className="flex min-w-0 flex-col gap-1">
      <StatusLabel status={status}><b>{land?.state === "done" ? "Merged" : land?.state === "skipped" ? "Not merged" : title}</b></StatusLabel>
      {why.length > 0 ? (
        <ul className="list-disc pl-5">{why.map((w) => <li key={w} dir="auto" className="wrap-anywhere">{w}</li>)}</ul>
      ) : (
        <p className="text-fg2">Nothing was found that speaks against it. That is no promise: see what was looked at below.</p>
      )}
    </section>
  );
}

function Questions({ view: { walk } }: { view: WalkView }) {
  const ask = useAskWalk(walk.id);
  const [text, setText] = useState("");
  const cannot = !text.trim() || walk.state === "running";
  const send = () => cannot || ask.isPending || ask.mutate(text.trim(), { onSuccess: () => setText("") });
  const isCancelled = isAppError(ask.error) && ask.error.code === "cancelled";
  return (
    <Section title="Ask about it">
      <div className="flex min-w-0 flex-col gap-4 py-3">
        {walk.talk.map((t, i) => (
          <div key={i} className="flex min-w-0 flex-col gap-1">
            <p dir="auto" className="font-bold wrap-anywhere">{t.question}</p>
            <div dir="auto" className="wrap-anywhere"><Markdown text={t.answer} /></div>
          </div>
        ))}
        <Field label="Your question" error={ask.error && !isCancelled ? errorMessage(ask.error) : null}>
          {({ id, describedBy }) => (
            <WriteBox id={id} aria-describedby={describedBy} rows={2} enterSends value={text} onChange={setText} onSend={send} placeholder="What does the migration do?">
              <Button className="self-start" busy={ask.isPending} aria-disabled={cannot} onClick={send}>{ask.isPending ? "Claude Code reads" : "Ask"}</Button>
            </WriteBox>
          )}
        </Field>
        <p className="text-xs text-fg2">{walk.state === "running" ? "You can ask when the steps stand still." : "Claude Code reads and answers. Nothing changes."}</p>
      </div>
    </Section>
  );
}

/** One request: its words, what came of it, what is next, and its steps. */
export function RequestPage({ project }: { project: Project }) {
  const { walk: id = "" } = useParams();
  const navigate = useNavigate();
  const walk = useWalk(id);
  const remove = useDeleteWalk(project.id);
  const back = `/p/${project.id}/requests`;
  if (walk.isError && !walk.data) {
    if (isAppError(walk.error) && walk.error.code === "not_found") return <div className="flex flex-col items-start gap-2"><NoRequest /><LinkButton to={back}>All requests</LinkButton></div>;
    return <ErrorState title="Could not load this request" error={walk.error} onRetry={() => void walk.refetch()} />;
  }
  if (!walk.data) return <LoadingState as="list" label="Loading the request" rows={5} />;
  const view = walk.data;
  const { status, word } = walkStatus[view.walk.state];
  const done = view.walk.steps.filter((s) => s.state !== "waiting" && s.state !== "running" && s.state !== "needs_you").length;
  return (
    <article className="flex min-w-0 flex-col gap-4">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <LinkButton to={back}>All requests</LinkButton>
        <span role="status" className="flex items-center gap-2">
          <StatusLabel status={status}>{word}</StatusLabel>
          <span className="text-fg2">{`${done} of ${plural(view.walk.steps.length, "step")} over`}</span>
        </span>
        {view.walk.state !== "running" && (
          <span className="ml-auto">
            <SureButton sure="Delete it now" title="What it did stays, also in git." busy={remove.isPending} onConfirm={() => remove.mutate(id, { onSuccess: () => navigate(back) })}>Delete</SureButton>
          </span>
        )}
      </div>
      <h2 dir="auto" className="text-base whitespace-pre-wrap wrap-anywhere">{view.walk.request}</h2>
      {view.walk.merge && <p className="text-fg2 wrap-anywhere">{`${view.walk.merge.remote ? `${view.walk.merge.remote}/` : ""}${view.walk.merge.from} into ${view.walk.merge.into}`}</p>}
      <Result view={view} />
      <Next view={view} project={project} />
      {remove.error && <p role="alert" className="text-failed">{errorMessage(remove.error)}</p>}
      <Section title="Steps">
        <ol className="list-none">{view.walk.steps.map((s, i) => <Step key={i} step={s} number={i + 1} project={project} />)}</ol>
      </Section>
      <Questions view={view} />
    </article>
  );
}
