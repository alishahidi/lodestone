import { useEffect, useRef, useState } from "react";
import type { AskedQuestion, PlanDraft } from "@/bindings";
import { Button } from "@/components/Button";
import { WriteBox } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { useAnswerQuestion, useHealth, useOwnWords, usePlanningRun, useWritePlan } from "@/queries/hooks";
import { useDrafts } from "@/stores/drafts";
import { usePlanning } from "@/stores/planning";
import { Progress, RunError, StepTitle, useFocusAfterRun, useProgressText } from "./Progress";

const numbers = ["No", "One", "Two", "Three", "Four", "Five"];

function title(count: number): string {
  return `${numbers[count] ?? count} question${count === 1 ? "" : "s"} before planning`;
}

function Question({
  projectId,
  number,
  question,
  disabled,
  onAnswer,
  onWords,
}: {
  projectId: string;
  number: number;
  question: AskedQuestion;
  disabled: boolean;
  onAnswer: (answer: string) => void;
  onWords: (words: string) => void;
}) {
  const { asked, answer } = question;
  const own = answer && !asked.options.includes(answer) ? answer : "";
  return (
    <fieldset className="min-w-0 border-b border-line py-2">
      <legend className="float-left w-full font-bold [overflow-wrap:anywhere]">
        {number}. {asked.question}
      </legend>
      <div className="clear-both flex flex-wrap gap-x-6">
        {asked.options.map((option) => (
          <label key={option} className="ck min-w-0">
            <input
              type="radio"
              name={`question-${number}`}
              checked={answer === option}
              disabled={disabled}
              onChange={() => onAnswer(option)}
            />
            <span className="min-w-0 [overflow-wrap:anywhere]">
              {option} {option === asked.default_option && <span className="text-fg3">(default)</span>}
            </span>
          </label>
        ))}
      </div>
      <OwnWords key={asked.question} name={`plan-${projectId}-${asked.question}`} label={`My own answer to question ${number}`} placeholder="Or your own answer" value={own} disabled={disabled} onSave={onWords} />
    </fieldset>
  );
}

/** A box that keeps its words when the user leaves it, or with Ctrl+Enter. */
function OwnWords({ name, label, placeholder, value, disabled, rows = 1, onSave }: {
  /** Under which what is typed is kept, also when the app closes. */
  name: string;
  label: string;
  placeholder?: string;
  /** What is kept now. */
  value: string;
  disabled: boolean;
  rows?: number;
  onSave: (words: string) => void;
}) {
  const typed = useDrafts((s) => s.drafts[name]?.words) ?? null;
  const write = useDrafts((s) => s.write);
  const sent = useRef<string | null>(null);
  const save = () => {
    if (typed === null || typed.trim() === value) return;
    sent.current = typed;
    onSave(typed.trim());
  };
  // Forgotten when they are saved, but not what was typed since.
  useEffect(() => {
    const now = useDrafts.getState().drafts[name]?.words;
    if (now !== undefined && now === sent.current && now.trim() === value) write(name, { words: undefined });
  }, [name, value, write]);
  return (
    <div onBlur={save} className="clear-both min-w-0">
      <WriteBox aria-label={label} placeholder={placeholder} rows={rows} limit={4000} value={typed ?? value} readOnly={disabled} onChange={(words) => write(name, { words })} onSend={save} />
    </div>
  );
}

/** What Claude Code wants to know before it plans. What is not answered gets the default. */
export function QuestionsStep({ draft }: { draft: PlanDraft }) {
  const projectId = draft.project_id;
  const questions = draft.questions ?? [];
  const claudeMissing = useHealth().data?.claude.found === false;
  const save = useAnswerQuestion(projectId);
  const own = useOwnWords(projectId);
  const writePlan = useWritePlan(projectId);
  const run = usePlanningRun(projectId);
  const running = run?.status === "pending";
  const progress = useProgressText(projectId, run?.step ?? "documents");
  const showView = usePlanning((s) => s.showView);
  const answered = questions.filter((q) => q.answer).length;
  // A new answer makes the written plan an old one.
  const written = Boolean(draft.documents_at) && !save.isPending && !own.isPending;

  const back = useRef<HTMLButtonElement>(null);
  useFocusAfterRun(running, back);

  // By question: a second answer must not hide that the first one was lost.
  const [lost, setLost] = useState<Record<number, unknown>>({});
  const answer = (index: number, text: string) => {
    const note = (error: unknown) => setLost((all) => ({ ...all, [index]: error }));
    save.mutateAsync({ index, answer: text }).then(() => note(undefined), note);
  };

  return (
    <div className="flex max-w-[880px] min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <StepTitle>{title(questions.length)}</StepTitle>
        <span aria-hidden className="text-fg2">
          {answered} of {questions.length} answered
        </span>
        <p role="status" className="sr-only">
          {running ? progress : `${answered} of ${questions.length} answered`}
        </p>
      </div>
      <div className="flex min-w-0 flex-col">
        {questions.map((question, index) => (
          <Question
            key={index}
            projectId={projectId}
            number={index + 1}
            question={question}
            disabled={running}
            onAnswer={(text) => answer(index, text)}
            onWords={(words) => own.mutate({ index, words })}
          />
        ))}
      </div>
      <div className="flex min-w-0 flex-col gap-1">
        <p className="text-xs text-fg2">Anything else that the plan must know?</p>
        <OwnWords name={`plan-${projectId}-notes-${draft.created_at}`} label="Notes for the plan" rows={3} value={draft.notes ?? ""} disabled={running} onSave={(notes) => own.mutate({ notes })} />
        <p className="text-xs text-fg3">Claude Code is told your own words as you write them.</p>
      </div>
      {own.error && (
        <p role="alert" className="text-failed">
          Your words were not saved. {errorMessage(own.error)}
        </p>
      )}
      {Object.entries(lost).map(
        ([index, error]) =>
          Boolean(error) && (
            <p key={index} role="alert" className="text-failed">
              The answer to question {Number(index) + 1} was not saved. {errorMessage(error)}
            </p>
          ),
      )}
      <RunError projectId={projectId} />
      <div className="flex min-w-0 flex-wrap items-center gap-4">
        <Button ref={back} variant="quiet" onClick={() => showView(projectId, "request")}>
          Back
        </Button>
        {running && <Progress projectId={projectId} step={run.step} />}
        {written && (
          <Button variant="primary" className="ml-auto" onClick={() => showView(projectId, "documents")}>
            Continue to the plan
          </Button>
        )}
        {!written && !running && (
          <Button
            variant="primary"
            className="ml-auto"
            busy={own.isPending} disabled={claudeMissing || save.isPending}
            onClick={() => writePlan.mutate(undefined)}
          >
            {answered === questions.length ? "Write the plan" : "Write the plan with sensible defaults"}
          </Button>
        )}
      </div>
    </div>
  );
}
