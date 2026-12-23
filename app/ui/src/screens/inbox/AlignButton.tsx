import { useNavigate } from "react-router";
import { Button } from "@/components/Button";
import { useHealth } from "@/queries/hooks";
import { useAlign, useIsAligning } from "@/queries/inbox";

/** Lets Claude Code read the whole library and propose how to bring it in line. When that waits already, it is opened. */
export function AlignButton({ workspaceId, className }: { workspaceId: string; className?: string }) {
  const align = useAlign(workspaceId);
  const isAligning = useIsAligning(workspaceId);
  const navigate = useNavigate();
  const claudeMissing = useHealth().data?.claude.found === false;
  const canStart = !isAligning && !claudeMissing;
  const start = () =>
    align.mutate(undefined, { onSuccess: ({ dropped }) => void navigate(`/w/${workspaceId}/inbox/${dropped.id}`) });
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
