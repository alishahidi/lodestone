import { useLayoutEffect, useRef } from "react";
import { Outlet, useLocation, useMatch } from "react-router";
import { LinkButton } from "@/components/Button";
import { OfflineBand } from "@/components/Feedback";
import { useHealth } from "@/queries/hooks";
import { Shortcuts } from "./ShortcutList";
import { Sidebar } from "./Sidebar";
import { SlimBox } from "./SlimBox";
import { StatusLine } from "./StatusLine";
import { useCurrentWorkspace } from "./useCurrentWorkspace";

/** Shows the offline band on every screen except Setup, which explains the problem itself. */
function Offline() {
  const health = useHealth();
  const onSetup = useMatch("/setup");
  if (onSetup || !health.data || health.data.claude.found) return null;
  return <OfflineBand action={<LinkButton to="/setup">Open Setup</LinkButton>} />;
}

/** The frame around every screen: sidebar, top bar and the scrolling view. */
export function AppFrame() {
  const { workspaceId, isFinding } = useCurrentWorkspace();
  const { pathname } = useLocation();
  const view = useRef<HTMLElement>(null);
  // The same element shows every page, and would keep how far the one before was scrolled.
  useLayoutEffect(() => {
    if (view.current) view.current.scrollTop = 0;
  }, [pathname]);
  return (
    <div className="app">
      <Shortcuts workspaceId={workspaceId} />
      <Sidebar workspaceId={workspaceId} isFinding={isFinding} />
      <div className="main">
        <Offline />
        <main ref={view} id="main" tabIndex={-1} className="view outline-none flex min-w-0 flex-col gap-6">
          <Outlet />
        </main>
        {workspaceId && <SlimBox workspaceId={workspaceId} />}
      </div>
      <StatusLine workspaceId={workspaceId} />
    </div>
  );
}
