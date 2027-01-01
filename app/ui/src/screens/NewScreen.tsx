import { useEffect, useRef, useState, type ReactNode } from "react";
import { useLocation, useParams } from "react-router";
import type { Project } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { useChosenProject } from "@/frame/useChosenProject";
import { plural } from "@/lib/format";
import { useNow } from "@/lib/useNow";
import { waitingIn } from "@/lib/waiting";
import { useGitNow } from "@/queries/git";
import { useProjects, useWorkNow, useWorkspace } from "@/queries/hooks";
import { useOpenWalks } from "@/queries/walks";
import { homeKey } from "@/stores/box";
import { usePlanning } from "@/stores/planning";
import { ASIDE, useTalks } from "@/stores/talks";
import { OneBox } from "./box/OneBox";
import { One } from "./needs/NeedsBand";
import { AddProjectDialog } from "./projects/AddProjectDialog";
import { Point } from "./talk/Point";

/** What another screen hands over: words for the box, and whether they were sent there already. */
interface Handed {
  write?: boolean;
  text?: string;
  project?: string;
  sendNow?: string;
}

/** What does not wait, but could be next in the chosen project: commits to bring in, and files to commit. */
function useIdeas(project: Project | undefined, onWrite: (words: string) => void) {
  const now = useGitNow(project?.id ?? "").data;
  if (!project || !now) return [];
  const target = now.target?.value;
  const ideas: { id: string; words: ReactNode; does: ReactNode }[] = [];
  if (target && (now.behind ?? 0) > 0) {
    ideas.push({
      id: `behind ${project.id} ${now.branch} ${now.behind}`,
      words: <><b>{`${target} has ${plural(now.behind ?? 0, "commit")}`}</b> <span className="text-fg2">{`that ${now.branch} does not have. They can come in, in a safe copy first.`}</span></>,
      does: <Button variant="primary" title="Puts the words into the box. You see the merge before it starts." onClick={() => onWrite(`Merge ${target} into this branch, tell me what changed and if it is safe, and test it`)}>Bring them in</Button>,
    });
  }
  if (now.changed > 0) {
    ideas.push({
      id: `changed ${project.id} ${now.branch}`,
      words: <><b>{`${plural(now.changed, "file")} not committed`}</b> <span className="text-fg2">{`in ${project.name}${now.branch ? `, on ${now.branch}` : ""}.`}</span></>,
      does: <LinkButton variant="primary" to={`/p/${project.id}/code`}>Look at them and commit</LinkButton>,
    });
  }
  return ideas;
}

