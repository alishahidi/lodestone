import { useState, type ReactNode } from "react";
import type { ItemBody, McpServer } from "@/bindings";
import { Field, Input, Select, Textarea } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { ItemFiles } from "./ItemFiles";
import { kinds, parseLines, parseList, parsePairs, writePairs } from "./kinds";

/** Two fields side by side, or below each other in a narrow window. */
export function Pair({ children }: { children: ReactNode }) {
  return <div className="cols grid-cols-2 gap-4! max-[1000px]:grid-cols-1">{children}</div>;
}

interface TextProps {
  label: string;
  hint?: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  /** Lines of a bigger field. One line when it is left out. */
  rows?: number;
  maxLength?: number;
}

/** A field for a text. */
export function Text({ label, hint, value, onChange, placeholder, rows, maxLength }: TextProps) {
  return (
    <Field label={label} hint={hint}>
      {({ id, describedBy }) => {
        const props = { id, "aria-describedby": describedBy, value, placeholder, maxLength, spellCheck: false };
        return rows ? (
          <Textarea {...props} rows={rows} onChange={(e) => onChange(e.target.value)} />
        ) : (
          <Input {...props} autoComplete="off" onChange={(e) => onChange(e.target.value)} />
        );
      }}
    </Field>
  );
}

/** A text that stands for several values. It keeps what is typed, such as a comma at the end, as long as it means `value`. */
export function Parsed<T>({ value, write, parse, format, ...rest }: Omit<TextProps, "value" | "onChange"> & {
  value: T;
  write: (value: T) => void;
  parse: (text: string) => T;
  format: (value: T) => string;
}) {
  const [text, setText] = useState(() => format(value));
  const now = format(value);
  return (
    <Text
      {...rest}
      value={format(parse(text)) === now ? text : now}
      onChange={(typed) => {
        setText(typed);
        write(parse(typed));
      }}
    />
  );
}

const commas = (values: string[]) => values.join(", ");

type Body<K extends ItemBody["kind"]> = Extract<ItemBody, { kind: K }>;
interface Props<K extends ItemBody["kind"]> {
  body: Body<K>;
  onChange: (body: ItemBody) => void;
}

function RuleFields({ body, onChange }: Props<"rule">) {
  return (
    <>
      <Parsed
        label="Paths"
        hint="The files it is for, matched as in a .gitignore. Separate them with commas. Empty means every file."
        placeholder="every file"
        value={body.paths}
        format={commas}
        parse={parseList}
        write={(paths) => onChange({ ...body, paths })}
      />
      <Field
        label={`Priority ${body.priority}`}
        hint="Among rules for every file, and among rules for some paths, the higher one wins. Which of the two sorts wins is on Precedence."
      >
        {({ id, describedBy }) => (
          <input
            id={id}
            type="range"
            min={0}
            max={100}
            aria-describedby={describedBy}
            value={body.priority}
            onChange={(e) => onChange({ ...body, priority: Number(e.target.value) })}
          />
        )}
      </Field>
    </>
  );
}

const files = { "CLAUDE.md": "CLAUDE.md, for Claude Code", "AGENTS.md": "AGENTS.md, for other tools too" } as const;

function InstructionsFields({ body, onChange }: Props<"instructions">) {
  return (
    <Field label="File" hint="It becomes a marked part of this file. What the project wrote there stays. It has no priority: rules have one.">
      {({ id, describedBy }) => (
        <Select
          id={id}
          aria-describedby={describedBy}
          value={body.file}
          onChange={(e) => onChange({ ...body, file: e.target.value as typeof body.file })}
        >
          {Object.entries(files).map(([file, label]) => (
            <option key={file} value={file}>
              {label}
            </option>
          ))}
        </Select>
      )}
    </Field>
  );
}

const models = ["opus", "sonnet", "haiku"];
const tools = ["Read", "Grep", "Glob", "Edit", "Write", "Bash"];

/** The tools of an agent: those with a box, and those that are typed. */
interface AgentTools {
  boxes: string[];
  typed: string[];
}
const allOf = ({ boxes, typed }: AgentTools) => [...new Set([...boxes, ...typed])];

