import { useMemo, useState, type FormEvent } from "react";
import type { ChangedFile, GitLook, Project } from "@/bindings";
import { Button } from "@/components/Button";
import { EmptyState, ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Textarea } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { SureButton } from "@/components/SureButton";
import { Working } from "@/components/Working";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { filesOf } from "@/lib/patch";
import { useCommit, useCommitWords, useGitLook, useGitNow, useMergeDraft, useUndoCommit, useUndoMerge } from "@/queries/git";
import { useTrustFirst } from "../plan/useTrustFirst";
import { FileChange } from "../task/Changes";
import { MergeToDecide } from "./MergeToDecide";
import { MoveDialog } from "./MoveDialog";
import { useKeptText } from "@/stores/planning";

/** By this the line with the branch finds the box for the message. */
export const MESSAGE_ID = "commit-message";

const kindOf = (f: ChangedFile) => (f.is_repository ? "a repository of its own" : f.is_new ? "new" : f.is_deleted ? "deleted" : "changed");

/** The last commit can come back as long as nobody else has it. */
function Undo({ project, commit, subject }: { project: Project; commit: string; subject?: string }) {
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
function UndoMerge({ project, commit, subject }: { project: Project; commit: string; subject?: string }) {
  const undo = useUndoMerge(project.id);
  return (
    <p className="flex min-w-0 flex-wrap items-center gap-2 text-fg2">
      <Icon name="commit" />
      <span className="min-w-0 wrap-anywhere">Last merge: <bdi>{subject}</bdi>. It is not pushed.</span>
      <SureButton variant="default" sure="Go back to before the merge" busy={undo.isPending} onConfirm={() => undo.mutate(commit)}>
        Undo the merge
      </SureButton>
      {undo.isError && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(undo.error)}</span>}
    </p>
  );
}

function CommitForm({ project, look, paths, shared }: { project: Project; look: GitLook; paths: string[]; shared: string | null }) {
  const commit = useCommit(project.id);
  const ask = useCommitWords(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const [message, setMessage] = useKeptText(project.id, "commit message");
  const [isMoving, setMoving] = useState(false);
  const why = paths.length === 0 ? "Choose a file below" : message.trim() ? null : "Write a message first";
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!why && !commit.isPending) withTrust(() => commit.mutate({ paths, message, stamp: look.stamp }, { onSuccess: () => setMessage("") }));
  };
  return (
    <form className="flex min-w-0 flex-col gap-2" onSubmit={submit}>
      <Field label="Message" hint={look.style[0] ? `Your last commit: ${look.style[0]}` : undefined}>
        {({ id, describedBy }) => <span id={MESSAGE_ID} tabIndex={-1} onFocus={(e) => e.target === e.currentTarget && e.currentTarget.querySelector("textarea")?.focus()}><Textarea id={id} aria-describedby={describedBy} rows={2} value={message} onChange={(e) => setMessage(e.target.value)} /></span>}
      </Field>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <Button variant="primary" type="submit" busy={commit.isPending} aria-disabled={Boolean(why)} title={why ?? undefined}>{`Commit ${plural(paths.length, "file")}`}</Button>
        <Button
          busy={ask.isPending} aria-disabled={paths.length === 0}
          title="It reads the change and uses a few tokens."
          onClick={() => paths.length > 0 && ask.mutate(paths, { onSuccess: (w) => setMessage([w.title, w.text].filter(Boolean).join("\n\n")) })}
        >
          Let Claude Code write it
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

/** What is not committed in the user's own folder: look at it, choose, and commit. */
export function Code({ project }: { project: Project }) {
  const query = useGitLook(project.id);
  const now = useGitNow(project.id).data;
  const merge = useMergeDraft(project.id);
  const [left, setLeft] = useState<string[]>([]);
  const [chosen, setChosen] = useState<string>();
  const look = query.data;
  const patches = useMemo(() => filesOf(look?.patch ?? ""), [look?.patch]);
  if (query.isError && !look) return <ErrorState title="Could not read your changes" error={query.error} onRetry={() => void query.refetch()} />;
  if (!look) return <LoadingState as="form" label="Reading your changes" rows={6} />;
  const undo = now?.undoable_merge ? (
    <UndoMerge project={project} commit={now.undoable_merge} subject={look.style[0]} />
  ) : now?.undoable ? (
    <Undo project={project} commit={now.undoable} subject={look.style[0]} />
  ) : null;
  const waiting = merge.isError ? <ErrorState title="Could not read the merge" error={merge.error} onRetry={() => void merge.refetch()} /> : merge.data && <MergeToDecide key={merge.data.ours + merge.data.theirs} project={project} draft={merge.data} />;
  if (look.files.length === 0) return <div className="flex min-w-0 flex-col gap-4">{waiting}<EmptyState text="Everything is committed. Changes in your folder show here." />{undo}</div>;
  const open = look.files.find((f) => f.path === chosen) ?? look.files[0]!;
  const patch = patches.find((p) => p.path === open.path);
  const isTicked = (f: ChangedFile) => !f.is_repository && !left.includes(f.path);
  const tick = (path: string, on: boolean) => setLeft(on ? left.filter((p) => p !== path) : [...left, path]);
  return (
    <div className="flex min-w-0 flex-col gap-4">
      {waiting}
      <h2 className="sr-only">What is not committed</h2>
      <CommitForm project={project} look={look} paths={look.files.filter(isTicked).map((f) => f.path)} shared={now?.is_shared ? (now.branch ?? null) : null} />
      <div className="grid min-w-0 gap-4 min-[900px]:grid-cols-[280px_minmax(0,1fr)]">
        <ul aria-label="Files that are not committed" className="scroll max-h-120 min-w-0">
          {look.files.map((f) => (
            <li key={f.path} className={cn("flex min-w-0 items-center gap-2 border-b border-line px-2", f === open && "bg-sel")}>
              <label className="ck shrink-0">
                <input type="checkbox" aria-label={`Commit ${f.path}`} checked={isTicked(f)} disabled={f.is_repository} onChange={(e) => tick(f.path, e.target.checked)} />
              </label>
              <button type="button" aria-current={f === open} className="min-w-0 flex-1 cursor-pointer border-0 bg-transparent py-1 text-left wrap-anywhere" onClick={() => setChosen(f.path)}>
                <span dir="ltr">{f.path}</span>
                <span className="block text-xs text-fg2">{kindOf(f)}</span>
              </button>
            </li>
          ))}
        </ul>
        <div className="min-w-0">
          {patch ? <FileChange key={patch.path} file={patch} /> : <p className="text-fg2">{look.cut ? "This change is too long to show here. Look at it in your editor." : "Git shows no lines for this file."}</p>}
        </div>
      </div>
      {undo}
    </div>
  );
}
