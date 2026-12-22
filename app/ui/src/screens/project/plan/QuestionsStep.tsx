import { useRef, useState } from "react";
import type { AskedQuestion, PlanDraft } from "@/bindings";
import { Button } from "@/components/Button";
import { errorMessage } from "@/lib/errors";
import { useAnswerQuestion, useHealth, usePlanningRun, useWritePlan } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { Progress, RunError, StepTitle, useFocusAfterRun, useProgressText } from "./Progress";

const numbers = ["No", "One", "Two", "Three", "Four", "Five"];

function title(count: number): string {
  return `${numbers[count] ?? count} question${count === 1 ? "" : "s"} before planning`;
}

function Question({
  number,
  question,
  disabled,
  onAnswer,
}: {
  number: number;
  question: AskedQuestion;
  disabled: boolean;
  onAnswer: (answer: string) => void;
}) {
  const { asked, answer } = question;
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
    </fieldset>
  );
}

/** What Claude Code wants to know before it plans. What is not answered gets the default. */
export function QuestionsStep({ draft }: { draft: PlanDraft }) {
  const projectId = draft.project_id;
  const questions = draft.questions ?? [];
  const claudeMissing = useHealth().data?.claude.found === false;
  const save = useAnswerQuestion(projectId);
  const writePlan = useWritePlan(projectId);
  const run = usePlanningRun(projectId);
  const running = run?.status === "pending";
  const progress = useProgressText(projectId, run?.step ?? "documents");
  const showView = usePlanning((s) => s.showView);
  const answered = questions.filter((q) => q.answer).length;
  // A new answer makes the written plan an old one.
  const written = Boolean(draft.documents_at) && !save.isPending;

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
            number={index + 1}
            question={question}
            disabled={running}
            onAnswer={(text) => answer(index, text)}
          />
        ))}
      </div>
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
            disabled={claudeMissing || save.isPending}
            onClick={() => writePlan.mutate(undefined)}
          >
            {answered === questions.length ? "Write the plan" : "Write the plan with sensible defaults"}
          </Button>
        )}
      </div>
    </div>
  );
}
