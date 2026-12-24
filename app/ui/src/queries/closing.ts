import { useMutation, useQuery } from "@tanstack/react-query";
import { commands, type AtWork, type CloseAnswer } from "@/bindings";
import { qk } from "./keys";

/** What runs while the window asks whether it may close. `asked` counts the questions, and `first` came with this one. */
export function useCloseWork(asked: number, first: AtWork) {
  return useQuery({
    queryKey: qk.closeWork(asked),
    queryFn: () => commands.closeWork(),
    initialData: first,
    refetchInterval: 1000,
    gcTime: 0,
  });
}

/** Answers whether the window may close. After "stop" it takes until everything has ended. */
export function useCloseAnswer() {
  return useMutation({ mutationFn: (answer: CloseAnswer) => commands.closeAnswer(answer) });
}
