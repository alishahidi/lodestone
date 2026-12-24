import type { Project } from "@/bindings";
import { Field, Input, Textarea } from "@/components/Field";
import { Section } from "@/components/Section";
import { useProjectSettings } from "@/queries/hooks";
import { usePlanning } from "@/stores/planning";
import { ReadyCheck } from "./ReadyCheck";
import { HowItWorks } from "./settings/HowItWorks";
import { CheckCommands } from "./settings/CheckCommands";
import { Limits, Models } from "./settings/Limits";
import { Autonomy, Permissions } from "./settings/Permissions";
import { ProjectItself } from "./settings/ProjectItself";
import { TaskFolder } from "./settings/TaskFolder";
import { SaveLine, SettingSwitch } from "./settings/parts";

type SwitchName = "research_web" | "design_review" | "design_screenshots";

/** What counts for a project that never said. The same as in the backend. */
const usual: Record<SwitchName, boolean> = { research_web: true, design_review: true, design_screenshots: false };

/** Most pages that one review looks at. The same as in the backend. */
const maxPages = 4;

/** A setting that is on or off, with what it does. */
function Toggle({ project, name, label, text }: { project: Project; name: SwitchName; label: string; text: string }) {
  return <SettingSwitch project={project} label={label} text={text} checked={project.settings[name] ?? usual[name]} change={(on) => ({ [name]: on })} />;
}

/** What is wrong with the pages that somebody typed, if something is. */
function pagesProblem(pages: string[]): string | null {
  const wrong = pages.find((p) => !p.startsWith("/") || p.startsWith("//") || p.includes("\\"));
  if (wrong) return `"${wrong}" is no page of the project. A page starts with one slash, such as /invoices.`;
  return pages.length > maxPages ? `At most ${maxPages} pages. Each is up to 3 pictures.` : null;
}

/** How the project is started for the pictures, and which pages they show. */
function DevServer({ project }: { project: Project }) {
  const change = useProjectSettings(project);
  const { dev_server, design_pages } = project.settings;
  const saved = { command: dev_server ?? "", pages: (design_pages ?? []).join("\n") };
  // Kept when the user leaves the tab, and when the switch is turned off and on.
  const draft = usePlanning((s) => s.devServers[project.id]);
  const setDraft = usePlanning((s) => s.setDevServer);
  const { command, pages: text } = draft ?? saved;
  const write = (typed: Partial<typeof saved>) => setDraft(project.id, { command, pages: text, ...typed });
  const pages = text.split("\n").map((p) => p.trim()).filter(Boolean);
  const problem = pagesProblem(pages);
  const isSame = command.trim() === saved.command && pages.join("\n") === saved.pages;
  const cannot = isSame || Boolean(problem);
  const save = () =>
    change.mutate(
      { dev_server: command.trim() || null, design_pages: pages },
      {
        onSuccess: () => {
          // What was typed while it was saved stays.
          if (usePlanning.getState().devServers[project.id] === draft) setDraft(project.id, undefined);
        },
      },
    );
  return (
    <form
      className="flex flex-col gap-3 py-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (!cannot && !change.isPending) save();
      }}
    >
      <Field label="Dev server command" hint="It has to print its address or its port, such as http://localhost:5173.">
        {({ id, describedBy }) => (
          <Input id={id} aria-describedby={describedBy} value={command} placeholder="npm run dev" spellCheck={false} onChange={(e) => write({ command: e.target.value })} />
        )}
      </Field>
      <Field label="Pages, one on each line" hint="Without any it is the start page." error={problem}>
        {({ id, describedBy, invalid }) => (
          <Textarea id={id} aria-describedby={describedBy} aria-invalid={invalid} rows={3} value={text} placeholder="/" spellCheck={false} onChange={(e) => write({ pages: e.target.value })} />
        )}
      </Field>
      <SaveLine cannot={cannot} busy={change.isPending} isSaved={change.isSuccess && isSame} error={change.error} />
    </form>
  );
}

/** What the review of the design looks at. */
function LookAndFeel({ project }: { project: Project }) {
  const { design_screenshots: pictures = false, design_review = usual.design_review, dev_server } = project.settings;
  const missing = !pictures
    ? null
    : !design_review
      ? "No pictures are taken while the design review is off."
      : !dev_server && "No pictures are taken before you save the command of the dev server.";
  return (
    <Section title="Look and feel">
      <Toggle
        project={project}
        name="design_review"
        label="Design review"
        text="A task with the tag ui gets a second review, of its design, on a strong model. What must be corrected goes back into the task. This costs more tokens."
      />
      <Toggle
        project={project}
        name="design_screenshots"
        label="Pictures for the design review"
        text="Lodestone starts the project with the command below, takes pictures of its pages with the project's own Playwright, and ends it again. The pictures go to Claude Code. Nothing is started before you trust the project."
      />
      {missing && <p className="pb-2 text-xs text-fg2">{missing}</p>}
      {pictures && <DevServer project={project} />}
    </Section>
  );
}

/** How Lodestone works on this project. */
export function Settings({ project }: { project: Project }) {
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <p className="text-fg2">What you change here counts for the next session that starts.</p>
      <div className="cols grid-cols-[repeat(2,minmax(0,1fr))] gap-10">
        <div className="flex min-w-0 flex-col gap-6">
          <Models project={project} />
          <Limits project={project} />
          <Section title="Research">
            <Toggle
              project={project}
              name="research_web"
              label="Look on the web"
              text="A task with the tag research may search and open pages. Its searches leave this computer. When this is off, it reads only the files of the project."
            />
          </Section>
          <LookAndFeel project={project} />
          <CheckCommands project={project} />
          <TaskFolder project={project} />
        </div>
        <div className="flex min-w-0 flex-col gap-6">
          <ReadyCheck project={project} />
          <HowItWorks project={project} />
          <Permissions project={project} />
          <Autonomy project={project} />
          <ProjectItself project={project} />
        </div>
      </div>
    </div>
  );
}
