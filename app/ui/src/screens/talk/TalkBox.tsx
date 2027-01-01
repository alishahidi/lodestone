import { useEffect, useRef, useState, type Ref, type RefObject } from "react";
import { useNavigate } from "react-router";
import type { Project, WalkView } from "@/bindings";
import { Button } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { WriteBox } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { aboutTalk } from "@/lib/talk";
import { requestPath } from "@/lib/walks";
import { useSayToTask, useTask } from "@/queries/hooks";
import { useStartTalk } from "@/queries/box";
import { useWalkAction } from "@/queries/walks";
import { usePlanning } from "@/stores/planning";
import { useTalks, type Queued } from "@/stores/talks";
import { OneBox } from "../box/OneBox";
import { KeepsKeyboard } from "./KeepsKeyboard";

/** Where the words of a talk are kept until they are sent. */
export const talkKey = (talkId: string) => `talk-${talkId}`;

/** What waits for the end of the work, with a way to take it back. */
function ComesNext({ talkId, isWorking, onSend }: { talkId: string; isWorking: boolean; onSend: (queued: Queued) => void }) {
  const queued = useTalks((s) => s.queued[talkId]);
  const unqueue = useTalks((s) => s.unqueue);
  if (!queued?.length) return null;
  return (
    <ul aria-label="Comes next" className="flex min-w-0 flex-col gap-1 pb-2">
      {queued.map((q) => (
        <li key={q.id} className="flex min-w-0 items-center gap-2 text-fg2">
          <span className="shrink-0 text-xs">Comes next</span>
          <span dir="auto" className="min-w-0 flex-1 truncate" title={q.words}>{q.words}</span>
          {!isWorking && <Button onClick={() => (unqueue(talkId, q.id), onSend(q))}>Send it now</Button>}
          <Button variant="quiet" iconOnly aria-label="Take it back" title="It is not sent. The words are gone." onClick={() => unqueue(talkId, q.id)}><Icon name="x" /></Button>
        </li>
      ))}
    </ul>
  );
}

/** The box while something works: the words go to the session that runs, wait until it is done, or are only a question. */
function WhileItWorks({ view, talkId, inputRef }: { view: WalkView; talkId: string; inputRef: Ref<HTMLTextAreaElement> }) {
  const { walk } = view;
  const key = talkKey(talkId);
  const text = usePlanning((s) => s.texts[key] ?? "");
  const setText = usePlanning((s) => s.setText);
  const queue = useTalks((s) => s.queue);
  const another = useTalks((s) => s.another[talkId]);
  const setAnother = useTalks((s) => s.setAnother);
  const taskId = walk.steps.find((s) => s.state === "running")?.task_id ?? "";
  const task = useTask(taskId).data?.task;
  const say = useSayToTask(taskId);
  // A message of its own: the one that works is not touched.
  const ask = useStartTalk(walk.project_id, { thread: talkId });
  const stop = useWalkAction(walk.id, walk.project_id);
  const words = text.trim();
  const isUsed = () => setText(key, "");
  // Words that are not there any more were changed meanwhile, and stay.
  const forget = () => usePlanning.getState().texts[key] === text && isUsed();
  // It goes on where the user is now, whatever they choose afterwards.
  const later = () => words && (queue(talkId, words, another), setAnother(talkId, undefined), isUsed());
  // Nobody reads while the work is checked.
  const isHeard = task?.status === "in_progress" || task?.status === "paused";
  const tell = () => words && say.mutate(words, { onSuccess: forget });
  const error = say.error ?? ask.error ?? stop.error;
  return (
    <section aria-label="Write while it works" className="askbox">
      <WriteBox inputRef={inputRef} rows={2} className="bare" value={text} onChange={(t) => setText(key, t)} aria-label="Write while it works" placeholder="Say something about it, or what comes next">
        <div className="flex min-w-0 flex-col gap-2 px-2 pb-2">
          {error && <p role="alert" className="text-failed">{errorMessage(error)}</p>}
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <Button busy={stop.isPending} title="Nothing is lost. It can go on later." onClick={() => stop.mutate("stop")}><Icon name="stop" />Stop</Button>
            <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
              {walk.steps.length > 0 && !isHeard && <Button variant="quiet" busy={ask.isPending} disabled={!words} title="Claude Code answers. The work goes on." onClick={() => ask.mutate(words, { onSuccess: forget })}>Only ask</Button>}
              <Button variant={isHeard ? "default" : "primary"} data-send={!isHeard || undefined} disabled={!words} title="It is sent when this is done." onClick={later}>Do it after this</Button>
              {isHeard && <Button variant="primary" data-send busy={say.isPending} disabled={!words} title="The session reads it at the end of its step." onClick={tell}>Say it now</Button>}
            </span>
          </div>
        </div>
      </WriteBox>
    </section>
  );
}

