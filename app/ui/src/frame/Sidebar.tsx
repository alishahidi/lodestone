import { useMemo, useState, type ReactNode } from "react";
import { NavLink, useMatch, useNavigate } from "react-router";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { Skeleton } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Logo } from "@/components/Logo";
import { Menu } from "@/components/Menu";
import { Select } from "@/components/Select";
import { StatusDot, StatusLabel } from "@/components/Status";
import { cn } from "@/lib/cn";
import { readStored, writeStored } from "@/lib/storage";
import { useLate } from "@/lib/useLate";
import { useMediaQuery } from "@/lib/useMediaQuery";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { talksOf, type Talk } from "@/lib/talk";
import { useRecentWalks } from "@/queries/box";
import { useGitNow } from "@/queries/git";
import { useOpenWalks } from "@/queries/walks";
import { requestPath, titleOf, walkStatus } from "@/lib/walks";
import { needsWords, waitingIn, whoNeedsYou } from "@/lib/waiting";
import { brokenIn } from "@/screens/links/words";
import { useInbox } from "@/queries/inbox";
import { useFirstLook, useLinkCalls } from "@/queries/links";
import { isOpen, useMessages } from "@/queries/messages";
import { useAppSettings, useProjects, useSetTheme, useWorkNow, useWorkspaces } from "@/queries/hooks";
import { Early } from "./Early";
import { SearchButton } from "./SearchButton";
import { places, sections } from "./sections";
import { useChosenProject } from "./useChosenProject";
import { MayLookForUpdates, UpdateLine } from "./Updates";

