import { useState, type ReactNode } from "react";
import { useNavigate } from "react-router";
import { toast } from "sonner";
import type { Task } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { More, type MenuItem } from "@/components/Menu";
import { SendKey, WriteBox } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { filesOf } from "@/lib/patch";
import { isActive, isResearch, isTakenOut, needsPerson } from "@/lib/tasks";
import { saidBy } from "@/lib/walks";
import { useDecideTask, useMoveWork, usePlanningRun, useRetryTask, useTask, useTaskDiff } from "@/queries/hooks";
import { useDrafts } from "@/stores/drafts";
import { usePlanning } from "@/stores/planning";

/** Most characters the backend takes. */
const MAX_FEEDBACK = 4000;

/** Why a task waits: the question of its session, or what Lodestone found. */
function Why({ reason }: { reason: string }) {
  const said = saidBy(reason);
  return (
    <section aria-label="Why it waits" className="flex min-w-0 flex-col gap-1 border-l-2 border-human pl-3">
      <h3 className="text-xs text-fg2">{reason.includes("Claude Code said:") ? "Claude Code said" : "Why it waits"}</h3>
      <p dir="auto" className="whitespace-pre-wrap wrap-anywhere">{said || reason}</p>
    </section>
  );
}

/** Says what should be different, and tries the task again. */
function Retry({ task, onClose }: { task: Task; onClose: () => void }) {
  // A message that was half written when the session ended is meant for the next one.
  const words = useDrafts((s) => s.drafts[task.id]?.retry ?? s.drafts[task.id]?.message ?? "");
  const writeDraft = useDrafts((s) => s.write);
  const diff = useTaskDiff(task.id, false);
  const hasWork = !isResearch(task) && Boolean(diff.data?.patch);
  // It would not fit to the other change a second time either.
  const cannotKeep = /Your folder has other changes in the same lines/.test(task.status_reason ?? "");
  const [chosen, setChosen] = useState<"keep" | "afresh" | null>(null);
  const keep = hasWork && !cannotKeep && chosen !== "afresh";
  const send = () =>
    retry.mutate({ taskId: task.id, feedback: words, keep }, { onSuccess: () => (writeDraft(task.id, { message: undefined, retry: undefined }), onClose()) });
  const retry = useRetryTask(task.project_id);
  return (
    <Dialog
      open
      busy={retry.isPending}
      onOpenChange={(open) => !open && onClose()}
      title={`Try ${task.key} again`}
      description={
        isResearch(task)
          ? "With words from you, it looks again and corrects its last result. Without them, a result that only waits for its review is reviewed. The project goes on too."
          : hasWork && !cannotKeep
            ? "Choose what happens with what the last try changed. The project goes on too."
            : "It starts from what is in your folder now. What this try changed is not used. The project goes on too."
      }
      footer={
        <>
          <SendKey />
          <Button variant="quiet" disabled={retry.isPending} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            busy={retry.isPending}
            onClick={send}
          >
            Try again
          </Button>
        </>
      }
    >
      {task.status_reason && <Why reason={task.status_reason} />}
      {hasWork && !cannotKeep && (
        <fieldset className="mb-4 flex min-w-0 flex-col gap-2">
          <legend className="sr-only">What happens with the work of the last try</legend>
          <label className="flex items-baseline gap-2">
            <input type="radio" name="work" checked={keep} onChange={() => setChosen("keep")} />
            <span>
              Keep the work
              <span className="block text-xs text-fg2">A new session goes on with these files, and is told what was wrong with them.</span>
            </span>
          </label>
          <label className="flex items-baseline gap-2">
            <input type="radio" name="work" checked={!keep} onChange={() => setChosen("afresh")} />
            <span>
              Start again
              <span className="block text-xs text-fg2">It starts from what is in your folder now. What this try changed is not used.</span>
            </span>
          </label>
        </fieldset>
      )}
      <Field
        label="What should be different?"
        hint="Claude Code reads this with the task. You can leave it empty."
        error={retry.error ? errorMessage(retry.error) : null}
      >
        {({ id, describedBy }) => (
          <WriteBox
            id={id}
            aria-describedby={describedBy}
            rows={5}
            limit={MAX_FEEDBACK}
            value={words}
            onChange={(text) => writeDraft(task.id, { retry: text })}
            onSend={() => !retry.isPending && send()}
          />
        )}
      </Field>
    </Dialog>
  );
}

/** The same for a research task. */
const resultDone = "What it found out becomes a document that later tasks read, although no review accepted it. Read it on the Result tab first.";

/** The same for one that found nothing yet. */
const noResult = "It has no result, so later tasks are told nothing. Use this when you know the answer already, or when it is not needed.";

/** What marking a research task as done does with its result. */
function FoundText({ task }: { task: Task }) {
  const detail = useTask(task.id);
  if (detail.isPending) return "Looking at what it found out.";
  return detail.data?.found ? resultDone : noResult;
}

/** What marking a task as done does with its change. */
function DoneText({ task }: { task: Task }) {
  const diff = useTaskDiff(task.id, false);
  if (diff.isPending) return "Looking at what it changed.";
  if (diff.isError) return `What it changed cannot be read. ${errorMessage(diff.error)}`;
  const files = filesOf(diff.data?.patch ?? "").length;
  if (files === 0) return "It has no change, so nothing comes into your folder. Use this when you did it yourself, or when it is not needed.";
  const comes = files === 1 ? "The file it changed comes" : `The ${files} files it changed come`;
  return `${comes} into your folder, not committed, although Lodestone's checks did not accept it. Look at the diff first.`;
}

