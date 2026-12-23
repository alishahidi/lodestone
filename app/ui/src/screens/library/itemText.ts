import type { ItemBody, ItemFile } from "@/bindings";
import { writePairs } from "./kinds";

const line = (label: string, value: string | number | null | undefined) => (value || value === 0 ? [`${label}: ${value}`] : []);

/** The files of a skill or a hook, each below its name. */
const filesOf = (files: ItemFile[] | undefined) =>
  (files ?? []).flatMap((f) => ["", `=== ${f.path}${f.executable ? " (a program)" : ""} ===`, ...f.text.replace(/\n$/, "").split("\n")]);

function fieldsOf(body: ItemBody): string[] {
  switch (body.kind) {
    case "rule":
      return [...line("Paths", body.paths.join(", ") || "every file"), ...line("Priority", body.priority)];
    case "instructions":
      return line("File", body.file);
    case "agent":
      return [
        ...line("When to use it", body.description),
        ...line("Model", body.model),
        ...line("Tools", body.tools.join(", ") || "every tool"),
      ];
    case "skill":
      return [...line("When to use it", body.description), ...line("Only for tasks with", body.tags?.join(", "))];
    case "hook":
      return [
        ...line("Runs at", body.event),
        ...line("For", body.matcher || "everything"),
        ...line("Command", body.command),
        ...line("Timeout in seconds", body.timeout_secs),
        ...line("Shows", body.status_message),
        ...line("Known failures", body.known_failures),
      ];
    case "command":
      return [...line("What it does", body.description), ...line("Arguments", body.argument_hint)];
    case "mcp_server": {
      const { server } = body;
      if (server.type === "stdio") {
        return [...line("Command", [server.command, ...server.args].join(" ")), ...writePairs(server.env, "=").split("\n").filter(Boolean)];
      }
      return [...line("Address", server.url), ...writePairs(server.headers, ":").split("\n").filter(Boolean)];
    }
    case "context":
      return line("File", body.path);
    default:
      return [];
  }
}

/** Everything that an item says, as one text to read and to compare. */
export function itemText(body: ItemBody): string {
  const fields = fieldsOf(body);
  const text = "text" in body ? body.text.trimEnd().split("\n") : [];
  const gap = fields.length > 0 && text.length > 0 ? [""] : [];
  const files = body.kind === "skill" || body.kind === "hook" ? filesOf(body.files) : [];
  return [...fields, ...gap, ...text, ...files].join("\n");
}
