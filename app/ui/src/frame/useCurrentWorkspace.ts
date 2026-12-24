import { useEffect } from "react";
import { useMatch } from "react-router";
import { readLastWorkspace, writeLastWorkspace } from "@/lib/lastWorkspace";
import { useProject, useWorkspaces } from "@/queries/hooks";

/**
 * The workspace the frame shows: the one in the route (`/w/:ws`), the open project's, or the last one used.
 * `isFinding` until it is known to which one the open project belongs. Remembers it whenever the route names one. A remembered workspace that was deleted is ignored.
 */
export function useCurrentWorkspace(): { workspaceId: string | null; projectId: string | null; isFinding: boolean } {
  const ws = useMatch("/w/:ws/*")?.params.ws ?? null;
  const projectId = useMatch("/p/:id/*")?.params.id ?? null;
  const project = useProject(projectId ?? "", { enabled: Boolean(projectId) });
  const workspaces = useWorkspaces().data;
  const fromRoute = ws ?? project.data?.workspace_id ?? null;

  useEffect(() => {
    if (fromRoute) writeLastWorkspace(fromRoute);
  }, [fromRoute]);

  const last = readLastWorkspace();
  const lastExists = !workspaces || workspaces.some((w) => w.id === last);
  return { workspaceId: fromRoute ?? (projectId || !lastExists ? null : last), projectId, isFinding: !fromRoute && Boolean(projectId) && project.isPending };
}
