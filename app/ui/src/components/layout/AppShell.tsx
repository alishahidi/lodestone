import { Bug, ChevronRight, LayoutGrid, Pause, Settings, Stethoscope } from "lucide-react";
import type { ReactNode } from "react";
import { Link, NavLink, Outlet, useLocation } from "react-router";
import { Button } from "@/components/ui/Button";
import { gaugeTone } from "@/components/ui/Gauge";
import { StatusDot } from "@/components/ui/StatusBadge";
import { WorkspaceChip } from "@/components/ui/WorkspaceChip";
import { cn } from "@/lib/cn";
import { useHealth, useProject, useWorkspace, useWorkspaces } from "@/queries/hooks";

/** The Lodestone mark: a horseshoe magnet. */
export function LogoMark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 1024 1024" className={className} aria-hidden>
      <path d="M312 288 v304 a200 200 0 0 0 400 0 v-304" fill="none" stroke="var(--ls-accent)" strokeWidth="112" />
      <rect x="256" y="232" width="112" height="112" fill="currentColor" />
      <rect x="656" y="232" width="112" height="112" fill="currentColor" />
    </svg>
  );
}

function NavItem({ to, end, icon, children }: { to: string; end?: boolean; icon: ReactNode; children: ReactNode }) {
  return (
    <NavLink
      to={to}
      end={end}
      className={({ isActive }) =>
        cn(
          "group relative flex h-8 items-center gap-2.5 rounded-md px-2.5 text-sm transition-colors duration-150",
          isActive ? "bg-surface-2 text-fg" : "text-muted hover:bg-surface-2/60 hover:text-fg",
        )
      }
    >
      {({ isActive }) => (
        <>
          <span
            aria-hidden
            className={cn(
              "absolute top-1.5 bottom-1.5 -left-3 w-[3px] rounded-r-full bg-accent transition-opacity duration-150",
              isActive ? "opacity-100 shadow-[0_0_10px_var(--ls-accent)]" : "opacity-0",
            )}
          />
          {icon}
          <span className="truncate">{children}</span>
        </>
      )}
    </NavLink>
  );
}

/** Requirements status at the foot of the sidebar. */
function HealthFooter() {
  const health = useHealth();
  const h = health.data;
  const ok = Boolean(h?.ready);
  return (
    <Link
      to="/setup"
      className="flex items-center gap-2.5 rounded-md px-2.5 py-2 text-xs text-muted transition-colors hover:bg-surface-2/60 hover:text-fg"
    >
      <StatusDot tone={h ? (ok ? "done" : "human") : "muted"} />
      <span className="min-w-0 flex-1 truncate">
        {!h ? "Checking…" : ok ? `Claude Code ${h.claude.version ?? ""}` : "Setup needed"}
      </span>
      <span className="text-faint">{ok ? "ready" : ""}</span>
    </Link>
  );
}

/** Sidebar listing workspaces and app-level screens. */
function Sidebar() {
  const workspaces = useWorkspaces();
  return (
    <nav aria-label="Main" className="flex w-60 shrink-0 flex-col border-r border-line bg-surface">
      <div className="flex h-14 items-center gap-2.5 px-5">
        <LogoMark className="size-5 text-fg" />
        <span className="text-base font-bold tracking-tight">Lodestone</span>
        <span className="ml-auto rounded px-1.5 py-0.5 text-[0.625rem] text-faint ring-1 ring-line-strong">v0.1</span>
      </div>

      <div className="scrollbar-thin flex-1 space-y-6 overflow-y-auto px-3 pt-3">
        <div className="space-y-0.5">
          <NavItem to="/workspaces" end icon={<LayoutGrid size={16} aria-hidden />}>
            All workspaces
          </NavItem>
        </div>

        <div>
          <div className="micro mb-2 px-2.5">Workspaces</div>
          <div className="space-y-0.5">
            {workspaces.data?.map((w) => (
              <NavItem key={w.id} to={`/w/${w.id}`} icon={<WorkspaceChip id={w.id} name={w.name} />}>
                {w.name}
              </NavItem>
            ))}
            {workspaces.data?.length === 0 && <p className="px-2.5 text-xs text-muted">None yet</p>}
          </div>
        </div>
      </div>

      <div className="space-y-0.5 border-t border-line px-3 py-3">
        <NavItem to="/setup" icon={<Stethoscope size={16} aria-hidden />}>
          Setup
        </NavItem>
        <NavItem to="/settings" icon={<Settings size={16} aria-hidden />}>
          Settings
        </NavItem>
        <NavItem to="/debug" icon={<Bug size={16} aria-hidden />}>
          Debug
        </NavItem>
        <div className="pt-2">
          <HealthFooter />
        </div>
      </div>
    </nav>
  );
}

