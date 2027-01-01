import { queryOptions, useIsMutating, useMutation, useMutationState, useQueries, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { homeDir } from "@tauri-apps/api/path";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { commands, type Board, type BudgetRules, type BudgetScope, type CreateProjectInput, type LogPage, type DocumentKind, type GoBack, type JobSize, type PlanDraft, type PlannedTask, type Project, type ProjectSettings, type ProjectSummary, type Roadmap, type Task, type TaskWay, type Theme, type WorkItem, type WorkNow } from "@/bindings";
import { errorMessage, isAppError } from "@/lib/errors";
import { readable } from "@/lib/runLog";
import { isActive, isTakenOut } from "@/lib/tasks";
import { useIsHere } from "@/lib/useIsHere";
import { editKey, listenForProgress, usePlanning } from "@/stores/planning";
import { useBranches } from "@/stores/branches";
import { useDrafts } from "@/stores/drafts";
import { followWork } from "@/stores/tasks";
import { qk } from "./keys";

/** Requirements check (claude, sign-in, git). */
export function useHealth() {
  return useQuery({ queryKey: qk.health, queryFn: () => commands.healthCheck(), staleTime: 60_000 });
}

/** Why no session can start with this Claude Code, if so. It is tried out, which takes a second. */
export function useGuardCheck() {
  return useQuery({ queryKey: qk.guard, queryFn: () => commands.guardCheck(), staleTime: 60_000 });
}

/** The user's home folder, to shorten paths. Paths stay whole if it cannot be read. */
export function useHomeDir(): string | null {
  return useQuery({ queryKey: qk.homeDir, queryFn: () => homeDir(), staleTime: Infinity }).data ?? null;
}

/** What this Lodestone is, and what it runs on. */
export function useAbout() {
  return useQuery({ queryKey: qk.about, queryFn: () => commands.aboutApp(), staleTime: Infinity });
}

/** App-level settings. */
export function useAppSettings() {
  return useQuery({ queryKey: qk.appSettings, queryFn: () => commands.settingsGetApp() });
}

/** Lets work go on by itself after a limit of the Claude plan, or not. */
export function useSetGoOnAfterLimit() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (on: boolean) => commands.settingsSetGoOnAfterLimit(on),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.appSettings }),
  });
}

/** Saves the theme. */
export function useSetTheme() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (theme: Theme) => commands.settingsSetTheme(theme),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.appSettings }),
  });
}

/** Sets or clears the claude path override. */
export function useSetClaudePath() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (path: string | null) => commands.settingsSetClaudePath(path),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: qk.health });
      qc.invalidateQueries({ queryKey: qk.appSettings });
    },
  });
}

/** All workspaces. */
export function useWorkspaces() {
  return useQuery({ queryKey: qk.workspaces, queryFn: () => commands.workspaceList() });
}

/** One workspace. */
export function useWorkspace(id: string, opts: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: qk.workspace(id), queryFn: () => commands.workspaceGet(id), enabled: opts.enabled });
}

/** Creates a workspace. */
export function useCreateWorkspace() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { name: string; description: string }) => commands.workspaceCreate(v.name, v.description),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.workspaces }),
  });
}

/** Renames a workspace. */
export function useUpdateWorkspace() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; name: string; description: string }) =>
      commands.workspaceUpdate(v.id, v.name, v.description),
    onSuccess: (ws) => {
      qc.invalidateQueries({ queryKey: qk.workspaces });
      qc.setQueryData(qk.workspace(ws.id), ws);
    },
  });
}

/** Deletes a workspace. */
export function useDeleteWorkspace() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => commands.workspaceDelete(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.workspaces }),
  });
}

/** Projects of a workspace with their stats. */
export function useProjects(workspaceId: string) {
  return useQuery({ queryKey: qk.projects(workspaceId), queryFn: () => commands.projectList(workspaceId) });
}

/** The projects of one workspace among several. */
export interface WorkspaceProjects {
  /** Missing while they load, or when they could not be read. */
  projects: ProjectSummary[] | undefined;
  error: unknown;
}

/** Projects of several workspaces, in the order of `workspaceIds`. */
export function useProjectsByWorkspace(workspaceIds: string[]): WorkspaceProjects[] {
  return useQueries({
    queries: workspaceIds.map((id) => ({ queryKey: qk.projects(id), queryFn: () => commands.projectList(id) })),
    combine: (results) => results.map((r) => ({ projects: r.data, error: r.error })),
  });
}

/** One project. */
export function useProject(id: string, opts: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: qk.project(id), queryFn: () => commands.projectGet(id), enabled: opts.enabled });
}

/** Creates a project. */
export function useCreateProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateProjectInput) => commands.projectCreate(input),
    onSuccess: (p) => qc.invalidateQueries({ queryKey: qk.projects(p.workspace_id) }),
  });
}

/** Adds the first project, together with a workspace for it. */
export function useCreateFirstProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (rootPath: string) => commands.projectCreateFirst(rootPath),
    onSuccess: (p) => {
      qc.setQueryData(qk.project(p.id), p);
      void qc.invalidateQueries({ queryKey: qk.projects(p.workspace_id) });
      return qc.invalidateQueries({ queryKey: qk.workspaces });
    },
  });
}

/** Changes a project's name, stack and task prefix. */
export function useUpdateProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; name: string; stackHint: string; keyPrefix: string }) =>
      commands.projectUpdate(v.id, v.name, v.stackHint, v.keyPrefix),
    onSuccess: (p) => {
      qc.setQueryData(qk.project(p.id), p);
      qc.invalidateQueries({ queryKey: qk.projects(p.workspace_id) });
      // These show task keys, which start with the prefix.
      qc.invalidateQueries({ queryKey: qk.activity(p.id) });
      qc.invalidateQueries({ queryKey: qk.planApproved(p.id) });
      qc.invalidateQueries({ queryKey: qk.board(p.id) });
      qc.invalidateQueries({ queryKey: qk.workNow(p.workspace_id) });
      qc.invalidateQueries({ queryKey: qk.budget });
    },
  });
}

