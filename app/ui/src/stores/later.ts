import { create } from "zustand";
import { readStoredList, writeStored } from "@/lib/storage";

const KEY = "lodestone.laterPlans";

/** More than anybody leaves unmerged. */
const MOST = 200;

interface LaterStore {
  /** What the user said "Not now" to: finished plans, see `finishedId`, and looks at projects, see `lookId`. */
  plans: string[];
  sayLater: (plan: string) => void;
}

/** Which finished plans do not count among what needs the user. The app remembers it. */
export const useLater = create<LaterStore>()((set, get) => ({
  plans: readStoredList(KEY),
  sayLater: (plan) => {
    const plans = [...get().plans.filter((one) => one !== plan), plan].slice(-MOST);
    writeStored(KEY, JSON.stringify(plans));
    set({ plans });
  },
}));
