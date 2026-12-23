import type { Project, ProjectSettings } from "@/bindings";
import { Switch } from "@/components/Field";
import { Section } from "@/components/Section";
import { errorMessage } from "@/lib/errors";
import { useProjectSettings } from "@/queries/hooks";

type SwitchName = "research_web" | "design_review";

/** What counts for a project that never said. The same as in the backend. */
const usual: Record<SwitchName, boolean> = { research_web: true, design_review: true };

/** A setting that is on or off, with what it does. */
function Toggle({ project, name, label, text }: { project: Project; name: SwitchName; label: string; text: string }) {
  const change = useProjectSettings(project.id);
  return (
    <div className="li flex-wrap">
      <span className="min-w-0 flex-1 basis-60">
        <span className="block">{label}</span>
        <span className="block text-xs text-fg2">{text}</span>
        {change.error && (
          <span role="alert" className="block text-xs text-failed">
            It was not changed. {errorMessage(change.error)}
          </span>
        )}
      </span>
      <Switch
        label={label}
        checked={project.settings[name] ?? usual[name]}
        onChange={(on) => !change.isPending && change.mutate({ ...project.settings, [name]: on } satisfies ProjectSettings)}
      />
    </div>
  );
}

/** The settings of a project that can be changed so far. */
export function Settings({ project }: { project: Project }) {
  return (
    <div className="cols grid-cols-[repeat(2,minmax(0,1fr))] gap-10">
      <div className="flex min-w-0 flex-col gap-6">
        <Section title="Research">
          <Toggle
            project={project}
            name="research_web"
            label="Look on the web"
            text="A task with the tag research may search and open pages. Its searches leave this computer. When this is off, it reads only the files of the project."
          />
        </Section>
        <Section title="Look and feel">
          <Toggle
            project={project}
            name="design_review"
            label="Design review"
            text="A task with the tag ui gets a second review, of its design, on a strong model. What must be corrected goes back into the task. This costs more tokens."
          />
        </Section>
      </div>
      <p className="text-fg2">Models, limits and the commands that check the work are not built yet.</p>
    </div>
  );
}
