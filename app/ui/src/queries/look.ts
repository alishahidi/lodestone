import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/bindings";
import { qk } from "./keys";

const key = (projectId: string) => ["looking", projectId] as const;

/** What the last look at a project found, and whether one goes on, also after the screen was closed meanwhile. */
export function useLastLook(projectId: string) {
  const here = useIsMutating({ mutationKey: key(projectId) }) > 0;
  const last = useQuery({
    queryKey: qk.look(projectId),
    queryFn: () => commands.projectLastLook(projectId),
    refetchInterval: ({ state }) => (state.data?.is_looking ? 2_000 : false),
  });
  return { ...last, isLooking: here || Boolean(last.data?.is_looking) };
}

/** Tries the project's commands and says what tasks would miss. */
export function useLook(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: key(projectId),
    mutationFn: () => commands.projectLook(projectId),
    onSuccess: (look) => qc.setQueryData(qk.look(projectId), { look, is_looking: false }),
  });
}

export const useStopLook = (projectId: string) => useMutation({ mutationFn: () => commands.projectStopLook(projectId) });