function AgentFields({ body, onChange }: Props<"agent">) {
  // Half of a typed name can be the name of a box: "Bash" on the way to "BashOutput". So the two are kept apart.
  const [parts, setParts] = useState<AgentTools>({ boxes: [], typed: [] });
  const isNow = commas([...allOf(parts)].sort()) === commas([...new Set(body.tools)].sort());
  const { boxes, typed } = isNow
    ? parts
    : { boxes: body.tools.filter((t) => tools.includes(t)), typed: body.tools.filter((t) => !tools.includes(t)) };
  const allow = (next: AgentTools) => {
    setParts(next);
    onChange({ ...body, tools: allOf(next) });
  };
  const named = body.model && !models.includes(body.model) ? [...models, body.model] : models;
  const flip = (tool: string, on: boolean) => allow({ typed, boxes: on ? [...boxes, tool] : boxes.filter((t) => t !== tool) });
  return (
    <>
      <Text
        label="When to use it"
        hint="Claude Code decides by this."
        rows={2}
        value={body.description}
        onChange={(description) => onChange({ ...body, description })}
      />
      <Field label="Model">
        {({ id }) => (
          <Select id={id} value={body.model ?? ""} onChange={(e) => onChange({ ...body, model: e.target.value || null })}>
            <option value="">Claude Code chooses</option>
            {named.map((m) => (
              <option key={m}>{m}</option>
            ))}
          </Select>
        )}
      </Field>
      <fieldset className="flex min-w-0 flex-col">
        <legend className="text-xs text-fg2">Allowed tools</legend>
        <div className="flex min-w-0 flex-wrap items-center gap-x-4">
          {tools.map((tool) => (
            <label key={tool} className="ck">
              <input type="checkbox" checked={boxes.includes(tool)} onChange={(e) => flip(tool, e.target.checked)} />
              {tool}
            </label>
          ))}
        </div>
        <Parsed
          label="Other tools"
          hint={body.tools.length === 0 ? "Nothing is chosen, so it may use every tool." : "It may use only what is chosen here."}
          placeholder="WebFetch, mcp__postgres-local"
          value={typed}
          format={commas}
          parse={parseList}
          write={(more) => allow({ boxes, typed: more })}
        />
      </fieldset>
    </>
  );
}

function SkillFields({ body, onChange }: Props<"skill">) {
  const tags = body.tags ?? [];
  return (
    <>
      <Text
        label="When to use it"
        hint="Claude Code decides by this."
        rows={2}
        value={body.description}
        onChange={(description) => onChange({ ...body, description })}
      />
      <Parsed
        label="Only for tasks with these tags"
        hint={
          tags.length === 0
            ? "Empty means that it is written into your projects, for every session there."
            : "A task with one of them gets it by itself. It is not written into your projects."
        }
        placeholder="db, api"
        value={tags}
        format={commas}
        parse={parseList}
        write={(next) => onChange({ ...body, tags: next })}
      />
    </>
  );
}

/** When a hook runs, by event. */
export const moments: Record<string, string> = {
  PreToolUse: "before a tool runs",
  PostToolUse: "after a tool ran",
  UserPromptSubmit: "when a message is sent",
  Stop: "after the agent stops",
  SubagentStop: "after a subagent stops",
  SessionStart: "when a session starts",
  SessionEnd: "when a session ends",
  PreCompact: "before a session is made shorter",
  Notification: "when Claude Code tells you something",
};

function HookFields({ body, onChange, listPath }: Props<"hook"> & { listPath: string }) {
  const events = Object.hasOwn(moments, body.event) ? Object.keys(moments) : [...Object.keys(moments), body.event];
  return (
    <>
      <Pair>
        <Field label="When">
          {({ id }) => (
            <Select id={id} value={body.event} onChange={(e) => onChange({ ...body, event: e.target.value })}>
              {events.map((event) => (
                <option key={event} value={event}>
                  {moments[event] ? `${moments[event]} (${event})` : event}
                </option>
              ))}
            </Select>
          )}
        </Field>
        <Text
          label="Only for"
          hint="Tools, such as Edit|Write. Empty means all."
          value={body.matcher}
          onChange={(matcher) => onChange({ ...body, matcher })}
        />
      </Pair>
      <Pair>
        <Field label="Timeout in seconds" hint="Empty means that Claude Code decides.">
          {({ id, describedBy }) => (
            <Input
              id={id}
              type="number"
              min={1}
              max={3600}
              aria-describedby={describedBy}
              value={body.timeout_secs ?? ""}
              onChange={(e) => onChange({ ...body, timeout_secs: e.target.value === "" ? null : Math.trunc(Number(e.target.value)) })}
            />
          )}
        </Field>
        <Text
          label="Status message"
          hint="What you see while it runs."
          value={body.status_message}
          onChange={(status_message) => onChange({ ...body, status_message })}
        />
      </Pair>
      <Text label="Command" rows={3} value={body.command} onChange={(command) => onChange({ ...body, command })} />
      <Text
        label="Known failures"
        hint={`A list for the command, such as tests that fail already. It becomes ${listPath}, and the command must read it.`}
        rows={5}
        value={body.known_failures ?? ""}
        onChange={(known_failures) => onChange({ ...body, known_failures })}
      />
    </>
  );
}

const reached: Record<McpServer["type"], string> = {
  stdio: "a program on this computer (stdio)",
  http: "an address (http)",
  sse: "an address, older kind (sse)",
};

