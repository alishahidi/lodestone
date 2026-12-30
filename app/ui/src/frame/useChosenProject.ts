import { useEffect } from "react";
import { useMatch } from "react-router";
import type { Project } from "@/bindings";
import { useProjects } from "@/queries/hooks";
import { readStored, writeStored } from "@/lib/storage";

const keyOf = (workspaceId: string) => `lodestone.lastProject.${workspaceId}`;

/** The project whose places stand in the sidebar: the open one, or the one that was open last in this workspace, or the one that was worked on last. */
export function useChosenProject(workspaceId: string | null): { project: Project | undefined; /** The open part of it. */ tab: string | undefined } {
  const match = useMatch("/p/:id/*");
  const open = match?.params.id;
  const summaries = useProjects(workspaceId ?? "").data ?? [];
  const projects = summaries.toSorted((a, b) => (b.last_activity ?? 0) - (a.last_activity ?? 0)).map((p) => p.project);
  const isKnown = projects.some((p) => p.id === open);
  useEffect(() => {
    if (workspaceId && open && isKnown) writeStored(keyOf(workspaceId), open);
  }, [workspaceId, open, isKnown]);
  const last = workspaceId ? readStored(keyOf(workspaceId)) : null;
  const project = projects.find((p) => p.id === open) ?? projects.find((p) => p.id === last) ?? projects[0];
  return { project, tab: open ? match?.params["*"]?.split("/")[0] : undefined };
}
