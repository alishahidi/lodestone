import { useId, useState } from "react";
import type { Project, RunKind, TaskSize } from "@/bindings";
import { Input, Select } from "@/components/Field";
import { Section } from "@/components/Section";
import { useProjectSettings, type SettingsChange } from "@/queries/hooks";
import { notChanged, SettingRow } from "./parts";

/** What each model of a project does, and the usual one. The same as in the backend. The Inbox belongs to the workspace. */
const jobs: { kind: RunKind; label: string; usual: string }[] = [
  { kind: "route", label: "Sizing a request", usual: "haiku" },
  { kind: "plan", label: "Planning", usual: "opus" },
  { kind: "execute", label: "Working on tasks", usual: "sonnet" },
  { kind: "research", label: "Research", usual: "sonnet" },
  { kind: "verify", label: "Reviewing tasks", usual: "haiku" },
  { kind: "review", label: "Design review", usual: "opus" },
  { kind: "summarize", label: "File overview", usual: "haiku" },
  { kind: "watch", label: "Focus check", usual: "haiku" },
];

const models = ["opus", "sonnet", "haiku"];

function Model({ project, kind, label, usual }: { project: Project } & (typeof jobs)[number]) {
  const id = useId();
  const save = useProjectSettings(project);
  const now = project.settings.models?.[kind] ?? usual;
  const choose = (model: string) => save.mutate((all) => ({ models: { ...all.models, [kind]: model } }));
  return (
    <SettingRow id={id} label={label} error={notChanged(save.error)}>
      <Select id={id} className="w-40" value={now} onChange={(e) => choose(e.target.value)}>
        {/* The full name of a model can stand here too. */}
        {[...new Set([...models, now])].map((m) => (
          <option key={m}>{m}</option>
        ))}
      </Select>
    </SettingRow>
  );
}

/** Which model does what. */
export function Models({ project }: { project: Project }) {
  return (
    <Section title="Models">
      {jobs.map((job) => (
        <Model key={job.kind} project={project} {...job} />
      ))}
    </Section>
  );
}

/** A whole number. It is saved when the user leaves the field or presses Enter; Escape takes it back. */
function NumberRow({ project, label, text, value, max, change }: { project: Project; label: string; text?: string; value: number; max: number; change: (n: number) => SettingsChange }) {
  const id = useId();
  const save = useProjectSettings(project);
  const [typed, setTyped] = useState<string | null>(null);
  const shown = typed ?? String(value);
  const n = Number(shown);
  const isRight = /^\d+$/.test(shown.trim()) && n >= 1 && n <= max;
  const error = isRight ? notChanged(save.error) : `A whole number from 1 to ${max}.`;
  const commit = () => {
    if (typed === null || !isRight) return;
    if (n === value) return setTyped(null);
    // What was typed since then stays.
    save.mutate(change(n), { onSuccess: () => setTyped((t) => (t === typed ? null : t)) });
  };
  return (
    <SettingRow id={id} label={label} text={text} error={error}>
      <Input
        id={id}
        className="w-20"
        inputMode="numeric"
        autoComplete="off"
        value={shown}
        aria-invalid={Boolean(error)}
        aria-describedby={[text && `${id}-text`, error && `${id}-error`].filter(Boolean).join(" ") || undefined}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setTyped(null);
        }}
      />
    </SettingRow>
  );
}

const sizes: { size: TaskSize; label: string; usual: number }[] = [
  { size: "xs", label: "Max turns, very small task", usual: 15 },
  { size: "s", label: "Max turns, small task", usual: 30 },
  { size: "m", label: "Max turns, medium task", usual: 60 },
  { size: "l", label: "Max turns, large task", usual: 100 },
];

/** How far a session may go. */
export function Limits({ project }: { project: Project }) {
  const id = useId();
  const save = useProjectSettings(project);
  const { max_turns, max_attempts = 2, concurrency = 1 } = project.settings;
  return (
    <Section title="Limits">
      {sizes.map(({ size, label, usual }) => (
        <NumberRow
          key={size}
          project={project}
          label={label}
          value={max_turns?.[size] ?? usual}
          max={1000}
          change={(n) => (all) => ({ max_turns: { ...all.max_turns, [size]: n } })}
        />
      ))}
      <NumberRow project={project} label="Attempts before asking you" value={max_attempts} max={10} change={(n) => ({ max_attempts: n })} />
      <SettingRow id={id} label="Tasks at once" error={notChanged(save.error)}>
        <Select id={id} className="w-20" value={concurrency} onChange={(e) => save.mutate({ concurrency: Number(e.target.value) })}>
          {[1, 2, 3].map((n) => (
            <option key={n}>{n}</option>
          ))}
        </Select>
      </SettingRow>
    </Section>
  );
}
