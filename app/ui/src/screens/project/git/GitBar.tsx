import { useState, type ReactNode } from "react";
import type { GitNow, Project } from "@/bindings";
import { Button, DecideButton, LinkButton } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Skeleton } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { More, type MenuItem } from "@/components/Menu";
import { OutLink } from "@/components/OutLink";
import { SureButton } from "@/components/SureButton";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useLate } from "@/lib/useLate";
import { useGet, useGitNow, useMergeBranch, useMergeDraft, usePush } from "@/queries/git";
import { PullDialog } from "../branches/PullDialog";
import { useTrustFirst } from "../plan/useTrustFirst";
import { useCode } from "@/stores/code";
import { MESSAGE_ID } from "../../code/Commit";
import { MergeDialog } from "./MergeDialog";
import { MoveDialog } from "./MoveDialog";
import { MERGE_ID } from "./MergeToDecide";
import { TargetSelect } from "./TargetSelect";

/** Something that waits is told in the colour of what waits. The words say it too. */
function Told({ waits, children }: { waits?: boolean; children: string }) {
  return <span className={cn("whitespace-nowrap", waits ? "text-human" : "text-fg2")}>{children}</span>;
}

/** What is not committed, not pushed, and how the branch stands to others. */
function Standing({ now }: { now: GitNow }) {
  return (
    <>
      {now.changed > 0 ? <Told waits>{`${plural(now.changed, "file")} not committed`}</Told> : <Told>everything committed</Told>}
      {!now.remote ? <Told>no remote</Told> : now.unpushed > 0 ? <Told waits>{`${plural(now.unpushed, "commit")} not pushed`}</Told> : <Told>everything pushed</Told>}
      {now.incoming > 0 && <Told waits>{`${plural(now.incoming, "commit")} on ${now.remote} not here`}</Told>}
      {now.target && now.behind ? <Told>{`${now.behind} behind ${now.target.value}`}</Told> : null}
      {now.pr_url && (
        <span className="text-fg2">
          pull request {now.pr_state}: <OutLink href={now.pr_url}>open it</OutLink>
        </span>
      )}
    </>
  );
}

const finishText = { pull_request: "by pull request", merge: "by merge", keep: "" };

/** Where the branch goes when it is finished. */
function Goes({ project, now }: { project: Project; now: GitNow }) {
  if (!now.branch) return null;
  if (now.is_shared) return <span className="text-fg2">shared by the team</span>;
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
      <span className="whitespace-nowrap">goes into</span>
      <TargetSelect project={project} now={now} />
      {now.target && (
        <span className="text-xs whitespace-nowrap" title={`From: ${now.finish.why}`}>
          {finishText[now.finish.value]}
        </span>
      )}
    </span>
  );
}

/** Something that git can do now. */
interface Step {
  word: string;
  /** What it does, for the menu. */
  note: string;
  /** What the second click says, for what others would see at once. */
  sure?: string;
  isBusy: boolean;
  run: () => void;
}

