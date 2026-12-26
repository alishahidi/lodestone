import { useEffect, useRef, useState, type ReactNode } from "react";
import { NavLink, useMatch, useNavigate } from "react-router";
import type { HealthReport } from "@/bindings";
import type { contextMenu } from "@/components/ContextMenu";
import { Skeleton } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Logo } from "@/components/Logo";
import { Menu } from "@/components/Menu";
import { StatusDot, StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { readStored, writeStored } from "@/lib/storage";
import { useLate } from "@/lib/useLate";
import { useMediaQuery } from "@/lib/useMediaQuery";
import { useOpenWalks } from "@/queries/walks";
import { requestPath, titleOf, walkStatus } from "@/lib/walks";
import { needsWords, waitingIn, whoNeedsYou } from "@/lib/waiting";
import { useInbox } from "@/queries/inbox";
import { isOpen, useMessages } from "@/queries/messages";
import { useHealth, useProjects, useWorkNow, useWorkspaces } from "@/queries/hooks";
import { useProjectMenu } from "@/screens/projects/projectMenu";
import { Early } from "./Early";
import { sections } from "./sections";
import { MayLookForUpdates, UpdateLine } from "./Updates";

/** `isOn` marks it also on a screen that is not below its address. */
function NavItem({ to, end, title, isOn, children, ...menu }: { to: string; end?: boolean; title?: string; isOn?: boolean; children: ReactNode } & Partial<ReturnType<typeof contextMenu>>) {
  return (
    <NavLink {...menu} to={to} end={end} title={title} className={({ isActive }) => cn("nav", (isActive || isOn) && "on")}>
      {children}
    </NavLink>
  );
}

const COLLAPSED_KEY = "lodestone.sidebarCollapsed";

/**
 * Whether the sidebar is a thin strip of icons. The app remembers the choice. In a narrow window, or with large zoom, it is one
 * until the user opens it, and that is not remembered.
 */
function useCollapsed(): [boolean, () => void] {
  const isNarrow = useMediaQuery("(max-width: 800px)");
  const [isOpened, setOpened] = useState(false);
  const [collapsed, setCollapsed] = useState(() => readStored(COLLAPSED_KEY) === "1");
  if (isNarrow) return [!isOpened, () => setOpened(!isOpened)];
  const toggle = () => {
    writeStored(COLLAPSED_KEY, collapsed ? "0" : "1");
    setCollapsed(!collapsed);
  };
  return [collapsed, toggle];
}

/** Opens another workspace, or the list of all of them. */
function WorkspaceSwitcher({ workspaceId, isFinding }: { workspaceId: string | null; isFinding: boolean }) {
  const navigate = useNavigate();
  const workspaces = useWorkspaces();
  const current = workspaces.data?.find((w) => w.id === workspaceId);
  const isWaiting = isFinding || (workspaceId !== null && workspaces.isPending);
  const isLate = useLate(isWaiting);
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
          aria-label={`Workspace: ${current?.name ?? (isWaiting ? "loading" : "none")}. Switch workspace`}
        >
          <span className="wsname block min-w-0 flex-1 truncate">{current?.name ?? (isWaiting ? isLate && <Skeleton width="96px" /> : "Choose a workspace")}</span>
          <Icon name="chevrons-up-down" />
        </button>
      }
    />
  );
}

/** Everything in a workspace that needs the user now. */
function useWaiting(workspaceId: string) {
  const work = useWorkNow(workspaceId).data;
  const walks = useOpenWalks(workspaceId).data;
  return work ? waitingIn(work, walks) : [];
}

/** How many things need the user, as a number to see and in words to hear. Nothing when none does. */
function NeedsCount({ count, isLast }: { count: number; isLast: boolean }) {
  if (count === 0) return null;
  return (
    <StatusLabel status="needs_human" className={cn("asks gap-1!", isLast && "ml-auto")}>
      <span>
        <span aria-hidden>{count}</span>
        <span className="sr-only">{needsWords(count)}</span>
      </span>
    </StatusLabel>
  );
}

/** Links to the workspace's sections, with a count where it helps. */
function Sections({ workspaceId }: { workspaceId: string }) {
  // A workspace task is opened from Home.
  const isChange = useMatch("/w/:ws/changes/*") !== null;
  const work = useWorkNow(workspaceId).data;
  const needs = useWaiting(workspaceId);
  const drops = useInbox(workspaceId).data?.filter((e) => e.dropped.state !== "done").length ?? 0;
  const waiting = drops + (useMessages(workspaceId).data?.filter(isOpen).length ?? 0);
  const counts = {
    projects: useProjects(workspaceId).data?.length,
    // Nothing is nothing to look at.
    running: work?.running.length || undefined,
    inbox: waiting || undefined,
  };
  const links = sections.map((s) => (
    <NavItem key={s.label} to={s.path(workspaceId)} end={s.label === "Home"} isOn={s.label === "Home" && isChange} title={s.count === "running" && needs.length > 0 ? `${s.label}, ${needsWords(needs.length)}` : s.label}>
      <Icon name={s.icon} />
      {s.label}
      {s.count && counts[s.count] !== undefined && (
        <span className={cn("n", s.count === "running" && "text-run!")}>{counts[s.count]}</span>
      )}
      {s.count === "running" && <NeedsCount count={needs.length} isLast={!counts.running} />}
    </NavItem>
  ));
  return (
    <>
      {links}
      {/* On every screen, and there before the first of them, so that a screen reader hears of it. */}
      <p role="status" className="sr-only">
        {whoNeedsYou(needs)}
      </p>
    </>
  );
}

