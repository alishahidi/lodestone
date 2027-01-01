import { Button, LinkButton } from "@/components/Button";
import type { WalkView } from "@/bindings";
import { errorMessage } from "@/lib/errors";
import { ownWords } from "@/lib/request";
import { useGitNow, useUndoMerge } from "@/queries/git";
import { useTask } from "@/queries/hooks";
import { InFolder } from "../project/task/Decide";
import type { TalkActs } from "./Messages";
import { Point } from "./Point";

/** What fits after a change: to commit it, to look at it, or to take it out again. */
function AfterChange({ taskId, walkId, acts, isChanged }: { taskId: string; walkId: string; acts: TalkActs; isChanged: boolean }) {
  const task = useTask(taskId).data?.task;
  if (!task) return null;
  const isIn = task.status === "done";
  return (
    <>
      {isIn && isChanged && <LinkButton variant="primary" to={`/p/${acts.project.id}/code`}>Commit it</LinkButton>}
      <Button onClick={() => acts.onShow({ kind: "change", walkId })}>Look at the change</Button>
      <InFolder task={task} />
    </>
  );
}

/** The end of a talk: what can be next, as buttons, or that nothing is left to do. `onWrite` puts words into the box, where they can be changed. */
export function Next({ view: { walk }, acts, onWrite }: { view: WalkView; acts: TalkActs; onWrite: (words: string) => void }) {
  const { project } = acts;
  const now = useGitNow(project.id).data;
  const undo = useUndoMerge(project.id);
  const land = walk.steps.find((s) => s.kind === "land");
  const change = walk.steps.findLast((s) => s.kind === "change" && s.task_id && s.state === "done");
  const document = walk.steps.find((s) => s.kind === "document" && s.state === "done");
  const isPlan = walk.steps.some((s) => s.kind === "plan" && s.state === "done");
  const answer = walk.talk.at(-1);
  const isHere = walk.merge?.into === now?.branch;
  const merged = now?.undoable_merge;
  const isLanded = land?.state === "done";
  const changed = (now?.changed ?? 0) > 0;
  const canPush = isLanded && Boolean(now?.remote) && (!isHere || (now?.unpushed ?? 0) > 0);
  const buttons = [
    // The Code page knows only the branch that is checked out.
    canPush && <LinkButton key="push" variant="primary" to={`/p/${project.id}/${isHere ? "code" : `branches?at=${encodeURIComponent(walk.merge?.into ?? "")}`}`}>{isHere ? "Push it" : `Push ${walk.merge?.into}`}</LinkButton>,
    change?.task_id && <AfterChange key="change" taskId={change.task_id} walkId={walk.id} acts={acts} isChanged={changed} />,
    document && !change && changed && <LinkButton key="commit" variant={canPush ? "default" : "primary"} to={`/p/${project.id}/code`}>Commit it</LinkButton>,
    document && <Button key="shorter" onClick={() => onWrite(`Make the document ${document.document ?? ""} shorter`)}>Make it shorter</Button>,
    isLanded && !document && <Button key="document" onClick={() => onWrite("Write a document about what came with this merge")}>Write a document about it</Button>,
    isLanded && isHere && merged && merged === walk.merge?.commit && <Button key="undo" busy={undo.isPending} onClick={() => undo.mutate({ commit: merged })}>Undo the merge</Button>,
    land?.state === "skipped" && !land.note && <Button key="again" onClick={() => onWrite(ownWords(walk.request))}>Try it again</Button>,
    isPlan && <LinkButton key="board" variant="primary" to={`/p/${project.id}/board`}>Open the board</LinkButton>,
    answer && <Button key="do" title="Puts it into the box. You can change it before anything starts." onClick={() => onWrite(`Do what you answered to: ${answer.question}`)}>Do this</Button>,
  ].filter(Boolean);
  return (
    <Point isLast label="What is next">
      {buttons.length > 0 ? <div className="flex min-w-0 flex-wrap items-center gap-2">{buttons}</div> : <p className="text-fg2">Nothing more to do. Write when you need something.</p>}
      {undo.error && <p role="alert" className="pt-2 text-failed">{errorMessage(undo.error)}</p>}
    </Point>
  );
}
