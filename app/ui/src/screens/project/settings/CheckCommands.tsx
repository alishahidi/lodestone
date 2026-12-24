import type { FoundCommands, Project, VerifyCommands } from "@/bindings";
import { Field, Input } from "@/components/Field";
import { Select } from "@/components/Select";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Section } from "@/components/Section";
import { useFoundCommands, useProjectSettings } from "@/queries/hooks";
import { useSettingDraft } from "@/stores/planning";
import { SaveLine } from "./parts";

type Kind = keyof FoundCommands;
type Choice = "found" | "own" | "none";

const kinds: { kind: Kind; label: string; hint?: string }[] = [
  { kind: "setup", label: "Install and set up", hint: "It runs first, in each new folder of a task. When it fails, no session starts and no tokens are used." },
  { kind: "build", label: "Build" },
  { kind: "test", label: "Test" },
  { kind: "lint", label: "Lint" },
  { kind: "contract", label: "Contract tests", hint: "They run when a workspace task changed several projects, and these are checked together." },
];

/** How a saved command is shown: nothing saved is what Lodestone finds, and an empty one is none. */
const choiceOf = (line: string | null | undefined): Choice => (line == null ? "found" : line.trim() ? "own" : "none");

/** The form as it is saved: for each kind a choice, and the own command. */
function formOf(verify: VerifyCommands = {}): Record<string, string> {
  return Object.fromEntries(
    kinds.flatMap(({ kind }) => [
      [kind, choiceOf(verify[kind])],
      [`${kind}_line`, verify[kind]?.trim() ?? ""],
    ]),
  );
}

function toSettings(form: Record<string, string>): VerifyCommands {
  const line = (kind: Kind) => ({ found: null, none: "", own: form[`${kind}_line`]!.trim() })[form[kind] as Choice];
  return { setup: line("setup"), build: line("build"), test: line("test"), lint: line("lint"), contract: line("contract") };
}

function Command({ label, hint, found, choice, line, onChoice, onLine }: {
  label: string; hint?: string; found: string[]; choice: Choice; line: string; onChoice: (c: Choice) => void; onLine: (line: string) => void;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <Field label={label} hint={hint}>
        {({ id, describedBy }) => (
          <Select
            id={id}
            aria-describedby={describedBy}
            value={choice}
            options={[
              { value: "found", label: found.length > 0 ? "What Lodestone finds" : "What Lodestone finds: nothing yet" },
              { value: "own", label: "My own command" },
              { value: "none", label: "Run nothing" },
            ]}
            onChange={onChoice}
          />
        )}
      </Field>
      {choice === "found" && found.map((l) => <code key={l} className="wrap-anywhere">{l}</code>)}
      {choice === "own" && (
        <Field label={`${label}: my own command`} error={line.trim() ? null : "Write a command, or choose something else."}>
          {({ id, describedBy, invalid }) => (
            <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} value={line} spellCheck={false} autoComplete="off" onChange={(e) => onLine(e.target.value)} />
          )}
        </Field>
      )}
    </div>
  );
}

/** The commands that check the work of every task. */
export function CheckCommands({ project }: { project: Project }) {
  const found = useFoundCommands(project.id);
  const change = useProjectSettings(project);
  const saved = formOf(project.settings.verify);
  const { typed, write, forgetSaved } = useSettingDraft(project.id, "checks", saved);
  const next = toSettings(typed);
  const isSame = JSON.stringify(next) === JSON.stringify(toSettings(saved));
  const isEmpty = kinds.some(({ kind }) => typed[kind] === "own" && !next[kind]);
  const cannot = isSame || isEmpty;
  return (
    <Section title="Verify commands">
      {found.isPending && <LoadingState as="form" label="Looking for the commands of the project" rows={3} />}
      {found.isError && <ErrorState title="Could not look for the commands" error={found.error} onRetry={() => void found.refetch()} />}
      {found.data && (
        <form
          className="flex min-w-0 flex-col gap-4 py-3"
          onSubmit={(e) => {
            e.preventDefault();
            if (!cannot && !change.isPending) change.mutate({ verify: next }, { onSuccess: forgetSaved });
          }}
        >
          <p className="text-xs text-fg2">After each task they run in its folder, with your rights. When one fails, the task goes back.</p>
          {kinds.map(({ kind, label, hint }) => (
            <Command
              key={kind}
              label={label}
              hint={hint}
              found={found.data[kind]}
              choice={typed[kind] as Choice}
              line={typed[`${kind}_line`]!}
              // The found command is a good start for an own one.
              onChoice={(c) => write({ [kind]: c, ...(c === "own" && !typed[`${kind}_line`] ? { [`${kind}_line`]: found.data[kind].join(" && ") } : {}) })}
              onLine={(line) => write({ [`${kind}_line`]: line })}
            />
          ))}
          <SaveLine cannot={cannot} busy={change.isPending} why={isEmpty && !isSame ? "Write the command first." : null} isSaved={change.isSuccess && isSame} error={change.error} />
        </form>
      )}
    </Section>
  );
}
