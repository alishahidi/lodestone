import { useEffect } from "react";
import { useNavigate } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, events, type NotificationSettings } from "@/bindings";
import { isPlace } from "@/lib/places";
import { qk } from "./keys";

/** Whether the user wants notifications on their desktop, and whether it shows any. */
export function useNotificationSettings() {
  return useQuery({ queryKey: qk.notifications, queryFn: () => commands.notificationSettings() });
}

/** Switches the notifications on or off. */
export function useSetNotifications() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (on: boolean) => commands.notificationSet(on),
    onSuccess: (_, on) =>
      qc.setQueryData<NotificationSettings>(qk.notifications, (now) => now && { ...now, on }),
  });
}

/** Sends one now, so that the user sees how they look. */
export function useTryNotification() {
  return useMutation({ mutationFn: () => commands.notificationTry() });
}

/** Opens what a notification is about when the user clicks on it. Used once, by the whole app. */
export function useOpenPlaces() {
  const navigate = useNavigate();
  useEffect(() => {
    const listening = events.openPlace.listen(({ payload: { path } }) => {
      if (isPlace(path)) void navigate(path);
    });
    return () => void listening.then((end) => end());
  }, [navigate]);
}
