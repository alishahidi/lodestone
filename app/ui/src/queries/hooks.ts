import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type CreateProjectInput, type Theme } from "@/bindings";
import { qk } from "./keys";

/** Requirements check (claude, sign-in, git). */
export function useHealth() {
  return useQuery({ queryKey: qk.health, queryFn: () => commands.healthCheck(), staleTime: 60_000 });
}

/** App-level settings. */
export function useAppSettings() {
  return useQuery({ queryKey: qk.appSettings, queryFn: () => commands.settingsGetApp() });
}

/** Saves the theme. */
export function useSetTheme() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (theme: Theme) => commands.settingsSetTheme(theme),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.appSettings }),
  });
}

/** Sets or clears the claude path override. */
export function useSetClaudePath() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (path: string | null) => commands.settingsSetClaudePath(path),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: qk.health });
      qc.invalidateQueries({ queryKey: qk.appSettings });
    },
  });
}

/** All workspaces. */
export function useWorkspaces() {
  return useQuery({ queryKey: qk.workspaces, queryFn: () => commands.workspaceList() });
}

/** One workspace. */
export function useWorkspace(id: string, opts: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: qk.workspace(id), queryFn: () => commands.workspaceGet(id), enabled: opts.enabled });
}

/** Creates a workspace. */
export function useCreateWorkspace() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { name: string; description: string }) => commands.workspaceCreate(v.name, v.description),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.workspaces }),
  });
}

/** Renames a workspace. */
export function useUpdateWorkspace() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; name: string; description: string }) =>
      commands.workspaceUpdate(v.id, v.name, v.description),
    onSuccess: (ws) => {
      qc.invalidateQueries({ queryKey: qk.workspaces });
      qc.setQueryData(qk.workspace(ws.id), ws);
    },
  });
}

/** Deletes a workspace. */
export function useDeleteWorkspace() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => commands.workspaceDelete(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.workspaces }),
  });
}

/** Projects of a workspace with their stats. */
export function useProjects(workspaceId: string) {
  return useQuery({ queryKey: qk.projects(workspaceId), queryFn: () => commands.projectList(workspaceId) });
}

/** One project. */
export function useProject(id: string, opts: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: qk.project(id), queryFn: () => commands.projectGet(id), enabled: opts.enabled });
}

/** Creates a project. */
export function useCreateProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateProjectInput) => commands.projectCreate(input),
    onSuccess: (p) => qc.invalidateQueries({ queryKey: qk.projects(p.workspace_id) }),
  });
}

/** Renames a project. */
export function useUpdateProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; name: string; stackHint: string }) =>
      commands.projectUpdate(v.id, v.name, v.stackHint),
    onSuccess: (p) => {
      qc.setQueryData(qk.project(p.id), p);
      qc.invalidateQueries({ queryKey: qk.projects(p.workspace_id) });
    },
  });
}

/** Deletes a project's records. */
export function useDeleteProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; workspaceId: string }) => commands.projectDelete(v.id),
    onSuccess: (_r, v) => qc.invalidateQueries({ queryKey: qk.projects(v.workspaceId) }),
  });
}

/** Recent activity for a project, or everywhere. */
export function useActivity(projectId: string | null, limit = 50) {
  return useQuery({
    queryKey: qk.activity(projectId),
    queryFn: () => commands.activityList(projectId, limit),
  });
}