function Content({ workspaceId, projects }: { workspaceId: string; projects: [Project, ...Project[]] }) {
  const box = useRef<HTMLTextAreaElement>(null);
  const { state, key } = useLocation();
  const handed = (state as Handed | null) ?? {};
  // Sent words are sent once: a reload keeps the state of the address.
  const [sendNow, setSendNow] = useState(() => {
    const words = handed.sendNow ?? null;
    if (words) window.history.replaceState({ ...(window.history.state as object | null), usr: null }, "");
    return words;
  });
  const write = (words: string) => {
    const { texts, setText } = usePlanning.getState();
    const there = texts[homeKey(workspaceId)]?.trim();
    // Words that stand there and were not sent are kept.
    setText(homeKey(workspaceId), there && there !== words.trim() ? `${there}\n\n${words}` : words);
    box.current?.focus();
  };
  const { write: writes = false, text } = handed;
  useEffect(() => {
    if (!writes) return;
    const { texts, setText } = usePlanning.getState();
    if (text && !texts[homeKey(workspaceId)]?.trim()) setText(homeKey(workspaceId), text);
    box.current?.focus();
  }, [writes, text, key, workspaceId]);

  const work = useWorkNow(workspaceId);
  const walks = useOpenWalks(workspaceId).data;
  const { project } = useChosenProject(workspaceId);
  const ideas = useIdeas(project, write);
  const later = useTalks((s) => s.later);
  const putAside = useTalks((s) => s.putAside);
  const bringBack = useTalks((s) => s.bringBack);
  const now = useNow();
  const isAside = (id: string) => now - (later[id] ?? -Infinity) < ASIDE;
  const waiting = work.data ? waitingIn(work.data, walks) : [];
  const shown = waiting.filter((w) => !isAside(w.id));
  const next = ideas.filter((i) => !isAside(i.id));
  const aside = waiting.length + ideas.length - shown.length - next.length;
  const isEmpty = shown.length + next.length === 0;
  const laterButton = (id: string) => <Button variant="quiet" title="It is shown again tomorrow, or when you ask for it." onClick={() => putAside(id)}>Later</Button>;
  const count = shown.length + next.length;
  const place = (i: number) => ({ isFirst: i === 0, isLast: i === count - 1 });
  return (
    <div className="talk">
      <div className="flow" tabIndex={0} role="region" aria-label="What waits for you">
        <div className="flex min-w-0 flex-col gap-6 pt-[4vh]">
          <div className="flex min-w-0 flex-col gap-1">
            <h1 className="text-xl font-bold">{shown.length > 0 ? "This waits for you" : "What do you want to do?"}</h1>
            <p className="text-fg2">{isEmpty ? "Nothing waits for you. Say it in your own words below." : "Answer with a click, or write something new below."}</p>
          </div>
          {work.isError && !work.data && <ErrorState title="Could not read what waits for you" error={work.error} onRetry={() => void work.refetch()} />}
          <OldData title="Could not read what waits for you again" query={work} />
          {work.isPending && <LoadingState as="list" label="Looking what waits for you" rows={3} />}
          {!isEmpty && (
            <ol className="list-none" aria-label="Needs you">
              {shown.map((w, i) => (
                <Point key={w.id} dot="ask" {...place(i)}>
                  <div className="flex min-w-0 flex-col items-start gap-1 *:max-w-full">
                    <div className="w-full leading-5"><One waiting={w} isNamed={projects.length > 1} /></div>
                    {laterButton(w.id)}
                  </div>
                </Point>
              ))}
              {next.map((idea, i) => (
                <Point key={idea.id} {...place(shown.length + i)}>
                  <p>{idea.words}</p>
                  <div className="flex flex-wrap items-center gap-2 pt-2">{idea.does}{laterButton(idea.id)}</div>
                </Point>
              ))}
            </ol>
          )}
          {aside > 0 && <Button variant="quiet" className="self-start" onClick={bringBack}>{`${aside} put aside. Show ${aside === 1 ? "it" : "them"}`}</Button>}
        </div>
      </div>
      <div className="dock">
        <OneBox projects={project ? [project, ...projects.filter((p) => p.id !== project.id)] : projects} open={null} workspaceId={workspaceId} textKey={homeKey(workspaceId)} inputRef={box} isCompact sendNow={sendNow} onSent={() => setSendNow(null)} first={handed.project ?? null} />
      </div>
    </div>
  );
}

/** The first page: what waits for the user, each with its buttons, and the box for everything new. */
export function NewScreen() {
  const { ws: workspaceId = "" } = useParams();
  const workspace = useWorkspace(workspaceId);
  const projects = useProjects(workspaceId);
  const [adding, setAdding] = useState(false);
  const failed = [workspace, projects].find((q) => q.isError && !q.data);
  if (failed) return <ErrorState title="Could not load this workspace" error={failed.error} onRetry={() => void failed.refetch()} />;
  if (!workspace.data || !projects.data) return <LoadingState as="list" label="Opening the workspace" rows={4} />;
  // The one that was worked on last stands first.
  const [first, ...others] = projects.data.toSorted((a, b) => (b.last_activity ?? 0) - (a.last_activity ?? 0)).map((p) => p.project);
  if (first) return <Content key={workspaceId} workspaceId={workspaceId} projects={[first, ...others]} />;
  return (
    <>
      <EmptyState
        text={`${workspace.data.name} has no projects yet. Add a folder to get your first task running.`}
        action={<Button variant="primary" onClick={() => setAdding(true)}>Add a project</Button>}
      />
      {adding && <AddProjectDialog workspaceId={workspaceId} onClose={() => setAdding(false)} />}
    </>
  );
}
