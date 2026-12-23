import { useState, type ReactNode } from "react";
import { NavLink, useMatch, useNavigate } from "react-router";
import type { HealthReport } from "@/bindings";
import { Icon, type IconName } from "@/components/Icon";
import { Logo } from "@/components/Logo";
import { Menu } from "@/components/Menu";
import { StatusDot } from "@/components/Status";
import { cn } from "@/lib/cn";
import { readStored, writeStored } from "@/lib/storage";
import { useInbox } from "@/queries/inbox";
import { isOpen, useMessages } from "@/queries/messages";
import { useHealth, useProjects, useWorkNow, useWorkspaces } from "@/queries/hooks";

/**
 * The workspace's sections. Only the ones that are built are listed; each later phase adds its own
 * (Reports in 16).
 */
const sections: {
  label: string;
  icon: IconName;
  path: (ws: string) => string;
  count?: "projects" | "running" | "inbox";
}[] = [
  { label: "Home", icon: "home", path: (ws) => `/w/${ws}` },
  { label: "Projects", icon: "folder", path: (ws) => `/w/${ws}/projects`, count: "projects" },
  { label: "Live", icon: "activity", path: (ws) => `/w/${ws}/live`, count: "running" },
  { label: "Board", icon: "kanban", path: (ws) => `/w/${ws}/board` },
  { label: "Inbox", icon: "inbox", path: (ws) => `/w/${ws}/inbox`, count: "inbox" },
  { label: "Library", icon: "library", path: (ws) => `/w/${ws}/library` },
  { label: "Links", icon: "links", path: (ws) => `/w/${ws}/links` },
  { label: "Budget", icon: "gauge", path: (ws) => `/w/${ws}/budget` },
];

/** `isOn` marks it also on a screen that is not below its address. */
function NavItem({ to, end, title, isOn, children }: { to: string; end?: boolean; title?: string; isOn?: boolean; children: ReactNode }) {
  return (
    <NavLink to={to} end={end} title={title} className={({ isActive }) => cn("nav", (isActive || isOn) && "on")}>
      {children}
    </NavLink>
  );
}

const COLLAPSED_KEY = "lodestone.sidebarCollapsed";

/** Whether the sidebar is a thin strip of icons. The app remembers the choice. */
function useCollapsed(): [boolean, () => void] {
  const [collapsed, setCollapsed] = useState(() => readStored(COLLAPSED_KEY) === "1");
  const toggle = () => {
    writeStored(COLLAPSED_KEY, collapsed ? "0" : "1");
    setCollapsed(!collapsed);
  };
  return [collapsed, toggle];
}

/** Opens another workspace, or the list of all of them. */
function WorkspaceSwitcher({ workspaceId }: { workspaceId: string | null }) {
  const navigate = useNavigate();
  const workspaces = useWorkspaces();
  const current = workspaces.data?.find((w) => w.id === workspaceId);
  const items = [
    ...(workspaces.data ?? []).map((w) => ({
      label: w.name,
      current: w.id === workspaceId,
      onSelect: () => navigate(`/w/${w.id}`),
    })),
    { label: "All workspaces", icon: "tiles" as const, onSelect: () => navigate("/workspaces") },
  ];
  return (
    <Menu
      label="Workspaces"
      align="start"
      items={items}
      trigger={
        <button
          type="button"
          className="nav wsnav mb-2 border border-line text-fg"
          title="Switch workspace"
          aria-label={`Workspace: ${current?.name ?? "none"}. Switch workspace`}
        >
          <span className="wsname block min-w-0 flex-1 truncate">{current?.name ?? "Choose a workspace"}</span>
          <Icon name="chevrons-up-down" />
        </button>
      }
    />
  );
}

