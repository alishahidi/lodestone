import { useRef, useState } from "react";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Switch, Textarea } from "@/components/Field";
import { Section } from "@/components/Section";
import { StatusLabel } from "@/components/Status";
import { useProjectSettings, useSetting } from "@/queries/hooks";
import { useSettingDraft } from "@/stores/planning";
import { notChanged, SaveLine, SettingSwitch } from "./parts";

/** What a session may use when a project never said. The same as in the backend. */
const usualTools = ["Read", "Edit", "Write", "MultiEdit", "Glob", "Grep", "Bash", "TodoWrite"];
/** The tool that starts subagents, with its older name. */
const starters = ["Agent", "Task"];

function Blocked({ project }: { project: Project }) {
  const change = useProjectSettings(project);
  const saved = { lines: (project.settings.bash_denylist ?? []).join("\n") };
  const { typed, write, forgetSaved } = useSettingDraft(project.id, "blocked", saved);
  const rules = [...new Set(typed.lines.split("\n").map((l) => l.trim()).filter(Boolean))];
  const isSame = rules.join("\n") === saved.lines;
  const cannot = isSame;
  return (
    <form
      className="flex min-w-0 flex-col gap-3 py-3"
      onSubmit={(e) => {
        e.preventDefault();
        if (!cannot && !change.isPending) change.mutate({ bash_denylist: rules }, { onSuccess: forgetSaved });
      }}
    >
      <Field
        label="Bash commands that are always blocked, one on each line"
        hint="* stands for any text, so npm run deploy* blocks everything that starts this way. Some are always blocked, such as git push."
      >
        {({ id, describedBy }) => (
          <Textarea id={id} aria-describedby={describedBy} rows={4} value={typed.lines} placeholder="npm run deploy*" spellCheck={false} onChange={(e) => write({ lines: e.target.value })} />
        )}
      </Field>
      <SaveLine cannot={cannot} busy={change.isPending} isSaved={change.isSuccess && isSame} error={change.error} />
    </form>
  );
}

/** The commands for which the user said "Always allow". */
function Allowed({ project }: { project: Project }) {
  const change = useProjectSettings(project);
  const rules = project.settings.always_allowed ?? [];
  const title = useRef<HTMLParagraphElement>(null);
  return (
    <div className="flex min-w-0 flex-col gap-2 py-3">
      <p ref={title} tabIndex={-1}>Commands that are always allowed</p>
      <p className="text-xs text-fg2">Sessions run exactly these without asking. You add one with "Always allow" when a session asks. The next session follows what you change here.</p>
      {rules.length === 0 ? (
        <p className="text-fg2">None yet.</p>
      ) : (
        <ul>
          {rules.map((rule) => (
            <li key={rule} className="li">
              <code className="min-w-0 flex-1 wrap-anywhere">{rule}</code>
              <Button
                aria-label={`Remove ${rule}`}
                onClick={() => {
                  change.mutate(({ always_allowed = [] }) => ({ always_allowed: always_allowed.filter((r) => r !== rule) }));
                  title.current?.focus();
                }}
              >
                Remove
              </Button>
            </li>
          ))}
        </ul>
      )}
      {change.isError && <p role="alert" className="text-xs text-failed">{notChanged(change.error)}</p>}
    </div>
  );
}

/** What a session may do. */
export function Permissions({ project }: { project: Project }) {
  const has = (project.settings.allowed_tools ?? usualTools).some((t) => starters.includes(t));
  return (
    <Section title="Permissions">
      <SettingSwitch
        project={project}
        label="Subagents"
        text="A session may give parts of its task to helpers of its own. They follow the same rules, and their tokens count too."
        checked={has}
        change={(on) => ({ allowed_tools = usualTools }) => ({ allowed_tools: [...allowed_tools.filter((t) => !starters.includes(t)), ...(on ? ["Agent"] : [])] })}
      />
      <Allowed project={project} />
      <Blocked project={project} />
    </Section>
  );
}

/** Whether a session goes on without asking. Turning it on takes a second step, turning it off does not. */
export function Autonomy({ project }: { project: Project }) {
  const { value: isOn, save, error } = useSetting(project, project.settings.full_autonomy ?? false, (on) => ({ full_autonomy: on }));
  const [asks, setAsks] = useState(false);
  const corner = useRef<HTMLDivElement>(null);
  // The button that is pressed goes away, so the switch gets the focus.
  const close = () => {
    setAsks(false);
    corner.current?.querySelector("button")?.focus();
  };
  const flip = () => {
    if (isOn) save(false);
    else setAsks(!asks);
  };
  return (
    <Section
      title="Full autonomy"
      action={
        <div ref={corner}>
          <Switch label="Full autonomy" checked={isOn} onChange={flip} />
        </div>
      }
    >
      <p className="py-3 text-fg2">Sessions never stop to ask for permission. Only the blocked commands and the limits to the task's own files still apply.</p>
      {asks && !isOn && (
        <div role="alert" className="flex min-w-0 flex-col gap-3 rounded bg-del p-4">
          <StatusLabel status="failed">This removes your safety stop</StatusLabel>
          <p>A session could delete files, change data or spend your whole budget before you notice. Use it only in a project you can afford to restore.</p>
          <div className="flex flex-wrap items-center gap-2">
            <Button onClick={close}>Keep asking me</Button>
            <Button
              variant="quietDanger"
              onClick={() => {
                save(true);
                close();
              }}
            >
              Turn on full autonomy
            </Button>
          </div>
        </div>
      )}
      {/* What is saved, and not what is only wanted: nobody should trust a stop that is not there. */}
      {project.settings.full_autonomy && (
        <div className="band bg-del">
          <StatusLabel status="failed">Full autonomy is on</StatusLabel>
          <span className="min-w-0 flex-1">Sessions in {project.name} act without asking.</span>
        </div>
      )}
      {Boolean(error) && (
        <p role="alert" className="text-xs text-failed">
          {notChanged(error)}
        </p>
      )}
    </Section>
  );
}