/** Route segments as breadcrumb parts. */
function useCrumbs(): { label: string; to?: string }[] {
  const { pathname } = useLocation();
  const [, kind, id] = pathname.split("/");
  const project = useProject(kind === "p" && id ? id : "", { enabled: kind === "p" });
  const wsId = kind === "w" ? id : project.data?.workspace_id;
  const workspace = useWorkspace(wsId ?? "", { enabled: Boolean(wsId) });

  switch (kind) {
    case "w":
      return [{ label: "Workspaces", to: "/workspaces" }, { label: workspace.data?.name ?? "…" }];
    case "p":
      return [
        { label: "Workspaces", to: "/workspaces" },
        { label: workspace.data?.name ?? "…", to: wsId ? `/w/${wsId}` : undefined },
        { label: project.data?.name ?? "…" },
      ];
    case "setup":
      return [{ label: "Setup" }];
    case "settings":
      return [{ label: "Settings" }];
    case "debug":
      return [{ label: "Debug" }];
    default:
      return [{ label: "Workspaces" }];
  }
}

function Breadcrumbs() {
  const crumbs = useCrumbs();
  return (
    <nav aria-label="Breadcrumb" className="min-w-0">
      <ol className="flex items-center gap-1.5 text-sm">
        {crumbs.map((c, i) => {
          const last = i === crumbs.length - 1;
          return (
            <li key={i} className="flex min-w-0 items-center gap-1.5">
              {i > 0 && <ChevronRight size={14} className="shrink-0 text-faint" aria-hidden />}
              {c.to && !last ? (
                <Link to={c.to} className="truncate text-muted transition-colors hover:text-fg">
                  {c.label}
                </Link>
              ) : (
                <span className={cn("truncate", last ? "text-fg" : "text-muted")} aria-current={last ? "page" : undefined}>
                  {c.label}
                </span>
              )}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

/** Today's usage against the daily budget. Budgets arrive in phase 8. */
function UsagePill() {
  const used = 0;
  return (
    <div
      className="flex h-8 items-center gap-3 rounded-md px-3 ring-1 ring-line-strong ring-inset"
      title="Daily budgets arrive in a later phase"
    >
      <span className="micro">Today</span>
      <div
        role="progressbar"
        aria-label="Today's usage"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={used}
        className="h-1 w-16 overflow-hidden rounded-full bg-surface-2"
      >
        <div className={cn("h-full rounded-full", gaugeTone(used))} style={{ width: `${used}%` }} />
      </div>
      <span className="text-xs text-muted tabular-nums">no budget</span>
    </div>
  );
}

/** Top bar: breadcrumb, today's usage and the always-visible pause-all button. */
function TopBar() {
  return (
    <header className="flex h-14 shrink-0 items-center justify-between gap-6 border-b border-line bg-bg/70 px-8 backdrop-blur">
      <Breadcrumbs />
      <div className="flex shrink-0 items-center gap-2">
        <UsagePill />
        <Button size="sm" disabled title="Nothing is running">
          <Pause size={14} aria-hidden /> Pause all
        </Button>
      </div>
    </header>
  );
}

/** Frame around every screen. */
export function AppShell() {
  return (
    <div className="flex h-full">
      <Sidebar />
      <div className="main-glow flex min-w-0 flex-1 flex-col">
        <TopBar />
        <main id="main" className="scrollbar-thin min-h-0 flex-1 overflow-auto">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
