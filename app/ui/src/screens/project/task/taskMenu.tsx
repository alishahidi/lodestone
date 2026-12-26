import { useNavigate } from "react-router";
import { create } from "zustand";
import type { Task } from "@/bindings";
import { contextMenu } from "@/components/ContextMenu";
import { isOver, taskPath } from "@/lib/tasks";
import { DecisionDialog, decisions, type Decision } from "./Decide";
import { EditDialog, edits, type Edit } from "./EditTask";

type Asked = { task: Task; edit: Edit } | { task: Task; decide: Decision };

/** What was chosen in the menu of a row. Not kept in the row: it moves, and goes, while the work goes on. */
const useAsked = create<{ asked: Asked | null }>()(() => ({ asked: null }));

const ask = (asked: Asked | null) => useAsked.setState({ asked });

/** Gives a row or a card of a task the menu that its "..." button has. */
export function useTaskMenu() {
  const navigate = useNavigate();
  return (task: Task, to = taskPath(task)) =>
    contextMenu(task.key, () => [
      { label: "Open", icon: "task", onSelect: () => void navigate(to) },
      ...(isOver(task) || task.status === "with_you" ? [] : decisions(task, edits(task, (edit) => ask({ task, edit })), (decide) => ask({ task, decide }))),
    ]);
}

/** The dialogs of {@link useTaskMenu}. Mount them once. */
export function TaskDialogs() {
  const asked = useAsked((s) => s.asked);
  if (!asked) return null;
  const close = () => ask(null);
  if ("edit" in asked) return <EditDialog task={asked.task} about={asked.edit} onClose={close} onGone={close} />;
  return <DecisionDialog task={asked.task} about={asked.decide} onClose={close} />;
}
