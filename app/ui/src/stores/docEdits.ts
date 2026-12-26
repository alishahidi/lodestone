import { create } from "zustand";

/** What the user typed into a document and did not save. `stamp` is of the text that they began with. */
export interface DocEdit {
  text: string;
  stamp: string;
}

interface DocEdits {
  edits: Record<string, DocEdit | undefined>;
  setEdit: (projectId: string, path: string, edit: DocEdit | null) => void;
}

const keyOf = (projectId: string, path: string) => `${projectId} ${path}`;

/** Keeps the words while another document or screen is open. They are gone when the app closes. */
export const useDocEdits = create<DocEdits>()((set) => ({
  edits: {},
  setEdit: (projectId, path, edit) => set((s) => ({ edits: { ...s.edits, [keyOf(projectId, path)]: edit ?? undefined } })),
}));

/** The words of one document that are not saved. */
export function useDocEdit(projectId: string, path: string) {
  const edit = useDocEdits((s) => s.edits[keyOf(projectId, path)]) ?? null;
  const setEdit = useDocEdits((s) => s.setEdit);
  return [edit, (next: DocEdit | null) => setEdit(projectId, path, next)] as const;
}
