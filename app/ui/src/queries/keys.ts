/** Query keys, in one place so invalidation stays consistent. */
export const qk = {
  health: ["health"] as const,
  homeDir: ["home-dir"] as const,
  appSettings: ["app-settings"] as const,
  workspaces: ["workspaces"] as const,
  workspace: (id: string) => ["workspace", id] as const,
  allProjects: ["projects"] as const,
  projects: (workspaceId: string) => ["projects", workspaceId] as const,
  project: (id: string) => ["project", id] as const,
  plan: (projectId: string) => ["plan", projectId] as const,
  planning: (projectId: string) => ["planning", projectId] as const,
  planningStep: (projectId: string, step: string) => ["planning", projectId, step] as const,
  planAnswers: (projectId: string) => ["plan-answers", projectId] as const,
  activity: (projectId: string | null) => ["activity", projectId] as const,
};
