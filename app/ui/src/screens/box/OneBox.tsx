import { useState, type Ref } from "react";
import { useNavigate } from "react-router";
import type { Project, TalkPlace, WalkView } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { Select } from "@/components/Select";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { intentOf, type Intent } from "@/lib/intent";
import { markPage } from "@/lib/markPage";
import { useRelated, useStartTalk } from "@/queries/box";
import { usePlanDraft, usePlanningRun, useSizeRequest } from "@/queries/hooks";
import { useBox, type About, type Mode } from "@/stores/box";
import { usePlanWalk } from "@/queries/walks";
import { requestPath } from "@/lib/walks";
import { usePlanning } from "@/stores/planning";
import { RequestBox } from "../project/RequestBox";
import { useTrustFirst } from "../project/plan/useTrustFirst";
import { Ways } from "../project/Ways";
import { Chips } from "./Chips";
import { Earlier } from "./Earlier";
import { MeantCard } from "./MeantCard";
import { Plus } from "./Plus";

/** What a guess offers, in a few words. */
const shortcuts: Record<Exclude<Intent, "work">, (task: string | null) => string> = {
  plan: () => "Write a plan first",
  status: () => "See what runs now",
  cost: () => "See what was used",
  rules: () => "See the rules",
  rule: () => "Change the rules",
  stop: (task) => `Pause ${task}`,
  go_on: (task) => `Go on with ${task}`,
  talk: () => "Just talk",
};

const modes: { value: Mode; label: string }[] = [
  { value: "go", label: "Do what is clear" },
  { value: "ask", label: "Ask first" },
  { value: "answer", label: "Only answer" },
  { value: "talk", label: "Just talk" },
];

/**
 * The one box for every message, the same on the first page and in a project. Without an `open` project, the words or the user say which one is meant. The words are kept under `textKey` until something is made of them.
 */