/** `isOn` marks it also on a screen that is not below its address. */
function NavItem({ to, end, title, isOn, children }: { to: string; end?: boolean; title?: string; isOn?: boolean; children: ReactNode }) {
  return (
    <NavLink to={to} end={end} title={title} className={({ isActive }) => cn("nav", (isActive || isOn) && "on")}>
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

/** Heading of a group. A click hides what is below it, and the app remembers that. */
function Group({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  const key = `lodestone.group.${id}`;
  const [isShut, setShut] = useState(() => readStored(key) === "1");
  const toggle = () => {
    writeStored(key, isShut ? "0" : "1");
    setShut(!isShut);
  };
  return (
    <>
      <button type="button" className="fade grouphead" aria-expanded={!isShut} onClick={toggle}>
        <Icon name={isShut ? "chev" : "chevd"} />
        <span dir="auto" className="min-w-0 truncate">{title}</span>
      </button>
      {!isShut && children}
    </>
  );
}

/** Most talks in the sidebar. The others are in All my work. */
const MOST_TALKS = 5;

/** The last talks, so that one that was left is found again on every screen. Those that need the user stand first. */
function Talks({ workspaceId }: { workspaceId: string }) {
  const recent = useRecentWalks(workspaceId).data;
  const here = useMatch("/p/:id/request/:walk")?.params.walk;
  const talks = useMemo(() => {
    const all = talksOf(recent ?? []);
    const isUrgent = (t: Talk) => Number(t.now.walk.state === "needs_you" || t.now.walk.state === "running");
    return all.toSorted((a, b) => isUrgent(b) - isUrgent(a)).slice(0, MOST_TALKS);
  }, [recent]);
  return (
    <Group id="talks" title="Talks">
      {talks.map((talk) => {
        const { status, word } = walkStatus[talk.now.walk.state];
        const title = titleOf(talk.first.walk.request);
        const isHere = recent?.some((v) => v.walk.id === here && (v.walk.thread ?? v.walk.id) === talk.id);
        return (
          <NavItem key={talk.id} to={requestPath(talk.first)} isOn={isHere} title={`${title}, ${word}`}>
            <StatusDot status={status} />
            <span dir="auto" className="block min-w-0 truncate">{title}</span>
          </NavItem>
        );
      })}
      <NavItem to={`/w/${workspaceId}/requests`} title="All my work">
        <Icon name="task" />
        All my work
      </NavItem>
    </Group>
  );
}

/** Chooses the project whose places stand below. */
function ProjectChooser({ projects, project }: { projects: Project[]; project: Project }) {
  const navigate = useNavigate();
  const here = useMatch("/p/:id/:tab?")?.params.tab;
  return (
    <Select
      aria-label="Project"
      title="The places below belong to this project"
      icon="folder"
      find="Find a project"
      className="projectnav"
      value={project.id}
      options={projects.map((p) => ({ value: p.id, label: p.name }))}
      // Whoever looks at the branches of one project sees the branches of the next one.
      onChange={(id) => void navigate(`/p/${id}${here ? `/${here}` : ""}`)}
    />
  );
}

/** The places of the chosen project. */
function ProjectPlaces({ workspaceId, projects }: { workspaceId: string; projects: Project[] }) {
  const { project, tab } = useChosenProject(workspaceId);
  const needs = useWaiting(workspaceId);
  const changed = useGitNow(project?.id ?? "").data?.changed ?? 0;
  if (!project) return null;
  const count = needs.filter((w) => w.projectId === project.id && w.kind !== "walk").length;
  return (
    <>
      <ProjectChooser projects={projects} project={project} />
      {places.map((p) => (
        <NavItem key={p.tab} to={`/p/${project.id}${p.tab === "overview" ? "" : `/${p.tab}`}`} end isOn={tab !== undefined && p.also.includes(tab)} title={`${p.label} of ${project.name}`}>
          <Icon name={p.icon} />
          {p.label}
          {p.tab === "code" && changed > 0 && <span className="n" title={`${plural(changed, "file")} not committed`}>{changed}</span>}
          {p.tab === "board" && <NeedsCount count={count} isLast />}
        </NavItem>
      ))}
    </>
  );
}

/** What everybody needs first: a new message, and the search. */
function First({ workspaceId }: { workspaceId: string }) {
  const needs = useWaiting(workspaceId);
  return (
    <>
      <NavItem to={`/w/${workspaceId}`} end title={needs.length > 0 ? `New, ${needsWords(needs.length)}` : "New"}>
        <Icon name="edit" />
        New
        <NeedsCount count={needs.length} isLast />
      </NavItem>
      {/* On every screen, and there before the first of them, so that a screen reader hears of it. */}
      <p role="status" className="sr-only">
        {whoNeedsYou(needs)}
      </p>
    </>
  );
}

/** The places of the workspace, with a count where it helps. */
function Sections({ workspaceId }: { workspaceId: string }) {
  // A workspace task is opened from the overview.
  const isChange = useMatch("/w/:ws/changes/*") !== null;
  const work = useWorkNow(workspaceId).data;
  const drops = useInbox(workspaceId).data?.filter((e) => e.dropped.state !== "done").length ?? 0;
  useFirstLook(workspaceId);
  const broken = [...brokenIn(useLinkCalls(workspaceId).data).values()].reduce((a, b) => a + b, 0);
  const waiting = drops + (useMessages(workspaceId).data?.filter(isOpen).length ?? 0);
  const name = useWorkspaces().data?.find((w) => w.id === workspaceId)?.name ?? "Workspace";
  const counts = {
    projects: useProjects(workspaceId).data?.length,
    // Nothing is nothing to look at.
    running: work?.running.length || undefined,
    inbox: waiting || undefined,
  };
  return (
    <Group id="workspace" title={name}>
      {sections.map((s) => (
        <NavItem key={s.label} to={s.path(workspaceId)} isOn={s.label === "Overview" && isChange} title={s.label}>
          <Icon name={s.icon} />
          {s.label}
          {s.label === "Links" && broken > 0 && (
            <StatusLabel status="failed" className="asks ml-auto gap-1!">
              <span aria-hidden>{broken}</span>
              <span className="sr-only">{broken === 1 ? "1 does not fit" : `${broken} do not fit`}</span>
            </StatusLabel>
          )}
          {s.count && counts[s.count] !== undefined && (
            <span className={cn("n", s.count === "running" && "text-run!")}>{counts[s.count]}</span>
          )}
        </NavItem>
      ))}
    </Group>
  );
}

/** What belongs to the workspace: talks, the chosen project, and the places. All of it scrolls. */
function Middle({ workspaceId }: { workspaceId: string }) {
  const projects = useProjects(workspaceId);
  const list = useMemo(() => projects.data?.map((p) => p.project) ?? [], [projects.data]);
  const isLate = useLate(projects.isPending);
  return (
    <div className="scroll flex-1 overflow-x-hidden">
      <Talks workspaceId={workspaceId} />
      {projects.isError && !projects.data ? (
        <button type="button" className="nav h-auto! py-1 text-failed! whitespace-normal!" title="Try again" onClick={() => void projects.refetch()}>
          <Icon name="retry" />
          Projects could not be read
        </button>
      ) : isLate ? <RowShapes rows={4} /> : <ProjectPlaces workspaceId={workspaceId} projects={list} />}
      <Sections workspaceId={workspaceId} />
    </div>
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

/** The places in grey, until it is known to which workspace the open project belongs. */
function SectionShapes() {
  const isLate = useLate();
  return isLate ? <RowShapes rows={sections.length} /> : <div className="flex-1" />;
}

/** Light or dark, with one click. "As the computer has it" is in Settings. */
function ThemeButton() {
  const theme = useAppSettings().data?.theme;
  const setTheme = useSetTheme();
  const isLight = theme === "light" || (theme === "system" && document.documentElement.classList.contains("light"));
  const next = isLight ? "dark" : "light";
  return (
    <button type="button" className="nav" aria-label="Light or dark" title={`Use the ${next} theme`} onClick={() => setTheme.mutate(next, { onError: (e) => void toast.error(errorMessage(e)) })}>
      <Icon name={isLight ? "moon" : "sun"} />
      {next === "light" ? "Light" : "Dark"}
    </button>
  );
}

/** The left column: a new message, the search, the talks, the places of a project and of the workspace, and the settings. */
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
      {workspaceId && <First workspaceId={workspaceId} />}
      <SearchButton workspaceId={workspaceId} />
      {workspaceId ? <Middle workspaceId={workspaceId} /> : isFinding ? <SectionShapes /> : <div className="flex-1" />}
      <div className="my-2 border-t border-line" />
      <UpdateLine />
      <div className="sidefoot">
      <NavItem to="/settings" title="Settings">
        <Icon name="settings" />
        Settings
      </NavItem>
      <NavItem to="/setup" title="Setup">
        <Icon name="wrench" />
        Setup
      </NavItem>
      <ThemeButton />
      <button type="button" className="nav" onClick={toggle} aria-expanded={!collapsed} title={`${action} sidebar`}>
        <Icon name={collapsed ? "expand" : "collapse"} />
        {action}
      </button>
      </div>
    </nav>
  );
}