/** What git can do with this branch: the step that fits next, and the others. */
function useSteps(project: Project, now: GitNow, isCode: boolean, onPull: () => void) {
  const push = usePush(project.id);
  const merge = useMergeBranch(project.id);
  const get = useGet(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const { branch, target, remote } = now;
  const steps: Step[] = [];
  let next: Step | undefined;
  let bring: Step | undefined;
  if (branch && !now.middle) {
    const into = target?.value;
    // Some files are never committed. So what fits for the commits counts beside the look at the changes.
    const kind = now.next === "look" ? now.beside : now.next;
    const pushes = (name: string, isShared: boolean): Step => ({
      word: isShared ? `Push ${name}` : "Push",
      note: `Sends its commits to ${remote ?? "the remote"}`,
      sure: isShared ? `Push ${name} now` : undefined,
      isBusy: push.isPending,
      run: () => withTrust(() => push.mutate(name)),
    });
    const merges = (word: string, sure: string): Step => ({
      word,
      note: `Into ${into}, on this computer. You can undo it.`,
      sure,
      isBusy: merge.isPending,
      run: () => into && merge.mutate({ name: branch, into }),
    });
    const gets = (word: string, note: string, from: string | null): Step => ({ word, note, isBusy: get.isPending, run: () => withTrust(() => get.mutate(from)) });
    const pull = remote ? gets(now.incoming > 0 ? `Get ${plural(now.incoming, "commit")}` : "Pull", `Brings what is new on ${remote} into ${branch}`, null) : undefined;

    if (kind === "push") {
      // What others pushed has to be here before anything can be pushed.
      next = now.incoming > 0 ? pull : pushes(branch, now.is_shared);
    } else if (kind === "pull_request" && into) {
      next = { word: `Create pull request into ${into}`, note: "You see its words first", isBusy: false, run: () => withTrust(onPull) };
      steps.push(merges("Merge without a pull request", `Merge into ${into} now`));
    } else if (kind === "merge" && into) {
      next = merges(`Merge into ${into}`, "Merge it now");
      if (remote && now.unpushed > 0 && now.incoming === 0) steps.push({ ...pushes(branch, false), word: "Only push" });
    } else if (kind === "push_target" && into) next = pushes(into, true);
    if (pull && next !== pull && (now.incoming > 0 || isCode)) steps.push(pull);
    if (into && into !== branch) {
      const step = gets(`Bring in ${into}`, `Brings what is new in ${into} into ${branch}`, into);
      // Seen at once when there is something to bring.
      if (now.behind) bring = step;
      else steps.push(step);
    }
  }
  return { next, bring, others: steps, isBusy: push.isPending || merge.isPending || get.isPending, error: push.error ?? merge.error ?? get.error, dialog };
}

function StepButton({ step }: { step: Step }) {
  if (step.sure) return <SureButton variant="primary" sure={step.sure} busy={step.isBusy} onConfirm={step.run}>{step.word}</SureButton>;
  return <DecideButton variant="primary" busy={step.isBusy} onDecide={step.run}>{step.word}</DecideButton>;
}

/** Asks before a step from the menu that others would see at once: a menu has no second click. */
function AskFirst({ step, onClose }: { step: Step; onClose: () => void }) {
  return (
    <Dialog
      open
      careful
      onOpenChange={(open) => !open && onClose()}
      title={`${step.word}?`}
      description={`${step.note.replace(/\.$/, "")}.`}
      footer={
        <>
          <Button variant="quiet" onClick={onClose}>Cancel</Button>
          <Button variant="primary" onClick={() => (onClose(), step.run())}>{step.sure}</Button>
        </>
      }
    />
  );
}

const goTo = (id: string) => () => {
  const el = document.getElementById(id);
  el?.scrollIntoView({ block: "center" });
  el?.focus({ preventScroll: true });
};

/** One main button, and a menu with the others. */
function Next({ project, now, isCode, isFlat }: { project: Project; now: GitNow; isCode: boolean; isFlat: boolean }) {
  const isMerging = Boolean(useMergeDraft(project.id).data);
  const [isPulling, setPulling] = useState(false);
  const [asked, setAsked] = useState<Step | null>(null);
  const [isAny, setAny] = useState(false);
  const [isMoving, setMoving] = useState(false);
  const { next, bring, others, isBusy, error, dialog } = useSteps(project, now, isCode, () => setPulling(true));
  const code = `/p/${project.id}/code`;
  const isLook = now.next === "look";
  // On the tab with the code, the look at it is there already.
  const inMenu = isMerging ? [] : isLook && next && !isCode ? [next, ...others] : others;
  const items = inMenu.map((step): MenuItem => ({ label: step.word, note: step.note, onSelect: () => (step.sure ? setAsked(step) : step.run()) }));
  if (!isMerging && !now.middle && now.branch) items.push({ label: "Move to another branch…", note: now.changed > 0 ? "What is not committed comes along" : "A new one, or one that is there", onSelect: () => setMoving(true) });
  if (!isMerging && !now.middle) items.push({ label: "Merge branches…", note: "Any branch into any other one", onSelect: () => setAny(true) });
  const main = (): ReactNode => {
    // What only leads somewhere is no main button: the open tab has its own.
    if (isMerging) return isCode ? <Button onClick={() => (useCode.getState().change(project.id, () => ({ at: null })), requestAnimationFrame(goTo(MERGE_ID)))}>Go to the merge</Button> : <LinkButton variant="primary" to={code}>A merge waits for you</LinkButton>;
    if (now.next === "end_it") return <span className="text-human">Git is in the middle of {now.middle}. End it in your editor or terminal.</span>;
    if (isLook && !isCode) return <LinkButton to={code}>Look at the code</LinkButton>;
    if (!now.branch) return <span className="text-human">No branch is checked out in your folder</span>;
    if (next) return <StepButton key={next.word} step={next} />;
    // Beside the files the box for the message is in sight.
    if (isLook && isFlat) return null;
    if (isLook) return <Button onClick={goTo(MESSAGE_ID)}>Write the commit message</Button>;
    // The list of branches beside it says what is missing.
    return now.next === "choose_target" ? null : <span className="text-fg2">Nothing to do in git</span>;
  };
  return (
    <>
      <span className="row-span-2 flex min-w-0 flex-wrap items-center justify-end gap-2 max-[1000px]:row-span-1 max-[1000px]:justify-start">
        {bring && !isMerging && (
          <DecideButton className="max-w-50" title={bring.note} busy={bring.isBusy} onDecide={bring.run}>
            <span dir="ltr" className="min-w-0 truncate">{bring.word}</span>
          </DecideButton>
        )}
        {main()}
        <More of="git" items={items} busy={isBusy} />
      </span>
      {error && <p role="alert" className="col-span-full min-w-0 text-failed wrap-anywhere">{errorMessage(error)}</p>}
      {dialog}
      {isAny && <MergeDialog project={project} onClose={() => setAny(false)} />}
      {isMoving && <MoveDialog projects={[project]} onClose={() => setMoving(false)} />}
      {asked && <AskFirst step={asked} onClose={() => setAsked(null)} />}
      {isPulling && now.branch && now.target && <PullDialog projectId={project.id} name={now.branch} base={now.target.value} targets={now.targets} onClose={() => setPulling(false)} />}
    </>
  );
}

const frame = "grid min-h-[70px] min-w-0 grid-cols-[minmax(0,1fr)_auto] content-center items-center gap-x-4 gap-y-1 rounded-md border border-line2 bg-raise px-3 py-2 max-[1000px]:grid-cols-1";

/** The place of the line while git is read, so that the tabs below it stay where they are. */
export function GitBarShape() {
  const isLate = useLate();
  return (
    <div className={cn(frame, "transition-opacity", !isLate && "opacity-0")} aria-hidden>
      <span className="flex h-8 items-center gap-2"><Skeleton width="16px" height={16} /><Skeleton width="104px" height={16} /><Skeleton width="150px" height={30} /></span>
      <span className="row-span-2 flex gap-2 max-[1000px]:hidden"><Skeleton width="136px" height={32} /><Skeleton width="32px" height={32} /></span>
      <span className="pl-6"><Skeleton width="280px" /></span>
    </div>
  );
}

/** Where the user is in git, on every tab of a project: branch, target, what waits, and the next step. Always two lines. */
export function GitBar({ project, isCode, isFlat = false }: { project: Project; isCode: boolean; /** One line without a frame, below the title of a place. */ isFlat?: boolean }) {
  const git = useGitNow(project.id);
  const now = git.data;
  if (!now) return git.isError ? <p className={cn("text-fg2 wrap-anywhere", isFlat ? "gitline" : "rounded-md border border-line p-3")}>Lodestone cannot see git here. {errorMessage(git.error)}</p> : isFlat ? <div className="gitline" /> : <GitBarShape />;
  return (
    <section aria-label="Git" className={isFlat ? "gitline" : frame}>
      <span className="flex min-h-8 min-w-0 items-center gap-2 max-[1000px]:flex-wrap">
        <span className="flex min-w-0 items-center gap-2 text-base font-bold">
          <Icon name="git" />
          <span dir="ltr" className="min-w-0 truncate">{now.branch ?? "no branch"}</span>
        </span>
        <Goes project={project} now={now} />
      </span>
      <Next project={project} now={now} isCode={isCode} isFlat={isFlat} />
      <span className="flex min-w-0 flex-wrap items-center gap-x-4 pl-6 text-xs">
        <Standing now={now} />
      </span>
    </section>
  );
}
