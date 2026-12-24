import type { Project } from "@/bindings";
import { Field, Textarea } from "@/components/Field";
import { Section } from "@/components/Section";
import { useProjectSettings } from "@/queries/hooks";
import { useSettingDraft } from "@/stores/planning";
import { SaveLine } from "./parts";

const linesOf = (text: string) => [...new Set(text.split("\n").map((l) => l.trim()).filter(Boolean))];

/** Lines such as `PORT=3000` as names and values. What has no `=` is given back as wrong. */
function variablesOf(text: string): { variables: Record<string, string>; wrong?: string } {
  const lines = linesOf(text);
  const wrong = lines.find((l) => l.indexOf("=") < 1);
  const parts = lines.filter((l) => l !== wrong).map((l) => [l.slice(0, l.indexOf("=")).trim(), l.slice(l.indexOf("=") + 1).trim()] as const);
  return { variables: Object.fromEntries(parts), wrong };
}

const textOf = (variables: Record<string, string>) => Object.entries(variables).map(([name, value]) => `${name}=${value}`).sort().join("\n");

/** What each folder of a task gets besides the files of the project: copies of the user's own files, and variables. */
export function TaskFolder({ project }: { project: Project }) {
  const change = useProjectSettings(project);
  const { copied_files = [], variables = {} } = project.settings;
  const saved = { files: copied_files.join("\n"), variables: textOf(variables) };
  const { typed, write, forgetSaved } = useSettingDraft(project.id, "folder", saved);
  const next = variablesOf(typed.variables);
  const files = linesOf(typed.files);
  const isSame = files.join("\n") === saved.files && textOf(next.variables) === saved.variables && !next.wrong;
  const cannot = isSame || Boolean(next.wrong);
  return (
    <Section title="Folder of a task">
      <form
        className="flex min-w-0 flex-col gap-4 py-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!cannot && !change.isPending) change.mutate({ copied_files: files, variables: next.variables }, { onSuccess: forgetSaved });
        }}
      >
        <p className="text-xs text-fg2">Each task works in a folder of its own, with only what is committed. Here you say what else it needs. The command that sets it up is under "Verify commands".</p>
        <Field label="Files to copy, one on each line" hint="For files that git ignores, such as .env. They are never committed, Claude Code may not open them, and they go away with the folder.">
          {({ id, describedBy }) => (
            <Textarea id={id} aria-describedby={describedBy} rows={3} value={typed.files} placeholder=".env" spellCheck={false} onChange={(e) => write({ files: e.target.value })} />
          )}
        </Field>
        <Field
          label="Variables, one on each line"
          hint="$LODESTONE_PORT is a free port, another one for each task. Write no passwords here: Claude Code can see them."
          error={next.wrong ? `"${next.wrong}" has no name and value. Write it like PORT=$LODESTONE_PORT.` : null}
        >
          {({ id, describedBy, invalid }) => (
            <Textarea id={id} aria-describedby={describedBy} aria-invalid={invalid} rows={3} value={typed.variables} placeholder="PORT=$LODESTONE_PORT" spellCheck={false} onChange={(e) => write({ variables: e.target.value })} />
          )}
        </Field>
        <SaveLine cannot={cannot} busy={change.isPending} why={next.wrong && !isSame ? "Correct the line above first." : null} isSaved={change.isSuccess && isSame} error={change.error} />
      </form>
    </Section>
  );
}