/** Rows in grey, in the place of links that are not known yet. */
function RowShapes({ rows }: { rows: number }) {
  return (
    <div aria-hidden className="flex-1 overflow-hidden">
      {Array.from({ length: rows }, (_, i) => <div key={i} className="flex h-8 items-center gap-2 px-2"><Skeleton width="16px" /><Skeleton width={i % 2 ? "88px" : "112px"} /></div>)}
    </div>
  );
}

/** The sections in grey, until it is known to which workspace the open project belongs. */
function SectionShapes() {
  const isLate = useLate();
  return isLate ? <RowShapes rows={sections.length} /> : <div className="flex-1" />;
}

/** Most open requests in the sidebar. The others are under Requests. */
const MOST_OPEN = 5;

/** The requests that are not over, so that one that was closed is found again on every screen. */
function OpenOnes({ workspaceId }: { workspaceId: string }) {
  const open = (useOpenWalks(workspaceId).data ?? []).slice(0, MOST_OPEN);
  if (open.length === 0) return null;
  return (
    <>
      <div className="fade px-2 pt-4 pb-1 text-xs whitespace-nowrap text-fg3">Open requests</div>
      {open.map((view) => {
        const { status, word } = walkStatus[view.walk.state];
        const title = titleOf(view.walk.request);
        return (
          <NavItem key={view.walk.id} to={requestPath(view)} title={`Request, ${word}: ${title}`}>
            <StatusDot status={status} />
            <span dir="auto" className="block min-w-0 truncate">{title}</span>
          </NavItem>
        );
      })}
    </>
  );
}

/** The workspace's projects, each with its status glyph. */
function ProjectList({ workspaceId }: { workspaceId: string }) {
  const projects = useProjects(workspaceId);
  const needs = useWaiting(workspaceId);
  const menu = useProjectMenu();
  const needOf = (id: string) => needs.filter((w) => w.projectId === id).length;
  const open = useMatch("/p/:id/*")?.params.id;
  const list = useRef<HTMLDivElement>(null);
  const isThere = projects.data?.some((p) => p.project.id === open);
  useEffect(() => {
    if (isThere) list.current?.querySelector(".on")?.scrollIntoView?.({ block: "nearest" });
  }, [open, isThere]);
  const isLate = useLate(projects.isPending);
  if (isLate) return <><div className="fade px-2 pt-4 pb-1 text-xs whitespace-nowrap text-fg3">Projects</div><RowShapes rows={4} /></>;
  if (!projects.data?.length) return <div className="flex-1" />;
  return (
    <>
      {/* The headings scroll too: the smallest window has no room for more that stands still. */}
      <div ref={list} className="scroll flex-1 overflow-x-hidden">
        <OpenOnes workspaceId={workspaceId} />
        <div className="fade px-2 pt-4 pb-1 text-xs whitespace-nowrap text-fg3">Projects</div>
        {projects.data.map(({ project: p }) => (
          <NavItem key={p.id} {...menu(p)} to={`/p/${p.id}`} title={[p.name, p.status.replace("_", " "), needOf(p.id) > 0 && needsWords(needOf(p.id))].filter(Boolean).join(", ")}>
            <StatusDot status={p.status} />
            <span dir="auto" className="block min-w-0 truncate">{p.name}</span>
            <NeedsCount count={needOf(p.id)} isLast />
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
      <span dir="auto" className="block min-w-0 truncate">{line.text}</span>
    </NavLink>
  );
}

/** The left column: workspace switcher, sections, projects, settings and health. */
export function Sidebar({ workspaceId, isFinding }: { workspaceId: string | null; isFinding: boolean }) {
  const [collapsed, toggle] = useCollapsed();
  const action = collapsed ? "Expand" : "Collapse";
  return (
    <nav className={cn("side", collapsed && "mini")} aria-label="Main">
      <div className="sidehead">
        <button
          type="button"
          className="logobtn"
          onClick={toggle}
          aria-label={`Lodestone, ${action.toLowerCase()} sidebar`}
          title={`${action} sidebar`}
        >
          <Logo extended={!collapsed} />
        </button>
        <Early>
          <MayLookForUpdates />
        </Early>
      </div>
      <WorkspaceSwitcher workspaceId={workspaceId} isFinding={isFinding} />
      {workspaceId && <Sections workspaceId={workspaceId} />}
      {workspaceId ? <ProjectList workspaceId={workspaceId} /> : isFinding ? <SectionShapes /> : <div className="flex-1" />}
      <div className="my-2 border-t border-line" />
      <UpdateLine />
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