/** Deletes a project's records. */
export function useDeleteProject() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; workspaceId: string }) => commands.projectDelete(v.id),
    onSuccess: (_r, v) => {
      usePlanning.getState().forget(v.id);
      qc.invalidateQueries({ queryKey: qk.workNow(v.workspaceId) });
      qc.invalidateQueries({ queryKey: qk.budget });
      qc.invalidateQueries({ queryKey: qk.links });
      qc.invalidateQueries({ queryKey: qk.messages });
      qc.invalidateQueries({ queryKey: qk.changes });
      return qc.invalidateQueries({ queryKey: qk.projects(v.workspaceId) });
    },
  });
}

/** Recent activity for a project, or everywhere. */
export function useActivity(projectId: string | null, limit = 50) {
  return useQuery({
    queryKey: qk.activity(projectId),
    queryFn: () => commands.activityList(projectId, limit),
  });
}

/** The request a project is planning, or null when none is sized yet. */
export function usePlanDraft(projectId: string) {
  return useQuery({ queryKey: qk.plan(projectId), queryFn: () => commands.planGet(projectId) });
}

/** What a planning run is for. */
export type PlanningStep = "size" | "questions" | "documents" | "roadmap";

/** What did not work, by step. */
export const planningFailures: Record<PlanningStep, string> = {
  size: "Could not size this request",
  questions: "Could not find the questions",
  documents: "Could not write the documents",
  roadmap: "Could not write the roadmap",
};

/** Changes of one plan wait for each other. */
const planScope = (projectId: string) => ({ id: `plan-${projectId}` });

/** A run of Claude Code for one step. It goes on when the user leaves the screen: see {@link usePlanningRun}. */
function usePlanningStep<V>(
  projectId: string,
  step: PlanningStep,
  run: (input: V) => Promise<PlanDraft>,
  onDone?: (draft: PlanDraft) => void,
) {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.planningStep(projectId, step),
    // A size that was just chosen is saved first: it decides what a run is for.
    scope: planScope(projectId),
    // Why a run failed must still be there when the user comes back much later.
    gcTime: Infinity,
    mutationFn: async (input: V) => {
      await listenForProgress();
      return run(input);
    },
    onMutate: () => {
      usePlanning.getState().startRun(projectId);
      // Another request is sized where it is written, not next to the plan of the last one.
      if (step === "size") usePlanning.getState().showView(projectId, "request");
    },
    onSuccess: (draft) => {
      qc.setQueryData(qk.plan(projectId), draft);
      onDone?.(draft);
    },
    onError: (error) => {
      const cancelled = isAppError(error) && error.code === "cancelled";
      if (cancelled || usePlanning.getState().open === projectId) return;
      const name = qc.getQueryData<Project>(qk.project(projectId))?.name ?? "A project";
      toast.error(`${name}: ${planningFailures[step]}. See its Plan tab.`);
    },
    // Every try is a run with its usage, also one that failed.
    onSettled: () => {
      qc.invalidateQueries({ queryKey: qk.activity(projectId) });
      qc.invalidateQueries({ queryKey: qk.allProjects });
      qc.invalidateQueries({ queryKey: qk.allWorkNow });
      qc.invalidateQueries({ queryKey: qk.budget });
    },
  });
}

/** Asks Claude Code how big a request is. */
export function useSizeRequest(projectId: string) {
  return usePlanningStep(
    projectId,
    "size",
    (request: string) => commands.planSizeRequest(projectId, request),
    () => usePlanning.getState().clearText(projectId),
  );
}

/** Asks Claude Code what must be known before planning, then shows the questions, if there are any. */
export function useAskQuestions(projectId: string) {
  return usePlanningStep(
    projectId,
    "questions",
    () => commands.planAskQuestions(projectId),
    () => usePlanning.getState().showView(projectId, "questions"),
  );
}

/** Says which files were not replaced, because the user changed them while the plan was written. */
function noteKept(kept: string[]) {
  if (kept.length === 0) return;
  const note = `You changed ${kept.join(" and ")} during the run, so yours stayed. The new text is in the history.`;
  toast.warning(note, { duration: 20_000 });
}

/** Lets Claude Code write the roadmap from the documents as they are now. */
export function useWriteRoadmap(projectId: string) {
  const qc = useQueryClient();
  return usePlanningStep(
    projectId,
    "roadmap",
    async () => {
      const draft = await commands.planWriteRoadmap(projectId);
      // Read before the run counts as done, so that no old roadmap shows as the new one.
      await qc.invalidateQueries({ queryKey: qk.planDocuments(projectId) });
      return draft;
    },
    // A large plan shows its documents already.
    ({ size }) => size !== "large" && usePlanning.getState().showView(projectId, "documents"),
  );
}

/** Does a small request at once: its one task is drafted, approved and started. */
export function useRunNow(projectId: string) {
  const qc = useQueryClient();
  return usePlanningStep(
    projectId,
    "roadmap",
    async () => {
      try {
        return await commands.planRunNow(projectId);
      } finally {
        // It may be approved although it could not start.
        qc.invalidateQueries({ queryKey: qk.plan(projectId) });
        // Those of the last plan must not show as the tasks of this one.
        qc.removeQueries({ queryKey: qk.planApproved(projectId) });
        qc.invalidateQueries({ queryKey: qk.taskDrafts(projectId) });
        qc.invalidateQueries({ queryKey: qk.planDocuments(projectId) });
        qc.invalidateQueries({ queryKey: qk.project(projectId) });
        qc.invalidateQueries({ queryKey: qk.board(projectId) });
      }
    },
    () => usePlanning.getState().showView(projectId, "approved"),
  );
}

