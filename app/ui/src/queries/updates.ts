import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type Updates } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { qk } from "./keys";

const HOUR = 60 * 60 * 1000;

/**
 * What is known about a newer Lodestone. An open window looks again each hour. The backend answers from what it kept, and asks
 * GitHub only when it is time and the user allowed it.
 */
export function useUpdates() {
  return useQuery({
    queryKey: qk.updates,
    queryFn: () => commands.updatesLook(false),
    staleTime: HOUR,
    refetchInterval: HOUR,
    refetchIntervalInBackground: true,
  });
}

/** Asks GitHub now, because the user wants it. */
export function useCheckUpdates() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.updatesLook(true),
    onSuccess: async (found) => {
      await qc.cancelQueries({ queryKey: qk.updates });
      qc.setQueryData<Updates>(qk.updates, found);
    },
  });
}

/** Lets Lodestone ask by itself once a day, or not. */
export function useSetUpdates() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (on: boolean) => commands.updatesSetOn(on),
    onSuccess: (_, on) => {
      qc.setQueryData<Updates>(qk.updates, (now) => now && { ...now, on });
      // It can be time to ask. The switch does not wait for that.
      void qc.invalidateQueries({ queryKey: qk.updates });
    },
  });
}

/** Does not name this version in the sidebar any more. */
export function useSkipVersion() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (version: string) => commands.updatesSkip(version),
    onSuccess: () => qc.setQueryData<Updates>(qk.updates, (now) => now && { ...now, skipped: true }),
    onError: (e) => void toast.error(errorMessage(e)),
  });
}