function ServerFields({ body, onChange }: Props<"mcp_server">) {
  const { server } = body;
  const change = (next: McpServer) => onChange({ ...body, server: next });
  const secret = "Write a secret as ${NAME}. Its value comes from your environment.";
  /** What was typed for the other way comes back when the user goes back. */
  const [other, setOther] = useState<McpServer | null>(null);
  const reach = (type: McpServer["type"]) => {
    const isProgram = type === "stdio";
    if (isProgram !== (server.type === "stdio")) setOther(server);
    if (isProgram) return change(other?.type === "stdio" ? other : { type, command: "", args: [], env: {} });
    const from = server.type === "stdio" ? other : server;
    const { url, headers } = from && from.type !== "stdio" ? from : { url: "", headers: {} };
    change({ type, url, headers });
  };
  return (
    <>
      <Field label="Reached by">
        {({ id }) => (
          <Select id={id} value={server.type} onChange={(e) => reach(e.target.value as McpServer["type"])}>
            {Object.entries(reached).map(([type, label]) => (
              <option key={type} value={type}>
                {label}
              </option>
            ))}
          </Select>
        )}
      </Field>
      {server.type === "stdio" ? (
        <>
          <Text label="Program" placeholder="npx" value={server.command} onChange={(command) => change({ ...server, command })} />
          <Parsed
            key="arguments"
            label="Arguments"
            hint="One on each line."
            rows={4}
            value={server.args}
            format={(args) => args.join("\n")}
            parse={parseLines}
            write={(args) => change({ ...server, args })}
          />
          <Parsed
            key="environment"
            label="Environment"
            hint={`NAME=value on each line. ${secret}`}
            rows={3}
            value={server.env}
            format={(env) => writePairs(env, "=")}
            parse={(text) => parsePairs(text, "=")}
            write={(env) => change({ ...server, env })}
          />
        </>
      ) : (
        <>
          <Text label="Address" placeholder="https://" value={server.url} onChange={(url) => change({ ...server, url })} />
          <Parsed
            key="headers"
            label="Headers"
            hint={`Name: value on each line. ${secret}`}
            rows={4}
            value={server.headers}
            format={(headers) => writePairs(headers, ":")}
            parse={(text) => parsePairs(text, ":")}
            write={(headers) => change({ ...server, headers })}
          />
        </>
      )}
      <p className="text-xs text-fg3">Lodestone's own sessions get it at once. You are asked before one of its tools runs.</p>
    </>
  );
}

/** The fields that one kind has, without its text. */
function OwnFields({ body, onChange, listPath }: { body: ItemBody; onChange: (body: ItemBody) => void; listPath: string }) {
  switch (body.kind) {
    case "rule":
      return <RuleFields body={body} onChange={onChange} />;
    case "instructions":
      return <InstructionsFields body={body} onChange={onChange} />;
    case "agent":
      return <AgentFields body={body} onChange={onChange} />;
    case "skill":
      return <SkillFields body={body} onChange={onChange} />;
    case "hook":
      return <HookFields body={body} onChange={onChange} listPath={listPath} />;
    case "command":
      return (
        <Pair>
          <Text label="What it does" value={body.description} onChange={(description) => onChange({ ...body, description })} />
          <Text
            label="Arguments"
            hint="Shown after its name while it is typed."
            placeholder="[module]"
            value={body.argument_hint}
            onChange={(argument_hint) => onChange({ ...body, argument_hint })}
          />
        </Pair>
      );
    case "mcp_server":
      return <ServerFields body={body} onChange={onChange} />;
    case "context":
      return (
        <Text
          label="File"
          hint="From the project's folder. A session opens it when it needs it."
          placeholder="docs/project-map.md"
          value={body.path}
          onChange={(path) => onChange({ ...body, path })}
        />
      );
    case "template":
      return null;
    case "request":
      return (
        <p className="flex min-w-0 items-center gap-2 text-xs text-fg2">
          <Icon name="lock" />
          <span>{"Write {{token}} where a secret goes. This text becomes a file in the project, so it must hold none."}</span>
        </p>
      );
  }
}

/** Everything that an item says. Mount it anew for another item: its fields keep what is typed. */
export function BodyFields(props: { body: ItemBody; onChange: (body: ItemBody) => void; listPath: string }) {
  const { body, onChange } = props;
  return (
    <>
      <OwnFields {...props} />
      {"text" in body && (
        <Text
          label={kinds.find((k) => k.kind === body.kind)?.text ?? "Content"}
          rows={16}
          value={body.text}
          onChange={(text) => onChange({ ...body, text })}
        />
      )}
      {(body.kind === "skill" || body.kind === "hook") && (
        <ItemFiles
          title={body.kind === "skill" ? "Beside SKILL.md" : "Scripts, in .claude/hooks"}
          files={body.files ?? []}
          onChange={(files) => onChange({ ...body, files })}
        />
      )}
    </>
  );
}
