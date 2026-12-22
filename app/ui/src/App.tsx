import { useEffect } from "react";
import { Navigate, Route, Routes, useNavigate } from "react-router";
import { AppShell } from "@/components/layout/AppShell";
import { LoadingState } from "@/components/ui/States";
import { applyTheme } from "@/lib/theme";
import { useAppSettings, useHealth } from "@/queries/hooks";
import { AppSettingsScreen } from "@/screens/AppSettingsScreen";
import { DebugScreen } from "@/screens/DebugScreen";
import { ProjectScreen } from "@/screens/project/ProjectScreen";
import { SetupScreen } from "@/screens/SetupScreen";
import { WorkspaceHome } from "@/screens/WorkspaceHome";
import { WorkspacesScreen } from "@/screens/WorkspacesScreen";

/** Sends the user to Setup until requirements are met, otherwise to workspaces. */
function Start() {
  const health = useHealth();
  if (health.isPending) return <LoadingState label="Checking requirements…" />;
  return <Navigate to={health.data?.ready ? "/workspaces" : "/setup"} replace />;
}

function SetupRoute() {
  const navigate = useNavigate();
  return <SetupScreen onReady={() => navigate("/workspaces")} />;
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
      <Route element={<AppShell />}>
        <Route path="setup" element={<SetupRoute />} />
        <Route path="workspaces" element={<WorkspacesScreen />} />
        <Route path="w/:workspaceId" element={<WorkspaceHome />} />
        <Route path="p/:projectId/:tab?" element={<ProjectScreen />} />
        <Route path="settings" element={<AppSettingsScreen />} />
        <Route path="debug" element={<DebugScreen />} />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Route>
    </Routes>
  );
}
