import { create } from "zustand";
import { readStoredList, writeStored } from "@/lib/storage";

const KEY = "lodestone.laterPlans";

/** More than anybody has projects. */
const MOST = 200;

interface LaterStore {
  /** What the user said "Not now" to: looks at projects, see `lookId`. */
  plans: string[];
  sayLater: (plan: string) => void;
}

/** What the user does not want to be asked now. The app remembers it. */
export const useLater = create<LaterStore>()((set, get) => ({
  plans: readStoredList(KEY),
  sayLater: (plan) => {
    const plans = [...get().plans.filter((one) => one !== plan), plan].slice(-MOST);
    writeStored(KEY, JSON.stringify(plans));
    set({ plans });
  },
}));
