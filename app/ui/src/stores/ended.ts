import { create } from "zustand";
import { readStored, writeStored } from "@/lib/storage";

const KEY = "lodestone.endedTasks";

/** Most ends that are remembered of each kind. The backend names twelve of a workspace. */
const MOST = 300;

interface Remembered {
  /** The ends whose panes were on the screen. */
  seen: string[];
  /** The ends whose panes the user closed. */
  closed: string[];
}

interface EndedStore extends Remembered {
  see: (end: string) => void;
  close: (ends: string[]) => void;
}

const words = (list: unknown) => (Array.isArray(list) ? list.filter((one) => typeof one === "string") : []);

function read(): Remembered {
  try {
    const kept = JSON.parse(readStored(KEY) ?? "{}") as Partial<Record<keyof Remembered, unknown>> | null;
    return { seen: words(kept?.seen), closed: words(kept?.closed) };
  } catch {
    return { seen: [], closed: [] };
  }
}

const add = (list: string[], more: string[]) => [...list.filter((one) => !more.includes(one)), ...more].slice(-MOST);

/** Which tasks that ended the user saw or closed on Live. The app remembers it, see `endOf` for what an end is. */
export const useEndedStore = create<EndedStore>()((set, get) => {
  const keep = (next: Remembered) => {
    writeStored(KEY, JSON.stringify({ seen: next.seen, closed: next.closed }));
    set(next);
  };
  return {
    ...read(),
    see: (end) => {
      const { seen, closed } = get();
      if (!seen.includes(end)) keep({ seen: add(seen, [end]), closed });
    },
    close: (ends) => keep({ seen: get().seen, closed: add(get().closed, ends) }),
  };
});
