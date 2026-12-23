import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type ProjectMessage } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { useWorkNow } from "./hooks";
import { qk } from "./keys";

/** How often to look again while tasks run: a session can write a message at any moment. */
const AGAIN_MS = 5000;

/** What the projects of a workspace told each other, newest first. */
export function useMessages(workspaceId: string) {
  const isWorking = Boolean(useWorkNow(workspaceId).data?.running.length);
  return useQuery({
    queryKey: qk.messageList(workspaceId),
    queryFn: () => commands.messageList(workspaceId),
    refetchInterval: isWorking ? AGAIN_MS : false,
  });
}

/** True while a message can still be told to somebody without the user. */
export const isOpen = ({ state }: ProjectMessage): boolean => state === "held" || state === "waiting";

/** Dismisses a message, or lets the next task be told it again. */
export function useDecideMessage() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, tell }: { id: string; tell: boolean }) => (tell ? commands.messageTellAgain(id) : commands.messageDismiss(id)),
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.messages }),
  });
}

/** Tells a message to a session that works now. */
export function useSendMessageNow() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, taskId }: { id: string; taskId: string; key: string }) => commands.messageSendNow(id, taskId),
    onSuccess: (_, { key }) => void toast.success(`${key} reads it after the step that runs now.`),
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: qk.allWorkNow });
      void qc.invalidateQueries({ queryKey: qk.tasks });
      return qc.invalidateQueries({ queryKey: qk.messages });
    },
  });
}