/** Does a request at once as one task, beside every plan. */
export function useDoRequest(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    /** `typed` is what stands in the box. The request can say more: what the user answered. */
    mutationFn: ({ request, way }: { request: string; typed: string; way: TaskWay }) => commands.requestDo(projectId, request, way, useBranches.getState().chosen[projectId] ?? null),
    onSuccess: (_, { typed }) => {
      // The next work begins again where the folder is.
      useBranches.getState().choose(projectId, undefined);
      // Not what was typed since.
      if (usePlanning.getState().texts[projectId] === typed) usePlanning.getState().clearText(projectId);
      qc.invalidateQueries({ queryKey: qk.allAttached });
      qc.invalidateQueries({ queryKey: qk.project(projectId) });
      return qc.invalidateQueries({ queryKey: qk.board(projectId) });
    },
    onSettled: () => refreshWork(qc, projectId),
  });
}

/** Lets Claude Code write the documents. They show as soon as they are there, while the roadmap is written. */
export function useWritePlan(projectId: string) {
  const qc = useQueryClient();
  const roadmap = useWriteRoadmap(projectId);
  return usePlanningStep(
    projectId,
    "documents",
    async () => {
      const { draft, kept } = await commands.planWriteDocuments(projectId);
      noteKept(kept);
      return draft;
    },
    () => {
      qc.invalidateQueries({ queryKey: qk.planDocuments(projectId) });
      usePlanning.getState().showView(projectId, "documents");
      roadmap.mutate(undefined);
    },
  );
}

/** The plan's files. Read again when the window gets the focus: another program may have changed them. */
export function usePlanDocuments(projectId: string) {
  return useQuery({
    queryKey: qk.planDocuments(projectId),
    queryFn: () => commands.planDocuments(projectId),
    refetchOnWindowFocus: true,
  });
}

/**
 * Approves the plan with the roadmap the user saw, and starts it when asked to. When the file has another one, that is
 * loaded instead.
 */
export function useApprovePlan(projectId: string) {
  const qc = useQueryClient();
  const startWork = useStartProject(projectId);
  return useMutation({
    mutationFn: (v: { version: number; start: boolean }) => commands.planApprove(projectId, v.version, useBranches.getState().chosen[projectId] ?? null),
    onSuccess: (draft, { start }) => {
      useBranches.getState().choose(projectId, undefined);
      qc.setQueryData(qk.plan(projectId), draft);
      // Those of the last plan must not show as the tasks of this one.
      qc.removeQueries({ queryKey: qk.planApproved(projectId) });
      usePlanning.getState().showView(projectId, "approved");
      // Those that this plan is about are tasks now.
      qc.invalidateQueries({ queryKey: qk.taskDrafts(projectId) });
      qc.invalidateQueries({ queryKey: qk.board(projectId) });
      qc.invalidateQueries({ queryKey: qk.activity(projectId) });
      qc.invalidateQueries({ queryKey: qk.allProjects });
      qc.invalidateQueries({ queryKey: qk.allWorkNow });
      // The backend ends the message that waited for this plan, and sends no event for it.
      qc.invalidateQueries({ queryKey: ["walks"] });
      qc.invalidateQueries({ queryKey: ["walk-thread"] });
      // One that was completed has work again.
      qc.invalidateQueries({ queryKey: qk.project(projectId) });
      if (start) startWork.mutate(undefined);
    },
    onError: () => qc.invalidateQueries({ queryKey: qk.planDocuments(projectId) }),
  });
}

/** Saves the tasks of a plan that waits for approval. When somebody else changed them, those are loaded instead. */
export function useSaveRoadmap(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { roadmap: Roadmap; version: number }) => commands.planSaveRoadmap(projectId, v.roadmap, v.version),
    onSuccess: (draft) => qc.setQueryData(qk.plan(projectId), draft),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.planDocuments(projectId) }),
  });
}

/** What shows the tasks of a project, after one was changed by hand. */
function readTasksAgain(qc: QueryClient, projectId: string) {
  qc.invalidateQueries({ queryKey: qk.planApproved(projectId) });
  qc.invalidateQueries({ queryKey: qk.tasks });
  qc.invalidateQueries({ queryKey: qk.budget });
  qc.invalidateQueries({ queryKey: qk.project(projectId) });
  qc.invalidateQueries({ queryKey: qk.allProjects });
  qc.invalidateQueries({ queryKey: qk.allWorkNow });
  return qc.invalidateQueries({ queryKey: qk.board(projectId) });
}

/** Changes a task of an approved plan, or adds one. */
export function useSaveTask(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { taskId: string | null; milestoneId: string; task: PlannedTask }) => commands.taskSave(v.taskId, v.milestoneId, v.task),
    onSuccess: () => readTasksAgain(qc, projectId),
  });
}

/** Deletes a task on which nobody has worked. */
export function useDeleteTask(projectId: string) {
  const qc = useQueryClient();
  return useMutation({ mutationFn: (taskId: string) => commands.taskDelete(taskId), onSuccess: () => readTasksAgain(qc, projectId) });
}

/** The milestones and tasks of the approved plan. */
export function useApprovedPlan(projectId: string) {
  return useQuery({ queryKey: qk.planApproved(projectId), queryFn: () => commands.planApproved(projectId) });
}

/** Every task of the project, for its board. */
export function useBoard(projectId: string) {
  return useQuery({ queryKey: qk.board(projectId), queryFn: () => commands.taskBoard(projectId) });
}

/** When each task of a project was really worked on. */
export function useTaskTimes(projectId: string) {
  return useQuery({ queryKey: qk.taskTimes(projectId), queryFn: () => commands.taskTimes(projectId) });
}

