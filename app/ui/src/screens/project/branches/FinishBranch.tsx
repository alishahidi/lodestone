import { useState } from "react";
import type { Finish } from "@/bindings";
import { Button } from "@/components/Button";
import { SureButton } from "@/components/SureButton";
import { errorMessage } from "@/lib/errors";
import { useMergeBranch } from "@/queries/branches";
import { PullDialog } from "./PullDialog";

/** The button for what the user wants with finished work: merge it, or ask others with a pull request. */
export function FinishBranch({ projectId, name, base, finish, wait = false }: {
  projectId: string;
  name: string;
  base: string;
  finish: Finish;
  /** It has just appeared, and a click may have been meant for something else. */
  wait?: boolean;
}) {
  const merge = useMergeBranch(projectId);
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      {finish === "pull_request" ? (
        <Button aria-label={`Create a pull request for ${name}`} aria-disabled={wait} onClick={() => wait || setOpen(true)}>
          Create pull request
        </Button>
      ) : (
        <SureButton variant="default" sure="Merge it now" label={`Merge ${name} into ${base}`} busy={wait || merge.isPending} onConfirm={() => merge.mutate({ name, into: base })}>
          {merge.isPending ? "Merging" : `Merge into ${base}`}
        </SureButton>
      )}
      {merge.isError && (
        <span role="alert" className="order-last min-w-0 basis-full text-failed wrap-anywhere">
          {errorMessage(merge.error)}
        </span>
      )}
      {isOpen && <PullDialog projectId={projectId} name={name} base={base} onClose={() => setOpen(false)} />}
    </>
  );
}
