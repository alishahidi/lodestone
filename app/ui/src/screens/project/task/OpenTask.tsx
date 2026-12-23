import { useNavigate, useSearchParams } from "react-router";
import type { Task } from "@/bindings";
import { TaskDrawer } from "./TaskDrawer";

/** The drawer of the task that the address names with `?task=`, over the tab that lives at `path`. */
export function OpenTask({ tasks, path }: { tasks: Task[]; path: string }) {
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const open = tasks.find((t) => t.id === params.get("task"));
  return open && <TaskDrawer key={open.id} task={open} all={tasks} onClose={() => navigate(path, { replace: true })} />;
}
