import { create } from "zustand";
import { events, type ProposalDraft } from "@/bindings";
import type { RunProgress } from "./planning";

/** What somebody wants to drop, before it is read. */
export interface NewDrop {
  text: string;
  /** Files and folders. */
  paths: string[];
}

const nothing: NewDrop = { text: "", paths: [] };

interface InboxStore {
  /** What is put together for each workspace. */
  drafts: Record<string, NewDrop | undefined>;
  write: (workspaceId: string, change: Partial<NewDrop>) => void;
  /** What somebody wants to change in the library of each workspace, before it is sent. */
  wishes: Record<string, string | undefined>;
  setWish: (workspaceId: string, text: string) => void;
  /** Proposals that are being edited, by id. */
  edits: Record<string, ProposalDraft | undefined>;
  /** What each edit began with. */
  begun: Record<string, ProposalDraft | undefined>;
  /** Keeps an edit, or forgets it. */
  setEdit: (proposalId: string, draft: ProposalDraft | undefined) => void;
  /** How the reading of each drop goes, or went. */
  runs: Record<string, RunProgress | undefined>;
  startRun: (dropId: string) => void;
  setProgress: (dropId: string, progress: Omit<RunProgress, "startedAt">) => void;
  /** The drop that is on the screen. */
  open: string | null;
  setOpen: (dropId: string | null) => void;
}

/**
 * What the user writes in the Inbox. It outlives the screen but is never kept on disk: a text that somebody pastes can
 * hold a secret, and only the backend takes those out.
 */
export const useInboxStore = create<InboxStore>()((set) => ({
  drafts: {},
  write: (workspaceId, change) =>
    set((s) => ({ drafts: { ...s.drafts, [workspaceId]: { ...(s.drafts[workspaceId] ?? nothing), ...change } } })),
  wishes: {},
  setWish: (workspaceId, text) => set((s) => ({ wishes: { ...s.wishes, [workspaceId]: text } })),
  edits: {},
  begun: {},
  setEdit: (proposalId, draft) =>
    set((s) => ({ edits: { ...s.edits, [proposalId]: draft }, begun: { ...s.begun, [proposalId]: draft && (s.begun[proposalId] ?? draft) } })),
  runs: {},
  startRun: (dropId) =>
    set((s) => ({ runs: { ...s.runs, [dropId]: { startedAt: Date.now(), attempt: 1, activity: { kind: "thinking" } } } })),
  setProgress: (dropId, progress) =>
    set((s) => ({ runs: { ...s.runs, [dropId]: { startedAt: s.runs[dropId]?.startedAt ?? Date.now(), ...progress } } })),
  open: null,
  setOpen: (open) => set({ open }),
}));

/** What is put together for a workspace. */
export const useNewDrop = (workspaceId: string): NewDrop => useInboxStore((s) => s.drafts[workspaceId]) ?? nothing;

let listening: Promise<unknown> | null = null;

/** Follows every reading from the first one on: the user can be on another screen while Claude Code reads. */
export function listenForReading(): Promise<unknown> {
  listening ??= events.inboxProgress
    .listen(({ payload: { drop_id, ...progress } }) => useInboxStore.getState().setProgress(drop_id, progress))
    .catch((error: unknown) => {
      listening = null; // so the next one tries again
      throw error;
    });
  return listening;
}