/** The box below a talk. What is sent belongs to the talk, or begins another way at an earlier place of it. */
export function TalkBox({ project, talkId, views, takenOut, isWorking, inputRef }: { project: Project; talkId: string; views: WalkView[]; takenOut: ReadonlySet<string>; isWorking: boolean; inputRef: RefObject<HTMLTextAreaElement | null> }) {
  const navigate = useNavigate();
  const key = talkKey(talkId);
  const setText = usePlanning((s) => s.setText);
  const queued = useTalks((s) => s.queued[talkId]);
  const unqueue = useTalks((s) => s.unqueue);
  const another = useTalks((s) => s.another[talkId]);
  const setAnother = useTalks((s) => s.setAnother);
  const [sendNow, setSendNow] = useState<string | null>(null);
  const now = views.at(-1);
  const wasWorking = useRef(isWorking);
  const isOver = now?.walk.state === "done";
  useEffect(() => {
    // Only what this page saw working goes on by itself. A page that is opened again never spends tokens alone.
    const ended = wasWorking.current && !isWorking;
    wasWorking.current = isWorking;
    const next = queued?.[0];
    if (!ended || !isOver || !next || usePlanning.getState().texts[key]?.trim()) return;
    unqueue(talkId, next.id);
    setText(key, next.words);
    setAnother(talkId, next.from);
    setSendNow(next.words);
  }, [isWorking, isOver, queued, key, talkId, setText, setAnother, unqueue]);
  const send = ({ words, from }: Queued) => {
    const there = usePlanning.getState().texts[key]?.trim();
    setText(key, there ? `${there}\n\n${words}` : words);
    if (there) return;
    setAnother(talkId, from);
    setSendNow(words);
  };
  const at = another?.after ? views.findIndex((v) => v.walk.id === another.after) : -1;
  const place = !another ? { thread: talkId } : another.after ? { after: another.after } : {};
  // Another way knows only what was said before it.
  const about = aboutTalk(another ? views.slice(0, at + 1) : views, takenOut);
  const begun = (view: WalkView, isStill: boolean) => {
    setSendNow(null);
    setAnother(talkId, undefined);
    if (another && isStill) void navigate(requestPath(view));
  };
  return (
    <div className="dock">
      <ComesNext talkId={talkId} isWorking={isWorking} onSend={send} />
      {another && (
        <p className="flex min-w-0 items-center gap-2 pb-2 text-fg2">
          <Icon name="undo" />
          <span className="min-w-0 flex-1 truncate">{`Another way, before "${another.label}". This talk stays as it is.`}</span>
          <Button variant="quiet" onClick={() => setAnother(talkId, undefined)}>Go on here instead</Button>
        </p>
      )}
      <KeepsKeyboard field={inputRef}>
        {isWorking && now ? (
          <WhileItWorks view={views.find((v) => v.walk.state === "running") ?? now} talkId={talkId} inputRef={inputRef} />
        ) : (
          <OneBox key={another?.after ?? "here"} projects={[project]} open={project} workspaceId={project.workspace_id} textKey={key} inputRef={inputRef} sendNow={sendNow} onSent={() => setSendNow(null)} talk={{ place, about, onBegun: begun }} />
        )}
      </KeepsKeyboard>
    </div>
  );
}
