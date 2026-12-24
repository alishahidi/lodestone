import type { PlannedTask, Roadmap } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { SureButton } from "@/components/SureButton";
import { MarkdownLine } from "@/components/Markdown";
import { formatEstimate, plural } from "@/lib/format";

/** What a task is told, where it may work, and when it is done. */
export function TaskWords({ task }: { task: Pick<PlannedTask, "description" | "scope_paths" | "acceptance_criteria"> & { depends_on?: string[] } }) {
  return (
    <>
      {task.description && <p className="whitespace-pre-line text-fg2">{task.description}</p>}
      {task.scope_paths.length > 0 && <p className="text-fg2">May change: {task.scope_paths.join(", ")}</p>}
      {task.depends_on && task.depends_on.length > 0 && <p className="text-fg2">After {task.depends_on.join(", ")}</p>}
      <p className="text-fg2">Done when:</p>
      <ul>
        {task.acceptance_criteria.map((criterion, i) => (
          <li key={i} className="flex gap-2 text-fg2">
            <span aria-hidden className="text-fg3">
              -
            </span>
            <span className="min-w-0">
              <MarkdownLine text={criterion} />
            </span>
          </li>
        ))}
      </ul>
    </>
  );
}

/** What the user can do with the tasks of a plan that is not approved. */
export interface RoadmapEdit {
  busy: boolean;
  onEdit: (task: PlannedTask, milestone: number) => void;
  onAdd: (milestone: number) => void;
  onMove: (task: PlannedTask, by: 1 | -1) => void;
  onDelete: (task: PlannedTask) => void;
}

function TaskButtons({ task, milestone, edit }: { task: PlannedTask; milestone: number; edit: RoadmapEdit }) {
  return (
    <div className="flex flex-wrap gap-1 pt-1">
      <Button variant="quiet" aria-label={`Change ${task.id}`} disabled={edit.busy} onClick={() => edit.onEdit(task, milestone)}>
        Change
      </Button>
      <Button variant="quiet" iconOnly title="Up" aria-label={`Move ${task.id} up`} disabled={edit.busy} onClick={() => edit.onMove(task, -1)}>
        <Icon name="up" />
      </Button>
      <Button variant="quiet" iconOnly title="Down" aria-label={`Move ${task.id} down`} disabled={edit.busy} onClick={() => edit.onMove(task, 1)}>
        <Icon name="down" />
      </Button>
      <SureButton sure="Delete it now" label={`Delete ${task.id}`} busy={edit.busy} onConfirm={() => edit.onDelete(task)}>
        Delete
      </SureButton>
    </div>
  );
}

function Task({ task, milestone, edit }: { task: PlannedTask; milestone: number; edit?: RoadmapEdit }) {
  return (
    <li className="li items-start">
      <b className="w-10 shrink-0">{task.id}</b>
      <div className="min-w-0 flex-1">
        <p>
          <MarkdownLine text={task.title} />
        </p>
        <TaskWords task={task} />
        {edit && <TaskButtons task={task} milestone={milestone} edit={edit} />}
      </div>
      <span className="shrink-0 text-xs text-fg3">about {formatEstimate(task.token_estimate)}</span>
    </li>
  );
}

/** The planned milestones. Each opens to its tasks, or shows them from the start when `open`. */
export function RoadmapView({ roadmap, open, edit }: { roadmap: Roadmap; open?: boolean; edit?: RoadmapEdit }) {
  return (
    <ol className="flex min-w-0 flex-col gap-4 [overflow-wrap:anywhere]">
      {roadmap.milestones.map((milestone, i) => (
        <li key={i} className="flex min-w-0 items-start gap-4">
          <b aria-hidden className="w-6 shrink-0 text-xl">
            {i + 1}
          </b>
          <div className="min-w-0 flex-1">
            <b>{milestone.title}</b>
            <p className="text-fg2">
              <MarkdownLine text={milestone.goal} />
            </p>
            <details open={open}>
              <summary className="lk">
                {plural(milestone.tasks.length, "task")}, about {formatEstimate(milestone.token_estimate)} tokens
              </summary>
              <ul>
                {milestone.tasks.map((task) => (
                  <Task key={task.id} task={task} milestone={i} edit={edit} />
                ))}
              </ul>
              {edit && (
                <Button variant="quiet" aria-label={`Add a task to ${milestone.title}`} disabled={edit.busy} onClick={() => edit.onAdd(i)}>
                  Add a task
                </Button>
              )}
            </details>
          </div>
        </li>
      ))}
    </ol>
  );
}
