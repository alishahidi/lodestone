import { useRef, useState, type ReactNode } from "react";
import type { Asked, Project, Understood, WorkKind } from "@/bindings";
import { Button, DecideButton, LinkButton } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { Field, Textarea } from "@/components/Field";
import { SureButton } from "@/components/SureButton";
import { WriteBox } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { hasMerge } from "@/lib/walks";
import { useHomeDir } from "@/queries/hooks";
import { useGet, useGitNow, usePush } from "@/queries/git";
import { FinishBranch } from "./branches/FinishBranch";
import { TargetSelect } from "./git/TargetSelect";
import { mergedToo, OtherMergeRow, type OtherMerge } from "./OtherMerges";
import { useTrustFirst } from "./plan/useTrustFirst";
import { useKeptText } from "@/stores/planning";

/** What sort of work it is, in words. */
const kinds: Record<WorkKind, string> = {
  feature: "Something new",
  fix: "A bug fix",
  report: "Only a report",
  review: "Only a review",
  investigate: "Only an answer",
  commit: "Only a commit",
  pull_request: "Only a pull request",
  pull: "Getting the newest commits",
  merge: "Only a merge",
  conflicts: "Solving conflicts",
};

/** The button for a step of git. The user clicks each of them, and none follows from another. */
function GitStep({ project, asked }: { project: Project; asked: Asked }) {
  const now = useGitNow(project.id).data;
  const get = useGet(project.id);
  const push = usePush(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const branch = now?.branch;
  const base = asked.branch ?? now?.target?.value;
  const error = get.error ?? push.error;
  const button = () => {
    if (asked.step === "commit") return <LinkButton to={`/p/${project.id}/code`}>Look at it and commit</LinkButton>;
    if (!branch) return <span className="text-human">No branch is checked out in your folder</span>;
    if (asked.step === "get")
      return <DecideButton busy={get.isPending} onDecide={() => withTrust(() => get.mutate(asked.branch ?? null))}>{asked.branch ? `Bring in ${asked.branch}` : "Get the newest commits"}</DecideButton>;
    if (asked.step === "push") {
      const pushIt = () => withTrust(() => push.mutate(branch));
      const word = `Push ${branch}`;
      return now.is_shared ? <SureButton variant="default" sure={`Push ${branch} now`} busy={push.isPending} onConfirm={pushIt}>{word}</SureButton> : <DecideButton busy={push.isPending} onDecide={pushIt}>{word}</DecideButton>;
    }
    if (!base || base === branch)
      return (
        <span className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
          Into
          <TargetSelect project={project} now={now} />
        </span>
      );
    return <FinishBranch projectId={project.id} name={branch} base={base} finish={asked.step === "merge" ? "merge" : "pull_request"} />;
  };
  return (
    <>
      {button()}
      {error && <span role="alert" className="basis-full text-failed wrap-anywhere">{errorMessage(error)}</span>}
      {dialog}
    </>
  );
}

/** How to tell that it is done, and what was filled in. Both can be corrected below. */
function Points({ answer: { brief } }: { answer: Understood }) {
  const lists = [["Done when", brief?.done_when ?? []], ["Assumed", brief?.assumed ?? []]] as const;
  return lists.map(([title, points]) => points.length > 0 && (
    <div key={title} className="pt-2">
      <h4 className="text-xs text-fg2">{title}</h4>
      <ul aria-label={title} className="list-disc pl-5">{points.map((p) => <li key={p} dir="auto" className="wrap-anywhere">{p}</li>)}</ul>
    </div>
  ));
}

/** Everything that the work is told, to read, change and copy for another place. */
function Prompt({ text, onChange }: { text: string; onChange: (text: string) => void }) {
  const home = useHomeDir();
  const [isOpen, setOpen] = useState(false);
  return (
    <div className="flex min-w-0 flex-col items-start gap-2">
      <Button variant="quiet" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>{isOpen ? "Hide the whole prompt" : "Show the whole prompt"}</Button>
      {isOpen && (
        <>
          <Textarea aria-label="The whole prompt" dir="auto" rows={10} value={text} onChange={(e) => onChange(e.target.value)} />
          {/* The folders of this computer are nobody else's business. */}
          <CopyButton text={home ? text.replaceAll(home, "~") : text} what="the prompt" />
        </>
      )}
    </div>
  );
}

const isGit = ({ step }: Asked) => step !== "change" && step !== "answer" && step !== "test";

/** What else belongs to the request, each with its reason: other projects, items of the library, and a document. */
function Uses({ answer, onWithout }: { answer: Understood; onWithout: (project: string) => void }) {
  const { uses = [], document } = answer;
  // One that gets the merge too has a line of its own.
  const merged = mergedToo(answer)?.names ?? [];
  const projects = (answer.projects ?? []).filter((p) => !merged.includes(p.name));
  if (projects.length === 0 && uses.length === 0 && !document) return null;
  return (
    <ul aria-label="Also used" className="flex min-w-0 flex-col pt-2 text-xs text-fg2">
      {projects.map((p) => (
        <li key={p.name} dir="auto" className="wrap-anywhere">
          {/* Only a merge reads another project. */}
          {p.changes ? "Not changed from here. Make a workspace task for " : hasMerge(answer) ? "Also reads " : "Named, but not read: "}
          <bdi className="text-fg">{p.name}</bdi>{p.changes || hasMerge(answer) ? ": " : ". "}{p.why}
          <Button variant="quiet" className="ml-1 h-6! px-1! text-xs" aria-label={`Leave out ${p.name}`} onClick={() => onWithout(p.name)}>Leave out</Button>
        </li>
      ))}
      {uses.length > 0 && <li dir="auto" className="wrap-anywhere">From the library: {uses.join(", ")}</li>}
      {document && <li dir="auto" className="wrap-anywhere">Document: {document.title}</li>}
    </ul>
  );
}

/** What Claude Code understood of a request, before anything starts: the user corrects it, or starts it. */
export function UnderstoodCard({ project, answer, isAsking, error, isStarted, onCorrect, prompt, onPrompt, merge, others, onInto, onWithout, children }: {
  project: Project;
  answer: Understood;
  /** Claude Code is asked again. */
  isAsking: boolean;
  error: unknown;
  onCorrect: (words: string) => void;
  /** Everything that the work is told. */
  prompt: string;
  onPrompt: (text: string) => void;
  /** Which branch gets which one. */
  merge: ReactNode;
  /** Other projects that get the same merge. */
  others: OtherMerge[];
  onInto: (project: string, branch: string) => void;
  /** Leaves a project out that was found. */
  onWithout: (project: string) => void;
  /** One button starts all of it, so its steps have none of their own. */
  isStarted: boolean;
  /** The buttons that start it. */
  children: ReactNode;
}) {
  const [words, setWords] = useKeptText(project.id, "correction");
  const changes = answer.steps.some((s) => s.step === "change");
  // The only step of a question says already what the user gets.
  const isAnswer = answer.steps.length === 1 && answer.steps[0]?.step === "answer";
  const cannot = !words.trim();
  const send = () => cannot || isAsking || onCorrect(words.trim());
  const field = useRef<HTMLTextAreaElement>(null);
  return (
    <section aria-label="What Claude Code understood" className="-mx-3 flex min-w-0 basis-full flex-col gap-3 border-t border-line px-3 pt-3">
      <div role="status">
        <h3 className="font-bold">{answer.steps.length === 0 && (answer.question || !answer.document) ? "One question first" : answer.steps.length === 0 ? "A document" : isStarted && answer.steps.length > 1 ? "This happens, in this order" : kinds[answer.kind]}</h3>
        {/* The numbers are text: WebKit draws the marker of a list in the middle of words from right to left. */}
        <ol aria-label="What it asks for" className="flex min-w-0 list-none flex-col gap-2">
          {answer.steps.map((asked, i) => (
            <li key={i} dir="auto" className="flex min-w-0 gap-2">
              {answer.steps.length > 1 && <span aria-hidden="true" className="shrink-0">{i + 1}.</span>}
              <span className="flex min-w-0 flex-wrap items-center gap-2">
                <span className="min-w-0 wrap-anywhere" title={`You said: ${asked.quote}`}>{asked.words}</span>
                {isGit(asked) && !isStarted && (
                  <span dir="ltr" className="flex min-w-0 flex-wrap items-center gap-2">
                    {changes ? <span className="text-xs text-fg2">after the work, when you click it</span> : <GitStep project={project} asked={asked} />}
                  </span>
                )}
              </span>
            </li>
          ))}
        </ol>
        {!isAnswer && <p dir="auto" className="text-fg2 wrap-anywhere">{answer.gives}</p>}
        {merge}
        {others.length > 0 && (
          <div className="pt-2">
            <h4 className="text-xs text-fg2">The same merge in other projects. Each is a request of its own, under Requests.</h4>
            <ul aria-label="Also merged" className="flex min-w-0 flex-col gap-2 pt-1">
              {others.map((merge) => <OtherMergeRow key={merge.project.id} merge={merge} onInto={(branch) => onInto(merge.project.name, branch)} onWithout={() => onWithout(merge.project.name)} />)}
            </ul>
          </div>
        )}
        <Uses answer={answer} onWithout={onWithout} />
        <Points answer={answer} />
      </div>
      {/* What starts it all stands right below the steps, where the eye is. */}
      {isStarted && children}
      {answer.question && <p dir="auto" className="text-human wrap-anywhere">{answer.question}</p>}
      <Field label={answer.question ? "Your answer" : "Is something different? Say it here."} error={error ? errorMessage(error) : null}>
        {({ id, describedBy }) => (
          <WriteBox id={id} aria-describedby={describedBy} rows={1} enterSends value={words} onChange={setWords} onSend={send} inputRef={field}>
            {answer.question ? (
              // Without words it leads to the field, so that Ctrl+Enter in the box above never goes past the question.
              <Button variant="primary" data-send className="self-start" busy={isAsking} onClick={() => (cannot ? field.current?.focus() : send())}>
                {isAsking ? "Reading it again" : "Answer"}
              </Button>
            ) : (
              <Button className="self-start" busy={isAsking} aria-disabled={cannot} onClick={send}>
                {isAsking ? "Reading it again" : "Correct it"}
              </Button>
            )}
          </WriteBox>
        )}
      </Field>
      <Prompt text={prompt} onChange={onPrompt} />
      {!isStarted && children}
    </section>
  );
}
