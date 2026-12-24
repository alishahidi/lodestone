import { useState } from "react";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field, Input, Select, Textarea } from "@/components/Field";
import { OutLink } from "@/components/OutLink";
import { errorMessage } from "@/lib/errors";
import { usePull, usePullDraft, usePullWords } from "@/queries/branches";

/** What a pull request says and where it goes, before anything leaves this computer. */
export function PullDialog({ projectId, name, base: first, targets = [], onClose }: {
  projectId: string;
  name: string;
  /** Where it goes when the user says nothing else. */
  base: string;
  /** The other branches that it can go into. */
  targets?: string[];
  onClose: () => void;
}) {
  const [base, setBase] = useState(first);
  const draft = usePullDraft(projectId, name, base);
  const ask = usePullWords(projectId);
  const pull = usePull(projectId);
  const [typed, setTyped] = useState<{ title?: string; text?: string }>({});
  const title = typed.title ?? draft.data?.title ?? "";
  const text = typed.text ?? draft.data?.text ?? "";
  const remote = draft.data?.remote;
  const cannot = !title.trim() || !remote || pull.isPending;
  const done = pull.data;
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={pull.isPending}
      title="Create a pull request"
      description={
        <>
          The branch <code>{name}</code> is pushed{remote ? ` to ${remote}` : ""}, and asks to be merged into <code>{base}</code>. This leaves your computer.
        </>
      }
      footer={
        done ? (
          <Button onClick={onClose}>Close</Button>
        ) : (
          <>
            <Button onClick={onClose}>Cancel</Button>
            <Button variant="primary" aria-disabled={cannot} onClick={() => cannot || pull.mutate({ name, into: base, title: title.trim(), text })}>
              {pull.isPending ? "Pushing" : "Push and create"}
            </Button>
          </>
        )
      }
    >
      {done ? (
        <div role="status" className="flex min-w-0 flex-col gap-2">
          {done.url ? <p>The pull request is there: <OutLink href={done.url}>{done.url}</OutLink></p> : <p>The branch was pushed, but there is no pull request yet.</p>}
          {done.problem && <p className="text-failed wrap-anywhere">{done.problem}</p>}
        </div>
      ) : draft.isPending ? (
        <LoadingState label="Reading the commits" rows={3} />
      ) : draft.isError ? (
        <ErrorState title="Could not read the commits" error={draft.error} onRetry={() => void draft.refetch()} />
      ) : (
        <div className="flex min-w-0 flex-col gap-3">
          {!remote && <p className="text-failed">This project has no remote to push to, or several without one named origin.</p>}
          {remote && !draft.data.tool && <p className="text-fg2">Lodestone only pushes the branch: it knows no program for a pull request at this address. Make it on the website then.</p>}
          {targets.length > 0 && (
            <Field label="Goes into">
              {({ id }) => (
                <Select id={id} value={base} onChange={(e) => setBase(e.target.value)}>
                  {[...new Set([first, ...targets])].map((t) => (
                    <option key={t}>{t}</option>
                  ))}
                </Select>
              )}
            </Field>
          )}
          <Field label="Title">{({ id }) => <Input id={id} value={title} maxLength={200} onChange={(e) => setTyped({ ...typed, title: e.target.value })} />}</Field>
          <Field label="Text">{({ id }) => <Textarea id={id} rows={6} value={text} onChange={(e) => setTyped({ ...typed, text: e.target.value })} />}</Field>
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <Button aria-disabled={ask.isPending} title="It follows your rules in Settings, and uses a few tokens." onClick={() => !ask.isPending && ask.mutate({ name, into: base }, { onSuccess: setTyped })}>
              {ask.isPending ? "Claude Code writes" : "Let Claude Code write it"}
            </Button>
            {ask.isError && <span role="alert" className="text-failed wrap-anywhere">{errorMessage(ask.error)}</span>}
          </div>
          {pull.isError && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(pull.error)}</p>}
        </div>
      )}
    </Dialog>
  );
}
