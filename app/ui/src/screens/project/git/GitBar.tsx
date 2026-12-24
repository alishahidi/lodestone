import { useState } from "react";
import type { GitNow, Project } from "@/bindings";
import { DecideButton, LinkButton } from "@/components/Button";
import { Icon } from "@/components/Icon";
import { OutLink } from "@/components/OutLink";
import { SureButton } from "@/components/SureButton";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useGet, useGitNow, useMergeBranch, useMergeDraft, usePush, useTarget } from "@/queries/git";
import { PullDialog } from "../branches/PullDialog";
import { useTrustFirst } from "../plan/useTrustFirst";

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
    </>
  );
}

function Target({ project, now }: { project: Project; now: GitNow }) {
  const choose = useTarget(project.id);
  const { branch, target } = now;
  if (!branch) return null;
  if (now.is_shared) return <span className="text-fg2">shared by the team</span>;
  const all = [...new Set([...(target ? [target.value] : []), ...now.targets])];
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
      goes into
      <select
        className="sel w-auto! max-w-60"
        aria-label={`Target of ${branch}`}
        title={target ? `From: ${target.why}` : undefined}
        value={target?.value ?? ""}
        disabled={choose.isPending}
        onChange={(e) => choose.mutate({ name: branch, target: e.target.value })}
      >
        {!target && <option value="">choose a branch</option>}
        {all.map((t) => (
          <option key={t}>{t}</option>
        ))}
      </select>
      {target && <span className="text-xs" title={`From: ${now.finish.why}`}>{now.finish.value === "pull_request" ? "by pull request" : now.finish.value === "merge" ? "by merge" : ""}</span>}
      {choose.isError && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(choose.error)}</span>}
    </span>
  );
}