/** What was done in a workspace, or in one of its projects, between two moments. */
export function useReport(workspaceId: string, projectId: string | null, { from, until }: { from: number; until: number }) {
  return useQuery({ queryKey: qk.report(workspaceId, projectId, from), queryFn: () => commands.reportGet(workspaceId, projectId, from, until) });
}

/** The chain of unfinished tasks that decides how much is left. */
export function useCriticalPath(projectId: string) {
  return useQuery({ queryKey: qk.criticalPath(projectId), queryFn: () => commands.taskCriticalPath(projectId) });
}

/** The boards of several projects, in the order of `projectIds`. Work on one project reads only its own again. */
export function useBoards(projectIds: string[]) {
  return useQueries({
    queries: projectIds.map((id) => ({ queryKey: qk.board(id), queryFn: () => commands.taskBoard(id) })),
  });
}

/** Puts the named tasks in this order, in the places they have together. */
function inOrder(board: Board, ids: string[]): Board {
  const moved = ids.flatMap((id) => board.tasks.filter((t) => t.id === id));
  return { ...board, tasks: board.tasks.map((t) => (ids.includes(t.id) ? (moved.shift() ?? t) : t)) };
}

/** Changes the order of tasks of one milestone. It shows at once, and goes back when it cannot be saved. */
function useReorderTasks(projectId: string) {
  const qc = useQueryClient();
  const mutationKey = qk.boardOrder(projectId);
  return useMutation({
    mutationKey,
    scope: { id: mutationKey.join("-") },
    mutationFn: (ids: string[]) => commands.taskReorder(projectId, ids),
    onMutate: async (ids) => {
      // What is read now still has the old order.
      await qc.cancelQueries({ queryKey: qk.board(projectId) });
      qc.setQueryData<Board>(qk.board(projectId), (board) => board && inOrder(board, ids));
    },
    onError: (error) => {
      // One that waits has the whole order, also this change.
      if (qc.isMutating({ mutationKey }) === 1) toast.error(`The order was not saved. ${errorMessage(error)}`);
    },
    onSettled: () => {
      // An order that is still waiting to be saved would be lost.
      if (qc.isMutating({ mutationKey }) > 1) return;
      qc.invalidateQueries({ queryKey: qk.board(projectId) });
      qc.invalidateQueries({ queryKey: qk.planApproved(projectId) });
    },
  });
}

/** Moves a waiting task by some places inside its milestone, and gives its new place. Nothing when it cannot go there. */
export function useMoveTask(projectId: string) {
  const qc = useQueryClient();
  const { mutate } = useReorderTasks(projectId);
  return (task: Task, by: number): number | undefined => {
    // From the newest order: the screen can be behind while a key is held.
    const tasks = qc.getQueryData<Board>(qk.board(projectId))?.tasks ?? [];
    const own = tasks.filter((t) => t.status === "todo" && t.milestone_id === task.milestone_id).map((t) => t.id);
    const from = own.indexOf(task.id);
    const to = from + by;
    if (from < 0 || to < 0 || to >= own.length) return undefined;
    own.splice(to, 0, ...own.splice(from, 1));
    mutate(own);
    return to;
  };
}

/** Every version of a document, newest first. One of research has an id. */
export function useDocumentVersions(projectId: string, kind: DocumentKind, researchId?: string) {
  return useQuery({
    queryKey: researchId ? qk.researchVersions(projectId, researchId) : qk.planVersions(projectId, kind),
    queryFn: () => (researchId ? commands.researchVersions(projectId, researchId) : commands.planDocumentVersions(projectId, kind)),
  });
}

/** What research found out in a project, the newest first. */
export function useResearch(projectId: string) {
  return useQuery({ queryKey: qk.research(projectId), queryFn: () => commands.researchDocuments(projectId) });
}

interface SaveDocument {
  kind: DocumentKind;
  content: string;
  /** The version it was read at. */
  version: number;
  /** The unsaved edit that this saves, as it was typed. */
  edit?: string;
}

/** Saves a document. When it has a newer version than the one that was read, that is loaded instead. */
export function useSaveDocument(projectId: string, researchId?: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: SaveDocument) =>
      researchId
        ? commands.researchSave(projectId, researchId, v.content, v.version)
        : commands.planSaveDocument(projectId, v.kind, v.content, v.version),
    onSettled: async (saved, _error, v) => {
      qc.invalidateQueries({ queryKey: qk.activity(projectId) });
      await qc.invalidateQueries({ queryKey: researchId ? qk.research(projectId) : qk.planDocuments(projectId) });
      if (!saved || v.edit === undefined) return;
      // Here and not in the editor, which may be closed by now. What was typed while it was saved is
      // still an edit, now of the new version.
      const { edits, setEdit } = usePlanning.getState();
      const key = editKey(projectId, v.kind, researchId);
      const latest = edits[key]?.text;
      const typedOn = latest !== undefined && latest !== v.edit;
      setEdit(key, typedOn ? { text: latest, version: saved.version } : undefined);
    },
  });
}

/** The project's latest planning run, whichever screen started it. */
export function usePlanningRun(projectId: string) {
  return useMutationState({
    filters: { mutationKey: qk.planning(projectId) },
    select: (m) => ({
      step: m.options.mutationKey?.[2] as PlanningStep,
      status: m.state.status,
      error: m.state.error as unknown,
    }),
  }).at(-1);
}

/** Keeps an answer. It shows at once, and goes back when it cannot be saved. */
export function useAnswerQuestion(projectId: string) {
  const qc = useQueryClient();
  const mutationKey = qk.planAnswers(projectId);
  return useMutation({
    mutationKey,
    scope: { id: mutationKey.join("-") },
    mutationFn: (v: { index: number; answer: string }) => commands.planAnswer(projectId, v.index, v.answer),
    onMutate: ({ index, answer }) =>
      qc.setQueryData<PlanDraft>(qk.plan(projectId), (draft) =>
        draft && { ...draft, questions: draft.questions?.map((q, i) => (i === index ? { ...q, answer } : q)) },
      ),
    onSuccess: (draft) => {
      // An older reply does not know the answers that are still waiting to be saved.
      if (qc.isMutating({ mutationKey }) === 1) qc.setQueryData(qk.plan(projectId), draft);
    },
    onError: () => qc.invalidateQueries({ queryKey: qk.plan(projectId) }),
  });
}

