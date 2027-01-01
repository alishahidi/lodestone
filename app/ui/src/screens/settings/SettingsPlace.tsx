import type { ReactNode } from "react";
import { Link, useNavigate, useSearchParams } from "react-router";
import type { Project } from "@/bindings";
import { Panes } from "@/components/Panes";
import { cn } from "@/lib/cn";
import { useChosenProject } from "@/frame/useChosenProject";
import { useCurrentWorkspace } from "@/frame/useCurrentWorkspace";

/** The parts of the settings, by the name in the address. */
export const appParts = { look: "Look", keys: "Reading and keys", notifications: "Notifications", claude: "Claude Code", programs: "Open folders in", app: "This app" } as const;
export const projectParts = { models: "Models and limits", checks: "Checks", git: "Git", permissions: "Permissions", design: "Look and feel", research: "Research", project: "The project itself" } as const;

/** One part. Without one in the address all of them stand below each other. The others are only hidden, so what was typed there stays. */
export function Part({ name, children }: { name: string; children: ReactNode }) {
  const at = useSearchParams()[0].get("part");
  return <div className="flex min-w-0 flex-col gap-6" hidden={at !== null && at !== name}>{children}</div>;
}

function List({ title, home, parts, isOpen, more }: { title: string; home: string; parts: Record<string, string>; isOpen: boolean; more?: ReactNode }) {
  const at = useSearchParams()[0].get("part");
  const item = (name: string | null, label: string) => (
    <li key={label}>
      <Link to={name ? `${home}?part=${name}` : home} aria-current={(isOpen && at === name) || undefined} className={cn("nav", isOpen && at === name && "on")}><span className="truncate">{label}</span></Link>
    </li>
  );
  return (
    <section aria-label={title}>
      <h2 dir="auto" className="truncate px-2 pb-1 text-xs text-fg2" title={title}>{title}</h2>
      <ul>
        {item(null, "Everything")}
        {Object.entries(parts).map(([name, label]) => item(name, label))}
        {more}
      </ul>
    </section>
  );
}

/** The settings of the app and of the chosen project as one place: the parts at the left, one of them or all of them open. */
export function SettingsPlace({ project, children }: { /** Whose settings are open. Without it those of the app. */ project?: Project; children: ReactNode }) {
  const { workspaceId } = useCurrentWorkspace();
  const chosen = useChosenProject(workspaceId).project;
  const shown = project ?? chosen;
  const params = useSearchParams()[0];
  const navigate = useNavigate();
  const home = project ? `/p/${project.id}/settings` : "/settings";
  const left = (
    <nav aria-label="Settings" className="scroll flex flex-1 flex-col gap-4 p-2">
      <List title="The app" home="/settings" parts={appParts} isOpen={!project} more={<li><Link to="/setup" className="nav">Check your tools</Link></li>} />
      {shown && <List title={shown.name} home={`/p/${shown.id}/settings`} parts={projectParts} isOpen={project !== undefined} more={<li><Link to={`/p/${shown.id}/library`} className="nav">What Claude reads here</Link></li>} />}
    </nav>
  );
  return (
    <div className="place">
      <div className="placehead">
        <h1 className="shrink-0 font-bold">Settings</h1>
        <span dir="auto" className="min-w-0 truncate text-fg2">{project ? `of ${project.name}. They count for the next session that starts` : "of the app"}</span>
      </div>
      <Panes name="settings" left={left} leftLabel="Parts" leftWidth={220} main={<div className="scroll flex flex-1 flex-col p-4">{children}</div>} mainLabel={project ? project.name : "The app"} isMainOpen={params.get("part") !== null || !params.has("list")} onBack={() => void navigate(`${home}?list`)} />
    </div>
  );
}
