import type { BranchSettings, Finish, Project } from "@/bindings";
import { Field, Input, Select, Textarea } from "@/components/Field";
import { Section } from "@/components/Section";
import { finishes, finishWords } from "@/lib/branches";
import { useBranchList } from "@/queries/branches";
import { useProjectSettings } from "@/queries/hooks";
import { useSettingDraft } from "@/stores/planning";
import { SaveLine } from "./parts";

/** What counts for a project that never said. The same as in the backend. */
const usual = { pattern: "{type}/{name}", base: null, finish: "merge", rules: "" } satisfies BranchSettings;

/** What a pattern makes of an example. */
const example = (pattern: string) => pattern.trim().replaceAll("{type}", "feat").replaceAll("{key}", "BIL-7").replaceAll("{name}", "count-words");

/** How the project works with branches: names, where they start, what happens at the end, and the user's own rules. */
export function BranchRules({ project }: { project: Project }) {
  const change = useProjectSettings(project);
  const branches = useBranchList(project.id).data ?? [];
  const now = { ...usual, ...project.settings.branches };
  const saved = { pattern: now.pattern, base: now.base ?? "", finish: now.finish as string, rules: now.rules };
  const { typed, write, forgetSaved } = useSettingDraft(project.id, "branches", saved);
  const isSame = typed.pattern.trim() === saved.pattern && typed.base === saved.base && typed.finish === saved.finish && typed.rules.trim() === saved.rules;
  const problem = /\{(name|key)\}/.test(typed.pattern) ? null : "It needs {name} or {key}, so that each branch has its own name.";
  const cannot = isSame || Boolean(problem) || change.isPending;
  const names = [...new Set([...(typed.base ? [typed.base] : []), ...branches.map((b) => b.name)])];
  const save = () =>
    change.mutate(
      { branches: { pattern: typed.pattern.trim(), base: typed.base || null, finish: typed.finish as Finish, rules: typed.rules.trim() } },
      { onSuccess: forgetSaved },
    );
  return (
    <Section title="Branches">
      <form
        className="flex min-w-0 flex-col gap-4 py-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!cannot) save();
        }}
      >
        <p className="text-xs text-fg2">This fills itself in for each request. You can change it there.</p>
        <Field label="Names of new branches" hint={`For example ${example(typed.pattern)}. {type} is feat, fix, docs, test, refactor or chore, by your words. {key} is the task, such as BIL-7.`} error={problem}>
          {({ id, describedBy, invalid }) => (
            <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} dir="ltr" value={typed.pattern} spellCheck={false} autoComplete="off" onChange={(e) => write({ pattern: e.target.value })} />
          )}
        </Field>
        <Field label="Start from">
          {({ id }) => (
            <Select id={id} value={typed.base} onChange={(e) => write({ base: e.target.value })}>
              <option value="">The branch that I have checked out</option>
              {names.map((n) => (
                <option key={n}>{n}</option>
              ))}
            </Select>
          )}
        </Field>
        <Field label="When the work is finished" hint="You get a button for it. Nothing is merged or pushed before you click.">
          {({ id, describedBy }) => (
            <Select id={id} aria-describedby={describedBy} value={typed.finish} onChange={(e) => write({ finish: e.target.value })}>
              {finishes.map((f) => (
                <option key={f} value={f}>
                  {finishWords[f]}
                </option>
              ))}
            </Select>
          )}
        </Field>
        <Field label="Your rules for Claude Code" hint="In your own words: names, commit messages, pull requests. Claude Code writes them this way. Lodestone does the git work itself.">
          {({ id, describedBy }) => (
            <Textarea id={id} aria-describedby={describedBy} rows={4} maxLength={2000} value={typed.rules} placeholder="Commit messages begin with feat, fix or chore, in English, at most 60 characters." onChange={(e) => write({ rules: e.target.value })} />
          )}
        </Field>
        <SaveLine cannot={cannot} isSaved={change.isSuccess && isSame} error={change.error} />
      </form>
    </Section>
  );
}
