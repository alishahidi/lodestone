import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { commands, type InstructionSource, type LibraryItem, type ProjectLibraryState } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { draftKey, useLibraryDrafts, type ItemDraft } from "@/stores/library";
import { qk } from "./keys";

const refresh = (qc: QueryClient) => qc.invalidateQueries({ queryKey: qk.library });

/** Every item of a workspace, also those that only one project has. */
export function useLibraryItems(workspaceId: string) {
  return useQuery({ queryKey: qk.libraryItems(workspaceId), queryFn: () => commands.libraryItems(workspaceId) });
}

/** What saving works on: an item, or a new one when there is none. */
export interface SaveItem {
  item: LibraryItem | null;
  draft: ItemDraft;
  /** Where the draft is kept. */
  key: string;
}

/**
 * Saves an item. In a project (`projectId`) a new item is only for it, and one of the workspace is not changed: the
 * project gets its own version of it.
 */
export function useSaveItem(workspaceId: string, projectId: string | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ item, draft: { name, usedBy, body, version } }: SaveItem) => {
      if (!item) return commands.libraryCreate(workspaceId, projectId, name, projectId ? null : usedBy, body);
      if (projectId && !item.project_id) return commands.libraryOverride(item.id, projectId, body, item.enabled);
      return commands.libraryUpdate(item.id, version, name, usedBy, body);
    },
    onSettled: async (saved, _error, { draft, key }) => {
      // First the list: without the draft the editor shows what stands there, also when the list cannot be read again.
      if (saved) {
        qc.setQueryData<LibraryItem[]>(qk.libraryItems(workspaceId), (all) => {
          const isThere = all?.some((i) => i.id === saved.id);
          return isThere ? all?.map((i) => (i.id === saved.id ? saved : i)) : all && [...all, saved];
        });
      }
      await refresh(qc);
      if (!saved) return;
      toast.success(`${saved.name} saved. The next session gets it.`);
      // Here and not in the editor, which may show another item by now. What was typed while it was saved stays a
      // draft, now of the new version.
      const { drafts, write } = useLibraryDrafts.getState();
      const latest = drafts[key];
      write(key, undefined);
      if (latest && latest !== draft) write(draftKey(projectId ?? workspaceId, saved), { ...latest, itemId: saved.id, version: saved.version });
    },
  });
}

/** Switches an item on or off, in a project only there. Gives the item that says so now. */
export function useSwitchItem(projectId: string | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ item, on }: { item: LibraryItem; on: boolean }): Promise<string> => {
      if (projectId && !item.project_id) return (await commands.libraryOverride(item.id, projectId, item.body, on)).id;
      await commands.librarySetEnabled(item.id, on);
      return item.id;
    },
    onError: (e) => void toast.error(errorMessage(e)),
    onSettled: () => refresh(qc),
  });
}

/** A tick for one item in one project. */
export interface UseItem {
  itemId: string;
  projectId: string;
  on: boolean;
  /** Every project of the workspace. */
  all: string[];
}

/** The items after a tick, and the one that is different then. A project's own version is switched, and stays. */
export function afterTick(items: LibraryItem[], { itemId, projectId, on, all }: UseItem): { items: LibraryItem[]; changed?: LibraryItem } {
  const own = items.find((i) => i.project_id === projectId && i.overrides_id === itemId);
  const item = own ?? items.find((i) => i.id === itemId);
  if (!item) return { items };
  const others = (item.used_by ?? all).filter((id) => id !== projectId);
  const used = on ? [...others, projectId] : others;
  // Every one is not a list: a project that is added later gets it too.
  const changed = own ? { ...own, enabled: on } : { ...item, used_by: all.every((id) => used.includes(id)) ? null : used };
  return { items: items.map((i) => (i === item ? changed : i)), changed };
}

/** Gives an item to a project, or takes it away there. */
export function useUseItem(workspaceId: string) {
  const qc = useQueryClient();
  const key = qk.libraryItems(workspaceId);
  const scope = `library-use-${workspaceId}`;
  const { mutate } = useMutation({
    mutationKey: [scope],
    // One after the other: each tick says the whole list of projects.
    scope: { id: scope },
    mutationFn: async (i: LibraryItem) => {
      if (i.project_id) await commands.librarySetEnabled(i.id, i.enabled);
      else await commands.libraryUpdate(i.id, i.version, i.name, i.used_by ?? null, i.body);
    },
    onError: (e) => void toast.error(errorMessage(e)),
    // An answer in the middle of several ticks would take the last one back for a moment.
    onSettled: () => (qc.isMutating({ mutationKey: [scope] }) === 1 ? refresh(qc) : undefined),
  });
  return (tick: UseItem) => {
    const { items, changed } = afterTick(qc.getQueryData<LibraryItem[]>(key) ?? [], tick);
    if (!changed) return;
    void qc.cancelQueries({ queryKey: key });
    qc.setQueryData(key, items);
    // What is typed for the item and not saved must not bring the old projects back.
    const { drafts, write } = useLibraryDrafts.getState();
    const place = draftKey(workspaceId, changed);
    const draft = drafts[place];
    if (draft && !changed.project_id) write(place, { ...draft, usedBy: changed.used_by ?? null });
    mutate(changed);
  };
}

