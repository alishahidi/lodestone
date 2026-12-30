import { useEffect, useLayoutEffect, useRef } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router";
import type { Project, WalkView } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { SureButton } from "@/components/SureButton";
import { errorMessage, isAppError } from "@/lib/errors";
import { ownWords } from "@/lib/request";
import { pointsOf } from "@/lib/talk";
import { titleOf } from "@/lib/walks";
import { useProject } from "@/queries/hooks";
import { useDeleteWalk, useIsAsking, useThread } from "@/queries/walks";
import { usePlanning } from "@/stores/planning";
import { useTalks } from "@/stores/talks";
import { useMediaQuery } from "@/lib/useMediaQuery";
import { Answer, Ask, Join, Later, Reading, Split, Step, You, type TalkActs } from "./Messages";
import { Next } from "./Next";
import { fitsBeside, shownOf, wordOf, type Shown } from "./shown";
import { Stage } from "./Stage";
import { TalkBox, talkKey } from "./TalkBox";

/** So near to the end, in pixels, the page follows what is new. */
const NEAR = 120;

function Points({ view, isLast, acts, isBeginning }: { view: WalkView; isLast: boolean; acts: TalkActs; isBeginning: boolean }) {
  const points = pointsOf(view);
  const isAsking = useIsAsking(view.walk.id);
  const isEmpty = view.walk.steps.length === 0 && view.walk.talk.length === 0;
  const hasEnd = isLast && !isAsking && !isEmpty && view.walk.state === "done";
  const isEnd = (i: number) => isLast && !hasEnd && !isAsking && !isEmpty && i === points.length - 1;
  return (
    <>
      {points.map((point, i) => {
        const last = isEnd(i);
        if (point.kind === "you") return <You key={point.key} point={point} acts={acts} isFirst={isBeginning} isLast={last} />;
        if (point.kind === "split") return <Split key={point.key} point={point} />;
        if (point.kind === "join") return <Join key={point.key} point={point} isLast={last} />;
        if (point.kind === "later") return <Later key={point.key} point={point} isLast={last} />;
        if (point.kind === "answer") return <Answer key={point.key} point={point} isLast={last} />;
        if (point.kind === "ask") return <Ask key={point.key} point={point} acts={acts} isLast={last} />;
        return <Step key={point.key} point={point} acts={acts} isLast={last} />;
      })}
      <Reading view={view} isLast={isLast} />
    </>
  );
}