/** Keeps an answer in own words, or the notes about the plan. */
export function useOwnWords(projectId: string) {
  const qc = useQueryClient();
  const mutationKey = qk.planAnswers(projectId);
  return useMutation({
    mutationKey,
    scope: { id: mutationKey.join("-") },
    mutationFn: (v: { index: number; words: string } | { notes: string }) =>
      "notes" in v ? commands.planSetNotes(projectId, v.notes) : commands.planAnswerOwn(projectId, v.index, v.words),
    onSuccess: (draft) => {
      if (qc.isMutating({ mutationKey }) === 1) qc.setQueryData(qk.plan(projectId), draft);
    },
    onError: () => qc.invalidateQueries({ queryKey: qk.plan(projectId) }),
  });
}

/** Changes the size to plan for. It shows at once. Quick changes are saved one after the other. */
export function useSetPlanSize(projectId: string) {
  const qc = useQueryClient();
  const mutationKey = qk.planSize(projectId);
  return useMutation({
    mutationKey,
    scope: planScope(projectId),
    mutationFn: (size: JobSize) => commands.planSetSize(projectId, size),
    onMutate: (size) => qc.setQueryData<PlanDraft>(qk.plan(projectId), (draft) => draft && { ...draft, size }),
    onError: () => qc.invalidateQueries({ queryKey: qk.plan(projectId) }),
    onSuccess: (draft) => {
      // An older reply does not know the size that is still waiting to be saved.
      if (qc.isMutating({ mutationKey }) === 1) qc.setQueryData(qk.plan(projectId), draft);
      // A roadmap is right or wrong for a size.
      qc.invalidateQueries({ queryKey: qk.planDocuments(projectId) });
    },
  });
}

/** What the project would run on this computer. Looked up each time it is asked for. */
export function useTrustInfo(projectId: string) {
  return useQuery({ queryKey: qk.trust(projectId), queryFn: () => commands.projectTrustInfo(projectId), gcTime: 0 });
}

/** The commands that Lodestone finds by itself in a project's files. They change with the files, so they are read each time. */
export function useFoundCommands(projectId: string) {
  return useQuery({ queryKey: qk.foundCommands(projectId), queryFn: () => commands.projectFoundCommands(projectId), gcTime: 0 });
}

/** Keeps that the user trusts the project. */
export function useTrustProject(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.projectTrust(projectId),
    onSuccess: (project) => {
      qc.setQueryData(qk.project(projectId), project);
      // A workspace task asks for several projects, and reads them from the list.
      qc.invalidateQueries({ queryKey: qk.allProjects });
    },
  });
}

/** Reads again what the work on a project changes. It ends when Live and Home are up to date. */
export function refreshWork(qc: QueryClient, projectId: string): Promise<void> {
  qc.invalidateQueries({ queryKey: qk.project(projectId) });
  qc.invalidateQueries({ queryKey: qk.planApproved(projectId) });
  qc.invalidateQueries({ queryKey: qk.board(projectId) });
  qc.invalidateQueries({ queryKey: qk.branches(projectId) });
  qc.invalidateQueries({ queryKey: qk.tasks });
  qc.invalidateQueries({ queryKey: qk.research(projectId) });
  qc.invalidateQueries({ queryKey: qk.activity(projectId) });
  qc.invalidateQueries({ queryKey: qk.allProjects });
  qc.invalidateQueries({ queryKey: qk.links });
  qc.invalidateQueries({ queryKey: qk.messages });
  qc.invalidateQueries({ queryKey: qk.changes });
  qc.invalidateQueries({ queryKey: qk.budget });
  qc.invalidateQueries({ queryKey: qk.reports });
  return qc.invalidateQueries({ queryKey: qk.allWorkNow });
}

/** Keeps every screen up to date while projects are worked on. Used once, by the whole app. */
export function useFollowWork() {
  const qc = useQueryClient();
  useEffect(() => followWork((projectId) => void refreshWork(qc, projectId)), [qc]);
}

/** Changes whether a project is worked on. The last change is known on every screen: see {@link useWorkError}. */
function useWork<V>(projectId: string, change: (input: V) => Promise<Project>) {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.work(projectId),
    mutationFn: change,
    onSuccess: (project) => qc.setQueryData(qk.project(projectId), project),
    onSettled: () => refreshWork(qc, projectId),
  });
}

/** Works on the project's tasks until none is left, or goes on with it. */
export function useStartProject(projectId: string) {
  return useWork(projectId, () => commands.projectStart(projectId));
}

/** Starts no other task. Those that run finish. */
export function usePauseProject(projectId: string) {
  return useWork(projectId, () => commands.projectPause(projectId));
}

/** Stops the tasks that run. They can be done again later. */
export function useStopProject(projectId: string) {
  return useWork(projectId, () => commands.projectStop(projectId));
}

/** Tries a task again that needed a person, and goes on with its project. */
export function useRetryTask(projectId: string) {
  return useWork(projectId, async ({ taskId, feedback = "", keep = false }: { taskId: string; feedback?: string; keep?: boolean }) => {
    await commands.taskRetry(taskId, feedback, keep);
    return commands.projectGoOn(projectId, taskId);
  });
}

