import { useMutation, useMutationState, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { homeDir } from "@tauri-apps/api/path";
import { commands, type CreateProjectInput, type JobSize, type ProjectSummary, type Theme } from "@/bindings";
import { listenForTries, usePlanning } from "@/stores/planning";
import { qk } from "./keys";

/** Requirements check (claude, sign-in, git). */
export function useHealth() {
  return useQuery({ queryKey: qk.health, queryFn: () => commands.healthCheck(), staleTime: 60_000 });
}

/** The user's home folder, to shorten paths. Paths stay whole if it cannot be read. */
export function useHomeDir(): string | null {
  return useQuery({ queryKey: qk.homeDir, queryFn: () => homeDir(), staleTime: Infinity }).data ?? null;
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

/** The projects of one workspace among several. */
export interface WorkspaceProjects {
  /** Missing while they load, or when they could not be read. */
  projects: ProjectSummary[] | undefined;
  error: unknown;
}

/** Projects of several workspaces, in the order of `workspaceIds`. */
export function useProjectsByWorkspace(workspaceIds: string[]): WorkspaceProjects[] {
  return useQueries({
    queries: workspaceIds.map((id) => ({ queryKey: qk.projects(id), queryFn: () => commands.projectList(id) })),
    combine: (results) => results.map((r) => ({ projects: r.data, error: r.error })),
  });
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

/** Changes a project's name, stack and task prefix. */
export function useUpdateProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; name: string; stackHint: string; keyPrefix: string }) =>
      commands.projectUpdate(v.id, v.name, v.stackHint, v.keyPrefix),
    onSuccess: (p) => {
      qc.setQueryData(qk.project(p.id), p);
      qc.invalidateQueries({ queryKey: qk.projects(p.workspace_id) });
      // Activity shows task keys, which start with the prefix.
      qc.invalidateQueries({ queryKey: qk.activity(p.id) });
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

/** The request a project is planning, or null when none is sized yet. */
export function usePlanDraft(projectId: string) {
  return useQuery({ queryKey: qk.plan(projectId), queryFn: () => commands.planGet(projectId) });
}

/** Asks Claude Code how big a request is. It goes on when the user leaves the screen: see {@link useSizing}. */
export function useSizeRequest(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.sizing(projectId),
    mutationFn: async (request: string) => {
      await listenForTries();
      return commands.planSizeRequest(projectId, request);
    },
    onMutate: () => usePlanning.getState().setAttempt(projectId, 1),
    onSuccess: (draft) => {
      qc.setQueryData(qk.plan(projectId), draft);
      usePlanning.getState().clearText(projectId);
    },
    // Every try is a run with its usage, also one that failed.
    onSettled: () => {
      qc.invalidateQueries({ queryKey: qk.activity(projectId) });
      qc.invalidateQueries({ queryKey: qk.allProjects });
    },
  });
}

/** The project's latest sizing, whichever screen started it. */
export function useSizing(projectId: string) {
  return useMutationState({
    filters: { mutationKey: qk.sizing(projectId) },
    select: (m) => ({ status: m.state.status, error: m.state.error as unknown }),
  }).at(-1);
}

/** Changes the size to plan for. Quick changes are saved one after the other. */
export function useSetPlanSize(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    scope: { id: `plan-size-${projectId}` },
    mutationFn: (size: JobSize) => commands.planSetSize(projectId, size),
    onSuccess: (draft) => qc.setQueryData(qk.plan(projectId), draft),
  });
}

/** Stops a project's planning run. */
export function useCancelPlanning(projectId: string) {
  return useMutation({ mutationFn: () => commands.planCancel(projectId) });
}