export function OneBox({ projects, open, workspaceId, textKey, inputRef, talk: inTalk, isCompact = inTalk !== undefined, sendNow = null, onSent, first = null }: {
  /** The one that is meant when the words name none stands first. */
  projects: [Project, ...Project[]];
  open: Project | null;
  workspaceId: string;
  textKey: string;
  inputRef?: Ref<HTMLTextAreaElement>;
  /** The talk that it stands in. */
  talk?: { place: TalkPlace; about: About | undefined; onBegun: (view: WalkView, isStill: boolean) => void };
  /** It stands below something else, and takes little room. */
  isCompact?: boolean;
  /** These words were sent already, and begin as soon as they stand here. */
  sendNow?: string | null;
  /** They were used, or the user took the sending into their own hands. They are not sent a second time. */
  onSent?: () => void;
  /** The project that is meant until the user chooses another one. */
  first?: string | null;
}) {
  const navigate = useNavigate();
  const text = usePlanning((s) => s.texts[textKey] ?? "");
  const setText = usePlanning((s) => s.setText);
  const mode = useBox((s) => s.mode);
  const setMode = useBox((s) => s.setMode);
  const [chosen, setChosen] = useState<string | null>(first);
  /** Words that the user wants Claude Code to read, although their sort is known. */
  const [instead, setInstead] = useState<string | null>(null);
  /** Words whose shortcut the user took. One more letter does not take it away. */
  const [asCard, setAsCard] = useState<Intent | null>(null);
  const fixed = open?.id ?? chosen;
  const { related: here, isRead } = useRelated(workspaceId, fixed ?? projects[0].id, text);
  // Only words that name another project lead away from the first one. Then the one that is named first is meant.
  const isNamed = !fixed && here?.others.some((p) => p.is_on && !p.is_linked);
  const { related: byName, isRead: isNameRead } = useRelated(workspaceId, null, isNamed ? text : "");
  const related = isNamed ? byName : here;
  const project = open ?? projects.find((p) => p.id === (chosen ?? (isNamed ? byName?.project?.id : undefined))) ?? projects[0];
  const sizeRequest = useSizeRequest(project.id);
  const running = usePlanningRun(project.id)?.status === "pending";
  const draft = usePlanDraft(project.id).data;
  const talk = useStartTalk(project.id, inTalk?.place);
  const planWalk = usePlanWalk(project.id, inTalk?.place);
  const { withTrust, dialog } = useTrustFirst(project);
  const write = (words: string) => setText(textKey, words);
  const isDone = () => {
    // What the user wrote meanwhile was not sent, and stays.
    if (usePlanning.getState().texts[textKey] === text) write("");
    setChosen(null);
    setAsCard(null);
  };
  const goTo = (view: WalkView, isStill: boolean) => {
    if (inTalk) inTalk.onBegun(view, isStill);
    else if (isStill) void navigate(requestPath(view));
  };
  const plan = (request: string) =>
    withTrust(() => {
      const isStill = markPage();
      planWalk.mutate(request, {
        onSuccess: (view) => {
          sizeRequest.mutate(request);
          // The plan keeps the words of its project until it is sized.
          if (textKey !== project.id) isDone();
          goTo(view, isStill());
        },
      });
    });
  const start = (words: string) =>
    withTrust(() => {
      const isStill = markPage();
      talk.mutate(words, {
        onSuccess: (view) => {
          isDone();
          goTo(view, isStill());
        },
      });
    });
  const found = intentOf(text);
  const intent: Intent = mode === "talk" ? "talk" : instead === text || mode === "answer" || (!found.isSure && asCard !== found.intent) ? "work" : found.intent;
  /** What the words can mean too. It stands small beside the way that always works. */
  const shortcut = intent === "work" && mode !== "answer" && found.intent !== "work" ? found.intent : null;
  const lead = !open && projects.length > 1 && (
    <Select aria-label="Project" look="plain" icon="folder" className="w-auto! max-w-56" value={project.id} onChange={(id) => (onSent?.(), setChosen(id))} options={projects.map((p) => ({ value: p.id, label: p.name }))} />
  );
  return (
    <RequestBox
      project={project}
      text={text}
      onChange={write}
      readOnly={running}
      isInTalk={isCompact}
      inputRef={inputRef}
      title={open ? undefined : "What do you want to do?"}
      lead={lead}
      tools={
        <>
          <Plus project={project} text={text} onChange={write} />
          <Earlier workspaceId={workspaceId} onChoose={write} />
          <Select aria-label="How it works" look="plain" className="ml-auto w-auto!" value={mode} onChange={(to) => (onSent?.(), setMode(to))} options={modes} />
        </>
      }
      // What needs no work of Claude Code needs none of these either.
      chips={(intent === "work" || intent === "plan") && <Chips projectId={project.id} related={related} />}
    >
      {running && (
        <span className="flex min-w-0 flex-1 basis-full flex-wrap items-center gap-2 text-fg2">
          <StatusLabel status="in_progress">A request is being planned</StatusLabel>
          <LinkButton to={`/p/${project.id}/plan`}>See how it goes</LinkButton>
        </span>
      )}
      {!running && intent !== "work" && (
        <MeantCard
          project={project}
          meant={{ ...found, words: mode === "talk" ? text.trim() : found.words, intent }}
          disabled={talk.isPending}
          onPlan={plan}
          onTalk={start}
          onInstead={() => (onSent?.(), setAsCard(null), found.isSure && setInstead(text), mode === "talk" && setMode("go"))}
          onDone={isDone}
        />
      )}
      {!running && shortcut && (
        <p className="flex min-w-0 basis-full flex-wrap items-center gap-2 text-fg2">
          Or without Claude Code reading it first:
          <Button variant="quiet" onClick={() => (onSent?.(), setAsCard(shortcut))}>{shortcuts[shortcut](found.task)}</Button>
        </p>
      )}
      {!running && intent === "work" && (
        <Ways
          key={project.id}
          project={project}
          text={text}
          mode={mode}
          related={related}
          about={inTalk?.about}
          place={inTalk?.place}
          // First it must be known which project they are about. With another way to do it the user chooses.
          sendNow={isRead && isNameRead && !shortcut ? sendNow : null}
          onSent={onSent}
          onBegun={goTo}
          planLabel="Plan it"
          planNote={draft && !draft.approved_at ? "A plan replaces the request you are planning. Its documents stay." : undefined}
          disabled={running}
          onPlan={plan}
          onText={write}
          onStarted={textKey === project.id ? undefined : isDone}
        />
      )}
      {(talk.error ?? planWalk.error) && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(talk.error ?? planWalk.error)}</p>}
      {dialog}
    </RequestBox>
  );
}