/** Allows what a session waits for, or says no. */
export function useAnswerPermission() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, allow, always }: { id: string; allow: boolean; always?: boolean }) =>
      always ? commands.permissionAlways(id) : commands.permissionAnswer(id, allow),
    // Not beside the question: one that ended meanwhile takes its place on the screen with it.
    onError: (error) => toast.error("The answer did not reach the session", { description: errorMessage(error) }),
    // Also after an error: it may not wait any more.
    onSettled: () => {
      qc.invalidateQueries({ queryKey: qk.allWorkNow });
      qc.invalidateQueries({ queryKey: qk.tasks });
      // "Always allow" is a setting of the project.
      qc.invalidateQueries({ queryKey: ["project"] });
    },
  });
}

/** The rule that "Always allow" would keep for a question. `null` when there is none. */
export function usePermissionRule(id: string) {
  return useQuery({ queryKey: qk.permissionRule(id), queryFn: () => commands.permissionRule(id), staleTime: Infinity, retry: false });
}

/** Lets the session of a task finish its step, then stops it. */
export function usePauseTask({ id, key }: Task) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => commands.taskPause(id),
    onError: (error) => toast.error(`${key} was not paused`, { description: errorMessage(error) }),
    // The button waits for it: before, it would offer to pause again.
    onSettled: () =>
      Promise.all([qc.invalidateQueries({ queryKey: qk.allWorkNow }), qc.invalidateQueries({ queryKey: qk.task(id), exact: true })]),
  });
}

/** Goes on with a paused task, and with its project. */
export function useResumeTask({ id, key, project_id }: Task) {
  return useWork(project_id, async () => {
    try {
      await commands.taskResume(id);
      return await commands.projectGoOn(project_id, id);
    } catch (error) {
      toast.error(`${key} does not go on`, { description: errorMessage(error) });
      throw error;
    }
  });
}

/** Ends the session of a task, which can take some seconds. The task needs a person then. */
export function useCancelTask(taskId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (reason: string) => commands.taskCancel(taskId, reason),
    // The dialog waits for it: before, the task would look as if nobody had cancelled it.
    onSettled: () =>
      Promise.all([qc.invalidateQueries({ queryKey: qk.allWorkNow }), qc.invalidateQueries({ queryKey: qk.task(taskId), exact: true })]),
  });
}

/** How many projects run in all workspaces, and how many wait because everything was paused. */
export function useAllWork() {
  return useQuery({ queryKey: qk.allWork, queryFn: () => commands.workAll() });
}

/** Pauses everything, or goes on with it. Every screen may show something of it. */
export function useChangeAllWork() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (to: "pause" | "resume") => (to === "pause" ? commands.workPauseAll() : commands.workResumeAll()),
    onError: (error, to) =>
      toast.error(to === "pause" ? "Not everything was paused" : "Not everything goes on", { description: errorMessage(error) }),
    onSettled: () => qc.invalidateQueries(),
  });
}

/** Says something to the session that works on a task. */
export function useSayToTask(taskId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (text: string) => commands.taskMessage(taskId, text),
    // Here and not beside the box, which can go away before the answer comes.
    onSuccess: () => useDrafts.getState().write(taskId, { message: undefined }),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: qk.allWorkNow });
      qc.invalidateQueries({ queryKey: qk.tasks });
    },
  });
}

/** Leaves a task out, or takes it as done. */
export function useDecideTask(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ taskId, as }: { taskId: string; as: "skipped" | "done" }) =>
      as === "done" ? commands.taskAccept(taskId) : commands.taskSkip(taskId),
    onSuccess: (_task, { taskId }) => useDrafts.getState().forget([taskId]),
    onSettled: () => refreshWork(qc, projectId),
  });
}

/** Takes finished work out of the user's folder, or puts it there again. */
export function useMoveWork(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ taskId, to }: { taskId: string; to: "out" | "in" }) => (to === "out" ? commands.taskTakeOut(taskId) : commands.taskPutBack(taskId)),
    onSettled: () => refreshWork(qc, projectId),
  });
}

const workNowOptions = (workspaceId: string) =>
  queryOptions({
    queryKey: qk.workNow(workspaceId),
    queryFn: async () => {
      const work = await commands.workNow(workspaceId);
      // Live still shows what was half written when a task ended.
      const shown = new Set(work.ended.map((e) => e.item.task.id));
      useDrafts.getState().forget(work.commits.map((i) => i.task.id).filter((id) => !shown.has(id)));
      return work;
    },
    enabled: workspaceId !== "",
    refetchInterval: ({ state: { data } }) => (data?.running.length ? 3000 : false),
  });

/** What runs, waits for the user and was finished in a workspace. The tokens of what runs are read again and again. */
export function useWorkNow(workspaceId: string) {
  return useQuery(workNowOptions(workspaceId));
}

/** The same for several workspaces, in the order of `workspaceIds`. */
export function useWorkNows(workspaceIds: string[]) {
  return useQueries({ queries: workspaceIds.map(workNowOptions) });
}

/** A session uses tokens all the time, and at midnight a new day begins: budgets are read again and again. */
const BUDGET_REFRESH = 15_000;

/** What was used today on this computer, against the daily limit. */
export function useBudgetToday() {
  return useQuery({ queryKey: qk.budgetToday, queryFn: () => commands.budgetToday(), refetchInterval: BUDGET_REFRESH });
}

/** What a workspace used, and its limits. */
export function useWorkspaceBudget(workspaceId: string) {
  return useQuery({
    queryKey: qk.budgetWorkspace(workspaceId),
    queryFn: () => commands.budgetWorkspace(workspaceId),
    refetchInterval: BUDGET_REFRESH,
  });
}

/** What a project used, and the limits that apply to it. */
export function useProjectBudget(projectId: string) {
  return useQuery({
    queryKey: qk.budgetProject(projectId),
    queryFn: () => commands.budgetProject(projectId),
    refetchInterval: BUDGET_REFRESH,
  });
}

