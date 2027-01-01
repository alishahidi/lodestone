import type { Task } from "@/bindings";

/** Somebody works on it, or checks it. */
export const isActive = ({ status }: Task) => status === "in_progress" || status === "verifying";

/** Somebody works on it, or can go on with its session. */
export const hasSession = (task: Task) => isActive(task) || task.status === "paused";

/** What was done for it so far is in a folder of its own. */
export const hasFolder = (task: Task) => !isResearch(task) && (hasSession(task) || ["with_you", "needs_human", "failed"].includes(task.status));

/** Nothing is left to do for it. */
export const isOver = ({ status }: Pick<Task, "status">) => status === "done" || status === "skipped";

/** It goes on only when the user tries it again. */
export const needsPerson = ({ status }: Task) =>
  status === "needs_human" || status === "failed" || status === "blocked";

/** Its finished work was in the user's folder, and the user took it out again. One that was only skipped has no reason, and never was there. */
export const isTakenOut = ({ status, commit_sha, status_reason }: Pick<Task, "status" | "commit_sha" | "status_reason">) => status === "skipped" && Boolean(commit_sha && status_reason);

/** Where finished work is, in the few words that fit on a card. */
export const inFolder = "in your folder";

/** Another session reviews its work. The quick ways and an answer have no review. */
export const isReviewed = ({ way }: Pick<Task, "way">) => way === undefined || way === "plan" || way === "normal";

/** A question to Claude Code: it reads, and answers. */
export const isAnswer = ({ way }: Pick<Task, "way">) => way === "answer";

/** It finds something out and changes no files. The backend compares tags the same way. */
export const isResearch = ({ tags, way }: Pick<Task, "tags" | "way">) => isAnswer({ way }) || tags.some((t) => t.trim().replace(/^#+/, "").trim().toLowerCase() === "research");

/** Its files can go back to a checkpoint. */
export const canGoBack = (task: Task) => !isResearch(task) && (hasSession(task) || task.status === "failed" || task.status === "needs_human");

/** What happens between the start of a task and its session. */
export const checkedFirst = "Your own checks run once on the unchanged code, so that Lodestone knows what was broken before. Then Claude Code starts.";

/** Where a task is shown: its drawer, over the board. */
export const taskPath = ({ id, project_id }: Pick<Task, "id" | "project_id">) => `/p/${project_id}/board?task=${id}`;

/** The same, over the board of the whole workspace. */
export const taskOnWorkspaceBoard = (workspaceId: string, { id }: Pick<Task, "id">) => `/w/${workspaceId}/board?task=${id}`;
