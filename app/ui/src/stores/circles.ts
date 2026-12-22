import { create } from "zustand";

interface Dismissed {
  /** The runs whose band the user closed. */
  runs: ReadonlySet<string>;
  dismiss: (runId: string) => void;
}

/** Which bands about circles were closed. Only until the app closes: the task still needs somebody. */
export const useDismissed = create<Dismissed>()((set) => ({
  runs: new Set(),
  dismiss: (runId) => set((s) => ({ runs: new Set([...s.runs, runId]) })),
}));