/** Whether a plan fits in the limits, from what each of its tasks is expected to use. */
export function useBudgetCheck(projectId: string, estimates: number[]) {
  return useQuery({
    queryKey: qk.budgetCheck(projectId, estimates),
    queryFn: () => commands.budgetCheck(projectId, estimates),
    refetchInterval: BUDGET_REFRESH,
  });
}

/** Sets a limit, or takes it away without tokens. */
export function useSetLimit() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { scope: BudgetScope; scopeId: string | null; tokens: number | null }) =>
      commands.budgetSetLimit(v.scope, v.scopeId, v.tokens),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.budget }),
  });
}

/** Changes a part of what happens near a limit. Quick changes are saved one after the other. */
export function useChangeBudgetRules() {
  const qc = useQueryClient();
  return useMutation({
    scope: { id: "budget-rules" },
    // On top of what is saved now: the screen may not know the change before this one yet.
    mutationFn: async (change: BudgetRules) => {
      const { rules } = await commands.budgetToday();
      return commands.budgetSetRules({ ...rules, ...change });
    },
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.budget }),
  });
}

const taskOptions = (taskId: string) =>
  queryOptions({
    queryKey: qk.task(taskId),
    queryFn: () => commands.taskDetail(taskId),
    refetchInterval: ({ state }) => (state.data && isActive(state.data.task) ? 3000 : false),
  });

/** A task with its runs. While somebody works on it, it is read again and again: its session may ask something. */
export function useTask(taskId: string) {
  return useQuery(taskOptions(taskId));
}

/** Those of these tasks whose finished work the user took out of the folder again. */
export function useTakenOut(taskIds: string[]): ReadonlySet<string> {
  const details = useQueries({ queries: taskIds.map(taskOptions) });
  return new Set(details.flatMap(({ data }) => (data && isTakenOut(data.task) ? [data.task.id] : [])));
}

/** What a task changed. While somebody works on it, it is read again and again. */
export function useTaskDiff(taskId: string, live: boolean) {
  return useQuery({
    queryKey: qk.taskDiff(taskId),
    queryFn: () => commands.taskDiff(taskId),
    refetchInterval: live ? 3000 : false,
  });
}

/** Which of these tasks have a change that was read, so that it is on the screen. */
export function useReadDiffs(taskIds: string[]): string[] {
  const reads = useQueries({ queries: taskIds.map((id) => ({ queryKey: qk.taskDiff(id), queryFn: () => commands.taskDiff(id) })) });
  return taskIds.filter((_, i) => reads[i]?.data !== undefined);
}

/** The states of a task's files that were kept, the oldest first. While somebody works on it, they are read again and again. */
export function useCheckpoints(taskId: string, live: boolean) {
  return useQuery({
    queryKey: qk.checkpoints(taskId),
    queryFn: () => commands.taskCheckpoints(taskId),
    refetchInterval: live ? 3000 : false,
  });
}

/** Where a task goes back to, and how it goes on from there. */
interface GoBackTo {
  checkpointId: string;
  how: GoBack;
  /** The edited description, for a retry. */
  prompt?: string;
}

const wentBack: Record<GoBack, (key: string) => string> = {
  files: (key) => `The files of ${key} went back. Resume it to go on.`,
  fork: (key) => `A new attempt of ${key} starts`,
  retry: (key) => `${key} starts again with your prompt`,
};

/** Puts the files of a task back to a checkpoint. A fork and a retry go on at once, so they start the project too. */
export function useGoBack({ id, key, project_id }: Task) {
  const qc = useQueryClient();
  const mutationKey = qk.goBack(id);
  const { mutate, error, variables } = useMutation({
    mutationKey,
    onMutate: () => paneOf(qc, id),
    mutationFn: ({ checkpointId, how, prompt }: GoBackTo) => commands.taskGoBack(id, checkpointId, how, prompt ?? null),
    // Also beside the buttons, but those can be gone: the session was ended first, so the task may have left the screen.
    onError: (error) => toast.error(`The files of ${key} did not go back`, { description: errorMessage(error) }),
    onSuccess: async (_task, { how }) => {
      if (how === "retry") useDrafts.getState().write(id, { prompt: undefined });
      if (how !== "files") {
        try {
          await commands.projectGoOn(project_id, id);
        } catch (error) {
          // The files are back all the same, so it must not look as if nothing happened.
          toast.error(`${key} is ready, but its project did not start`, { description: errorMessage(error) });
          return;
        }
      }
      toast.success(wentBack[how](key));
    },
    // Until then the pane is held, so it does not go away and come back.
    onSettled: () => refreshWork(qc, project_id),
  });
  return {
    error,
    /** The checkpoint that the error is about. */
    failedAt: error ? variables.checkpointId : undefined,
    /** Does nothing while another one is on its way, also one that another screen started. */
    goBack: (to: GoBackTo, onSuccess?: () => void) => {
      if (qc.isMutating({ mutationKey }) === 0) mutate(to, { onSuccess });
    },
  };
}

/** What Live showed of a task when it began to go back. */
interface HeldPane {
  workspaceId: unknown;
  item: WorkItem;
}

function paneOf(qc: QueryClient, taskId: string): HeldPane | undefined {
  const all = qc.getQueriesData<WorkNow>({ queryKey: qk.allWorkNow, predicate: ({ queryKey }) => queryKey[1] !== qk.allWork[1] });
  return all.flatMap(([[, workspaceId], work]) => {
    const item = [...(work?.running ?? []), ...(work?.paused ?? [])].find((i) => i.task.id === taskId);
    return item ? [{ workspaceId, item }] : [];
  })[0];
}

/**
 * The tasks of a workspace that go back to a checkpoint now, as Live showed them before. On the way they need a person
 * for a moment, or are ready, and their panes must not go away for that.
 */
