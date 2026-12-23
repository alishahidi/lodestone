import type { Board, Project, Task } from "@/bindings";
import type { ProjectBoard } from "../project/board/Columns";

/** What the user picked above the board. */
export interface TaskFilter {
  text: string;
  /** The id of one project, or "all". */
  project: string;
}

const says = (task: Task, project: Project, needle: string) =>
  [task.key, task.title, project.name, ...task.tags, ...task.scope_paths].join(" ").toLowerCase().includes(needle);

/** The boards with only the tasks that match: by key, title, project, tag or path. */
export function filterBoards(boards: ProjectBoard[], { text, project: only }: TaskFilter): ProjectBoard[] {
  const needle = text.trim().toLowerCase();
  const matching = (project: Project, board: Board): Board => ({ ...board, tasks: board.tasks.filter((t) => says(t, project, needle)) });
  return boards
    .filter(({ project }) => only === "all" || project.id === only)
    .map(({ project, board }) => ({ project, board: needle ? matching(project, board) : board }));
}
