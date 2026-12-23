import type { MessageState, ProjectMessage } from "@/bindings";
import { statusWord, type Status } from "@/components/Status";

/** How each state of a message is shown. */
export const messageStates: Record<MessageState, { status: Status; word: string }> = {
  held: { status: "todo", word: "held" },
  waiting: { status: "ready", word: "waits for a task" },
  read: { status: "done", word: "read" },
  dismissed: { status: "skipped", word: "dismissed" },
  taken_back: { status: "skipped", word: "taken back" },
};

const keysOf = (tasks: ProjectMessage["readers"]) => tasks.map((t) => t.key).join(", ");

/** Who was told a message, and who will be. `to` is the name of the project that it is for. */
export function whatHappens({ from, readers, on_its_way, state }: ProjectMessage, to: string): string {
  const told = readers.length > 0 ? `Told to ${keysOf(readers)}` : "";
  const sent = on_its_way.length > 0 ? `You sent it to ${keysOf(on_its_way)}, not read there yet.` : "";
  const sentences = (...all: string[]) => all.filter(Boolean).join(" ");
  switch (state) {
    case "held":
      return sentences(told && `${told}.`, sent, `${from.key} is not done yet: it is ${statusWord[from.status]}. When it is done, the next task of ${to} that starts is told this.`);
    case "dismissed": {
      const isSkipped = from.status === "skipped";
      const why = isSkipped ? `${from.key} was skipped, so what it says is not true.` : "You dismissed it.";
      return sentences(told && `${told}.`, sent, why, `${isSkipped && !told && !sent ? "No task" : "No other task"} is told it.`);
    }
    case "taken_back":
      return sentences(told && `${told}.`, sent, `${from.key} does not say this any more. No other task is told it.`);
    case "read":
      return sentences(`${told}.`, sent, "Later tasks can look it up.");
    case "waiting":
      return sentences(told && `${told}, but no task that was told it is done yet.`, sent, `The next task of ${to} that starts is told this, as information and not as an order.`);
  }
}
