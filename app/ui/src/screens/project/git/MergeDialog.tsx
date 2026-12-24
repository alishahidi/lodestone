import { useState } from "react";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Field } from "@/components/Field";
import { Select } from "@/components/Select";
import { branchOptions } from "@/lib/branches";
import { errorMessage } from "@/lib/errors";
import { useGitNow, useMergeAny, useShared } from "@/queries/git";
import { useTrustFirst } from "../plan/useTrustFirst";

/** Merges any branch into any other one. It begins with the branch that is checked out as the one that gets the commits. */
export function MergeDialog({ project, onClose }: { project: Project; onClose: () => void }) {
  const git = useGitNow(project.id);
  const shared = useShared(project.id);
  const merge = useMergeAny(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const [chosen, setChosen] = useState<{ from?: string; into?: string }>({});
  const now = git.data;
  const here = now?.branch;
  const from = chosen.from ?? "";
  const into = chosen.into ?? here ?? "";
  const names = [...(here ? [here] : []), ...(now?.targets ?? [])];
  const choices = (other: string) => branchOptions(names.filter((n) => n !== other), { here, shared });
  const why = !from ? "Choose the branch to take from" : !into ? "Choose the branch that gets the commits" : false;
  const run = () =>
    merge.mutate({ from, into }, {
      onSuccess: (draft) => {
        if (!draft) toast.success(`${into} has everything of ${from} now.`);
        onClose();
      },
    });
  return (
    <>
      <Dialog
        open
        onOpenChange={(open) => !open && onClose()}
        busy={merge.isPending}
        title="Merge branches"
        description="It happens on this computer, and nothing is pushed. When both changed the same lines, you decide each place first."
        footer={
          <>
            <Button onClick={onClose}>Cancel</Button>
            <Button variant="primary" busy={merge.isPending} aria-disabled={Boolean(why)} why={why} onClick={() => !why && withTrust(run)}>Merge</Button>
          </>
        }
      >
        {!now && (git.isError ? <ErrorState title="Could not read the branches" error={git.error} onRetry={() => void git.refetch()} /> : <LoadingState as="list" label="Reading the branches" rows={2} />)}
        {now && (
          <div className="flex min-w-0 flex-col gap-3">
            <Field label="Take everything from">
              {({ id }) => <Select id={id} value={from} placeholder="Choose a branch" find="Find a branch" options={choices(into)} onChange={(to) => setChosen({ ...chosen, from: to })} />}
            </Field>
            <Field label="Bring it into">
              {({ id }) => <Select id={id} value={into} placeholder="Choose a branch" find="Find a branch" options={choices(from)} onChange={(to) => setChosen({ ...chosen, into: to })} />}
            </Field>
            {merge.isError && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(merge.error)}</p>}
          </div>
        )}
      </Dialog>
      {dialog}
    </>
  );
}
