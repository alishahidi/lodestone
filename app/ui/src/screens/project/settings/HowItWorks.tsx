import type { BranchSettings, Fact, Finish, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input, Textarea } from "@/components/Field";
import { Select, worded } from "@/components/Select";
import { Working } from "@/components/Working";
import { Section } from "@/components/Section";
import { branchOptions, finishWords } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { useFindRules, useGitFacts } from "@/queries/git";
import { useProjectSettings } from "@/queries/hooks";
import { useSettingDraft } from "@/stores/planning";
import { SaveLine } from "./parts";

/** Lodestone finds it out. No branch can have this name. */
const FOUND = " found";

/** What a pattern makes of an example. */
const example = (pattern: string) => pattern.trim().replaceAll("{type}", "feat").replaceAll("{key}", "BIL-7").replaceAll("{name}", "count-words");

const listOf = (text: string) => [...new Set(text.split(/[\s,]+/).filter(Boolean))];

/** Where a fact is from. */
const from = (fact: Fact<unknown> | null | undefined, nobody: string) => (fact ? `From: ${fact.why}.` : nobody);

/** Rules that Claude Code found in the files of the project. The user takes the right ones. */
function FoundRules({ projectId, rules, onAdd }: { projectId: string; rules: string; onAdd: (rule: string) => void }) {
  const find = useFindRules(projectId);
  return (
    <div className="flex min-w-0 flex-col items-start gap-2">
      <Button busy={find.isPending} title="It reads only files with rules, such as CONTRIBUTING.md, and uses a few tokens." onClick={() => find.mutate()}>
        Find rules in my files
      </Button>
      <Working of={find}>reads your files with rules</Working>
      {find.isError && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(find.error)}</p>}
      {find.data?.length === 0 && <p role="status" className="text-fg2">Your files say nothing about git.</p>}
      {find.data && find.data.length > 0 && (
        <ul aria-label="Rules in your files" className="w-full">
          {find.data.map(({ rule, quote, file }) => (
            <li key={file + quote + rule} className="li flex-wrap">
              <span className="min-w-0 flex-1 basis-60 wrap-anywhere">
                <bdi>{rule}</bdi>
                <span className="block text-xs text-fg2">
                  {file}: “<bdi>{quote}</bdi>”
                </span>
              </span>
              <Button aria-label={`Add: ${rule}`} aria-disabled={rules.includes(rule)} onClick={() => rules.includes(rule) || onAdd(rule)}>
                {rules.includes(rule) ? "In your rules" : "Add"}
              </Button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** How the project works with git: each fact with where it is from, and what the user says instead. */
export function HowItWorks({ project }: { project: Project }) {
  const change = useProjectSettings(project);
  const query = useGitFacts(project.id);
  const now: BranchSettings = project.settings.branches ?? {};
  const saved = {
    main: now.main ?? "", target: now.target ?? "", base: now.base ?? "", finish: (now.finish ?? "") as string,
    pattern: now.pattern ?? "", protected: (now.protected ?? []).join(", "), rules: now.rules ?? "",
  };
  const { typed, write, forgetSaved } = useSettingDraft(project.id, "branches", saved);
  const next: BranchSettings = {
    main: typed.main || null, target: typed.target || null, base: typed.base || null, finish: (typed.finish || null) as Finish | null,
    pattern: typed.pattern.trim() || null, protected: listOf(typed.protected), rules: typed.rules.trim(),
  };
  const isSame = (Object.keys(saved) as (keyof typeof saved)[]).every((k) => (k === "protected" ? listOf(typed[k]).join() === listOf(saved[k]).join() : typed[k].trim() === saved[k]));
  const problem = !next.pattern || /\{(name|key)\}/.test(next.pattern) ? null : "It needs {name} or {key}, so that each branch has its own name.";
  const cannot = isSame || Boolean(problem);
  const facts = query.data;
  if (!facts) {
    return (
      <Section title="How this project works with git">
        {query.isError ? <ErrorState title="Could not read how this project works" error={query.error} onRetry={() => void query.refetch()} /> : <LoadingState as="form" label="Reading how this project works" rows={6} />}
      </Section>
    );
  }
  /** A branch that is found out, or that the user names. */
  const branch = (key: "main" | "target" | "base", label: string, what: string) => {
    const fact = facts[key];
    const isOwn = Boolean(saved[key]);
    const found = !isOwn && fact ? `${fact.value}, as found` : "Find it out";
    const names = [...new Set([...(typed[key] ? [typed[key]] : []), ...facts.branches])];
    return (
      <Field label={label} hint={`${what} ${typed[key] !== saved[key] ? "" : from(fact, "Nothing says which one it is, so Lodestone asks and does not guess.")}`.trim()}>
        {({ id, describedBy }) => (
          <Select id={id} aria-describedby={describedBy} value={typed[key] || FOUND} find="Find a branch" options={[{ value: FOUND, label: found }, ...branchOptions(names, { shared: facts.shared.map((s) => s.value) })]} onChange={(name) => write({ [key]: name === FOUND ? "" : name })} />
        )}
      </Field>
    );
  };
  return (
    <Section title="How this project works with git">
      <form
        className="flex min-w-0 flex-col gap-4 py-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!cannot && !change.isPending) change.mutate({ branches: next }, { onSuccess: () => (forgetSaved(), void query.refetch()) });
        }}
      >
        <p className="text-xs text-fg2">Lodestone reads this from git and your files. What you say here counts more.</p>
        {branch("main", "Main branch", "The one that everything ends in.")}
        {branch("target", "Work goes into", "Where a finished branch is merged. A single branch can go somewhere else.")}
        {branch("base", "Start from", "New branches begin there.")}
        <Field label="When the work is finished" hint={`${typed.finish !== saved.finish ? "" : from(facts.finish, "")} You get a button for it. Nothing is merged or pushed before you click.`.trim()}>
          {({ id, describedBy }) => (
            <Select
              id={id}
              aria-describedby={describedBy}
              value={typed.finish || FOUND}
              options={[{ value: FOUND, label: saved.finish ? "Find it out" : `${finishWords[facts.finish.value]}, as found` }, ...worded(finishWords)]}
              onChange={(finish) => write({ finish: finish === FOUND ? "" : finish })}
            />
          )}
        </Field>
        <Field
          label="Names of new branches"
          hint={`${typed.pattern !== saved.pattern ? "" : from(facts.pattern, "")} For example ${example(typed.pattern || facts.pattern.value)}. {type} is feat, fix, docs, test, refactor or chore, by your words. {key} is the task, such as BIL-7.`.trim()}
          error={problem}
        >
          {({ id, describedBy, invalid }) => (
            <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} dir="ltr" value={typed.pattern} placeholder={facts.pattern.value} spellCheck={false} autoComplete="off" onChange={(e) => write({ pattern: e.target.value })} />
          )}
        </Field>
        <div className="min-w-0">
          <h3 className="text-xs text-fg2">Branches that the team shares</h3>
          {facts.shared.length === 0 ? (
            <p>None is known.</p>
          ) : (
            <ul>
              {facts.shared.map(({ value, why }) => (
                <li key={value} className="wrap-anywhere">
                  <code>{value}</code> <span className="text-xs text-fg2">from: {why}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
        <Field label="More shared branches" hint="With a comma between them. Lodestone asks twice before it pushes one of them.">
          {({ id, describedBy }) => <Input id={id} aria-describedby={describedBy} dir="ltr" value={typed.protected} spellCheck={false} autoComplete="off" onChange={(e) => write({ protected: e.target.value })} />}
        </Field>
        <Field label="Your rules for Claude Code" hint="In your own words: names, commit messages, pull requests. Claude Code writes them this way. Lodestone does the git work itself.">
          {({ id, describedBy }) => (
            <Textarea id={id} aria-describedby={describedBy} rows={4} maxLength={2000} value={typed.rules} placeholder="Commit messages begin with feat, fix or chore, in English, at most 60 characters." onChange={(e) => write({ rules: e.target.value })} />
          )}
        </Field>
        {facts.rule_files.length > 0 && <FoundRules projectId={project.id} rules={typed.rules} onAdd={(rule) => write({ rules: [typed.rules.trimEnd(), rule].filter(Boolean).join("\n") })} />}
        <SaveLine cannot={cannot} why={problem} busy={change.isPending} isSaved={change.isSuccess && isSame} error={change.error} />
      </form>
      <div className="flex min-w-0 flex-col gap-1 pb-3">
        <h3 className="text-xs text-fg2">New commit messages follow your last ones</h3>
        {facts.style.length === 0 ? <p>There is no commit yet.</p> : <ul>{facts.style.slice(0, 5).map((line, i) => <li key={i} dir="auto" className="wrap-anywhere">{line}</li>)}</ul>}
        <p className="text-fg2 wrap-anywhere">{facts.template ? `Pull requests begin with ${facts.template}.` : "There is no template for pull requests."}</p>
      </div>
    </Section>
  );
}
