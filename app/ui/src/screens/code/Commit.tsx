import { useState, type FormEvent } from "react";
import type { GitLook, Project } from "@/bindings";
import { Button, LinkButton } from "@/components/Button";
import { Field, Textarea } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { SureButton } from "@/components/SureButton";
import { Working } from "@/components/Working";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { useCommit, useCommitWords, useUndoCommit, useUndoMerge } from "@/queries/git";
import { useBreaks } from "@/queries/links";
import { useKeptText } from "@/stores/planning";
import { MoveDialog } from "../project/git/MoveDialog";
import { useTrustFirst } from "../project/plan/useTrustFirst";

/** By this the line with the branch finds the box for the message. */
export const MESSAGE_ID = "commit-message";

/** The last commit can come back as long as nobody else has it. */
export function Undo({ project, commit, subject }: { project: Project; commit: string; subject?: string }) {
  const undo = useUndoCommit(project.id);
  return (
    <p className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
      <Icon name="commit" />
      <span className="min-w-0 wrap-anywhere">Last commit: <bdi>{subject}</bdi>. It is not pushed.</span>
      <SureButton variant="default" sure="Take it back, keep the changes" busy={undo.isPending} onConfirm={() => undo.mutate(commit)}>
        Undo the commit
      </SureButton>
      {undo.isError && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(undo.error)}</span>}
    </p>
  );
}

/** The same for a merge that Lodestone made. */
export function UndoMerge({ project, commit, subject }: { project: Project; commit: string; subject?: string }) {
  const undo = useUndoMerge(project.id);
  return (
    <p className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
      <Icon name="commit" />
      <span className="min-w-0 wrap-anywhere">Last merge: <bdi>{subject}</bdi>. It is not pushed.</span>
      <SureButton variant="default" sure="Go back to before the merge" busy={undo.isPending} onConfirm={() => undo.mutate({ commit })}>
        Undo the merge
      </SureButton>
      {undo.isError && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(undo.error)}</span>}
    </p>
  );
}

/** So many are said here; the page Links has them all. */
const SHOWN = 3;

/** Says what the files break in a linked project. It warns, and forbids nothing. */
function Breaks({ project, stamp }: { project: Project; stamp: string }) {
  const { data } = useBreaks(project, stamp);
  const [first] = data ?? [];
  if (!data || !first) return null;
  return (
    <section aria-label="Linked projects" className="flex min-w-0 flex-col items-start gap-1 text-human">
      <b>A linked project does not fit any more</b>
      {data.slice(0, SHOWN).map(({ link_id, call }) => <span key={`${link_id} ${call.name}`} dir="auto" className="wrap-anywhere">{`${call.words} ${call.place}`}</span>)}
      {data.length > SHOWN && <span>{`And ${data.length - SHOWN} more.`}</span>}
      <LinkButton to={`/w/${project.workspace_id}/links?link=${first.link_id}`}>Look at it</LinkButton>
    </section>
  );
}

/** Says what the user ticked, while it can still be left out. */
function Secrets({ paths }: { paths: string[] }) {
  if (paths.length === 0) return null;
  const shown = paths.slice(0, SHOWN);
  if (paths.length > SHOWN) shown.push(`${paths.length - SHOWN} more`);
  const names = [shown.slice(0, -1).join(", "), shown.at(-1)].filter(Boolean).join(" and ");
  return (
    <p role="status" className="flex min-w-0 items-start gap-2 text-human">
      <Icon name="alert" className="mt-0.5 shrink-0" />
      <span className="min-w-0 wrap-anywhere">{`${names} may hold secrets. After a push nobody can take ${paths.length === 1 ? "it" : "them"} back.`}</span>
    </p>
  );
}

/** `secrets` are those of `paths` that are new and may hold secrets. */
export function CommitForm({ project, look, paths, secrets, shared, onCommitted }: { project: Project; look: GitLook; paths: string[]; secrets: string[]; shared: string | null; onCommitted: () => void }) {
  const commit = useCommit(project.id);
  const ask = useCommitWords(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const [message, setMessage] = useKeptText(project.id, "commit message");
  const [isMoving, setMoving] = useState(false);
  const out = look.files.filter((f) => f.may_hold_secrets && !paths.includes(f.path)).length;
  const why = paths.length === 0 ? "Choose a file above" : message.trim() ? null : "Write a message first";
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!why && !commit.isPending) withTrust(() => commit.mutate({ paths, message, stamp: look.stamp, knownSecrets: secrets }, { onSuccess: () => (setMessage(""), onCommitted()) }));
  };
  return (
    <form className="flex min-w-0 flex-col gap-2" onSubmit={submit}>
      <Breaks project={project} stamp={look.stamp} />
      <Field label="Message" hint={look.style[0] ? `Your last commit: ${look.style[0]}` : undefined}>
        {({ id, describedBy }) => <span id={MESSAGE_ID} tabIndex={-1} onFocus={(e) => e.target === e.currentTarget && e.currentTarget.querySelector("textarea")?.focus()}><Textarea id={id} aria-describedby={describedBy} rows={2} value={message} onChange={(e) => setMessage(e.target.value)} /></span>}
      </Field>
      <Secrets paths={secrets} />
      {out > 0 && <p className="text-xs text-fg2">{`${plural(out, "new file")} that may hold secrets ${out === 1 ? "stays" : "stay"} out.`}</p>}
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <Button variant="primary" type="submit" busy={commit.isPending} aria-disabled={Boolean(why)} title={why ?? undefined}>{`Commit ${plural(paths.length, "file")}`}</Button>
        <Button
          busy={ask.isPending} aria-disabled={paths.length === 0}
          title="It reads the change and uses a few tokens."
          onClick={() => paths.length > 0 && ask.mutate(paths, { onSuccess: (w) => setMessage([w.title, w.text].filter(Boolean).join("\n\n")) })}
        >
          Write it for me
        </Button>
        {why && !ask.isPending && <span className="text-xs text-fg2">{why}</span>}
        <Working of={ask}>reads the change</Working>
        {shared && (
          <span className="flex min-w-0 flex-wrap items-center gap-2 text-human">
            This goes right onto {shared}, which the team shares.
            <Button onClick={() => setMoving(true)}>Move to another branch</Button>
          </span>
        )}
      </div>
      {isMoving && <MoveDialog projects={[project]} about={message} onClose={() => setMoving(false)} />}
      {commit.isError && <p role="alert" className="whitespace-pre-line text-failed wrap-anywhere">{errorMessage(commit.error)}</p>}
      {ask.isError && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(ask.error)}</p>}
      {dialog}
    </form>
  );
}
