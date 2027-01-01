import { useNavigate } from "react-router";
import { Button } from "@/components/Button";
import { markPlace } from "@/lib/markPage";
import { useHealth } from "@/queries/hooks";
import { useAlign, useIsAligning } from "@/queries/inbox";

/** Lets Claude Code read the whole library and propose how to bring it in line. When that waits already, it is opened. */
export function AlignButton({ workspaceId, className }: { workspaceId: string; className?: string }) {
  const align = useAlign(workspaceId);
  const isAligning = useIsAligning(workspaceId);
  const navigate = useNavigate();
  const claudeMissing = useHealth().data?.claude.found === false;
  const start = () => {
    const isStill = markPlace();
    align.mutate(undefined, { onSuccess: ({ dropped }) => void (isStill() && navigate(`/w/${workspaceId}/inbox/${dropped.id}`)) });
  };
  return (
    <Button
      className={className}
      busy={isAligning}
      aria-disabled={claudeMissing}
      title={claudeMissing ? "Claude Code is not found" : undefined}
      onClick={() => claudeMissing || start()}
    >
      Align everything
    </Button>
  );
}
