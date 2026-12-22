import { useEffect } from "react";
import { useMatch } from "react-router";
import { readLastWorkspace, writeLastWorkspace } from "@/lib/lastWorkspace";
import { useProject } from "@/queries/hooks";

/**
 * The workspace the frame shows: the one in the route (`/w/:ws`), the open project's, or the last one used.
 * Remembers it whenever the route names one.
 */
export function useCurrentWorkspace(): { workspaceId: string | null; projectId: string | null } {
  const ws = useMatch("/w/:ws/*")?.params.ws ?? null;
  const projectId = useMatch("/p/:id/*")?.params.id ?? null;
  const project = useProject(projectId ?? "", { enabled: Boolean(projectId) });
  const fromRoute = ws ?? project.data?.workspace_id ?? null;

  useEffect(() => {
    if (fromRoute) writeLastWorkspace(fromRoute);
  }, [fromRoute]);

  return { workspaceId: fromRoute ?? (projectId ? null : readLastWorkspace()), projectId };
}
