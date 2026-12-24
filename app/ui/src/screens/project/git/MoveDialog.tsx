import { useState } from "react";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { errorMessage } from "@/lib/errors";
import { useMoveBranch } from "@/queries/branches";
import type { BranchForAll } from "@/stores/branches";
import { useTrustAll } from "../plan/useTrustFirst";
import { SharedBranch, useSharedBranch } from "../SharedBranch";

/** Takes what is not committed to another branch, in one project or in several. `about` helps to name a new one. */
export function MoveDialog({ projects, about = "", onClose }: { projects: Project[]; about?: string; onClose: () => void }) {
  const [chosen, setChosen] = useState<BranchForAll>({ isNew: true });
  const shared = useSharedBranch(projects, about, chosen);
  const move = useMoveBranch();
  const { withTrust, dialog } = useTrustAll(projects);
  const name = shared.name ?? "";
  const run = () =>
    move.mutate({ projectIds: projects.map((p) => p.id), name }, {
      onSuccess: () => {
        toast.success(`Your work is on ${name} now.`);
        onClose();
      },
    });
  return (
    <>
      <Dialog
        open
        onOpenChange={(open) => !open && onClose()}
        busy={move.isPending}
        title="Move to another branch"
        description="Your folder switches to it, and what is not committed comes along. Nothing is committed, and it uses no tokens."
        footer={
          <>
            <Button onClick={onClose}>Cancel</Button>
            <Button variant="primary" busy={move.isPending} aria-disabled={!name} why={!name && "Write a name first"} onClick={() => name && withTrust(run)}>Move</Button>
          </>
        }
      >
        <SharedBranch projects={projects} shared={shared} chosen={chosen} onChoose={(to) => to && setChosen(to)} isMove />
        {move.isError && <p role="alert" className="pt-3 text-failed wrap-anywhere">Nothing was moved. {errorMessage(move.error)}</p>}
      </Dialog>
      {dialog}
    </>
  );
}
