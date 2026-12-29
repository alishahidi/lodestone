import { useState, type Ref } from "react";
import { useNavigate } from "react-router";
import type { Project } from "@/bindings";
import { LinkButton } from "@/components/Button";
import { Select } from "@/components/Select";
import { StatusLabel } from "@/components/Status";
import { errorMessage } from "@/lib/errors";
import { intentOf, type Intent } from "@/lib/intent";
import { useRelated, useStartTalk } from "@/queries/box";
import { usePlanDraft, usePlanningRun, useSizeRequest } from "@/queries/hooks";
import { useBox, type Mode } from "@/stores/box";
import { usePlanning } from "@/stores/planning";
import { RequestBox } from "../project/RequestBox";
import { useTrustFirst } from "../project/plan/useTrustFirst";
import { Ways } from "../project/Ways";
import { Chips } from "./Chips";
import { MeantCard } from "./MeantCard";
import { Plus } from "./Plus";

const modes: { value: Mode; label: string }[] = [
  { value: "ask", label: "Ask first" },
  { value: "go", label: "Just do it" },
  { value: "answer", label: "Only answer" },
  { value: "talk", label: "Just talk" },
];

/**
 * The one box for every message, the same on Home and in a project. Without an `open` project, the words, the user or the last work say
 * which one is meant. The words are kept under `textKey` until something is made of them.
 */
export function OneBox({ projects, open, workspaceId, textKey, inputRef }: {
  /** The one that was worked on last stands first. */
  projects: [Project, ...Project[]];
  open: Project | null;
  workspaceId: string;
  textKey: string;
  inputRef?: Ref<HTMLTextAreaElement>;
}) {
  const navigate = useNavigate();
  const text = usePlanning((s) => s.texts[textKey] ?? "");
  const setText = usePlanning((s) => s.setText);
  const mode = useBox((s) => s.mode);
  const setMode = useBox((s) => s.setMode);
  const [chosen, setChosen] = useState<string | null>(null);
  /** Words that the user wants Claude Code to read, although their sort is known. */
  const [instead, setInstead] = useState<string | null>(null);
  const related = useRelated(workspaceId, open?.id ?? chosen, text);
  const project = open ?? projects.find((p) => p.id === (chosen ?? related?.project?.id)) ?? projects[0];
  const sizeRequest = useSizeRequest(project.id);
  const running = usePlanningRun(project.id)?.status === "pending";
  const draft = usePlanDraft(project.id).data;
  const talk = useStartTalk(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const write = (words: string) => setText(textKey, words);
  const isDone = () => {
    write("");
    setChosen(null);
  };
  const plan = (request: string) => {
    sizeRequest.mutate(request);
    if (textKey !== project.id) isDone();
    void navigate(`/p/${project.id}/plan`, { state: { sizing: true } });
  };
  const start = (words: string) =>
    withTrust(() =>
      talk.mutate(words, {
        onSuccess: ({ walk }) => {
          isDone();
          void navigate(`/p/${walk.project_id}/request/${walk.id}`, { state: { ask: words } });
        },
      }),
    );
  const found = intentOf(text);
  const intent: Intent = mode === "talk" ? "talk" : instead === text || mode === "answer" ? "work" : found.intent;
  const lead = !open && projects.length > 1 && (
    <Select aria-label="Project" look="plain" icon="folder" className="w-auto! max-w-56" value={project.id} onChange={setChosen} options={projects.map((p) => ({ value: p.id, label: p.name }))} />
  );
  return (
    <RequestBox
      project={project}
      text={text}
      onChange={write}
      readOnly={running}
      inputRef={inputRef}
      title={open ? undefined : "What do you want to do?"}
      lead={lead}
      tools={
        <>
          <Plus project={project} text={text} onChange={write} />
          <Select aria-label="How it works" look="plain" className="ml-auto w-auto!" value={mode} onChange={setMode} options={modes} />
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
          onInstead={() => (setInstead(text), mode === "talk" && setMode("ask"))}
          onDone={isDone}
        />
      )}
      {!running && intent === "work" && (
        <Ways
          key={project.id}
          project={project}
          text={text}
          mode={mode}
          related={related}
          planLabel="Plan it"
          planNote={draft && !draft.approved_at ? "A plan replaces the request you are planning. Its documents stay." : undefined}
          disabled={running}
          onPlan={plan}
          onText={write}
          onStarted={textKey === project.id ? undefined : isDone}
        />
      )}
      {talk.error && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(talk.error)}</p>}
      {dialog}
    </RequestBox>
  );
}
