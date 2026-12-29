import { followCutText } from "@/lib/cutText";
import { useEffect } from "react";
import { Navigate, Route, Routes, useNavigate } from "react-router";
import { ContextMenu } from "@/components/ContextMenu";
import { LoadingState } from "@/components/Feedback";
import { AppFrame } from "@/frame/AppFrame";
import { readLastWorkspace } from "@/lib/lastWorkspace";
import { keepTextScale } from "@/lib/textScale";
import { followTheme } from "@/lib/theme";
import { useAppSettings, useFollowWork, useWorkspaces } from "@/queries/hooks";
import { useOpenPlaces } from "@/queries/notifications";
import { useFollowWalks } from "@/queries/walks";
import { AppSettingsScreen } from "@/screens/AppSettingsScreen";
import { BoardScreen } from "@/screens/board/BoardScreen";
import { BudgetScreen } from "@/screens/budget/BudgetScreen";
import { DebugScreen } from "@/screens/DebugScreen";
import { ChangeScreen, NewChangeScreen } from "@/screens/changes/ChangeScreen";
import { NewScreen } from "@/screens/NewScreen";
import { OverviewScreen } from "@/screens/OverviewScreen";
import { ApplyDrop } from "@/screens/inbox/ApplyDrop";
import { DropScreen } from "@/screens/inbox/DropScreen";
import { InboxScreen } from "@/screens/inbox/InboxScreen";
import { LibraryScreen } from "@/screens/library/LibraryScreen";
import { LinksScreen } from "@/screens/links/LinksScreen";
import { LiveScreen } from "@/screens/live/LiveScreen";
import { ProjectsScreen } from "@/screens/ProjectsScreen";
import { ProjectScreen } from "@/screens/project/ProjectScreen";
import { RequestsScreen } from "@/screens/RequestsScreen";
import { ReportsScreen } from "./screens/reports/ReportsScreen";
import { TaskDialogs } from "@/screens/project/task/taskMenu";
import { TalkScreen } from "@/screens/talk/TalkScreen";
import { SetupScreen } from "@/screens/SetupScreen";
import { WorkspacesScreen } from "@/screens/WorkspacesScreen";

/**
 * Where the app opens: the last workspace, or the first one. Without any: Setup, which leads to a first project.
 */
export function startPath(workspaceIds: string[], last: string | null): string {
  if (last && workspaceIds.includes(last)) return `/w/${last}`;
  const first = workspaceIds[0];
  if (first) return `/w/${first}`;
  return "/setup";
}

function Start() {
  const workspaces = useWorkspaces();
  const ids = workspaces.data?.map((w) => w.id) ?? [];
  if (workspaces.isPending) return <LoadingState label="Opening Lodestone" />;
  return <Navigate to={startPath(ids, readLastWorkspace())} replace />;
}

function SetupRoute() {
  const navigate = useNavigate();
  return (
    <SetupScreen
      onDone={(workspaceId) => navigate(workspaceId ? `/w/${workspaceId}/library` : "/")}
      onProject={(project) => navigate(`/p/${project.id}/plan`)}
    />
  );
}

/** Routes and theme. */
export function App() {
  useFollowWork();
  useOpenPlaces();
  useFollowWalks();
  const settings = useAppSettings();
  const theme = settings.data?.theme;
  useEffect(() => {
    if (theme) return followTheme(theme);
  }, [theme]);

  useEffect(followCutText, []);
  useEffect(() => void keepTextScale(), []);

  return (
    <>
    <Routes>
      <Route index element={<Start />} />
      <Route element={<AppFrame />}>
        <Route path="w/:ws" element={<NewScreen />} />
        <Route path="w/:ws/overview" element={<OverviewScreen />} />
        <Route path="w/:ws/changes/new" element={<NewChangeScreen />} />
        <Route path="w/:ws/changes/:change" element={<ChangeScreen />} />
        <Route path="w/:ws/requests" element={<RequestsScreen />} />
        <Route path="w/:ws/projects" element={<ProjectsScreen />} />
        <Route path="w/:ws/live" element={<LiveScreen />} />
        <Route path="w/:ws/board" element={<BoardScreen />} />
        <Route path="w/:ws/inbox" element={<InboxScreen />} />
        <Route path="w/:ws/inbox/:drop" element={<DropScreen />} />
        <Route path="w/:ws/inbox/:drop/apply" element={<ApplyDrop />} />
        <Route path="w/:ws/library/:tab?" element={<LibraryScreen />} />
        <Route path="w/:ws/links" element={<LinksScreen />} />
        <Route path="w/:ws/budget" element={<BudgetScreen />} />
        <Route path="w/:ws/reports" element={<ReportsScreen />} />
        <Route path="p/:id/request/:walk" element={<TalkScreen />} />
        <Route path="p/:id/:tab?" element={<ProjectScreen />} />
        <Route path="workspaces" element={<WorkspacesScreen />} />
        <Route path="setup" element={<SetupRoute />} />
        <Route path="settings" element={<AppSettingsScreen />} />
        <Route path="debug" element={<DebugScreen />} />
      </Route>
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
    <ContextMenu />
    <TaskDialogs />
    </>
  );
}
