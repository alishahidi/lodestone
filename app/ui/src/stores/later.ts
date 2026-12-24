import { create } from "zustand";
import { readStoredList, writeStored } from "@/lib/storage";

const KEY = "lodestone.laterPlans";

/** More than anybody leaves unmerged. */
const MOST = 200;

interface LaterStore {
  /** The finished plans for which the user said "Not now", see `finishedId`. */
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
