import type { AskedQuestion, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { errorMessage } from "@/lib/errors";
import { useAnswerQuestion } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { StepTitle } from "./Progress";

const numbers = ["No", "One", "Two", "Three", "Four", "Five"];

function title(count: number): string {
  return `${numbers[count] ?? count} question${count === 1 ? "" : "s"} before planning`;
}

function Question({ number, question, onAnswer }: {
  number: number;
  question: AskedQuestion;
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
export function QuestionsStep({ project, questions }: { project: Project; questions: AskedQuestion[] }) {
  const save = useAnswerQuestion(project.id);
  const showView = usePlanning((s) => s.showView);
  const answered = questions.filter((q) => q.answer).length;
  return (
    <div className="flex max-w-[880px] min-w-0 flex-col gap-6">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <StepTitle>{title(questions.length)}</StepTitle>
        <span role="status" className="text-fg2">
          {answered} of {questions.length} answered
        </span>
      </div>
      <div className="flex min-w-0 flex-col">
        {questions.map((question, index) => (
          <Question
            key={index}
            number={index + 1}
            question={question}
            onAnswer={(answer) => save.mutate({ index, answer })}
          />
        ))}
      </div>
      {save.error && (
        <p role="alert" className="text-failed">
          The answer was not saved. {errorMessage(save.error)}
        </p>
      )}
      <div className="flex min-w-0 items-center gap-4">
        <Button variant="quiet" onClick={() => showView(project.id, "request")}>
          Back
        </Button>
        <p className="ml-auto text-fg2">Lodestone cannot write the plan yet. Your answers are kept.</p>
      </div>
    </div>
  );
}
