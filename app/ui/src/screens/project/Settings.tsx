import { useState } from "react";
import type { Project, ProjectSettings } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Input, Switch, Textarea } from "@/components/Field";
import { Section } from "@/components/Section";
import { errorMessage } from "@/lib/errors";
import { useProjectSettings } from "@/queries/hooks";

type SwitchName = "research_web" | "design_review" | "design_screenshots";

/** What counts for a project that never said. The same as in the backend. */
const usual: Record<SwitchName, boolean> = { research_web: true, design_review: true, design_screenshots: false };

/** Most pages that one review looks at. The same as in the backend. */
const maxPages = 4;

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

/** What is wrong with the pages that somebody typed, if something is. */
function pagesProblem(pages: string[]): string | null {
  const wrong = pages.find((p) => !p.startsWith("/") || p.startsWith("//") || p.includes("\\"));
  if (wrong) return `"${wrong}" is no page of the project. A page starts with one slash, such as /invoices.`;
  return pages.length > maxPages ? `At most ${maxPages} pages. Each is up to 3 pictures.` : null;
}

/** How the project is started for the pictures, and which pages they show. */
function DevServer({ project }: { project: Project }) {
  const change = useProjectSettings(project.id);
  const { dev_server, design_pages } = project.settings;
  const [command, setCommand] = useState(dev_server ?? "");
  const [text, setText] = useState((design_pages ?? []).join("\n"));
  const pages = text.split("\n").map((p) => p.trim()).filter(Boolean);
  const problem = pagesProblem(pages);
  const isSame = command.trim() === (dev_server ?? "") && pages.join("\n") === (design_pages ?? []).join("\n");
  const save = () =>
    change.mutate({ ...project.settings, dev_server: command.trim() || null, design_pages: pages } satisfies ProjectSettings);
  return (
    <form
      className="flex flex-col gap-3 py-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (!problem && !isSame && !change.isPending) save();
      }}
    >
      <Field label="Dev server command" hint="It has to print its address or its port, such as http://localhost:5173.">
        {({ id, describedBy }) => (
          <Input id={id} aria-describedby={describedBy} value={command} placeholder="npm run dev" spellCheck={false} onChange={(e) => setCommand(e.target.value)} />
        )}
      </Field>
      <Field label="Pages, one on each line" hint="Without any it is the start page." error={problem}>
        {({ id, describedBy, invalid }) => (
          <Textarea id={id} aria-describedby={describedBy} aria-invalid={invalid} rows={3} value={text} placeholder="/" spellCheck={false} onChange={(e) => setText(e.target.value)} />
        )}
      </Field>
      <div className="flex flex-wrap items-center gap-3">
        <Button type="submit" disabled={isSame || Boolean(problem) || change.isPending}>
          Save
        </Button>
        <span role="status" className="text-xs text-fg2">
          {change.isSuccess && isSame && "Saved."}
        </span>
        {change.error && (
          <span role="alert" className="text-xs text-failed">
            It was not saved. {errorMessage(change.error)}
          </span>
        )}
      </div>
    </form>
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
          <Toggle
            project={project}
            name="design_screenshots"
            label="Pictures for the design review"
            text="Lodestone starts the project with the command below, takes pictures of its pages with the project's own Playwright, and ends it again. The pictures go to Claude Code. Nothing is started before you trust the project."
          />
          {(project.settings.design_screenshots ?? false) && <DevServer project={project} />}
        </Section>
      </div>
      <p className="text-fg2">Models, limits and the commands that check the work are not built yet.</p>
    </div>
  );
}
