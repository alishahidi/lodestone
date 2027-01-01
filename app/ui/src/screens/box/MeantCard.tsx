import { useNavigate } from "react-router";
import type { Project, Task } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { SectionEmpty } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { SendKey } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { formatTokens } from "@/lib/format";
import type { Meant } from "@/lib/intent";
import { markPage } from "@/lib/markPage";
import { taskPath } from "@/lib/tasks";
import { useBoard, useHealth, usePauseTask, useResumeTask, useWorkNow, useWorkspaceBudget } from "@/queries/hooks";
import { useWish } from "@/queries/inbox";

/** What runs and what waits, from the database. */
function StatusNow({ project }: { project: Project }) {
  const work = useWorkNow(project.workspace_id);
  if (work.isError) return <SectionEmpty>It is not known what runs.</SectionEmpty>;
  if (!work.data) return null;
  const all = [...work.data.running, ...work.data.needs_you, ...work.data.paused];
  return (
    <>
      {all.length === 0 && <p>Nothing runs, and nothing waits for you.</p>}
      <ul>
        {all.slice(0, 8).map(({ task, project: name }) => (
          <li key={task.id} className="li">
            <StatusLabel status={task.status} />
            <LinkButton className="min-w-0" variant="quiet" to={taskPath(task)}><b>{task.key}</b> <span dir="auto" className="truncate">{task.title}</span></LinkButton>
            <span className="ml-auto text-fg3">{name}</span>
          </li>
        ))}
      </ul>
      <LinkButton className="self-start" to={`/w/${project.workspace_id}/live`}>Open Live</LinkButton>
    </>
  );
}

function CostNow({ project }: { project: Project }) {
  const limits = useWorkspaceBudget(project.workspace_id).data?.limits ?? [];
  const names = { daily: "Today", workspace: "This month, all projects" } as Record<string, string>;
  return (
    <>
      <ul>
        {limits.filter((l) => names[l.scope]).map((l) => (
          <li key={l.scope} className="li">{names[l.scope]}<span className="ml-auto">{`${formatTokens(l.used)} tokens${l.limit ? ` of ${formatTokens(l.limit.limit)}` : ""}`}</span></li>
        ))}
      </ul>
      <LinkButton className="self-start" to={`/w/${project.workspace_id}/budget`}>Open Budget</LinkButton>
    </>
  );
}

function TaskAct({ task, intent }: { task: Task; intent: "stop" | "go_on" }) {
  const pause = usePauseTask(task);
  const resume = useResumeTask(task);
  const act = intent === "stop" ? pause : resume;
  const can = intent === "stop" ? task.status === "in_progress" : task.status === "paused";
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-2">
      <StatusLabel status={task.status} />
      <span dir="auto" className="min-w-0 flex-1 basis-40 wrap-anywhere"><b>{task.key}</b> {task.title}</span>
      <LinkButton to={taskPath(task)}>Open it</LinkButton>
      <Button variant="primary" data-send={can || undefined} busy={act.isPending} disabled={!can} why={can ? undefined : intent === "stop" ? "It does not run now" : "It is not paused"} onClick={() => act.mutate()}>
        {intent === "stop" ? `Pause ${task.key}` : `Go on with ${task.key}`}
      </Button>
    </div>
  );
}

const titles = {
  plan: "This gets a plan first",
  status: "What runs now",
  cost: "What was used",
  rules: "The rules of this project",
  rule: "This changes your rules",
  stop: "This pauses a task",
  go_on: "This goes on with a task",
  talk: "This is a talk",
};

/**
 * What Lodestone does with a message whose sort it knows by its words. Nothing of it costs tokens before a click, and the words can always
 * be given to Claude Code instead.
 */
export function MeantCard({ project, meant, disabled, onPlan, onTalk, onInstead, onDone }: {
  project: Project;
  meant: Meant & { intent: keyof typeof titles };
  disabled: boolean;
  onPlan: (words: string) => void;
  onTalk: (words: string) => void;
  /** Gives the words to Claude Code. */
  onInstead: () => void;
  /** The words are used. */
  onDone: () => void;
}) {
  const navigate = useNavigate();
  const { intent, words } = meant;
  const claudeMissing = useHealth().data?.claude.found === false;
  const tasks = useBoard(project.id).data?.tasks;
  const task = meant.task ? tasks?.find((t) => t.key === meant.task) : undefined;
  const wish = useWish(project.workspace_id);
  const propose = () => {
    const isStill = markPage();
    wish.mutate({ text: words, itemId: null }, { onSuccess: ({ dropped }) => (onDone(), isStill() && navigate(`/w/${project.workspace_id}/inbox/${dropped.id}`)) });
  };
  const isOff = disabled || claudeMissing || !words;
  const main = (label: string, note: string, onClick: () => void, busy = false) => (
    <div className="flex min-w-0 flex-wrap items-center gap-2">
      <span className="min-w-0 flex-1 basis-60 text-fg2">{claudeMissing ? "Claude Code is not found, so nothing can start." : words ? note : "Write what it is about."}</span>
      <SendKey />
      <Button variant="primary" data-send busy={busy} disabled={isOff} onClick={onClick}>{label}</Button>
    </div>
  );
  return (
    <section aria-label={titles[intent]} className="-mx-3 flex min-w-0 basis-full flex-col gap-2 border-t border-line px-3 pt-3">
      <div className="flex min-w-0 items-center gap-2">
        <h3 role="status" className="font-bold">{titles[intent]}</h3>
        <Button variant="quiet" className="ml-auto" title="Claude Code reads the words and says which steps they ask for." onClick={onInstead}>I mean something else</Button>
      </div>
      {intent === "status" && <StatusNow project={project} />}
      {intent === "cost" && <CostNow project={project} />}
      {intent === "rules" && <LinkButton variant="primary" className="self-start" to={`/p/${project.id}/library`}>{`See the rules of ${project.name}`}</LinkButton>}
      {intent === "plan" && main("Plan it", "Lodestone first says how big it is. You approve the tasks.", () => onPlan(words))}
      {intent === "talk" && main("Talk", "Claude Code reads and answers. Nothing changes.", () => onTalk(words))}
      {intent === "rule" &&
        main("Show me the change", "You see the rule first. Nothing is saved before you accept it.", propose, wish.isPending)}
      {(intent === "stop" || intent === "go_on") && (task ? <TaskAct key={task.id} task={task} intent={intent} /> : tasks && <p className="text-human">{`There is no task ${meant.task} in ${project.name}.`}</p>)}
      {wish.error && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(wish.error)}</p>}
    </section>
  );
}