function Talk({ project, views, walkId }: { project: Project; views: [WalkView, ...WalkView[]]; walkId: string }) {
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const setAnother = useTalks((s) => s.setAnother);
  const setText = usePlanning((s) => s.setText);
  const flow = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const remove = useDeleteWalk(project.id);
  const isWide = useMediaQuery("(min-width: 1100px)");
  const first = views[0];
  const now = views.at(-1) ?? first;
  // Another way shows what came before it too. That belongs to the first talk, so the last message says which one this is.
  const talkId = now.walk.thread ?? now.walk.id;
  const isAsking = useIsAsking(now.walk.id);
  const isWorking = isAsking || views.some((v) => v.walk.state === "running");
  const word = params.get("show");
  const best = fitsBeside(views);
  // In a narrow window it covers the talk, so it is there only when the user opened it.
  const shown = word === "none" ? null : (shownOf(word) ?? (isWide ? best : null));
  const show = (to: Shown | null) => setParams((p) => (p.set("show", to ? wordOf(to) : "none"), p), { replace: true });

  // The newest is in sight, unless the user reads something further up.
  const isFollowing = useRef(true);
  const lastPoint = `${views.length} ${now.walk.updated_at} ${isAsking}`;
  useLayoutEffect(() => {
    const el = flow.current;
    if (el && isFollowing.current) el.scrollTop = el.scrollHeight;
  }, [lastPoint]);
  useEffect(() => {
    // What is written by a session grows without a new step.
    const el = flow.current?.firstElementChild;
    if (!el || typeof ResizeObserver === "undefined") return;
    const grows = new ResizeObserver(() => {
      if (flow.current && isFollowing.current) flow.current.scrollTop = flow.current.scrollHeight;
    });
    grows.observe(el);
    return () => grows.disconnect();
  }, []);

  const write = (words: string) => {
    // Words that stand there and were not sent are kept.
    const there = usePlanning.getState().texts[talkKey(talkId)]?.trim();
    setText(talkKey(talkId), there && there !== words ? `${there}\n\n${words}` : words);
    box.current?.focus();
  };
  const acts: TalkActs = {
    project,
    onShow: show,
    onAnother: (view) => {
      const at = views.findIndex((v) => v.walk.id === view.walk.id);
      setAnother(talkId, { after: views[at - 1]?.walk.id ?? "", label: titleOf(view.walk.request) });
      write(ownWords(view.walk.request));
    },
  };
  const removeAll = async () => {
    // The first message names the talk, so it goes last.
    const own = views.filter((v) => (v.walk.thread ?? v.walk.id) === talkId);
    for (const v of own.toReversed()) await remove.mutateAsync(v.walk.id);
    void navigate(`/p/${project.id}/requests`);
  };
  return (
    <>
      <article className="talk" aria-label={`Talk: ${titleOf(first.walk.request)}`}>
        <div className="flex h-11 min-w-0 shrink-0 items-center gap-2 border-b border-line px-4">
          <h1 dir="auto" className="min-w-0 flex-1 truncate font-bold" title={titleOf(first.walk.request)}>{titleOf(first.walk.request)}</h1>
          {remove.error && <span role="alert" className="min-w-0 truncate text-failed">{errorMessage(remove.error)}</span>}
          {!isWorking && <SureButton sure="Delete it now" title="What it did stays, also in git." busy={remove.isPending} onConfirm={() => void removeAll().catch(() => undefined)}>Delete</SureButton>}
          {!shown && best && <Button onClick={() => show(best)}><Icon name="expand" />Show what it is about</Button>}
        </div>
        <div
          ref={flow}
          className="flow"
          tabIndex={0}
          role="region"
          aria-label="What was said and done"
          onScroll={({ currentTarget: el }) => (isFollowing.current = el.scrollHeight - el.scrollTop - el.clientHeight < NEAR)}
        >
          <ol className="list-none">
            {views.map((view, i) => (
              <Points key={view.walk.id} view={view} acts={acts} isBeginning={i === 0} isLast={i === views.length - 1} />
            ))}
            {now.walk.state === "done" && !isAsking && now.walk.steps.length + now.walk.talk.length > 0 && <Next key={now.walk.id} view={now} acts={acts} onWrite={write} />}
          </ol>
        </div>
        <TalkBox key={talkId} project={project} talkId={talkId} views={views} isWorking={isWorking} inputRef={box} />
      </article>
      {shown && <Stage key={walkId + shown.kind + shown.walkId} project={project} shown={shown} views={views} onClose={() => (show(null), box.current?.focus())} />}
    </>
  );
}

/** One talk: everything that was said and done, as one line, with what it is about beside it and one box below. */
export function TalkScreen() {
  const { id = "", walk: walkId = "" } = useParams();
  const project = useProject(id);
  const thread = useThread(walkId);
  const back = `/p/${id}/requests`;
  if (thread.isError && !thread.data) {
    if (isAppError(thread.error) && thread.error.code === "not_found") {
      return (
        <div className="flex flex-col items-start gap-2">
          <p>This talk is not there any more.</p>
          <LinkButton to={back}>All my work</LinkButton>
        </div>
      );
    }
    return <ErrorState title="Could not load this talk" error={thread.error} onRetry={() => void thread.refetch()} />;
  }
  if (project.isError && !project.data) return <ErrorState title="Could not load this project" error={project.error} onRetry={() => void project.refetch()} />;
  const [first, ...others] = thread.data ?? [];
  if (!project.data || !first) return <LoadingState as="list" label="Loading the talk" rows={5} />;
  const last = others.at(-1) ?? first;
  return <Talk key={last.walk.thread ?? last.walk.id} project={project.data} views={[first, ...others]} walkId={walkId} />;
}