export function useHeldPanes(workspaceId: string): WorkItem[] {
  return useMutationState({
    filters: { mutationKey: qk.goingBack, status: "pending" },
    select: (m) => m.state.context as HeldPane | undefined,
  }).flatMap((held) => (held?.workspaceId === workspaceId ? [held.item] : []));
}

/** Whether a task goes back to a checkpoint now. */
export const useGoesBack = (taskId: string) => useIsMutating({ mutationKey: qk.goBack(taskId) }) > 0;

/** What the session of a run was told. It never changes. */
export function useRunPacket(taskId: string, runId: string) {
  return useQuery({ queryKey: qk.runPacket(taskId, runId), queryFn: () => commands.runPacket(runId), staleTime: Infinity });
}

/** Lines of a log that are kept: enough to read back, and few enough for a long night. */
const MAX_LOG = 5000;

/** What is known of a log so far. */
interface LogSoFar extends LogPage {
  /** How many older lines were read once and are not kept any more. */
  dropped: number;
}

/** While a run goes on, only what is new is read each time. */
function runLogOptions(qc: QueryClient, taskId: string, runId: string, live: boolean) {
  const queryKey = qk.runLog(taskId, runId);
  return queryOptions({
    queryKey,
    queryFn: async (): Promise<LogSoFar> => {
      const before = qc.getQueryData<LogSoFar>(queryKey);
      let page = await commands.runLog(runId, before?.next ?? null);
      const lines = [...(before?.lines ?? []), ...page.lines];
      const cut = (before?.cut ?? false) || page.cut;
      while (page.more) {
        page = await commands.runLog(runId, page.next);
        lines.push(...page.lines);
      }
      const over = Math.max(0, lines.length - MAX_LOG);
      return { ...page, lines: lines.slice(over), cut: cut || over > 0, dropped: (before?.dropped ?? 0) + over };
    },
    refetchInterval: live ? 1000 : false,
  });
}

/** The log of a run. */
export function useRunLog(taskId: string, runId: string, live: boolean, enabled = true) {
  return useQuery({ ...runLogOptions(useQueryClient(), taskId, runId, live), enabled });
}

/** The last run that looked into a request of a project or planned it, to read its log after it. */
export function useLastPlanRun(projectId: string, isRunning: boolean) {
  return useQuery({ queryKey: qk.planLastRun(projectId, isRunning), queryFn: () => commands.planLastRun(projectId), staleTime: 0 });
}

/** Here, so that the lines are made again only when the log is another one. */
const linesOf = (log: LogSoFar) => readable(log.lines, log.dropped);

/** What several runs of a task wrote, as lines for people, in the order of `runIds`. It is not read again and again. */
export function useRunLogs(taskId: string, runIds: string[]) {
  const qc = useQueryClient();
  return useQueries({ queries: runIds.map((id) => ({ ...runLogOptions(qc, taskId, id, false), select: linesOf })) });
}

/** Why the last start, pause or stop of a project did not work, whichever screen asked for it. */
export function useWorkError(projectId: string): unknown {
  return useMutationState({
    filters: { mutationKey: qk.work(projectId) },
    select: (m) => (m.state.status === "error" ? (m.state.error as unknown) : null),
  }).at(-1);
}

/** Some settings of a project, or what makes them from the newest ones. */
export type SettingsChange = Partial<ProjectSettings> | ((now: ProjectSettings) => Partial<ProjectSettings>);

/**
 * Changes some of a project's settings. The backend keeps all of them at once, so changes are made one after the other, each
 * on top of what the backend has. What the screen knows can be older: a read that began before a save can end after it.
 */
export function useProjectSettings({ id }: Project) {
  const qc = useQueryClient();
  const isHere = useIsHere();
  // What the row says goes away with it, and so does the value that was typed. So the next screen says it again.
  const unsaved = useRef<string | null>(null);
  useEffect(
    () => () => {
      if (unsaved.current) toast.error(unsaved.current);
      unsaved.current = null;
    },
    [],
  );
  const saving = useMutation({
    scope: { id: `settings/${id}` },
    onMutate: () => {
      unsaved.current = null;
    },
    // A function gets the newest settings, for a change inside a list or a table.
    mutationFn: async (change: SettingsChange) => {
      const newest = (await commands.projectGet(id)).settings;
      return commands.projectUpdateSettings(id, { ...newest, ...(typeof change === "function" ? change(newest) : change) });
    },
    onSuccess: async (project) => {
      await qc.cancelQueries({ queryKey: qk.project(id) });
      qc.setQueryData(qk.project(id), project);
      // What was on its way can have had other news.
      void qc.invalidateQueries({ queryKey: qk.project(id), exact: true });
    },
    // A number is saved when its field is left, also for another screen, and then no row is there to say it.
    onError: (e) => {
      const text = `A setting was not changed. ${errorMessage(e)}`;
      if (isHere.current) unsaved.current = text;
      else toast.error(text);
    },
  });
  const reset = () => {
    unsaved.current = null;
    saving.reset();
  };
  return { ...saving, reset };
}

/**
 * One setting that is saved at once. What was chosen last shows while it is saved, so that the next choice goes on from
 * there. When it cannot be saved, the old one shows again, with the reason.
 */
export function useSetting<T>(project: Project, value: T, change: (value: T) => SettingsChange) {
  const { mutate, error, reset } = useProjectSettings(project);
  const [chosen, setChosen] = useState<{ value: T } | null>(null);
  return {
    value: chosen ? chosen.value : value,
    error,
    /** Takes the message about the last try away. */
    forget: reset,
    // Only the last of several hears how it went.
    save: (next: T, onError?: () => void) => {
      setChosen({ value: next });
      mutate(change(next), { onError, onSettled: () => setChosen(null) });
    },
  };
}

/** Stops a project's planning run. */
export function useCancelPlanning(projectId: string) {
  return useMutation({ mutationFn: () => commands.planCancel(projectId) });
}
