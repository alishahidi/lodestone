import { create } from "zustand";
import { persist } from "zustand/middleware";
import { onDisk } from "@/lib/storage";

/** What was written while the talk still worked. It is sent when that is over. */
export interface Queued {
  id: string;
  words: string;
  /** Where another way begins with them. Without it they go on at the end of the talk. */
  from?: From;
}

/** The message before another way; "" is the very beginning. */
export interface From {
  after: string;
  label: string;
}

interface Talks {
  /** Words that wait for the end of the work before them, by the first message of the talk. */
  queued: Record<string, Queued[] | undefined>;
  queue: (talkId: string, words: string, from?: From) => void;
  unqueue: (talkId: string, id: string) => void;
  /** Things that wait for the user and that they put aside on the first page, with the time. */
  later: Record<string, number>;
  putAside: (id: string) => void;
  /** Shows everything again that was put aside. */
  bringBack: () => void;
  /** How much of the window the part beside the talk takes, in percent. */
  stageWidth: number;
  setStageWidth: (percent: number) => void;
  /** Where the next message begins another way, by the first message of the talk. */
  another: Record<string, From | undefined>;
  setAnother: (talkId: string, from: From | undefined) => void;
}

/** The narrowest and the widest that the part beside a talk can be, in percent. */
export const STAGE = { least: 28, most: 66, usual: 46 };

/** So long something stays aside. Then it is shown again, because it still waits. */
export const ASIDE = 12 * 60 * 60 * 1000;

let next = 0;

/** What belongs to a talk and is only on this computer. It is kept when the window is closed. */
export const useTalks = create<Talks>()(
  persist(
    (set) => ({
      queued: {},
      queue: (talkId, words, from) => set((s) => ({ queued: { ...s.queued, [talkId]: [...(s.queued[talkId] ?? []), { id: `${Date.now()}-${next++}`, words, ...(from && { from }) }] } })),
      unqueue: (talkId, id) =>
        set((s) => {
          const left = s.queued[talkId]?.filter((q) => q.id !== id);
          return { queued: { ...s.queued, [talkId]: left?.length ? left : undefined } };
        }),
      later: {},
      putAside: (id) => set((s) => ({ later: { ...Object.fromEntries(Object.entries(s.later).filter(([, at]) => Date.now() - at < ASIDE)), [id]: Date.now() } })),
      bringBack: () => set({ later: {} }),
      stageWidth: STAGE.usual,
      setStageWidth: (percent) => set({ stageWidth: Math.round(Math.min(STAGE.most, Math.max(STAGE.least, percent))) }),
      another: {},
      setAnother: (talkId, from) => set((s) => ({ another: { ...s.another, [talkId]: from } })),
    }),
    { name: "lodestone.talks", storage: onDisk() },
  ),
);

/** Talks whose first question was not asked yet. It costs tokens, so a page that is opened again never asks by itself. */
const toAsk = new Set<string>();
export const askSoon = (walkId: string) => void toAsk.add(walkId);
/** Whether it should be asked now. Says so once. */
export const takeAsk = (walkId: string) => toAsk.delete(walkId);
