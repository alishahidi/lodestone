import { useNavigate } from "react-router";
import { toast } from "sonner";
import { Button } from "@/components/Button";
import { errorMessage } from "@/lib/errors";
import { useHealth } from "@/queries/hooks";
import { useAlign, useReadDrop } from "@/queries/inbox";

/** Lets Claude Code read the whole library and propose how to bring it in line. When that waits already, it is opened. */
export function AlignButton({ workspaceId, className }: { workspaceId: string; className?: string }) {
  const align = useAlign(workspaceId);
  const read = useReadDrop();
  const navigate = useNavigate();
  const claudeMissing = useHealth().data?.claude.found === false;
  const canStart = !align.isPending && !claudeMissing;
  const start = () =>
    align.mutate(undefined, {
      onSuccess: ({ dropped, reading }) => {
        if (dropped.state === "unread" && !reading) read.mutate(dropped.id);
        void navigate(`/w/${workspaceId}/inbox/${dropped.id}`);
      },
      onError: (e) => toast.error(errorMessage(e)),
    });
  return (
    <Button
      className={className}
      aria-disabled={!canStart}
      title={claudeMissing ? "Claude Code is not found" : undefined}
      onClick={() => canStart && start()}
    >
      Align everything
    </Button>
  );
}