/** The one step that fits next. */
function Next({ project, now, isCode }: { project: Project; now: GitNow; isCode: boolean }) {
  const push = usePush(project.id);
  const merge = useMergeBranch(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const get = useGet(project.id);
  const isMerging = Boolean(useMergeDraft(project.id).data);
  const [isAsking, setAsking] = useState(false);
  const { branch, target } = now;
  const error = push.error ?? merge.error ?? get.error;
  const pushIt = (name: string) => withTrust(() => push.mutate(name));
  // Some files are never committed. So what fits for the commits stands beside the look at the changes.
  const isLook = now.next === "look";
  const hasStep = ["push", "pull_request", "merge", "push_target"].includes(now.beside);
  const kind = isLook ? now.beside : now.next;
  const variant = isLook && !isCode ? "default" : "primary";
  const look = () => {
    if (!isLook) return null;
    if (!isCode) return <LinkButton variant="primary" to={`/p/${project.id}/code`}>Look at the code</LinkButton>;
    return hasStep ? null : <span className="text-fg2">Look at it, then commit below</span>;
  };
  const step = () => {
    if (isLook && !hasStep) return null;
    if (now.next === "end_it") return <span className="text-human">Git is in the middle of {now.middle}. End it in your editor or terminal.</span>;
    if (!branch) return <span className="text-human">No branch is checked out in your folder</span>;
    // They have to be here before anything can be pushed.
    if (kind === "push" && now.incoming > 0) return null;
    if (kind === "push" && now.is_shared) return <SureButton variant={variant} sure={`Push ${branch} now`} busy={push.isPending} onConfirm={() => pushIt(branch)}>{push.isPending ? "Pushing" : `Push ${branch}`}</SureButton>;
    if (kind === "push") return <DecideButton variant={variant} busy={push.isPending} onDecide={() => pushIt(branch)}>{push.isPending ? "Pushing" : "Push"}</DecideButton>;
    if (kind === "choose_target") return <span className="text-fg2">Choose where this branch goes</span>;
    if (!target) return <span className="text-fg2">Nothing to do in git</span>;
    if (kind === "pull_request") return <DecideButton variant={variant} onDecide={() => withTrust(() => setAsking(true))}>{`Create pull request into ${target.value}`}</DecideButton>;
    if (kind === "merge") return <SureButton variant={variant} sure="Merge it now" busy={merge.isPending} onConfirm={() => merge.mutate({ name: branch, into: target.value })}>{merge.isPending ? "Merging" : `Merge into ${target.value}`}</SureButton>;
    if (kind === "push_target") return <SureButton variant={variant} sure={`Push ${target.value} now`} busy={push.isPending} onConfirm={() => pushIt(target.value)}>{push.isPending ? "Pushing" : `Push ${target.value}`}</SureButton>;
    return <span className="text-fg2">Nothing to do in git</span>;
  };
  /** The other way, for the times when the user works differently than usual. */
  const other = () => {
    if (!branch || !target) return null;
    if (kind === "merge" && now.remote && now.unpushed > 0 && now.incoming === 0)
      return <DecideButton variant="quiet" busy={push.isPending} onDecide={() => pushIt(branch)}>Only push</DecideButton>;
    if (kind === "pull_request")
      return <SureButton variant="quiet" sure={`Merge into ${target.value} now`} busy={merge.isPending} onConfirm={() => merge.mutate({ name: branch, into: target.value })}>Merge without one</SureButton>;
    return null;
  };
  /** What others did: on the remote, and in the branch that this one goes into. */
  const news = () => {
    if (!branch || now.middle) return null;
    const from = (name: string | null) => withTrust(() => get.mutate(name));
    const word = now.incoming > 0 ? `Get ${plural(now.incoming, "commit")}` : "Pull";
    return (
      <>
        {now.remote && (now.incoming > 0 || isCode) && (
          <DecideButton variant={now.incoming > 0 ? "default" : "quiet"} title={`Brings what is new on ${now.remote} into ${branch}`} busy={get.isPending} onDecide={() => from(null)}>{get.isPending ? "Getting" : word}</DecideButton>
        )}
        {isCode && target && target.value !== branch && (
          <DecideButton variant="quiet" title={`Brings what is new in ${target.value} into ${branch}`} busy={get.isPending} onDecide={() => from(target.value)}>{`Bring in ${target.value}`}</DecideButton>
        )}
      </>
    );
  };
  if (isMerging) {
    return isCode ? <span className="ml-auto text-human">Decide the merge below</span> : <LinkButton className="ml-auto" variant="primary" to={`/p/${project.id}/code`}>A merge waits for you</LinkButton>;
  }
  return (
    <>
      <span className="ml-auto flex min-w-0 flex-wrap items-center gap-2">
        {news()}
        {other()}
        {step()}
        {look()}
      </span>
      {error && <p role="alert" className="min-w-0 basis-full text-failed wrap-anywhere">{errorMessage(error)}</p>}
      {dialog}
      {isAsking && branch && target && <PullDialog projectId={project.id} name={branch} base={target.value} targets={now.targets} onClose={() => setAsking(false)} />}
    </>
  );
}

/** Where the user is in git, on every tab of a project: branch, target, what waits, and the next step. */
export function GitBar({ project, isCode }: { project: Project; isCode: boolean }) {
  const git = useGitNow(project.id);
  const now = git.data;
  if (!now) return git.isError ? <p className="text-fg2 wrap-anywhere">Lodestone cannot see git here. {errorMessage(git.error)}</p> : <div className="h-12.5" />;
  return (
    <section aria-label="Git" className="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-line2 bg-raise px-3 py-2">
      <span className="flex min-w-0 items-center gap-2 text-base font-bold">
        <Icon name="git" />
        <span dir="ltr" className="min-w-0 wrap-anywhere">{now.branch ?? "no branch"}</span>
      </span>
      <Target project={project} now={now} />
      <Standing now={now} />
      {now.pr_url && <span className="text-fg2">pull request {now.pr_state}: <OutLink href={now.pr_url}>open it</OutLink></span>}
      <Next project={project} now={now} isCode={isCode} />
    </section>
  );
}
