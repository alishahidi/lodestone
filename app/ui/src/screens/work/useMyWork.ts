import { useMemo } from "react";
import type { WalkView } from "@/bindings";
import { statusWord, type Status } from "@/components/Status";
import { talksOf } from "@/lib/talk";
import { needsPerson, taskPath } from "@/lib/tasks";
import { requestPath, titleOf, walkStatus } from "@/lib/walks";
import { useRecentWalks } from "@/queries/box";
import { useChanges } from "@/queries/changes";
import { useDocsOf } from "@/queries/docs";
import { useBoards, useProjects } from "@/queries/hooks";
import { slimKey } from "@/frame/SlimBox";
import { homeKey } from "@/stores/box";
import { usePlanning } from "@/stores/planning";
import { stateOf } from "../changes/words";
import { talkKey } from "../talk/TalkBox";

/** Where a piece of work stands, for the choice above the list. */
export type Stand = "needs" | "working" | "done" | "open" | "draft" | "text";

/** One thing that the user asked for, wrote or made. */
export interface Work {
  id: string;
  kind: "Talk" | "Task" | "Several projects" | "Document" | "Not sent";
  title: string;
  /** Where it belongs. */
  place: string;
  to: string;
  stand: Stand;
  status: Status | null;
  /** The state in a word. */
  word: string;
  at: number | null;
  /** Every word that it is found by. */
  words: string;
  /** The key of words that were not sent. */
  draft?: string;
}

const stands: Partial<Record<Status, Stand>> = {
  needs_human: "needs", with_you: "needs", failed: "needs", blocked: "needs", awaiting_approval: "needs",
  in_progress: "working", verifying: "working", running: "working", planning: "working", paused: "working",
  done: "done", skipped: "done", completed: "done",
};
const rank: Record<Stand, number> = { needs: 0, working: 1, draft: 2, open: 3, done: 3, text: 4 };

const wordsOf = (views: WalkView[]) => views.flatMap(({ walk }) => [walk.request, ...walk.talk.flatMap((t) => [t.question, t.answer]), ...walk.steps.map((s) => s.words)]).join("\n");

/** Every box of a workspace in which words can wait, by its key. */
export function useBoxes(workspaceId: string) {
  const projects = useProjects(workspaceId).data;
  const walks = useRecentWalks(workspaceId).data;
  return useMemo(
    () =>
      [
        { key: homeKey(workspaceId), name: "First page", to: `/w/${workspaceId}` },
        ...(projects ?? []).map(({ project: p }) => ({ key: p.id, name: p.name, to: `/p/${p.id}` })),
        ...talksOf(walks ?? []).map((t) => ({ key: talkKey(t.id), name: titleOf(t.first.walk.request), to: requestPath(t.first) })),
        { key: slimKey(workspaceId), name: "Below a page", to: `/w/${workspaceId}/live` },
      ],
    [projects, walks, workspaceId],
  );
}

/** The words that were typed in this workspace and never sent, with the place where they wait. */
export function useUnsent(workspaceId: string) {
  const texts = usePlanning((s) => s.texts);
  const boxes = useBoxes(workspaceId);
  return useMemo(() => boxes.flatMap((d) => (texts[d.key]?.trim() ? [{ ...d, text: texts[d.key]!.trim() }] : [])), [texts, boxes]);
}

/** Everything that the user asked for, wrote or made in a workspace, what needs them first. */
export function useMyWork(workspaceId: string, isWanted = true) {
  const projects = useProjects(workspaceId);
  const ids = isWanted ? (projects.data ?? []).map((p) => p.project.id) : [];
  const walks = useRecentWalks(isWanted ? workspaceId : "");
  const changes = useChanges(workspaceId);
  const boards = useBoards(ids);
  const docs = useDocsOf(ids);
  const unsent = useUnsent(workspaceId);
  const nameOf = (id: string) => projects.data?.find((p) => p.project.id === id)?.project.name ?? "";

  const talks = talksOf(walks.data ?? []).map((t): Work => {
    const all = (walks.data ?? []).filter((v) => (v.walk.thread ?? v.walk.id) === t.id);
    const { state } = t.now.walk;
    const { status, word } = walkStatus[state];
    return {
      id: `talk ${t.id}`, kind: "Talk", title: titleOf(t.first.walk.request), place: nameOf(t.first.walk.project_id), to: requestPath(t.first),
      stand: state === "running" ? "working" : state === "done" ? "done" : "needs", status, word, at: t.updatedAt, words: wordsOf(all),
    };
  });
  const tasks = boards.flatMap((b) => b.data?.tasks ?? []).map((t): Work => ({
    id: `task ${t.id}`, kind: "Task", title: `${t.key} ${t.title.replaceAll("`", "")}`, place: nameOf(t.project_id), to: taskPath(t),
    stand: needsPerson(t) ? "needs" : (stands[t.status] ?? "open"), status: t.status, word: statusWord[t.status], at: null, words: [t.description, t.summary, t.feedback].filter(Boolean).join("\n"),
  }));
  const several = (isWanted ? (changes.data ?? []) : []).map((entry): Work => {
    const { status, word } = stateOf(entry);
    return {
      id: `change ${entry.change.id}`, kind: "Several projects", title: entry.change.title || titleOf(entry.change.request), place: "", to: `/w/${workspaceId}/changes/${entry.change.id}`,
      stand: stands[status] ?? "open", status, word, at: entry.change.created_at, words: entry.change.request,
    };
  });
  const texts = docs.flatMap((d, i) => (d.data ?? []).map((f): Work => ({
    id: `doc ${ids[i]} ${f.path}`, kind: "Document", title: f.title, place: `${nameOf(ids[i] ?? "")}, ${f.path}`, to: `/p/${ids[i]}/docs?doc=${encodeURIComponent(f.path)}`,
    stand: "text", status: null, word: "", at: f.changed_at ?? null, words: "",
  })));
  const drafts = unsent.map((d): Work => ({
    id: `draft ${d.key}`, kind: "Not sent", title: titleOf(d.text), place: d.name, to: d.to, stand: "draft", status: null, word: "not sent", at: null, words: d.text, draft: d.key,
  }));
  const items = [...drafts, ...talks, ...several, ...tasks, ...texts].sort((a, b) => rank[a.stand] - rank[b.stand] || (b.at ?? 0) - (a.at ?? 0));
  const queries = [projects, walks, changes, ...boards, ...docs];
  return {
    items,
    isReading: isWanted && queries.some((q) => q.isPending && q.fetchStatus !== "idle"),
    failed: queries.find((q) => q.isError && !q.data),
    old: queries.find((q) => q.isError && q.data),
  };
}

/** Whether something has every word that was typed, wherever in it. */
export function hasWords({ title, place, kind, words }: Work, typed: string): boolean {
  const all = `${title}\n${place}\n${kind}\n${words}`.toLowerCase();
  return typed.toLowerCase().split(/\s+/).every((w) => all.includes(w));
}

/** The words around the place where it was found, when the title does not have them. */
export function foundIn({ title, words }: Work, typed: string): string | null {
  const first = typed.trim().toLowerCase().split(/\s+/)[0] ?? "";
  if (!first || title.toLowerCase().includes(first)) return null;
  const text = words.replace(/\s+/g, " ");
  const at = text.toLowerCase().indexOf(first);
  if (at < 0) return null;
  const from = Math.max(0, at - 30);
  return `${from > 0 ? "…" : ""}${text.slice(from, at + 70)}${at + 70 < text.length ? "…" : ""}`;
}
