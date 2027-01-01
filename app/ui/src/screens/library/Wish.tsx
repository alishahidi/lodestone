import { useId } from "react";
import { useNavigate } from "react-router";
import type { LibraryItem } from "@/bindings";
import { Button } from "@/components/Button";
import { WriteBox } from "@/components/WriteBox";
import { errorMessage } from "@/lib/errors";
import { markPlace } from "@/lib/markPage";
import { useHealth } from "@/queries/hooks";
import { useWish } from "@/queries/inbox";
import { AlignButton } from "@/screens/inbox/AlignButton";
import { useInboxStore } from "@/stores/inbox";

/** Changes the library in the user's own words. It opens the proposals, and nothing is saved before the user accepts one. */
export function Wish({ workspaceId, item }: { workspaceId: string; item: LibraryItem | null }) {
  const text = useInboxStore((s) => s.wishes[workspaceId]) ?? "";
  const write = useInboxStore((s) => s.setWish);
  const wish = useWish(workspaceId);
  const navigate = useNavigate();
  const hintId = useId();
  const claudeMissing = useHealth().data?.claude.found === false;
  const canSend = !claudeMissing && text.trim() !== "" && !wish.isPending;
  const send = () => {
    if (!canSend) return;
    const isStill = markPlace();
    wish.mutate({ text, itemId: item?.id ?? null }, { onSuccess: ({ dropped }) => void (isStill() && navigate(`/w/${workspaceId}/inbox/${dropped.id}`)) });
  };
  const hint = `Claude Code shows you the change first. Nothing is saved before you accept it.${item ? ` "This" means ${item.name}.` : ""}`;
  return (
    <section aria-label="Change it in your own words" className="slimbox flex-wrap">
      <WriteBox
        aria-label="Tell Lodestone what to change"
        aria-describedby={hintId}
        rows={1}
        value={text}
        readOnly={wish.isPending}
        error={wish.error ? errorMessage(wish.error) : null}
        onChange={(words) => {
          if (wish.isError) wish.reset();
          write(workspaceId, words);
        }}
        onSend={send}
        placeholder="Make this rule shorter. Add a rule about tests."
      />
      <Button variant="primary" busy={wish.isPending} aria-disabled={!canSend} title={claudeMissing ? "Claude Code is not found" : "Ctrl+Enter"} onClick={send}>
        Show me the change
      </Button>
      <AlignButton key={workspaceId} workspaceId={workspaceId} />
      <p id={hintId} dir="auto" className="w-full truncate text-xs text-fg2" title={hint}>{hint}</p>
    </section>
  );
}