function Confirm({ task, as, onClose }: { task: Task; as: "skipped" | "done"; onClose: () => void }) {
  const decide = useDecideTask(task.project_id);
  const done = as === "done";
  const skip = isResearch(task) ? "The tasks that wait for it can start without it. They are not told what it found out." : "The tasks that wait for it can start without it. What it changed so far is not used.";
  return (
    <Dialog
      open
      busy={decide.isPending}
      onOpenChange={(open) => !open && onClose()}
      title={done ? `Mark ${task.key} as done?` : `Skip ${task.key}?`}
      description={!done ? skip : isResearch(task) ? <FoundText task={task} /> : <DoneText task={task} />}
      footer={
        <>
          <SendKey />
          <Button variant="quiet" disabled={decide.isPending} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            busy={decide.isPending}
            onClick={() =>
              decide.mutate(
                { taskId: task.id, as },
                {
                  onSuccess: () => {
                    toast.success(done ? `${task.key} is done` : `${task.key} is skipped`);
                    onClose();
                  },
                },
              )
            }
          >
            {done ? "Mark as done" : "Skip"}
          </Button>
        </>
      }
    >
      {decide.error && <p role="alert">{errorMessage(decide.error)}</p>}
    </Dialog>
  );
}

/** A session said that the request needs a plan. */
const isTooLarge = (task: Task) => task.status === "needs_human" && /too large:/i.test(task.status_reason ?? "");

/** Puts the request of a task into the box of its project, to plan it there. The task itself stays until the user skips it. */
function PlanIt({ task, wait }: { task: Task; wait: boolean }) {
  const navigate = useNavigate();
  const running = usePlanningRun(task.project_id)?.status === "pending";
  const plan = () => {
    const { texts, setText } = usePlanning.getState();
    const text = texts[task.project_id] ?? "";
    const request = task.description.trim() || task.title;
    // What is typed there already stays, and nothing is asked for twice.
    if (!text.includes(request)) setText(task.project_id, [text.trimEnd(), request].filter(Boolean).join("\n\n"));
    toast.success("The request is in the box", { description: `${task.key} stays until you skip it.` });
    void navigate(`/p/${task.project_id}`);
  };
  return (
    <Button variant="primary" waits={wait} aria-disabled={running} why={running && "Another request is being planned now"} onClick={() => running || plan()}>
      Plan it
    </Button>
  );
}

/** Takes finished work out of the user's folder, or puts it there again. */
export function InFolder({ task }: { task: Task }) {
  const move = useMoveWork(task.project_id);
  const isIn = task.status === "done";
  if (!task.commit_sha || (!isIn && !isTakenOut(task))) return null;
  const run = () =>
    move.mutate({ taskId: task.id, to: isIn ? "out" : "in" }, { onSuccess: () => void toast.success(isIn ? `${task.key} is out of your folder` : `${task.key} is in your folder again`) });
  return (
    <>
      <Button busy={move.isPending} title={isIn ? "Your own changes stay, and its work is kept" : undefined} onClick={() => run()}>
        {isIn ? "Take it out again" : "Put it back in my folder"}
      </Button>
      {move.error && <p role="alert" className="min-w-0 text-failed wrap-anywhere">{errorMessage(move.error)}</p>}
    </>
  );
}

/** What the user can be asked before something is decided. */
export type Decision = "retry" | "skipped" | "done";

/** The entries of a menu with what the user can decide about a task that is not over. `more` goes between them. */
export function decisions(task: Task, more: MenuItem[], onOpen: (what: Decision) => void): MenuItem[] {
  const why = isActive(task) ? "Lodestone works on it. Pause or cancel it first." : undefined;
  const again = needsPerson(task) ? undefined : task.status === "paused" ? "It is paused. Send it a message, then resume it." : "It was not tried yet.";
  return [
    { label: "Say something and try again", icon: "retry", why: why ?? again, onSelect: () => onOpen("retry") },
    ...more,
    { label: "Skip", note: "Go on without it", icon: "skip", why, onSelect: () => onOpen("skipped") },
    { label: "Mark as done", note: "Although no check accepted it", icon: "check", why: why ?? (task.status === "blocked" ? "It waits for other tasks. It has to be ready first." : undefined), onSelect: () => onOpen("done") },
  ];
}

/** Asks the user about what they decided. */
export function DecisionDialog({ task, about, onClose }: { task: Task; about: Decision; onClose: () => void }) {
  return about === "retry" ? <Retry task={task} onClose={onClose} /> : <Confirm task={task} as={about} onClose={onClose} />;
}

/**
 * What the user can decide about a task that is not over: one button, and a menu with what is needed seldom. While `wait`, they
 * do nothing yet. `more` goes into the menu too, and with `isMain` the button is the main one of its place.
 */
export function Decide({ task, wait = false, isMain = false, more = [], children }: {
  task: Task;
  wait?: boolean;
  isMain?: boolean;
  more?: MenuItem[];
  /** Between the button and the menu. */
  children?: ReactNode;
}) {
  const [open, setOpen] = useState<Decision | null>(null);
  const canRetry = needsPerson(task);
  const tooLarge = isTooLarge(task);
  // The button says it already.
  const items = decisions(task, more, setOpen).slice(canRetry ? 1 : 0);
  return (
    <>
      {tooLarge && <PlanIt task={task} wait={wait} />}
      {canRetry && (
        <Button variant={isMain && !tooLarge ? "primary" : "default"} waits={wait} onClick={() => setOpen("retry")}>
          <Icon name="retry" />
          Say something and try again
        </Button>
      )}
      {children}
      <More of={task.key} items={items} waits={wait} />
      {open && <DecisionDialog task={task} about={open} onClose={() => setOpen(null)} />}
    </>
  );
}
