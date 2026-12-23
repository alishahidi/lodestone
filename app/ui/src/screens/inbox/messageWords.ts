import type { MessageState, ProjectMessage } from "@/bindings";
import { statusWord, type Status } from "@/components/Status";

/** How each state of a message is shown. */
export const messageStates: Record<MessageState, { status: Status; word: string }> = {
  held: { status: "todo", word: "held" },
  waiting: { status: "ready", word: "waits for a task" },
  read: { status: "done", word: "read" },
  dismissed: { status: "skipped", word: "dismissed" },
};

/** Who was told a message, and who will be. `to` is the name of the project that it is for. */
export function whatHappens({ from, readers, state }: ProjectMessage, to: string): string {
  if (state === "held") {
    return `${from.key} is not done yet: it is ${statusWord[from.status]}. When it is done, the next task of ${to} that starts is told this.`;
  }
  if (state === "dismissed") {
    return from.status === "skipped" ? `${from.key} was skipped, so what it says is not true. No task is told it.` : "You dismissed it. No other task is told it.";
  }
  const keys = readers.map((t) => t.key).join(", ");
  if (state === "read") return `Told to ${keys}. Later tasks can look it up.`;
  const next = `The next task of ${to} that starts is told this, as information and not as an order.`;
  return keys ? `Told to ${keys}, but no task that was told it is done yet. ${next}` : next;
}
