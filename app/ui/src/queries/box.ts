import { useEffect, useState } from "react";
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type TalkPlace } from "@/bindings";
import { askSoon } from "@/stores/talks";
import { qk } from "./keys";

/** Words that stood still for this long are looked at. */
const STILL = 250;

/** What belongs to a message, found by rules while the user writes. Nothing for an empty one. `isRead` when it is about just these words. */
export function useRelated(workspaceId: string, projectId: string | null, text: string) {
  const [still, setStill] = useState(text);
  useEffect(() => {
    const later = setTimeout(() => setStill(text), STILL);
    return () => clearTimeout(later);
  }, [text]);
  const isAsked = text.trim() !== "" && still.trim() !== "";
  const found = useQuery({
    queryKey: qk.related(workspaceId, projectId, still),
    queryFn: () => commands.requestDetect(workspaceId, projectId, still),
    enabled: isAsked && workspaceId !== "",
    placeholderData: keepPreviousData,
    // The words are the key, so it is kept only for a moment.
    gcTime: 10_000,
    retry: false,
  });
  return { related: isAsked ? found.data : undefined, isRead: !isAsked || (still === text && !found.isPlaceholderData && !found.isPending) };
}

/** Begins a talk. Its page gets the answer. */
export function useStartTalk(projectId: string, place: TalkPlace = {}) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (words: string) => commands.walkTalk(projectId, words, place),
    onSuccess: (view) => {
      // Before any page can show it: the page asks when it sees the talk for the first time.
      askSoon(view.walk.id);
      qc.setQueryData(qk.walk(view.walk.id), view);
      void qc.invalidateQueries({ queryKey: ["walk-thread"] });
      return qc.invalidateQueries({ queryKey: ["walks"] });
    },
  });
}

/** Every request and talk of a workspace, the last touched first. */
export function useRecentWalks(workspaceId: string) {
  return useQuery({ queryKey: qk.recentWalks(workspaceId), queryFn: () => commands.walkRecent(workspaceId), enabled: workspaceId !== "" });
}
