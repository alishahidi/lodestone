import { useEffect } from "react";
import { Navigate, Route, Routes, useNavigate } from "react-router";
import { LoadingState } from "@/components/Feedback";
import { AppFrame } from "@/frame/AppFrame";
import { readLastWorkspace } from "@/lib/lastWorkspace";
import { applyTheme } from "@/lib/theme";
import { useAppSettings, useHealth, useWorkspaces } from "@/queries/hooks";
import { AppSettingsScreen } from "@/screens/AppSettingsScreen";
import { DebugScreen } from "@/screens/DebugScreen";
import { HomeScreen } from "@/screens/HomeScreen";
import { ProjectsScreen } from "@/screens/ProjectsScreen";
import { ProjectScreen } from "@/screens/project/ProjectScreen";
import { SetupScreen } from "@/screens/SetupScreen";
import { WorkspacesScreen } from "@/screens/WorkspacesScreen";

/** Where the app opens: Setup until requirements are met, then the last workspace, the first one, or the list. */
export function startPath(ready: boolean, workspaceIds: string[], last: string | null): string {
  if (!ready) return "/setup";
  if (last && workspaceIds.includes(last)) return `/w/${last}`;
  const first = workspaceIds[0];
  return first ? `/w/${first}` : "/workspaces";
}

function Start() {
  const health = useHealth();
  const workspaces = useWorkspaces();
  if (health.isPending || workspaces.isPending) return <LoadingState label="Opening Lodestone" />;
  const ids = workspaces.data?.map((w) => w.id) ?? [];
  return <Navigate to={startPath(Boolean(health.data?.ready), ids, readLastWorkspace())} replace />;
}

function SetupRoute() {
  const navigate = useNavigate();
  return <SetupScreen onReady={() => navigate("/")} />;
}

/** Routes and theme. */
export function App() {
  const settings = useAppSettings();
  const theme = settings.data?.theme;
  useEffect(() => {
    if (theme) applyTheme(theme);
  }, [theme]);

  return (
    <Routes>
      <Route index element={<Start />} />
      <Route element={<AppFrame />}>
        <Route path="w/:ws" element={<HomeScreen />} />
        <Route path="w/:ws/projects" element={<ProjectsScreen />} />
        <Route path="p/:id/:tab?" element={<ProjectScreen />} />
        <Route path="workspaces" element={<WorkspacesScreen />} />
        <Route path="setup" element={<SetupRoute />} />
        <Route path="settings" element={<AppSettingsScreen />} />
        <Route path="debug" element={<DebugScreen />} />
      </Route>
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}