/** Links to the workspace's sections, with a count where it helps. */
function Sections({ workspaceId }: { workspaceId: string }) {
  // A workspace task is opened from Home.
  const isChange = useMatch("/w/:ws/changes/*") !== null;
  const work = useWorkNow(workspaceId).data;
  const asks = work?.asks.length ?? 0;
  const drops = useInbox(workspaceId).data?.filter((e) => e.dropped.state !== "done").length ?? 0;
  const waiting = drops + (useMessages(workspaceId).data?.filter(isOpen).length ?? 0);
  const counts = {
    projects: useProjects(workspaceId).data?.length,
    // Nothing is nothing to look at.
    running: work?.running.length || undefined,
    inbox: waiting || undefined,
  };
  const said = asks === 1 ? "1 question for you" : `${asks} questions for you`;
  const links = sections.map((s) => (
    <NavItem key={s.label} to={s.path(workspaceId)} end={s.label === "Home"} isOn={s.label === "Home" && isChange} title={s.count === "running" && asks > 0 ? `${s.label}, ${said}` : s.label}>
      <Icon name={s.icon} />
      {s.label}
      {s.count && counts[s.count] !== undefined && (
        <span className={cn("n", s.count === "running" && "text-run!")}>{counts[s.count]}</span>
      )}
      {s.count === "running" && asks > 0 && <StatusDot status="needs_human" className="asks">{said}</StatusDot>}
    </NavItem>
  ));
  return (
    <>
      {links}
      {/* On every screen, and there before the first question, so that a screen reader hears of it. */}
      <p role="status" className="sr-only">
        {asks > 0 && `${said} on Live`}
      </p>
    </>
  );
}

/** The workspace's projects, each with its status glyph. */
function ProjectList({ workspaceId }: { workspaceId: string }) {
  const projects = useProjects(workspaceId);
  if (!projects.data?.length) return <div className="flex-1" />;
  return (
    <>
      <div className="fade px-2 pt-4 pb-1 text-xs whitespace-nowrap text-fg3">Projects</div>
      <div className="scroll flex-1 overflow-x-hidden">
        {projects.data.map(({ project: p }) => (
          <NavItem key={p.id} to={`/p/${p.id}`} title={`${p.name}, ${p.status.replace("_", " ")}`}>
            <StatusDot status={p.status} />
            <span className="block min-w-0 truncate">{p.name}</span>
          </NavItem>
        ))}
      </div>
    </>
  );
}

/** One line about Claude Code, linking to the Debug screen. */
export function healthLine(h: HealthReport | undefined): { status: "done" | "failed" | "todo"; text: string } {
  if (!h) return { status: "todo", text: "Checking Claude Code" };
  if (!h.claude.found) return { status: "failed", text: "Claude Code not found" };
  // Major and minor only, so the state after it still fits; Debug shows the whole version.
  const version = h.claude.version ? ` ${h.claude.version.split(".").slice(0, 2).join(".")}` : "";
  return h.ready
    ? { status: "done", text: `Claude Code${version} · ready` }
    : { status: "failed", text: `Claude Code${version} · setup needed` };
}

function HealthLine() {
  const line = healthLine(useHealth().data);
  return (
    <NavLink to="/debug" title={line.text} className={({ isActive }) => cn("nav text-xs", isActive && "on")}>
      <span aria-hidden className="flex">
        <StatusDot status={line.status} />
      </span>
      <span className="block min-w-0 truncate">{line.text}</span>
    </NavLink>
  );
}

/** The left column: workspace switcher, sections, projects, settings and health. */
export function Sidebar({ workspaceId }: { workspaceId: string | null }) {
  const [collapsed, toggle] = useCollapsed();
  const action = collapsed ? "Expand" : "Collapse";
  return (
    <nav className={cn("side", collapsed && "mini")} aria-label="Main">
      <button
        type="button"
        className="logobtn"
        onClick={toggle}
        aria-label={`Lodestone, ${action.toLowerCase()} sidebar`}
        title={`${action} sidebar`}
      >
        <Logo extended={!collapsed} />
      </button>
      <WorkspaceSwitcher workspaceId={workspaceId} />
      {workspaceId && <Sections workspaceId={workspaceId} />}
      {workspaceId ? <ProjectList workspaceId={workspaceId} /> : <div className="flex-1" />}
      <div className="my-2 border-t border-line" />
      <NavItem to="/settings" title="Settings">
        <Icon name="settings" />
        Settings
      </NavItem>
      <NavItem to="/setup" title="Setup">
        <Icon name="wrench" />
        Setup
      </NavItem>
      <HealthLine />
      <button type="button" className="nav" onClick={toggle} aria-expanded={!collapsed} title={`${action} sidebar`}>
        <Icon name={collapsed ? "expand" : "collapse"} />
        {action}
      </button>
    </nav>
  );
}
