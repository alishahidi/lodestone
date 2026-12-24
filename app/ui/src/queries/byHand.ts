import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type FolderOf, type OpenCommands, type OpenWith, type Task } from "@/bindings";
import { refreshWork } from "./hooks";
import { qk } from "./keys";

/** Opens a folder in one of the user's own programs. */
export function useOpenFolder() {
  return useMutation({ mutationFn: (v: { of: FolderOf; with: OpenWith }) => commands.folderOpen(v.of, v.with) });
}

/** Saves the commands for these programs. */
export function useSetOpenWith() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (own: OpenCommands) => commands.settingsSetOpenWith(own),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.appSettings }),
  });
}

/** Opens a terminal in which the user goes on with the task. */
export function useByHand(task: Task) {
  const qc = useQueryClient();
  return useMutation({ mutationFn: () => commands.taskByHand(task.id), onSettled: () => refreshWork(qc, task.project_id) });
}

/** Gives the task back, and goes on with it, so that its work is checked. */
export function useGiveBack(task: Task) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async () => {
      await commands.taskGiveBack(task.id);
      return commands.projectGoOn(task.project_id, task.id);
    },
    onSettled: () => refreshWork(qc, task.project_id),
  });
}

/** The sessions that the user started with `lodestone claude`. Each says every few seconds how it goes. */
export function useOwnSessions() {
  return useQuery({ queryKey: qk.ownSessions, queryFn: () => commands.ownSessions(), refetchInterval: 3000 });
}