/** Deletes an item, or a project's own version of one. */
export function useDeleteItem() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => commands.libraryDelete(id),
    // Not awaited: the editor must say what to show next before its item is gone from the list.
    onSettled: () => void refresh(qc),
  });
}

/** Which source of instructions wins, the strongest first. */
export function useLibraryOrder(workspaceId: string) {
  return useQuery({ queryKey: qk.libraryOrder(workspaceId), queryFn: () => commands.libraryOrder(workspaceId) });
}

/** Moves a source up or down, and gives its new place. Nothing when it cannot go there. */
export function useMoveSource(workspaceId: string) {
  const qc = useQueryClient();
  const key = qk.libraryOrder(workspaceId);
  const scope = `library-order-${workspaceId}`;
  const { mutate } = useMutation({
    mutationKey: [scope],
    // One after the other, so that the last one is what is kept.
    scope: { id: scope },
    mutationFn: (order: InstructionSource[]) => commands.librarySetOrder(workspaceId, order),
    onError: (e) => void toast.error(errorMessage(e)),
    // An answer in the middle of several moves would put the row back for a moment.
    onSettled: () => (qc.isMutating({ mutationKey: [scope] }) === 1 ? refresh(qc) : undefined),
  });
  return (source: InstructionSource, by: number): number | undefined => {
    // From the newest order: the screen can be behind while a key is held.
    const order = [...(qc.getQueryData<InstructionSource[]>(key) ?? [])];
    const from = order.indexOf(source);
    const to = from + by;
    if (from < 0 || to < 0 || to >= order.length) return undefined;
    order.splice(to, 0, ...order.splice(from, 1));
    void qc.cancelQueries({ queryKey: key });
    qc.setQueryData(key, order);
    mutate(order);
    return to;
  };
}

/** Every project of a workspace beside the library. It reads their folders each time it is opened. */
export function useLibraryProjects(workspaceId: string) {
  return useQuery({ queryKey: qk.libraryProjects(workspaceId), queryFn: () => commands.libraryProjects(workspaceId) });
}

/** One file of a project now, and with the library. */
export function useLibraryFile({ project_id, stamp }: ProjectLibraryState, path: string) {
  return useQuery({
    queryKey: qk.libraryFile(project_id, path, stamp),
    queryFn: () => commands.libraryFile(project_id, path),
  });
}

/** One project that gets the library, as the user has seen it. */
export interface ApplyTo {
  project: ProjectLibraryState;
  /** Only these files. Every one when it is left out. */
  only?: string[];
  /** Files where the library wins over what somebody wrote by hand. */
  replace: string[];
}

/** What came of applying the library to one project. */
export interface ApplyResult {
  projectId: string;
  name: string;
  files: string[];
  backup: boolean;
  /** Why it did not work. */
  error: string | null;
}

/** Writes the library into projects, one after the other. One that fails does not stop the others. */
export async function applyLibrary(projects: ApplyTo[]): Promise<ApplyResult[]> {
  const results: ApplyResult[] = [];
  for (const { project, only, replace } of projects) {
    const result = { projectId: project.project_id, name: project.name, files: [], backup: false, error: null };
    try {
      const done = await commands.libraryApply(project.project_id, project.stamp, only ?? null, replace);
      results.push({ ...result, files: done.files, backup: Boolean(done.backup) });
    } catch (e) {
      results.push({ ...result, error: errorMessage(e) });
    }
  }
  return results;
}

/** {@link applyLibrary} for a screen. */
export function useApplyLibrary() {
  const qc = useQueryClient();
  return useMutation({ mutationFn: applyLibrary, onSettled: () => refresh(qc) });
}

/** What came of taking the last time back in one project. */
export interface UndoResult {
  name: string;
  back: string[];
  /** Files that somebody changed since, so they stayed. */
  left: string[];
  error: string | null;
}

/** Puts the files of projects back as they were before the library was applied the last time. */
export function useUndoLibrary() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (projects: ProjectLibraryState[]): Promise<UndoResult[]> => {
      const results: UndoResult[] = [];
      for (const { project_id, name, undo } of projects) {
        if (!undo) continue;
        try {
          results.push({ name, ...(await commands.libraryUndo(project_id, undo.id)), error: null });
        } catch (e) {
          results.push({ name, back: [], left: [], error: errorMessage(e) });
        }
      }
      return results;
    },
    onSettled: () => refresh(qc),
  });
}

/** Takes a change by hand into the library, or into a version for its project only. */
export function usePullFile({ project_id, stamp }: ProjectLibraryState) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ path, onlyHere }: { path: string; onlyHere: boolean }) =>
      commands.libraryPull(project_id, path, onlyHere, stamp),
    onSettled: () => refresh(qc),
  });
}

/** What a session that works on a file is told, the strongest first. */
export function useEffective(projectId: string, path: string) {
  return useQuery({
    queryKey: qk.libraryEffective(projectId, path),
    queryFn: () => commands.libraryEffective(projectId, path),
    enabled: projectId !== "" && path !== "",
    // While a path is typed, the last answer stays, but not that of another project.
    placeholderData: (last, query) => (query?.queryKey[2] === projectId ? last : undefined),
  });
}

